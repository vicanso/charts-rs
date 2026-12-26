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

//! PlantUML state diagram parser lowering into
//! [`diagram::state::ParsedStateDiagram`].

use std::collections::{HashMap, HashSet};

use super::super::canvas::Canvas;
use super::super::color::Color;
use super::super::diagram::layout::{LayoutDirection, NoteSide};
use super::super::diagram::state as diag_state;
use super::super::diagram::state::{
    ParsedStateDiagram, StateEdge, StateEndpoint, StateKind, StateNode, StateSubgraph,
};
use super::super::diagram::style::StyleProps;
use super::super::error::Result;
use super::super::limits::{charge_edges_diagram, charge_nodes_diagram, check_nesting_diagram};
use super::PlantUmlChart;
use super::preprocess::{
    Preprocessed, SourceLine, extract_stereo_and_color, normalize_puml_label, split_as_alias,
    strip_kw_ci, syntax_err, unquote,
};

#[derive(Clone, Copy)]
struct CompositeFrame {
    composite_sg: usize,
    active_sg: usize,
    has_concurrent_regions: bool,
    region_count: usize,
    open_line: usize,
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

struct StateBuilder {
    st: ParsedStateDiagram,
    aliases: HashMap<String, usize>,
}

impl StateBuilder {
    fn new(direction: LayoutDirection) -> Self {
        Self {
            st: ParsedStateDiagram {
                title: None,
                direction,
                nodes: Vec::new(),
                node_map: HashMap::new(),
                edges: Vec::new(),
                subgraphs: Vec::new(),
                subgraph_map: HashMap::new(),
                class_defs: HashMap::new(),
                region_starts: HashMap::new(),
                region_ends: HashMap::new(),
                links: HashMap::new(),
            },
            aliases: HashMap::new(),
        }
    }

    fn ensure_state(
        &mut self,
        raw_id: &str,
        label: Option<String>,
        kind: Option<StateKind>,
        color: Option<Color>,
        current_sg: Option<usize>,
        line_no: usize,
    ) -> Result<usize> {
        let id = unquote(raw_id.trim());
        let idx =
            if let Some(&existing) = self.st.node_map.get(&id).or_else(|| self.aliases.get(&id)) {
                existing
            } else {
                charge_nodes_diagram("plantuml", Some(line_no), 1, "PlantUML state")?;
                let new_idx = self.st.nodes.len();
                self.st.node_map.insert(id.clone(), new_idx);
                self.st.nodes.push(StateNode {
                    id: id.clone(),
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

        let n = &mut self.st.nodes[idx];
        if let Some(l) = label {
            self.aliases.entry(l.clone()).or_insert(idx);
            n.label = Some(l);
        }
        if let Some(k) = kind {
            n.kind = k;
        }
        if let Some(c) = color {
            n.inline_style.fill = Some(c);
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
        let existing = if is_start {
            self.st.region_starts.get(&current_sg).copied()
        } else {
            self.st.region_ends.get(&current_sg).copied()
        };
        if let Some(idx) = existing {
            return Ok(idx);
        }
        charge_nodes_diagram("plantuml", Some(line_no), 1, "PlantUML state")?;
        let idx = self.st.nodes.len();
        let tag = match current_sg {
            Some(sg) => format!("sg_{sg}"),
            None => "root".to_string(),
        };
        let id = if is_start {
            format!("__state_start_{tag}_{idx}")
        } else {
            format!("__state_end_{tag}_{idx}")
        };
        self.st.nodes.push(StateNode {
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
        if is_start {
            self.st.region_starts.insert(current_sg, idx);
        } else {
            self.st.region_ends.insert(current_sg, idx);
        }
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
        charge_nodes_diagram("plantuml", Some(line_no), 1, "PlantUML state")?;
        let note_idx = self.st.nodes.len();
        self.st.nodes.push(StateNode {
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
        let id = unquote(raw_id.trim());
        self.st.subgraph_map.get(&id).copied()
    }

    fn resolve_endpoint(
        &mut self,
        raw_tok: &str,
        is_source: bool,
        current_sg: Option<usize>,
        line_no: usize,
    ) -> Result<StateEndpoint> {
        let t = raw_tok.trim();
        if t == "[*]" {
            return Ok(StateEndpoint::Node(
                self.ensure_pseudo_star(is_source, current_sg, line_no)?,
            ));
        }
        let clean = unquote(t);
        if let Some(&sg_idx) = self.st.subgraph_map.get(&clean) {
            return Ok(StateEndpoint::Subgraph(sg_idx));
        }
        // Handle history `[H]` / `[H*]` or entry/exit pins cleanly.
        if clean == "[H]" || clean == "[H*]" {
            let label = clean.trim_matches(['[', ']']).to_string();
            return Ok(StateEndpoint::Node(self.ensure_state(
                &clean,
                Some(label),
                Some(StateKind::Choice),
                None,
                current_sg,
                line_no,
            )?));
        }
        Ok(StateEndpoint::Node(self.ensure_state(
            &clean, None, None, None, current_sg, line_no,
        )?))
    }
}

fn parse_composite_header(raw: &str, line_no: usize) -> Result<(String, String, Option<Color>)> {
    let (cleaned, _stereo, color) = extract_stereo_and_color(raw);
    let r = cleaned.trim();
    if r.is_empty() {
        return Err(syntax_err(
            line_no,
            "expected composite state name before `{`",
            "provide a state name such as `state Active { ... }`",
        ));
    }
    if let Some((lhs, rhs)) = split_as_alias(r) {
        let lhs_q = lhs.starts_with('"') && lhs.ends_with('"');
        let rhs_q = rhs.starts_with('"') && rhs.ends_with('"');
        if rhs_q && !lhs_q {
            return Ok((unquote(lhs), normalize_puml_label(rhs), color));
        }
        return Ok((unquote(rhs), normalize_puml_label(lhs), color));
    }
    let title = normalize_puml_label(r);
    Ok((title.clone(), title, color))
}

fn parse_note_header(trimmed: &str) -> Option<(Option<NoteSide>, &str, Option<&str>, bool)> {
    let rest = strip_kw_ci(trimmed, "note")?;
    if let Some(after_on) = strip_kw_ci(rest, "on")
        && let Some(after_link) = strip_kw_ci(after_on, "link")
    {
        if let Some((_, body)) = after_link.split_once(':') {
            return Some((None, "", Some(body.trim()), true));
        }
        return Some((None, "", None, true));
    }
    let (side, after_side) = if let Some(r) = strip_kw_ci(rest, "left") {
        (NoteSide::Left, r)
    } else if let Some(r) = strip_kw_ci(rest, "right") {
        (NoteSide::Right, r)
    } else if let Some(r) = strip_kw_ci(rest, "top") {
        (NoteSide::Left, r)
    } else {
        let r = strip_kw_ci(rest, "bottom")?;
        (NoteSide::Right, r)
    };
    let after_of = strip_kw_ci(after_side, "of")?;
    if let Some((target, body)) = after_of.split_once(':') {
        Some((Some(side), target.trim(), Some(body.trim()), false))
    } else if !after_of.is_empty() {
        Some((Some(side), after_of, None, false))
    } else {
        None
    }
}

fn collect_composite_ids(lines: &[SourceLine]) -> HashSet<String> {
    let mut ids = HashSet::new();
    let mut in_note = false;
    for sl in lines {
        let trimmed = sl.text.trim();
        if trimmed.is_empty() {
            continue;
        }
        if in_note {
            let norm = trimmed
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_ascii_lowercase();
            if matches!(norm.as_str(), "end note" | "endnote") {
                in_note = false;
            }
            continue;
        }
        if let Some((_, _, body_opt, _)) = parse_note_header(trimmed) {
            if body_opt.is_none() {
                in_note = true;
            }
            continue;
        }
        if let Some(rest) = strip_kw_ci(trimmed, "state")
            && let Some(before_brace) = rest.trim().strip_suffix('{')
            && let Ok((id, _, _)) = parse_composite_header(before_brace, sl.line_no)
        {
            ids.insert(id);
        }
    }
    ids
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
        } else if ch == ':' && !raw[i..].starts_with("::") {
            return (raw[..i].trim(), Some(raw[i + 1..].trim()));
        }
    }
    (raw.trim(), None)
}

#[derive(Clone, Copy)]
struct MatchedTransition {
    start: usize,
    end: usize,
    dashed: bool,
    reversed: bool,
}

fn find_transition_op(line: &str) -> Option<MatchedTransition> {
    let mut in_quotes = false;
    let mut escaped = false;
    let bytes = line.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        let ch = line[i..].chars().next()?;
        if in_quotes {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_quotes = false;
            }
            i += ch.len_utf8();
            continue;
        }
        if ch == '"' {
            in_quotes = true;
            i += 1;
            continue;
        }
        if ch == ':' {
            break;
        }
        if ch == '-'
            || ch == '.'
            || (ch == '<' && (line[i..].starts_with("<-") || line[i..].starts_with("<.")))
        {
            let mut j = i;
            let mut has_left = false;
            let mut has_right = false;
            let mut has_dot = false;
            let mut has_up = false;
            if line[j..].starts_with('<') {
                has_left = true;
                j += 1;
            }
            let stem_start = j;
            while j < bytes.len() {
                let tail = &line[j..];
                if tail.starts_with('-') {
                    j += 1;
                } else if tail.starts_with('.') {
                    has_dot = true;
                    j += 1;
                } else if tail.starts_with('[')
                    && j > stem_start
                    && let Some(end) = tail.find(']')
                {
                    let inner = tail[1..end].to_ascii_lowercase();
                    if inner.contains("dashed") || inner.contains("dotted") {
                        has_dot = true;
                    }
                    j += end + 1;
                } else if j > stem_start
                    && tail.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
                {
                    let w_end = tail
                        .find(|c: char| !c.is_ascii_alphabetic())
                        .unwrap_or(tail.len());
                    let word = &tail[..w_end];
                    if matches!(
                        word.to_ascii_lowercase().as_str(),
                        "u" | "up" | "d" | "down" | "l" | "left" | "r" | "right"
                    ) && line[j + w_end..].starts_with(['-', '.'])
                    {
                        if matches!(word.to_ascii_lowercase().as_str(), "u" | "up") {
                            has_up = true;
                        }
                        j += w_end;
                    } else {
                        break;
                    }
                } else {
                    break;
                }
            }
            if j > stem_start && line[j..].starts_with('>') {
                has_right = true;
                j += 1;
            }
            if (has_left || has_right) && j > stem_start {
                return Some(MatchedTransition {
                    start: i,
                    end: j,
                    dashed: has_dot,
                    reversed: (has_left && !has_right) || has_up,
                });
            }
            i = j.max(i + 1);
            continue;
        }
        i += ch.len_utf8();
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn record_note_stmt(
    builder: &mut StateBuilder,
    composite_ids: &HashSet<String>,
    pending_notes: &mut Vec<PendingNote>,
    side: NoteSide,
    target_raw: &str,
    body: String,
    current_sg: Option<usize>,
    line_no: usize,
) -> Result<()> {
    let clean_target = unquote(target_raw.trim());
    if composite_ids.contains(&clean_target) {
        pending_notes.push(PendingNote {
            side,
            target_raw: clean_target,
            body,
            sg_at_stmt: current_sg,
            line_no,
        });
    } else {
        let target_idx =
            builder.ensure_state(&clean_target, None, None, None, current_sg, line_no)?;
        let note_sg = builder.st.nodes[target_idx].subgraph;
        builder.push_note_node(body, note_sg, Some((target_idx, side)), None, line_no)?;
    }
    Ok(())
}

struct PendingStateNoteBlock {
    attached: Option<(NoteSide, String)>,
    is_on_link: bool,
    start_line: usize,
    lines: Vec<String>,
}

/// Parses preprocessed PlantUML state diagram lines into [`ParsedStateDiagram`].
pub(crate) fn parse(
    lines: &[SourceLine],
    direction: Option<LayoutDirection>,
) -> Result<ParsedStateDiagram> {
    let composite_ids = collect_composite_ids(lines);
    let mut builder = StateBuilder::new(direction.unwrap_or(LayoutDirection::TopBottom));
    let mut frames: Vec<CompositeFrame> = Vec::new();
    let mut pending_note: Option<PendingStateNoteBlock> = None;
    let mut pending_notes: Vec<PendingNote> = Vec::new();
    let mut pending_transitions: Vec<PendingTransition> = Vec::new();

    for sl in lines {
        let trimmed = sl.text.trim();
        if trimmed.is_empty() {
            continue;
        }

        if let Some(mut note_blk) = pending_note.take() {
            let norm = trimmed
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_ascii_lowercase();
            if matches!(norm.as_str(), "end note" | "endnote") {
                let body = note_blk.lines.join("\n");
                if note_blk.is_on_link {
                    if let Some(last_tr) = pending_transitions.last_mut()
                        && !body.is_empty()
                    {
                        last_tr.label = Some(match &last_tr.label {
                            Some(existing) if !existing.is_empty() => format!("{existing}\n{body}"),
                            _ => body,
                        });
                    }
                } else if let Some((side, target_raw)) = note_blk.attached {
                    let current_sg = frames.last().map(|f| f.active_sg);
                    record_note_stmt(
                        &mut builder,
                        &composite_ids,
                        &mut pending_notes,
                        side,
                        &target_raw,
                        body,
                        current_sg,
                        note_blk.start_line,
                    )?;
                }
            } else {
                note_blk.lines.push(normalize_puml_label(trimmed));
                pending_note = Some(note_blk);
            }
            continue;
        }

        if trimmed == "}" {
            if frames.pop().is_none() {
                return Err(syntax_err(
                    sl.line_no,
                    "unexpected `}` with no matching composite `state ... {`",
                    "ensure every `state Name { ... }` block has a matching `}`",
                ));
            }
            continue;
        }

        if trimmed == "--" || trimmed == "||" {
            let depth = frames.len() + 1;
            let Some(top) = frames.last_mut() else {
                return Err(syntax_err(
                    sl.line_no,
                    format!(
                        "concurrent divider `{trimmed}` must appear inside a composite `state {{ ... }}`"
                    ),
                    "place `--` inside a composite state block to split concurrent regions",
                ));
            };
            check_nesting_diagram(
                "plantuml",
                Some(sl.line_no),
                depth,
                "PlantUML composite state",
            )?;
            if !top.has_concurrent_regions {
                charge_nodes_diagram("plantuml", Some(sl.line_no), 1, "PlantUML state")?;
                let r0_idx = builder.st.subgraphs.len();
                builder.st.subgraphs.push(StateSubgraph {
                    title: String::new(),
                    parent: Some(top.composite_sg),
                    concurrent_region: true,
                    region_index: 0,
                    inline_style: StyleProps::default(),
                });
                let old_sg = top.composite_sg;
                for node in &mut builder.st.nodes {
                    if node.subgraph == Some(old_sg) {
                        node.subgraph = Some(r0_idx);
                    }
                }
                for (i, sg) in builder.st.subgraphs.iter_mut().enumerate() {
                    if i != r0_idx && sg.parent == Some(old_sg) {
                        sg.parent = Some(r0_idx);
                    }
                }
                if let Some(s) = builder.st.region_starts.remove(&Some(old_sg)) {
                    builder.st.region_starts.insert(Some(r0_idx), s);
                }
                if let Some(e) = builder.st.region_ends.remove(&Some(old_sg)) {
                    builder.st.region_ends.insert(Some(r0_idx), e);
                }
                for tr in &mut pending_transitions {
                    if tr.sg_at_stmt == Some(old_sg) {
                        tr.sg_at_stmt = Some(r0_idx);
                    }
                }
                top.has_concurrent_regions = true;
                top.region_count = 1;
            }
            charge_nodes_diagram("plantuml", Some(sl.line_no), 1, "PlantUML state")?;
            let r_idx = builder.st.subgraphs.len();
            builder.st.subgraphs.push(StateSubgraph {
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
        let norm_ws = trimmed.split_whitespace().collect::<Vec<_>>().join(" ");
        if norm_ws.eq_ignore_ascii_case("hide empty description") {
            continue;
        }

        // `note ...`
        if let Some((side_opt, target_raw, body_opt, is_on_link)) = parse_note_header(trimmed) {
            if is_on_link {
                if let Some(body) = body_opt {
                    let msg = normalize_puml_label(body);
                    if let Some(last_tr) = pending_transitions.last_mut()
                        && !msg.is_empty()
                    {
                        last_tr.label = Some(match &last_tr.label {
                            Some(existing) if !existing.is_empty() => format!("{existing}\n{msg}"),
                            _ => msg,
                        });
                    }
                } else {
                    pending_note = Some(PendingStateNoteBlock {
                        attached: None,
                        is_on_link: true,
                        start_line: sl.line_no,
                        lines: Vec::new(),
                    });
                }
            } else if let Some(side) = side_opt {
                if let Some(body) = body_opt {
                    record_note_stmt(
                        &mut builder,
                        &composite_ids,
                        &mut pending_notes,
                        side,
                        target_raw,
                        normalize_puml_label(body),
                        current_sg,
                        sl.line_no,
                    )?;
                } else {
                    pending_note = Some(PendingStateNoteBlock {
                        attached: Some((side, target_raw.to_string())),
                        is_on_link: false,
                        start_line: sl.line_no,
                        lines: Vec::new(),
                    });
                }
            }
            continue;
        }

        // `state ...`
        if let Some(rest) = strip_kw_ci(trimmed, "state") {
            if let Some(before_brace) = rest.strip_suffix('{') {
                let (id, title, color) = parse_composite_header(before_brace, sl.line_no)?;
                check_nesting_diagram(
                    "plantuml",
                    Some(sl.line_no),
                    frames.len() + 1,
                    "PlantUML composite state",
                )?;
                charge_nodes_diagram("plantuml", Some(sl.line_no), 1, "PlantUML state")?;
                let sg_idx = builder.st.subgraphs.len();
                let mut inline_style = StyleProps::default();
                if let Some(c) = color {
                    inline_style.fill = Some(c);
                }
                builder.st.subgraph_map.insert(id, sg_idx);
                builder.st.subgraphs.push(StateSubgraph {
                    title,
                    parent: current_sg,
                    concurrent_region: false,
                    region_index: 0,
                    inline_style,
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

            // `state X : description`
            let (before_colon, desc_opt) = split_label_colon(rest);
            let (cleaned, stereo, color) = extract_stereo_and_color(before_colon);
            let kind = match stereo.as_deref().map(|s| s.to_ascii_lowercase()).as_deref() {
                Some("choice") => Some(StateKind::Choice),
                Some("fork") => Some(StateKind::Fork),
                Some("join") => Some(StateKind::Join),
                Some("start") => Some(StateKind::Start),
                Some("end") => Some(StateKind::End),
                _ => None,
            };

            let (id, label) = if let Some((lhs, rhs)) = split_as_alias(cleaned.trim()) {
                let lhs_q = lhs.starts_with('"') && lhs.ends_with('"');
                let rhs_q = rhs.starts_with('"') && rhs.ends_with('"');
                if rhs_q && !lhs_q {
                    (unquote(lhs), Some(normalize_puml_label(rhs)))
                } else {
                    (unquote(rhs), Some(normalize_puml_label(lhs)))
                }
            } else {
                let name = unquote(cleaned.trim());
                let lbl = if cleaned.trim().starts_with('"') {
                    Some(normalize_puml_label(cleaned.trim()))
                } else {
                    None
                };
                (name, lbl)
            };

            if id.is_empty() {
                return Err(syntax_err(
                    sl.line_no,
                    "expected state identifier after `state`",
                    "provide a state name such as `state Active` or `state \"Wait\" as wait`",
                ));
            }
            let idx = builder.ensure_state(&id, label, kind, color, current_sg, sl.line_no)?;
            if let Some(desc) = desc_opt
                && !desc.is_empty()
            {
                builder.st.nodes[idx]
                    .descriptions
                    .push(normalize_puml_label(desc));
            }
            continue;
        }

        // Transitions: `A --> B : event`
        if let Some(m) = find_transition_op(trimmed) {
            let lhs_raw = trimmed[..m.start].trim();
            let rhs_all = trimmed[m.end..].trim();
            let (rhs_raw, label_opt) = split_label_colon(rhs_all);
            if lhs_raw.is_empty() || rhs_raw.is_empty() {
                return Err(syntax_err(
                    sl.line_no,
                    format!("incomplete state transition `{trimmed}`"),
                    "specify both source and target states, e.g. `[*] --> Idle`",
                ));
            }
            let (lhs, rhs) = if m.reversed {
                (rhs_raw, lhs_raw)
            } else {
                (lhs_raw, rhs_raw)
            };
            charge_edges_diagram("plantuml", Some(sl.line_no), 1, "PlantUML transition")?;
            pending_transitions.push(PendingTransition {
                lhs: lhs.to_string(),
                rhs: rhs.to_string(),
                label: label_opt
                    .filter(|l| !l.is_empty())
                    .map(normalize_puml_label),
                dashed: m.dashed,
                sg_at_stmt: current_sg,
                line_no: sl.line_no,
            });
            continue;
        }

        // State description line: `Idle : entry / reset`
        let (head, desc_opt) = split_label_colon(trimmed);
        if let Some(desc) = desc_opt
            && !head.is_empty()
            && (!head.contains(char::is_whitespace)
                || (head.starts_with('"') && head.ends_with('"')))
        {
            let clean_head = unquote(head);
            if let Some(&sg_idx) = builder.st.subgraph_map.get(&clean_head) {
                if !desc.is_empty() {
                    let subtitle = normalize_puml_label(desc);
                    if builder.st.subgraphs[sg_idx].title == clean_head {
                        builder.st.subgraphs[sg_idx].title = format!("{clean_head}: {subtitle}");
                    } else {
                        builder.st.subgraphs[sg_idx].title =
                            format!("{}\n{}", builder.st.subgraphs[sg_idx].title, subtitle);
                    }
                }
            } else {
                let idx =
                    builder.ensure_state(&clean_head, None, None, None, current_sg, sl.line_no)?;
                if !desc.is_empty() {
                    builder.st.nodes[idx]
                        .descriptions
                        .push(normalize_puml_label(desc));
                }
            }
            continue;
        }

        return Err(syntax_err(
            sl.line_no,
            format!("unrecognized PlantUML state diagram statement `{trimmed}`"),
            "expected a transition (`[*] --> Idle`), `state` declaration, `--` concurrent divider, or `note`",
        ));
    }

    if let Some(note_blk) = pending_note {
        return Err(syntax_err(
            note_blk.start_line,
            "unclosed `note` block (missing `end note`)",
            "close the multiline note with `end note`",
        ));
    }
    if let Some(frame) = frames.last() {
        return Err(syntax_err(
            frame.open_line,
            "unclosed composite `state` block (missing `}`)",
            "close the composite state with `}`",
        ));
    }

    // Pass 2: resolve composite endpoints and composite note attachments.
    for tr in pending_transitions {
        let from = builder.resolve_endpoint(&tr.lhs, true, tr.sg_at_stmt, tr.line_no)?;
        let to = builder.resolve_endpoint(&tr.rhs, false, tr.sg_at_stmt, tr.line_no)?;
        builder.st.edges.push(StateEdge {
            from,
            to,
            label: tr.label,
            dashed: tr.dashed,
        });
    }
    for pn in pending_notes {
        if let Some(sg_idx) = builder.resolve_subgraph(&pn.target_raw) {
            let parent_sg = builder.st.subgraphs[sg_idx].parent;
            builder.push_note_node(
                pn.body,
                parent_sg,
                None,
                Some((sg_idx, pn.side)),
                pn.line_no,
            )?;
        } else {
            let target_idx = builder.ensure_state(
                &pn.target_raw,
                None,
                None,
                None,
                pn.sg_at_stmt,
                pn.line_no,
            )?;
            let note_sg = builder.st.nodes[target_idx].subgraph;
            builder.push_note_node(
                pn.body,
                note_sg,
                Some((target_idx, pn.side)),
                None,
                pn.line_no,
            )?;
        }
    }

    if builder.st.nodes.is_empty() && builder.st.subgraphs.is_empty() {
        return Err(syntax_err(
            lines.first().map_or(1, |l| l.line_no),
            "PlantUML state diagram has no states",
            "add at least one state or transition such as `[*] --> Idle`",
        ));
    }

    Ok(builder.st)
}

pub(crate) fn render(
    chart: &PlantUmlChart,
    theme_name: &str,
    prep: &Preprocessed,
) -> Result<(Canvas, f32, f32)> {
    let mut st = parse(&prep.lines, prep.skinparam.direction)?;
    if st.title.is_none() {
        st.title = prep.title.clone();
    }
    let (theme, palette) = chart.resolve_theme_and_palette(theme_name, &prep.skinparam);
    let font_family = chart.resolved_font_family(&theme);
    let ctx = chart.diagram_context(&theme, &palette, &font_family);
    diag_state::render(&ctx, &mut st)
}
