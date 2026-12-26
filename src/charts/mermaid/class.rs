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

//! Mermaid `classDiagram` parser delegating layout & rendering to [`diagram::class`].

use std::collections::HashMap;

use super::super::canvas::Canvas;
use super::super::diagram::class as diag_class;
pub(crate) use super::super::diagram::class::{
    ClassMember, ClassNamespace, ClassNode, ClassRelation, ParsedClassDiagram,
};
use super::super::error::{Error, Result};
use super::super::limits::{charge_edges_diagram, charge_nodes_diagram, check_nesting_diagram};
use super::draw::EdgeMarker;
use super::layout::NoteSide;
use super::preprocess::{Direction, SourceLine, StyleDirective, try_parse_style_directive};
use super::style::{StyleProps, split_inline_classes, unquote_text};
use super::{MermaidChart, parse_click_link};

#[derive(Clone, Copy, Debug)]
enum Scope {
    Namespace { idx: usize, open_line: usize },
    ClassBlock { idx: usize, open_line: usize },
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
    pub(crate) fn new() -> Self {
        Self {
            title: None,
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
        line_no: usize,
    ) -> Result<usize> {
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
            charge_nodes_diagram("mermaid", Some(line_no), 1, "Mermaid class")?;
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
        Ok(idx)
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
                let idx = cd.ensure_class(id_raw, display_opt, current_ns, sl.line_no)?;
                scopes.push(Scope::ClassBlock {
                    idx,
                    open_line: sl.line_no,
                });
            } else {
                let (id_raw, display_opt) = parse_class_decl_header(rest, sl.line_no)?;
                cd.ensure_class(id_raw, display_opt, current_ns, sl.line_no)?;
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
                        let idx = cd.ensure_class(&id, None, current_ns, sl.line_no)?;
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
                            let idx = cd.ensure_class(&id, None, current_ns, sl.line_no)?;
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
            let ns_depth = scopes
                .iter()
                .filter(|s| matches!(s, Scope::Namespace { .. }))
                .count();
            check_nesting_diagram(
                "mermaid",
                Some(sl.line_no),
                ns_depth + 1,
                "Mermaid namespace",
            )?;
            charge_nodes_diagram("mermaid", Some(sl.line_no), 1, "Mermaid class")?;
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
                let target_idx =
                    cd.ensure_class(target_raw.trim(), None, current_ns, sl.line_no)?;
                charge_nodes_diagram("mermaid", Some(sl.line_no), 1, "Mermaid class")?;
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
                charge_nodes_diagram("mermaid", Some(sl.line_no), 1, "Mermaid class")?;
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
            let idx = cd.ensure_class(target, None, current_ns, sl.line_no)?;
            cd.nodes[idx].annotation = Some(ann);
            continue;
        }

        if let Some(rel) = try_parse_relation(trimmed) {
            let from = cd.ensure_class(rel.left_cls, None, current_ns, sl.line_no)?;
            let to = cd.ensure_class(rel.right_cls, None, current_ns, sl.line_no)?;
            charge_edges_diagram("mermaid", Some(sl.line_no), 1, "Mermaid relation")?;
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
            let idx = cd.ensure_class(cls_tok, None, current_ns, sl.line_no)?;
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
) -> Result<(Canvas, f32, f32)> {
    let mut cd = parse_class_diagram(lines)?;
    if cd.nodes.is_empty() && cd.namespaces.is_empty() {
        return Err(Error::Mermaid {
            line: lines.first().map(|l| l.line_no),
            message: "classDiagram has no classes".to_string(),
        });
    }
    cd.title = fm_title.map(str::to_string);
    let (theme, palette) = chart.resolve_theme_and_palette(theme_name);
    let font_family = chart.resolved_font_family(&theme);
    let ctx = chart.diagram_context(&theme, &palette, &font_family);
    diag_class::render(&ctx, &mut cd)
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
        let (canvas, w, h) = render(&chart, "light", prep.title.as_deref(), &prep.lines).unwrap();
        let svg = canvas.svg().unwrap();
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
