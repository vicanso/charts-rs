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

//! PlantUML `@startmindmap` / `@startwbs` parser lowering into
//! [`diagram::mindmap::ParsedMindmap`].

use std::collections::HashMap;

use super::super::canvas::Canvas;
use super::super::color::Color;
use super::super::diagram::mindmap as diag_mindmap;
use super::super::diagram::mindmap::{MindNode, MindShape, ParsedMindmap};
use super::super::diagram::style::StyleProps;
use super::super::error::Result;
use super::super::limits::{charge_edges_diagram, charge_nodes_diagram, check_nesting_diagram};
use super::PlantUmlChart;
use super::preprocess::{
    Preprocessed, SourceLine, normalize_puml_label, parse_puml_color, strip_kw_ci, syntax_err,
};

fn parse_bullet_prefix(trimmed: &str) -> Option<(char, usize, Option<Color>, MindShape, &str)> {
    let first = trimmed.chars().next()?;
    if !matches!(first, '*' | '+' | '-') {
        return None;
    }
    let count = trimmed.chars().take_while(|&c| c == first).count();
    let mut rest = &trimmed[count..];

    let mut color = None;
    let mut shape = MindShape::Rounded;

    // Parse optional `[#color]`, `_`, `<`, `>` modifiers directly following bullets.
    loop {
        if rest.starts_with('[')
            && let Some(end) = rest.find(']')
        {
            let inner = rest[1..end].trim();
            if let Some(c) = parse_puml_color(inner) {
                color = Some(c);
            }
            rest = &rest[end + 1..];
            continue;
        }
        if let Some(after) = rest.strip_prefix('_') {
            shape = MindShape::Default;
            rest = after;
            continue;
        }
        if let Some(after) = rest.strip_prefix('<').or_else(|| rest.strip_prefix('>')) {
            rest = after;
            continue;
        }
        break;
    }

    // Require whitespace or `:` (multiline node `:text;`) after bullet/modifiers,
    // or non-empty text (e.g. `*Root`).
    Some((first, count, color, shape, rest.trim_start()))
}

struct PendingMindNode {
    level: usize,
    color: Option<Color>,
    shape: MindShape,
    open_line: usize,
    lines: Vec<String>,
}

/// Parses PlantUML `@startmindmap` / `@startwbs` lines into [`ParsedMindmap`].
pub(crate) fn parse(lines: &[SourceLine]) -> Result<ParsedMindmap> {
    let mut title = None;
    let mut nodes: Vec<MindNode> = Vec::new();
    let mut stack: Vec<(usize, usize)> = Vec::new(); // (level, node_idx)
    let mut root_marker: Option<char> = None;
    let mut plus_minus_offset: Option<usize> = None;
    let mut pending_mult: Option<PendingMindNode> = None;

    for sl in lines {
        let trimmed = sl.text.trim();
        if trimmed.is_empty() {
            continue;
        }

        if let Some(mut mult) = pending_mult.take() {
            if let Some(before_semi) = trimmed.strip_suffix(';') {
                let piece = before_semi.trim();
                if !piece.is_empty() {
                    mult.lines.push(normalize_puml_label(piece));
                }
                let label = mult.lines.join("\n");
                push_mind_node(
                    &mut nodes,
                    &mut stack,
                    mult.level,
                    label,
                    mult.shape,
                    mult.color,
                    mult.open_line,
                )?;
            } else {
                mult.lines.push(normalize_puml_label(trimmed));
                pending_mult = Some(mult);
            }
            continue;
        }

        let lower = trimmed.to_ascii_lowercase();
        if let Some(rest) = strip_kw_ci(trimmed, "caption") {
            if title.is_none() && !rest.is_empty() {
                title = Some(normalize_puml_label(rest));
            }
            continue;
        }
        if matches!(
            lower.as_str(),
            "right side"
                | "left side"
                | "center"
                | "top to bottom direction"
                | "left to right direction"
        ) || lower.starts_with("header ")
            || lower.starts_with("footer ")
        {
            continue;
        }

        let Some((marker, count, color, shape, after)) = parse_bullet_prefix(trimmed) else {
            return Err(syntax_err(
                sl.line_no,
                format!("unrecognized PlantUML mindmap/WBS statement `{trimmed}`"),
                "start each node with `*`, `+`, or `-` markers (e.g. `* Root`, `** Child`)",
            ));
        };

        let rm = *root_marker.get_or_insert(marker);
        let level = if rm == '*' && (marker == '+' || marker == '-') {
            let offset = *plus_minus_offset.get_or_insert(if count == 1 { 1 } else { 0 });
            count + offset
        } else {
            count
        };

        if let Some(after_colon) = after.strip_prefix(':') {
            if let Some(before_semi) = after_colon.strip_suffix(';') {
                let label = normalize_puml_label(before_semi);
                if label.is_empty() {
                    return Err(syntax_err(
                        sl.line_no,
                        "empty mindmap node label",
                        "provide non-empty text for the mindmap node",
                    ));
                }
                push_mind_node(
                    &mut nodes, &mut stack, level, label, shape, color, sl.line_no,
                )?;
            } else {
                let first_piece = after_colon.trim();
                let buf = if first_piece.is_empty() {
                    Vec::new()
                } else {
                    vec![normalize_puml_label(first_piece)]
                };
                pending_mult = Some(PendingMindNode {
                    level,
                    color,
                    shape,
                    open_line: sl.line_no,
                    lines: buf,
                });
            }
            continue;
        }

        let label = normalize_puml_label(after);
        if label.is_empty() {
            return Err(syntax_err(
                sl.line_no,
                "empty mindmap node label",
                "provide text after `*`, `+`, or `-`",
            ));
        }
        push_mind_node(
            &mut nodes, &mut stack, level, label, shape, color, sl.line_no,
        )?;
    }

    if let Some(mult) = pending_mult {
        return Err(syntax_err(
            mult.open_line,
            "unclosed multiline mindmap node (missing `;`)",
            "terminate the multiline node with `;`",
        ));
    }
    if nodes.is_empty() {
        return Err(syntax_err(
            lines.first().map_or(1, |l| l.line_no),
            "PlantUML mindmap/WBS diagram has no nodes",
            "add at least a root node such as `* Root`",
        ));
    }

    Ok(ParsedMindmap {
        title,
        nodes,
        class_defs: HashMap::new(),
    })
}

fn push_mind_node(
    nodes: &mut Vec<MindNode>,
    stack: &mut Vec<(usize, usize)>,
    level: usize,
    label: String,
    shape: MindShape,
    color: Option<Color>,
    line_no: usize,
) -> Result<()> {
    let idx = nodes.len();
    let (parent, depth) = if idx == 0 {
        charge_nodes_diagram("plantuml", Some(line_no), 1, "PlantUML mindmap node")?;
        stack.push((level, idx));
        (None, 0)
    } else {
        while stack.last().is_some_and(|&(lvl, _)| lvl >= level) {
            stack.pop();
        }
        if stack.is_empty() {
            return Err(syntax_err(
                line_no,
                "PlantUML mindmap/WBS allows only a single root node",
                "indent child nodes with `**`, `***`, `++`, or `--` under the single root",
            ));
        }
        let p = stack.last().unwrap().1;
        let d = nodes[p].depth + 1;
        check_nesting_diagram("plantuml", Some(line_no), d, "PlantUML mindmap")?;
        charge_nodes_diagram("plantuml", Some(line_no), 1, "PlantUML mindmap node")?;
        charge_edges_diagram("plantuml", Some(line_no), 1, "PlantUML mindmap link")?;
        nodes[p].children.push(idx);
        stack.push((level, idx));
        (Some(p), d)
    };

    let mut inline_style = StyleProps::default();
    if let Some(c) = color {
        inline_style.fill = Some(c);
    }

    nodes.push(MindNode {
        id: None,
        label,
        shape,
        parent,
        children: Vec::new(),
        depth,
        classes: Vec::new(),
        inline_style,
    });
    Ok(())
}

pub(crate) fn render(
    chart: &PlantUmlChart,
    theme_name: &str,
    prep: &Preprocessed,
) -> Result<(Canvas, f32, f32)> {
    let mut mm = parse(&prep.lines)?;
    if mm.title.is_none() {
        mm.title = prep.title.clone();
    }
    let (theme, palette) = chart.resolve_theme_and_palette(theme_name, &prep.skinparam);
    let font_family = chart.resolved_font_family(&theme);
    let ctx = chart.diagram_context(&theme, &palette, &font_family);
    diag_mindmap::render(&ctx, &mm)
}
