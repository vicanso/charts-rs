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

//! Mermaid `mindmap` parser delegating layout & rendering to [`diagram::mindmap`].

use std::collections::HashMap;

use super::super::canvas::Canvas;
use super::super::diagram::mindmap as diag_mindmap;
pub(crate) use super::super::diagram::mindmap::{MindNode, MindShape, ParsedMindmap};
use super::super::error::{Error, Result};
use super::super::limits::{charge_edges_diagram, charge_nodes_diagram, check_nesting_diagram};
use super::MermaidChart;
use super::preprocess::{SourceLine, StyleDirective, try_parse_style_directive};
use super::style::{StyleProps, unquote_text};

fn is_valid_id(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

fn strip_markdown_quotes(raw: &str) -> String {
    // Keep inner backticks intact so `format_and_measure` parses Markdown
    // emphasis (`**bold**`, `*italic*`, `_italic_`) into styled `<tspan>`s.
    unquote_text(raw.trim())
}

fn strip_icons(raw: &str) -> String {
    let mut out = raw.to_string();
    while let Some(start) = out.find("::icon(") {
        let rest = &out[start + "::icon(".len()..];
        let mut depth = 1usize;
        let mut end_rel = None;
        for (idx, ch) in rest.char_indices() {
            match ch {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        end_rel = Some(idx + 1);
                        break;
                    }
                }
                _ => {}
            }
        }
        if let Some(rel) = end_rel {
            let remove_end = start + "::icon(".len() + rel;
            out.replace_range(start..remove_end, " ");
        } else {
            out.truncate(start);
            break;
        }
    }
    out.trim().to_string()
}

fn split_mind_classes(raw: &str) -> (&str, Vec<String>) {
    let mut in_quotes = false;
    let mut in_ticks = false;
    let mut found = None;
    for (i, ch) in raw.char_indices() {
        if ch == '"' && !in_ticks {
            in_quotes = !in_quotes;
        } else if ch == '`' && !in_quotes {
            in_ticks = !in_ticks;
        } else if !in_quotes && !in_ticks && raw[i..].starts_with(":::") {
            found = Some(i);
            break;
        }
    }
    let Some(pos) = found else {
        return (raw.trim(), Vec::new());
    };
    let head = raw[..pos].trim();
    let tail = raw[pos + 3..].trim();
    let classes = tail
        .split([',', ' ', '\t'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    (head, classes)
}

fn parse_mind_node_spec(raw: &str) -> (Option<String>, MindShape, String) {
    let cleaned = strip_icons(raw);
    let node_part = cleaned.trim();

    let delims: &[(&str, &str, MindShape)] = &[
        ("))", "((", MindShape::Bang),
        ("(((", ")))", MindShape::Circle),
        ("((", "))", MindShape::Circle),
        ("{{", "}}", MindShape::Hexagon),
        (")", "(", MindShape::Cloud),
        ("(", ")", MindShape::Rounded),
        ("[", "]", MindShape::Square),
    ];

    for &(open, close, shape) in delims {
        if let Some(before_close) = node_part.strip_suffix(close)
            && let Some(open_idx) = before_close.find(open)
        {
            let id_prefix = before_close[..open_idx].trim();
            if open_idx == 0 || is_valid_id(id_prefix) {
                let inner = before_close[open_idx + open.len()..].trim();
                if !inner.is_empty() {
                    let id = if open_idx > 0 {
                        Some(id_prefix.to_string())
                    } else {
                        None
                    };
                    return (id, shape, strip_markdown_quotes(inner));
                }
            }
        }
    }

    (None, MindShape::Default, strip_markdown_quotes(node_part))
}

fn parse_mindmap(lines: &[SourceLine]) -> Result<ParsedMindmap> {
    let mut title = None;
    let mut nodes: Vec<MindNode> = Vec::new();
    let mut class_defs: HashMap<String, StyleProps> = HashMap::new();
    let mut pending_node_classes: Vec<(String, Vec<String>)> = Vec::new();
    let mut pending_node_styles: Vec<(String, StyleProps)> = Vec::new();
    let mut stack: Vec<(usize, usize)> = Vec::new();
    let mut root_indent = 0usize;
    let mut in_acc_descr = false;
    let mut last_node_idx: Option<usize> = None;

    for sl in lines {
        let trimmed = sl.text.trim();
        if trimmed.is_empty() {
            continue;
        }
        if in_acc_descr {
            if trimmed.contains('}') {
                in_acc_descr = false;
            }
            continue;
        }
        if trimmed.starts_with("accTitle") {
            continue;
        }
        if trimmed.starts_with("accDescr") {
            if trimmed.contains('{') && !trimmed.contains('}') {
                in_acc_descr = true;
            }
            continue;
        }
        if trimmed.starts_with("::icon(") {
            continue;
        }
        if let Some(cls_tail) = trimmed.strip_prefix(":::") {
            if let Some(idx) = last_node_idx {
                for c in cls_tail
                    .split([',', ' ', '\t'])
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    if !nodes[idx].classes.iter().any(|x| x == c) {
                        nodes[idx].classes.push(c.to_string());
                    }
                }
            }
            continue;
        }

        if nodes.is_empty()
            && let Some(rest) = trimmed.strip_prefix("title")
            && (rest.is_empty() || rest.starts_with(char::is_whitespace))
        {
            let t = rest.trim();
            if !t.is_empty() {
                title = Some(strip_markdown_quotes(t));
            }
            continue;
        }

        if let Some(directive) = try_parse_style_directive(trimmed, sl.line_no)? {
            match directive {
                StyleDirective::ClassDef(name, props) => {
                    class_defs.entry(name).or_default().merge_from(&props);
                }
                StyleDirective::ClassAssign { ids, classes } => {
                    for id in ids {
                        pending_node_classes.push((id, classes.clone()));
                    }
                }
                StyleDirective::NodeStyle { ids, props } => {
                    for id in ids {
                        pending_node_styles.push((id, props.clone()));
                    }
                }
            }
            continue;
        }

        let (head, inline_classes) = split_mind_classes(trimmed);
        let (id, shape, label) = parse_mind_node_spec(head);
        if label.is_empty() {
            return Err(Error::Mermaid {
                line: Some(sl.line_no),
                message: "empty mindmap node label".to_string(),
            });
        }

        let idx = nodes.len();
        let (parent, depth) = if idx == 0 {
            charge_nodes_diagram("mermaid", Some(sl.line_no), 1, "Mermaid mindmap node")?;
            root_indent = sl.indent;
            stack.push((sl.indent, idx));
            (None, 0)
        } else {
            while stack.last().is_some_and(|&(pi, _)| pi >= sl.indent) {
                stack.pop();
            }
            if stack.is_empty() || sl.indent <= root_indent {
                return Err(Error::Mermaid {
                    line: Some(sl.line_no),
                    message: "mindmap allows only a single root node".to_string(),
                });
            }
            let p = stack.last().unwrap().1;
            let d = nodes[p].depth + 1;
            check_nesting_diagram("mermaid", Some(sl.line_no), d, "Mermaid mindmap")?;
            charge_edges_diagram("mermaid", Some(sl.line_no), 1, "Mermaid mindmap link")?;
            charge_nodes_diagram("mermaid", Some(sl.line_no), 1, "Mermaid mindmap node")?;
            nodes[p].children.push(idx);
            stack.push((sl.indent, idx));
            (Some(p), d)
        };

        nodes.push(MindNode {
            id,
            label,
            shape,
            parent,
            children: Vec::new(),
            depth,
            classes: inline_classes,
            inline_style: StyleProps::default(),
        });
        last_node_idx = Some(idx);
    }

    if nodes.is_empty() {
        return Err(Error::Mermaid {
            line: lines.first().map(|l| l.line_no),
            message: "mindmap has no nodes".to_string(),
        });
    }

    for (target_id, classes) in pending_node_classes {
        for n in &mut nodes {
            if n.id.as_deref() == Some(target_id.as_str()) {
                for c in &classes {
                    if !n.classes.contains(c) {
                        n.classes.push(c.clone());
                    }
                }
            }
        }
    }
    for (target_id, props) in pending_node_styles {
        for n in &mut nodes {
            if n.id.as_deref() == Some(target_id.as_str()) {
                n.inline_style.merge_from(&props);
            }
        }
    }

    Ok(ParsedMindmap {
        title,
        nodes,
        class_defs,
    })
}

pub(crate) fn render(
    chart: &MermaidChart,
    theme_name: &str,
    fm_title: Option<&str>,
    lines: &[SourceLine],
) -> Result<(Canvas, f32, f32)> {
    let mut mm = parse_mindmap(lines)?;
    if fm_title.is_some() {
        mm.title = fm_title.map(str::to_string);
    }
    let (theme, palette) = chart.resolve_theme_and_palette(theme_name);
    let font_family = chart.resolved_font_family(&theme);
    let ctx = chart.diagram_context(&theme, &palette, &font_family);
    diag_mindmap::render(&ctx, &mm)
}

#[cfg(test)]
mod tests {
    use super::super::preprocess::preprocess;
    use super::*;

    #[test]
    fn renders_all_seven_mindmap_shapes_and_styles() {
        let src = r#"
mindmap
  root((Core Vision))
    )Cloud Branch(
      [Square Item]
      "`Markdown **Bold**`"
    {{Hexagon Topic}}
      ))Bang Alert((
      (Rounded Leaf)
        ::icon(fa fa-bolt)
      StyledLeaf:::urgent
  classDef urgent fill:#dc2626,color:#ffffff,stroke:#991b1b
"#;
        let prep = preprocess(src).unwrap();
        let chart = MermaidChart::new(src);
        let (canvas, w, h) = render(&chart, "light", prep.title.as_deref(), &prep.lines).unwrap();
        let svg = canvas.svg().unwrap();
        assert!(svg.starts_with("<svg") && w > 200.0 && h > 150.0);
        assert!(svg.contains("Core Vision"));
        assert!(svg.contains("Cloud Branch"));
        assert!(svg.contains("Bang Alert"));
        assert!(svg.contains("Markdown"));
        assert!(!svg.contains("fa-bolt"));
    }

    #[test]
    fn rejects_multiple_roots_with_line_number() {
        let src = "mindmap\n  RootOne\n    Child\n  RootTwo";
        let prep = preprocess(src).unwrap();
        let err = parse_mindmap(&prep.lines).unwrap_err().to_string();
        assert!(err.contains("line 4"), "{err}");
    }
}
