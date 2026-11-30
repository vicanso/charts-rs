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

//! Mermaid `classDiagram` / `classDiagram-v2` parser and pure-SVG renderer.

use std::collections::HashMap;

use super::super::color::Color;
use super::super::component::{Line, RawPath, Rect};
use super::super::error::{Error, Result};
use super::super::font::measure_text_width_family;
use super::super::util::Point;
use super::draw::{
    EdgeEnd, EdgeMarker, NodeShape, attach_edge_ends, build_routed_path, clip_point_to_rect,
    draw_cardinality_label, draw_edge_label, draw_edge_marker, draw_note_box,
};
use super::layout::{
    EdgeRouting, LayeredEdgeInput, LayeredGraph, LayeredNodeInput, LayeredSubgraphInput, NoteSide,
    sugiyama,
};
use super::preprocess::{Direction, SourceLine};
use super::style::{EDGE_STROKE_WIDTH, NODE_STROKE_WIDTH, SUBGRAPH_RADIUS, SUBGRAPH_STROKE_WIDTH};
use super::style::{
    StyleDirective, StyleProps, ensure_readable_text, mix_color, resolve_style,
    split_inline_classes, try_parse_style_directive, unquote_text,
};
use super::text::{FormattedText, draw_multiline_text, format_and_measure};
use super::{ClickLink, MermaidChart, maybe_open_link, parse_click_link};

#[derive(Clone, Debug)]
struct ClassMember {
    text: String,
    is_method: bool,
    is_abstract: bool,
    is_static: bool,
}

#[derive(Clone, Debug)]
struct ClassNode {
    id: String,
    display_name: Option<String>,
    annotation: Option<String>,
    fields: Vec<ClassMember>,
    methods: Vec<ClassMember>,
    is_note: bool,
    note_text: Option<String>,
    subgraph: Option<usize>,
    attach_to: Option<(usize, NoteSide)>,
    classes: Vec<String>,
    inline_style: StyleProps,
}

#[derive(Clone, Debug)]
struct ClassRelation {
    from: usize,
    to: usize,
    start_marker: EdgeMarker,
    end_marker: EdgeMarker,
    dashed: bool,
    card_left: Option<String>,
    card_right: Option<String>,
    label: Option<String>,
}

#[derive(Clone, Debug)]
struct ClassNamespace {
    title: String,
    parent: Option<usize>,
    inline_style: StyleProps,
}

#[derive(Clone, Copy, Debug)]
enum Scope {
    Namespace { idx: usize, open_line: usize },
    ClassBlock { idx: usize, open_line: usize },
}

#[derive(Debug)]
struct ParsedClassDiagram {
    direction: Direction,
    nodes: Vec<ClassNode>,
    node_map: HashMap<String, usize>,
    relations: Vec<ClassRelation>,
    namespaces: Vec<ClassNamespace>,
    namespace_map: HashMap<String, usize>,
    class_defs: HashMap<String, StyleProps>,
    links: HashMap<String, ClickLink>,
}

/// Converts balanced Mermaid `~T~` generic syntax into `<T>` while leaving
/// leading visibility `~` prefixes untouched.
fn format_generics(raw: &str) -> String {
    let chars: Vec<char> = raw.chars().collect();
    let mut out = String::with_capacity(raw.len());
    let mut depth = 0usize;
    let mut i = 0;

    while i < chars.len() {
        let ch = chars[i];
        if ch == '~' {
            let prev = i.checked_sub(1).map(|p| chars[p]);
            let opens_generic =
                prev.is_some_and(|p| p.is_alphanumeric() || p == '_' || p == '>') && depth == 0;
            let nested_open = depth > 0
                && i + 1 < chars.len()
                && !chars[i + 1].is_whitespace()
                && chars[i + 1] != '~'
                && prev.is_some_and(|p| p.is_alphanumeric() || p == '_');
            if opens_generic || nested_open {
                depth += 1;
                out.push('<');
            } else if depth > 0 {
                depth -= 1;
                out.push('>');
            } else {
                out.push('~');
            }
        } else {
            out.push(ch);
        }
        i += 1;
    }
    out
}

fn parse_member_line(raw: &str) -> ClassMember {
    let mut s = raw.trim().to_string();
    let mut is_abstract = false;
    let mut is_static = false;

    if s.ends_with('*') {
        is_abstract = true;
        s.pop();
        s = s.trim_end().to_string();
    } else if s.ends_with('$') {
        is_static = true;
        s.pop();
        s = s.trim_end().to_string();
    }

    // Handle classifier directly after parameter list, e.g. `+create()$ Order`.
    if let Some(rp) = s.find(')') {
        let after = &s[rp + 1..];
        if let Some(stripped) = after.strip_prefix('*') {
            is_abstract = true;
            s = format!("{}{}", &s[..=rp], stripped);
        } else if let Some(stripped) = after.strip_prefix('$') {
            is_static = true;
            s = format!("{}{}", &s[..=rp], stripped);
        }
    }

    let is_method = s.contains('(') && s.contains(')');
    let text = format_generics(s.trim());
    ClassMember {
        text,
        is_method,
        is_abstract,
        is_static,
    }
}

fn strip_generic_base(token: &str) -> (&str, Option<String>) {
    if let Some(pos) = token.find('~') {
        (&token[..pos], Some(format_generics(token)))
    } else {
        (token, None)
    }
}

impl ParsedClassDiagram {
    fn new() -> Self {
        Self {
            direction: Direction::TopBottom,
            nodes: Vec::new(),
            node_map: HashMap::new(),
            relations: Vec::new(),
            namespaces: Vec::new(),
            namespace_map: HashMap::new(),
            class_defs: HashMap::new(),
            links: HashMap::new(),
        }
    }

    fn ensure_class(
        &mut self,
        raw_tok: &str,
        explicit_display: Option<String>,
        current_ns: Option<usize>,
    ) -> usize {
        let (clean_tok, classes) = split_inline_classes(raw_tok);
        let formatted = format_generics(clean_tok.trim());
        let (base_id, generic_display) = strip_generic_base(clean_tok.trim());

        let key = if self.node_map.contains_key(&formatted) {
            formatted.clone()
        } else if generic_display.is_none() && self.node_map.contains_key(base_id) {
            base_id.to_string()
        } else {
            formatted.clone()
        };

        let idx = if let Some(&existing) = self.node_map.get(&key) {
            existing
        } else if let Some(&base_existing) = self.node_map.get(base_id)
            && generic_display.is_some()
        {
            base_existing
        } else {
            let new_idx = self.nodes.len();
            self.node_map.insert(key.clone(), new_idx);
            if generic_display.is_some() && !self.node_map.contains_key(base_id) {
                self.node_map.insert(base_id.to_string(), new_idx);
            }
            self.nodes.push(ClassNode {
                id: key,
                display_name: generic_display.or_else(|| Some(clean_tok.trim().to_string())),
                annotation: None,
                fields: Vec::new(),
                methods: Vec::new(),
                is_note: false,
                note_text: None,
                subgraph: current_ns,
                attach_to: None,
                classes: Vec::new(),
                inline_style: StyleProps::default(),
            });
            new_idx
        };

        let node = &mut self.nodes[idx];
        if let Some(d) = explicit_display {
            node.display_name = Some(d);
        }
        for cls in classes {
            if !node.classes.contains(&cls) {
                node.classes.push(cls);
            }
        }
        if node.subgraph.is_none() && current_ns.is_some() {
            node.subgraph = current_ns;
        }
        idx
    }
}

fn extract_leading_quoted(s: &str) -> (Option<String>, &str) {
    let t = s.trim_start();
    if let Some(after_q) = t.strip_prefix('"') {
        let mut escaped = false;
        for (i, ch) in after_q.char_indices() {
            if escaped {
                escaped = false;
                continue;
            }
            if ch == '\\' {
                escaped = true;
                continue;
            }
            if ch == '"' {
                let card = after_q[..i].replace("\\\"", "\"");
                return (Some(card), after_q[i + 1..].trim());
            }
        }
    }
    (None, t)
}

fn extract_trailing_quoted(s: &str) -> (&str, Option<String>) {
    let t = s.trim_end();
    if let Some(before_end) = t.strip_suffix('"')
        && let Some(open) = before_end.rfind('"')
        && open > 0
        && before_end[..open].ends_with(char::is_whitespace)
    {
        let card = before_end[open + 1..].replace("\\\"", "\"");
        return (before_end[..open].trim(), Some(card));
    }
    (t, None)
}

fn parse_left_rel_marker(raw: &str) -> (&str, EdgeMarker) {
    let s = raw.trim_end();
    if let Some(p) = s.strip_suffix("<|") {
        (p.trim_end(), EdgeMarker::HollowTriangle)
    } else if let Some(p) = s.strip_suffix('*') {
        (p.trim_end(), EdgeMarker::FilledDiamond)
    } else if let Some(p) = s.strip_suffix("()") {
        (p.trim_end(), EdgeMarker::Lollipop)
    } else if let Some(p) = s.strip_suffix('<') {
        (p.trim_end(), EdgeMarker::OpenArrow)
    } else if let Some(p) = s.strip_suffix('o')
        && (p.is_empty() || p.ends_with(char::is_whitespace))
    {
        (p.trim_end(), EdgeMarker::HollowDiamond)
    } else {
        (s, EdgeMarker::None)
    }
}

fn parse_right_rel_marker(raw: &str) -> (EdgeMarker, &str) {
    let s = raw.trim_start();
    if let Some(r) = s.strip_prefix("|>") {
        (EdgeMarker::HollowTriangle, r.trim_start())
    } else if let Some(r) = s.strip_prefix('*') {
        (EdgeMarker::FilledDiamond, r.trim_start())
    } else if let Some(r) = s.strip_prefix("()") {
        (EdgeMarker::Lollipop, r.trim_start())
    } else if let Some(r) = s.strip_prefix('>') {
        (EdgeMarker::OpenArrow, r.trim_start())
    } else if let Some(r) = s.strip_prefix('o')
        && (r.is_empty() || r.starts_with(char::is_whitespace))
    {
        (EdgeMarker::HollowDiamond, r.trim_start())
    } else {
        (EdgeMarker::None, s)
    }
}

fn find_rel_stem(line: &str) -> Option<(usize, bool)> {
    let mut in_quotes = false;
    let mut escaped = false;
    let mut bracket = 0i32;
    let mut tilde = 0usize;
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
        if ch == '[' {
            bracket += 1;
        } else if ch == ']' {
            bracket = (bracket - 1).max(0);
        } else if ch == '~' {
            if tilde == 0 && i > 0 {
                tilde += 1;
            } else if tilde > 0 {
                tilde = 0;
            }
        } else if bracket == 0 && tilde == 0 {
            if line[i..].starts_with("--") && !line[i..].starts_with("---") {
                return Some((i, false));
            }
            if line[i..].starts_with("..") && !line[i..].starts_with("...") {
                return Some((i, true));
            }
        }
    }
    None
}

fn split_label_outside_quotes(s: &str) -> (&str, Option<String>) {
    let mut in_quotes = false;
    let mut escaped = false;
    for (i, ch) in s.char_indices() {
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
        if ch == ':' && !s[i..].starts_with(":::") {
            let lbl = unquote_text(&s[i + 1..]);
            return (
                s[..i].trim(),
                (!lbl.is_empty()).then_some(format_generics(&lbl)),
            );
        }
    }
    (s.trim(), None)
}

#[derive(Debug)]
struct ParsedRel<'a> {
    left_cls: &'a str,
    right_cls: &'a str,
    start_marker: EdgeMarker,
    end_marker: EdgeMarker,
    dashed: bool,
    card_left: Option<String>,
    card_right: Option<String>,
    label: Option<String>,
}

fn try_parse_relation(trimmed: &str) -> Option<ParsedRel<'_>> {
    let (main_part, label) = split_label_outside_quotes(trimmed);
    let (stem_pos, dashed) = find_rel_stem(main_part)?;
    let (lhs_after_marker, start_marker) = parse_left_rel_marker(&main_part[..stem_pos]);
    let (end_marker, rhs_after_marker) = parse_right_rel_marker(&main_part[stem_pos + 2..]);
    let (left_cls_raw, card_left) = extract_trailing_quoted(lhs_after_marker);
    let (card_right, right_cls_raw) = extract_leading_quoted(rhs_after_marker);

    let left_cls = left_cls_raw.trim();
    let right_cls = right_cls_raw.trim();
    if left_cls.is_empty() || right_cls.is_empty() {
        return None;
    }
    // Ensure endpoints look like class identifiers (with optional `~...~` and `:::cls`) rather than arbitrary sentences.
    if left_cls.contains(char::is_whitespace) && !left_cls.contains('~') {
        return None;
    }
    if right_cls.contains(char::is_whitespace) && !right_cls.contains('~') {
        return None;
    }

    Some(ParsedRel {
        left_cls,
        right_cls,
        start_marker,
        end_marker,
        dashed,
        card_left,
        card_right,
        label,
    })
}

fn parse_class_decl_header(rest: &str, line_no: usize) -> Result<(&str, Option<String>)> {
    let r = rest.trim();
    if r.is_empty() {
        return Err(Error::Mermaid {
            line: Some(line_no),
            message: "expected class name after `class`".to_string(),
        });
    }
    if let Some(lb) = r.find('[')
        && let Some(rb) = r.rfind(']')
        && rb > lb
    {
        let id = r[..lb].trim();
        let display = unquote_text(&r[lb + 1..rb]);
        return Ok((id, Some(display)));
    }
    Ok((r, None))
}

fn parse_class_diagram(lines: &[SourceLine]) -> Result<ParsedClassDiagram> {
    let mut cd = ParsedClassDiagram::new();
    let mut scopes: Vec<Scope> = Vec::new();
    let mut in_acc_descr_block = false;

    for sl in lines {
        let trimmed = sl.text.trim();
        if trimmed.is_empty() {
            continue;
        }
        if in_acc_descr_block {
            if trimmed.contains('}') {
                in_acc_descr_block = false;
            }
            continue;
        }
        if let Some(rest) = trimmed
            .strip_prefix("click ")
            .or_else(|| trimmed.strip_prefix("link "))
        {
            if let Some((id, link)) = parse_click_link(rest) {
                cd.links.insert(id, link);
            }
            continue;
        }
        if trimmed.starts_with("accTitle") || trimmed.starts_with("callback ") {
            continue;
        }
        if trimmed.starts_with("accDescr") {
            if trimmed.contains('{') && !trimmed.contains('}') {
                in_acc_descr_block = true;
            }
            continue;
        }

        if trimmed == "}" {
            if scopes.pop().is_none() {
                return Err(Error::Mermaid {
                    line: Some(sl.line_no),
                    message: "unexpected `}` with no matching `{`".to_string(),
                });
            }
            continue;
        }

        // Inside `class Foo { ... }` body: parse annotation or class member lines.
        if let Some(Scope::ClassBlock { idx, .. }) = scopes.last().copied() {
            if trimmed.starts_with("<<") && trimmed.ends_with(">>") && trimmed.len() > 4 {
                cd.nodes[idx].annotation = Some(trimmed.to_string());
            } else {
                let member = parse_member_line(trimmed);
                if member.is_method {
                    cd.nodes[idx].methods.push(member);
                } else {
                    cd.nodes[idx].fields.push(member);
                }
            }
            continue;
        }

        let current_ns = scopes.iter().rev().find_map(|s| match s {
            Scope::Namespace { idx, .. } => Some(*idx),
            Scope::ClassBlock { .. } => None,
        });

        if let Some(rest) = trimmed.strip_prefix("direction")
            && rest.starts_with(char::is_whitespace)
        {
            let dir_tok = rest.trim();
            let dir = Direction::from_token(dir_tok).ok_or_else(|| Error::Mermaid {
                line: Some(sl.line_no),
                message: format!("unknown direction `{dir_tok}`"),
            })?;
            if scopes.is_empty() {
                cd.direction = dir;
            }
            continue;
        }

        if let Some(rest) = trimmed.strip_prefix("class")
            && rest.starts_with(char::is_whitespace)
            && {
                let r = rest.trim();
                r.ends_with('{')
                    || r.contains('[')
                    || r.contains('~')
                    || !r.contains(char::is_whitespace)
            }
        {
            let rest = rest.trim();
            if let Some(header) = rest.strip_suffix('{') {
                let (id_raw, display_opt) = parse_class_decl_header(header, sl.line_no)?;
                let idx = cd.ensure_class(id_raw, display_opt, current_ns);
                scopes.push(Scope::ClassBlock {
                    idx,
                    open_line: sl.line_no,
                });
            } else {
                let (id_raw, display_opt) = parse_class_decl_header(rest, sl.line_no)?;
                cd.ensure_class(id_raw, display_opt, current_ns);
            }
            continue;
        }

        if let Some(directive) = try_parse_style_directive(trimmed, sl.line_no)? {
            match directive {
                StyleDirective::ClassDef(name, props) => {
                    cd.class_defs.entry(name).or_default().merge_from(&props);
                }
                StyleDirective::ClassAssign { ids, classes } => {
                    for id in ids {
                        let idx = cd.ensure_class(&id, None, current_ns);
                        for cls in &classes {
                            if !cd.nodes[idx].classes.contains(cls) {
                                cd.nodes[idx].classes.push(cls.clone());
                            }
                        }
                    }
                }
                StyleDirective::NodeStyle { ids, props } => {
                    for id in ids {
                        if let Some(&ns_idx) = cd.namespace_map.get(&id) {
                            cd.namespaces[ns_idx].inline_style.merge_from(&props);
                        } else {
                            let idx = cd.ensure_class(&id, None, current_ns);
                            cd.nodes[idx].inline_style.merge_from(&props);
                        }
                    }
                }
            }
            continue;
        }

        if let Some(rest) = trimmed.strip_prefix("namespace")
            && rest.starts_with(char::is_whitespace)
        {
            let rest = rest.trim();
            let Some(name_raw) = rest.strip_suffix('{').map(str::trim) else {
                return Err(Error::Mermaid {
                    line: Some(sl.line_no),
                    message: "expected `{` after `namespace <name>`".to_string(),
                });
            };
            if name_raw.is_empty() {
                return Err(Error::Mermaid {
                    line: Some(sl.line_no),
                    message: "empty namespace name".to_string(),
                });
            }
            let ns_title = unquote_text(name_raw);
            let ns_idx = cd.namespaces.len();
            cd.namespace_map.insert(ns_title.clone(), ns_idx);
            cd.namespaces.push(ClassNamespace {
                title: ns_title,
                parent: current_ns,
                inline_style: StyleProps::default(),
            });
            scopes.push(Scope::Namespace {
                idx: ns_idx,
                open_line: sl.line_no,
            });
            continue;
        }

        if let Some(rest) = trimmed.strip_prefix("note")
            && rest.starts_with(char::is_whitespace)
        {
            let r = rest.trim();
            if let Some(after_for) = r
                .strip_prefix("for")
                .filter(|x| x.starts_with(char::is_whitespace))
            {
                let after_for = after_for.trim();
                let Some((target_raw, note_body)) = after_for.split_once(char::is_whitespace)
                else {
                    return Err(Error::Mermaid {
                        line: Some(sl.line_no),
                        message: "expected `note for <ClassName> \"text\"`".to_string(),
                    });
                };
                let target_idx = cd.ensure_class(target_raw.trim(), None, current_ns);
                let note_ns = cd.nodes[target_idx].subgraph;
                let note_idx = cd.nodes.len();
                cd.nodes.push(ClassNode {
                    id: format!("__note_{note_idx}"),
                    display_name: None,
                    annotation: None,
                    fields: Vec::new(),
                    methods: Vec::new(),
                    is_note: true,
                    note_text: Some(unquote_text(note_body.trim())),
                    subgraph: note_ns,
                    attach_to: Some((target_idx, NoteSide::Right)),
                    classes: Vec::new(),
                    inline_style: StyleProps::default(),
                });
            } else {
                let note_idx = cd.nodes.len();
                cd.nodes.push(ClassNode {
                    id: format!("__note_{note_idx}"),
                    display_name: None,
                    annotation: None,
                    fields: Vec::new(),
                    methods: Vec::new(),
                    is_note: true,
                    note_text: Some(unquote_text(r)),
                    subgraph: current_ns,
                    attach_to: None,
                    classes: Vec::new(),
                    inline_style: StyleProps::default(),
                });
            }
            continue;
        }

        if trimmed.starts_with("<<")
            && let Some(end) = trimmed.find(">>")
        {
            let ann = trimmed[..=end + 1].to_string();
            let target = trimmed[end + 2..].trim();
            if target.is_empty() {
                return Err(Error::Mermaid {
                    line: Some(sl.line_no),
                    message: "expected class name after annotation".to_string(),
                });
            }
            let idx = cd.ensure_class(target, None, current_ns);
            cd.nodes[idx].annotation = Some(ann);
            continue;
        }

        if let Some(rel) = try_parse_relation(trimmed) {
            let from = cd.ensure_class(rel.left_cls, None, current_ns);
            let to = cd.ensure_class(rel.right_cls, None, current_ns);
            cd.relations.push(ClassRelation {
                from,
                to,
                start_marker: rel.start_marker,
                end_marker: rel.end_marker,
                dashed: rel.dashed,
                card_left: rel.card_left,
                card_right: rel.card_right,
                label: rel.label,
            });
            continue;
        }

        if let Some((cls_raw, member_raw)) = trimmed.split_once(':')
            && !trimmed.contains(":::")
        {
            let cls_tok = cls_raw.trim();
            let mem_raw = member_raw.trim();
            if cls_tok.is_empty() || cls_tok.contains(char::is_whitespace) {
                return Err(Error::Mermaid {
                    line: Some(sl.line_no),
                    message: format!("invalid class member syntax `{trimmed}`"),
                });
            }
            let idx = cd.ensure_class(cls_tok, None, current_ns);
            if mem_raw.starts_with("<<") && mem_raw.ends_with(">>") && mem_raw.len() > 4 {
                cd.nodes[idx].annotation = Some(mem_raw.to_string());
            } else if !mem_raw.is_empty() {
                let m = parse_member_line(mem_raw);
                if m.is_method {
                    cd.nodes[idx].methods.push(m);
                } else {
                    cd.nodes[idx].fields.push(m);
                }
            }
            continue;
        }

        return Err(Error::Mermaid {
            line: Some(sl.line_no),
            message: format!("invalid classDiagram statement `{trimmed}`"),
        });
    }

    if let Some(scope) = scopes.last() {
        let (line, kind) = match *scope {
            Scope::Namespace { open_line, .. } => (open_line, "namespace"),
            Scope::ClassBlock { open_line, .. } => (open_line, "class"),
        };
        return Err(Error::Mermaid {
            line: Some(line),
            message: format!("unclosed `{kind}` block (missing `}}`)"),
        });
    }

    Ok(cd)
}

pub(crate) fn render(
    chart: &MermaidChart,
    theme_name: &str,
    fm_title: Option<&str>,
    lines: &[SourceLine],
) -> Result<(String, f32, f32)> {
    let mut cd = parse_class_diagram(lines)?;
    if cd.nodes.is_empty() && cd.namespaces.is_empty() {
        return Err(Error::Mermaid {
            line: lines.first().map(|l| l.line_no),
            message: "classDiagram has no classes".to_string(),
        });
    }

    for ns_idx in 0..cd.namespaces.len() {
        let has_member = cd.nodes.iter().any(|n| n.subgraph == Some(ns_idx))
            || cd.namespaces.iter().any(|s| s.parent == Some(ns_idx));
        if !has_member {
            cd.nodes.push(ClassNode {
                id: format!("__ns_anchor_{ns_idx}"),
                display_name: None,
                annotation: None,
                fields: Vec::new(),
                methods: Vec::new(),
                is_note: false,
                note_text: None,
                subgraph: Some(ns_idx),
                attach_to: None,
                classes: Vec::new(),
                inline_style: StyleProps::default(),
            });
        }
    }

    let (theme, palette) = chart.resolve_theme_and_palette(theme_name);
    let font_family = chart.resolved_font_family(&theme);
    let header_font_size = 13.5_f32;
    let ann_font_size = 11.5_f32;
    let member_font_size = 12.0_f32;
    let edge_font_size = 12.0_f32;
    let card_font_size = 11.0_f32;
    let note_font_size = 12.0_f32;
    let ns_font_size = 13.0_f32;
    let row_h = 20.0_f32;
    let pad_x = 14.0_f32;

    struct MeasuredClass {
        is_anchor: bool,
        w: f32,
        h: f32,
        header_h: f32,
        fields_h: f32,
        ann_ft: Option<FormattedText>,
        name_ft: FormattedText,
        note_ft: Option<FormattedText>,
    }

    let mut measured = Vec::with_capacity(cd.nodes.len());
    let mut layout_nodes = Vec::with_capacity(cd.nodes.len());

    for n in &cd.nodes {
        let is_anchor = n.id.starts_with("__ns_anchor_");
        if is_anchor {
            layout_nodes.push(LayeredNodeInput {
                width: 40.0,
                height: 20.0,
                subgraph: n.subgraph,
                attach_to: None,
                center_port: true,
                diamond_ports: false,
            });
            measured.push(MeasuredClass {
                is_anchor: true,
                w: 40.0,
                h: 20.0,
                header_h: 20.0,
                fields_h: 0.0,
                ann_ft: None,
                name_ft: format_and_measure("", &font_family, header_font_size),
                note_ft: None,
            });
            continue;
        }
        if n.is_note {
            let nft = format_and_measure(
                n.note_text.as_deref().unwrap_or(""),
                &font_family,
                note_font_size,
            );
            let w = (nft.width + 26.0).max(68.0);
            let h = (nft.height + 16.0).max(34.0);
            layout_nodes.push(LayeredNodeInput {
                width: w,
                height: h,
                subgraph: n.subgraph,
                attach_to: n.attach_to,
                center_port: false,
                diamond_ports: false,
            });
            measured.push(MeasuredClass {
                is_anchor: false,
                w,
                h,
                header_h: 0.0,
                fields_h: 0.0,
                ann_ft: None,
                name_ft: format_and_measure("", &font_family, header_font_size),
                note_ft: Some(nft),
            });
            continue;
        }

        let display = n.display_name.as_deref().unwrap_or(&n.id);
        let name_ft = format_and_measure(display, &font_family, header_font_size);
        let ann_ft = n
            .annotation
            .as_deref()
            .map(|a| format_and_measure(a, &font_family, ann_font_size));

        let mut max_w = name_ft.width + pad_x * 2.0;
        if let Some(ref aft) = ann_ft {
            max_w = max_w.max(aft.width + pad_x * 2.0);
        }
        for m in n.fields.iter().chain(n.methods.iter()) {
            let mw = measure_text_width_family(&font_family, member_font_size, &m.text)
                .map(|b| b.width())
                .unwrap_or_else(|_| m.text.chars().count() as f32 * member_font_size * 0.6);
            max_w = max_w.max(mw + pad_x * 2.0);
        }
        let w = max_w.max(108.0);

        let header_h = if let Some(ref aft) = ann_ft {
            aft.height + name_ft.height + 16.0
        } else {
            name_ft.height + 16.0
        };
        let fields_h = if n.fields.is_empty() {
            0.0
        } else {
            n.fields.len() as f32 * row_h + 10.0
        };
        let methods_h = if n.methods.is_empty() {
            0.0
        } else {
            n.methods.len() as f32 * row_h + 10.0
        };
        let h = header_h + fields_h + methods_h;

        layout_nodes.push(LayeredNodeInput {
            width: w,
            height: h,
            subgraph: n.subgraph,
            attach_to: None,
            center_port: false,
            diamond_ports: false,
        });
        measured.push(MeasuredClass {
            is_anchor: false,
            w,
            h,
            header_h,
            fields_h,
            ann_ft,
            name_ft,
            note_ft: None,
        });
    }

    let mut ns_labels = Vec::with_capacity(cd.namespaces.len());
    let mut layout_subgraphs = Vec::with_capacity(cd.namespaces.len());
    for ns in &cd.namespaces {
        let ft = format_and_measure(&ns.title, &font_family, ns_font_size);
        layout_subgraphs.push(LayeredSubgraphInput {
            parent: ns.parent,
            title_width: ft.width,
            title_height: ft.height,
            concurrent_region: false,
            direction: None,
        });
        ns_labels.push(ft);
    }

    let layout_edges: Vec<LayeredEdgeInput> = cd
        .relations
        .iter()
        .map(|r| {
            let label_size = if r.from == r.to {
                r.label.as_deref().map(|lbl| {
                    let ft = format_and_measure(lbl, &font_family, edge_font_size);
                    (ft.width + 14.0, ft.height + 5.0)
                })
            } else {
                None
            };
            LayeredEdgeInput {
                from: r.from,
                to: r.to,
                has_label: r.label.is_some() || r.card_left.is_some() || r.card_right.is_some(),
                label_size,
                min_len: 1,
                hidden: false,
            }
        })
        .collect();

    let is_horizontal = matches!(cd.direction, Direction::LeftRight | Direction::RightLeft);
    let mut loops_per_node = vec![0usize; cd.nodes.len()];
    for r in &cd.relations {
        if r.from == r.to {
            loops_per_node[r.from] += 1;
        }
    }
    let max_loops_per_node = loops_per_node.iter().copied().max().unwrap_or(0);

    let mut layout = sugiyama::layout(&LayeredGraph {
        direction: cd.direction,
        routing: EdgeRouting::Orthogonal,
        rank_sep_extra: 32.0,
        node_sep_extra: if is_horizontal && max_loops_per_node > 0 {
            28.0 + (max_loops_per_node.saturating_sub(1) as f32) * 30.0
        } else {
            0.0
        },
        nodes: layout_nodes,
        edges: layout_edges,
        subgraphs: layout_subgraphs,
        same_rank_groups: vec![],
    });

    // Prepare UML relations, routing LR/RL self-loops out of the TOP edge of the
    // class box (keeping them clear of outgoing LR parallel edges and any notes/nodes
    // above) and staggering stacked TB/BT self-loops.
    struct PreparedRelation<'a> {
        pts: Vec<Point>,
        start_marker: EdgeMarker,
        end_marker: EdgeMarker,
        dashed: bool,
        is_self_loop: bool,
        has_cards: bool,
        card_left: Option<&'a str>,
        card_right: Option<&'a str>,
        label_ft: Option<FormattedText>,
    }

    let mut prepared_rels: Vec<PreparedRelation<'_>> = Vec::with_capacity(cd.relations.len());
    let mut self_loop_seen = vec![0usize; cd.nodes.len()];
    let mut prev_top_loop_y: Vec<Option<f32>> = vec![None; cd.nodes.len()];
    let mut prev_right_loop_x: Vec<Option<f32>> = vec![None; cd.nodes.len()];
    let mut ns_top_required: Vec<Option<f32>> = vec![None; cd.namespaces.len()];

    for (rel_idx, r) in cd.relations.iter().enumerate() {
        let routed = &layout.edges[rel_idx];
        if routed.waypoints.len() < 2 {
            continue;
        }
        let label_ft = r
            .label
            .as_deref()
            .map(|lbl| format_and_measure(lbl, &font_family, edge_font_size));

        let mut pts = routed.waypoints.clone();
        if routed.self_loop {
            let k = self_loop_seen[r.from];
            self_loop_seen[r.from] += 1;
            let p = layout.nodes[r.from];
            let m = &measured[r.from];
            let pill_w = label_ft.as_ref().map_or(0.0, |ft| ft.width + 14.0);
            let pill_h = label_ft.as_ref().map_or(0.0, |ft| ft.height + 5.0);

            if is_horizontal {
                let y0 = p.cy - m.h * 0.5;
                let max_dx = (m.w * 0.42).max(12.0);
                let dx = ((m.w * 0.22).clamp(16.0, 28.0) + k as f32 * 6.0).min(max_dx);
                let base_depth = if r.card_left.is_some() || r.card_right.is_some() {
                    38.0
                } else {
                    32.0
                };
                let mut y1 = y0 - base_depth;
                if let Some(prev_top) = prev_top_loop_y[r.from] {
                    y1 = y1.min(prev_top - pill_h * 0.5 - 16.0);
                }

                // Clear any sibling class or note sitting above the target box.
                for _ in 0..4 {
                    let loop_x0 = (p.cx - dx - 16.0).min(p.cx - pill_w * 0.5 - 4.0);
                    let loop_x1 = (p.cx + dx + 16.0).max(p.cx + pill_w * 0.5 + 4.0);
                    let loop_y0 = y1 - pill_h * 0.5 - 4.0;
                    let loop_y1 = y0 - 2.0;
                    let mut raise_to = y1;
                    for (u, om) in measured.iter().enumerate() {
                        if u == r.from || om.is_anchor {
                            continue;
                        }
                        let op = layout.nodes[u];
                        let ox0 = op.cx - om.w * 0.5 - 6.0;
                        let ox1 = op.cx + om.w * 0.5 + 6.0;
                        let oy0 = op.cy - om.h * 0.5 - 6.0;
                        let oy1 = op.cy + om.h * 0.5 + 6.0;
                        if loop_x1 > ox0 && loop_x0 < ox1 && loop_y1 > oy0 && loop_y0 < oy1 {
                            raise_to = raise_to.min(oy0 - pill_h * 0.5 - 10.0);
                        }
                    }
                    if raise_to >= y1 - 0.5 {
                        break;
                    }
                    y1 = raise_to;
                }

                let top_with_pill = y1 - pill_h * 0.5 - 4.0;
                prev_top_loop_y[r.from] = Some(y1 - pill_h * 0.5);
                if let Some(mut ns_cur) = cd.nodes[r.from].subgraph {
                    let mut guard = 0;
                    while guard <= cd.namespaces.len() {
                        let req = ns_top_required[ns_cur]
                            .map_or(top_with_pill, |prev| prev.min(top_with_pill));
                        ns_top_required[ns_cur] = Some(req);
                        if let Some(parent) = cd.namespaces[ns_cur].parent {
                            ns_cur = parent;
                            guard += 1;
                        } else {
                            break;
                        }
                    }
                }

                pts = vec![
                    Point::from((p.cx - dx, y0)),
                    Point::from((p.cx - dx, y1)),
                    Point::from((p.cx + dx, y1)),
                    Point::from((p.cx + dx, y0)),
                ];
            } else {
                if k > 0 {
                    let x0 = p.cx + m.w * 0.5;
                    let dy = (m.h * 0.25 + k as f32 * 6.0).min((m.h * 0.42).max(8.0));
                    let x1 = prev_right_loop_x[r.from].unwrap_or(x0 + 28.0) + 34.0;
                    pts = vec![
                        Point::from((x0, p.cy - dy)),
                        Point::from((x1, p.cy - dy)),
                        Point::from((x1, p.cy + dy)),
                        Point::from((x0, p.cy + dy)),
                    ];
                }
                prev_right_loop_x[r.from] = Some(pts[1].x + pill_w * 0.5);
            }
        } else {
            let end_of = |u: usize| -> EdgeEnd {
                let p = layout.nodes[u];
                EdgeEnd::Shape {
                    shape: NodeShape::Rect,
                    cx: p.cx,
                    cy: p.cy,
                    w: measured[u].w,
                    h: measured[u].h,
                }
            };
            attach_edge_ends(
                &mut pts,
                EdgeRouting::Orthogonal,
                end_of(r.from),
                end_of(r.to),
                is_horizontal,
            );
        }

        prepared_rels.push(PreparedRelation {
            pts,
            start_marker: r.start_marker,
            end_marker: r.end_marker,
            dashed: r.dashed,
            is_self_loop: routed.self_loop,
            has_cards: r.card_left.is_some() || r.card_right.is_some(),
            card_left: r.card_left.as_deref(),
            card_right: r.card_right.as_deref(),
            label_ft,
        });
    }

    // Expand enclosing namespace borders upward if a top self-loop intrudes on the
    // namespace header or top border.
    for ns_idx in 0..cd.namespaces.len() {
        if let Some(req_top) = ns_top_required[ns_idx]
            && layout.subgraphs[ns_idx].visible
        {
            let b = &mut layout.subgraphs[ns_idx];
            let title_pad = 10.0 + ns_labels[ns_idx].height + 8.0;
            let new_top = (req_top - title_pad).min(b.y);
            if new_top < b.y {
                b.height += b.y - new_top;
                b.y = new_top;
            }
        }
    }

    // Collect cardinality positions (for obstacle avoidance) and initial label mids.
    let mut deferred_cards: Vec<(Point, (f32, f32), &str)> = Vec::new();
    let mut card_rects: Vec<(f32, f32, f32, f32)> = Vec::new();
    let mut deferred_labels: Vec<(usize, Point, FormattedText)> = Vec::new();

    for (prep_idx, pr) in prepared_rels.iter().enumerate() {
        let (_, mid, start_dir, end_dir) = build_routed_path(&pr.pts, EdgeRouting::Orthogonal);
        for (pt, dir, card_opt) in [
            (pr.pts[0], (-start_dir.0, -start_dir.1), pr.card_left),
            (*pr.pts.last().unwrap(), end_dir, pr.card_right),
        ] {
            if let Some(card) = card_opt {
                deferred_cards.push((pt, dir, card));
                let len = dir.0.hypot(dir.1);
                if len >= 1e-4 {
                    let (ux, uy) = (dir.0 / len, dir.1 / len);
                    let (px, py) = (-uy, ux);
                    let pos =
                        Point::from((pt.x - ux * 24.0 + px * 13.0, pt.y - uy * 24.0 + py * 13.0));
                    let ft = format_and_measure(card, &font_family, card_font_size);
                    card_rects.push((
                        pos.x - ft.width * 0.5 - 4.0,
                        pos.y - ft.height * 0.5 - 2.0,
                        pos.x + ft.width * 0.5 + 4.0,
                        pos.y + ft.height * 0.5 + 2.0,
                    ));
                }
            }
        }
        if let Some(ref ft) = pr.label_ft {
            deferred_labels.push((prep_idx, mid, ft.clone()));
        }
    }

    // De-collide overlapping edge label pills (e.g. parallel edges in TB or LR).
    let mut node_obstacles: Vec<(f32, f32, f32, f32)> = cd
        .nodes
        .iter()
        .enumerate()
        .filter(|(u, _)| !measured[*u].is_anchor)
        .map(|(u, _)| {
            let p = layout.nodes[u];
            let m = &measured[u];
            (
                p.cx - m.w * 0.5,
                p.cy - m.h * 0.5,
                p.cx + m.w * 0.5,
                p.cy + m.h * 0.5,
            )
        })
        .collect();
    node_obstacles.extend(card_rects);

    let mut resolved_labels = resolve_class_label_positions(
        &deferred_labels,
        &prepared_rels
            .iter()
            .map(|pr| (&pr.pts[..], pr.has_cards))
            .collect::<Vec<_>>(),
        &node_obstacles,
    );

    // Track true outer bounds across nodes, namespaces, self-loops, and final pills
    // so top self-loops or nudged pills never clip outside the canvas.
    let mut min_x = f32::MAX;
    let mut min_y = f32::MAX;
    let mut max_x = f32::MIN;
    let mut max_y = f32::MIN;
    for (u, m) in measured.iter().enumerate() {
        if m.is_anchor {
            continue;
        }
        let p = layout.nodes[u];
        min_x = min_x.min(p.cx - m.w * 0.5);
        min_y = min_y.min(p.cy - m.h * 0.5);
        max_x = max_x.max(p.cx + m.w * 0.5);
        max_y = max_y.max(p.cy + m.h * 0.5);
    }
    for b in &layout.subgraphs {
        if b.visible {
            min_x = min_x.min(b.x);
            min_y = min_y.min(b.y);
            max_x = max_x.max(b.x + b.width);
            max_y = max_y.max(b.y + b.height);
        }
    }
    for pr in &prepared_rels {
        if pr.is_self_loop {
            let pad_x = if is_horizontal { 24.0 } else { 12.0 };
            for pt in &pr.pts {
                min_x = min_x.min(pt.x - pad_x);
                min_y = min_y.min(pt.y - 12.0);
                max_x = max_x.max(pt.x + pad_x);
                max_y = max_y.max(pt.y + 12.0);
            }
        }
    }
    for (mid, ft) in &resolved_labels {
        let hw = ft.width * 0.5 + 7.0 + 8.0;
        let hh = ft.height * 0.5 + 2.5 + 8.0;
        min_x = min_x.min(mid.x - hw);
        min_y = min_y.min(mid.y - hh);
        max_x = max_x.max(mid.x + hw);
        max_y = max_y.max(mid.y + hh);
    }

    let shift_x = if min_x < 24.0 { 24.0 - min_x } else { 0.0 };
    let shift_y = if min_y < 24.0 { 24.0 - min_y } else { 0.0 };
    if shift_x > 0.0 || shift_y > 0.0 {
        for p in &mut layout.nodes {
            p.cx += shift_x;
            p.cy += shift_y;
        }
        for b in &mut layout.subgraphs {
            if b.visible {
                b.x += shift_x;
                b.y += shift_y;
            }
        }
        for pr in &mut prepared_rels {
            for pt in &mut pr.pts {
                pt.x += shift_x;
                pt.y += shift_y;
            }
        }
        for (pt, _, _) in &mut deferred_cards {
            pt.x += shift_x;
            pt.y += shift_y;
        }
        for (mid, _) in &mut resolved_labels {
            mid.x += shift_x;
            mid.y += shift_y;
        }
    }

    let layout_w = layout.width.max(max_x + shift_x + 24.0);
    let layout_h = layout.height.max(max_y + shift_y + 24.0);

    let title_text = if !chart.base.title.text.is_empty() {
        Some(chart.base.title.text.clone())
    } else {
        fm_title.map(str::to_string)
    };
    let header_h = super::compute_header_height(chart, title_text.as_deref(), &theme);
    let (content_w, center_shift) =
        super::compute_canvas_width(chart, title_text.as_deref(), &theme, layout_w);
    let content_h =
        (layout_h + header_h + chart.base.margin.top + chart.base.margin.bottom).max(1.0);

    let (mut canvas, out_w, out_h) = super::create_scaled_canvas(chart, content_w, content_h);
    if !palette.bg.is_transparent() {
        canvas.rect(Rect {
            fill: Some(palette.bg.into()),
            left: 0.0,
            top: 0.0,
            width: content_w,
            height: content_h,
            ..Default::default()
        });
    }
    super::draw_header(&mut canvas, chart, title_text.as_deref(), &theme, content_w);

    let mut cc = canvas.child(super::super::util::Box {
        left: chart.base.margin.left + center_shift,
        top: chart.base.margin.top + header_h,
        right: chart.base.margin.right,
        bottom: chart.base.margin.bottom,
    });

    // 1. Namespaces.
    for (ns_idx, ns) in cd.namespaces.iter().enumerate() {
        let b = layout.subgraphs[ns_idx];
        if !b.visible {
            continue;
        }
        let fill = ns
            .inline_style
            .fill
            .unwrap_or_else(|| palette.subgraph_fill(0));
        let stroke = ns.inline_style.stroke.unwrap_or(palette.subgraph_stroke);
        let stroke_w = ns
            .inline_style
            .stroke_width
            .unwrap_or(SUBGRAPH_STROKE_WIDTH);
        let text_color = ns.inline_style.color.unwrap_or_else(|| {
            if ns.inline_style.fill.is_some() || palette.subgraph_fill_override.is_some() {
                ensure_readable_text(fill, palette.muted_text)
            } else {
                palette.muted_text
            }
        });

        cc.rect(Rect {
            left: b.x,
            top: b.y,
            width: b.width,
            height: b.height,
            rx: Some(SUBGRAPH_RADIUS),
            ry: Some(SUBGRAPH_RADIUS),
            fill: Some(fill.into()),
            color: Some(stroke),
            stroke_width: Some(stroke_w),
            stroke_dash_array: ns.inline_style.stroke_dasharray.clone(),
            ..Default::default()
        });
        let title_ft = &ns_labels[ns_idx];
        draw_multiline_text(
            &mut cc,
            b.x + 10.0,
            b.y + 10.0 + title_ft.height * 0.5,
            title_ft,
            &font_family,
            ns_font_size,
            text_color,
            "start",
            true,
        );
    }

    // 2. Dashed note attachment connectors.
    for (u, n) in cd.nodes.iter().enumerate() {
        if n.is_note
            && let Some((target, _)) = n.attach_to
        {
            let np = layout.nodes[u];
            let tp = layout.nodes[target];
            let p0 = clip_point_to_rect(
                np.cx,
                np.cy,
                measured[u].w,
                measured[u].h,
                Point::from((tp.cx, tp.cy)),
            );
            let p1 = clip_point_to_rect(
                tp.cx,
                tp.cy,
                measured[target].w,
                measured[target].h,
                Point::from((np.cx, np.cy)),
            );
            cc.line(Line {
                color: Some(palette.note_stroke),
                stroke_width: 1.2,
                left: p0.x,
                top: p0.y,
                right: p1.x,
                bottom: p1.y,
                stroke_dash_array: Some("4,3".to_string()),
            });
        }
    }

    // 3. UML relationships (pass 1: paths & markers; pass 2: cardinality & edge labels).
    for pr in &prepared_rels {
        let (d, _, start_dir, end_dir) = build_routed_path(&pr.pts, EdgeRouting::Orthogonal);
        cc.raw_path(RawPath {
            d,
            fill: None,
            stroke: Some(palette.edge_stroke),
            stroke_width: EDGE_STROKE_WIDTH,
            stroke_dash_array: pr.dashed.then(|| "5,4".to_string()),
            stroke_linecap: Some("round"),
            stroke_linejoin: Some("round"),
            ..Default::default()
        });
        draw_edge_marker(
            &mut cc,
            pr.start_marker,
            pr.pts[0],
            (-start_dir.0, -start_dir.1),
            palette.edge_stroke,
            palette.opaque_bg,
            EDGE_STROKE_WIDTH,
        );
        draw_edge_marker(
            &mut cc,
            pr.end_marker,
            *pr.pts.last().unwrap(),
            end_dir,
            palette.edge_stroke,
            palette.opaque_bg,
            EDGE_STROKE_WIDTH,
        );
    }
    for (pt, dir, card) in deferred_cards {
        draw_cardinality_label(
            &mut cc,
            pt,
            dir,
            card,
            &palette,
            palette.text_color,
            &font_family,
            card_font_size,
        );
    }
    for (mid, ft) in resolved_labels {
        draw_edge_label(
            &mut cc,
            mid,
            &ft,
            &palette,
            palette.text_color,
            &font_family,
            edge_font_size,
        );
    }

    // 4. Class boxes and Note cards.
    for (u, n) in cd.nodes.iter().enumerate() {
        let m = &measured[u];
        if m.is_anchor {
            continue;
        }
        let pos = layout.nodes[u];
        if let Some(ref nft) = m.note_ft {
            draw_note_box(
                &mut cc,
                pos.cx,
                pos.cy,
                m.w,
                m.h,
                nft,
                &palette,
                &font_family,
                note_font_size,
            );
            continue;
        }

        let eff_style = resolve_style(&n.classes, &n.inline_style, &cd.class_defs);
        let fill = eff_style.fill.unwrap_or(palette.node_fill);
        let stroke = eff_style.stroke.unwrap_or(palette.node_stroke);
        let stroke_w = eff_style.stroke_width.unwrap_or(NODE_STROKE_WIDTH);
        let text_color = eff_style.color.unwrap_or(if eff_style.fill.is_some() {
            palette.text_color
        } else {
            palette.node_text_color
        });
        let header_fill = mix_color(fill, stroke, 0.14);

        let x = pos.cx - m.w * 0.5;
        let y = pos.cy - m.h * 0.5;
        let linked = maybe_open_link(&mut cc, chart, cd.links.get(&n.id));

        // Card body fill.
        cc.rect(Rect {
            left: x,
            top: y,
            width: m.w,
            height: m.h,
            rx: Some(4.0),
            ry: Some(4.0),
            fill: Some(fill.into()),
            color: None,
            ..Default::default()
        });

        // Header compartment shading.
        cc.rect(Rect {
            left: x,
            top: y,
            width: m.w,
            height: m.header_h,
            rx: Some(4.0),
            ry: Some(4.0),
            fill: Some(header_fill.into()),
            color: None,
            ..Default::default()
        });
        if !n.fields.is_empty() || !n.methods.is_empty() {
            cc.rect(Rect {
                left: x,
                top: y + m.header_h - 4.0,
                width: m.w,
                height: 4.0,
                fill: Some(header_fill.into()),
                color: None,
                ..Default::default()
            });
        }

        // Annotation + Class name.
        if let Some(ref aft) = m.ann_ft {
            let ann_color = mix_color(text_color, palette.accent, 0.35);
            draw_multiline_text(
                &mut cc,
                pos.cx,
                y + 7.0 + aft.height * 0.5,
                aft,
                &font_family,
                ann_font_size,
                ann_color,
                "middle",
                false,
            );
            draw_multiline_text(
                &mut cc,
                pos.cx,
                y + 9.0 + aft.height + m.name_ft.height * 0.5,
                &m.name_ft,
                &font_family,
                header_font_size,
                text_color,
                "middle",
                true,
            );
        } else {
            draw_multiline_text(
                &mut cc,
                pos.cx,
                y + m.header_h * 0.5,
                &m.name_ft,
                &font_family,
                header_font_size,
                text_color,
                "middle",
                true,
            );
        }

        let draw_members =
            |cc: &mut super::super::canvas::Canvas, members: &[ClassMember], top_y: f32| {
                for (i, member) in members.iter().enumerate() {
                    let cy = top_y + 5.0 + (i as f32 + 0.5) * row_h;
                    let ft = format_and_measure(&member.text, &font_family, member_font_size);
                    super::text::draw_multiline_text_styled(
                        cc,
                        x + pad_x,
                        cy,
                        &ft,
                        &font_family,
                        member_font_size,
                        text_color,
                        "start",
                        false,
                        member.is_abstract,
                    );
                    if member.is_static {
                        let measured_w = ft
                            .lines
                            .first()
                            .and_then(|l| {
                                super::super::font::measure_text_advance_family(
                                    &font_family,
                                    member_font_size,
                                    &l.text,
                                )
                                .ok()
                            })
                            .unwrap_or(ft.width);
                        if measured_w > 0.0 {
                            let uy = cy + member_font_size * 0.48;
                            cc.line(Line {
                                color: Some(text_color),
                                stroke_width: 1.0,
                                left: x + pad_x,
                                top: uy,
                                right: x + pad_x + measured_w,
                                bottom: uy,
                                ..Default::default()
                            });
                        }
                    }
                }
            };

        let mut cursor_y = y + m.header_h;
        if !n.fields.is_empty() {
            cc.line(Line {
                color: Some(stroke),
                stroke_width: 1.0,
                left: x,
                top: cursor_y,
                right: x + m.w,
                bottom: cursor_y,
                ..Default::default()
            });
            draw_members(&mut cc, &n.fields, cursor_y);
            cursor_y += m.fields_h;
        }
        if !n.methods.is_empty() {
            cc.line(Line {
                color: Some(stroke),
                stroke_width: 1.0,
                left: x,
                top: cursor_y,
                right: x + m.w,
                bottom: cursor_y,
                ..Default::default()
            });
            draw_members(&mut cc, &n.methods, cursor_y);
        }

        // Crisp outer card border drawn last (transparent fill avoids black SVG default).
        cc.rect(Rect {
            left: x,
            top: y,
            width: m.w,
            height: m.h,
            rx: Some(4.0),
            ry: Some(4.0),
            fill: Some(Color::transparent().into()),
            color: Some(stroke),
            stroke_width: Some(stroke_w),
            stroke_dash_array: eff_style.stroke_dasharray,
            ..Default::default()
        });
        if linked {
            cc.push_link_close();
        }
    }

    let svg = canvas.svg()?;
    Ok((svg, out_w, out_h))
}

fn pill_aabb(cx: f32, cy: f32, ft: &FormattedText) -> (f32, f32, f32, f32) {
    let hw = ft.width * 0.5 + 7.0;
    let hh = ft.height * 0.5 + 2.5;
    (cx - hw, cy - hh, cx + hw, cy + hh)
}

fn aabb_overlap_padded(a: (f32, f32, f32, f32), b: (f32, f32, f32, f32), pad: f32) -> bool {
    a.2 + pad > b.0 && b.2 + pad > a.0 && a.3 + pad > b.1 && b.3 + pad > a.1
}

fn polyline_total_len(pts: &[Point]) -> f32 {
    pts.windows(2)
        .map(|w| (w[1].x - w[0].x).hypot(w[1].y - w[0].y))
        .sum()
}

fn point_and_tangent_at_arc(pts: &[Point], s: f32) -> (Point, (f32, f32)) {
    let total = polyline_total_len(pts);
    if pts.len() < 2 || total < 1e-4 {
        return (pts.first().copied().unwrap_or_default(), (1.0, 0.0));
    }
    let target = s.clamp(0.0, total);
    let mut acc = 0.0_f32;
    for w in pts.windows(2) {
        let dx = w[1].x - w[0].x;
        let dy = w[1].y - w[0].y;
        let seg = dx.hypot(dy);
        if seg < 1e-4 {
            continue;
        }
        if acc + seg >= target - 1e-4 {
            let t = ((target - acc) / seg).clamp(0.0, 1.0);
            return (
                Point::from((w[0].x + dx * t, w[0].y + dy * t)),
                (dx / seg, dy / seg),
            );
        }
        acc += seg;
    }
    let n = pts.len();
    let dx = pts[n - 1].x - pts[n - 2].x;
    let dy = pts[n - 1].y - pts[n - 2].y;
    let seg = dx.hypot(dy).max(1.0);
    (pts[n - 1], (dx / seg, dy / seg))
}

fn find_clear_pill_pos(
    orig_mid: Point,
    ft: &FormattedText,
    pts: &[Point],
    has_cards: bool,
    placed: &[(f32, f32, f32, f32)],
    obstacles: &[(f32, f32, f32, f32)],
) -> Point {
    let total = polyline_total_len(pts);
    let (_, (tx0, ty0)) = point_and_tangent_at_arc(pts, total * 0.5);
    let vertical = ty0.abs() > tx0.abs();
    let pill_w = ft.width + 14.0;
    let pill_h = ft.height + 5.0;
    let along = tx0.abs() * pill_w + ty0.abs() * pill_h;
    let end_pad = (if has_cards { 26.0 } else { 13.0 }) + along * 0.5;
    let (perp_x, perp_y) = if vertical { (1.0, 0.0) } else { (0.0, 1.0) };

    let ds_opts: [f32; 11] = [
        0.0, -14.0, 14.0, -24.0, 24.0, -34.0, 34.0, -46.0, 46.0, -58.0, 58.0,
    ];
    let dp_opts: Vec<f32> = if !vertical {
        vec![0.0, -26.0, 26.0, -52.0, 52.0, -78.0, 78.0, -104.0, 104.0]
    } else {
        let half_step = pill_w * 0.5 + 18.0;
        let full_step = pill_w + 24.0;
        vec![
            0.0, -28.0, 28.0, -half_step, half_step, -full_step, full_step,
        ]
    };

    let mut candidates: Vec<(f32, Point)> = Vec::new();
    for &dp in &dp_opts {
        for &ds in &ds_opts {
            let base = if ds.abs() < 1e-3 {
                orig_mid
            } else {
                let s = if total > 2.0 * end_pad {
                    let s_cand = total * 0.5 + ds;
                    if s_cand < end_pad || s_cand > total - end_pad {
                        continue;
                    }
                    s_cand
                } else {
                    (total * 0.5 + ds).clamp(total * 0.15, total * 0.85)
                };
                point_and_tangent_at_arc(pts, s).0
            };
            let cand = Point::from((base.x + perp_x * dp, base.y + perp_y * dp));
            let score = dp.abs() * 1.4 + ds.abs() * 0.45;
            candidates.push((score, cand));
        }
    }
    candidates.sort_by(|a, b| a.0.total_cmp(&b.0));

    let mut best_pt = orig_mid;
    let mut best_cost = (usize::MAX, usize::MAX, f32::MAX);
    for (dist, cand) in candidates {
        let rect = pill_aabb(cand.x, cand.y, ft);
        let pill_hits = placed
            .iter()
            .filter(|&&r| aabb_overlap_padded(rect, r, 4.0))
            .count();
        let obs_hits = obstacles
            .iter()
            .filter(|&&r| aabb_overlap_padded(rect, r, 2.0))
            .count();
        if pill_hits == 0 && obs_hits == 0 {
            return cand;
        }
        let cost = (pill_hits, obs_hits, dist);
        if cost < best_cost {
            best_cost = cost;
            best_pt = cand;
        }
    }
    best_pt
}

fn resolve_class_label_positions(
    labels: &[(usize, Point, FormattedText)],
    rels: &[(&[Point], bool)],
    obstacles: &[(f32, f32, f32, f32)],
) -> Vec<(Point, FormattedText)> {
    if labels.is_empty() {
        return Vec::new();
    }

    let init_rects: Vec<(f32, f32, f32, f32)> = labels
        .iter()
        .map(|(_, mid, ft)| pill_aabb(mid.x, mid.y, ft))
        .collect();

    // Cluster labels whose initial pill rects collide (within 4px padding).
    let n = labels.len();
    let mut visited = vec![false; n];
    let mut clusters: Vec<Vec<usize>> = Vec::new();
    for start in 0..n {
        if visited[start] {
            continue;
        }
        visited[start] = true;
        let mut stack = vec![start];
        let mut comp = Vec::new();
        while let Some(u) = stack.pop() {
            comp.push(u);
            for v in 0..n {
                if !visited[v] && aabb_overlap_padded(init_rects[u], init_rects[v], 4.0) {
                    visited[v] = true;
                    stack.push(v);
                }
            }
        }
        comp.sort_unstable();
        clusters.push(comp);
    }

    let mut placed: Vec<(f32, f32, f32, f32)> = Vec::with_capacity(n);
    let mut out_pts: Vec<Point> = labels.iter().map(|(_, mid, _)| *mid).collect();

    let all_clear = |cands: &[Point], indices: &[usize], placed: &[(f32, f32, f32, f32)]| -> bool {
        let rects: Vec<(f32, f32, f32, f32)> = indices
            .iter()
            .zip(cands)
            .map(|(&idx, p)| pill_aabb(p.x, p.y, &labels[idx].2))
            .collect();
        for (a_i, &ra) in rects.iter().enumerate() {
            if placed.iter().any(|&rb| aabb_overlap_padded(ra, rb, 4.0))
                || obstacles.iter().any(|&ob| aabb_overlap_padded(ra, ob, 2.0))
            {
                return false;
            }
            for &rb in &rects[a_i + 1..] {
                if aabb_overlap_padded(ra, rb, 4.0) {
                    return false;
                }
            }
        }
        true
    };

    for mut comp in clusters {
        if comp.len() == 1 {
            let i = comp[0];
            let r0 = init_rects[i];
            let pos = if !placed.iter().any(|&p| aabb_overlap_padded(r0, p, 4.0)) {
                labels[i].1
            } else {
                let (rel_idx, orig_mid, ref ft) = labels[i];
                let (pts, has_cards) = rels[rel_idx];
                find_clear_pill_pos(orig_mid, ft, pts, has_cards, &placed, obstacles)
            };
            out_pts[i] = pos;
            placed.push(pill_aabb(pos.x, pos.y, &labels[i].2));
            continue;
        }

        let (rel0, _, _) = labels[comp[0]];
        let pts0 = rels[rel0].0;
        let (_, (tx0, ty0)) = point_and_tangent_at_arc(pts0, polyline_total_len(pts0) * 0.5);
        let vertical = ty0.abs() > tx0.abs();

        comp.sort_by(|&a, &b| {
            let ma = labels[a].1;
            let mb = labels[b].1;
            if vertical {
                ma.x.total_cmp(&mb.x)
                    .then_with(|| ma.y.total_cmp(&mb.y))
                    .then(a.cmp(&b))
            } else {
                ma.y.total_cmp(&mb.y)
                    .then_with(|| ma.x.total_cmp(&mb.x))
                    .then(a.cmp(&b))
            }
        });

        let m = comp.len();
        let max_along = comp
            .iter()
            .map(|&idx| {
                let ft = &labels[idx].2;
                if vertical {
                    ft.height + 5.0
                } else {
                    ft.width + 14.0
                }
            })
            .fold(0.0_f32, f32::max);
        let max_perp = comp
            .iter()
            .map(|&idx| {
                let ft = &labels[idx].2;
                if vertical {
                    ft.width + 14.0
                } else {
                    ft.height + 5.0
                }
            })
            .fold(0.0_f32, f32::max);

        let mut committed = false;

        // Strategy 1: Symmetric stagger along each edge's tangent in screen order.
        let avg_along = comp
            .iter()
            .map(|&idx| {
                let mid = labels[idx].1;
                if vertical { mid.y } else { mid.x }
            })
            .sum::<f32>()
            / m as f32;
        for step in [max_along + 5.0, max_along + 3.5] {
            let mut cands = Vec::with_capacity(m);
            let mut fits_all = true;
            for (k, &idx) in comp.iter().enumerate() {
                let (rel_idx, orig_mid, ref ft) = labels[idx];
                let (pts, has_cards) = rels[rel_idx];
                let total = polyline_total_len(pts);
                let (_, (tx, ty)) = point_and_tangent_at_arc(pts, total * 0.5);
                let along_dir = if vertical { ty } else { tx };
                let end_pad = (if has_cards { 26.0 } else { 13.0 })
                    + (if vertical {
                        ft.height + 5.0
                    } else {
                        ft.width + 14.0
                    }) * 0.5;
                if along_dir.abs() < 0.7 || total <= 2.0 * end_pad {
                    fits_all = false;
                    break;
                }
                let target_coord = avg_along + (k as f32 - (m as f32 - 1.0) * 0.5) * step;
                let orig_coord = if vertical { orig_mid.y } else { orig_mid.x };
                let s = total * 0.5 + (target_coord - orig_coord) * along_dir.signum();
                if s < end_pad || s > total - end_pad {
                    fits_all = false;
                    break;
                }
                cands.push(point_and_tangent_at_arc(pts, s).0);
            }
            if fits_all && all_clear(&cands, &comp, &placed) {
                for (&idx, pos) in comp.iter().zip(cands) {
                    out_pts[idx] = pos;
                    placed.push(pill_aabb(pos.x, pos.y, &labels[idx].2));
                }
                committed = true;
                break;
            }
        }
        if committed {
            continue;
        }

        // Strategy 2: Symmetric perpendicular stagger for compact horizontal edges.
        if !vertical {
            let avg_y = comp.iter().map(|&idx| labels[idx].1.y).sum::<f32>() / m as f32;
            for step in [max_perp + 4.5, max_perp + 3.0] {
                let cands: Vec<Point> = comp
                    .iter()
                    .enumerate()
                    .map(|(k, &idx)| {
                        let y = avg_y + (k as f32 - (m as f32 - 1.0) * 0.5) * step;
                        Point::from((labels[idx].1.x, y))
                    })
                    .collect();
                if all_clear(&cands, &comp, &placed) {
                    for (&idx, pos) in comp.iter().zip(cands) {
                        out_pts[idx] = pos;
                        placed.push(pill_aabb(pos.x, pos.y, &labels[idx].2));
                    }
                    committed = true;
                    break;
                }
            }
        }
        if committed {
            continue;
        }

        // Strategy 3: Greedy fallback with tangent + perpendicular search.
        for idx in comp {
            let (rel_idx, orig_mid, ref ft) = labels[idx];
            let (pts, has_cards) = rels[rel_idx];
            let pos = find_clear_pill_pos(orig_mid, ft, pts, has_cards, &placed, obstacles);
            out_pts[idx] = pos;
            placed.push(pill_aabb(pos.x, pos.y, ft));
        }
    }

    labels
        .iter()
        .enumerate()
        .map(|(i, (_, _, ft))| (out_pts[i], ft.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::preprocess::preprocess;
    use super::*;

    #[test]
    fn converts_generics_without_touching_package_visibility() {
        assert_eq!("List<Order>", format_generics("List~Order~"));
        assert_eq!(
            "Map<String, List<Item>>",
            format_generics("Map~String, List~Item~~")
        );
        assert_eq!("~int pkgCount", format_generics("~int pkgCount"));
    }

    #[test]
    fn renders_all_uml_relations_compartments_generics_namespace_and_notes() {
        let src = r#"
classDiagram
    namespace Commerce {
        class Payable {
            <<interface>>
            +pay(amount Decimal) bool*
        }
        class Order {
            +List~OrderItem~ items
            -OrderStatus status
            +create()$ Order
            +total() Decimal
        }
        class OrderItem {
            +String sku
        }
    }
    class PaymentService {
        <<service>>
        +pay(amount Decimal) bool
    }
    Payable <|.. PaymentService : implements
    Order "1" *-- "1..*" OrderItem : contains
    Order ..> PaymentService : uses
    Order o-- Customer
    Order ()-- Auditable
    Service -- Repo
    A .. B
    note for Order "Aggregate root"
"#;
        let prep = preprocess(src).unwrap();
        let chart = MermaidChart::new(src);
        let (svg, w, h) = render(&chart, "light", prep.title.as_deref(), &prep.lines).unwrap();
        assert!(svg.starts_with("<svg") && w > 100.0 && h > 100.0);
        assert!(svg.contains("Commerce"));
        assert!(svg.contains("List&lt;OrderItem&gt;"));
        assert!(svg.contains("&lt;&lt;interface&gt;&gt;"));
        assert!(svg.contains("+create() Order"));
        assert!(svg.contains("Aggregate root"));
        assert!(svg.contains("fill=\"none\""));
    }

    #[test]
    fn reports_line_numbered_errors_in_class_diagram() {
        let lines = preprocess("classDiagram\n  class Foo {\n    +int x")
            .unwrap()
            .lines;
        let err = parse_class_diagram(&lines).unwrap_err().to_string();
        assert!(err.contains("line 2"), "{err}");
    }
}
