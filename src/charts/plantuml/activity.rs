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

//! PlantUML modern activity diagram parser lowering into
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
    Preprocessed, SourceLine, normalize_puml_label, parse_puml_color, strip_kw_ci, syntax_err,
};

#[derive(Clone, Debug)]
struct Tail {
    node: usize,
    label: Option<String>,
    dotted: bool,
}

enum CtrlFrame {
    If {
        open_line: usize,
        diamond: usize,
        false_label: Option<String>,
        has_else: bool,
        exit_tails: Vec<Tail>,
    },
    While {
        open_line: usize,
        diamond: usize,
    },
    Repeat {
        open_line: usize,
        entry_node: Option<usize>,
    },
    Fork {
        open_line: usize,
        fork_node: Option<usize>,
        incoming: Vec<Tail>,
        branches: Vec<Vec<Tail>>,
        is_split: bool,
    },
}

struct ActivityBuilder {
    fc: ParsedFlowchart,
    swimlanes: HashMap<String, usize>,
    current_swimlane: Option<usize>,
    partitions: Vec<(usize, usize)>, // (sg_idx, open_line)
    tails: Vec<Tail>,
    ctrl: Vec<CtrlFrame>,
    last_node: Option<usize>,
    next_id: usize,
}

impl ActivityBuilder {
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
            swimlanes: HashMap::new(),
            current_swimlane: None,
            partitions: Vec::new(),
            tails: Vec::new(),
            ctrl: Vec::new(),
            last_node: None,
            next_id: 0,
        }
    }

    fn current_sg(&self) -> Option<usize> {
        self.partitions
            .last()
            .map(|&(sg, _)| sg)
            .or(self.current_swimlane)
    }

    fn next_nesting_depth(&self) -> usize {
        self.partitions.len() + self.ctrl.len() + usize::from(self.current_swimlane.is_some()) + 1
    }

    #[cfg_attr(not(feature = "d2"), allow(clippy::needless_update))]
    fn push_node(
        &mut self,
        prefix: &str,
        label: String,
        shape: NodeShape,
        color: Option<Color>,
        line_no: usize,
    ) -> Result<usize> {
        charge_nodes_diagram("plantuml", Some(line_no), 1, "PlantUML activity node")?;
        let idx = self.fc.nodes.len();
        let id = format!("__act_{prefix}_{}", self.next_id);
        self.next_id += 1;
        let mut style = StyleProps::default();
        if let Some(c) = color {
            style.fill = Some(c);
        }
        self.fc.node_map.insert(id.clone(), idx);
        self.fc.nodes.push(FcNode {
            id,
            label: Some(label),
            shape: Some(shape),
            subgraph: self.current_sg(),
            classes: Vec::new(),
            inline_style: style,
            ..Default::default()
        });
        Ok(idx)
    }

    fn push_edge(&mut self, line_no: usize, edge: FcEdge) -> Result<()> {
        charge_edges_diagram("plantuml", Some(line_no), 1, "PlantUML activity edge")?;
        self.fc.edges.push(edge);
        Ok(())
    }

    #[cfg_attr(not(feature = "d2"), allow(clippy::needless_update))]
    fn connect_tails(&mut self, to_idx: usize, line_no: usize) -> Result<()> {
        for tail in std::mem::take(&mut self.tails) {
            self.push_edge(
                line_no,
                FcEdge {
                    from: Endpoint::Node(tail.node),
                    to: Endpoint::Node(to_idx),
                    stroke: if tail.dotted {
                        EdgeStroke::Dotted
                    } else {
                        EdgeStroke::Solid
                    },
                    start_marker: EdgeMarker::None,
                    end_marker: EdgeMarker::Arrow,
                    label: tail.label,
                    min_len: 1,
                    ..Default::default()
                },
            )?;
        }
        self.record_repeat_entry(to_idx);
        self.last_node = Some(to_idx);
        self.tails.push(Tail {
            node: to_idx,
            label: None,
            dotted: false,
        });
        Ok(())
    }

    fn record_repeat_entry(&mut self, node_idx: usize) {
        for frame in self.ctrl.iter_mut().rev() {
            match frame {
                CtrlFrame::Repeat { entry_node, .. } => {
                    if entry_node.is_none() {
                        *entry_node = Some(node_idx);
                    } else {
                        break;
                    }
                }
                _ => break,
            }
        }
    }
}

fn parse_parenthesized(s: &str, line_no: usize) -> Result<(String, &str)> {
    let trimmed = s.trim_start();
    if !trimmed.starts_with('(') {
        return Err(syntax_err(
            line_no,
            format!("expected `(...)` condition near `{trimmed}`"),
            "wrap conditions in parentheses, e.g. `if (Valid?) then (yes)`",
        ));
    }
    let mut depth = 0usize;
    let mut in_quotes = false;
    let mut escaped = false;
    for (i, ch) in trimmed.char_indices() {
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
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    let inner = normalize_puml_label(&trimmed[1..i]);
                    return Ok((inner, trimmed[i + 1..].trim_start()));
                }
            }
            _ => {}
        }
    }
    Err(syntax_err(
        line_no,
        "unclosed `(` in activity condition",
        "ensure every `(` has a matching `)`",
    ))
}

fn parse_optional_paren_label(s: &str, line_no: usize) -> Result<(Option<String>, &str)> {
    let trimmed = s.trim_start();
    if trimmed.starts_with('(') {
        let (lbl, rest) = parse_parenthesized(trimmed, line_no)?;
        Ok(((!lbl.is_empty()).then_some(lbl), rest))
    } else {
        Ok((None, trimmed))
    }
}

fn strip_leading_action_color(raw: &str) -> (Option<Color>, &str) {
    let t = raw.trim_start();
    if t.starts_with('#')
        && let Some(colon) = t.find(':')
    {
        let c_tok = t[..colon].trim();
        if !c_tok.contains(char::is_whitespace)
            && let Some(color) = parse_puml_color(c_tok)
        {
            return (Some(color), &t[colon..]);
        }
    }
    (None, t)
}

fn action_end_shape(line: &str) -> Option<(NodeShape, usize)> {
    let t = line.trim_end();
    let last = t.chars().next_back()?;
    let shape = match last {
        ';' => NodeShape::Rounded,
        '|' => NodeShape::Subroutine,
        '<' | '>' => NodeShape::Flag,
        '/' => NodeShape::Parallelogram,
        ']' => NodeShape::Rect,
        '}' => NodeShape::Trapezoid,
        _ => return None,
    };
    Some((shape, t.len() - last.len_utf8()))
}

fn parse_swimlane(t: &str) -> Option<(Option<Color>, String)> {
    let after_first = t.strip_prefix('|')?;
    let second = after_first.find('|')?;
    let seg1 = after_first[..second].trim();
    let rest = after_first[second + 1..].trim();
    if seg1.starts_with('#') && !rest.is_empty() {
        let color = parse_puml_color(seg1);
        let name = rest.trim_end_matches('|').trim();
        if !name.is_empty() {
            return Some((color, normalize_puml_label(name)));
        }
    }
    if rest.is_empty() && !seg1.is_empty() {
        return Some((None, normalize_puml_label(seg1)));
    }
    None
}

fn parse_note_line(trimmed: &str) -> Option<(bool, Option<String>)> {
    let rest = if let Some(r) = strip_kw_ci(trimmed, "floating") {
        strip_kw_ci(r, "note")?
    } else {
        strip_kw_ci(trimmed, "note")?
    };
    let after_side = strip_kw_ci(rest, "left")
        .or_else(|| strip_kw_ci(rest, "right"))
        .or_else(|| strip_kw_ci(rest, "top"))
        .or_else(|| strip_kw_ci(rest, "bottom"))
        .unwrap_or(rest);
    if let Some((_, body)) = after_side.split_once(':') {
        Some((true, Some(normalize_puml_label(body))))
    } else {
        Some((false, None))
    }
}

/// Parses modern PlantUML activity lines into [`ParsedFlowchart`].
#[cfg_attr(not(feature = "d2"), allow(clippy::needless_update))]
pub(crate) fn parse(
    lines: &[SourceLine],
    direction: Option<LayoutDirection>,
) -> Result<ParsedFlowchart> {
    let mut b = ActivityBuilder::new(direction.unwrap_or(LayoutDirection::TopBottom));
    let mut pending_action: Option<(Option<Color>, Vec<String>)> = None;
    let mut pending_note: Option<(usize, Vec<String>)> = None;

    for sl in lines {
        let trimmed = sl.text.trim();
        if trimmed.is_empty() {
            continue;
        }

        // Accumulate multiline `:action ...;`
        if let Some((color, mut act_lines)) = pending_action.take() {
            if let Some((shape, cut)) = action_end_shape(trimmed) {
                let tail_piece = trimmed[..cut].trim();
                if !tail_piece.is_empty() {
                    act_lines.push(normalize_puml_label(tail_piece));
                }
                let label = act_lines.join("\n");
                let idx = b.push_node("act", label, shape, color, sl.line_no)?;
                b.connect_tails(idx, sl.line_no)?;
            } else {
                act_lines.push(normalize_puml_label(trimmed));
                pending_action = Some((color, act_lines));
            }
            continue;
        }

        // Accumulate multiline `note ... end note`
        if let Some((start_line, mut note_lines)) = pending_note.take() {
            let norm = trimmed
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_ascii_lowercase();
            if matches!(norm.as_str(), "end note" | "endnote") {
                let body = note_lines.join("\n");
                let note_idx = b.push_node("note", body, NodeShape::Doc, None, start_line)?;
                if let Some(target) = b.last_node {
                    b.push_edge(
                        sl.line_no,
                        FcEdge {
                            from: Endpoint::Node(target),
                            to: Endpoint::Node(note_idx),
                            stroke: EdgeStroke::Dotted,
                            start_marker: EdgeMarker::None,
                            end_marker: EdgeMarker::None,
                            label: None,
                            min_len: 1,
                            ..Default::default()
                        },
                    )?;
                }
            } else {
                note_lines.push(normalize_puml_label(trimmed));
                pending_note = Some((start_line, note_lines));
            }
            continue;
        }

        // Action line `:text;` or `#color:text;`
        let (act_color, after_color) = strip_leading_action_color(trimmed);
        if let Some(after_colon) = after_color.strip_prefix(':') {
            if let Some((shape, cut)) = action_end_shape(after_colon) {
                let body = normalize_puml_label(&after_colon[..cut]);
                let idx = b.push_node("act", body, shape, act_color, sl.line_no)?;
                b.connect_tails(idx, sl.line_no)?;
            } else {
                let mut lines_buf = Vec::new();
                let first_piece = after_colon.trim();
                if !first_piece.is_empty() {
                    lines_buf.push(normalize_puml_label(first_piece));
                }
                pending_action = Some((act_color, lines_buf));
            }
            continue;
        }

        // Swimlane `|Name|` or `|#color|Name|`
        if trimmed.starts_with('|')
            && let Some((_color, lane_name)) = parse_swimlane(trimmed)
        {
            let sg_idx = if let Some(&existing) = b.swimlanes.get(&lane_name) {
                existing
            } else {
                check_nesting_diagram(
                    "plantuml",
                    Some(sl.line_no),
                    b.partitions.len() + b.ctrl.len() + 1,
                    "PlantUML activity",
                )?;
                charge_nodes_diagram("plantuml", Some(sl.line_no), 1, "PlantUML activity node")?;
                let idx = b.fc.subgraphs.len();
                b.swimlanes.insert(lane_name.clone(), idx);
                b.fc.subgraph_map.insert(lane_name.clone(), idx);
                b.fc.subgraphs.push(FcSubgraph {
                    id: lane_name.clone(),
                    title: lane_name,
                    parent: None,
                    inline_style: StyleProps::default(),
                    direction: None,
                    ..Default::default()
                });
                idx
            };
            b.current_swimlane = Some(sg_idx);
            continue;
        }

        // Closing `}` for `partition` / `group` / `package`
        if trimmed == "}" {
            if b.partitions.pop().is_none() {
                return Err(syntax_err(
                    sl.line_no,
                    "unexpected `}` without matching `partition`/`group`",
                    "ensure every `partition \"Name\" {` has a matching `}`",
                ));
            }
            continue;
        }

        // `partition "Name" {` / `group "Name" {` / `package "Name" {` / `rectangle "Name" {`
        if let Some(rest) = strip_kw_ci(trimmed, "partition")
            .or_else(|| strip_kw_ci(trimmed, "group"))
            .or_else(|| strip_kw_ci(trimmed, "package"))
            .or_else(|| strip_kw_ci(trimmed, "rectangle"))
        {
            let (no_color, color) = super::preprocess::strip_trailing_color(rest);
            let before_brace = no_color.trim().strip_suffix('{').unwrap_or(no_color).trim();
            let title = normalize_puml_label(before_brace);
            let title = if title.is_empty() {
                format!("Group {}", b.fc.subgraphs.len() + 1)
            } else {
                title
            };
            let depth = b.next_nesting_depth();
            check_nesting_diagram("plantuml", Some(sl.line_no), depth, "PlantUML activity")?;
            charge_nodes_diagram("plantuml", Some(sl.line_no), 1, "PlantUML activity node")?;
            let sg_idx = b.fc.subgraphs.len();
            let mut style = StyleProps::default();
            if let Some(c) = color {
                style.fill = Some(c);
            }
            b.fc.subgraph_map.insert(title.clone(), sg_idx);
            b.fc.subgraphs.push(FcSubgraph {
                id: title.clone(),
                title,
                parent: b.current_sg(),
                inline_style: style,
                direction: None,
                ..Default::default()
            });
            if no_color.trim().ends_with('{') {
                b.partitions.push((sg_idx, sl.line_no));
            }
            continue;
        }

        let norm_ws = trimmed.split_whitespace().collect::<Vec<_>>().join(" ");
        let lower = norm_ws.to_ascii_lowercase();

        // `start` / `stop` / `end` / `kill` / `detach`
        if lower == "start" {
            let idx = b.push_node(
                "start",
                String::new(),
                NodeShape::SmallCircle,
                None,
                sl.line_no,
            )?;
            b.connect_tails(idx, sl.line_no)?;
            continue;
        }
        if lower == "stop" {
            let idx = b.push_node(
                "stop",
                String::new(),
                NodeShape::DoubleCircle,
                None,
                sl.line_no,
            )?;
            b.connect_tails(idx, sl.line_no)?;
            b.tails.clear();
            continue;
        }
        if lower == "end" || lower == "kill" {
            let idx = b.push_node(
                "end",
                String::new(),
                NodeShape::FramedCircle,
                None,
                sl.line_no,
            )?;
            b.connect_tails(idx, sl.line_no)?;
            b.tails.clear();
            continue;
        }
        if lower == "detach" {
            b.tails.clear();
            continue;
        }

        // Connector edge annotation `->[label];` or `->` / `-[#color]->`
        if trimmed.starts_with("->") || trimmed.starts_with("-[") {
            let mut label = None;
            if let Some(lb) = trimmed.find('[')
                && let Some(rb) = trimmed[lb..].find(']')
            {
                let inner = trimmed[lb + 1..lb + rb].trim();
                if !inner.starts_with('#')
                    && !matches!(
                        inner.to_ascii_lowercase().as_str(),
                        "dashed" | "dotted" | "bold" | "hidden"
                    )
                {
                    label = Some(normalize_puml_label(inner));
                }
            }
            let dotted = trimmed.contains("dashed") || trimmed.contains("dotted");
            for tail in &mut b.tails {
                if let Some(ref lbl) = label {
                    tail.label = Some(lbl.clone());
                }
                if dotted {
                    tail.dotted = true;
                }
            }
            continue;
        }

        // `if (cond) then (yes)`
        if let Some(rest) = strip_kw_ci(trimmed, "if") {
            let (cond, after_cond) = parse_parenthesized(rest, sl.line_no)?;
            let yes_lbl = if let Some(after_then) = strip_kw_ci(after_cond, "then") {
                parse_optional_paren_label(after_then, sl.line_no)?.0
            } else if let Some(after_is) = strip_kw_ci(after_cond, "is") {
                parse_optional_paren_label(after_is, sl.line_no)?.0
            } else {
                parse_optional_paren_label(after_cond, sl.line_no)?.0
            };
            let depth = b.next_nesting_depth();
            check_nesting_diagram("plantuml", Some(sl.line_no), depth, "PlantUML activity")?;
            let diamond = b.push_node("if", cond, NodeShape::Diamond, None, sl.line_no)?;
            b.connect_tails(diamond, sl.line_no)?;
            b.ctrl.push(CtrlFrame::If {
                open_line: sl.line_no,
                diamond,
                false_label: None,
                has_else: false,
                exit_tails: Vec::new(),
            });
            b.tails = vec![Tail {
                node: diamond,
                label: yes_lbl,
                dotted: false,
            }];
            continue;
        }

        // `elseif (cond) then (yes)`
        if let Some(rest) = strip_kw_ci(trimmed, "elseif") {
            let (cond, after_cond) = parse_parenthesized(rest, sl.line_no)?;
            let yes_lbl = if let Some(after_then) = strip_kw_ci(after_cond, "then") {
                parse_optional_paren_label(after_then, sl.line_no)?.0
            } else {
                parse_optional_paren_label(after_cond, sl.line_no)?.0
            };
            let prev_diamond = match b.ctrl.last_mut() {
                Some(CtrlFrame::If {
                    diamond,
                    false_label,
                    has_else,
                    exit_tails,
                    ..
                }) if !*has_else => {
                    exit_tails.append(&mut b.tails);
                    let old_d = *diamond;
                    let old_false = false_label.take();
                    (old_d, old_false)
                }
                _ => {
                    return Err(syntax_err(
                        sl.line_no,
                        "`elseif` without matching `if`",
                        "place `elseif (...) then (...)` between `if` and `else`/`endif`",
                    ));
                }
            };
            let new_diamond = b.push_node("elseif", cond, NodeShape::Diamond, None, sl.line_no)?;
            b.push_edge(
                sl.line_no,
                FcEdge {
                    from: Endpoint::Node(prev_diamond.0),
                    to: Endpoint::Node(new_diamond),
                    stroke: EdgeStroke::Solid,
                    start_marker: EdgeMarker::None,
                    end_marker: EdgeMarker::Arrow,
                    label: prev_diamond.1,
                    min_len: 1,
                    ..Default::default()
                },
            )?;
            if let Some(CtrlFrame::If { diamond, .. }) = b.ctrl.last_mut() {
                *diamond = new_diamond;
            }
            b.tails = vec![Tail {
                node: new_diamond,
                label: yes_lbl,
                dotted: false,
            }];
            continue;
        }

        // `else (no)` or `else`
        if let Some(rest) = strip_kw_ci(trimmed, "else") {
            let (no_lbl, _) = parse_optional_paren_label(rest, sl.line_no)?;
            match b.ctrl.last_mut() {
                Some(CtrlFrame::If {
                    diamond,
                    false_label,
                    has_else,
                    exit_tails,
                    ..
                }) if !*has_else => {
                    exit_tails.append(&mut b.tails);
                    *has_else = true;
                    let lbl = no_lbl.or_else(|| false_label.take());
                    b.tails = vec![Tail {
                        node: *diamond,
                        label: lbl,
                        dotted: false,
                    }];
                }
                _ => {
                    return Err(syntax_err(
                        sl.line_no,
                        "`else` without matching `if`",
                        "place `else` inside an `if ... endif` block",
                    ));
                }
            }
            continue;
        }

        // `endif`
        if lower == "endif" || lower == "end if" {
            match b.ctrl.pop() {
                Some(CtrlFrame::If {
                    diamond,
                    false_label,
                    has_else,
                    mut exit_tails,
                    ..
                }) => {
                    exit_tails.append(&mut b.tails);
                    if !has_else {
                        exit_tails.push(Tail {
                            node: diamond,
                            label: false_label,
                            dotted: false,
                        });
                    }
                    b.tails = exit_tails;
                }
                _ => {
                    return Err(syntax_err(
                        sl.line_no,
                        "`endif` without matching `if`",
                        "open conditionals with `if (...) then (...)` before `endif`",
                    ));
                }
            }
            continue;
        }

        // `while (cond) is (yes)`
        if let Some(rest) = strip_kw_ci(trimmed, "while") {
            let (cond, after_cond) = parse_parenthesized(rest, sl.line_no)?;
            let yes_lbl = if let Some(after_is) = strip_kw_ci(after_cond, "is") {
                parse_optional_paren_label(after_is, sl.line_no)?.0
            } else {
                parse_optional_paren_label(after_cond, sl.line_no)?.0
            };
            let depth = b.next_nesting_depth();
            check_nesting_diagram("plantuml", Some(sl.line_no), depth, "PlantUML activity")?;
            let diamond = b.push_node("while", cond, NodeShape::Diamond, None, sl.line_no)?;
            b.connect_tails(diamond, sl.line_no)?;
            b.ctrl.push(CtrlFrame::While {
                open_line: sl.line_no,
                diamond,
            });
            b.tails = vec![Tail {
                node: diamond,
                label: yes_lbl,
                dotted: false,
            }];
            continue;
        }

        // `endwhile (no)` / `end while`
        if let Some(rest) =
            strip_kw_ci(trimmed, "endwhile").or_else(|| strip_kw_ci(&norm_ws, "end while"))
        {
            let (no_lbl, _) = parse_optional_paren_label(rest, sl.line_no)?;
            match b.ctrl.pop() {
                Some(CtrlFrame::While { diamond, .. }) => {
                    for tail in std::mem::take(&mut b.tails) {
                        b.push_edge(
                            sl.line_no,
                            FcEdge {
                                from: Endpoint::Node(tail.node),
                                to: Endpoint::Node(diamond),
                                stroke: if tail.dotted {
                                    EdgeStroke::Dotted
                                } else {
                                    EdgeStroke::Solid
                                },
                                start_marker: EdgeMarker::None,
                                end_marker: EdgeMarker::Arrow,
                                label: tail.label,
                                min_len: 1,
                                ..Default::default()
                            },
                        )?;
                    }
                    b.tails = vec![Tail {
                        node: diamond,
                        label: no_lbl,
                        dotted: false,
                    }];
                }
                _ => {
                    return Err(syntax_err(
                        sl.line_no,
                        "`endwhile` without matching `while`",
                        "open loops with `while (...)` before `endwhile`",
                    ));
                }
            }
            continue;
        }

        // `repeat while (cond) is (yes) not (no)`
        if let Some(after_repeat) = strip_kw_ci(trimmed, "repeat")
            && let Some(after_while) = strip_kw_ci(after_repeat, "while")
        {
            let (cond, after_cond) = parse_parenthesized(after_while, sl.line_no)?;
            let mut rem = after_cond;
            let yes_lbl = if let Some(after_is) = strip_kw_ci(rem, "is") {
                let (l, r) = parse_optional_paren_label(after_is, sl.line_no)?;
                rem = r;
                l
            } else {
                None
            };
            let no_lbl = if let Some(after_not) = strip_kw_ci(rem, "not") {
                parse_optional_paren_label(after_not, sl.line_no)?.0
            } else {
                parse_optional_paren_label(rem, sl.line_no)?.0
            };

            match b.ctrl.pop() {
                Some(CtrlFrame::Repeat { entry_node, .. }) => {
                    let diamond =
                        b.push_node("rwhile", cond, NodeShape::Diamond, None, sl.line_no)?;
                    b.connect_tails(diamond, sl.line_no)?;
                    if let Some(entry) = entry_node {
                        b.push_edge(
                            sl.line_no,
                            FcEdge {
                                from: Endpoint::Node(diamond),
                                to: Endpoint::Node(entry),
                                stroke: EdgeStroke::Solid,
                                start_marker: EdgeMarker::None,
                                end_marker: EdgeMarker::Arrow,
                                label: yes_lbl,
                                min_len: 1,
                                ..Default::default()
                            },
                        )?;
                    }
                    b.tails = vec![Tail {
                        node: diamond,
                        label: no_lbl,
                        dotted: false,
                    }];
                }
                _ => {
                    return Err(syntax_err(
                        sl.line_no,
                        "`repeat while` without matching `repeat`",
                        "start a repeat loop with `repeat` before `repeat while (...)`",
                    ));
                }
            }
            continue;
        }

        // `repeat` (optional inline `:action;`)
        if let Some(rest) = strip_kw_ci(trimmed, "repeat") {
            let depth = b.next_nesting_depth();
            check_nesting_diagram("plantuml", Some(sl.line_no), depth, "PlantUML activity")?;
            b.ctrl.push(CtrlFrame::Repeat {
                open_line: sl.line_no,
                entry_node: None,
            });
            if !rest.is_empty() {
                let (c, after_c) = strip_leading_action_color(rest);
                if let Some(after_colon) = after_c.strip_prefix(':') {
                    if let Some((shape, cut)) = action_end_shape(after_colon) {
                        let body = normalize_puml_label(&after_colon[..cut]);
                        let idx = b.push_node("act", body, shape, c, sl.line_no)?;
                        b.connect_tails(idx, sl.line_no)?;
                    } else {
                        let first = after_colon.trim();
                        let buf = if first.is_empty() {
                            Vec::new()
                        } else {
                            vec![normalize_puml_label(first)]
                        };
                        pending_action = Some((c, buf));
                    }
                }
            }
            continue;
        }

        // `fork` / `split`
        if lower == "fork" {
            let depth = b.next_nesting_depth();
            check_nesting_diagram("plantuml", Some(sl.line_no), depth, "PlantUML activity")?;
            let fork_node = b.push_node(
                "fork",
                String::new(),
                NodeShape::SmallCircle,
                None,
                sl.line_no,
            )?;
            b.connect_tails(fork_node, sl.line_no)?;
            b.ctrl.push(CtrlFrame::Fork {
                open_line: sl.line_no,
                fork_node: Some(fork_node),
                incoming: Vec::new(),
                branches: Vec::new(),
                is_split: false,
            });
            b.tails = vec![Tail {
                node: fork_node,
                label: None,
                dotted: false,
            }];
            continue;
        }
        if lower == "split" {
            let depth = b.next_nesting_depth();
            check_nesting_diagram("plantuml", Some(sl.line_no), depth, "PlantUML activity")?;
            let mut incoming = std::mem::take(&mut b.tails);
            let fork_node = if incoming.is_empty() {
                let n = b.push_node(
                    "split",
                    String::new(),
                    NodeShape::SmallCircle,
                    None,
                    sl.line_no,
                )?;
                incoming.push(Tail {
                    node: n,
                    label: None,
                    dotted: false,
                });
                Some(n)
            } else {
                None
            };
            b.tails = incoming.clone();
            b.ctrl.push(CtrlFrame::Fork {
                open_line: sl.line_no,
                fork_node,
                incoming,
                branches: Vec::new(),
                is_split: true,
            });
            continue;
        }

        // `fork again` / `split again`
        if lower == "fork again" || lower == "split again" {
            match b.ctrl.last_mut() {
                Some(CtrlFrame::Fork {
                    fork_node,
                    incoming,
                    branches,
                    is_split,
                    ..
                }) => {
                    branches.push(std::mem::take(&mut b.tails));
                    if *is_split {
                        b.tails = incoming.clone();
                    } else if let Some(fn_idx) = *fork_node {
                        b.tails = vec![Tail {
                            node: fn_idx,
                            label: None,
                            dotted: false,
                        }];
                    }
                }
                _ => {
                    return Err(syntax_err(
                        sl.line_no,
                        format!("`{norm_ws}` without matching `fork`/`split`"),
                        "start a parallel block with `fork` or `split`",
                    ));
                }
            }
            continue;
        }

        // `end fork` / `endfork` / `end merge` / `end split`
        if matches!(
            lower.as_str(),
            "end fork" | "endfork" | "end merge" | "end split" | "endsplit"
        ) {
            match b.ctrl.pop() {
                Some(CtrlFrame::Fork { mut branches, .. }) => {
                    branches.push(std::mem::take(&mut b.tails));
                    if lower == "end fork" || lower == "endfork" {
                        let join_node = b.push_node(
                            "join",
                            String::new(),
                            NodeShape::SmallCircle,
                            None,
                            sl.line_no,
                        )?;
                        for br in branches {
                            for tail in br {
                                b.push_edge(
                                    sl.line_no,
                                    FcEdge {
                                        from: Endpoint::Node(tail.node),
                                        to: Endpoint::Node(join_node),
                                        stroke: if tail.dotted {
                                            EdgeStroke::Dotted
                                        } else {
                                            EdgeStroke::Solid
                                        },
                                        start_marker: EdgeMarker::None,
                                        end_marker: EdgeMarker::Arrow,
                                        label: tail.label,
                                        min_len: 1,
                                        ..Default::default()
                                    },
                                )?;
                            }
                        }
                        b.tails = vec![Tail {
                            node: join_node,
                            label: None,
                            dotted: false,
                        }];
                    } else {
                        for br in branches {
                            b.tails.extend(br);
                        }
                    }
                }
                _ => {
                    return Err(syntax_err(
                        sl.line_no,
                        format!("`{norm_ws}` without matching `fork`/`split`"),
                        "open parallel branches with `fork` or `split`",
                    ));
                }
            }
            continue;
        }

        // `note` / `floating note`
        if let Some((has_colon, body_opt)) = parse_note_line(trimmed) {
            if has_colon {
                let body = body_opt.unwrap_or_default();
                let note_idx = b.push_node("note", body, NodeShape::Doc, None, sl.line_no)?;
                if let Some(target) = b.last_node {
                    b.push_edge(
                        sl.line_no,
                        FcEdge {
                            from: Endpoint::Node(target),
                            to: Endpoint::Node(note_idx),
                            stroke: EdgeStroke::Dotted,
                            start_marker: EdgeMarker::None,
                            end_marker: EdgeMarker::None,
                            label: None,
                            min_len: 1,
                            ..Default::default()
                        },
                    )?;
                }
            } else {
                pending_note = Some((sl.line_no, Vec::new()));
            }
            continue;
        }

        return Err(syntax_err(
            sl.line_no,
            format!("unrecognized PlantUML activity statement `{trimmed}`"),
            "expected `start`, `stop`, `:action;`, `if (...) then (...)`, `while`, `repeat`, `fork`, `|Swimlane|`, or `partition`",
        ));
    }

    if pending_action.is_some() {
        return Err(syntax_err(
            lines.last().map_or(1, |l| l.line_no),
            "unclosed `:action;` statement (missing `;`)",
            "terminate the activity action with `;`",
        ));
    }
    if let Some((start_line, _)) = pending_note {
        return Err(syntax_err(
            start_line,
            "unclosed `note` block (missing `end note`)",
            "close the note block with `end note`",
        ));
    }
    if let Some((_sg, open_line)) = b.partitions.last() {
        return Err(syntax_err(
            *open_line,
            "unclosed `partition`/`group` block (missing `}`)",
            "add `}` to close the partition",
        ));
    }
    if let Some(frame) = b.ctrl.last() {
        let (what, open_line) = match frame {
            CtrlFrame::If { open_line, .. } => ("if ... endif", *open_line),
            CtrlFrame::While { open_line, .. } => ("while ... endwhile", *open_line),
            CtrlFrame::Repeat { open_line, .. } => ("repeat ... repeat while", *open_line),
            CtrlFrame::Fork {
                open_line,
                is_split,
                ..
            } => (
                if *is_split {
                    "split ... end split"
                } else {
                    "fork ... end fork"
                },
                *open_line,
            ),
        };
        return Err(syntax_err(
            open_line,
            format!("unclosed `{what}` control block"),
            format!("close the `{what}` block properly"),
        ));
    }
    if b.fc.nodes.is_empty() && b.fc.subgraphs.is_empty() {
        return Err(syntax_err(
            lines.first().map_or(1, |l| l.line_no),
            "PlantUML activity diagram has no actions",
            "add `start`, `:Action;`, and `stop`",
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
