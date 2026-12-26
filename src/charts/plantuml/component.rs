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

//! PlantUML component, deployment, and use-case diagram parser lowering into
//! [`diagram::flowchart::ParsedFlowchart`].

use std::collections::HashMap;

use super::super::canvas::Canvas;
use super::super::color::Color;
use super::super::diagram::draw::{EdgeMarker, EdgeStroke, NodeShape};
use super::super::diagram::flowchart as diag_fc;
use super::super::diagram::flowchart::{
    Endpoint, FcEdge, FcNode, FcSubgraph, FlowchartOptions, ParsedFlowchart,
};
use super::super::diagram::layout::{EdgeRouting, LayoutDirection};
use super::super::diagram::style::StyleProps;
use super::super::error::Result;
use super::super::limits::{charge_edges_diagram, charge_nodes_diagram, check_nesting_diagram};
use super::PlantUmlChart;
use super::preprocess::{
    Preprocessed, SourceLine, extract_stereo_and_color, normalize_puml_label, split_as_alias,
    strip_kw_ci, syntax_err, unquote,
};

#[derive(Clone, Copy)]
enum Scope {
    Subgraph { idx: usize, open_line: usize },
    Together { open_line: usize },
}

struct CompBuilder {
    fc: ParsedFlowchart,
    node_aliases: HashMap<String, usize>,
    sg_aliases: HashMap<String, usize>,
    next_note_id: usize,
}

impl CompBuilder {
    fn new(direction: LayoutDirection) -> Self {
        Self {
            fc: ParsedFlowchart {
                title: None,
                direction,
                nodes: Vec::new(),
                node_map: HashMap::new(),
                edges: Vec::new(),
                subgraphs: Vec::new(),
                subgraph_map: HashMap::new(),
                class_defs: HashMap::new(),
                link_styles: Vec::new(),
                links: HashMap::new(),
            },
            node_aliases: HashMap::new(),
            sg_aliases: HashMap::new(),
            next_note_id: 0,
        }
    }

    #[cfg_attr(not(feature = "d2"), allow(clippy::needless_update))]
    fn ensure_node(
        &mut self,
        raw_id: &str,
        label: Option<String>,
        shape: Option<NodeShape>,
        color: Option<Color>,
        current_sg: Option<usize>,
        line_no: usize,
    ) -> Result<usize> {
        let id = unquote(raw_id.trim());
        let idx = if let Some(&existing) = self
            .fc
            .node_map
            .get(&id)
            .or_else(|| self.node_aliases.get(&id))
        {
            existing
        } else {
            charge_nodes_diagram("plantuml", Some(line_no), 1, "PlantUML component")?;
            let new_idx = self.fc.nodes.len();
            self.fc.node_map.insert(id.clone(), new_idx);
            self.fc.nodes.push(FcNode {
                id: id.clone(),
                label: label.clone(),
                shape,
                subgraph: current_sg,
                classes: Vec::new(),
                inline_style: StyleProps::default(),
                ..Default::default()
            });
            new_idx
        };

        let n = &mut self.fc.nodes[idx];
        if let Some(l) = label {
            self.node_aliases.entry(l.clone()).or_insert(idx);
            n.label = Some(l);
        }
        if let Some(s) = shape {
            n.shape = Some(s);
        }
        if let Some(c) = color {
            n.inline_style.fill = Some(c);
        }
        if n.subgraph.is_none() && current_sg.is_some() {
            n.subgraph = current_sg;
        }
        Ok(idx)
    }

    fn resolve_token(
        &mut self,
        raw: &str,
        current_sg: Option<usize>,
        line_no: usize,
    ) -> Result<Endpoint> {
        let (id, label, shape, color) = parse_inline_node_token(raw, line_no)?;
        if shape.is_none()
            && let Some(&sg_idx) = self
                .fc
                .subgraph_map
                .get(&id)
                .or_else(|| self.sg_aliases.get(&id))
        {
            return Ok(Endpoint::Subgraph(sg_idx));
        }
        let idx = self.ensure_node(&id, label, shape, color, current_sg, line_no)?;
        Ok(Endpoint::Node(idx))
    }
}

type InlineCompToken = (String, Option<String>, Option<NodeShape>, Option<Color>);

struct PendingCompNoteBlock {
    target: Option<String>,
    float_alias: Option<String>,
    is_on_link: bool,
    start_line: usize,
    lines: Vec<String>,
}

fn parse_inline_node_token(raw: &str, line_no: usize) -> Result<InlineCompToken> {
    let (cleaned, stereo, color) = extract_stereo_and_color(raw.trim());
    let s = cleaned.trim();
    if s.is_empty() {
        return Err(syntax_err(
            line_no,
            "expected component or use-case node identifier",
            "specify a node such as `[Service]`, `(UseCase)`, `:Actor:`, or `ID`",
        ));
    }

    // Handle `[Name] as Alias` or `(Name) as Alias` or `:Name: as Alias` or `"Name" as Alias`.
    if let Some((lhs, rhs)) = split_as_alias(s) {
        let (disp, shape_opt) = unwrap_shape_delims(lhs);
        let lhs_q = lhs.starts_with('"') && lhs.ends_with('"');
        let rhs_q = rhs.starts_with('"') && rhs.ends_with('"');
        if rhs_q && !lhs_q && shape_opt.is_none() {
            let (r_disp, r_shape) = unwrap_shape_delims(rhs);
            let lbl = append_stereo(r_disp, stereo);
            return Ok((unquote(lhs), Some(lbl), r_shape, color));
        }
        let lbl = append_stereo(disp, stereo);
        return Ok((unquote(rhs), Some(lbl), shape_opt, color));
    }

    // Handle `() "Interface"` or `() Interface`.
    if let Some(after_lollipop) = s.strip_prefix("()")
        && (after_lollipop.is_empty() || after_lollipop.starts_with(char::is_whitespace))
    {
        let rest = after_lollipop.trim();
        let name = if rest.is_empty() {
            "Interface".to_string()
        } else {
            normalize_puml_label(rest)
        };
        let lbl = append_stereo(name.clone(), stereo);
        return Ok((name, Some(lbl), Some(NodeShape::Circle), color));
    }

    let (inner, shape_opt) = unwrap_shape_delims(s);
    if let Some(shape) = shape_opt {
        let lbl = append_stereo(inner.clone(), stereo);
        return Ok((inner, Some(lbl), Some(shape), color));
    }

    let id = unquote(s);
    let lbl = if s.starts_with('"') || stereo.is_some() {
        Some(append_stereo(normalize_puml_label(s), stereo))
    } else {
        None
    };
    Ok((id, lbl, None, color))
}

fn append_stereo(label: String, stereo: Option<String>) -> String {
    match stereo {
        Some(st) if !st.is_empty() => format!("«{st}»\n{label}"),
        _ => label,
    }
}

fn unwrap_shape_delims(raw: &str) -> (String, Option<NodeShape>) {
    let t = raw.trim();
    if t.starts_with('[') && t.ends_with(']') && t.len() >= 2 {
        return (
            normalize_puml_label(&t[1..t.len() - 1]),
            Some(NodeShape::Subroutine),
        );
    }
    if t.starts_with('(') && t.ends_with(')') && t.len() >= 2 {
        let inner = t[1..t.len() - 1].trim();
        if let Some(after_lol) = inner.strip_prefix("()") {
            return (normalize_puml_label(after_lol), Some(NodeShape::Circle));
        }
        return (normalize_puml_label(inner), Some(NodeShape::Stadium));
    }
    if t.starts_with(':') && t.ends_with(':') && t.len() >= 2 {
        return (
            normalize_puml_label(&t[1..t.len() - 1]),
            Some(NodeShape::Stadium),
        );
    }
    (normalize_puml_label(t), None)
}

fn parse_keyword_decl(
    rest: &str,
    default_shape: NodeShape,
    line_no: usize,
) -> Result<(String, String, NodeShape, Option<Color>)> {
    let (cleaned, stereo, color) = extract_stereo_and_color(rest);
    let r = cleaned.trim();
    if r.is_empty() {
        return Err(syntax_err(
            line_no,
            "expected element name in declaration",
            "provide a name such as `component Auth` or `database \"User DB\" as db`",
        ));
    }

    if let Some((lhs, rhs)) = split_as_alias(r) {
        let lhs_q = lhs.starts_with('"') && lhs.ends_with('"');
        let rhs_q = rhs.starts_with('"') && rhs.ends_with('"');
        let (lhs_name, lhs_shape) = unwrap_shape_delims(lhs);
        let (rhs_name, rhs_shape) = unwrap_shape_delims(rhs);
        if rhs_q && !lhs_q && lhs_shape.is_none() {
            let lbl = append_stereo(rhs_name, stereo);
            return Ok((lhs_name, lbl, rhs_shape.unwrap_or(default_shape), color));
        }
        let lbl = append_stereo(lhs_name, stereo);
        return Ok((rhs_name, lbl, lhs_shape.unwrap_or(default_shape), color));
    }

    let (name, inner_shape) = unwrap_shape_delims(r);
    let lbl = append_stereo(name.clone(), stereo);
    Ok((name, lbl, inner_shape.unwrap_or(default_shape), color))
}

fn split_label_colon(raw: &str) -> (&str, Option<&str>) {
    let mut in_quotes = false;
    let mut escaped = false;
    let mut bracket = 0i32;
    let mut paren = 0i32;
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
        match ch {
            '"' => in_quotes = true,
            '[' => bracket += 1,
            ']' => bracket = (bracket - 1).max(0),
            '(' => paren += 1,
            ')' => paren = (paren - 1).max(0),
            ':' if bracket == 0 && paren == 0 && !raw[i..].starts_with("::") => {
                // Skip `:Actor:` colon pairs on the LHS before arrow.
                return (raw[..i].trim(), Some(raw[i + 1..].trim()));
            }
            _ => {}
        }
    }
    (raw.trim(), None)
}

#[derive(Clone, Copy)]
struct MatchedLink {
    start: usize,
    end: usize,
    stroke: EdgeStroke,
    start_marker: EdgeMarker,
    end_marker: EdgeMarker,
    swap_dir: bool,
}

fn find_component_link(line: &str) -> Option<MatchedLink> {
    let mut in_quotes = false;
    let mut escaped = false;
    let mut bracket = 0i32;
    let mut paren = 0i32;
    let mut colon_actor = false;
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
        if ch == '[' && !line[i..].starts_with("[-") {
            bracket += 1;
            i += 1;
            continue;
        }
        if ch == ']' && bracket > 0 {
            bracket -= 1;
            i += 1;
            continue;
        }
        if ch == '(' && !line[i..].starts_with("()") {
            paren += 1;
            i += 1;
            continue;
        }
        if ch == ')' && paren > 0 {
            paren -= 1;
            i += 1;
            continue;
        }
        if ch == ':' && bracket == 0 && paren == 0 {
            if colon_actor {
                colon_actor = false;
                i += 1;
                continue;
            }
            // Check if this `:` opens `:Actor:` before an arrow.
            if (i == 0 || line[..i].ends_with(char::is_whitespace)) && line[i + 1..].contains(':') {
                colon_actor = true;
                i += 1;
                continue;
            }
            break;
        }

        if bracket == 0
            && paren == 0
            && !colon_actor
            && (ch == '-'
                || ch == '.'
                || (ch == '<' && (line[i..].starts_with("<-") || line[i..].starts_with("<.")))
                || (ch == '(' && line[i..].starts_with("()-")))
        {
            let mut j = i;
            let mut left_arrow = false;
            let mut right_arrow = false;
            let mut left_lol = false;
            let mut right_lol = false;
            let mut has_dot = false;
            let mut is_thick = false;
            let mut is_hidden = false;
            let mut has_up = false;

            if line[j..].starts_with("()") {
                left_lol = true;
                j += 2;
            } else if line[j..].starts_with('<') {
                left_arrow = true;
                j += 1;
            }

            let stem_start = j;
            let mut stem_chars = 0usize;
            while j < bytes.len() {
                let tail = &line[j..];
                if tail.starts_with('-') {
                    stem_chars += 1;
                    j += 1;
                } else if tail.starts_with('.') {
                    has_dot = true;
                    stem_chars += 1;
                    j += 1;
                } else if tail.starts_with('[')
                    && j > stem_start
                    && let Some(end) = tail.find(']')
                {
                    let inner = tail[1..end].to_ascii_lowercase();
                    if inner.contains("dashed") || inner.contains("dotted") {
                        has_dot = true;
                    }
                    if inner.contains("bold") {
                        is_thick = true;
                    }
                    if inner.contains("hidden") {
                        is_hidden = true;
                    }
                    j += end + 1;
                } else if tail.starts_with("(0)") && j > stem_start {
                    j += 3;
                } else if (tail.starts_with("(0-") || tail.starts_with("0)-")) && j > stem_start {
                    j += 2;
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

            if j > stem_start {
                if line[j..].starts_with("()") {
                    right_lol = true;
                    j += 2;
                } else if line[j..].starts_with('>') {
                    right_arrow = true;
                    j += 1;
                }
            }

            let single_spaced_link = stem_chars == 1
                && (i > 0
                    && (line[..i].ends_with(char::is_whitespace)
                        || line[..i].ends_with(']')
                        || line[..i].ends_with(')')
                        || line[..i].ends_with('"')))
                && (j < line.len()
                    && (line[j..].starts_with(char::is_whitespace)
                        || line[j..].starts_with('[')
                        || line[j..].starts_with('(')
                        || line[j..].starts_with('"')));

            let valid = (stem_chars >= 2
                || single_spaced_link
                || left_arrow
                || right_arrow
                || left_lol
                || right_lol)
                && j > stem_start
                && (i == 0
                    || line[..i].ends_with(char::is_whitespace)
                    || line[..i].ends_with(']')
                    || line[..i].ends_with(')')
                    || line[..i].ends_with('"')
                    || line[..i].ends_with(':'))
                && (j >= line.len()
                    || line[j..].starts_with(char::is_whitespace)
                    || line[j..].starts_with('[')
                    || line[j..].starts_with('(')
                    || line[j..].starts_with('"')
                    || line[j..].starts_with(':'));

            if valid {
                let stroke = if is_hidden {
                    EdgeStroke::Invisible
                } else if has_dot {
                    EdgeStroke::Dotted
                } else if is_thick {
                    EdgeStroke::Thick
                } else {
                    EdgeStroke::Solid
                };
                let start_marker = if left_lol {
                    EdgeMarker::Lollipop
                } else if left_arrow {
                    EdgeMarker::Arrow
                } else {
                    EdgeMarker::None
                };
                let end_marker = if right_lol {
                    EdgeMarker::Lollipop
                } else if right_arrow {
                    EdgeMarker::Arrow
                } else {
                    EdgeMarker::None
                };
                let swap_dir = (left_arrow && !right_arrow) || has_up;
                return Some(MatchedLink {
                    start: i,
                    end: j,
                    stroke,
                    start_marker,
                    end_marker,
                    swap_dir,
                });
            }

            i = j.max(i + 1);
            continue;
        }
        i += ch.len_utf8();
    }
    None
}

fn split_edge_label_colon(after_arrow: &str) -> (&str, Option<String>) {
    let mut in_quotes = false;
    let mut escaped = false;
    let mut bracket = 0i32;
    let mut paren = 0i32;
    let mut in_colon_actor = false;

    for (i, ch) in after_arrow.char_indices() {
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
        match ch {
            '"' => in_quotes = true,
            '[' => bracket += 1,
            ']' => bracket = (bracket - 1).max(0),
            '(' => paren += 1,
            ')' => paren = (paren - 1).max(0),
            ':' if bracket == 0 && paren == 0 => {
                if in_colon_actor {
                    in_colon_actor = false;
                    continue;
                }
                let before = after_arrow[..i].trim();
                if before.is_empty() && after_arrow[i + 1..].contains(':') {
                    in_colon_actor = true;
                    continue;
                }
                let lbl = normalize_puml_label(&after_arrow[i + 1..]);
                return (before, (!lbl.is_empty()).then_some(lbl));
            }
            _ => {}
        }
    }
    (after_arrow.trim(), None)
}

fn parse_note_header(trimmed: &str) -> Option<(Option<&str>, Option<&str>, bool)> {
    let rest = strip_kw_ci(trimmed, "note")?;
    if let Some(after_on) = strip_kw_ci(rest, "on")
        && let Some(after_link) = strip_kw_ci(after_on, "link")
    {
        if let Some((_, body)) = after_link.split_once(':') {
            return Some((None, Some(body.trim()), true));
        }
        return Some((None, None, true));
    }
    let after_side = strip_kw_ci(rest, "left")
        .or_else(|| strip_kw_ci(rest, "right"))
        .or_else(|| strip_kw_ci(rest, "top"))
        .or_else(|| strip_kw_ci(rest, "bottom"))?;
    let after_of = strip_kw_ci(after_side, "of")?;
    let (target, body) = split_label_colon(after_of);
    Some((Some(target.trim()), body, false))
}

fn keyword_shape(kw: &str) -> Option<NodeShape> {
    match kw {
        "component" => Some(NodeShape::Subroutine),
        "interface" => Some(NodeShape::Circle),
        "node" | "folder" | "frame" | "package" | "rectangle" => Some(NodeShape::Rect),
        "cloud" | "usecase" | "usecase/" | "actor" | "person" => Some(NodeShape::Stadium),
        "database" | "storage" => Some(NodeShape::Cylinder),
        "artifact" | "file" => Some(NodeShape::Doc),
        "card" | "agent" | "boundary" | "control" | "entity" => Some(NodeShape::Rounded),
        "hexagon" => Some(NodeShape::Hexagon),
        "stack" | "collections" => Some(NodeShape::Docs),
        "queue" => Some(NodeShape::Delay),
        _ => None,
    }
}

/// Parses PlantUML component, deployment, and use-case lines into [`ParsedFlowchart`].
#[cfg_attr(not(feature = "d2"), allow(clippy::needless_update))]
pub(crate) fn parse(
    lines: &[SourceLine],
    direction: Option<LayoutDirection>,
) -> Result<ParsedFlowchart> {
    let mut b = CompBuilder::new(direction.unwrap_or(LayoutDirection::TopBottom));
    let mut scopes: Vec<Scope> = Vec::new();
    let mut pending_note: Option<PendingCompNoteBlock> = None;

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
                    if let Some(last_e) = b.fc.edges.last_mut()
                        && !body.is_empty()
                    {
                        last_e.label = Some(match &last_e.label {
                            Some(existing) if !existing.is_empty() => format!("{existing}\n{body}"),
                            _ => body,
                        });
                    }
                } else {
                    let current_sg = scopes.iter().rev().find_map(|s| match *s {
                        Scope::Subgraph { idx, .. } => Some(idx),
                        Scope::Together { .. } => None,
                    });
                    let note_id = note_blk.float_alias.unwrap_or_else(|| {
                        let id = format!("__comp_note_{}", b.next_note_id);
                        b.next_note_id += 1;
                        id
                    });
                    let n_idx = b.ensure_node(
                        &note_id,
                        Some(body),
                        Some(NodeShape::Doc),
                        None,
                        current_sg,
                        note_blk.start_line,
                    )?;
                    if let Some(target_raw) = note_blk.target {
                        let target_ep =
                            b.resolve_token(&target_raw, current_sg, note_blk.start_line)?;
                        charge_edges_diagram("plantuml", Some(sl.line_no), 1, "PlantUML relation")?;
                        b.fc.edges.push(FcEdge {
                            from: Endpoint::Node(n_idx),
                            to: target_ep,
                            stroke: EdgeStroke::Dotted,
                            start_marker: EdgeMarker::None,
                            end_marker: EdgeMarker::None,
                            label: None,
                            min_len: 1,
                            ..Default::default()
                        });
                    }
                }
            } else {
                note_blk.lines.push(normalize_puml_label(trimmed));
                pending_note = Some(note_blk);
            }
            continue;
        }

        if trimmed == "}" {
            if scopes.pop().is_none() {
                return Err(syntax_err(
                    sl.line_no,
                    "unexpected `}` without matching `{`",
                    "ensure every container block (`package {`, `node {`, `cloud {`) has a matching `{`",
                ));
            }
            continue;
        }

        let current_sg = scopes.iter().rev().find_map(|s| match *s {
            Scope::Subgraph { idx, .. } => Some(idx),
            Scope::Together { .. } => None,
        });

        let norm_ws = trimmed.split_whitespace().collect::<Vec<_>>().join(" ");
        let lower = norm_ws.to_ascii_lowercase();
        if lower.starts_with("hide ") || lower.starts_with("show ") {
            continue;
        }

        // `together {`
        if let Some(rest) = strip_kw_ci(trimmed, "together")
            && rest.trim_start().starts_with('{')
        {
            check_nesting_diagram(
                "plantuml",
                Some(sl.line_no),
                scopes.len() + 1,
                "PlantUML package",
            )?;
            scopes.push(Scope::Together {
                open_line: sl.line_no,
            });
            continue;
        }

        // Notes
        if let Some((target_opt, body_opt, is_on_link)) = parse_note_header(trimmed) {
            if is_on_link {
                if let Some(body) = body_opt {
                    let msg = normalize_puml_label(body);
                    if let Some(last_e) = b.fc.edges.last_mut()
                        && !msg.is_empty()
                    {
                        last_e.label = Some(match &last_e.label {
                            Some(existing) if !existing.is_empty() => format!("{existing}\n{msg}"),
                            _ => msg,
                        });
                    }
                } else {
                    pending_note = Some(PendingCompNoteBlock {
                        target: None,
                        float_alias: None,
                        is_on_link: true,
                        start_line: sl.line_no,
                        lines: Vec::new(),
                    });
                }
            } else if let Some(body) = body_opt {
                let note_id = format!("__comp_note_{}", b.next_note_id);
                b.next_note_id += 1;
                let n_idx = b.ensure_node(
                    &note_id,
                    Some(normalize_puml_label(body)),
                    Some(NodeShape::Doc),
                    None,
                    current_sg,
                    sl.line_no,
                )?;
                if let Some(target_raw) = target_opt {
                    let target_ep = b.resolve_token(target_raw, current_sg, sl.line_no)?;
                    charge_edges_diagram("plantuml", Some(sl.line_no), 1, "PlantUML relation")?;
                    b.fc.edges.push(FcEdge {
                        from: Endpoint::Node(n_idx),
                        to: target_ep,
                        stroke: EdgeStroke::Dotted,
                        start_marker: EdgeMarker::None,
                        end_marker: EdgeMarker::None,
                        label: None,
                        min_len: 1,
                        ..Default::default()
                    });
                }
            } else {
                pending_note = Some(PendingCompNoteBlock {
                    target: target_opt.map(str::to_string),
                    float_alias: None,
                    is_on_link: false,
                    start_line: sl.line_no,
                    lines: Vec::new(),
                });
            }
            continue;
        }
        if let Some(rest) = strip_kw_ci(trimmed, "note") {
            if let Some((body_raw, alias_raw)) = split_as_alias(rest) {
                let alias = unquote(alias_raw);
                b.ensure_node(
                    &alias,
                    Some(normalize_puml_label(body_raw)),
                    Some(NodeShape::Doc),
                    None,
                    current_sg,
                    sl.line_no,
                )?;
                continue;
            }
            if let Some(alias_raw) = strip_kw_ci(rest, "as") {
                pending_note = Some(PendingCompNoteBlock {
                    target: None,
                    float_alias: Some(unquote(alias_raw)),
                    is_on_link: false,
                    start_line: sl.line_no,
                    lines: Vec::new(),
                });
                continue;
            }
        }

        // Check keyword-prefixed container or element declarations.
        let mut matched_kw = None;
        for kw in [
            "component",
            "interface",
            "usecase/",
            "usecase",
            "database",
            "storage",
            "package",
            "rectangle",
            "folder",
            "frame",
            "cloud",
            "node",
            "artifact",
            "card",
            "agent",
            "hexagon",
            "stack",
            "file",
            "queue",
            "collections",
            "boundary",
            "control",
            "entity",
            "actor",
            "person",
        ] {
            if let Some(rest) = strip_kw_ci(trimmed, kw) {
                matched_kw = Some((kw, rest));
                break;
            }
        }

        if let Some((kw, rest)) = matched_kw {
            if let Some(before_brace) = rest.strip_suffix('{') {
                let (id, title, _shape, color) = parse_keyword_decl(
                    before_brace,
                    keyword_shape(kw).unwrap_or(NodeShape::Rect),
                    sl.line_no,
                )?;
                check_nesting_diagram(
                    "plantuml",
                    Some(sl.line_no),
                    scopes.len() + 1,
                    "PlantUML package",
                )?;
                charge_nodes_diagram("plantuml", Some(sl.line_no), 1, "PlantUML component")?;
                let sg_idx = b.fc.subgraphs.len();
                let mut style = StyleProps::default();
                if let Some(c) = color {
                    style.fill = Some(c);
                }
                b.fc.subgraph_map.insert(id.clone(), sg_idx);
                b.sg_aliases.entry(title.clone()).or_insert(sg_idx);
                b.fc.subgraphs.push(FcSubgraph {
                    id,
                    title,
                    parent: current_sg,
                    inline_style: style,
                    direction: None,
                    ..Default::default()
                });
                scopes.push(Scope::Subgraph {
                    idx: sg_idx,
                    open_line: sl.line_no,
                });
                continue;
            }
            // Also guard against `component [A] --> [B]` accidentally matching `component` if
            // someone ever named a node starting with a keyword (unlikely, but checking link first? No, `component` never starts an edge without `-->`).
            if find_component_link(rest).is_none() {
                let (id, label, shape, color) = parse_keyword_decl(
                    rest,
                    keyword_shape(kw).unwrap_or(NodeShape::Rect),
                    sl.line_no,
                )?;
                b.ensure_node(&id, Some(label), Some(shape), color, current_sg, sl.line_no)?;
                continue;
            }
        }

        // Edge / relationship line: `[A] --> [B] : label` or `:User: --> (Login)`
        if let Some(m) = find_component_link(trimmed) {
            let lhs_raw = trimmed[..m.start].trim();
            let rhs_all = trimmed[m.end..].trim();
            let (rhs_raw, label) = split_edge_label_colon(rhs_all);
            if lhs_raw.is_empty() || rhs_raw.is_empty() {
                return Err(syntax_err(
                    sl.line_no,
                    format!("incomplete component link `{trimmed}`"),
                    "specify both source and target nodes, e.g. `[API] --> [DB]`",
                ));
            }
            let lhs_ep = b.resolve_token(lhs_raw, current_sg, sl.line_no)?;
            let rhs_ep = b.resolve_token(rhs_raw, current_sg, sl.line_no)?;
            let (from, to, start_marker, end_marker) = if m.swap_dir {
                (rhs_ep, lhs_ep, m.end_marker, m.start_marker)
            } else {
                (lhs_ep, rhs_ep, m.start_marker, m.end_marker)
            };
            charge_edges_diagram("plantuml", Some(sl.line_no), 1, "PlantUML relation")?;
            b.fc.edges.push(FcEdge {
                from,
                to,
                stroke: m.stroke,
                start_marker,
                end_marker,
                label,
                min_len: 1,
                ..Default::default()
            });
            continue;
        }

        // Standalone `[Comp]`, `(UseCase)`, `:Actor:`, `() "Interface"`
        if trimmed.starts_with('[')
            || trimmed.starts_with('(')
            || (trimmed.starts_with(':') && trimmed[1..].contains(':'))
        {
            let (id, label, shape, color) = parse_inline_node_token(trimmed, sl.line_no)?;
            b.ensure_node(&id, label, shape, color, current_sg, sl.line_no)?;
            continue;
        }

        return Err(syntax_err(
            sl.line_no,
            format!("unrecognized PlantUML component/deployment statement `{trimmed}`"),
            "expected `[Component]`, `(UseCase)`, `:Actor:`, `node`/`cloud`/`database`/`package`, or a link (`-->`, `..>`)",
        ));
    }

    if let Some(note_blk) = pending_note {
        return Err(syntax_err(
            note_blk.start_line,
            "unclosed `note` block (missing `end note`)",
            "close the multiline note with `end note`",
        ));
    }
    if let Some(scope) = scopes.last() {
        let open_line = match *scope {
            Scope::Subgraph { open_line, .. } | Scope::Together { open_line } => open_line,
        };
        return Err(syntax_err(
            open_line,
            "unclosed container block (missing `}`)",
            "add a closing `}` to match `{`",
        ));
    }
    if b.fc.nodes.is_empty() && b.fc.subgraphs.is_empty() {
        return Err(syntax_err(
            lines.first().map_or(1, |l| l.line_no),
            "PlantUML component diagram has no elements",
            "add at least one component, actor, use case, or link",
        ));
    }

    Ok(b.fc)
}

pub(crate) fn render(
    chart: &PlantUmlChart,
    theme_name: &str,
    prep: &Preprocessed,
) -> Result<(Canvas, f32, f32)> {
    let mut fc = parse(&prep.lines, prep.skinparam.direction)?;
    if fc.title.is_none() {
        fc.title = prep.title.clone();
    }
    let ctx = chart.prepare_context(theme_name, &prep.skinparam, None);
    let options = FlowchartOptions {
        font_size: prep.skinparam.default_font_size,
        routing: EdgeRouting::Orthogonal,
        node_spacing: None,
        rank_spacing: None,
        ..Default::default()
    };
    diag_fc::render(&ctx, &fc, &options)
}
