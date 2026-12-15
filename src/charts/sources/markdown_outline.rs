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

//! Transpiler from Markdown outlines (`#`..`######` headings and nested
//! `-` / `*` / `1.` lists) to Mermaid `mindmap`.

use std::fmt::Write as _;

use super::SourceFormat;
use super::common::{
    charge_source_edges, charge_source_nodes, check_source_nesting, diagram_err,
    escape_mindmap_label, prepare_input,
};
use crate::Result;

const MAX_OUTLINE_NODES: usize = 400;
const MAX_NODE_LABEL_CHARS: usize = 72;

#[derive(Clone, Debug)]
struct OutlineNode {
    label: String,
    depth: usize,
    children: Vec<usize>,
}

fn leading_indent(line: &str) -> usize {
    let mut n = 0usize;
    for b in line.bytes() {
        match b {
            b' ' => n += 1,
            b'\t' => n += 4,
            _ => break,
        }
    }
    n
}

fn parse_atx_heading(trimmed: &str) -> Option<(usize, &str)> {
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let after = &trimmed[hashes..];
    if !after.is_empty() && !after.starts_with(char::is_whitespace) {
        return None;
    }
    let mut text = after.trim();
    // Strip optional closing `###` suffix preceded by whitespace.
    let no_trail = text.trim_end_matches('#');
    if no_trail.len() < text.len() && no_trail.ends_with(char::is_whitespace) {
        text = no_trail.trim();
    }
    (!text.is_empty()).then_some((hashes, text))
}

fn parse_list_item(trimmed: &str) -> Option<&str> {
    if let Some(rest) = trimmed
        .strip_prefix("- ")
        .or_else(|| trimmed.strip_prefix("* "))
        .or_else(|| trimmed.strip_prefix("+ "))
    {
        let t = rest.trim();
        return (!t.is_empty()).then_some(t);
    }
    let digits = trimmed.bytes().take_while(u8::is_ascii_digit).count();
    if digits > 0 && digits <= 6 {
        let after = &trimmed[digits..];
        if let Some(rest) = after
            .strip_prefix(". ")
            .or_else(|| after.strip_prefix(") "))
        {
            let t = rest.trim();
            return (!t.is_empty()).then_some(t);
        }
    }
    None
}

/// Simplifies Markdown inline links `[label](url)` -> `label` and strips
/// surrounding emphasis/code markers cleanly without losing readable text.
fn clean_inline_markdown(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let chars: Vec<char> = raw.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] == '['
            && let Some(close_bracket) = chars[i + 1..].iter().position(|&c| c == ']')
        {
            let text_end = i + 1 + close_bracket;
            if chars.get(text_end + 1) == Some(&'(')
                && let Some(close_paren) = chars[text_end + 2..].iter().position(|&c| c == ')')
            {
                let label: String = chars[i + 1..text_end].iter().collect();
                out.push_str(&label);
                i = text_end + 2 + close_paren + 1;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn is_fence_toggle(trimmed: &str, active_fence: &mut Option<(char, usize)>) -> bool {
    let first = trimmed.chars().next().unwrap_or('\0');
    if first != '`' && first != '~' {
        return false;
    }
    let count = trimmed.chars().take_while(|&c| c == first).count();
    if count < 3 {
        return false;
    }
    match *active_fence {
        None => {
            *active_fence = Some((first, count));
            true
        }
        Some((fc, fcount))
            if fc == first && count >= fcount && trimmed.trim_matches(first).is_empty() =>
        {
            *active_fence = None;
            true
        }
        _ => false,
    }
}

fn extract_frontmatter_title(lines: &[&str]) -> (usize, Option<String>) {
    if lines.first().map(|s| s.trim()) != Some("---") {
        return (0, None);
    }
    let mut title = None;
    for (idx, line) in lines.iter().enumerate().skip(1) {
        let t = line.trim();
        if t == "---" || t == "..." {
            return (idx + 1, title);
        }
        if let Some((k, v)) = t.split_once(':')
            && k.trim().eq_ignore_ascii_case("title")
        {
            let cleaned = v.trim().trim_matches('"').trim_matches('\'').trim();
            if !cleaned.is_empty() {
                title = Some(cleaned.to_string());
            }
        }
    }
    (0, None)
}

#[derive(Clone, Debug)]
enum OutlineItem {
    Heading {
        level: usize,
        text: String,
        line_no: usize,
    },
    Bullet {
        indent: usize,
        text: String,
        line_no: usize,
    },
}

fn push_outline_child(
    nodes: &mut Vec<OutlineNode>,
    parent: usize,
    label: String,
    line_no: usize,
    limits_active: bool,
) -> Result<usize> {
    let depth = nodes[parent].depth + 1;
    if limits_active {
        check_source_nesting(
            SourceFormat::MarkdownOutline,
            Some(line_no),
            depth,
            "Markdown outline",
        )?;
        charge_source_nodes(
            SourceFormat::MarkdownOutline,
            Some(line_no),
            1,
            "Markdown outline node",
        )?;
        charge_source_edges(
            SourceFormat::MarkdownOutline,
            Some(line_no),
            1,
            "Markdown outline edge",
        )?;
    }
    let idx = nodes.len();
    nodes.push(OutlineNode {
        label,
        depth,
        children: Vec::new(),
    });
    nodes[parent].children.push(idx);
    Ok(idx)
}

fn emit_mindmap_node(
    nodes: &[OutlineNode],
    idx: usize,
    indent_spaces: usize,
    out: &mut String,
) -> Result<()> {
    let pad = " ".repeat(indent_spaces);
    let label = escape_mindmap_label(&nodes[idx].label, MAX_NODE_LABEL_CHARS);
    if idx == 0 {
        let _ = writeln!(out, "{pad}root[\"{label}\"]");
    } else {
        let _ = writeln!(out, "{pad}n{idx}[\"{label}\"]");
    }
    for &child in &nodes[idx].children {
        emit_mindmap_node(nodes, child, indent_spaces + 2, out)?;
    }
    Ok(())
}

/// Transpiles a Markdown outline (headings and nested lists) to Mermaid `mindmap`.
pub(crate) fn transpile(input: &str) -> Result<String> {
    let clean = prepare_input(SourceFormat::MarkdownOutline, input)?;
    let raw_lines: Vec<&str> = clean.lines().collect();
    let (start_idx, fm_title) = extract_frontmatter_title(&raw_lines);

    let mut items = Vec::new();
    let mut active_fence: Option<(char, usize)> = None;

    for (idx, line) in raw_lines[start_idx..].iter().enumerate() {
        let line_no = start_idx + idx + 1;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if is_fence_toggle(trimmed, &mut active_fence) || active_fence.is_some() {
            continue;
        }
        if let Some((level, text)) = parse_atx_heading(trimmed) {
            items.push(OutlineItem::Heading {
                level,
                text: clean_inline_markdown(text),
                line_no,
            });
            continue;
        }
        if let Some(text) = parse_list_item(trimmed) {
            items.push(OutlineItem::Bullet {
                indent: leading_indent(line),
                text: clean_inline_markdown(text),
                line_no,
            });
        }
    }

    if items.is_empty() {
        return Err(diagram_err(
            SourceFormat::MarkdownOutline,
            Some(1),
            "no_outline_items",
            "no Markdown headings (`#`) or list items (`-`, `*`, `1.`) found",
            "Include at least one `# Heading` or `- list item` line to build a mindmap.",
        ));
    }

    let h1_count = items
        .iter()
        .filter(|it| matches!(it, OutlineItem::Heading { level: 1, .. }))
        .count();
    let starts_with_single_h1 =
        h1_count == 1 && matches!(items.first(), Some(OutlineItem::Heading { level: 1, .. }));

    let mut nodes: Vec<OutlineNode> = Vec::new();
    let mut heading_stack: Vec<(usize, usize)> = Vec::new();
    let mut list_stack: Vec<(usize, usize)> = Vec::new();
    let mut start_item = 0usize;

    if starts_with_single_h1 {
        if let OutlineItem::Heading { text, line_no, .. } = &items[0] {
            charge_source_nodes(
                SourceFormat::MarkdownOutline,
                Some(*line_no),
                1,
                "Markdown outline node",
            )?;
            nodes.push(OutlineNode {
                label: text.clone(),
                depth: 0,
                children: Vec::new(),
            });
            heading_stack.push((1, 0));
            start_item = 1;
        }
    } else {
        let root_label = fm_title.unwrap_or_else(|| "Outline".to_string());
        let root_line = match items.first() {
            Some(OutlineItem::Heading { line_no, .. } | OutlineItem::Bullet { line_no, .. }) => {
                *line_no
            }
            None => 1,
        };
        charge_source_nodes(
            SourceFormat::MarkdownOutline,
            Some(root_line),
            1,
            "Markdown outline node",
        )?;
        nodes.push(OutlineNode {
            label: root_label,
            depth: 0,
            children: Vec::new(),
        });
        heading_stack.push((0, 0));
    }

    let limits_active = crate::charts::limits::is_active();
    let mut truncated = false;
    for item in items.into_iter().skip(start_item) {
        if !limits_active && nodes.len() >= MAX_OUTLINE_NODES {
            truncated = true;
            break;
        }
        match item {
            OutlineItem::Heading {
                level,
                text,
                line_no,
            } => {
                list_stack.clear();
                while heading_stack.last().is_some_and(|&(hl, _)| hl >= level) {
                    heading_stack.pop();
                }
                let parent = heading_stack.last().map_or(0, |&(_, idx)| idx);
                let idx = push_outline_child(&mut nodes, parent, text, line_no, limits_active)?;
                heading_stack.push((level, idx));
            }
            OutlineItem::Bullet {
                indent,
                text,
                line_no,
            } => {
                while list_stack.last().is_some_and(|&(li, _)| li >= indent) {
                    list_stack.pop();
                }
                let parent = list_stack
                    .last()
                    .map(|&(_, idx)| idx)
                    .or_else(|| heading_stack.last().map(|&(_, idx)| idx))
                    .unwrap_or(0);
                let idx = push_outline_child(&mut nodes, parent, text, line_no, limits_active)?;
                list_stack.push((indent, idx));
            }
        }
    }

    if truncated {
        let idx = nodes.len();
        nodes.push(OutlineNode {
            label: "... (outline truncated at node limit)".to_string(),
            depth: 1,
            children: Vec::new(),
        });
        nodes[0].children.push(idx);
    }

    let mut out = String::from("mindmap\n");
    emit_mindmap_node(&nodes, 0, 2, &mut out)?;
    Ok(out)
}
