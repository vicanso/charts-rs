// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! Mermaid `stateDiagram` / `stateDiagram-v2` parser delegating layout & rendering to
//! [`diagram::state`].

use std::collections::{HashMap, HashSet};

use super::super::canvas::Canvas;
use super::super::diagram::state as diag_state;
pub(crate) use super::super::diagram::state::{
    ParsedStateDiagram, StateEdge, StateEndpoint, StateKind, StateNode, StateSubgraph,
};
use super::super::error::{Error, Result};
use super::super::limits::{charge_edges_diagram, charge_nodes_diagram, check_nesting_diagram};
use super::layout::NoteSide;
use super::preprocess::{Direction, SourceLine, StyleDirective, try_parse_style_directive};
use super::style::{StyleProps, split_inline_classes, unquote_text};
use super::{MermaidChart, parse_click_link};

#[derive(Clone, Copy, Debug)]
struct CompositeFrame {
    composite_sg: usize,
    active_sg: usize,
    has_concurrent_regions: bool,
    region_count: usize,
    open_line: usize,
}

impl ParsedStateDiagram {
    fn new() -> Self {
        Self {
            title: None,
            direction: Direction::TopBottom,
            nodes: Vec::new(),
            node_map: HashMap::new(),
            edges: Vec::new(),
            subgraphs: Vec::new(),
            subgraph_map: HashMap::new(),
            class_defs: HashMap::new(),
            region_starts: HashMap::new(),
            region_ends: HashMap::new(),
            links: HashMap::new(),
        }
    }

    fn ensure_state(
        &mut self,
        raw_id: &str,
        label: Option<String>,
        kind: Option<StateKind>,
        current_sg: Option<usize>,
        line_no: usize,
    ) -> Result<usize> {
        let (clean_id, classes) = split_inline_classes(raw_id);
        let idx = if let Some(&existing) = self.node_map.get(clean_id) {
            existing
        } else {
            charge_nodes_diagram("mermaid", Some(line_no), 1, "Mermaid state")?;
            let new_idx = self.nodes.len();
            self.node_map.insert(clean_id.to_string(), new_idx);
            self.nodes.push(StateNode {
                id: clean_id.to_string(),
                label: None,
                descriptions: Vec::new(),
                kind: StateKind::Regular,
                subgraph: current_sg,
                attach_to: None,
                attach_to_sg: None,
                classes: Vec::new(),
                inline_style: StyleProps::default(),
            });
            new_idx
        };

        let n = &mut self.nodes[idx];
        if let Some(l) = label {
            n.label = Some(l);
        }
        if let Some(k) = kind {
            n.kind = k;
        }
        for cls in classes {
            if !n.classes.contains(&cls) {
                n.classes.push(cls);
            }
        }
        if n.subgraph.is_none() && current_sg.is_some() {
            n.subgraph = current_sg;
        }
        Ok(idx)
    }

    fn ensure_pseudo_star(
        &mut self,
        is_start: bool,
        current_sg: Option<usize>,
        line_no: usize,
    ) -> Result<usize> {
        let map = if is_start {
            &mut self.region_starts
        } else {
            &mut self.region_ends
        };
        if let Some(&idx) = map.get(&current_sg) {
            return Ok(idx);
        }
        charge_nodes_diagram("mermaid", Some(line_no), 1, "Mermaid state")?;
        let idx = self.nodes.len();
        let tag = match current_sg {
            Some(sg) => format!("sg_{sg}"),
            None => "root".to_string(),
        };
        let id = if is_start {
            format!("__state_start_{tag}_{idx}")
        } else {
            format!("__state_end_{tag}_{idx}")
        };
        self.nodes.push(StateNode {
            id,
            label: None,
            descriptions: Vec::new(),
            kind: if is_start {
                StateKind::Start
            } else {
                StateKind::End
            },
            subgraph: current_sg,
            attach_to: None,
            attach_to_sg: None,
            classes: Vec::new(),
            inline_style: StyleProps::default(),
        });
        map.insert(current_sg, idx);
        Ok(idx)
    }

    fn push_note_node(
        &mut self,
        body: String,
        subgraph: Option<usize>,
        attach_to: Option<(usize, NoteSide)>,
        attach_to_sg: Option<(usize, NoteSide)>,
        line_no: usize,
    ) -> Result<()> {
        charge_nodes_diagram("mermaid", Some(line_no), 1, "Mermaid state")?;
        let note_idx = self.nodes.len();
        self.nodes.push(StateNode {
            id: format!("__note_{note_idx}"),
            label: Some(body),
            descriptions: Vec::new(),
            kind: StateKind::Note,
            subgraph,
            attach_to,
            attach_to_sg,
            classes: Vec::new(),
            inline_style: StyleProps::default(),
        });
        Ok(())
    }

    fn resolve_subgraph(&self, raw_id: &str) -> Option<usize> {
        let (clean, _) = split_inline_classes(raw_id);
        self.subgraph_map
            .get(clean)
            .copied()
            .or_else(|| self.subgraph_map.get(&unquote_text(clean)).copied())
    }

    fn resolve_endpoint(
        &mut self,
        raw_tok: &str,
        is_source: bool,
        current_sg: Option<usize>,
        line_no: usize,
    ) -> Result<StateEndpoint> {
        let (clean, classes) = split_inline_classes(raw_tok);
        if clean == "[*]" {
            return Ok(StateEndpoint::Node(
                self.ensure_pseudo_star(is_source, current_sg, line_no)?,
            ));
        }
        if classes.is_empty()
            && let Some(&sg_idx) = self.subgraph_map.get(clean)
        {
            return Ok(StateEndpoint::Subgraph(sg_idx));
        }
        Ok(StateEndpoint::Node(
            self.ensure_state(raw_tok, None, None, current_sg, line_no)?,
        ))
    }
}

fn find_transition_op(line: &str) -> Option<(usize, usize)> {
    let mut in_quotes = false;
    let mut escaped = false;
    for (i, ch) in line.char_indices() {
        if in_quotes {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_quotes = false;
            }
            continue;
        }
        if ch == '"' {
            in_quotes = true;
            continue;
        }
        if line[i..].starts_with("-->") {
            return Some((i, 3));
        }
        if line[i..].starts_with("->") {
            return Some((i, 2));
        }
    }
    None
}

fn split_label_colon(raw: &str) -> (&str, Option<&str>) {
    let mut in_quotes = false;
    let mut escaped = false;
    for (i, ch) in raw.char_indices() {
        if in_quotes {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_quotes = false;
            }
            continue;
        }
        if ch == '"' {
            in_quotes = true;
            continue;
        }
        // Treat `:` as separator only when not part of `:::`.
        if ch == ':' && !raw[i..].starts_with(":::") {
            return (raw[..i].trim(), Some(raw[i + 1..].trim()));
        }
    }
    (raw.trim(), None)
}

fn parse_composite_header(raw: &str, line_no: usize) -> Result<(String, String)> {
    let r = raw.trim();
    if r.is_empty() {
        return Err(Error::Mermaid {
            line: Some(line_no),
            message: "expected state name before `{`".to_string(),
        });
    }
    if let Some((before_as, after_as)) = split_as_keyword(r) {
        let title = unquote_text(before_as);
        let (id, _) = split_inline_classes(after_as);
        if id.is_empty() {
            return Err(Error::Mermaid {
                line: Some(line_no),
                message: "expected state identifier after `as`".to_string(),
            });
        }
        return Ok((id.to_string(), title));
    }
    if r.starts_with('"') {
        let title = unquote_text(r);
        return Ok((title.clone(), title));
    }
    let (id, _) = split_inline_classes(r);
    Ok((id.to_string(), id.to_string()))
}

fn split_as_keyword(input: &str) -> Option<(&str, &str)> {
    let mut in_quotes = false;
    let mut escaped = false;
    for (i, ch) in input.char_indices() {
        if in_quotes {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_quotes = false;
            }
            continue;
        }
        if ch == '"' {
            in_quotes = true;
            continue;
        }
        if i > 0
            && input[..i].ends_with(char::is_whitespace)
            && input[i..]
                .get(..2)
                .is_some_and(|kw| kw.eq_ignore_ascii_case("as"))
            && input[i + 2..].starts_with(char::is_whitespace)
        {
            return Some((input[..i].trim(), input[i + 2..].trim()));
        }
    }
    None
}

fn parse_note_header(trimmed: &str) -> Option<(NoteSide, &str, Option<&str>)> {
    let rest = trimmed.strip_prefix("note")?.trim_start();
    let (side, after_side) = if let Some(r) = rest.strip_prefix("left") {
        (NoteSide::Left, r.trim_start())
    } else {
        let r = rest.strip_prefix("right")?;
        (NoteSide::Right, r.trim_start())
    };
    let after_of = after_side.strip_prefix("of")?.trim();
    if let Some((target, body)) = after_of.split_once(':') {
        Some((side, target.trim(), Some(body.trim())))
    } else if !after_of.is_empty() {
        Some((side, after_of, None))
    } else {
        None
    }
}

struct PendingTransition {
    lhs: String,
    rhs: String,
    label: Option<String>,
    dashed: bool,
    sg_at_stmt: Option<usize>,
    line_no: usize,
}

struct PendingNote {
    side: NoteSide,
    target_raw: String,
    body: String,
    sg_at_stmt: Option<usize>,
    line_no: usize,
}

enum PendingStyle {
    ClassAssign {
        ids: Vec<String>,
        classes: Vec<String>,
        sg_at_stmt: Option<usize>,
        line_no: usize,
    },
    NodeStyle {
        ids: Vec<String>,
        props: StyleProps,
        sg_at_stmt: Option<usize>,
        line_no: usize,
    },
}

fn collect_composite_ids(lines: &[SourceLine]) -> HashSet<String> {
    let mut ids = HashSet::new();
    let mut in_note = false;
    let mut in_acc_descr = false;
    for sl in lines {
        let trimmed = sl.text.trim();
        if trimmed.is_empty() {
            continue;
        }
        if in_note {
            if trimmed.eq_ignore_ascii_case("end note") {
                in_note = false;
            }
            continue;
        }
        if in_acc_descr {
            if trimmed.contains('}') {
                in_acc_descr = false;
            }
            continue;
        }
        if trimmed.starts_with("accDescr") {
            if trimmed.contains('{') && !trimmed.contains('}') {
                in_acc_descr = true;
            }
            continue;
        }
        if let Some((_, _, body_opt)) = parse_note_header(trimmed) {
            if body_opt.is_none() {
                in_note = true;
            }
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("state")
            && rest.starts_with(char::is_whitespace)
            && let Some(before_brace) = rest.trim().strip_suffix('{')
            && let Ok((id, _)) = parse_composite_header(before_brace, sl.line_no)
        {
            ids.insert(id);
        }
    }
    ids
}

#[allow(clippy::too_many_arguments)]
fn record_note_stmt(
    st: &mut ParsedStateDiagram,
    composite_ids: &HashSet<String>,
    pending_notes: &mut Vec<PendingNote>,
    side: NoteSide,
    target_raw: &str,
    body: String,
    current_sg: Option<usize>,
    line_no: usize,
) -> Result<()> {
    let (clean_target, _) = split_inline_classes(target_raw);
    let is_composite =
        composite_ids.contains(clean_target) || composite_ids.contains(&unquote_text(clean_target));
    if is_composite {
        pending_notes.push(PendingNote {
            side,
            target_raw: target_raw.to_string(),
            body,
            sg_at_stmt: current_sg,
            line_no,
        });
    } else {
        let target_idx = st.ensure_state(target_raw, None, None, current_sg, line_no)?;
        let note_sg = st.nodes[target_idx].subgraph;
        st.push_note_node(body, note_sg, Some((target_idx, side)), None, line_no)?;
    }
    Ok(())
}

fn parse_state_diagram(lines: &[SourceLine]) -> Result<ParsedStateDiagram> {
    let composite_ids = collect_composite_ids(lines);
    let mut st = ParsedStateDiagram::new();
    let mut frames: Vec<CompositeFrame> = Vec::new();
    let mut pending_note: Option<(NoteSide, String, usize, Vec<String>)> = None;
    let mut pending_notes: Vec<PendingNote> = Vec::new();
    let mut pending_transitions: Vec<PendingTransition> = Vec::new();
    let mut pending_styles: Vec<PendingStyle> = Vec::new();
    let mut in_acc_descr_block = false;

    for sl in lines {
        let trimmed = sl.text.trim();
        if trimmed.is_empty() {
            continue;
        }

        if let Some((side, target_raw, start_line, mut note_lines)) = pending_note.take() {
            if trimmed.eq_ignore_ascii_case("end note") {
                let current_sg = frames.last().map(|f| f.active_sg);
                record_note_stmt(
                    &mut st,
                    &composite_ids,
                    &mut pending_notes,
                    side,
                    &target_raw,
                    note_lines.join("\n"),
                    current_sg,
                    start_line,
                )?;
            } else {
                note_lines.push(sl.text.trim().to_string());
                pending_note = Some((side, target_raw, start_line, note_lines));
            }
            continue;
        }

        if in_acc_descr_block {
            if trimmed.contains('}') {
                in_acc_descr_block = false;
            }
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("click ") {
            if let Some((id, link)) = parse_click_link(rest) {
                st.links.insert(id, link);
            }
            continue;
        }
        if trimmed.starts_with("accTitle") {
            continue;
        }
        if trimmed.starts_with("accDescr") {
            if trimmed.contains('{') && !trimmed.contains('}') {
                in_acc_descr_block = true;
            }
            continue;
        }

        if trimmed == "}" {
            if frames.pop().is_none() {
                return Err(Error::Mermaid {
                    line: Some(sl.line_no),
                    message: "unexpected `}` with no matching composite state `{`".to_string(),
                });
            }
            continue;
        }

        if trimmed == "--" {
            if frames.is_empty() {
                return Err(Error::Mermaid {
                    line: Some(sl.line_no),
                    message:
                        "concurrent divider `--` must appear inside a composite state `{ ... }`"
                            .to_string(),
                });
            }
            check_nesting_diagram(
                "mermaid",
                Some(sl.line_no),
                frames.len() + 1,
                "Mermaid composite state",
            )?;
            let top = frames.last_mut().unwrap();
            if !top.has_concurrent_regions {
                charge_nodes_diagram("mermaid", Some(sl.line_no), 1, "Mermaid state")?;
                // Move existing items directly under `composite_sg` into region 0.
                let r0_idx = st.subgraphs.len();
                st.subgraphs.push(StateSubgraph {
                    title: String::new(),
                    parent: Some(top.composite_sg),
                    concurrent_region: true,
                    region_index: 0,
                    inline_style: StyleProps::default(),
                });
                let old_sg = top.composite_sg;
                for node in &mut st.nodes {
                    if node.subgraph == Some(old_sg) {
                        node.subgraph = Some(r0_idx);
                    }
                }
                for (i, sg) in st.subgraphs.iter_mut().enumerate() {
                    if i != r0_idx && sg.parent == Some(old_sg) {
                        sg.parent = Some(r0_idx);
                    }
                }
                if let Some(s) = st.region_starts.remove(&Some(old_sg)) {
                    st.region_starts.insert(Some(r0_idx), s);
                }
                if let Some(e) = st.region_ends.remove(&Some(old_sg)) {
                    st.region_ends.insert(Some(r0_idx), e);
                }
                for tr in &mut pending_transitions {
                    if tr.sg_at_stmt == Some(old_sg) {
                        tr.sg_at_stmt = Some(r0_idx);
                    }
                }
                for ps in &mut pending_styles {
                    let sg_ref = match ps {
                        PendingStyle::ClassAssign { sg_at_stmt, .. } => sg_at_stmt,
                        PendingStyle::NodeStyle { sg_at_stmt, .. } => sg_at_stmt,
                    };
                    if *sg_ref == Some(old_sg) {
                        *sg_ref = Some(r0_idx);
                    }
                }
                top.has_concurrent_regions = true;
                top.region_count = 1;
            }
            charge_nodes_diagram("mermaid", Some(sl.line_no), 1, "Mermaid state")?;
            let r_idx = st.subgraphs.len();
            st.subgraphs.push(StateSubgraph {
                title: String::new(),
                parent: Some(top.composite_sg),
                concurrent_region: true,
                region_index: top.region_count,
                inline_style: StyleProps::default(),
            });
            top.region_count += 1;
            top.active_sg = r_idx;
            continue;
        }

        let current_sg = frames.last().map(|f| f.active_sg);

        if let Some(rest) = trimmed.strip_prefix("direction")
            && rest.starts_with(char::is_whitespace)
        {
            let dir_tok = rest.trim();
            let dir = Direction::from_token(dir_tok).ok_or_else(|| Error::Mermaid {
                line: Some(sl.line_no),
                message: format!("unknown direction `{dir_tok}`"),
            })?;
            if frames.is_empty() {
                st.direction = dir;
            }
            continue;
        }

        if let Some(directive) = try_parse_style_directive(trimmed, sl.line_no)? {
            match directive {
                StyleDirective::ClassDef(name, props) => {
                    st.class_defs.entry(name).or_default().merge_from(&props);
                }
                StyleDirective::ClassAssign { ids, classes } => {
                    pending_styles.push(PendingStyle::ClassAssign {
                        ids,
                        classes,
                        sg_at_stmt: current_sg,
                        line_no: sl.line_no,
                    });
                }
                StyleDirective::NodeStyle { ids, props } => {
                    pending_styles.push(PendingStyle::NodeStyle {
                        ids,
                        props,
                        sg_at_stmt: current_sg,
                        line_no: sl.line_no,
                    });
                }
            }
            continue;
        }

        if let Some((side, target_raw, body_opt)) = parse_note_header(trimmed) {
            if let Some(body) = body_opt {
                record_note_stmt(
                    &mut st,
                    &composite_ids,
                    &mut pending_notes,
                    side,
                    target_raw,
                    unquote_text(body),
                    current_sg,
                    sl.line_no,
                )?;
            } else {
                pending_note = Some((side, target_raw.to_string(), sl.line_no, Vec::new()));
            }
            continue;
        }

        if let Some(rest) = trimmed.strip_prefix("state")
            && rest.starts_with(char::is_whitespace)
        {
            let rest = rest.trim();
            if let Some(before_brace) = rest.strip_suffix('{') {
                let (id, title) = parse_composite_header(before_brace, sl.line_no)?;
                check_nesting_diagram(
                    "mermaid",
                    Some(sl.line_no),
                    frames.len() + 1,
                    "Mermaid composite state",
                )?;
                charge_nodes_diagram("mermaid", Some(sl.line_no), 1, "Mermaid state")?;
                let sg_idx = st.subgraphs.len();
                st.subgraph_map.insert(id, sg_idx);
                st.subgraphs.push(StateSubgraph {
                    title,
                    parent: current_sg,
                    concurrent_region: false,
                    region_index: 0,
                    inline_style: StyleProps::default(),
                });
                frames.push(CompositeFrame {
                    composite_sg: sg_idx,
                    active_sg: sg_idx,
                    has_concurrent_regions: false,
                    region_count: 0,
                    open_line: sl.line_no,
                });
                continue;
            }
            if let Some(left) = rest.find("<<")
                && let Some(right) = rest[left..].find(">>")
            {
                let id_part = rest[..left].trim();
                let stereo = rest[left + 2..left + right].trim().to_ascii_lowercase();
                let kind = match stereo.as_str() {
                    "choice" => StateKind::Choice,
                    "fork" => StateKind::Fork,
                    "join" => StateKind::Join,
                    _ => {
                        return Err(Error::Mermaid {
                            line: Some(sl.line_no),
                            message: format!("unknown state stereotype `<<{stereo}>>`"),
                        });
                    }
                };
                if id_part.is_empty() {
                    return Err(Error::Mermaid {
                        line: Some(sl.line_no),
                        message: "expected state id before stereotype".to_string(),
                    });
                }
                st.ensure_state(id_part, None, Some(kind), current_sg, sl.line_no)?;
                continue;
            }
            if let Some((desc_raw, alias_raw)) = split_as_keyword(rest) {
                let label = unquote_text(desc_raw);
                st.ensure_state(alias_raw, Some(label), None, current_sg, sl.line_no)?;
                continue;
            }
            st.ensure_state(rest, None, None, current_sg, sl.line_no)?;
            continue;
        }

        if let Some((op_pos, op_len)) = find_transition_op(trimmed) {
            let lhs = trimmed[..op_pos].trim();
            let rhs_all = trimmed[op_pos + op_len..].trim();
            if lhs.is_empty() || rhs_all.is_empty() {
                return Err(Error::Mermaid {
                    line: Some(sl.line_no),
                    message: format!("incomplete transition `{trimmed}`"),
                });
            }
            let (rhs, label_opt) = split_label_colon(rhs_all);
            if rhs.is_empty() {
                return Err(Error::Mermaid {
                    line: Some(sl.line_no),
                    message: format!("missing target state in `{trimmed}`"),
                });
            }
            charge_edges_diagram("mermaid", Some(sl.line_no), 1, "Mermaid transition")?;
            pending_transitions.push(PendingTransition {
                lhs: lhs.to_string(),
                rhs: rhs.to_string(),
                label: label_opt.filter(|l| !l.is_empty()).map(unquote_text),
                dashed: false,
                sg_at_stmt: current_sg,
                line_no: sl.line_no,
            });
            continue;
        }

        let (head, desc_opt) = split_label_colon(trimmed);
        if let Some(desc) = desc_opt
            && !head.is_empty()
            && !head.contains(char::is_whitespace)
        {
            if let Some(&sg_idx) = st.subgraph_map.get(head) {
                if !desc.is_empty() {
                    let subtitle = unquote_text(desc);
                    if st.subgraphs[sg_idx].title == head {
                        st.subgraphs[sg_idx].title = format!("{head}: {subtitle}");
                    } else {
                        st.subgraphs[sg_idx].title =
                            format!("{}\n{}", st.subgraphs[sg_idx].title, subtitle);
                    }
                }
            } else {
                let idx = st.ensure_state(head, None, None, current_sg, sl.line_no)?;
                if !desc.is_empty() {
                    st.nodes[idx].descriptions.push(unquote_text(desc));
                }
            }
            continue;
        }

        if !trimmed.contains(char::is_whitespace) {
            st.ensure_state(trimmed, None, None, current_sg, sl.line_no)?;
            continue;
        }

        return Err(Error::Mermaid {
            line: Some(sl.line_no),
            message: format!("invalid stateDiagram statement `{trimmed}`"),
        });
    }

    if let Some((_, _, start_line, _)) = pending_note {
        return Err(Error::Mermaid {
            line: Some(start_line),
            message: "unclosed `note` block (missing `end note`)".to_string(),
        });
    }
    if let Some(frame) = frames.last() {
        return Err(Error::Mermaid {
            line: Some(frame.open_line),
            message: "unclosed composite state block (missing `}`)".to_string(),
        });
    }

    // Pass 2: resolve transition and style targets now that all composite state blocks are known.
    for tr in pending_transitions {
        let from = st.resolve_endpoint(&tr.lhs, true, tr.sg_at_stmt, tr.line_no)?;
        let to = st.resolve_endpoint(&tr.rhs, false, tr.sg_at_stmt, tr.line_no)?;
        st.edges.push(StateEdge {
            from,
            to,
            label: tr.label,
            dashed: tr.dashed,
        });
    }
    for ps in pending_styles {
        match ps {
            PendingStyle::ClassAssign {
                ids,
                classes,
                sg_at_stmt,
                line_no,
            } => {
                for id in ids {
                    if let Some(&sg_idx) = st.subgraph_map.get(&id) {
                        for cls in &classes {
                            if let Some(def) = st.class_defs.get(cls) {
                                st.subgraphs[sg_idx].inline_style.merge_from(def);
                            }
                        }
                    } else {
                        let idx = st.ensure_state(&id, None, None, sg_at_stmt, line_no)?;
                        for cls in &classes {
                            if !st.nodes[idx].classes.contains(cls) {
                                st.nodes[idx].classes.push(cls.clone());
                            }
                        }
                    }
                }
            }
            PendingStyle::NodeStyle {
                ids,
                props,
                sg_at_stmt,
                line_no,
            } => {
                for id in ids {
                    if let Some(&sg_idx) = st.subgraph_map.get(&id) {
                        st.subgraphs[sg_idx].inline_style.merge_from(&props);
                    } else {
                        let idx = st.ensure_state(&id, None, None, sg_at_stmt, line_no)?;
                        st.nodes[idx].inline_style.merge_from(&props);
                    }
                }
            }
        }
    }
    for pn in pending_notes {
        if let Some(sg_idx) = st.resolve_subgraph(&pn.target_raw) {
            st.push_note_node(
                pn.body,
                st.subgraphs[sg_idx].parent,
                None,
                Some((sg_idx, pn.side)),
                pn.line_no,
            )?;
        } else {
            let target_idx =
                st.ensure_state(&pn.target_raw, None, None, pn.sg_at_stmt, pn.line_no)?;
            let note_sg = st.nodes[target_idx].subgraph;
            st.push_note_node(
                pn.body,
                note_sg,
                Some((target_idx, pn.side)),
                None,
                pn.line_no,
            )?;
        }
    }

    Ok(st)
}

pub(crate) fn render(
    chart: &MermaidChart,
    theme_name: &str,
    fm_title: Option<&str>,
    lines: &[SourceLine],
) -> Result<(Canvas, f32, f32)> {
    let mut st = parse_state_diagram(lines)?;
    if st.nodes.is_empty() && st.subgraphs.is_empty() {
        return Err(Error::Mermaid {
            line: lines.first().map(|l| l.line_no),
            message: "stateDiagram has no states".to_string(),
        });
    }
    st.title = fm_title.map(str::to_string);
    let (theme, palette) = chart.resolve_theme_and_palette(theme_name);
    let font_family = chart.resolved_font_family(&theme);
    let ctx = chart.diagram_context(&theme, &palette, &font_family);
    diag_state::render(&ctx, &mut st)
}

#[cfg(test)]
mod tests {
    use super::super::preprocess::preprocess;
    use super::*;

    #[test]
    fn renders_composite_concurrent_choice_fork_notes_and_styles() {
        let src = r#"
stateDiagram-v2
    [*] --> Idle
    Idle --> Checking : submit
    state Checking <<choice>>
    Checking --> Processing : ok
    Checking --> Failed : bad
    state Fork1 <<fork>>
    Idle --> Fork1
    state Processing {
        [*] --> Pay
        Pay --> Done : paid
        --
        [*] --> Ship
        Ship --> Delivered
    }
    Processing : Payment and shipping
    note right of Idle : Waiting for order
    note left of Failed
        Multi line
        failure note
    end note
    Failed --> [*]
    classDef bad fill:#fee2e2,stroke:#dc2626
    class Failed bad
"#;
        let prep = preprocess(src).unwrap();
        let chart = MermaidChart::new(src);
        let (canvas, w, h) = render(&chart, "light", prep.title.as_deref(), &prep.lines).unwrap();
        let svg = canvas.svg().unwrap();
        assert!(svg.starts_with("<svg") && w > 100.0 && h > 100.0);
        assert!(svg.contains("Processing: Payment and shipping"));
        assert!(
            !svg.contains("\nProcessing\n"),
            "forward reference to composite state must not spawn a duplicate regular node"
        );
        assert!(svg.contains("Waiting for order"));
        assert!(svg.contains("failure note"));
        assert!(svg.contains("#FEE2E2"));
        assert!(svg.contains("stroke-dasharray=\"5,4\""));
    }

    #[test]
    fn reports_line_numbered_errors_on_unclosed_composite_and_note() {
        let unclosed_comp = preprocess("stateDiagram-v2\n  state Active {\n    [*] --> Run")
            .unwrap()
            .lines;
        let err = parse_state_diagram(&unclosed_comp).unwrap_err().to_string();
        assert!(err.contains("line 2"), "{err}");

        let unclosed_note = preprocess("stateDiagram-v2\n  A --> B\n  note right of A\n    text")
            .unwrap()
            .lines;
        let err = parse_state_diagram(&unclosed_note).unwrap_err().to_string();
        assert!(err.contains("line 3"), "{err}");

        let stray_div = preprocess("stateDiagram-v2\n  --").unwrap().lines;
        let err = parse_state_diagram(&stray_div).unwrap_err().to_string();
        assert!(err.contains("line 2"), "{err}");
    }
}
