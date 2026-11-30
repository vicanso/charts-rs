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

//! Pure-SVG Mermaid `block-beta` / `block` diagram parser, hierarchical grid
//! layout engine, and renderer. Also exposes reusable grid packing and
//! orthogonal box-edge routing primitives for grid-based diagram engines.

use std::collections::HashMap;

use super::super::canvas::Canvas;
use super::super::color::Color;
use super::super::component::{Polygon, RawPath, Rect};
use super::super::error::{Error, Result};
use super::super::util::Point;
use super::MermaidChart;
use super::draw::{
    EdgeMarker, EdgeStroke, NodeShape, build_orthogonal_edge_path, clip_point_to_shape,
    draw_edge_label, draw_edge_marker, draw_node,
};
use super::layout::EdgeRouting;
use super::preprocess::{MermaidInitConfig, SourceLine};
use super::style::{
    EDGE_STROKE_WIDTH, EDGE_THICK_STROKE_WIDTH, MermaidPalette, NODE_STROKE_WIDTH, SUBGRAPH_RADIUS,
    SUBGRAPH_STROKE_WIDTH, StyleProps, ensure_readable_text, parse_style_props, unquote_text,
};
use super::text::{FormattedText, draw_multiline_text, format_and_measure};

const COL_GAP: f32 = 24.0;
const ROW_GAP: f32 = 26.0;
const GROUP_PAD: f32 = 14.0;
const GROUP_HEADER_H: f32 = 26.0;
const MIN_BLOCK_W: f32 = 88.0;
const MIN_BLOCK_H: f32 = 42.0;
const OUTER_PAD: f32 = 14.0;
const ORTHO_RADIUS: f32 = 6.0;

// ── Reusable Grid & Box-Edge Routing Primitives ────────────────────────────────

/// Position and column span assigned to one item inside a row-major grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GridCellPlacement {
    pub col: usize,
    pub row: usize,
    pub col_span: usize,
}

/// Packs items of column widths `spans` left-to-right into rows of `cols` columns,
/// returning `(row_count, placements)`.
pub(crate) fn pack_row_major(spans: &[usize], cols: usize) -> (usize, Vec<GridCellPlacement>) {
    let cols = cols.max(1);
    let mut placements = Vec::with_capacity(spans.len());
    let mut row = 0usize;
    let mut col = 0usize;
    for &raw_span in spans {
        let span = raw_span.max(1).min(cols);
        if col > 0 && col + span > cols {
            row += 1;
            col = 0;
        }
        placements.push(GridCellPlacement {
            col,
            row,
            col_span: span,
        });
        col += span;
        if col >= cols {
            row += 1;
            col = 0;
        }
    }
    let row_count = if placements.is_empty() {
        0
    } else if col == 0 {
        row
    } else {
        row + 1
    };
    (row_count, placements)
}

/// Computes clean orthogonal waypoints connecting axis-aligned rectangles
/// `src = (x, y, w, h)` and `dst = (x, y, w, h)` with optional perpendicular
/// `port_offset` for separating parallel edges.
pub(crate) fn route_grid_box_edge(
    src: (f32, f32, f32, f32),
    dst: (f32, f32, f32, f32),
    port_offset: f32,
) -> Vec<Point> {
    let (sx, sy, sw, sh) = src;
    let (dx, dy, dw, dh) = dst;

    let horiz_sep = dx >= sx + sw - 1.0 || sx >= dx + dw - 1.0;
    let vert_sep = dy >= sy + sh - 1.0 || sy >= dy + dh - 1.0;

    // Prefer clean straight vertical/horizontal drops when separated cleanly along one axis.
    let ov_l = sx.max(dx);
    let ov_r = (sx + sw).min(dx + dw);
    let ov_t = sy.max(dy);
    let ov_b = (sy + sh).min(dy + dh);

    if vert_sep && (!horiz_sep || ov_r - ov_l >= 14.0) {
        let (exit_y, enter_y) = if dy >= sy + sh - 1.0 {
            (sy + sh, dy)
        } else {
            (sy, dy + dh)
        };
        if ov_r - ov_l >= 14.0 {
            let x = ((ov_l + ov_r) * 0.5 + port_offset).clamp(ov_l + 4.0, ov_r - 4.0);
            return vec![Point::from((x, exit_y)), Point::from((x, enter_y))];
        }
        let px_s = (sx + sw * 0.5 + port_offset).clamp(sx + 6.0, sx + sw - 6.0);
        let px_d = (dx + dw * 0.5 + port_offset).clamp(dx + 6.0, dx + dw - 6.0);
        if (px_s - px_d).abs() < 2.0 {
            let mx = (px_s + px_d) * 0.5;
            return vec![Point::from((mx, exit_y)), Point::from((mx, enter_y))];
        }
        let mid_y = (exit_y + enter_y) * 0.5;
        return vec![
            Point::from((px_s, exit_y)),
            Point::from((px_s, mid_y)),
            Point::from((px_d, mid_y)),
            Point::from((px_d, enter_y)),
        ];
    }

    if horiz_sep {
        let (exit_x, enter_x) = if dx >= sx + sw - 1.0 {
            (sx + sw, dx)
        } else {
            (sx, dx + dw)
        };
        if ov_b - ov_t >= 14.0 {
            let y = ((ov_t + ov_b) * 0.5 + port_offset).clamp(ov_t + 4.0, ov_b - 4.0);
            return vec![Point::from((exit_x, y)), Point::from((enter_x, y))];
        }
        let py_s = (sy + sh * 0.5 + port_offset).clamp(sy + 6.0, sy + sh - 6.0);
        let py_d = (dy + dh * 0.5 + port_offset).clamp(dy + 6.0, dy + dh - 6.0);
        if (py_s - py_d).abs() < 2.0 {
            let my = (py_s + py_d) * 0.5;
            return vec![Point::from((exit_x, my)), Point::from((enter_x, my))];
        }
        let mid_x = (exit_x + enter_x) * 0.5;
        return vec![
            Point::from((exit_x, py_s)),
            Point::from((mid_x, py_s)),
            Point::from((mid_x, py_d)),
            Point::from((enter_x, py_d)),
        ];
    }

    // Fallback when one container encloses another or boxes overlap: segment between centers.
    let sc = Point::from((sx + sw * 0.5, sy + sh * 0.5));
    let dc = Point::from((dx + dw * 0.5, dy + dh * 0.5));
    vec![sc, dc]
}

// ── Block AST ──────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ArrowDirs {
    left: bool,
    right: bool,
    up: bool,
    down: bool,
}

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

#[derive(Clone, Debug)]
enum LeafKind {
    Shape(NodeShape),
    BlockArrow(ArrowDirs),
}

#[derive(Clone, Debug)]
struct LeafBlock {
    id: String,
    label: String,
    kind: LeafKind,
    span: usize,
    classes: Vec<String>,
    inline_style: StyleProps,
}

#[derive(Clone, Debug)]
struct CompositeScope {
    title: Option<String>,
    span: usize,
    columns: Option<usize>,
    items: Vec<ScopeItem>,
    classes: Vec<String>,
    inline_style: StyleProps,
}

#[derive(Clone, Debug)]
enum ScopeItem {
    Leaf(usize),
    Composite(usize),
    Space(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TargetRef {
    Leaf(usize),
    Composite(usize),
}

#[derive(Clone, Debug)]
struct BlockEdge {
    from: TargetRef,
    to: TargetRef,
    stroke: EdgeStroke,
    start_marker: EdgeMarker,
    end_marker: EdgeMarker,
    label: Option<String>,
}

struct ParsedBlockDiagram {
    title: Option<String>,
    leaves: Vec<LeafBlock>,
    scopes: Vec<CompositeScope>, // index 0 is root
    targets: HashMap<String, TargetRef>,
    edges: Vec<BlockEdge>,
    class_defs: HashMap<String, StyleProps>,
    pending_classes: Vec<(Vec<String>, String)>,
    pending_styles: Vec<(String, StyleProps)>,
    auto_seq: usize,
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

    fn push_leaf(&mut self, scope_idx: usize, leaf: LeafBlock) -> usize {
        let idx = self.leaves.len();
        self.targets.insert(leaf.id.clone(), TargetRef::Leaf(idx));
        self.leaves.push(leaf);
        self.scopes[scope_idx].items.push(ScopeItem::Leaf(idx));
        idx
    }

    fn resolve_edge_target(&mut self, scope_idx: usize, tok: ParsedToken) -> TargetRef {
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
            return existing;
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
        );
        TargetRef::Leaf(idx)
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
                let mut prev = diagram.resolve_edge_target(cur_scope, first_tok);
                let mut parsed_any_edge = false;
                loop {
                    let Some(op) = scanner.parse_edge_op()? else {
                        break;
                    };
                    parsed_any_edge = true;
                    let next_tok = scanner.parse_item()?;
                    let next = diagram.resolve_edge_target(cur_scope, next_tok);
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
                );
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

// ── Layout ─────────────────────────────────────────────────────────────────────

struct ScopePlan {
    cols: usize,
    placements: Vec<GridCellPlacement>,
    col_w: f32,
    row_heights: Vec<f32>,
}

#[derive(Clone, Copy, Default)]
struct PlacedRect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

fn measure_leaf(
    leaf: &LeafBlock,
    font_family: &str,
    font_size: f32,
) -> (FormattedText, (f32, f32)) {
    let ft = format_and_measure(&leaf.label, font_family, font_size);
    let (pad_w, pad_h) = match &leaf.kind {
        LeafKind::BlockArrow(_) => (42.0, 22.0),
        LeafKind::Shape(NodeShape::Diamond) => (48.0, 32.0),
        LeafKind::Shape(NodeShape::Hexagon) => (40.0, 24.0),
        LeafKind::Shape(NodeShape::Cylinder) => (30.0, 28.0),
        LeafKind::Shape(NodeShape::Circle | NodeShape::DoubleCircle) => {
            let side = (ft.width.max(ft.height) + 26.0).max(52.0);
            return (ft, (side, side));
        }
        _ => (28.0, 20.0),
    };
    let w = (ft.width + pad_w).max(MIN_BLOCK_W);
    let h = (ft.height + pad_h).max(MIN_BLOCK_H);
    (ft, (w, h))
}

fn plan_scope(
    scope_idx: usize,
    diagram: &ParsedBlockDiagram,
    leaf_sizes: &[(f32, f32)],
    scope_plans: &mut [Option<ScopePlan>],
    scope_titles: &[Option<FormattedText>],
) -> (f32, f32) {
    let scope = &diagram.scopes[scope_idx];
    let item_count = scope.items.len();
    let mut item_spans = Vec::with_capacity(item_count);
    let mut item_sizes = Vec::with_capacity(item_count);
    let mut is_space = Vec::with_capacity(item_count);

    for item in &scope.items {
        match *item {
            ScopeItem::Leaf(idx) => {
                item_spans.push(diagram.leaves[idx].span.max(1));
                item_sizes.push(leaf_sizes[idx]);
                is_space.push(false);
            }
            ScopeItem::Composite(child_idx) => {
                let child_size =
                    plan_scope(child_idx, diagram, leaf_sizes, scope_plans, scope_titles);
                item_spans.push(diagram.scopes[child_idx].span.max(1));
                item_sizes.push(child_size);
                is_space.push(false);
            }
            ScopeItem::Space(span) => {
                let span = span.max(1);
                item_spans.push(span);
                item_sizes.push((MIN_BLOCK_W * 0.5 * span as f32, MIN_BLOCK_H));
                is_space.push(true);
            }
        }
    }

    let cols = match scope.columns {
        Some(n) => n.max(1),
        None => item_spans.iter().copied().sum::<usize>().max(1),
    };
    let (row_count, placements) = pack_row_major(&item_spans, cols);

    let mut req_col_w = MIN_BLOCK_W;
    let mut row_heights = vec![MIN_BLOCK_H; row_count.max(1)];
    if row_count == 0 {
        row_heights = vec![MIN_BLOCK_H];
    }

    for (i, pl) in placements.iter().enumerate() {
        let (iw, ih) = item_sizes[i];
        let per_col = ((iw - COL_GAP * pl.col_span.saturating_sub(1) as f32)
            / pl.col_span.max(1) as f32)
            .max(0.0);
        if !is_space[i] {
            req_col_w = req_col_w.max(per_col);
            row_heights[pl.row] = row_heights[pl.row].max(ih);
        }
    }

    let inner_w = cols as f32 * req_col_w + cols.saturating_sub(1) as f32 * COL_GAP;
    let inner_h = if row_count == 0 {
        MIN_BLOCK_H
    } else {
        row_heights.iter().sum::<f32>() + row_count.saturating_sub(1) as f32 * ROW_GAP
    };

    let header_extra = if scope_idx == 0 {
        0.0
    } else {
        scope_titles[scope_idx]
            .as_ref()
            .map(|ft| (ft.height + 12.0).max(GROUP_HEADER_H))
            .unwrap_or(0.0)
    };

    let title_min_w = if scope_idx == 0 {
        0.0
    } else {
        scope_titles[scope_idx]
            .as_ref()
            .map(|ft| ft.width + GROUP_PAD * 2.0)
            .unwrap_or(0.0)
    };

    let (nat_w, nat_h) = if scope_idx == 0 {
        (inner_w, inner_h)
    } else {
        (
            (inner_w + GROUP_PAD * 2.0).max(title_min_w),
            inner_h + GROUP_PAD * 2.0 + header_extra,
        )
    };

    scope_plans[scope_idx] = Some(ScopePlan {
        cols,
        placements,
        col_w: req_col_w,
        row_heights,
    });
    (nat_w, nat_h)
}

fn assign_scope_rects(
    scope_idx: usize,
    bounds: PlacedRect,
    diagram: &ParsedBlockDiagram,
    scope_plans: &[Option<ScopePlan>],
    scope_titles: &[Option<FormattedText>],
    leaf_rects: &mut [PlacedRect],
    scope_rects: &mut [PlacedRect],
) {
    scope_rects[scope_idx] = bounds;
    let Some(plan) = scope_plans[scope_idx].as_ref() else {
        return;
    };
    let header_extra = if scope_idx == 0 {
        0.0
    } else {
        scope_titles[scope_idx]
            .as_ref()
            .map(|ft| (ft.height + 12.0).max(GROUP_HEADER_H))
            .unwrap_or(0.0)
    };
    let (inner_x, inner_y, inner_w, inner_h) = if scope_idx == 0 {
        (bounds.x, bounds.y, bounds.w, bounds.h)
    } else {
        (
            bounds.x + GROUP_PAD,
            bounds.y + GROUP_PAD + header_extra,
            (bounds.w - GROUP_PAD * 2.0).max(MIN_BLOCK_W),
            (bounds.h - GROUP_PAD * 2.0 - header_extra).max(MIN_BLOCK_H),
        )
    };

    let col_w = ((inner_w - plan.cols.saturating_sub(1) as f32 * COL_GAP)
        / plan.cols.max(1) as f32)
        .max(plan.col_w.min(inner_w));
    let total_gap_y = plan.row_heights.len().saturating_sub(1) as f32 * ROW_GAP;
    let nat_rows_sum: f32 = plan.row_heights.iter().sum::<f32>().max(1.0);
    let y_scale = ((inner_h - total_gap_y) / nat_rows_sum).max(1.0);

    let mut row_ys = Vec::with_capacity(plan.row_heights.len());
    let mut scaled_row_hs = Vec::with_capacity(plan.row_heights.len());
    let mut cy = inner_y;
    for &rh in &plan.row_heights {
        let h = rh * y_scale;
        row_ys.push(cy);
        scaled_row_hs.push(h);
        cy += h + ROW_GAP;
    }

    for (i, item) in diagram.scopes[scope_idx].items.iter().enumerate() {
        let pl = plan.placements[i];
        let x = inner_x + pl.col as f32 * (col_w + COL_GAP);
        let y = row_ys[pl.row];
        let w = pl.col_span as f32 * col_w + pl.col_span.saturating_sub(1) as f32 * COL_GAP;
        let h = scaled_row_hs[pl.row];
        let rect = PlacedRect { x, y, w, h };
        match *item {
            ScopeItem::Leaf(idx) => leaf_rects[idx] = rect,
            ScopeItem::Composite(child_idx) => assign_scope_rects(
                child_idx,
                rect,
                diagram,
                scope_plans,
                scope_titles,
                leaf_rects,
                scope_rects,
            ),
            ScopeItem::Space(_) => {}
        }
    }
}

// ── Rendering ──────────────────────────────────────────────────────────────────

#[allow(clippy::too_many_arguments)]
fn draw_block_arrow(
    c: &mut Canvas,
    rect: PlacedRect,
    dirs: ArrowDirs,
    fill: Color,
    stroke: Color,
    stroke_width: f32,
    text_color: Color,
    label: &FormattedText,
    font_family: &str,
    font_size: f32,
) {
    let (x, y, w, h) = (rect.x, rect.y, rect.w, rect.h);
    let cx = x + w * 0.5;
    let cy = y + h * 0.5;
    let head_x = (w * 0.30).min(26.0);
    let head_y = (h * 0.32).min(20.0);
    let half_shaft_h = h * 0.28;
    let half_shaft_w = w * 0.26;

    let points: Vec<Point> = if dirs.right && !dirs.left && !dirs.up && !dirs.down {
        let sx = x + w - head_x;
        vec![
            Point::from((x, cy - half_shaft_h)),
            Point::from((sx, cy - half_shaft_h)),
            Point::from((sx, y)),
            Point::from((x + w, cy)),
            Point::from((sx, y + h)),
            Point::from((sx, cy + half_shaft_h)),
            Point::from((x, cy + half_shaft_h)),
        ]
    } else if dirs.left && !dirs.right && !dirs.up && !dirs.down {
        let sx = x + head_x;
        vec![
            Point::from((x, cy)),
            Point::from((sx, y)),
            Point::from((sx, cy - half_shaft_h)),
            Point::from((x + w, cy - half_shaft_h)),
            Point::from((x + w, cy + half_shaft_h)),
            Point::from((sx, cy + half_shaft_h)),
            Point::from((sx, y + h)),
        ]
    } else if dirs.down && !dirs.up && !dirs.left && !dirs.right {
        let sy = y + h - head_y;
        vec![
            Point::from((cx - half_shaft_w, y)),
            Point::from((cx + half_shaft_w, y)),
            Point::from((cx + half_shaft_w, sy)),
            Point::from((x + w, sy)),
            Point::from((cx, y + h)),
            Point::from((x, sy)),
            Point::from((cx - half_shaft_w, sy)),
        ]
    } else if dirs.up && !dirs.down && !dirs.left && !dirs.right {
        let sy = y + head_y;
        vec![
            Point::from((cx, y)),
            Point::from((x + w, sy)),
            Point::from((cx + half_shaft_w, sy)),
            Point::from((cx + half_shaft_w, y + h)),
            Point::from((cx - half_shaft_w, y + h)),
            Point::from((cx - half_shaft_w, sy)),
            Point::from((x, sy)),
        ]
    } else if (dirs.left && dirs.right) && !(dirs.up || dirs.down) {
        let lx = x + head_x;
        let rx = x + w - head_x;
        vec![
            Point::from((x, cy)),
            Point::from((lx, y)),
            Point::from((lx, cy - half_shaft_h)),
            Point::from((rx, cy - half_shaft_h)),
            Point::from((rx, y)),
            Point::from((x + w, cy)),
            Point::from((rx, y + h)),
            Point::from((rx, cy + half_shaft_h)),
            Point::from((lx, cy + half_shaft_h)),
            Point::from((lx, y + h)),
        ]
    } else if (dirs.up && dirs.down) && !(dirs.left || dirs.right) {
        let ty = y + head_y;
        let by = y + h - head_y;
        vec![
            Point::from((cx, y)),
            Point::from((x + w, ty)),
            Point::from((cx + half_shaft_w, ty)),
            Point::from((cx + half_shaft_w, by)),
            Point::from((x + w, by)),
            Point::from((cx, y + h)),
            Point::from((x, by)),
            Point::from((cx - half_shaft_w, by)),
            Point::from((cx - half_shaft_w, ty)),
            Point::from((x, ty)),
        ]
    } else {
        // Multi-axis / 4-way cross arrow.
        let hs = half_shaft_w.min(half_shaft_h).max(10.0);
        let hx = head_x.min(w * 0.25);
        let hy = head_y.min(h * 0.25);
        vec![
            Point::from((cx, y)),
            Point::from((cx + hs * 1.4, y + hy)),
            Point::from((cx + hs, y + hy)),
            Point::from((cx + hs, cy - hs)),
            Point::from((x + w - hx, cy - hs)),
            Point::from((x + w - hx, cy - hs * 1.4)),
            Point::from((x + w, cy)),
            Point::from((x + w - hx, cy + hs * 1.4)),
            Point::from((x + w - hx, cy + hs)),
            Point::from((cx + hs, cy + hs)),
            Point::from((cx + hs, y + h - hy)),
            Point::from((cx + hs * 1.4, y + h - hy)),
            Point::from((cx, y + h)),
            Point::from((cx - hs * 1.4, y + h - hy)),
            Point::from((cx - hs, y + h - hy)),
            Point::from((cx - hs, cy + hs)),
            Point::from((x + hx, cy + hs)),
            Point::from((x + hx, cy + hs * 1.4)),
            Point::from((x, cy)),
            Point::from((x + hx, cy - hs * 1.4)),
            Point::from((x + hx, cy - hs)),
            Point::from((cx - hs, cy - hs)),
            Point::from((cx - hs, y + hy)),
            Point::from((cx - hs * 1.4, y + hy)),
        ]
    };

    if (stroke_width - 1.0).abs() > 0.05 {
        let mut d = String::new();
        for (i, p) in points.iter().enumerate() {
            d.push(if i == 0 { 'M' } else { 'L' });
            super::super::util::write_float(&mut d, p.x);
            d.push(' ');
            super::super::util::write_float(&mut d, p.y);
            d.push(' ');
        }
        d.push('Z');
        c.raw_path(RawPath {
            d,
            fill: Some(fill),
            stroke: Some(stroke),
            stroke_width,
            stroke_linejoin: Some("round"),
            ..Default::default()
        });
    } else {
        c.polygon(Polygon {
            points,
            fill: Some(fill),
            color: Some(stroke),
            ..Default::default()
        });
    }

    let text_cx = if dirs.right && !dirs.left && !dirs.up && !dirs.down {
        x + (w - head_x * 0.45) * 0.5
    } else if dirs.left && !dirs.right && !dirs.up && !dirs.down {
        x + (w + head_x * 0.45) * 0.5
    } else {
        cx
    };
    let text_cy = if dirs.down && !dirs.up && !dirs.left && !dirs.right {
        y + (h - head_y * 0.4) * 0.5
    } else if dirs.up && !dirs.down && !dirs.left && !dirs.right {
        y + (h + head_y * 0.4) * 0.5
    } else {
        cy
    };
    draw_multiline_text(
        c,
        text_cx,
        text_cy,
        label,
        font_family,
        font_size,
        text_color,
        "middle",
        false,
    );
}

fn target_rect(
    target: TargetRef,
    leaf_rects: &[PlacedRect],
    scope_rects: &[PlacedRect],
) -> PlacedRect {
    match target {
        TargetRef::Leaf(idx) => leaf_rects[idx],
        TargetRef::Composite(sidx) => scope_rects[sidx],
    }
}

/// Renders a Mermaid `block-beta` / `block` diagram into pure SVG.
pub(crate) fn render(
    chart: &MermaidChart,
    effective_theme: &str,
    fm_title: Option<&str>,
    init_cfg: &MermaidInitConfig,
    lines: &[SourceLine],
) -> Result<(String, f32, f32)> {
    let parsed = parse_block_diagram(lines)?;
    let (theme, palette) = chart.resolve_theme_and_palette(effective_theme);
    let font_family = chart.resolved_font_family(&theme);
    let font_size = init_cfg.font_size.unwrap_or(13.0);
    let title_font_size = (font_size - 0.5).max(11.0);

    let title_text = if !chart.base.title.text.is_empty() {
        Some(chart.base.title.text.clone())
    } else {
        parsed
            .title
            .clone()
            .or_else(|| fm_title.map(str::to_string))
    };
    let header_h = super::compute_header_height(chart, title_text.as_deref(), &theme);

    let mut leaf_fts = Vec::with_capacity(parsed.leaves.len());
    let mut leaf_sizes = Vec::with_capacity(parsed.leaves.len());
    for leaf in &parsed.leaves {
        let (ft, sz) = measure_leaf(leaf, &font_family, font_size);
        leaf_fts.push(ft);
        leaf_sizes.push(sz);
    }

    let scope_titles: Vec<Option<FormattedText>> = parsed
        .scopes
        .iter()
        .map(|s| {
            s.title
                .as_deref()
                .filter(|t| !t.is_empty())
                .map(|t| format_and_measure(t, &font_family, title_font_size))
        })
        .collect();

    let mut scope_plans: Vec<Option<ScopePlan>> = (0..parsed.scopes.len()).map(|_| None).collect();
    let (root_w, root_h) = plan_scope(0, &parsed, &leaf_sizes, &mut scope_plans, &scope_titles);

    let mut leaf_rects = vec![PlacedRect::default(); parsed.leaves.len()];
    let mut scope_rects = vec![PlacedRect::default(); parsed.scopes.len()];
    assign_scope_rects(
        0,
        PlacedRect {
            x: OUTER_PAD,
            y: OUTER_PAD,
            w: root_w,
            h: root_h,
        },
        &parsed,
        &scope_plans,
        &scope_titles,
        &mut leaf_rects,
        &mut scope_rects,
    );

    // Pre-compute parent scope relationships so each edge only treats non-ancestor,
    // non-descendant sibling leaves and composites as routing obstacles.
    let mut leaf_parent = vec![0usize; parsed.leaves.len()];
    let mut scope_parent = vec![None::<usize>; parsed.scopes.len()];
    for (sidx, scope) in parsed.scopes.iter().enumerate() {
        for item in &scope.items {
            match *item {
                ScopeItem::Leaf(lidx) => leaf_parent[lidx] = sidx,
                ScopeItem::Composite(cidx) => scope_parent[cidx] = Some(sidx),
                ScopeItem::Space(_) => {}
            }
        }
    }

    let edge_lbl_fs = (font_size - 1.5).max(10.0);
    struct PreparedBlockEdge {
        pts: Vec<Point>,
        start_marker: EdgeMarker,
        end_marker: EdgeMarker,
        stroke: EdgeStroke,
        label_ft: Option<FormattedText>,
    }

    // Clip endpoints precisely to non-rectangular leaf shapes while preserving
    // straight orthogonal projections onto flat Stadium top/bottom spans.
    let clip_grid_endpoint =
        |kind: &LeafKind, rect: PlacedRect, pt: Point, neighbor: Point| -> Point {
            let LeafKind::Shape(shape) = *kind else {
                return pt;
            };
            match shape {
                NodeShape::Rect | NodeShape::Rounded | NodeShape::Subroutine => pt,
                NodeShape::Stadium => {
                    let rx = (rect.h * 0.5).min(rect.w * 0.5);
                    let cx = rect.x + rect.w * 0.5;
                    let cy = rect.y + rect.h * 0.5;
                    if (pt.x - neighbor.x).abs() < 0.5 {
                        if pt.x >= rect.x + rx && pt.x <= rect.x + rect.w - rx {
                            pt
                        } else {
                            let dx = if pt.x < rect.x + rx {
                                (rect.x + rx) - pt.x
                            } else {
                                pt.x - (rect.x + rect.w - rx)
                            };
                            let dy = (rx * rx - dx * dx).max(0.0).sqrt();
                            let y = if pt.y >= cy { cy + dy } else { cy - dy };
                            Point::from((pt.x, y))
                        }
                    } else if (pt.y - neighbor.y).abs() < 0.5 {
                        let dy = (pt.y - cy).abs().min(rx);
                        let dx = (rx * rx - dy * dy).max(0.0).sqrt();
                        let x = if pt.x >= cx {
                            rect.x + rect.w - rx + dx
                        } else {
                            rect.x + rx - dx
                        };
                        Point::from((x, pt.y))
                    } else {
                        clip_point_to_shape(shape, cx, cy, rect.w, rect.h, neighbor)
                    }
                }
                NodeShape::Circle | NodeShape::DoubleCircle => {
                    let d = rect.w.min(rect.h);
                    clip_point_to_shape(
                        shape,
                        rect.x + rect.w * 0.5,
                        rect.y + rect.h * 0.5,
                        d,
                        d,
                        neighbor,
                    )
                }
                _ => clip_point_to_shape(
                    shape,
                    rect.x + rect.w * 0.5,
                    rect.y + rect.h * 0.5,
                    rect.w,
                    rect.h,
                    neighbor,
                ),
            }
        };

    // Route obstacle-free edges first so obstacle-detouring edges avoid crossing
    // or overlapping existing direct routes.
    let mut slots: Vec<Option<PreparedBlockEdge>> = (0..parsed.edges.len()).map(|_| None).collect();
    let mut deferred_detours = Vec::new();
    let mut placed_segments: Vec<(Point, Point)> = Vec::new();
    let root_bounds = scope_rects[0];

    for (edge_idx, edge) in parsed.edges.iter().enumerate() {
        if edge.stroke == EdgeStroke::Invisible {
            continue;
        }
        let sr = target_rect(edge.from, &leaf_rects, &scope_rects);
        let dr = target_rect(edge.to, &leaf_rects, &scope_rects);
        let mut pts = route_grid_box_edge((sr.x, sr.y, sr.w, sr.h), (dr.x, dr.y, dr.w, dr.h), 0.0);
        if pts.len() < 2 {
            continue;
        }

        let label_ft = edge
            .label
            .as_deref()
            .map(|lbl| format_and_measure(lbl, &font_family, edge_lbl_fs));

        let obstacles = collect_edge_obstacles(
            edge.from,
            edge.to,
            &leaf_rects,
            &scope_rects,
            &leaf_parent,
            &scope_parent,
        );
        if polyline_hits_obstacles(&pts, &obstacles, 2.0) {
            deferred_detours.push((edge_idx, edge, sr, dr, pts, obstacles, label_ft));
            continue;
        }

        if let TargetRef::Leaf(idx) = edge.from {
            pts[0] = clip_grid_endpoint(&parsed.leaves[idx].kind, sr, pts[0], pts[1]);
        }
        let n = pts.len();
        if let TargetRef::Leaf(idx) = edge.to {
            pts[n - 1] = clip_grid_endpoint(&parsed.leaves[idx].kind, dr, pts[n - 1], pts[n - 2]);
        }
        for w in pts.windows(2) {
            placed_segments.push((w[0], w[1]));
        }
        slots[edge_idx] = Some(PreparedBlockEdge {
            pts,
            start_marker: edge.start_marker,
            end_marker: edge.end_marker,
            stroke: edge.stroke,
            label_ft,
        });
    }

    for (edge_idx, edge, sr, dr, base_pts, obstacles, label_ft) in deferred_detours {
        let title_avoid = common_titled_header(
            edge.from,
            edge.to,
            &leaf_parent,
            &scope_parent,
            &scope_rects,
            &scope_titles,
        );
        let mut pts = detour_grid_edge(
            sr,
            dr,
            &obstacles,
            &placed_segments,
            root_bounds,
            title_avoid,
            label_ft.as_ref(),
        )
        .unwrap_or(base_pts);

        if let TargetRef::Leaf(idx) = edge.from {
            pts[0] = clip_grid_endpoint(&parsed.leaves[idx].kind, sr, pts[0], pts[1]);
        }
        let n = pts.len();
        if let TargetRef::Leaf(idx) = edge.to {
            pts[n - 1] = clip_grid_endpoint(&parsed.leaves[idx].kind, dr, pts[n - 1], pts[n - 2]);
        }
        for w in pts.windows(2) {
            placed_segments.push((w[0], w[1]));
        }
        slots[edge_idx] = Some(PreparedBlockEdge {
            pts,
            start_marker: edge.start_marker,
            end_marker: edge.end_marker,
            stroke: edge.stroke,
            label_ft,
        });
    }

    let mut prepared_edges: Vec<PreparedBlockEdge> = slots.into_iter().flatten().collect();

    // Expand canvas bounds only when an outer detour channel extends outside the grid.
    let mut min_x = OUTER_PAD;
    let mut min_y = OUTER_PAD;
    let mut max_x = OUTER_PAD + root_w;
    let mut max_y = OUTER_PAD + root_h;
    for pe in &prepared_edges {
        for &pt in &pe.pts {
            min_x = min_x.min(pt.x - 4.0);
            min_y = min_y.min(pt.y - 4.0);
            max_x = max_x.max(pt.x + 4.0);
            max_y = max_y.max(pt.y + 4.0);
        }
        if let Some(ref ft) = pe.label_ft {
            let (_, mid, _, _) = build_orthogonal_edge_path(&pe.pts, ORTHO_RADIUS);
            let hw = ft.width * 0.5 + 7.0 + 4.0;
            let hh = ft.height * 0.5 + 2.5 + 4.0;
            min_x = min_x.min(mid.x - hw);
            min_y = min_y.min(mid.y - hh);
            max_x = max_x.max(mid.x + hw);
            max_y = max_y.max(mid.y + hh);
        }
    }
    let extra_left = if min_x < OUTER_PAD {
        OUTER_PAD - min_x
    } else {
        0.0
    };
    let extra_top = if min_y < OUTER_PAD {
        OUTER_PAD - min_y
    } else {
        0.0
    };
    if extra_left > 0.0 || extra_top > 0.0 {
        for r in &mut leaf_rects {
            r.x += extra_left;
            r.y += extra_top;
        }
        for r in &mut scope_rects {
            r.x += extra_left;
            r.y += extra_top;
        }
        for pe in &mut prepared_edges {
            for pt in &mut pe.pts {
                pt.x += extra_left;
                pt.y += extra_top;
            }
        }
    }

    let diag_w = (root_w + OUTER_PAD * 2.0).max(max_x + extra_left + OUTER_PAD);
    let diag_h = (root_h + OUTER_PAD * 2.0).max(max_y + extra_top + OUTER_PAD);
    let (content_w, center_shift) =
        super::compute_canvas_width(chart, title_text.as_deref(), &theme, diag_w);
    let content_h = (diag_h + header_h + chart.base.margin.top + chart.base.margin.bottom).max(1.0);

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

    // 1. Draw composite block containers (outer to inner order preserves nesting paint).
    draw_composites_recursive(
        0,
        0,
        &parsed,
        &scope_rects,
        &scope_titles,
        &palette,
        &font_family,
        title_font_size,
        &mut cc,
    );

    // 2. Draw leaf blocks and block arrows.
    for (idx, leaf) in parsed.leaves.iter().enumerate() {
        let r = leaf_rects[idx];
        let stroke = leaf.inline_style.stroke.unwrap_or(palette.node_stroke);
        let stroke_w = leaf.inline_style.stroke_width.unwrap_or(NODE_STROKE_WIDTH);
        let ft = &leaf_fts[idx];

        match leaf.kind {
            LeafKind::BlockArrow(dirs) => {
                let fill = leaf.inline_style.fill.unwrap_or(palette.header_fill);
                let text_color = leaf.inline_style.color.unwrap_or_else(|| {
                    if leaf.inline_style.fill.is_none()
                        && palette.node_text_color != palette.text_color
                    {
                        ensure_readable_text(fill, palette.text_color)
                    } else {
                        palette.text_color
                    }
                });
                draw_block_arrow(
                    &mut cc,
                    r,
                    dirs,
                    fill,
                    stroke,
                    stroke_w,
                    text_color,
                    ft,
                    &font_family,
                    font_size,
                );
            }
            LeafKind::Shape(shape) => {
                let fill = leaf.inline_style.fill.unwrap_or(palette.node_fill);
                let text_color =
                    leaf.inline_style
                        .color
                        .unwrap_or(if leaf.inline_style.fill.is_some() {
                            palette.text_color
                        } else {
                            palette.node_text_color
                        });
                let (w, h) = match shape {
                    NodeShape::Circle | NodeShape::DoubleCircle => {
                        let d = r.w.min(r.h);
                        (d, d)
                    }
                    _ => (r.w, r.h),
                };
                draw_node(
                    &mut cc,
                    shape,
                    r.x + r.w * 0.5,
                    r.y + r.h * 0.5,
                    w,
                    h,
                    fill,
                    stroke,
                    stroke_w,
                    leaf.inline_style.stroke_dasharray.clone(),
                    text_color,
                    ft,
                    &font_family,
                    font_size,
                );
            }
        }
    }

    // 3. Draw edges and pill labels on top of blocks.
    let mut deferred_labels = Vec::new();
    for pe in &prepared_edges {
        let (d, mid, start_dir, end_dir) = build_orthogonal_edge_path(&pe.pts, ORTHO_RADIUS);
        let stroke_width = match pe.stroke {
            EdgeStroke::Thick => EDGE_THICK_STROKE_WIDTH,
            EdgeStroke::Solid | EdgeStroke::Dotted => EDGE_STROKE_WIDTH,
            EdgeStroke::Invisible => 0.0,
        };
        let dash = (pe.stroke == EdgeStroke::Dotted).then(|| "5,4".to_string());
        cc.raw_path(RawPath {
            d,
            fill: None,
            stroke: Some(palette.edge_stroke),
            stroke_width,
            stroke_dash_array: dash,
            stroke_linecap: Some("round"),
            stroke_linejoin: Some("round"),
            ..Default::default()
        });
        draw_edge_marker(
            &mut cc,
            pe.start_marker,
            pe.pts[0],
            (-start_dir.0, -start_dir.1),
            palette.edge_stroke,
            palette.opaque_bg,
            stroke_width,
        );
        draw_edge_marker(
            &mut cc,
            pe.end_marker,
            pe.pts[pe.pts.len() - 1],
            end_dir,
            palette.edge_stroke,
            palette.opaque_bg,
            stroke_width,
        );
        if let Some(ref ft) = pe.label_ft {
            deferred_labels.push((mid, ft));
        }
    }

    for (mid, ft) in &deferred_labels {
        draw_edge_label(
            &mut cc,
            *mid,
            ft,
            &palette,
            palette.text_color,
            &font_family,
            edge_lbl_fs,
        );
    }

    let _ = EdgeRouting::Orthogonal;
    let svg = canvas.svg()?;
    Ok((svg, out_w, out_h))
}

fn is_scope_ancestor(
    ancestor: usize,
    target: TargetRef,
    leaf_parent: &[usize],
    scope_parent: &[Option<usize>],
) -> bool {
    let mut cur = Some(match target {
        TargetRef::Leaf(idx) => leaf_parent[idx],
        TargetRef::Composite(sidx) => sidx,
    });
    let mut guard = 0;
    while let Some(s) = cur {
        if s == ancestor {
            return true;
        }
        cur = scope_parent[s];
        guard += 1;
        if guard > scope_parent.len() {
            break;
        }
    }
    false
}

fn collect_edge_obstacles(
    from: TargetRef,
    to: TargetRef,
    leaf_rects: &[PlacedRect],
    scope_rects: &[PlacedRect],
    leaf_parent: &[usize],
    scope_parent: &[Option<usize>],
) -> Vec<PlacedRect> {
    let is_descendant = |cand: TargetRef| -> bool {
        let check = |end: TargetRef| match end {
            TargetRef::Composite(s) => is_scope_ancestor(s, cand, leaf_parent, scope_parent),
            TargetRef::Leaf(_) => false,
        };
        check(from) || check(to)
    };
    let mut obs = Vec::with_capacity(leaf_rects.len() + scope_rects.len());
    for (idx, &r) in leaf_rects.iter().enumerate() {
        let tr = TargetRef::Leaf(idx);
        if tr == from || tr == to || is_descendant(tr) {
            continue;
        }
        obs.push(r);
    }
    for (sidx, &r) in scope_rects.iter().enumerate().skip(1) {
        let tr = TargetRef::Composite(sidx);
        if tr == from
            || tr == to
            || is_scope_ancestor(sidx, from, leaf_parent, scope_parent)
            || is_scope_ancestor(sidx, to, leaf_parent, scope_parent)
            || is_descendant(tr)
        {
            continue;
        }
        obs.push(r);
    }
    obs
}

fn common_titled_header(
    from: TargetRef,
    to: TargetRef,
    leaf_parent: &[usize],
    scope_parent: &[Option<usize>],
    scope_rects: &[PlacedRect],
    scope_titles: &[Option<FormattedText>],
) -> Option<PlacedRect> {
    let p_from = match from {
        TargetRef::Leaf(i) => Some(leaf_parent[i]),
        TargetRef::Composite(s) => scope_parent[s],
    }?;
    let p_to = match to {
        TargetRef::Leaf(i) => Some(leaf_parent[i]),
        TargetRef::Composite(s) => scope_parent[s],
    }?;
    if p_from != p_to || p_from == 0 {
        return None;
    }
    let ft = scope_titles[p_from].as_ref()?;
    let b = scope_rects[p_from];
    let h = (ft.height + 12.0).max(GROUP_HEADER_H) + 2.0;
    Some(PlacedRect {
        x: b.x,
        y: b.y,
        w: b.w,
        h,
    })
}

fn segment_hits_rect(a: Point, b: Point, r: PlacedRect, pad: f32) -> bool {
    let x0 = r.x - pad;
    let y0 = r.y - pad;
    let x1 = r.x + r.w + pad;
    let y1 = r.y + r.h + pad;
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let mut t0 = 0.0_f32;
    let mut t1 = 1.0_f32;
    for (p, q) in [
        (-dx, a.x - x0),
        (dx, x1 - a.x),
        (-dy, a.y - y0),
        (dy, y1 - a.y),
    ] {
        if p.abs() < 1e-6 {
            if q <= 0.0 {
                return false;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
        }
    }
    t0 < t1 - 1e-4
}

fn polyline_hits_obstacles(pts: &[Point], obstacles: &[PlacedRect], pad: f32) -> bool {
    pts.windows(2).any(|w| {
        obstacles
            .iter()
            .any(|&ob| segment_hits_rect(w[0], w[1], ob, pad))
    })
}

fn polyline_len(pts: &[Point]) -> f32 {
    pts.windows(2)
        .map(|w| (w[1].x - w[0].x).hypot(w[1].y - w[0].y))
        .sum()
}

fn simplify_ortho_pts(pts: &mut Vec<Point>) {
    let mut out: Vec<Point> = Vec::with_capacity(pts.len());
    for &p in pts.iter() {
        if let Some(&last) = out.last()
            && (last.x - p.x).abs() < 0.05
            && (last.y - p.y).abs() < 0.05
        {
            continue;
        }
        while out.len() >= 2 {
            let a = out[out.len() - 2];
            let b = out[out.len() - 1];
            let same_x = (a.x - b.x).abs() < 0.05 && (b.x - p.x).abs() < 0.05;
            let same_y = (a.y - b.y).abs() < 0.05 && (b.y - p.y).abs() < 0.05;
            if same_x || same_y {
                out.pop();
            } else {
                break;
            }
        }
        out.push(p);
    }
    *pts = out;
}

fn dedup_sorted(vals: &mut Vec<f32>) {
    vals.sort_by(f32::total_cmp);
    vals.dedup_by(|a, b| (*a - *b).abs() < 0.5);
}

fn build_gap_channels(intervals: &[(f32, f32)], outer_pad: f32) -> Vec<f32> {
    let mut coords = Vec::with_capacity(intervals.len() * 2);
    let mut min_v = f32::MAX;
    let mut max_v = f32::MIN;
    for &(lo, hi) in intervals {
        min_v = min_v.min(lo);
        max_v = max_v.max(hi);
        coords.push(lo);
        coords.push(hi);
    }
    dedup_sorted(&mut coords);
    let mut channels = Vec::new();
    for w in coords.windows(2) {
        let gap = w[1] - w[0];
        if gap >= 8.0 {
            let mid = (w[0] + w[1]) * 0.5;
            if !intervals
                .iter()
                .any(|&(lo, hi)| mid > lo - 2.0 && mid < hi + 2.0)
            {
                channels.push(mid);
                if gap >= 22.0 {
                    channels.push(mid - 7.0);
                    channels.push(mid + 7.0);
                }
            }
        }
    }
    if min_v.is_finite() && max_v.is_finite() {
        channels.push(min_v - outer_pad);
        channels.push(min_v - outer_pad - 12.0);
        channels.push(max_v + outer_pad);
        channels.push(max_v + outer_pad + 12.0);
    }
    dedup_sorted(&mut channels);
    channels
}

fn count_edge_interactions(cand: &[Point], placed: &[(Point, Point)]) -> (usize, usize) {
    let mut crosses = 0usize;
    let mut overlaps = 0usize;
    for w in cand.windows(2) {
        let (a, b) = (w[0], w[1]);
        let a_horiz = (a.y - b.y).abs() < 0.5;
        let a_vert = (a.x - b.x).abs() < 0.5;
        for &(c, d) in placed {
            let c_horiz = (c.y - d.y).abs() < 0.5;
            let c_vert = (c.x - d.x).abs() < 0.5;
            if a_horiz && c_horiz {
                if (a.y - c.y).abs() < 5.0 {
                    let ov = a.x.max(b.x).min(c.x.max(d.x)) - a.x.min(b.x).max(c.x.min(d.x));
                    if ov > 4.0 {
                        overlaps += 1;
                    }
                }
            } else if a_vert && c_vert {
                if (a.x - c.x).abs() < 5.0 {
                    let ov = a.y.max(b.y).min(c.y.max(d.y)) - a.y.min(b.y).max(c.y.min(d.y));
                    if ov > 4.0 {
                        overlaps += 1;
                    }
                }
            } else if a_horiz && c_vert {
                let y = a.y;
                let x = c.x;
                if x > a.x.min(b.x) + 2.0
                    && x < a.x.max(b.x) - 2.0
                    && y > c.y.min(d.y) + 2.0
                    && y < c.y.max(d.y) - 2.0
                {
                    crosses += 1;
                }
            } else if a_vert && c_horiz {
                let x = a.x;
                let y = c.y;
                if x > c.x.min(d.x) + 2.0
                    && x < c.x.max(d.x) - 2.0
                    && y > a.y.min(b.y) + 2.0
                    && y < a.y.max(b.y) - 2.0
                {
                    crosses += 1;
                }
            }
        }
    }
    (crosses, overlaps)
}

fn detour_grid_edge(
    sr: PlacedRect,
    dr: PlacedRect,
    obstacles: &[PlacedRect],
    placed_segments: &[(Point, Point)],
    root_bounds: PlacedRect,
    title_avoid: Option<PlacedRect>,
    label_ft: Option<&FormattedText>,
) -> Option<Vec<Point>> {
    let mut y_intervals: Vec<(f32, f32)> = obstacles.iter().map(|r| (r.y, r.y + r.h)).collect();
    y_intervals.push((sr.y, sr.y + sr.h));
    y_intervals.push((dr.y, dr.y + dr.h));
    let mut x_intervals: Vec<(f32, f32)> = obstacles.iter().map(|r| (r.x, r.x + r.w)).collect();
    x_intervals.push((sr.x, sr.x + sr.w));
    x_intervals.push((dr.x, dr.x + dr.w));

    let outer_pad = if label_ft.is_some() { 24.0 } else { 20.0 };
    let y_channels = build_gap_channels(&y_intervals, outer_pad);
    let x_channels = build_gap_channels(&x_intervals, outer_pad);

    let pill_hits_boxes = |cand: &[Point]| -> bool {
        let Some(ft) = label_ft else {
            return false;
        };
        let (_, mid, _, _) = build_orthogonal_edge_path(cand, ORTHO_RADIUS);
        let hw = ft.width * 0.5 + 7.0;
        let hh = ft.height * 0.5 + 2.5;
        let overlap = |r: PlacedRect| {
            mid.x + hw + 1.0 > r.x
                && r.x + r.w + 1.0 > mid.x - hw
                && mid.y + hh + 1.0 > r.y
                && r.y + r.h + 1.0 > mid.y - hh
        };
        overlap(sr) || overlap(dr) || obstacles.iter().any(|&ob| overlap(ob))
    };

    let score_candidate = |cand: &[Point], dir_bias: f32| -> f32 {
        let len = polyline_len(cand);
        let outside = cand.iter().any(|p| {
            p.x < root_bounds.x - 1.0
                || p.x > root_bounds.x + root_bounds.w + 1.0
                || p.y < root_bounds.y - 1.0
                || p.y > root_bounds.y + root_bounds.h + 1.0
        });
        let outer_pen = if outside { 45.0 } else { 0.0 };
        let (crosses, overlaps) = count_edge_interactions(cand, placed_segments);
        let title_pen = if title_avoid.is_some_and(|tb| polyline_hits_obstacles(cand, &[tb], 1.0)) {
            140.0
        } else {
            0.0
        };
        let pill_pen = if pill_hits_boxes(cand) { 220.0 } else { 0.0 };
        len + outer_pen
            + crosses as f32 * 70.0
            + overlaps as f32 * 180.0
            + title_pen
            + pill_pen
            + dir_bias
    };

    let mut best: Option<(f32, Vec<Point>)> = None;
    let mut consider = |cand: Vec<Point>, dir_bias: f32| {
        if polyline_hits_obstacles(&cand, obstacles, 3.0) {
            return;
        }
        let s = score_candidate(&cand, dir_bias);
        if best.as_ref().is_none_or(|(bs, _)| s < *bs) {
            best = Some((s, cand));
        }
    };

    let horiz_sep = dr.x >= sr.x + sr.w - 1.0 || sr.x >= dr.x + dr.w - 1.0;
    let vert_sep = dr.y >= sr.y + sr.h - 1.0 || sr.y >= dr.y + dr.h - 1.0;

    // Tier 1A: 4-point horizontal U-detour (e.g. same-row col 0 -> col 2 over/under col 1).
    if horiz_sep {
        let xa = sr.x + sr.w * 0.5;
        let xb = dr.x + dr.w * 0.5;
        for &lane_y in &y_channels {
            let exit_y = if lane_y <= sr.y - 8.0 {
                sr.y
            } else if lane_y >= sr.y + sr.h + 8.0 {
                sr.y + sr.h
            } else {
                continue;
            };
            let enter_y = if lane_y <= dr.y - 8.0 {
                dr.y
            } else if lane_y >= dr.y + dr.h + 8.0 {
                dr.y + dr.h
            } else {
                continue;
            };
            let cand = vec![
                Point::from((xa, exit_y)),
                Point::from((xa, lane_y)),
                Point::from((xb, lane_y)),
                Point::from((xb, enter_y)),
            ];
            let bias = if lane_y < sr.y { -4.0 } else { 0.0 };
            consider(cand, bias);
        }
    }

    // Tier 1B: 4-point vertical C-detour (e.g. same-column row 0 -> row 2 beside row 1).
    if vert_sep {
        let ya = sr.y + sr.h * 0.5;
        let yb = dr.y + dr.h * 0.5;
        for &lane_x in &x_channels {
            let exit_x = if lane_x <= sr.x - 8.0 {
                sr.x
            } else if lane_x >= sr.x + sr.w + 8.0 {
                sr.x + sr.w
            } else {
                continue;
            };
            let enter_x = if lane_x <= dr.x - 8.0 {
                dr.x
            } else if lane_x >= dr.x + dr.w + 8.0 {
                dr.x + dr.w
            } else {
                continue;
            };
            let cand = vec![
                Point::from((exit_x, ya)),
                Point::from((lane_x, ya)),
                Point::from((lane_x, yb)),
                Point::from((enter_x, yb)),
            ];
            let bias = if lane_x > sr.x + sr.w { -4.0 } else { 0.0 };
            consider(cand, bias);
        }
    }

    if let Some((_, pts)) = best {
        return Some(pts);
    }

    // Tier 2: Hanan-grid orthogonal shortest-path fallback across multi-row/col obstacles.
    hanan_grid_detour(sr, dr, obstacles, &x_channels, &y_channels)
}

fn hanan_grid_detour(
    sr: PlacedRect,
    dr: PlacedRect,
    obstacles: &[PlacedRect],
    x_channels: &[f32],
    y_channels: &[f32],
) -> Option<Vec<Point>> {
    use std::cmp::Ordering;
    use std::collections::BinaryHeap;

    #[derive(Copy, Clone)]
    struct State {
        cost: f32,
        node: usize,
        dir: u8, // 0 = start, 1 = horiz, 2 = vert
    }
    impl PartialEq for State {
        fn eq(&self, other: &Self) -> bool {
            self.cost == other.cost && self.node == other.node && self.dir == other.dir
        }
    }
    impl Eq for State {}
    impl Ord for State {
        fn cmp(&self, other: &Self) -> Ordering {
            other.cost.total_cmp(&self.cost)
        }
    }
    impl PartialOrd for State {
        fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
            Some(self.cmp(other))
        }
    }

    let mut xs = x_channels.to_vec();
    xs.push(sr.x + sr.w * 0.5);
    xs.push(dr.x + dr.w * 0.5);
    dedup_sorted(&mut xs);

    let mut ys = y_channels.to_vec();
    ys.push(sr.y + sr.h * 0.5);
    ys.push(dr.y + dr.h * 0.5);
    dedup_sorted(&mut ys);

    let mut points: Vec<Point> = Vec::with_capacity(xs.len() * ys.len() + 8);
    let nx = xs.len();
    let ny = ys.len();
    let mut grid_to_node = vec![vec![None::<usize>; ny]; nx];

    let inside_any = |p: Point| -> bool {
        let in_box = |r: PlacedRect, pad: f32| {
            p.x > r.x - pad && p.x < r.x + r.w + pad && p.y > r.y - pad && p.y < r.y + r.h + pad
        };
        in_box(sr, 0.0) || in_box(dr, 0.0) || obstacles.iter().any(|&ob| in_box(ob, 2.0))
    };

    for (ix, &x) in xs.iter().enumerate() {
        for (iy, &y) in ys.iter().enumerate() {
            let p = Point::from((x, y));
            if !inside_any(p) {
                let id = points.len();
                points.push(p);
                grid_to_node[ix][iy] = Some(id);
            }
        }
    }

    let add_ports = |r: PlacedRect, points: &mut Vec<Point>| -> Vec<(usize, Point)> {
        let cx = r.x + r.w * 0.5;
        let cy = r.y + r.h * 0.5;
        let candidates = [
            Point::from((cx, r.y)),
            Point::from((cx, r.y + r.h)),
            Point::from((r.x, cy)),
            Point::from((r.x + r.w, cy)),
        ];
        candidates
            .into_iter()
            .filter_map(|p| {
                if obstacles.iter().any(|&ob| {
                    p.x > ob.x - 2.0
                        && p.x < ob.x + ob.w + 2.0
                        && p.y > ob.y - 2.0
                        && p.y < ob.y + ob.h + 2.0
                }) {
                    return None;
                }
                let id = points.len();
                points.push(p);
                Some((id, p))
            })
            .collect()
    };

    let starts = add_ports(sr, &mut points);
    let goals = add_ports(dr, &mut points);
    if starts.is_empty() || goals.is_empty() {
        return None;
    }

    let n_pts = points.len();
    let mut adj: Vec<Vec<(usize, u8, f32)>> = vec![Vec::new(); n_pts];
    let seg_clear = |a: Point, b: Point| -> bool {
        !obstacles.iter().any(|&ob| segment_hits_rect(a, b, ob, 2.5))
            && !segment_hits_rect(a, b, sr, -0.5)
            && !segment_hits_rect(a, b, dr, -0.5)
    };

    for ix in 0..nx {
        for iy in 0..ny {
            let Some(u) = grid_to_node[ix][iy] else {
                continue;
            };
            if ix + 1 < nx
                && let Some(v) = grid_to_node[ix + 1][iy]
                && seg_clear(points[u], points[v])
            {
                let d = (points[v].x - points[u].x).abs();
                adj[u].push((v, 1, d));
                adj[v].push((u, 1, d));
            }
            if iy + 1 < ny
                && let Some(v) = grid_to_node[ix][iy + 1]
                && seg_clear(points[u], points[v])
            {
                let d = (points[v].y - points[u].y).abs();
                adj[u].push((v, 2, d));
                adj[v].push((u, 2, d));
            }
        }
    }

    let grid_nodes: Vec<(usize, Point)> = grid_to_node
        .iter()
        .flatten()
        .flatten()
        .map(|&id| (id, points[id]))
        .collect();
    for &(sid, sp) in &starts {
        for &(gid, gp) in &grid_nodes {
            let same_x = (sp.x - gp.x).abs() < 0.5;
            let same_y = (sp.y - gp.y).abs() < 0.5;
            if (same_x || same_y) && seg_clear(sp, gp) {
                let d = (gp.x - sp.x).hypot(gp.y - sp.y);
                let dir = if same_y { 1 } else { 2 };
                adj[sid].push((gid, dir, d));
            }
        }
    }
    for &(gid, gp) in &goals {
        for &(nid, np) in &grid_nodes {
            let same_x = (gp.x - np.x).abs() < 0.5;
            let same_y = (gp.y - np.y).abs() < 0.5;
            if (same_x || same_y) && seg_clear(np, gp) {
                let d = (gp.x - np.x).hypot(gp.y - np.y);
                let dir = if same_y { 1 } else { 2 };
                adj[nid].push((gid, dir, d));
            }
        }
    }

    let is_goal = |node: usize| goals.iter().any(|&(gid, _)| gid == node);
    let mut dist = vec![[f32::MAX; 3]; n_pts];
    let mut prev = vec![[None::<(usize, u8)>; 3]; n_pts];
    let mut heap = BinaryHeap::new();
    for &(sid, _) in &starts {
        dist[sid][0] = 0.0;
        heap.push(State {
            cost: 0.0,
            node: sid,
            dir: 0,
        });
    }

    let mut end_state = None;
    while let Some(State { cost, node, dir }) = heap.pop() {
        if cost > dist[node][dir as usize] + 1e-4 {
            continue;
        }
        if is_goal(node) {
            end_state = Some((node, dir));
            break;
        }
        for &(next, ndir, w) in &adj[node] {
            let bend = if dir != 0 && dir != ndir { 25.0 } else { 0.0 };
            let ncost = cost + w + bend;
            if ncost + 1e-4 < dist[next][ndir as usize] {
                dist[next][ndir as usize] = ncost;
                prev[next][ndir as usize] = Some((node, dir));
                heap.push(State {
                    cost: ncost,
                    node: next,
                    dir: ndir,
                });
            }
        }
    }

    let (mut cur, mut cdir) = end_state?;
    let mut path = vec![points[cur]];
    while let Some((pn, pd)) = prev[cur][cdir as usize] {
        path.push(points[pn]);
        cur = pn;
        cdir = pd;
    }
    path.reverse();
    simplify_ortho_pts(&mut path);
    (path.len() >= 2).then_some(path)
}

#[allow(clippy::too_many_arguments)]
fn draw_composites_recursive(
    scope_idx: usize,
    depth: usize,
    diagram: &ParsedBlockDiagram,
    scope_rects: &[PlacedRect],
    scope_titles: &[Option<FormattedText>],
    palette: &MermaidPalette,
    font_family: &str,
    title_font_size: f32,
    cc: &mut Canvas,
) {
    if scope_idx > 0 {
        let scope = &diagram.scopes[scope_idx];
        let b = scope_rects[scope_idx];
        let fill = scope
            .inline_style
            .fill
            .unwrap_or_else(|| palette.subgraph_fill(depth));
        let stroke = scope.inline_style.stroke.unwrap_or(palette.subgraph_stroke);
        let stroke_w = scope
            .inline_style
            .stroke_width
            .unwrap_or(SUBGRAPH_STROKE_WIDTH);
        let text_color = scope.inline_style.color.unwrap_or_else(|| {
            if scope.inline_style.fill.is_some() || palette.subgraph_fill_override.is_some() {
                ensure_readable_text(fill, palette.muted_text)
            } else {
                palette.muted_text
            }
        });

        cc.rect(Rect {
            left: b.x,
            top: b.y,
            width: b.w,
            height: b.h,
            rx: Some(SUBGRAPH_RADIUS),
            ry: Some(SUBGRAPH_RADIUS),
            fill: Some(fill.into()),
            color: Some(stroke),
            stroke_width: Some(stroke_w),
            stroke_dash_array: scope.inline_style.stroke_dasharray.clone(),
            ..Default::default()
        });

        if let Some(title_ft) = &scope_titles[scope_idx] {
            draw_multiline_text(
                cc,
                b.x + 12.0,
                b.y + 8.0 + title_ft.height * 0.5,
                title_ft,
                font_family,
                title_font_size,
                text_color,
                "start",
                true,
            );
        }
    }

    let next_depth = if scope_idx == 0 { 0 } else { depth + 1 };
    for item in &diagram.scopes[scope_idx].items {
        if let ScopeItem::Composite(child_idx) = *item {
            draw_composites_recursive(
                child_idx,
                next_depth,
                diagram,
                scope_rects,
                scope_titles,
                palette,
                font_family,
                title_font_size,
                cc,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_row_major_wraps_and_clamps_spans() {
        let (rows, cells) = pack_row_major(&[3, 2, 1, 1, 2], 3);
        assert_eq!(rows, 3);
        assert_eq!(
            cells,
            vec![
                GridCellPlacement {
                    col: 0,
                    row: 0,
                    col_span: 3
                },
                GridCellPlacement {
                    col: 0,
                    row: 1,
                    col_span: 2
                },
                GridCellPlacement {
                    col: 2,
                    row: 1,
                    col_span: 1
                },
                GridCellPlacement {
                    col: 0,
                    row: 2,
                    col_span: 1
                },
                GridCellPlacement {
                    col: 1,
                    row: 2,
                    col_span: 2
                },
            ]
        );
    }

    #[test]
    fn route_grid_box_edge_prefers_straight_overlap_drop() {
        let pts = route_grid_box_edge((0.0, 0.0, 300.0, 40.0), (200.0, 70.0, 100.0, 50.0), 0.0);
        assert_eq!(pts.len(), 2);
        assert!((pts[0].x - 250.0).abs() < 1e-3);
        assert!((pts[1].x - 250.0).abs() < 1e-3);
    }
}
