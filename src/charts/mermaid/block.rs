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

//! Mermaid `block-beta` / `block` parser delegating layout & rendering to [`diagram::block`].

use std::collections::HashMap;

use super::super::canvas::Canvas;
use super::super::diagram::block as diag_block;
pub(crate) use super::super::diagram::block::{
    ArrowDirs, BlockEdge, BlockOptions, CompositeScope, LeafBlock, LeafKind, ParsedBlockDiagram,
    ScopeItem, TargetRef,
};
use super::super::error::{Error, Result};
use super::super::limits::{charge_edges_diagram, charge_nodes_diagram, check_nesting_diagram};
use super::MermaidChart;
use super::draw::{EdgeMarker, EdgeStroke, NodeShape};
use super::preprocess::{MermaidInitConfig, SourceLine};
use super::style::{StyleProps, parse_style_props, unquote_text};

impl ArrowDirs {
    fn parse(raw: &str, line_no: usize) -> Result<Self> {
        let mut dirs = Self::default();
        let mut any = false;
        for part in raw
            .split([',', ' '])
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            any = true;
            match part.to_ascii_lowercase().as_str() {
                "right" => dirs.right = true,
                "left" => dirs.left = true,
                "up" => dirs.up = true,
                "down" => dirs.down = true,
                "x" => {
                    dirs.left = true;
                    dirs.right = true;
                }
                "y" => {
                    dirs.up = true;
                    dirs.down = true;
                }
                other => {
                    return Err(Error::Mermaid {
                        line: Some(line_no),
                        message: format!(
                            "unknown block arrow direction `{other}` (expected right, left, up, down, x, or y)"
                        ),
                    });
                }
            }
        }
        if !any {
            return Err(Error::Mermaid {
                line: Some(line_no),
                message: "block arrow requires at least one direction (`right`, `left`, `up`, `down`, `x`, `y`)".to_string(),
            });
        }
        Ok(dirs)
    }
}

impl ParsedBlockDiagram {
    fn new() -> Self {
        Self {
            title: None,
            leaves: Vec::new(),
            scopes: vec![CompositeScope {
                title: None,
                span: 1,
                columns: None,
                items: Vec::new(),
                classes: Vec::new(),
                inline_style: StyleProps::default(),
            }],
            targets: HashMap::new(),
            edges: Vec::new(),
            class_defs: HashMap::new(),
            pending_classes: Vec::new(),
            pending_styles: Vec::new(),
            auto_seq: 0,
        }
    }

    fn next_auto_id(&mut self, prefix: &str) -> String {
        loop {
            self.auto_seq += 1;
            let cand = format!("__{prefix}_{}", self.auto_seq);
            if !self.targets.contains_key(&cand) {
                return cand;
            }
        }
    }

    fn push_leaf(&mut self, scope_idx: usize, leaf: LeafBlock, line_no: usize) -> Result<usize> {
        charge_nodes_diagram("mermaid", Some(line_no), 1, "Mermaid block")?;
        let idx = self.leaves.len();
        self.targets.insert(leaf.id.clone(), TargetRef::Leaf(idx));
        self.leaves.push(leaf);
        self.scopes[scope_idx].items.push(ScopeItem::Leaf(idx));
        Ok(idx)
    }

    fn resolve_edge_target(
        &mut self,
        scope_idx: usize,
        tok: ParsedToken,
        line_no: usize,
    ) -> Result<TargetRef> {
        if let Some(&existing) = self.targets.get(&tok.id) {
            if let TargetRef::Leaf(idx) = existing {
                let leaf = &mut self.leaves[idx];
                if tok.has_explicit_label {
                    leaf.label = tok.label;
                }
                if let Some(kind) = tok.explicit_kind {
                    leaf.kind = kind;
                }
                for cls in tok.classes {
                    if !leaf.classes.contains(&cls) {
                        leaf.classes.push(cls);
                    }
                }
            } else if let TargetRef::Composite(sidx) = existing {
                for cls in tok.classes {
                    if !self.scopes[sidx].classes.contains(&cls) {
                        self.scopes[sidx].classes.push(cls);
                    }
                }
            }
            return Ok(existing);
        }
        let kind = tok
            .explicit_kind
            .unwrap_or(LeafKind::Shape(NodeShape::Rect));
        let idx = self.push_leaf(
            scope_idx,
            LeafBlock {
                id: tok.id,
                label: tok.label,
                kind,
                span: tok.span,
                classes: tok.classes,
                inline_style: StyleProps::default(),
            },
            line_no,
        )?;
        Ok(TargetRef::Leaf(idx))
    }

    fn apply_styles(&mut self) {
        for (ids, class_name) in &self.pending_classes {
            let Some(props) = self.class_defs.get(class_name) else {
                continue;
            };
            for id in ids {
                if let Some(&t) = self.targets.get(id) {
                    match t {
                        TargetRef::Leaf(idx) => {
                            if !self.leaves[idx].classes.contains(class_name) {
                                self.leaves[idx].classes.push(class_name.clone());
                            }
                        }
                        TargetRef::Composite(sidx) => {
                            if !self.scopes[sidx].classes.contains(class_name) {
                                self.scopes[sidx].classes.push(class_name.clone());
                            }
                        }
                    }
                } else {
                    let _ = props;
                }
            }
        }
        for leaf in &mut self.leaves {
            let mut resolved = StyleProps::default();
            for cls in &leaf.classes {
                if let Some(props) = self.class_defs.get(cls) {
                    resolved.merge_from(props);
                }
            }
            resolved.merge_from(&leaf.inline_style);
            leaf.inline_style = resolved;
        }
        for scope in &mut self.scopes {
            let mut resolved = StyleProps::default();
            for cls in &scope.classes {
                if let Some(props) = self.class_defs.get(cls) {
                    resolved.merge_from(props);
                }
            }
            resolved.merge_from(&scope.inline_style);
            scope.inline_style = resolved;
        }
        for (id, style) in &self.pending_styles {
            if let Some(&target) = self.targets.get(id) {
                match target {
                    TargetRef::Leaf(idx) => self.leaves[idx].inline_style.merge_from(style),
                    TargetRef::Composite(sidx) => self.scopes[sidx].inline_style.merge_from(style),
                }
            }
        }
    }
}

struct ParsedToken {
    id: String,
    label: String,
    has_explicit_label: bool,
    explicit_kind: Option<LeafKind>,
    span: usize,
    classes: Vec<String>,
}

// ── Parser ─────────────────────────────────────────────────────────────────────

fn unquote_block_label(raw: &str) -> String {
    unquote_text(raw.trim())
}

/// Splits `line` on `;` outside quotes and shape delimiters.
fn split_semicolons(line: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut in_quotes = false;
    let mut escaped = false;
    let mut depth = 0usize;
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
        match ch {
            '"' => in_quotes = true,
            '[' | '(' | '{' => depth += 1,
            ']' | ')' | '}' => depth = depth.saturating_sub(1),
            ';' if depth == 0 => {
                let piece = line[start..i].trim();
                if !piece.is_empty() {
                    out.push(piece);
                }
                start = i + 1;
            }
            _ => {}
        }
    }
    let tail = line[start..].trim();
    if !tail.is_empty() {
        out.push(tail);
    }
    out
}

fn has_top_level_edge(stmt: &str) -> bool {
    let mut in_quotes = false;
    let mut escaped = false;
    let mut bracket = 0usize;
    let mut paren = 0usize;
    let mut brace = 0usize;
    let mut in_angle_label = false;
    let mut in_asym = false;
    for (i, ch) in stmt.char_indices() {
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
        let s = &stmt[i..];
        if bracket == 0 && paren == 0 && brace == 0 && !in_angle_label && !in_asym {
            if s.starts_with("<[") || s.starts_with("<(") {
                in_angle_label = true;
                continue;
            }
            if s.starts_with("-->")
                || s.starts_with("---")
                || s.starts_with("<-->")
                || s.starts_with("<->")
                || s.starts_with("<==>")
                || s.starts_with("==>")
                || s.starts_with("-.->")
                || s.starts_with("<-.->")
                || s.starts_with("-.-")
                || s.starts_with("-- ")
                || s.starts_with("-. ")
                || s.starts_with("== ")
            {
                return true;
            }
            if ch == '>'
                && i > 0
                && stmt[..i]
                    .chars()
                    .next_back()
                    .is_some_and(|p| p.is_alphanumeric() || p == '_')
            {
                in_asym = true;
                continue;
            }
        }
        match ch {
            '[' => bracket += 1,
            ']' => {
                if in_asym && bracket == 0 {
                    in_asym = false;
                } else {
                    bracket = bracket.saturating_sub(1);
                }
            }
            '(' => paren += 1,
            ')' => paren = paren.saturating_sub(1),
            '{' => brace += 1,
            '}' => brace = brace.saturating_sub(1),
            '>' if in_angle_label && bracket == 0 && paren == 0 => in_angle_label = false,
            _ => {}
        }
    }
    false
}

struct BlockScanner<'a> {
    src: &'a str,
    pos: usize,
    line_no: usize,
}

struct ParsedEdgeOp {
    stroke: EdgeStroke,
    start_marker: EdgeMarker,
    end_marker: EdgeMarker,
    label: Option<String>,
}

struct ParsedBlockHeader {
    id: String,
    title: Option<String>,
    span: usize,
    classes: Vec<String>,
}

impl<'a> BlockScanner<'a> {
    fn new(src: &'a str, line_no: usize) -> Self {
        Self {
            src,
            pos: 0,
            line_no,
        }
    }

    fn rest(&self) -> &'a str {
        &self.src[self.pos..]
    }

    fn skip_ws(&mut self) {
        while let Some(ch) = self.rest().chars().next() {
            if ch.is_whitespace() {
                self.pos += ch.len_utf8();
            } else {
                break;
            }
        }
    }

    fn starts_edge_at(&self, offset: usize) -> bool {
        let s = &self.src[offset..];
        s.starts_with("-->")
            || s.starts_with("---")
            || s.starts_with("<--")
            || s.starts_with("<->")
            || s.starts_with("<==")
            || s.starts_with("==>")
            || s.starts_with("-.")
            || s.starts_with("<-.")
            || s.starts_with("-- ")
            || s.starts_with("== ")
    }

    fn read_delimited(&mut self, open: &str, close: &str) -> Result<Option<String>> {
        if !self.rest().starts_with(open) {
            return Ok(None);
        }
        let open_pos = self.pos;
        self.pos += open.len();
        let content_start = self.pos;
        let mut in_quotes = false;
        while self.pos < self.src.len() {
            let rest = self.rest();
            if in_quotes {
                if rest.starts_with("\\\"") {
                    self.pos += 2;
                    continue;
                }
                if rest.starts_with('"') {
                    in_quotes = false;
                }
                let ch = rest.chars().next().unwrap();
                self.pos += ch.len_utf8();
                continue;
            }
            if rest.starts_with('"') {
                in_quotes = true;
                self.pos += 1;
                continue;
            }
            if rest.starts_with(close) {
                let inner = &self.src[content_start..self.pos];
                self.pos += close.len();
                return Ok(Some(unquote_block_label(inner)));
            }
            let ch = rest.chars().next().unwrap();
            self.pos += ch.len_utf8();
        }
        Err(Error::Mermaid {
            line: Some(self.line_no),
            message: format!(
                "unclosed block delimiter `{open}` starting near `{}`",
                &self.src[open_pos..]
            ),
        })
    }

    fn read_slash_delimited(&mut self, open: &str) -> Result<(NodeShape, String)> {
        let open_pos = self.pos;
        self.pos += open.len();
        let content_start = self.pos;
        let mut in_quotes = false;
        while self.pos < self.src.len() {
            let rest = self.rest();
            if in_quotes {
                if rest.starts_with("\\\"") {
                    self.pos += 2;
                    continue;
                }
                if rest.starts_with('"') {
                    in_quotes = false;
                }
                let ch = rest.chars().next().unwrap();
                self.pos += ch.len_utf8();
                continue;
            }
            if rest.starts_with('"') {
                in_quotes = true;
                self.pos += 1;
                continue;
            }
            if rest.starts_with("/]") || rest.starts_with("\\]") {
                let inner = &self.src[content_start..self.pos];
                let shape = match (open, &rest[..2]) {
                    ("[/", "/]") => NodeShape::Parallelogram,
                    ("[\\", "\\]") => NodeShape::ParallelogramAlt,
                    ("[/", "\\]") => NodeShape::Trapezoid,
                    _ => NodeShape::TrapezoidAlt,
                };
                self.pos += 2;
                return Ok((shape, unquote_block_label(inner)));
            }
            let ch = rest.chars().next().unwrap();
            self.pos += ch.len_utf8();
        }
        Err(Error::Mermaid {
            line: Some(self.line_no),
            message: format!(
                "unclosed block delimiter `{open}` starting near `{}`",
                &self.src[open_pos..]
            ),
        })
    }

    fn read_span(&mut self) -> Result<usize> {
        if !self.rest().starts_with(':') || self.rest().starts_with(":::") {
            return Ok(1);
        }
        self.pos += 1;
        let start = self.pos;
        while let Some(ch) = self.rest().chars().next() {
            if ch.is_alphanumeric() || ch == '_' {
                self.pos += ch.len_utf8();
            } else {
                break;
            }
        }
        let raw = &self.src[start..self.pos];
        let Ok(span) = raw.parse::<usize>() else {
            return Err(Error::Mermaid {
                line: Some(self.line_no),
                message: format!("invalid block column span `:{raw}` (expected positive integer)"),
            });
        };
        if span == 0 {
            return Err(Error::Mermaid {
                line: Some(self.line_no),
                message: "block column span must be at least 1".to_string(),
            });
        }
        Ok(span)
    }

    fn read_classes(&mut self) -> Vec<String> {
        let mut classes = Vec::new();
        while self.rest().starts_with(":::") {
            self.pos += 3;
            let cls_start = self.pos;
            while let Some(ch) = self.rest().chars().next() {
                if ch.is_alphanumeric() || ch == '_' || ch == '-' {
                    if ch == '-' && self.starts_edge_at(self.pos) {
                        break;
                    }
                    self.pos += ch.len_utf8();
                } else {
                    break;
                }
            }
            let cls = &self.src[cls_start..self.pos];
            if !cls.is_empty() {
                classes.push(cls.to_string());
            }
        }
        classes
    }

    fn parse_item(&mut self) -> Result<ParsedToken> {
        self.skip_ws();
        let id_start = self.pos;
        while let Some(ch) = self.rest().chars().next() {
            if ch.is_alphanumeric() || ch == '_' || ch == '.' {
                self.pos += ch.len_utf8();
            } else if ch == '-' {
                if self.starts_edge_at(self.pos) {
                    break;
                }
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.pos == id_start {
            return Err(Error::Mermaid {
                line: Some(self.line_no),
                message: format!("expected block identifier near `{}`", self.rest()),
            });
        }
        let id = self.src[id_start..self.pos].to_string();

        let mut span = 1usize;
        let mut label = id.clone();
        let mut has_explicit_label = false;
        let mut explicit_kind: Option<LeafKind> = None;

        // Block arrow: `id<["label"]>(right)` or `id<(right)>`
        if self.rest().starts_with('<') && !self.starts_edge_at(self.pos) {
            self.pos += 1; // '<'
            if self.rest().starts_with('[') {
                label = self.read_delimited("[", "]")?.unwrap_or_default();
                has_explicit_label = true;
                if !self.rest().starts_with('>') {
                    return Err(Error::Mermaid {
                        line: Some(self.line_no),
                        message: "expected `>` after block arrow label".to_string(),
                    });
                }
                self.pos += 1;
                let dir_raw = self
                    .read_delimited("(", ")")?
                    .ok_or_else(|| Error::Mermaid {
                        line: Some(self.line_no),
                        message: format!("block arrow `{id}` requires `(direction)`"),
                    })?;
                let dirs = ArrowDirs::parse(&dir_raw, self.line_no)?;
                explicit_kind = Some(LeafKind::BlockArrow(dirs));
            } else if self.rest().starts_with('(') {
                let dir_raw = self.read_delimited("(", ")")?.unwrap_or_default();
                if !self.rest().starts_with('>') {
                    return Err(Error::Mermaid {
                        line: Some(self.line_no),
                        message: "expected `>` after block arrow direction".to_string(),
                    });
                }
                self.pos += 1;
                let dirs = ArrowDirs::parse(&dir_raw, self.line_no)?;
                label = String::new();
                has_explicit_label = true;
                explicit_kind = Some(LeafKind::BlockArrow(dirs));
            } else {
                return Err(Error::Mermaid {
                    line: Some(self.line_no),
                    message: format!("malformed block arrow syntax near `<{}`", self.rest()),
                });
            }
        } else {
            let delimiters: &[(&str, &str, NodeShape)] = &[
                ("(((", ")))", NodeShape::DoubleCircle),
                ("((", "))", NodeShape::Circle),
                ("([", "])", NodeShape::Stadium),
                ("[[", "]]", NodeShape::Subroutine),
                ("[(", ")]", NodeShape::Cylinder),
                ("{{", "}}", NodeShape::Hexagon),
                ("[", "]", NodeShape::Rect),
                ("(", ")", NodeShape::Rounded),
                ("{", "}", NodeShape::Diamond),
                (">", "]", NodeShape::Asymmetric),
            ];
            if self.rest().starts_with("[/") {
                let (s, l) = self.read_slash_delimited("[/")?;
                label = l;
                has_explicit_label = true;
                explicit_kind = Some(LeafKind::Shape(s));
            } else if self.rest().starts_with("[\\") {
                let (s, l) = self.read_slash_delimited("[\\")?;
                label = l;
                has_explicit_label = true;
                explicit_kind = Some(LeafKind::Shape(s));
            } else {
                for &(open, close, kind) in delimiters {
                    if self.rest().starts_with(open) {
                        label = self.read_delimited(open, close)?.unwrap_or_default();
                        has_explicit_label = true;
                        explicit_kind = Some(LeafKind::Shape(kind));
                        break;
                    }
                }
            }
        }

        let mut classes = self.read_classes();
        if self.rest().starts_with(':') && !self.rest().starts_with(":::") {
            span = self.read_span()?;
        }
        classes.extend(self.read_classes());

        Ok(ParsedToken {
            id,
            label,
            has_explicit_label,
            explicit_kind,
            span,
            classes,
        })
    }

    fn read_pipe_label(&mut self) -> Result<Option<String>> {
        let saved = self.pos;
        self.skip_ws();
        if !self.rest().starts_with('|') {
            self.pos = saved;
            return Ok(None);
        }
        self.pos += 1;
        let start = self.pos;
        while self.pos < self.src.len() {
            let rest = self.rest();
            if rest.starts_with('|') {
                let raw = &self.src[start..self.pos];
                self.pos += 1;
                return Ok(Some(unquote_block_label(raw)));
            }
            let ch = rest.chars().next().unwrap();
            self.pos += ch.len_utf8();
        }
        Err(Error::Mermaid {
            line: Some(self.line_no),
            message: "unclosed `|...|` edge label".to_string(),
        })
    }

    fn parse_edge_op(&mut self) -> Result<Option<ParsedEdgeOp>> {
        self.skip_ws();
        if self.rest().is_empty() {
            return Ok(None);
        }
        let rest = self.rest();
        let make_op = |stroke, start_marker, end_marker, label| {
            Some(ParsedEdgeOp {
                stroke,
                start_marker,
                end_marker,
                label,
            })
        };

        if rest.starts_with("<-.") || rest.starts_with("-.") {
            let start = if rest.starts_with('<') {
                self.pos += 1;
                EdgeMarker::Arrow
            } else {
                EdgeMarker::None
            };
            self.pos += 2;
            if self.rest().starts_with("->") {
                self.pos += 2;
                let label = self.read_pipe_label()?;
                return Ok(make_op(EdgeStroke::Dotted, start, EdgeMarker::Arrow, label));
            }
            if self.rest().starts_with('-') {
                self.pos += 1;
                if self.rest().starts_with('>') {
                    self.pos += 1;
                    let label = self.read_pipe_label()?;
                    return Ok(make_op(EdgeStroke::Dotted, start, EdgeMarker::Arrow, label));
                }
                let label = self.read_pipe_label()?;
                return Ok(make_op(EdgeStroke::Dotted, start, EdgeMarker::None, label));
            }
            if let Some(end_rel) = self.rest().find(".->") {
                let txt = unquote_block_label(&self.rest()[..end_rel]);
                self.pos += end_rel + 3;
                return Ok(make_op(
                    EdgeStroke::Dotted,
                    start,
                    EdgeMarker::Arrow,
                    (!txt.is_empty()).then_some(txt),
                ));
            }
            if let Some(end_rel) = self.rest().find(".-") {
                let txt = unquote_block_label(&self.rest()[..end_rel]);
                self.pos += end_rel + 2;
                return Ok(make_op(
                    EdgeStroke::Dotted,
                    start,
                    EdgeMarker::None,
                    (!txt.is_empty()).then_some(txt),
                ));
            }
        }

        if rest.starts_with("<==") || rest.starts_with("==") {
            let start = if rest.starts_with('<') {
                self.pos += 1;
                EdgeMarker::Arrow
            } else {
                EdgeMarker::None
            };
            while self.rest().starts_with('=') {
                self.pos += 1;
            }
            let end = if self.rest().starts_with('>') {
                self.pos += 1;
                EdgeMarker::Arrow
            } else {
                EdgeMarker::None
            };
            if self.rest().starts_with(' ')
                && let Some(end_rel) = self.rest().find("==>")
            {
                let txt = unquote_block_label(&self.rest()[..end_rel]);
                self.pos += end_rel + 3;
                return Ok(make_op(
                    EdgeStroke::Thick,
                    start,
                    EdgeMarker::Arrow,
                    (!txt.is_empty()).then_some(txt),
                ));
            }
            let label = self.read_pipe_label()?;
            return Ok(make_op(EdgeStroke::Thick, start, end, label));
        }

        if rest.starts_with("<--") || rest.starts_with("<->") || rest.starts_with("--") {
            let start = if rest.starts_with('<') {
                self.pos += 1;
                EdgeMarker::Arrow
            } else {
                EdgeMarker::None
            };
            let dash_start = self.pos;
            while self.rest().starts_with('-') {
                self.pos += 1;
            }
            if self.pos == dash_start {
                return Ok(None);
            }
            if self.rest().starts_with('>') {
                self.pos += 1;
                let label = self.read_pipe_label()?;
                return Ok(make_op(EdgeStroke::Solid, start, EdgeMarker::Arrow, label));
            }
            if self.rest().starts_with(' ') {
                if let Some(end_rel) = self.rest().find("-->") {
                    let txt = unquote_block_label(&self.rest()[..end_rel]);
                    self.pos += end_rel + 3;
                    return Ok(make_op(
                        EdgeStroke::Solid,
                        start,
                        EdgeMarker::Arrow,
                        (!txt.is_empty()).then_some(txt),
                    ));
                }
                if let Some(end_rel) = self.rest().find("---") {
                    let txt = unquote_block_label(&self.rest()[..end_rel]);
                    self.pos += end_rel + 3;
                    return Ok(make_op(
                        EdgeStroke::Solid,
                        start,
                        EdgeMarker::None,
                        (!txt.is_empty()).then_some(txt),
                    ));
                }
            }
            let label = self.read_pipe_label()?;
            return Ok(make_op(EdgeStroke::Solid, start, EdgeMarker::None, label));
        }

        Ok(None)
    }
}

fn parse_block_header(
    line: &str,
    line_no: usize,
    diagram: &mut ParsedBlockDiagram,
) -> Result<ParsedBlockHeader> {
    let rest = line["block".len()..].trim();
    let mut id: Option<String> = None;
    let mut span = 1usize;
    let mut title: Option<String> = None;
    let mut classes = Vec::new();

    if let Some(mut after) = rest.strip_prefix(':') {
        // Forms: `block:id:span["Title"]:::cls`, `block:id["Title"]`, `block:span["Title"]`, `block:id:span`
        if let Some(cls_idx) = after.rfind(":::") {
            let tail = after[cls_idx + 3..].trim();
            if !tail.is_empty()
                && tail
                    .chars()
                    .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
            {
                classes.push(tail.to_string());
                after = after[..cls_idx].trim();
            }
        }
        let (head, bracket_label) = if let Some(open) = after.find('[') {
            if !after.ends_with(']') {
                return Err(Error::Mermaid {
                    line: Some(line_no),
                    message: format!("unclosed `[` in block header `{line}`"),
                });
            }
            (
                &after[..open],
                Some(unquote_block_label(&after[open + 1..after.len() - 1])),
            )
        } else {
            (after, None)
        };
        title = bracket_label;
        for part in head.split(':').filter(|p| !p.is_empty()) {
            if part.chars().all(|c| c.is_ascii_digit()) {
                let val: usize = part.parse().map_err(|_| Error::Mermaid {
                    line: Some(line_no),
                    message: format!("invalid block column span `:{part}`"),
                })?;
                if val == 0 {
                    return Err(Error::Mermaid {
                        line: Some(line_no),
                        message: "block column span must be at least 1".to_string(),
                    });
                }
                span = val;
            } else if id.is_none() {
                id = Some(part.to_string());
            } else {
                return Err(Error::Mermaid {
                    line: Some(line_no),
                    message: format!("unexpected token `{part}` in block header `{line}`"),
                });
            }
        }
    } else if !rest.is_empty() {
        let mut scanner = BlockScanner::new(rest, line_no);
        let tok = scanner.parse_item()?;
        id = Some(tok.id);
        span = tok.span;
        classes = tok.classes;
        if tok.has_explicit_label {
            title = Some(tok.label);
        }
        scanner.skip_ws();
        if !scanner.rest().is_empty() {
            return Err(Error::Mermaid {
                line: Some(line_no),
                message: format!("unexpected trailing `{}` in block header", scanner.rest()),
            });
        }
    }

    let id = id.unwrap_or_else(|| diagram.next_auto_id("group"));
    Ok(ParsedBlockHeader {
        id,
        title,
        span,
        classes,
    })
}

fn parse_block_diagram(lines: &[SourceLine]) -> Result<ParsedBlockDiagram> {
    let mut diagram = ParsedBlockDiagram::new();
    let mut stack: Vec<(usize, usize)> = vec![(0, 0)]; // (scope_idx, open_line_no)

    for sl in lines {
        let trimmed = sl.text.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(after) = trimmed.strip_prefix("title")
            && (after.is_empty()
                || after.starts_with(char::is_whitespace)
                || after.starts_with(':'))
        {
            let raw = after.trim_start_matches(':').trim();
            let t = unquote_block_label(raw);
            if !t.is_empty() {
                diagram.title = Some(t);
            }
            continue;
        }

        if let Some(after) = trimmed.strip_prefix("classDef")
            && after.starts_with(char::is_whitespace)
        {
            let rest = after.trim();
            let Some((name, props_raw)) = rest.split_once(char::is_whitespace) else {
                return Err(Error::Mermaid {
                    line: Some(sl.line_no),
                    message: "incomplete `classDef` statement".to_string(),
                });
            };
            diagram
                .class_defs
                .insert(name.trim().to_string(), parse_style_props(props_raw));
            continue;
        }

        if let Some(after) = trimmed.strip_prefix("class")
            && after.starts_with(char::is_whitespace)
        {
            let parts: Vec<&str> = after.split_whitespace().collect();
            if parts.len() < 2 {
                return Err(Error::Mermaid {
                    line: Some(sl.line_no),
                    message: "incomplete `class` statement".to_string(),
                });
            }
            let ids = parts[0].split(',').map(|s| s.trim().to_string()).collect();
            diagram
                .pending_classes
                .push((ids, parts[1].trim().to_string()));
            continue;
        }

        if let Some(after) = trimmed.strip_prefix("style")
            && after.starts_with(char::is_whitespace)
        {
            let rest = after.trim();
            let Some((target, props_raw)) = rest.split_once(char::is_whitespace) else {
                return Err(Error::Mermaid {
                    line: Some(sl.line_no),
                    message: "incomplete `style` statement".to_string(),
                });
            };
            diagram
                .pending_styles
                .push((target.trim().to_string(), parse_style_props(props_raw)));
            continue;
        }

        for stmt in split_semicolons(trimmed) {
            let cur_scope = stack.last().map(|s| s.0).unwrap_or(0);

            if stmt == "end" {
                if stack.len() <= 1 {
                    return Err(Error::Mermaid {
                        line: Some(sl.line_no),
                        message: "unexpected `end` without matching `block`".to_string(),
                    });
                }
                stack.pop();
                continue;
            }

            if let Some(after) = stmt.strip_prefix("columns")
                && (after.is_empty() || after.starts_with(char::is_whitespace))
            {
                let arg = after.trim();
                if arg.eq_ignore_ascii_case("auto") {
                    diagram.scopes[cur_scope].columns = None;
                    continue;
                }
                let Ok(n) = arg.parse::<usize>() else {
                    return Err(Error::Mermaid {
                        line: Some(sl.line_no),
                        message: format!(
                            "invalid `columns` argument `{arg}` (expected positive integer or `auto`)"
                        ),
                    });
                };
                if n == 0 {
                    return Err(Error::Mermaid {
                        line: Some(sl.line_no),
                        message: "`columns` count must be at least 1".to_string(),
                    });
                }
                diagram.scopes[cur_scope].columns = Some(n);
                continue;
            }

            if stmt == "block"
                || stmt.starts_with("block:")
                || stmt
                    .strip_prefix("block")
                    .is_some_and(|r| r.starts_with(char::is_whitespace))
            {
                let hdr = parse_block_header(stmt, sl.line_no, &mut diagram)?;
                check_nesting_diagram(
                    "mermaid",
                    Some(sl.line_no),
                    stack.len(),
                    "Mermaid block container",
                )?;
                charge_nodes_diagram("mermaid", Some(sl.line_no), 1, "Mermaid block")?;
                let child_idx = diagram.scopes.len();
                diagram.scopes.push(CompositeScope {
                    title: hdr.title,
                    span: hdr.span,
                    columns: None,
                    items: Vec::new(),
                    classes: hdr.classes,
                    inline_style: StyleProps::default(),
                });
                diagram
                    .targets
                    .insert(hdr.id, TargetRef::Composite(child_idx));
                diagram.scopes[cur_scope]
                    .items
                    .push(ScopeItem::Composite(child_idx));
                stack.push((child_idx, sl.line_no));
                continue;
            }

            if has_top_level_edge(stmt) {
                let mut scanner = BlockScanner::new(stmt, sl.line_no);
                let first_tok = scanner.parse_item()?;
                let mut prev = diagram.resolve_edge_target(cur_scope, first_tok, sl.line_no)?;
                let mut parsed_any_edge = false;
                while let Some(op) = scanner.parse_edge_op()? {
                    parsed_any_edge = true;
                    let next_tok = scanner.parse_item()?;
                    let next = diagram.resolve_edge_target(cur_scope, next_tok, sl.line_no)?;
                    charge_edges_diagram("mermaid", Some(sl.line_no), 1, "Mermaid block edge")?;
                    diagram.edges.push(BlockEdge {
                        from: prev,
                        to: next,
                        stroke: op.stroke,
                        start_marker: op.start_marker,
                        end_marker: op.end_marker,
                        label: op.label,
                    });
                    prev = next;
                }
                scanner.skip_ws();
                if !parsed_any_edge || !scanner.rest().is_empty() {
                    return Err(Error::Mermaid {
                        line: Some(sl.line_no),
                        message: format!(
                            "unexpected trailing `{}` in edge statement",
                            scanner.rest()
                        ),
                    });
                }
                continue;
            }

            // Grid items (one or more space-separated block items on a single line).
            let mut scanner = BlockScanner::new(stmt, sl.line_no);
            loop {
                scanner.skip_ws();
                if scanner.rest().is_empty() {
                    break;
                }
                let tok = scanner.parse_item()?;
                if tok.id == "space" && !tok.has_explicit_label && tok.explicit_kind.is_none() {
                    diagram.scopes[cur_scope]
                        .items
                        .push(ScopeItem::Space(tok.span));
                    continue;
                }
                let kind = tok
                    .explicit_kind
                    .unwrap_or(LeafKind::Shape(NodeShape::Rect));
                diagram.push_leaf(
                    cur_scope,
                    LeafBlock {
                        id: tok.id,
                        label: tok.label,
                        kind,
                        span: tok.span,
                        classes: tok.classes,
                        inline_style: StyleProps::default(),
                    },
                    sl.line_no,
                )?;
            }
        }
    }

    if stack.len() > 1 {
        let (_, open_line) = stack.pop().unwrap();
        return Err(Error::Mermaid {
            line: Some(open_line),
            message: "unclosed `block` container (missing `end`)".to_string(),
        });
    }

    if diagram.leaves.is_empty() && diagram.scopes.len() <= 1 {
        let line = lines.first().map(|l| l.line_no).or(Some(1));
        return Err(Error::Mermaid {
            line,
            message: "block diagram has no blocks".to_string(),
        });
    }

    diagram.apply_styles();
    Ok(diagram)
}

/// Renders a Mermaid `block-beta` / `block` diagram into pure SVG.
pub(crate) fn render(
    chart: &MermaidChart,
    effective_theme: &str,
    fm_title: Option<&str>,
    init_cfg: &MermaidInitConfig,
    lines: &[SourceLine],
) -> Result<(Canvas, f32, f32)> {
    let mut parsed = parse_block_diagram(lines)?;
    if parsed.title.is_none() {
        parsed.title = fm_title.map(str::to_string);
    }
    let (theme, palette) = chart.resolve_theme_and_palette(effective_theme);
    let font_family = chart.resolved_font_family(&theme);
    let ctx = chart.diagram_context(&theme, &palette, &font_family);
    let options = BlockOptions {
        font_size: init_cfg.font_size,
    };
    diag_block::render(&ctx, &parsed, &options)
}
