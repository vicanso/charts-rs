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

//! Shared C4 macro call parsing and IR lowering used by Mermaid C4 and
//! PlantUML C4 front-ends.

use std::collections::HashMap;

use super::super::color::{Color, parse_css_color};
use super::super::diagram::ClickLink;
use super::super::diagram::c4::{
    C4Boundary, C4BoundaryKind, C4DiagramKind, C4Element, C4ElementKind, C4Endpoint,
    C4RelDirection, C4Relation, C4Shape, C4StyleOverride, ParsedC4Diagram,
};
use super::super::error::{Error, Result};
use super::super::layout::LayoutDirection;
use super::super::limits;

pub(crate) fn c4_tagged_err(
    line: Option<usize>,
    code: super::super::error_codes::ErrorCode,
    feature: super::super::error_codes::FeatureTag,
    message: impl Into<String>,
    suggestion: Option<String>,
) -> Error {
    super::super::diag::Diag::diagram("c4", code, line, message)
        .with_feature(feature)
        .with_maybe_suggestion(suggestion)
        .into_tagged_error()
}

pub(crate) fn c4_err(
    line: Option<usize>,
    code: &'static str,
    message: impl Into<String>,
    suggestion: Option<String>,
) -> Error {
    Error::Diagram {
        language: "c4",
        line,
        code,
        message: message.into(),
        suggestion,
    }
}

pub(crate) fn parse_c4_color(raw: &str) -> Option<Color> {
    let t = raw.trim();
    if t.is_empty() {
        return None;
    }
    if let Some(c) = parse_css_color(t) {
        return Some(c);
    }
    if !t.starts_with('#')
        && matches!(t.len(), 3 | 4 | 6 | 8)
        && t.bytes().all(|b| b.is_ascii_hexdigit())
    {
        let with_hash = format!("#{t}");
        return parse_css_color(&with_hash);
    }
    None
}

pub(crate) fn parse_c4_shape(raw: &str) -> Option<C4Shape> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "roundedbox" | "rounded_box" | "roundedboxshape" => Some(C4Shape::RoundedBox),
        "box" | "rectangle" | "rect" => Some(C4Shape::Box),
        "cylinder" | "database" | "db" => Some(C4Shape::Cylinder),
        "pipe" | "queue" => Some(C4Shape::Queue),
        "person" => Some(C4Shape::Person),
        "component" => Some(C4Shape::Component),
        "hexagon" => Some(C4Shape::Hexagon),
        "circle" | "ellipse" => Some(C4Shape::Circle),
        _ => None,
    }
}

pub(crate) fn split_tags(raw: &str) -> Vec<String> {
    raw.split(['+', ',', ';'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_lowercase())
        .collect()
}

pub(crate) fn unquote_arg(raw: &str) -> String {
    let t = raw.trim();
    if t.len() >= 2
        && ((t.starts_with('"') && t.ends_with('"')) || (t.starts_with('\'') && t.ends_with('\'')))
    {
        let inner = &t[1..t.len() - 1];
        inner
            .replace("\\\"", "\"")
            .replace("\\'", "'")
            .replace("\\\\", "\\")
    } else {
        t.to_string()
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct MacroArgs {
    pub(crate) pos: Vec<String>,
    pub(crate) kw: HashMap<String, String>,
}

impl MacroArgs {
    pub(crate) fn get(&self, idx: usize, keys: &[&str]) -> Option<String> {
        for &k in keys {
            if let Some(v) = self.kw.get(k) {
                let trimmed = v.trim();
                if !trimmed.is_empty() {
                    return Some(trimmed.to_string());
                }
            }
        }
        self.pos.get(idx).and_then(|s| {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        })
    }
}

pub(crate) fn parse_macro_args(raw: &str) -> MacroArgs {
    let mut out = MacroArgs::default();
    if raw.trim().is_empty() {
        return out;
    }

    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;

    for (i, ch) in raw.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if let Some(q) = quote {
            if ch == '\\' {
                escaped = true;
            } else if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            '(' => paren_depth += 1,
            ')' => paren_depth = paren_depth.saturating_sub(1),
            '[' => bracket_depth += 1,
            ']' => bracket_depth = bracket_depth.saturating_sub(1),
            ',' if paren_depth == 0 && bracket_depth == 0 => {
                parts.push(&raw[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&raw[start..]);

    for part in parts {
        let trimmed = part.trim();
        if let Some(rest) = trimmed.strip_prefix('$')
            && let Some((k, v)) = rest.split_once('=')
        {
            let key = k.trim().to_ascii_lowercase();
            let val = unquote_arg(v);
            out.kw.insert(key, val);
            continue;
        }
        out.pos.push(unquote_arg(trimmed));
    }
    out
}

/// Splits `CallName(args...)` plus any trailing remainder (such as `{`).
pub(crate) fn split_macro_call(stmt: &str) -> Option<(&str, &str, &str)> {
    let trimmed = stmt.trim();
    let open = trimmed.find('(')?;
    let name = trimmed[..open].trim();
    if name.is_empty()
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return None;
    }

    let mut quote: Option<char> = None;
    let mut escaped = false;
    let mut depth = 0usize;
    let mut close_idx = None;

    for (rel_i, ch) in trimmed[open..].char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if let Some(q) = quote {
            if ch == '\\' {
                escaped = true;
            } else if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            '(' => depth += 1,
            ')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    close_idx = Some(open + rel_i);
                    break;
                }
            }
            _ => {}
        }
    }

    let close = close_idx?;
    let args = &trimmed[open + 1..close];
    let tail = trimmed[close + 1..].trim();
    Some((name, args, tail))
}

/// Counts net unquoted parenthesis delta in a line segment to merge multiline calls.
pub(crate) fn paren_balance(s: &str) -> (i32, Option<usize>) {
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let mut depth = 0i32;
    let mut first_open = None;

    for (i, ch) in s.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if let Some(q) = quote {
            if ch == '\\' {
                escaped = true;
            } else if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            '(' => {
                if first_open.is_none() {
                    first_open = Some(i);
                }
                depth += 1;
            }
            ')' => depth -= 1,
            _ => {}
        }
    }
    (depth, first_open)
}

#[derive(Clone, Debug)]
struct PendingMacroRel {
    line: usize,
    from_id: String,
    to_id: String,
    label: String,
    technology: Option<String>,
    index: Option<String>,
    bidirectional: bool,
    rel_dir: C4RelDirection,
    tags: Vec<String>,
    hidden: bool,
}

#[derive(Clone, Debug)]
struct ElementStyleRule {
    target: String,
    style: C4StyleOverride,
}

#[derive(Clone, Debug)]
struct RelStyleRule {
    from_id: String,
    to_id: String,
    style: C4StyleOverride,
}

/// Stateful builder lowering Mermaid C4 or PlantUML C4 statements into [`ParsedC4Diagram`].
pub(crate) struct C4MacroBuilder {
    pub(crate) diagram: ParsedC4Diagram,
    boundary_stack: Vec<usize>,
    element_ids: HashMap<String, usize>,
    boundary_ids: HashMap<String, usize>,
    pending_rels: Vec<PendingMacroRel>,
    tag_styles: HashMap<String, C4StyleOverride>,
    rel_tag_styles: HashMap<String, C4StyleOverride>,
    element_updates: Vec<ElementStyleRule>,
    rel_updates: Vec<RelStyleRule>,
    dynamic_index: usize,
}

impl C4MacroBuilder {
    pub(crate) fn new(kind: C4DiagramKind) -> Self {
        Self {
            diagram: ParsedC4Diagram {
                kind,
                direction: LayoutDirection::TopBottom,
                ..Default::default()
            },
            boundary_stack: Vec::new(),
            element_ids: HashMap::new(),
            boundary_ids: HashMap::new(),
            pending_rels: Vec::new(),
            tag_styles: HashMap::new(),
            rel_tag_styles: HashMap::new(),
            element_updates: Vec::new(),
            rel_updates: Vec::new(),
            dynamic_index: 1,
        }
    }

    pub(crate) fn close_boundary(&mut self, line: usize) -> Result<()> {
        if self.boundary_stack.pop().is_none() {
            return Err(c4_err(
                Some(line),
                "unbalanced_brace",
                "unexpected closing `}` with no open C4 boundary",
                Some("remove the extra `}` or add a matching `System_Boundary(...) {`".to_string()),
            ));
        }
        Ok(())
    }

    pub(crate) fn set_kind(&mut self, kind: C4DiagramKind) {
        self.diagram.kind = kind;
    }

    pub(crate) fn set_title(&mut self, title: String) {
        let t = unquote_arg(&title);
        if !t.is_empty() {
            self.diagram.title = Some(t);
        }
    }

    fn current_boundary(&self) -> Option<usize> {
        self.boundary_stack.last().copied()
    }

    #[allow(clippy::too_many_arguments)]
    fn register_element(
        &mut self,
        line: usize,
        id: String,
        kind: C4ElementKind,
        label: String,
        technology: Option<String>,
        description: Option<String>,
        tags: Vec<String>,
        link: Option<String>,
    ) -> Result<()> {
        if id.is_empty() {
            return Err(c4_err(
                Some(line),
                "syntax_error",
                "C4 element requires a non-empty alias/id",
                Some(
                    "provide an identifier as the first argument, e.g. `Person(user, \"User\")`"
                        .to_string(),
                ),
            ));
        }
        if self.element_ids.contains_key(&id) || self.boundary_ids.contains_key(&id) {
            return Err(c4_err(
                Some(line),
                "duplicate_id",
                format!("duplicate C4 element or boundary alias `{id}`"),
                Some(format!("rename `{id}` to a unique identifier")),
            ));
        }
        limits::charge_nodes_diagram("c4", Some(line), 1, "C4 element")?;
        let idx = self.diagram.elements.len();
        let link_obj = link.map(|href| ClickLink {
            href,
            tooltip: None,
            target: None,
        });
        self.diagram.elements.push(C4Element {
            id: id.clone(),
            kind,
            label,
            technology,
            description,
            stereotype: None,
            boundary: self.current_boundary(),
            tags,
            style: C4StyleOverride::default(),
            link: link_obj,
        });
        self.element_ids.insert(id, idx);
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn open_boundary(
        &mut self,
        line: usize,
        id: String,
        kind: C4BoundaryKind,
        label: String,
        type_label: Option<String>,
        description: Option<String>,
        tags: Vec<String>,
        link: Option<String>,
    ) -> Result<()> {
        limits::check_nesting_diagram(
            "c4",
            Some(line),
            self.boundary_stack.len() + 1,
            "C4 boundary",
        )?;
        if id.is_empty() {
            return Err(c4_err(
                Some(line),
                "syntax_error",
                "C4 boundary requires a non-empty alias/id",
                Some(
                    "provide an identifier as the first argument, e.g. `System_Boundary(b1, \"System\") {`"
                        .to_string(),
                ),
            ));
        }
        if self.element_ids.contains_key(&id) || self.boundary_ids.contains_key(&id) {
            return Err(c4_err(
                Some(line),
                "duplicate_id",
                format!("duplicate C4 boundary or element alias `{id}`"),
                Some(format!("rename `{id}` to a unique identifier")),
            ));
        }
        limits::charge_nodes_diagram("c4", Some(line), 1, "C4 element")?;
        let idx = self.diagram.boundaries.len();
        let link_obj = link.map(|href| ClickLink {
            href,
            tooltip: None,
            target: None,
        });
        self.diagram.boundaries.push(C4Boundary {
            id: id.clone(),
            kind,
            label,
            type_label,
            description,
            parent: self.current_boundary(),
            tags,
            style: C4StyleOverride::default(),
            link: link_obj,
        });
        self.boundary_ids.insert(id, idx);
        self.boundary_stack.push(idx);
        Ok(())
    }

    pub(crate) fn process_macro_call(
        &mut self,
        line: usize,
        name: &str,
        args_raw: &str,
        opens_block: bool,
    ) -> Result<()> {
        let args = parse_macro_args(args_raw);
        let lower = name.to_ascii_lowercase();

        // 1. Elements: Person / System
        if let Some(kind) = match lower.as_str() {
            "person" => Some(C4ElementKind::Person),
            "person_ext" => Some(C4ElementKind::PersonExt),
            "system" => Some(C4ElementKind::System),
            "system_ext" => Some(C4ElementKind::SystemExt),
            "systemdb" => Some(C4ElementKind::SystemDb),
            "systemdb_ext" => Some(C4ElementKind::SystemDbExt),
            "systemqueue" => Some(C4ElementKind::SystemQueue),
            "systemqueue_ext" => Some(C4ElementKind::SystemQueueExt),
            _ => None,
        } {
            let id = args.get(0, &["alias", "id"]).ok_or_else(|| {
                c4_err(
                    Some(line),
                    "syntax_error",
                    format!("`{name}` requires at least an alias and label"),
                    Some(format!("example: `{name}(id, \"Label\")`")),
                )
            })?;
            let label = args
                .get(1, &["label", "name"])
                .unwrap_or_else(|| id.clone());
            let descr = args.get(2, &["descr", "description"]);
            let tags = args
                .get(4, &["tags"])
                .map(|t| split_tags(&t))
                .unwrap_or_default();
            let link = args.get(5, &["link", "url"]);
            return self.register_element(line, id, kind, label, None, descr, tags, link);
        }

        // 2. Elements: Container / Component
        if let Some(kind) = match lower.as_str() {
            "container" => Some(C4ElementKind::Container),
            "container_ext" => Some(C4ElementKind::ContainerExt),
            "containerdb" => Some(C4ElementKind::ContainerDb),
            "containerdb_ext" => Some(C4ElementKind::ContainerDbExt),
            "containerqueue" => Some(C4ElementKind::ContainerQueue),
            "containerqueue_ext" => Some(C4ElementKind::ContainerQueueExt),
            "component" => Some(C4ElementKind::Component),
            "component_ext" => Some(C4ElementKind::ComponentExt),
            "componentdb" => Some(C4ElementKind::ComponentDb),
            "componentdb_ext" => Some(C4ElementKind::ComponentDbExt),
            "componentqueue" => Some(C4ElementKind::ComponentQueue),
            "componentqueue_ext" => Some(C4ElementKind::ComponentQueueExt),
            _ => None,
        } {
            let id = args.get(0, &["alias", "id"]).ok_or_else(|| {
                c4_err(
                    Some(line),
                    "syntax_error",
                    format!("`{name}` requires at least an alias and label"),
                    Some(format!("example: `{name}(id, \"Label\", \"Technology\")`")),
                )
            })?;
            let label = args
                .get(1, &["label", "name"])
                .unwrap_or_else(|| id.clone());
            let techn = args.get(2, &["techn", "technology"]);
            let descr = args.get(3, &["descr", "description"]);
            let tags = args
                .get(5, &["tags"])
                .map(|t| split_tags(&t))
                .unwrap_or_default();
            let link = args.get(6, &["link", "url"]);
            return self.register_element(line, id, kind, label, techn, descr, tags, link);
        }

        // 3. Deployment Nodes (boundary if `opens_block`, else leaf element)
        if matches!(
            lower.as_str(),
            "deployment_node"
                | "deployment_node_l"
                | "deployment_node_r"
                | "node"
                | "node_l"
                | "node_r"
        ) {
            let id = args.get(0, &["alias", "id"]).ok_or_else(|| {
                c4_err(
                    Some(line),
                    "syntax_error",
                    format!("`{name}` requires an alias and label"),
                    Some(format!("example: `{name}(dn, \"Node\", \"Docker\")`")),
                )
            })?;
            let label = args
                .get(1, &["label", "name"])
                .unwrap_or_else(|| id.clone());
            let node_type = args.get(2, &["type", "techn", "technology"]);
            let descr = args.get(3, &["descr", "description"]);
            let tags = args
                .get(5, &["tags"])
                .map(|t| split_tags(&t))
                .unwrap_or_default();
            let link = args.get(6, &["link", "url"]);
            if opens_block {
                return self.open_boundary(
                    line,
                    id,
                    C4BoundaryKind::DeploymentNode,
                    label,
                    node_type,
                    descr,
                    tags,
                    link,
                );
            }
            return self.register_element(
                line,
                id,
                C4ElementKind::DeploymentNode,
                label,
                node_type,
                descr,
                tags,
                link,
            );
        }

        // 4. Boundaries
        if let Some(b_kind) = match lower.as_str() {
            "boundary" => Some(C4BoundaryKind::Boundary),
            "enterprise_boundary" => Some(C4BoundaryKind::Enterprise),
            "system_boundary" => Some(C4BoundaryKind::System),
            "container_boundary" => Some(C4BoundaryKind::Container),
            _ => None,
        } {
            if !opens_block {
                return Err(c4_err(
                    Some(line),
                    "syntax_error",
                    format!("`{name}(...)` must be followed by `{{` to open a boundary block"),
                    Some(format!("write `{name}(...) {{ ... }}`")),
                ));
            }
            let id = args.get(0, &["alias", "id"]).ok_or_else(|| {
                c4_err(
                    Some(line),
                    "syntax_error",
                    format!("`{name}` requires an alias and label"),
                    Some(format!("example: `{name}(b1, \"Label\") {{`")),
                )
            })?;
            let label = args
                .get(1, &["label", "name"])
                .unwrap_or_else(|| id.clone());
            let (type_label, tags, link) = if b_kind == C4BoundaryKind::Boundary {
                (
                    args.get(2, &["type"]),
                    args.get(3, &["tags"])
                        .map(|t| split_tags(&t))
                        .unwrap_or_default(),
                    args.get(4, &["link", "url"]),
                )
            } else {
                (
                    args.get(99, &["type"]),
                    args.get(2, &["tags"])
                        .map(|t| split_tags(&t))
                        .unwrap_or_default(),
                    args.get(3, &["link", "url"]),
                )
            };
            return self.open_boundary(line, id, b_kind, label, type_label, None, tags, link);
        }

        // 5. Relationships & Layout constraints
        if matches!(
            lower.as_str(),
            "rel"
                | "rel_d"
                | "rel_down"
                | "rel_u"
                | "rel_up"
                | "rel_l"
                | "rel_left"
                | "rel_r"
                | "rel_right"
                | "rel_back"
                | "rel_neighbor"
                | "rel_back_neighbor"
                | "birel"
                | "birel_d"
                | "birel_down"
                | "birel_u"
                | "birel_up"
                | "birel_l"
                | "birel_left"
                | "birel_r"
                | "birel_right"
                | "birel_neighbor"
                | "rel_index"
                | "relindex"
                | "lay_u"
                | "lay_up"
                | "lay_d"
                | "lay_down"
                | "lay_l"
                | "lay_left"
                | "lay_r"
                | "lay_right"
        ) {
            let has_explicit_index_arg = matches!(lower.as_str(), "rel_index" | "relindex");
            let offset = usize::from(has_explicit_index_arg);
            let explicit_index = if has_explicit_index_arg {
                args.get(0, &["index"])
            } else {
                args.kw.get("index").cloned().filter(|s| !s.is_empty())
            };

            let from_id = args.get(offset, &["from"]).ok_or_else(|| {
                c4_err(
                    Some(line),
                    "syntax_error",
                    format!("`{name}` requires source and target identifiers"),
                    Some(format!("example: `{name}(a, b, \"Uses\")`")),
                )
            })?;
            let to_id = args.get(offset + 1, &["to"]).ok_or_else(|| {
                c4_err(
                    Some(line),
                    "syntax_error",
                    format!("`{name}` requires a target identifier"),
                    Some(format!("example: `{name}(a, b, \"Uses\")`")),
                )
            })?;

            let hidden = lower.starts_with("lay_");
            let raw_label = args.get(offset + 2, &["label"]).unwrap_or_default();
            let descr = args.get(offset + 4, &["descr", "description"]);
            let label = if hidden {
                String::new()
            } else if raw_label.is_empty() {
                descr.unwrap_or_default()
            } else {
                raw_label
            };
            let techn = args.get(offset + 3, &["techn", "technology"]);
            let tags = args
                .get(offset + 6, &["tags"])
                .map(|t| split_tags(&t))
                .unwrap_or_default();

            let bidirectional = lower.starts_with("birel");
            let rel_dir = match lower.as_str() {
                "rel_u" | "rel_up" | "birel_u" | "birel_up" | "lay_u" | "lay_up" => {
                    C4RelDirection::Up
                }
                "rel_d" | "rel_down" | "birel_d" | "birel_down" | "lay_d" | "lay_down" => {
                    C4RelDirection::Down
                }
                "rel_l" | "rel_left" | "birel_l" | "birel_left" | "lay_l" | "lay_left" => {
                    C4RelDirection::Left
                }
                "rel_r" | "rel_right" | "birel_r" | "birel_right" | "lay_r" | "lay_right" => {
                    C4RelDirection::Right
                }
                "rel_back" => C4RelDirection::Back,
                "rel_neighbor" | "birel_neighbor" => C4RelDirection::Neighbor,
                "rel_back_neighbor" => C4RelDirection::BackNeighbor,
                _ => C4RelDirection::Auto,
            };

            let index = if !hidden && self.diagram.kind == C4DiagramKind::Dynamic {
                let idx_val = explicit_index.unwrap_or_else(|| {
                    let s = self.dynamic_index.to_string();
                    self.dynamic_index += 1;
                    s
                });
                Some(idx_val)
            } else {
                explicit_index
            };

            limits::charge_edges_diagram("c4", Some(line), 1, "C4 relationship")?;
            self.pending_rels.push(PendingMacroRel {
                line,
                from_id,
                to_id,
                label,
                technology: techn,
                index,
                bidirectional,
                rel_dir,
                tags,
                hidden,
            });
            return Ok(());
        }

        // 6. Styling, tags, layout & display directives
        match lower.as_str() {
            "layout_top_down" => {
                self.diagram.direction = LayoutDirection::TopBottom;
                Ok(())
            }
            "layout_left_right" | "layout_landscape" => {
                self.diagram.direction = LayoutDirection::LeftRight;
                Ok(())
            }
            "layout_with_legend" | "show_legend" | "show_floating_legend" | "showlegend" => {
                self.diagram.show_legend = true;
                Ok(())
            }
            "hide_stereotype" | "hide_stereotypes" => {
                self.diagram.hide_stereotypes = true;
                Ok(())
            }
            "updatelayoutconfig" => {
                if let Some(n) = args
                    .get(0, &["c4shapeinrow", "shapeinrow"])
                    .and_then(|s| s.parse::<usize>().ok())
                {
                    self.diagram.shapes_in_row = Some(n);
                }
                Ok(())
            }
            "updateelementstyle"
            | "addelementtag"
            | "addpersontag"
            | "addsystemtag"
            | "addcontainertag"
            | "addcomponenttag"
            | "addboundarytag"
            | "updateboundarystyle"
            | "updatecontainerboundarystyle"
            | "updatesystemboundarystyle"
            | "updateenterpriseboundarystyle" => {
                let key = args
                    .get(0, &["tagstereo", "elementname", "stereotype", "tag"])
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                let bg_color = args.get(1, &["bgcolor"]).and_then(|v| parse_c4_color(&v));
                let font_color = args.get(2, &["fontcolor"]).and_then(|v| parse_c4_color(&v));
                let border_color = args
                    .get(3, &["bordercolor"])
                    .and_then(|v| parse_c4_color(&v));
                let shadowing = args
                    .get(4, &["shadowing"])
                    .is_some_and(|v| v.eq_ignore_ascii_case("true"));
                let shape = args.get(5, &["shape"]).and_then(|v| parse_c4_shape(&v));
                let border_dashed = args
                    .get(10, &["borderstyle"])
                    .map(|v| v.eq_ignore_ascii_case("dashed") || v.eq_ignore_ascii_case("dotted"));
                let stroke_width = args
                    .get(11, &["borderthickness"])
                    .and_then(|v| v.parse::<f32>().ok());
                let style = C4StyleOverride {
                    bg_color,
                    border_color,
                    font_color,
                    border_dashed,
                    stroke_width,
                    shadowing,
                    shape,
                    ..Default::default()
                };
                if !key.is_empty() {
                    if lower.starts_with("add") {
                        self.tag_styles.insert(key, style);
                    } else {
                        self.element_updates.push(ElementStyleRule { target: key, style });
                    }
                }
                Ok(())
            }
            "updaterelstyle" => {
                let from_id = args.get(0, &["from"]).unwrap_or_default();
                let to_id = args.get(1, &["to"]).unwrap_or_default();
                let text_color = args.get(2, &["textcolor"]).and_then(|v| parse_c4_color(&v));
                let line_color = args.get(3, &["linecolor"]).and_then(|v| parse_c4_color(&v));
                if !from_id.is_empty() && !to_id.is_empty() {
                    self.rel_updates.push(RelStyleRule {
                        from_id,
                        to_id,
                        style: C4StyleOverride {
                            text_color,
                            line_color,
                            ..Default::default()
                        },
                    });
                }
                Ok(())
            }
            "addreltag" => {
                let key = args
                    .get(0, &["tagstereo", "tag"])
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                let text_color = args.get(1, &["textcolor"]).and_then(|v| parse_c4_color(&v));
                let line_color = args.get(2, &["linecolor"]).and_then(|v| parse_c4_color(&v));
                let border_dashed = args
                    .get(3, &["linestyle"])
                    .map(|v| v.eq_ignore_ascii_case("dashed") || v.eq_ignore_ascii_case("dotted"));
                let stroke_width = args
                    .get(8, &["linethickness"])
                    .and_then(|v| v.parse::<f32>().ok());
                if !key.is_empty() {
                    self.rel_tag_styles.insert(
                        key,
                        C4StyleOverride {
                            text_color,
                            line_color,
                            border_dashed,
                            stroke_width,
                            ..Default::default()
                        },
                    );
                }
                Ok(())
            }
            "increment" => {
                let step = args
                    .get(0, &["offset", "step"])
                    .and_then(|s| s.parse::<usize>().ok())
                    .unwrap_or(1);
                self.dynamic_index += step;
                Ok(())
            }
            "setindex" => {
                if let Some(n) = args
                    .get(0, &["new_index", "index"])
                    .and_then(|s| s.parse::<usize>().ok())
                {
                    self.dynamic_index = n;
                }
                Ok(())
            }
            "show_person_portrait"
            | "show_person_outline"
            | "hide_person_sprite"
            | "show_person_sprite"
            | "layout_as_sketch"
            | "without_property_header"
            | "setpropertyheader"
            | "addproperty" => Ok(()),
            _ => Err(c4_tagged_err(
                Some(line),
                super::super::error_codes::ErrorCode::UnsupportedSyntax,
                super::super::error_codes::FeatureTag::C4UnsupportedSyntax,
                format!("unsupported C4 macro `{name}`"),
                Some(
                    "use standard C4 macros such as `Person`, `System`, `Container`, `Component`, `System_Boundary`, or `Rel`"
                        .to_string(),
                ),
            )),
        }
    }

    pub(crate) fn finish(mut self, eof_line: usize) -> Result<ParsedC4Diagram> {
        if let Some(&open_b) = self.boundary_stack.last() {
            let name = self
                .diagram
                .boundaries
                .get(open_b)
                .map(|b| b.id.as_str())
                .unwrap_or("boundary");
            return Err(c4_err(
                Some(eof_line),
                "unbalanced_brace",
                format!("unclosed boundary `{name}`: missing closing `}}`"),
                Some("add a matching `}` to close the open boundary block".to_string()),
            ));
        }

        // Apply tag styles & explicit updates to elements.
        for el in &mut self.diagram.elements {
            let mut merged = C4StyleOverride::default();
            for tag in &el.tags {
                if let Some(st) = self.tag_styles.get(tag) {
                    merged.merge_from(st);
                }
            }
            let default_stereo = el
                .kind
                .default_stereotype()
                .to_ascii_lowercase()
                .replace(' ', "_");
            let el_id_lower = el.id.to_ascii_lowercase();
            for upd in &self.element_updates {
                if upd.target == el_id_lower || upd.target == default_stereo {
                    merged.merge_from(&upd.style);
                }
            }
            merged.merge_from(&el.style);
            el.style = merged;
        }

        // Apply tag styles & explicit updates to boundaries.
        for b in &mut self.diagram.boundaries {
            let mut merged = C4StyleOverride::default();
            for tag in &b.tags {
                if let Some(st) = self.tag_styles.get(tag) {
                    merged.merge_from(st);
                }
            }
            let b_id_lower = b.id.to_ascii_lowercase();
            let b_kind_lower = b
                .kind
                .default_type_label()
                .to_ascii_lowercase()
                .replace(' ', "_");
            for upd in &self.element_updates {
                if upd.target == b_id_lower || upd.target == b_kind_lower {
                    merged.merge_from(&upd.style);
                }
            }
            merged.merge_from(&b.style);
            b.style = merged;
        }

        // Resolve relationship endpoints & styles.
        let resolve_ep = |id: &str| -> Option<C4Endpoint> {
            if let Some(&u) = self.element_ids.get(id) {
                Some(C4Endpoint::Element(u))
            } else {
                self.boundary_ids.get(id).copied().map(C4Endpoint::Boundary)
            }
        };

        for pr in self.pending_rels {
            let from = resolve_ep(&pr.from_id).ok_or_else(|| {
                c4_err(
                    Some(pr.line),
                    "unknown_element",
                    format!("relationship references unknown source `{}`", pr.from_id),
                    Some(format!(
                        "declare `{}` with `Person`, `System`, `Container`, or `Component` before referencing it",
                        pr.from_id
                    )),
                )
            })?;
            let to = resolve_ep(&pr.to_id).ok_or_else(|| {
                c4_err(
                    Some(pr.line),
                    "unknown_element",
                    format!("relationship references unknown target `{}`", pr.to_id),
                    Some(format!(
                        "declare `{}` with `Person`, `System`, `Container`, or `Component` before referencing it",
                        pr.to_id
                    )),
                )
            })?;

            let mut style = C4StyleOverride::default();
            for tag in &pr.tags {
                if let Some(st) = self.rel_tag_styles.get(tag) {
                    style.merge_from(st);
                }
            }
            for upd in &self.rel_updates {
                if upd.from_id == pr.from_id && upd.to_id == pr.to_id {
                    style.merge_from(&upd.style);
                }
            }

            self.diagram.relations.push(C4Relation {
                from,
                to,
                label: pr.label,
                technology: pr.technology,
                index: pr.index,
                bidirectional: pr.bidirectional,
                rel_dir: pr.rel_dir,
                style,
                hidden: pr.hidden,
            });
        }

        if self.diagram.elements.is_empty() && self.diagram.boundaries.is_empty() {
            return Err(c4_err(
                None,
                "empty_diagram",
                "C4 diagram contains no elements or boundaries",
                Some(
                    "add elements such as `Person(user, \"User\")` and `System(sys, \"App\")`"
                        .to_string(),
                ),
            ));
        }

        Ok(self.diagram)
    }
}
