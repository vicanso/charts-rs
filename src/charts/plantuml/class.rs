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

//! PlantUML class and object diagram parser lowering into
//! [`diagram::class::ParsedClassDiagram`].

use std::collections::HashMap;

use super::super::canvas::Canvas;
use super::super::color::Color;
use super::super::diagram::class as diag_class;
use super::super::diagram::class::{
    ClassMember, ClassNamespace, ClassNode, ClassRelation, ParsedClassDiagram,
};
use super::super::diagram::draw::EdgeMarker;
use super::super::diagram::layout::{LayoutDirection, NoteSide};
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
    Namespace { idx: usize, open_line: usize },
    Together { open_line: usize },
    ClassBlock { idx: usize, open_line: usize },
}

struct ClassBuilder {
    cd: ParsedClassDiagram,
    aliases: HashMap<String, usize>,
    hide_members: bool,
    hide_methods: bool,
    hide_fields: bool,
    hide_stereotypes: bool,
}

impl ClassBuilder {
    fn new(direction: LayoutDirection) -> Self {
        Self {
            cd: ParsedClassDiagram {
                title: None,
                direction,
                nodes: Vec::new(),
                node_map: HashMap::new(),
                relations: Vec::new(),
                namespaces: Vec::new(),
                namespace_map: HashMap::new(),
                class_defs: HashMap::new(),
                links: HashMap::new(),
            },
            aliases: HashMap::new(),
            hide_members: false,
            hide_methods: false,
            hide_fields: false,
            hide_stereotypes: false,
        }
    }

    fn ensure_class(
        &mut self,
        raw_id: &str,
        display_name: Option<String>,
        annotation: Option<String>,
        color: Option<Color>,
        current_ns: Option<usize>,
        line_no: usize,
    ) -> Result<usize> {
        let id = unquote(raw_id.trim());
        let idx =
            if let Some(&existing) = self.cd.node_map.get(&id).or_else(|| self.aliases.get(&id)) {
                existing
            } else {
                charge_nodes_diagram("plantuml", Some(line_no), 1, "PlantUML class")?;
                let new_idx = self.cd.nodes.len();
                self.cd.node_map.insert(id.clone(), new_idx);
                self.cd.nodes.push(ClassNode {
                    id: id.clone(),
                    display_name: Some(display_name.clone().unwrap_or_else(|| id.clone())),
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

        let node = &mut self.cd.nodes[idx];
        if let Some(d) = display_name {
            self.aliases.entry(d.clone()).or_insert(idx);
            node.display_name = Some(d);
        }
        if let Some(ann) = annotation {
            node.annotation = Some(ann);
        }
        if let Some(c) = color {
            node.inline_style.fill = Some(c);
        }
        if node.subgraph.is_none() && current_ns.is_some() {
            node.subgraph = current_ns;
        }
        Ok(idx)
    }

    fn add_member(&mut self, idx: usize, member: ClassMember) {
        if member.is_method {
            self.cd.nodes[idx].methods.push(member);
        } else {
            self.cd.nodes[idx].fields.push(member);
        }
    }

    fn finish(mut self) -> ParsedClassDiagram {
        if self.hide_members || self.hide_fields {
            for n in &mut self.cd.nodes {
                n.fields.clear();
            }
        }
        if self.hide_members || self.hide_methods {
            for n in &mut self.cd.nodes {
                n.methods.clear();
            }
        }
        if self.hide_stereotypes {
            for n in &mut self.cd.nodes {
                n.annotation = None;
            }
        }
        self.cd
    }
}

fn strip_ci_modifier(line: &str, mod_kw: &str) -> (String, bool) {
    let lower = line.to_ascii_lowercase();
    if let Some(pos) = lower.find(mod_kw) {
        let before = line[..pos].trim_end();
        let after = line[pos + mod_kw.len()..].trim_start();
        let joined = match (before.is_empty(), after.is_empty()) {
            (true, true) => String::new(),
            (false, true) => before.to_string(),
            (true, false) => after.to_string(),
            (false, false) => format!("{before} {after}"),
        };
        (joined, true)
    } else {
        (line.to_string(), false)
    }
}

fn parse_member_line(raw: &str) -> ClassMember {
    let (s1, is_static) = strip_ci_modifier(raw.trim(), "{static}");
    let (s2, is_abstract) = strip_ci_modifier(&s1, "{abstract}");
    let (s3, force_field) = strip_ci_modifier(&s2, "{field}");
    let (s4, force_method) = strip_ci_modifier(&s3, "{method}");
    let cleaned = s4.trim().to_string();
    let is_method = if force_field {
        false
    } else if force_method {
        true
    } else {
        cleaned.contains('(') && cleaned.contains(')')
    };
    ClassMember {
        text: cleaned,
        is_method,
        is_abstract,
        is_static,
    }
}

fn is_member_separator(trimmed: &str) -> bool {
    let t = trimmed.trim();
    if t.len() < 2 {
        return false;
    }
    let first = t.chars().next().unwrap_or(' ');
    matches!(first, '-' | '=' | '.' | '_') && t.chars().all(|c| c == first)
        || ((t.starts_with("--")
            || t.starts_with("==")
            || t.starts_with("..")
            || t.starts_with("__"))
            && (t.ends_with("--") || t.ends_with("==") || t.ends_with("..") || t.ends_with("__"))
            && t.len() >= 4)
}

type ClassDeclHeader = (String, Option<String>, Option<String>, Option<Color>);

struct PendingClassNoteBlock {
    attached: Option<(NoteSide, String)>,
    float_alias: Option<String>,
    start_line: usize,
    lines: Vec<String>,
}

fn parse_class_decl_header(
    rest: &str,
    default_ann: Option<&str>,
    line_no: usize,
) -> Result<ClassDeclHeader> {
    let (cleaned, stereo, color) = extract_stereo_and_color(rest);
    let r = cleaned.trim();
    if r.is_empty() {
        return Err(syntax_err(
            line_no,
            "expected class or type name",
            "provide a name such as `class Order` or `interface Payable`",
        ));
    }

    let ann = stereo
        .map(|s| format!("<<{s}>>"))
        .or_else(|| default_ann.map(str::to_string));

    if let Some((lhs, rhs)) = split_as_alias(r) {
        let lhs_q = lhs.starts_with('"') && lhs.ends_with('"');
        let rhs_q = rhs.starts_with('"') && rhs.ends_with('"');
        if lhs.is_empty() || rhs.is_empty() {
            return Err(syntax_err(
                line_no,
                "invalid `as` alias in class declaration",
                "use `class \"Display Name\" as Alias`",
            ));
        }
        if rhs_q && !lhs_q {
            return Ok((unquote(lhs), Some(normalize_puml_label(rhs)), ann, color));
        }
        return Ok((unquote(rhs), Some(normalize_puml_label(lhs)), ann, color));
    }

    let name = normalize_puml_label(r);
    Ok((name.clone(), Some(name), ann, color))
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

fn split_member_colon(s: &str) -> Option<(&str, &str)> {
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
        } else if ch == ':' && !s[i..].starts_with("::") {
            return Some((s[..i].trim(), s[i + 1..].trim()));
        }
    }
    None
}

fn split_rel_label_outside_quotes(s: &str) -> (&str, Option<String>) {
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
        } else if ch == ':' && !s[i..].starts_with("::") {
            let lbl = normalize_puml_label(&s[i + 1..]);
            // Strip optional PlantUML reading direction indicators ` >` / `< ` at label edges.
            let clean = lbl
                .trim()
                .trim_start_matches('<')
                .trim_end_matches('>')
                .trim()
                .to_string();
            return (s[..i].trim(), (!clean.is_empty()).then_some(clean));
        }
    }
    (s.trim(), None)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ArrowHint {
    None,
    Up,
    Down,
}

fn normalize_class_stem(raw_stem: &str) -> (String, bool, ArrowHint) {
    let mut out = String::with_capacity(raw_stem.len());
    let mut i = 0;
    let mut hint = ArrowHint::None;
    let mut dashed = false;

    while i < raw_stem.len() {
        let tail = &raw_stem[i..];
        if tail.starts_with('[')
            && let Some(end) = tail.find(']')
        {
            let inner = tail[1..end].to_ascii_lowercase();
            if inner.contains("dashed") || inner.contains("dotted") {
                dashed = true;
            }
            i += end + 1;
            continue;
        }
        let ch = tail.chars().next().unwrap();
        if ch.is_ascii_alphabetic() && !out.is_empty() {
            let word_end = tail
                .find(|c: char| !c.is_ascii_alphabetic())
                .unwrap_or(tail.len());
            let word = &tail[..word_end];
            if matches!(
                word.to_ascii_lowercase().as_str(),
                "u" | "up" | "d" | "down" | "l" | "left" | "r" | "right"
            ) {
                match word.to_ascii_lowercase().as_str() {
                    "u" | "up" => hint = ArrowHint::Up,
                    "d" | "down" => hint = ArrowHint::Down,
                    _ => {}
                }
                i += word_end;
                continue;
            }
        }
        if ch == '.' {
            dashed = true;
        }
        out.push(ch);
        i += ch.len_utf8();
    }
    (out, dashed, hint)
}

fn parse_left_marker(raw: &str) -> (&str, EdgeMarker) {
    let s = raw.trim_end();
    if let Some(p) = s.strip_suffix("<|") {
        (p.trim_end(), EdgeMarker::HollowTriangle)
    } else if let Some(p) = s.strip_suffix('^') {
        (p.trim_end(), EdgeMarker::HollowTriangle)
    } else if let Some(p) = s.strip_suffix('*') {
        (p.trim_end(), EdgeMarker::FilledDiamond)
    } else if let Some(p) = s.strip_suffix('+') {
        (p.trim_end(), EdgeMarker::Circle)
    } else if let Some(p) = s.strip_suffix("()") {
        (p.trim_end(), EdgeMarker::Lollipop)
    } else if let Some(p) = s.strip_suffix('<') {
        (p.trim_end(), EdgeMarker::OpenArrow)
    } else if let Some(p) = s.strip_suffix('o')
        && (p.is_empty() || p.ends_with(char::is_whitespace) || p.ends_with('"'))
    {
        (p.trim_end(), EdgeMarker::HollowDiamond)
    } else {
        (s, EdgeMarker::None)
    }
}

fn parse_right_marker(raw: &str) -> (EdgeMarker, &str) {
    let s = raw.trim_start();
    if let Some(r) = s.strip_prefix("|>") {
        (EdgeMarker::HollowTriangle, r.trim_start())
    } else if let Some(r) = s.strip_prefix('^') {
        (EdgeMarker::HollowTriangle, r.trim_start())
    } else if let Some(r) = s.strip_prefix('*') {
        (EdgeMarker::FilledDiamond, r.trim_start())
    } else if let Some(r) = s.strip_prefix('+') {
        (EdgeMarker::Circle, r.trim_start())
    } else if let Some(r) = s.strip_prefix("()") {
        (EdgeMarker::Lollipop, r.trim_start())
    } else if let Some(r) = s.strip_prefix('>') {
        (EdgeMarker::OpenArrow, r.trim_start())
    } else if let Some(r) = s.strip_prefix('o')
        && (r.is_empty() || r.starts_with(char::is_whitespace) || r.starts_with('"'))
    {
        (EdgeMarker::HollowDiamond, r.trim_start())
    } else {
        (EdgeMarker::None, s)
    }
}

fn find_class_rel_stem(line: &str) -> Option<(usize, usize, bool, ArrowHint)> {
    let mut in_quotes = false;
    let mut escaped = false;
    let mut angle = 0i32;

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
        if ch == '<'
            && !line[i..].starts_with("<-")
            && !line[i..].starts_with("<.")
            && !line[i..].starts_with("<|")
        {
            angle += 1;
            i += 1;
            continue;
        }
        if ch == '>' && angle > 0 {
            angle -= 1;
            i += 1;
            continue;
        }
        if angle == 0 && (ch == '-' || ch == '.') {
            // Scan stem consisting of `-`, `.`, optional `[...]`, and optional directional word.
            let mut j = i;
            let mut valid_stem = false;
            while j < bytes.len() {
                let tail = &line[j..];
                if tail.starts_with('-') || tail.starts_with('.') {
                    let c = tail.chars().next().unwrap();
                    j += c.len_utf8();
                    continue;
                }
                if tail.starts_with('[')
                    && j > i
                    && let Some(end) = tail.find(']')
                {
                    j += end + 1;
                    continue;
                }
                if j > i && tail.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) {
                    let word_end = tail
                        .find(|c: char| !c.is_ascii_alphabetic())
                        .unwrap_or(tail.len());
                    let word = &tail[..word_end];
                    if matches!(
                        word.to_ascii_lowercase().as_str(),
                        "u" | "up" | "d" | "down" | "l" | "left" | "r" | "right"
                    ) && line[j + word_end..].starts_with(['-', '.'])
                    {
                        j += word_end;
                        continue;
                    }
                }
                break;
            }
            let raw_stem = &line[i..j];
            let (norm, dashed, hint) = normalize_class_stem(raw_stem);
            if norm.len() >= 2
                || (norm.len() == 1
                    && (line[..i].ends_with("<|")
                        || line[..i].ends_with('*')
                        || line[..i].ends_with('^')
                        || line[..i].ends_with('<')
                        || line[..i].ends_with('o')
                        || line[j..].starts_with("|>")
                        || line[j..].starts_with('*')
                        || line[j..].starts_with('^')
                        || line[j..].starts_with('>')
                        || line[j..].starts_with('o')))
            {
                valid_stem = true;
            }
            if valid_stem {
                return Some((i, j, dashed, hint));
            }
            i = j.max(i + 1);
            continue;
        }
        i += ch.len_utf8();
    }
    None
}

struct ParsedRel<'a> {
    left_cls: &'a str,
    right_cls: &'a str,
    start_marker: EdgeMarker,
    end_marker: EdgeMarker,
    dashed: bool,
    card_left: Option<String>,
    card_right: Option<String>,
    label: Option<String>,
    swap_for_hierarchy: bool,
}

fn try_parse_relation(trimmed: &str) -> Option<ParsedRel<'_>> {
    let (main_part, label) = split_rel_label_outside_quotes(trimmed);
    let (stem_start, stem_end, dashed, hint) = find_class_rel_stem(main_part)?;
    let (lhs_after_marker, start_marker) = parse_left_marker(&main_part[..stem_start]);
    let (end_marker, rhs_after_marker) = parse_right_marker(&main_part[stem_end..]);
    let (left_cls_raw, card_left) = extract_trailing_quoted(lhs_after_marker);
    let (card_right, right_cls_raw) = extract_leading_quoted(rhs_after_marker);

    let left_cls = left_cls_raw.trim();
    let right_cls = right_cls_raw.trim();
    if left_cls.is_empty() || right_cls.is_empty() {
        return None;
    }

    let swap_for_hierarchy = matches!(
        end_marker,
        EdgeMarker::HollowTriangle | EdgeMarker::FilledDiamond | EdgeMarker::HollowDiamond
    ) && start_marker == EdgeMarker::None
        || hint == ArrowHint::Up;

    Some(ParsedRel {
        left_cls,
        right_cls,
        start_marker,
        end_marker,
        dashed,
        card_left,
        card_right,
        label,
        swap_for_hierarchy,
    })
}

fn parse_note_header(trimmed: &str) -> Option<(NoteSide, &str, Option<&str>)> {
    let rest = strip_kw_ci(trimmed, "note")?;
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
        Some((side, target.trim(), Some(body.trim())))
    } else if !after_of.is_empty() {
        Some((side, after_of, None))
    } else {
        None
    }
}

fn parse_floating_note(trimmed: &str) -> Option<(String, String)> {
    let rest = strip_kw_ci(trimmed, "note")?;
    let (body_raw, alias_raw) = split_as_alias(rest)?;
    let body = normalize_puml_label(body_raw);
    let alias = unquote(alias_raw);
    (!alias.is_empty()).then_some((alias, body))
}

fn parse_pkg_header(rest: &str, line_no: usize) -> Result<(String, String, Option<Color>)> {
    let (cleaned, _stereo, color) = extract_stereo_and_color(rest);
    let r = cleaned.trim();
    if r.is_empty() {
        return Err(syntax_err(
            line_no,
            "expected package or namespace name before `{`",
            "provide a name such as `package Domain { ... }`",
        ));
    }
    if let Some((lhs, rhs)) = split_as_alias(r) {
        return Ok((unquote(rhs), normalize_puml_label(lhs), color));
    }
    let title = normalize_puml_label(r);
    Ok((title.clone(), title, color))
}

/// Parses preprocessed PlantUML class / object diagram lines into
/// [`ParsedClassDiagram`].
pub(crate) fn parse(
    lines: &[SourceLine],
    direction: Option<LayoutDirection>,
) -> Result<ParsedClassDiagram> {
    let mut builder = ClassBuilder::new(direction.unwrap_or(LayoutDirection::TopBottom));
    let mut scopes: Vec<Scope> = Vec::new();
    let mut pending_note: Option<PendingClassNoteBlock> = None;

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
                let current_ns = scopes.iter().rev().find_map(|s| match *s {
                    Scope::Namespace { idx, .. } => Some(idx),
                    _ => None,
                });
                if let Some((side, target_raw)) = note_blk.attached {
                    let target_idx = builder.ensure_class(
                        &target_raw,
                        None,
                        None,
                        None,
                        current_ns,
                        note_blk.start_line,
                    )?;
                    charge_nodes_diagram(
                        "plantuml",
                        Some(note_blk.start_line),
                        1,
                        "PlantUML class",
                    )?;
                    let note_sg = builder.cd.nodes[target_idx].subgraph;
                    let note_idx = builder.cd.nodes.len();
                    builder.cd.nodes.push(ClassNode {
                        id: format!("__note_{note_idx}"),
                        display_name: None,
                        annotation: None,
                        fields: Vec::new(),
                        methods: Vec::new(),
                        is_note: true,
                        note_text: Some(body),
                        subgraph: note_sg,
                        attach_to: Some((target_idx, side)),
                        classes: Vec::new(),
                        inline_style: StyleProps::default(),
                    });
                } else if let Some(alias) = note_blk.float_alias {
                    charge_nodes_diagram(
                        "plantuml",
                        Some(note_blk.start_line),
                        1,
                        "PlantUML class",
                    )?;
                    let note_idx = builder.cd.nodes.len();
                    builder.cd.node_map.insert(alias.clone(), note_idx);
                    builder.cd.nodes.push(ClassNode {
                        id: alias,
                        display_name: None,
                        annotation: None,
                        fields: Vec::new(),
                        methods: Vec::new(),
                        is_note: true,
                        note_text: Some(body),
                        subgraph: current_ns,
                        attach_to: None,
                        classes: Vec::new(),
                        inline_style: StyleProps::default(),
                    });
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
                    "unexpected `}` with no matching `{`",
                    "ensure every `class { ... }` or `package { ... }` block has a matching `{`",
                ));
            }
            continue;
        }

        // Inside `class Foo { ... }` / `object bar { ... }` / `enum E { ... }` body.
        if let Some(Scope::ClassBlock { idx, .. }) = scopes.last().copied() {
            if is_member_separator(trimmed) {
                continue;
            }
            if trimmed.starts_with("<<") && trimmed.ends_with(">>") && trimmed.len() > 4 {
                builder.cd.nodes[idx].annotation = Some(trimmed.to_string());
                continue;
            }
            let member = parse_member_line(trimmed);
            builder.add_member(idx, member);
            continue;
        }

        let current_ns = scopes.iter().rev().find_map(|s| match *s {
            Scope::Namespace { idx, .. } => Some(idx),
            _ => None,
        });

        let norm_ws = trimmed.split_whitespace().collect::<Vec<_>>().join(" ");
        let lower = norm_ws.to_ascii_lowercase();

        // Class display modifiers (`hide circle`, `hide empty members`, etc.)
        if matches!(
            lower.as_str(),
            "hide empty members"
                | "hide empty fields"
                | "hide empty methods"
                | "hide circle"
                | "hide circles"
        ) || lower.starts_with("show ")
        {
            continue;
        }
        if lower == "hide members" {
            builder.hide_members = true;
            continue;
        }
        if lower == "hide methods" {
            builder.hide_methods = true;
            continue;
        }
        if lower == "hide fields" || lower == "hide attributes" {
            builder.hide_fields = true;
            continue;
        }
        if lower == "hide stereotype" || lower == "hide stereotypes" {
            builder.hide_stereotypes = true;
            continue;
        }
        if lower.starts_with("hide ") || lower.starts_with("remove ") {
            continue;
        }

        // `together {` grouping hint (keeps current namespace)
        if let Some(rest) = strip_kw_ci(trimmed, "together")
            && rest.trim_start().starts_with('{')
        {
            let depth = scopes
                .iter()
                .filter(|s| matches!(s, Scope::Namespace { .. } | Scope::Together { .. }))
                .count()
                + 1;
            check_nesting_diagram("plantuml", Some(sl.line_no), depth, "PlantUML scope")?;
            scopes.push(Scope::Together {
                open_line: sl.line_no,
            });
            continue;
        }

        // `package ... {` or `namespace ... {`
        if let Some(rest) = strip_kw_ci(trimmed, "package")
            .or_else(|| strip_kw_ci(trimmed, "namespace"))
            .or_else(|| strip_kw_ci(trimmed, "frame"))
            && let Some(before_brace) = rest.strip_suffix('{')
        {
            let (id, title, color) = parse_pkg_header(before_brace, sl.line_no)?;
            let depth = scopes
                .iter()
                .filter(|s| matches!(s, Scope::Namespace { .. } | Scope::Together { .. }))
                .count()
                + 1;
            check_nesting_diagram("plantuml", Some(sl.line_no), depth, "PlantUML scope")?;
            charge_nodes_diagram("plantuml", Some(sl.line_no), 1, "PlantUML class")?;
            let ns_idx = builder.cd.namespaces.len();
            let mut inline_style = StyleProps::default();
            if let Some(c) = color {
                inline_style.fill = Some(c);
            }
            builder.cd.namespace_map.insert(id, ns_idx);
            builder.cd.namespaces.push(ClassNamespace {
                title,
                parent: current_ns,
                inline_style,
            });
            scopes.push(Scope::Namespace {
                idx: ns_idx,
                open_line: sl.line_no,
            });
            continue;
        }

        // Notes: `note right of Foo : ...`, multiline `note ...`, floating `note "..." as N`
        if let Some((side, target_raw, body_opt)) = parse_note_header(trimmed) {
            if let Some(body) = body_opt {
                let target_idx =
                    builder.ensure_class(target_raw, None, None, None, current_ns, sl.line_no)?;
                charge_nodes_diagram("plantuml", Some(sl.line_no), 1, "PlantUML class")?;
                let note_sg = builder.cd.nodes[target_idx].subgraph;
                let note_idx = builder.cd.nodes.len();
                builder.cd.nodes.push(ClassNode {
                    id: format!("__note_{note_idx}"),
                    display_name: None,
                    annotation: None,
                    fields: Vec::new(),
                    methods: Vec::new(),
                    is_note: true,
                    note_text: Some(normalize_puml_label(body)),
                    subgraph: note_sg,
                    attach_to: Some((target_idx, side)),
                    classes: Vec::new(),
                    inline_style: StyleProps::default(),
                });
            } else {
                pending_note = Some(PendingClassNoteBlock {
                    attached: Some((side, target_raw.to_string())),
                    float_alias: None,
                    start_line: sl.line_no,
                    lines: Vec::new(),
                });
            }
            continue;
        }
        if let Some((alias, body)) = parse_floating_note(trimmed) {
            charge_nodes_diagram("plantuml", Some(sl.line_no), 1, "PlantUML class")?;
            let note_idx = builder.cd.nodes.len();
            builder.cd.node_map.insert(alias.clone(), note_idx);
            builder.cd.nodes.push(ClassNode {
                id: alias,
                display_name: None,
                annotation: None,
                fields: Vec::new(),
                methods: Vec::new(),
                is_note: true,
                note_text: Some(body),
                subgraph: current_ns,
                attach_to: None,
                classes: Vec::new(),
                inline_style: StyleProps::default(),
            });
            continue;
        }
        if let Some(rest) = strip_kw_ci(trimmed, "note")
            && let Some(alias_raw) = strip_kw_ci(rest, "as")
        {
            let alias = unquote(alias_raw);
            if !alias.is_empty() {
                pending_note = Some(PendingClassNoteBlock {
                    attached: None,
                    float_alias: Some(alias),
                    start_line: sl.line_no,
                    lines: Vec::new(),
                });
                continue;
            }
        }

        // Type declarations: `abstract class`, `class`, `interface`, `abstract`,
        // `enum`, `struct`, `annotation`, `object`, `entity`, `protocol`, `exception`, `metaclass`.
        let decl_match = if let Some(r) = strip_kw_ci(trimmed, "abstract") {
            if let Some(r2) = strip_kw_ci(r, "class") {
                Some((r2, Some("<<abstract>>")))
            } else {
                Some((r, Some("<<abstract>>")))
            }
        } else if let Some(r) = strip_kw_ci(trimmed, "class") {
            Some((r, None))
        } else if let Some(r) = strip_kw_ci(trimmed, "interface") {
            Some((r, Some("<<interface>>")))
        } else if let Some(r) = strip_kw_ci(trimmed, "enum") {
            Some((r, Some("<<enumeration>>")))
        } else if let Some(r) = strip_kw_ci(trimmed, "struct") {
            Some((r, Some("<<struct>>")))
        } else if let Some(r) = strip_kw_ci(trimmed, "annotation") {
            Some((r, Some("<<annotation>>")))
        } else if let Some(r) = strip_kw_ci(trimmed, "object") {
            Some((r, Some("<<object>>")))
        } else if let Some(r) = strip_kw_ci(trimmed, "entity") {
            Some((r, Some("<<entity>>")))
        } else if let Some(r) = strip_kw_ci(trimmed, "protocol") {
            Some((r, Some("<<protocol>>")))
        } else if let Some(r) = strip_kw_ci(trimmed, "exception") {
            Some((r, Some("<<exception>>")))
        } else {
            strip_kw_ci(trimmed, "metaclass").map(|r| (r, Some("<<metaclass>>")))
        };

        if let Some((rest, default_ann)) = decl_match {
            if let Some(before_brace) = rest.strip_suffix('{') {
                let (id, disp, ann, color) =
                    parse_class_decl_header(before_brace, default_ann, sl.line_no)?;
                let idx = builder.ensure_class(&id, disp, ann, color, current_ns, sl.line_no)?;
                scopes.push(Scope::ClassBlock {
                    idx,
                    open_line: sl.line_no,
                });
            } else if let Some((before_colon, inline_member)) = rest.split_once(':')
                && !before_colon.contains('"')
            {
                let (id, disp, ann, color) =
                    parse_class_decl_header(before_colon, default_ann, sl.line_no)?;
                let idx = builder.ensure_class(&id, disp, ann, color, current_ns, sl.line_no)?;
                let m = parse_member_line(inline_member);
                if !m.text.is_empty() {
                    builder.add_member(idx, m);
                }
            } else {
                let (id, disp, ann, color) =
                    parse_class_decl_header(rest, default_ann, sl.line_no)?;
                builder.ensure_class(&id, disp, ann, color, current_ns, sl.line_no)?;
            }
            continue;
        }

        // UML relationships: `Order "1" *-- "0..*" OrderItem : contains`
        if let Some(rel) = try_parse_relation(trimmed) {
            let lhs =
                builder.ensure_class(rel.left_cls, None, None, None, current_ns, sl.line_no)?;
            let rhs =
                builder.ensure_class(rel.right_cls, None, None, None, current_ns, sl.line_no)?;

            // If a floating note is connected via `N1 .. Foo` or `Foo .. N1`,
            // convert to a clean note attachment when `N1` has no prior attachment.
            if builder.cd.nodes[lhs].is_note && builder.cd.nodes[lhs].attach_to.is_none() {
                builder.cd.nodes[lhs].attach_to = Some((rhs, NoteSide::Right));
                continue;
            }
            if builder.cd.nodes[rhs].is_note && builder.cd.nodes[rhs].attach_to.is_none() {
                builder.cd.nodes[rhs].attach_to = Some((lhs, NoteSide::Right));
                continue;
            }

            let (from, to, start_marker, end_marker, card_left, card_right) =
                if rel.swap_for_hierarchy {
                    (
                        rhs,
                        lhs,
                        rel.end_marker,
                        rel.start_marker,
                        rel.card_right,
                        rel.card_left,
                    )
                } else {
                    (
                        lhs,
                        rhs,
                        rel.start_marker,
                        rel.end_marker,
                        rel.card_left,
                        rel.card_right,
                    )
                };

            charge_edges_diagram("plantuml", Some(sl.line_no), 1, "PlantUML relation")?;
            builder.cd.relations.push(ClassRelation {
                from,
                to,
                start_marker,
                end_marker,
                dashed: rel.dashed,
                card_left,
                card_right,
                label: rel.label,
            });
            continue;
        }

        // Single-line member addition: `Order : +id: UUID` or `Order : +List<Item> get()`
        if let Some((cls_part, member_part)) = split_member_colon(trimmed)
            && !cls_part.is_empty()
            && (!cls_part.contains(char::is_whitespace)
                || (cls_part.starts_with('"') && cls_part.ends_with('"')))
        {
            let idx = builder.ensure_class(cls_part, None, None, None, current_ns, sl.line_no)?;
            if !member_part.is_empty() {
                let m = parse_member_line(&normalize_puml_label(member_part));
                if !m.text.is_empty() {
                    builder.add_member(idx, m);
                }
            }
            continue;
        }

        return Err(syntax_err(
            sl.line_no,
            format!("unrecognized PlantUML class diagram statement `{trimmed}`"),
            "expected a class/interface/enum/object/package declaration, UML relation (`<|--`, `*--`, `o--`, `-->`, `..>`), member (`Foo : +bar`), or note",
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
        let (what, open_line) = match *scope {
            Scope::Namespace { open_line, .. } => ("package/namespace", open_line),
            Scope::Together { open_line } => ("together", open_line),
            Scope::ClassBlock { open_line, .. } => ("class", open_line),
        };
        return Err(syntax_err(
            open_line,
            format!("unclosed `{what}` block (missing `}}`)"),
            "add a closing `}` to match `{`",
        ));
    }
    if builder.cd.nodes.is_empty() && builder.cd.namespaces.is_empty() {
        return Err(syntax_err(
            lines.first().map_or(1, |l| l.line_no),
            "PlantUML class diagram has no classes or objects",
            "declare at least one class, interface, object, or relationship",
        ));
    }

    Ok(builder.finish())
}

pub(crate) fn render(
    chart: &PlantUmlChart,
    theme_name: &str,
    prep: &Preprocessed,
) -> Result<(Canvas, f32, f32)> {
    let mut cd = parse(&prep.lines, prep.skinparam.direction)?;
    if cd.title.is_none() {
        cd.title = prep.title.clone();
    }
    let (theme, palette) = chart.resolve_theme_and_palette(theme_name, &prep.skinparam);
    let font_family = chart.resolved_font_family(&theme);
    let ctx = chart.diagram_context(&theme, &palette, &font_family);
    diag_class::render(&ctx, &mut cd)
}
