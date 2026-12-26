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

//! Recursive-descent D2 subset parser, AST lowering, and strict validation.

use std::collections::{BTreeMap, HashMap, VecDeque};

use super::super::color::{Color, parse_css_color};
use super::super::error::{Error, Result};
use super::super::layout::LayoutDirection;
use super::super::limits;

fn d2_tagged_err(
    line: usize,
    code: super::super::error_codes::ErrorCode,
    feature: super::super::error_codes::FeatureTag,
    message: impl Into<String>,
    suggestion: impl Into<String>,
) -> Error {
    let sug: String = suggestion.into();
    super::super::diag::Diag::diagram("d2", code, Some(line), message)
        .with_feature(feature)
        .with_suggestion(sug)
        .into_tagged_error()
}

fn d2_forbidden_kw_tag(kw_lower: &str) -> super::super::error_codes::FeatureTag {
    match kw_lower {
        "vars" => super::super::error_codes::FeatureTag::D2Vars,
        "layers" => super::super::error_codes::FeatureTag::D2Layers,
        "scenarios" => super::super::error_codes::FeatureTag::D2Scenarios,
        "steps" => super::super::error_codes::FeatureTag::D2Steps,
        _ => super::super::error_codes::FeatureTag::D2UnsupportedSyntax,
    }
}

/// D2 node shapes supported in the subset.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum D2Shape {
    #[default]
    Rectangle,
    Square,
    Page,
    Parallelogram,
    Document,
    Cylinder,
    Queue,
    Package,
    Step,
    Callout,
    StoredData,
    Person,
    Diamond,
    Oval,
    Circle,
    Hexagon,
    Cloud,
    Text,
    Code,
    SqlTable,
    Class,
    Image,
}

impl D2Shape {
    fn parse(raw: &str, line: usize) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "rectangle" | "rect" => Ok(Self::Rectangle),
            "square" => Ok(Self::Square),
            "page" => Ok(Self::Page),
            "parallelogram" => Ok(Self::Parallelogram),
            "document" => Ok(Self::Document),
            "cylinder" => Ok(Self::Cylinder),
            "queue" => Ok(Self::Queue),
            "package" => Ok(Self::Package),
            "step" => Ok(Self::Step),
            "callout" => Ok(Self::Callout),
            "stored_data" => Ok(Self::StoredData),
            "person" => Ok(Self::Person),
            "diamond" => Ok(Self::Diamond),
            "oval" | "ellipse" => Ok(Self::Oval),
            "circle" => Ok(Self::Circle),
            "hexagon" => Ok(Self::Hexagon),
            "cloud" => Ok(Self::Cloud),
            "text" => Ok(Self::Text),
            "code" => Ok(Self::Code),
            "sql_table" => Ok(Self::SqlTable),
            "class" => Ok(Self::Class),
            "image" => Ok(Self::Image),
            other => Err(d2_tagged_err(
                line,
                super::super::error_codes::ErrorCode::InvalidShape,
                super::super::error_codes::FeatureTag::D2UnsupportedShape,
                format!("unsupported D2 shape `{other}`"),
                "use one of: rectangle, square, page, parallelogram, document, cylinder, \
                 queue, package, step, callout, stored_data, person, diamond, oval, circle, \
                 hexagon, cloud, text, code, sql_table, class",
            )),
        }
    }
}

/// SQL column constraint badge in `shape: sql_table`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SqlConstraint {
    PrimaryKey,
    ForeignKey,
    Unique,
    NotNull,
}

impl SqlConstraint {
    pub(crate) fn short_label(self) -> &'static str {
        match self {
            Self::PrimaryKey => "PK",
            Self::ForeignKey => "FK",
            Self::Unique => "UNQ",
            Self::NotNull => "NN",
        }
    }

    fn parse(raw: &str, line: usize) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().replace('-', "_").as_str() {
            "primary_key" | "pk" | "primary" => Ok(Self::PrimaryKey),
            "foreign_key" | "fk" | "foreign" => Ok(Self::ForeignKey),
            "unique" | "unq" | "uk" | "uq" => Ok(Self::Unique),
            "not_null" | "nn" | "notnull" => Ok(Self::NotNull),
            other => Err(d2_tagged_err(
                line,
                super::super::error_codes::ErrorCode::InvalidConstraint,
                super::super::error_codes::FeatureTag::D2UnsupportedConstraint,
                format!("unsupported sql_table constraint `{other}`"),
                "use `primary_key`, `foreign_key`, `unique`, or `not_null`",
            )),
        }
    }
}

/// A column row inside a `shape: sql_table` node.
#[derive(Clone, Debug)]
pub(crate) struct D2SqlColumn {
    pub(crate) name: String,
    pub(crate) col_type: String,
    pub(crate) constraints: Vec<SqlConstraint>,
    pub(crate) fill: Option<Color>,
}

/// A field or method member inside a `shape: class` node.
#[derive(Clone, Debug)]
pub(crate) struct D2ClassMember {
    pub(crate) name: String,
    pub(crate) type_or_return: String,
    pub(crate) is_method: bool,
    pub(crate) visibility: Option<char>,
}

/// Text case transformation (`style.text-transform`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TextTransform {
    Uppercase,
    Lowercase,
    Capitalize,
}

/// Resolved D2 `style.*` attributes for nodes, containers, or edges.
#[derive(Clone, Debug, Default)]
pub(crate) struct D2Style {
    pub(crate) fill: Option<Color>,
    pub(crate) stroke: Option<Color>,
    pub(crate) stroke_width: Option<f32>,
    pub(crate) stroke_dash: Option<f32>,
    pub(crate) stroke_dash_str: Option<String>,
    pub(crate) border_radius: Option<f32>,
    pub(crate) opacity: Option<f32>,
    pub(crate) font_size: Option<f32>,
    pub(crate) font_color: Option<Color>,
    pub(crate) bold: Option<bool>,
    pub(crate) italic: Option<bool>,
    pub(crate) underline: Option<bool>,
    pub(crate) shadow: bool,
    pub(crate) multiple: bool,
    pub(crate) three_d: bool,
    pub(crate) double_border: bool,
    pub(crate) animated: bool,
    pub(crate) mono_font: bool,
    pub(crate) text_transform: Option<TextTransform>,
}

impl D2Style {
    fn merge_from(&mut self, other: &Self) {
        if other.fill.is_some() {
            self.fill = other.fill;
        }
        if other.stroke.is_some() {
            self.stroke = other.stroke;
        }
        if other.stroke_width.is_some() {
            self.stroke_width = other.stroke_width;
        }
        if other.stroke_dash.is_some() {
            self.stroke_dash = other.stroke_dash;
        }
        if other.stroke_dash_str.is_some() {
            self.stroke_dash_str = other.stroke_dash_str.clone();
        }
        if other.border_radius.is_some() {
            self.border_radius = other.border_radius;
        }
        if other.opacity.is_some() {
            self.opacity = other.opacity;
        }
        if other.font_size.is_some() {
            self.font_size = other.font_size;
        }
        if other.font_color.is_some() {
            self.font_color = other.font_color;
        }
        if other.bold.is_some() {
            self.bold = other.bold;
        }
        if other.italic.is_some() {
            self.italic = other.italic;
        }
        if other.underline.is_some() {
            self.underline = other.underline;
        }
        if other.shadow {
            self.shadow = true;
        }
        if other.multiple {
            self.multiple = true;
        }
        if other.three_d {
            self.three_d = true;
        }
        if other.double_border {
            self.double_border = true;
        }
        if other.animated {
            self.animated = true;
        }
        if other.mono_font {
            self.mono_font = true;
        }
        if other.text_transform.is_some() {
            self.text_transform = other.text_transform;
        }
    }

    pub(crate) fn resolved_dash_array(&self) -> Option<String> {
        if let Some(ref s) = self.stroke_dash_str {
            return (!s.is_empty()).then(|| s.clone());
        }
        if let Some(d) = self.stroke_dash {
            if d > 0.0 {
                let v = if (d - d.round()).abs() < 0.01 {
                    format!("{}", d.round() as i32)
                } else {
                    format!("{d:.1}")
                };
                return Some(format!("{v},{v}"));
            }
            return None;
        }
        if self.animated {
            return Some("6,4".to_string());
        }
        None
    }
}

/// Canvas-relative `near` anchor position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NearPosition {
    TopLeft,
    TopCenter,
    TopRight,
    CenterLeft,
    CenterRight,
    BottomLeft,
    BottomCenter,
    BottomRight,
}

impl NearPosition {
    fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "top-left" => Some(Self::TopLeft),
            "top-center" => Some(Self::TopCenter),
            "top-right" => Some(Self::TopRight),
            "center-left" => Some(Self::CenterLeft),
            "center-right" => Some(Self::CenterRight),
            "bottom-left" => Some(Self::BottomLeft),
            "bottom-center" => Some(Self::BottomCenter),
            "bottom-right" => Some(Self::BottomRight),
            _ => None,
        }
    }
}

/// Target of a D2 `near` property.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum D2Near {
    Position(NearPosition),
    NodePath(String),
}

/// A parsed leaf node (or `sql_table` / `class` record node).
#[derive(Clone, Debug)]
pub(crate) struct D2Node {
    pub(crate) id: String,
    pub(crate) label: Option<String>,
    pub(crate) is_markdown: bool,
    pub(crate) is_code_block: bool,
    pub(crate) shape: D2Shape,
    pub(crate) container: Option<usize>,
    pub(crate) style: D2Style,
    pub(crate) sql_columns: Vec<D2SqlColumn>,
    pub(crate) class_fields: Vec<D2ClassMember>,
    pub(crate) class_methods: Vec<D2ClassMember>,
    pub(crate) link: Option<String>,
    pub(crate) tooltip: Option<String>,
    pub(crate) near: Option<D2Near>,
    pub(crate) explicit_width: Option<f32>,
    pub(crate) explicit_height: Option<f32>,
}

/// A parsed container (`subgraph` cluster).
#[derive(Clone, Debug)]
pub(crate) struct D2Container {
    pub(crate) id: String,
    pub(crate) label: Option<String>,
    pub(crate) parent: Option<usize>,
    pub(crate) direction: Option<LayoutDirection>,
    pub(crate) style: D2Style,
    pub(crate) link: Option<String>,
    pub(crate) tooltip: Option<String>,
    pub(crate) explicit_width: Option<f32>,
    pub(crate) explicit_height: Option<f32>,
}

/// Arrowhead shape on an edge endpoint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum D2ArrowShape {
    None,
    Arrow,
    Triangle,
    Diamond,
    FilledDiamond,
    Circle,
    FilledCircle,
    Cross,
    CfOne,
    CfOneRequired,
    CfMany,
    CfManyRequired,
}

impl D2ArrowShape {
    fn parse(raw: &str, line: usize) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().replace('_', "-").as_str() {
            "none" => Ok(Self::None),
            "arrow" => Ok(Self::Arrow),
            "triangle" => Ok(Self::Triangle),
            "diamond" => Ok(Self::Diamond),
            "filled-diamond" => Ok(Self::FilledDiamond),
            "circle" => Ok(Self::Circle),
            "filled-circle" => Ok(Self::FilledCircle),
            "cross" | "x" => Ok(Self::Cross),
            "cf-one" => Ok(Self::CfOne),
            "cf-one-required" => Ok(Self::CfOneRequired),
            "cf-many" => Ok(Self::CfMany),
            "cf-many-required" => Ok(Self::CfManyRequired),
            "box" => Ok(Self::FilledDiamond),
            other => Err(d2_tagged_err(
                line,
                super::super::error_codes::ErrorCode::InvalidStyle,
                super::super::error_codes::FeatureTag::D2UnsupportedStyle,
                format!("unsupported arrowhead shape `{other}`"),
                "use one of: none, arrow, triangle, diamond, filled-diamond, circle, \
                 filled-circle, cross, cf-one, cf-one-required, cf-many, cf-many-required",
            )),
        }
    }
}

/// Edge endpoint arrowhead customization.
#[derive(Clone, Debug, Default)]
pub(crate) struct D2Arrowhead {
    pub(crate) label: Option<String>,
    pub(crate) shape: Option<D2ArrowShape>,
}

/// Syntactic D2 edge operator.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum D2EdgeOp {
    Forward,
    Backward,
    Bidirectional,
    Undirected,
}

/// Resolved endpoint of an edge.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum D2Endpoint {
    Node {
        index: usize,
        member: Option<String>,
    },
    Container(usize),
}

impl D2Endpoint {
    fn base_key(&self) -> (bool, usize, Option<String>) {
        match self {
            Self::Node { index, member } => (false, *index, member.clone()),
            Self::Container(idx) => (true, *idx, None),
        }
    }
}

/// A parsed D2 edge.
#[derive(Clone, Debug)]
pub(crate) struct D2Edge {
    pub(crate) from: D2Endpoint,
    pub(crate) to: D2Endpoint,
    pub(crate) op: D2EdgeOp,
    pub(crate) label: Option<String>,
    pub(crate) style: D2Style,
    pub(crate) source_arrowhead: D2Arrowhead,
    pub(crate) target_arrowhead: D2Arrowhead,
}

/// Complete lowered D2 diagram intermediate representation.
#[derive(Clone, Debug)]
pub(crate) struct D2Graph {
    pub(crate) direction: LayoutDirection,
    pub(crate) nodes: Vec<D2Node>,
    pub(crate) node_map: HashMap<String, usize>,
    pub(crate) containers: Vec<D2Container>,
    pub(crate) edges: Vec<D2Edge>,
}

// ── Reusable Class Definition ─────────────────────────────────────────────────

#[derive(Clone, Debug, Default)]
struct ClassDef {
    label: Option<String>,
    shape: Option<D2Shape>,
    style: D2Style,
    link: Option<String>,
    tooltip: Option<String>,
    near: Option<String>,
    width: Option<f32>,
    height: Option<f32>,
    source_arrowhead: D2Arrowhead,
    target_arrowhead: D2Arrowhead,
}

// ── AST Types ─────────────────────────────────────────────────────────────────

#[derive(Clone, Debug)]
enum AstValue {
    Empty,
    Scalar(String),
    BlockString { tag: Option<String>, text: String },
    Array(Vec<String>),
}

impl AstValue {
    fn as_text(&self) -> Option<String> {
        match self {
            Self::Empty => None,
            Self::Scalar(text) | Self::BlockString { text, .. } => Some(text.clone()),
            Self::Array(items) => Some(items.join(", ")),
        }
    }

    fn as_array(&self) -> Vec<String> {
        match self {
            Self::Empty => Vec::new(),
            Self::Scalar(text) | Self::BlockString { text, .. } => {
                if text.trim().is_empty() {
                    Vec::new()
                } else {
                    vec![text.trim().to_string()]
                }
            }
            Self::Array(items) => items.clone(),
        }
    }

    fn is_empty(&self) -> bool {
        matches!(self, Self::Empty)
    }
}

#[derive(Clone, Debug)]
enum EdgeIndex {
    Exact(usize),
    Wildcard,
}

#[derive(Clone, Debug)]
enum AstStmt {
    Assign {
        line: usize,
        path: Vec<String>,
        value: AstValue,
        block: Option<AstBlock>,
    },
    Edge {
        line: usize,
        chain: Vec<(Vec<String>, Option<D2EdgeOp>)>,
        override_idx: Option<EdgeIndex>,
        sub_path: Vec<String>,
        value: AstValue,
        block: Option<AstBlock>,
    },
}

#[derive(Clone, Debug, Default)]
struct AstBlock {
    stmts: Vec<AstStmt>,
}

// ── Lexer / Recursive Descent Parser ──────────────────────────────────────────

struct Parser<'a> {
    src: &'a str,
    pos: usize,
    line: usize,
    block_depth: usize,
}

impl<'a> Parser<'a> {
    fn new(src: &'a str) -> Self {
        let mut p = Self {
            src,
            pos: 0,
            line: 1,
            block_depth: 0,
        };
        // Strip UTF-8 BOM if present.
        if p.src.starts_with('\u{feff}') {
            p.pos = '\u{feff}'.len_utf8();
        }
        p
    }

    fn rest(&self) -> &'a str {
        &self.src[self.pos..]
    }

    fn is_eof(&self) -> bool {
        self.pos >= self.src.len()
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn advance_char(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += ch.len_utf8();
        if ch == '\n' {
            self.line += 1;
        }
        Some(ch)
    }

    fn skip_horiz_ws(&mut self) {
        while let Some(ch) = self.peek() {
            if ch == ' ' || ch == '\t' || ch == '\r' {
                self.pos += ch.len_utf8();
            } else {
                break;
            }
        }
    }

    fn skip_line_comment(&mut self) {
        while let Some(ch) = self.peek() {
            if ch == '\n' {
                break;
            }
            self.pos += ch.len_utf8();
        }
    }

    fn skip_block_comment(&mut self) -> Result<()> {
        let start_line = self.line;
        self.pos += 3; // `"""`
        while !self.is_eof() {
            if self.rest().starts_with("\"\"\"") {
                self.pos += 3;
                return Ok(());
            }
            self.advance_char();
        }
        Err(Error::Diagram {
            language: "d2",
            line: Some(start_line),
            code: "syntax_error",
            message: "unterminated `\"\"\"` block comment".to_string(),
            suggestion: Some("close the block comment with `\"\"\"`".to_string()),
        })
    }

    /// Skips whitespace, newlines, semicolons, and comments between statements.
    fn skip_stmt_separators(&mut self) -> Result<()> {
        loop {
            while let Some(ch) = self.peek() {
                if ch.is_whitespace() || ch == ';' {
                    self.advance_char();
                } else {
                    break;
                }
            }
            if self.rest().starts_with("\"\"\"") {
                self.skip_block_comment()?;
                continue;
            }
            if self.peek() == Some('#') {
                self.skip_line_comment();
                continue;
            }
            break;
        }
        Ok(())
    }

    /// Skips horizontal whitespace and `\` line continuations within a statement.
    fn skip_inline_ws_and_continuations(&mut self) -> Result<()> {
        loop {
            self.skip_horiz_ws();
            if self.rest().starts_with("\"\"\"") {
                self.skip_block_comment()?;
                continue;
            }
            if self.rest().starts_with("\\\n") {
                self.pos += 2;
                self.line += 1;
                continue;
            }
            if self.rest().starts_with("\\\r\n") {
                self.pos += 3;
                self.line += 1;
                continue;
            }
            break;
        }
        Ok(())
    }

    fn err(&self, line: usize, code: &'static str, msg: impl Into<String>, hint: &str) -> Error {
        Error::Diagram {
            language: "d2",
            line: Some(line),
            code,
            message: msg.into(),
            suggestion: Some(hint.to_string()),
        }
    }

    fn parse_block(&mut self, open_line: Option<usize>) -> Result<AstBlock> {
        let mut stmts = Vec::new();
        loop {
            self.skip_stmt_separators()?;
            if self.is_eof() {
                if let Some(ol) = open_line {
                    return Err(self.err(
                        ol,
                        "syntax_error",
                        "unclosed `{` block",
                        "add a matching `}` to close the block",
                    ));
                }
                break;
            }
            if self.peek() == Some('}') {
                if open_line.is_some() {
                    self.advance_char();
                    break;
                }
                return Err(self.err(
                    self.line,
                    "syntax_error",
                    "unexpected `}` with no matching `{`",
                    "remove the extra `}` or add an opening `{`",
                ));
            }
            stmts.push(self.parse_stmt()?);
        }
        Ok(AstBlock { stmts })
    }

    fn parse_stmt(&mut self) -> Result<AstStmt> {
        let stmt_line = self.line;
        let rest = self.rest();

        // Strict rejection of file imports & globs/filters at statement start.
        if rest.starts_with("...@") {
            return Err(d2_tagged_err(
                stmt_line,
                super::super::error_codes::ErrorCode::UnsafeImport,
                super::super::error_codes::FeatureTag::D2UnsafeImport,
                "file imports (`...@file`) are disallowed in pure-Rust mode",
                "inline the referenced D2 declarations directly instead of importing external files",
            ));
        }
        if rest.starts_with("...") {
            return Err(d2_tagged_err(
                stmt_line,
                super::super::error_codes::ErrorCode::UnsupportedSyntax,
                super::super::error_codes::FeatureTag::D2UnsupportedSyntax,
                "D2 spread operator `...` is outside the supported subset",
                "declare properties explicitly or via `classes: { ... }`",
            ));
        }
        if rest.starts_with('@') {
            return Err(d2_tagged_err(
                stmt_line,
                super::super::error_codes::ErrorCode::UnsafeImport,
                super::super::error_codes::FeatureTag::D2UnsafeImport,
                "D2 `@import` / `@file` directives are disallowed in pure-Rust mode",
                "inline the diagram definitions directly instead of using `@import`",
            ));
        }
        if rest.starts_with('&') || rest.starts_with("!*") || rest.starts_with('*') {
            return Err(d2_tagged_err(
                stmt_line,
                super::super::error_codes::ErrorCode::UnsupportedSyntax,
                super::super::error_codes::FeatureTag::D2UnsupportedSyntax,
                "D2 glob and filter selectors (`*`, `&`) are outside the supported subset",
                "apply styles to specific nodes or via `classes: { ... }`",
            ));
        }

        // Parenthesized edge override: `(a -> b)[0]...`
        if self.peek() == Some('(') {
            return self.parse_edge_override_stmt();
        }

        // Normal key path or edge chain.
        let first_path = self.read_key_path(true, false)?;
        if first_path.is_empty() {
            let near = self.rest().chars().take(24).collect::<String>();
            return Err(self.err(
                stmt_line,
                "syntax_error",
                format!("unexpected syntax near `{}`", near.trim()),
                "start statements with a node, container, property, or edge declaration",
            ));
        }

        // Reject unsupported D2 top-level keywords (`vars`, `scenarios`, `layers`, `steps`)
        // when used as sub-keyed maps or blocks.
        let first_lower = first_path[0].to_ascii_lowercase();
        let is_forbidden_kw = matches!(
            first_lower.as_str(),
            "vars" | "scenarios" | "layers" | "steps"
        );

        self.skip_inline_ws_and_continuations()?;

        // Check for edge operator(s).
        if let Some(op) = self.try_read_edge_op()? {
            let mut chain = vec![(first_path, Some(op))];
            loop {
                self.skip_inline_ws_and_continuations()?;
                let next_path = self.read_key_path(true, false)?;
                if next_path.is_empty() {
                    return Err(self.err(
                        self.line,
                        "syntax_error",
                        "expected target node after edge operator",
                        "provide a target node identifier after `->`, `<-`, `<->`, or `--`",
                    ));
                }
                self.skip_inline_ws_and_continuations()?;
                if let Some(next_op) = self.try_read_edge_op()? {
                    chain.push((next_path, Some(next_op)));
                } else {
                    chain.push((next_path, None));
                    break;
                }
            }
            let (value, block) = self.read_optional_value_and_block(false)?;
            self.expect_stmt_end(stmt_line)?;
            return Ok(AstStmt::Edge {
                line: stmt_line,
                chain,
                override_idx: None,
                sub_path: Vec::new(),
                value,
                block,
            });
        }

        if is_forbidden_kw && first_path.len() > 1 {
            return Err(d2_tagged_err(
                stmt_line,
                super::super::error_codes::ErrorCode::UnsupportedSyntax,
                d2_forbidden_kw_tag(&first_lower),
                format!(
                    "D2 `{}` blocks and multi-board features are outside the supported subset",
                    first_path[0]
                ),
                forbidden_kw_suggestion(&first_lower),
            ));
        }

        let is_color_hint = first_path.last().is_some_and(|s| is_color_property_name(s));
        let (value, block) = self.read_optional_value_and_block(is_color_hint)?;
        if is_forbidden_kw && block.is_some() {
            return Err(d2_tagged_err(
                stmt_line,
                super::super::error_codes::ErrorCode::UnsupportedSyntax,
                d2_forbidden_kw_tag(&first_lower),
                format!(
                    "D2 `{}` blocks are outside the supported subset",
                    first_path[0]
                ),
                forbidden_kw_suggestion(&first_lower),
            ));
        }
        self.expect_stmt_end(stmt_line)?;

        Ok(AstStmt::Assign {
            line: stmt_line,
            path: first_path,
            value,
            block,
        })
    }

    fn parse_edge_override_stmt(&mut self) -> Result<AstStmt> {
        let stmt_line = self.line;
        self.advance_char(); // `(`
        self.skip_inline_ws_and_continuations()?;

        let first_path = self.read_key_path(false, true)?;
        if first_path.is_empty() {
            return Err(self.err(
                stmt_line,
                "syntax_error",
                "expected edge source inside `(...)`",
                "write edge overrides as `(a -> b)[0]: label`",
            ));
        }
        self.skip_inline_ws_and_continuations()?;
        let Some(first_op) = self.try_read_edge_op()? else {
            return Err(self.err(
                stmt_line,
                "syntax_error",
                "expected edge operator (`->`, `<-`, `<->`, `--`) inside `(...)`",
                "write edge overrides as `(a -> b)[0]: label`",
            ));
        };
        let mut chain = vec![(first_path, Some(first_op))];
        loop {
            self.skip_inline_ws_and_continuations()?;
            let next_path = self.read_key_path(false, true)?;
            if next_path.is_empty() {
                return Err(self.err(
                    self.line,
                    "syntax_error",
                    "expected target node inside edge override `(...)`",
                    "close the edge expression with `)[0]`",
                ));
            }
            self.skip_inline_ws_and_continuations()?;
            if let Some(op) = self.try_read_edge_op()? {
                chain.push((next_path, Some(op)));
            } else {
                chain.push((next_path, None));
                break;
            }
        }

        if self.peek() != Some(')') {
            return Err(self.err(
                stmt_line,
                "syntax_error",
                "unclosed `(` in edge override selector",
                "close the edge selector with `)[0]`",
            ));
        }
        self.advance_char(); // `)`
        self.skip_horiz_ws();

        if self.peek() != Some('[') {
            return Err(self.err(
                self.line,
                "syntax_error",
                "expected `[index]` or `[*]` after edge selector `(...)`",
                "use `(a -> b)[0]` or `(a -> b)[*]`",
            ));
        }
        self.advance_char(); // `[`
        self.skip_horiz_ws();
        let idx_start = self.pos;
        while let Some(ch) = self.peek() {
            if ch == ']' || ch == '\n' {
                break;
            }
            self.advance_char();
        }
        if self.peek() != Some(']') {
            return Err(self.err(
                stmt_line,
                "syntax_error",
                "unclosed `[` in edge override index",
                "close the edge index with `]` (e.g. `(a -> b)[0]`)",
            ));
        }
        let idx_str = self.src[idx_start..self.pos].trim();
        self.advance_char(); // `]`

        let override_idx = if idx_str == "*" {
            EdgeIndex::Wildcard
        } else if let Ok(i) = idx_str.parse::<usize>() {
            EdgeIndex::Exact(i)
        } else {
            return Err(self.err(
                stmt_line,
                "syntax_error",
                format!("invalid edge index `[{idx_str}]`"),
                "use a non-negative integer like `[0]` or wildcard `[*]`",
            ));
        };

        self.skip_horiz_ws();
        let mut sub_path = Vec::new();
        if self.peek() == Some('.') {
            self.advance_char();
            sub_path = self.read_key_path(true, false)?;
            if sub_path.is_empty() {
                return Err(self.err(
                    self.line,
                    "syntax_error",
                    "expected property name after `.` in edge override",
                    "for example `(a -> b)[0].style.stroke: red`",
                ));
            }
        }

        let is_color_hint = sub_path.last().is_some_and(|s| is_color_property_name(s));
        let (value, block) = self.read_optional_value_and_block(is_color_hint)?;
        self.expect_stmt_end(stmt_line)?;

        Ok(AstStmt::Edge {
            line: stmt_line,
            chain,
            override_idx: Some(override_idx),
            sub_path,
            value,
            block,
        })
    }

    fn read_optional_value_and_block(
        &mut self,
        is_color_hint: bool,
    ) -> Result<(AstValue, Option<AstBlock>)> {
        self.skip_inline_ws_and_continuations()?;
        let mut value = AstValue::Empty;
        if self.peek() == Some(':') {
            self.advance_char();
            value = self.read_value(is_color_hint)?;
        }
        self.skip_inline_ws_and_continuations()?;
        let block = if self.peek() == Some('{') {
            let open_line = self.line;
            self.advance_char();
            self.block_depth += 1;
            let res = (|| {
                limits::check_nesting_diagram("d2", Some(open_line), self.block_depth, "D2 block")?;
                self.parse_block(Some(open_line))
            })();
            self.block_depth = self.block_depth.saturating_sub(1);
            Some(res?)
        } else {
            None
        };
        Ok((value, block))
    }

    fn expect_stmt_end(&mut self, stmt_line: usize) -> Result<()> {
        self.skip_horiz_ws();
        if self.is_eof() {
            return Ok(());
        }
        if self.rest().starts_with("\"\"\"") {
            self.skip_block_comment()?;
            self.skip_horiz_ws();
        }
        match self.peek() {
            None | Some('\n') | Some('\r') | Some(';') | Some('}') => Ok(()),
            Some('#') => {
                self.skip_line_comment();
                Ok(())
            }
            Some(ch) => Err(self.err(
                stmt_line,
                "syntax_error",
                format!("unexpected trailing token starting at `{ch}`"),
                "separate multiple statements with `;` or a newline",
            )),
        }
    }

    fn try_read_edge_op(&mut self) -> Result<Option<D2EdgeOp>> {
        let r = self.rest();
        // Reject invalid Mermaid/DOT/other arrows explicitly.
        if r.starts_with("-->")
            || r.starts_with("<--")
            || r.starts_with("---")
            || r.starts_with("==>")
        {
            let bad = &r[..3];
            return Err(self.err(
                self.line,
                "syntax_error",
                format!("invalid D2 edge operator `{bad}`"),
                "use D2 edge operators `->`, `<-`, `<->`, or `--`",
            ));
        }
        if r.starts_with("<->") {
            self.pos += 3;
            Ok(Some(D2EdgeOp::Bidirectional))
        } else if r.starts_with("->") {
            self.pos += 2;
            Ok(Some(D2EdgeOp::Forward))
        } else if r.starts_with("<-") {
            self.pos += 2;
            Ok(Some(D2EdgeOp::Backward))
        } else if r.starts_with("--") {
            self.pos += 2;
            Ok(Some(D2EdgeOp::Undirected))
        } else {
            Ok(None)
        }
    }

    fn starts_edge_op(&self) -> bool {
        let r = self.rest();
        r.starts_with("<->")
            || r.starts_with("->")
            || r.starts_with("<-")
            || r.starts_with("--")
            || r.starts_with("==>")
    }

    fn read_key_path(&mut self, allow_parens: bool, in_paren_edge: bool) -> Result<Vec<String>> {
        let mut segs = Vec::new();
        loop {
            self.skip_horiz_ws();
            let seg = self.read_key_segment(allow_parens, in_paren_edge)?;
            if seg.is_empty() {
                if !segs.is_empty() {
                    return Err(self.err(
                        self.line,
                        "syntax_error",
                        "trailing `.` in key path",
                        "remove the trailing `.` or provide the child key name",
                    ));
                }
                break;
            }
            if seg == "*" || seg == "**" {
                return Err(d2_tagged_err(
                    self.line,
                    super::super::error_codes::ErrorCode::UnsupportedSyntax,
                    super::super::error_codes::FeatureTag::D2UnsupportedSyntax,
                    "D2 glob selectors (`*`, `**`) are outside the supported subset",
                    "apply styles to specific nodes or via `classes: { ... }`",
                ));
            }
            segs.push(seg);
            self.skip_horiz_ws();
            if self.peek() == Some('.') {
                if self.rest().starts_with("...") {
                    return Err(d2_tagged_err(
                        self.line,
                        super::super::error_codes::ErrorCode::UnsupportedSyntax,
                        super::super::error_codes::FeatureTag::D2UnsupportedSyntax,
                        "unexpected `...` spread in key path",
                        "remove `...` or inline properties directly",
                    ));
                }
                self.advance_char();
            } else {
                break;
            }
        }
        Ok(segs)
    }

    fn read_key_segment(&mut self, allow_parens: bool, in_paren_edge: bool) -> Result<String> {
        self.skip_horiz_ws();
        match self.peek() {
            Some('"') => self.read_double_quoted(true),
            Some('\'') => self.read_single_quoted(),
            _ => {
                let mut out = String::new();
                while let Some(ch) = self.peek() {
                    if ch == '\\' {
                        let rest = self.rest();
                        if rest.starts_with("\\\n") || rest.starts_with("\\\r\n") {
                            break;
                        }
                        self.advance_char();
                        if let Some(esc) = self.advance_char() {
                            out.push(esc);
                        }
                        continue;
                    }
                    if ch == '$' && self.rest().starts_with("${") {
                        return Err(d2_tagged_err(
                            self.line,
                            super::super::error_codes::ErrorCode::UnsupportedSyntax,
                            super::super::error_codes::FeatureTag::D2Vars,
                            "D2 variable substitution `${...}` is outside the supported subset",
                            "inline the literal value instead of `${...}`",
                        ));
                    }
                    if ch == '.'
                        || ch == ':'
                        || ch == '{'
                        || ch == '}'
                        || ch == ';'
                        || ch == '#'
                        || ch == '\n'
                        || ch == '\r'
                    {
                        break;
                    }
                    if self.rest().starts_with("\"\"\"") {
                        break;
                    }
                    if self.starts_edge_op() {
                        break;
                    }
                    if in_paren_edge && (ch == ')' || ch == '[') {
                        break;
                    }
                    if ch == '(' && allow_parens && !out.trim().is_empty() {
                        out.push_str(&self.read_balanced_parens()?);
                        continue;
                    }
                    out.push(ch);
                    self.advance_char();
                }
                Ok(out.trim().to_string())
            }
        }
    }

    fn read_balanced_parens(&mut self) -> Result<String> {
        let start_line = self.line;
        let mut out = String::new();
        let mut depth = 0usize;
        let mut in_quote: Option<char> = None;
        let mut escaped = false;
        while let Some(ch) = self.advance_char() {
            out.push(ch);
            if let Some(q) = in_quote {
                if escaped {
                    escaped = false;
                } else if ch == '\\' && q == '"' {
                    escaped = true;
                } else if ch == q {
                    in_quote = None;
                }
                continue;
            }
            match ch {
                '"' | '\'' => in_quote = Some(ch),
                '(' => {
                    depth += 1;
                    limits::check_nesting_diagram(
                        "d2",
                        Some(self.line),
                        depth,
                        "D2 key signature",
                    )?;
                }
                ')' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return Ok(out);
                    }
                }
                '\n' => {
                    return Err(self.err(
                        start_line,
                        "syntax_error",
                        "unclosed `(` in key signature",
                        "close the parameter list with `)` on the same line",
                    ));
                }
                _ => {}
            }
        }
        Err(self.err(
            start_line,
            "syntax_error",
            "unclosed `(` in key signature",
            "close the parameter list with `)`",
        ))
    }

    fn read_double_quoted(&mut self, reject_subst: bool) -> Result<String> {
        let start_line = self.line;
        self.advance_char(); // opening `"`
        let mut out = String::new();
        while let Some(ch) = self.advance_char() {
            if ch == '\\' {
                match self.advance_char() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some('r') => out.push('\r'),
                    Some('\\') => out.push('\\'),
                    Some('"') => out.push('"'),
                    Some('$') => out.push('$'),
                    Some('#') => out.push('#'),
                    Some('\n') => {}
                    Some(other) => {
                        out.push('\\');
                        out.push(other);
                    }
                    None => break,
                }
                continue;
            }
            if ch == '"' {
                return Ok(out);
            }
            if reject_subst && ch == '$' && self.peek() == Some('{') {
                return Err(d2_tagged_err(
                    self.line,
                    super::super::error_codes::ErrorCode::UnsupportedSyntax,
                    super::super::error_codes::FeatureTag::D2Vars,
                    "D2 variable substitution `${...}` is outside the supported subset",
                    "inline the literal text instead of `${...}`",
                ));
            }
            out.push(ch);
        }
        Err(self.err(
            start_line,
            "syntax_error",
            "unterminated double-quoted string",
            "close the string with `\"`",
        ))
    }

    fn read_single_quoted(&mut self) -> Result<String> {
        let start_line = self.line;
        self.advance_char(); // opening `'`
        let mut out = String::new();
        while let Some(ch) = self.advance_char() {
            if ch == '\'' {
                // D2 single-quote escaping: `''` -> `'`
                if self.peek() == Some('\'') {
                    self.advance_char();
                    out.push('\'');
                    continue;
                }
                return Ok(out);
            }
            out.push(ch);
        }
        Err(self.err(
            start_line,
            "syntax_error",
            "unterminated single-quoted string",
            "close the string with `'`",
        ))
    }

    fn read_value(&mut self, is_color_hint: bool) -> Result<AstValue> {
        self.skip_inline_ws_and_continuations()?;
        if self.is_eof() {
            return Ok(AstValue::Empty);
        }
        match self.peek() {
            None | Some('\n') | Some('\r') | Some(';') | Some('{') | Some('}') => {
                return Ok(AstValue::Empty);
            }
            Some('@') => {
                return Err(d2_tagged_err(
                    self.line,
                    super::super::error_codes::ErrorCode::UnsafeImport,
                    super::super::error_codes::FeatureTag::D2UnsafeImport,
                    "external `@file` references are disallowed in pure-Rust mode",
                    "inline the referenced content directly instead of using `@file`",
                ));
            }
            Some('|') => return self.read_pipe_block_string(),
            Some('"') => {
                if self.rest().starts_with("\"\"\"") {
                    return Ok(AstValue::Empty);
                }
                let s = self.read_double_quoted(true)?;
                return Ok(AstValue::Scalar(s));
            }
            Some('\'') => {
                let s = self.read_single_quoted()?;
                return Ok(AstValue::Scalar(s));
            }
            Some('[') => return self.read_array(),
            _ => {}
        }

        // Unquoted scalar value up to `{`, `}`, `;`, `\n`, `"""`, or `#` comment.
        let mut out = String::new();
        while let Some(ch) = self.peek() {
            if ch == '\\' {
                let r = self.rest();
                if r.starts_with("\\\n") {
                    self.pos += 2;
                    self.line += 1;
                    out.push(' ');
                    continue;
                }
                if r.starts_with("\\\r\n") {
                    self.pos += 3;
                    self.line += 1;
                    out.push(' ');
                    continue;
                }
                self.advance_char();
                if let Some(esc) = self.advance_char() {
                    if esc == 'n' {
                        out.push('\n');
                    } else {
                        out.push(esc);
                    }
                }
                continue;
            }
            if ch == '$' && self.rest().starts_with("${") {
                return Err(d2_tagged_err(
                    self.line,
                    super::super::error_codes::ErrorCode::UnsupportedSyntax,
                    super::super::error_codes::FeatureTag::D2Vars,
                    "D2 variable substitution `${...}` is outside the supported subset",
                    "inline the literal value instead of `${...}`",
                ));
            }
            if ch == '\n' || ch == '\r' || ch == ';' || ch == '{' || ch == '}' {
                break;
            }
            if self.rest().starts_with("\"\"\"") {
                break;
            }
            if ch == '#' {
                // Allow unquoted `#RGB` / `#RRGGBB` / `#RRGGBBAA` at start of color properties.
                if is_color_hint
                    && out.trim().is_empty()
                    && let Some(hex_len) = unquoted_hex_len(self.rest())
                {
                    for _ in 0..hex_len {
                        if let Some(hc) = self.advance_char() {
                            out.push(hc);
                        }
                    }
                    continue;
                }
                break;
            }
            out.push(ch);
            self.advance_char();
        }
        let trimmed = out.trim().to_string();
        if trimmed.is_empty() {
            Ok(AstValue::Empty)
        } else {
            Ok(AstValue::Scalar(trimmed))
        }
    }

    fn read_array(&mut self) -> Result<AstValue> {
        let start_line = self.line;
        self.advance_char(); // `[`
        let mut items = Vec::new();
        let mut cur = String::new();
        loop {
            while let Some(ch) = self.peek() {
                if ch == ' ' || ch == '\t' || ch == '\r' || ch == '\n' {
                    self.advance_char();
                } else {
                    break;
                }
            }
            if self.peek() == Some('#') {
                self.skip_line_comment();
                continue;
            }
            if self.rest().starts_with("\"\"\"") {
                self.skip_block_comment()?;
                continue;
            }
            match self.peek() {
                None => {
                    return Err(self.err(
                        start_line,
                        "syntax_error",
                        "unclosed `[` array literal",
                        "close the array with `]` (e.g. `[primary_key; unique]`)",
                    ));
                }
                Some(']') => {
                    self.advance_char();
                    let t = cur.trim();
                    if !t.is_empty() {
                        items.push(t.to_string());
                    }
                    return Ok(AstValue::Array(items));
                }
                Some(';') | Some(',') => {
                    self.advance_char();
                    let t = cur.trim();
                    if !t.is_empty() {
                        items.push(t.to_string());
                    }
                    cur.clear();
                }
                Some('"') => {
                    let s = self.read_double_quoted(true)?;
                    if !cur.trim().is_empty() {
                        cur.push(' ');
                    }
                    cur.push_str(&s);
                }
                Some('\'') => {
                    let s = self.read_single_quoted()?;
                    if !cur.trim().is_empty() {
                        cur.push(' ');
                    }
                    cur.push_str(&s);
                }
                Some(ch) => {
                    if ch == '$' && self.rest().starts_with("${") {
                        return Err(d2_tagged_err(
                            self.line,
                            super::super::error_codes::ErrorCode::UnsupportedSyntax,
                            super::super::error_codes::FeatureTag::D2Vars,
                            "D2 variable substitution `${...}` is outside the supported subset",
                            "inline the literal value instead of `${...}`",
                        ));
                    }
                    cur.push(ch);
                    self.advance_char();
                }
            }
        }
    }

    fn read_pipe_block_string(&mut self) -> Result<AstValue> {
        let start_line = self.line;
        let mut pipe_count = 0usize;
        while self.peek() == Some('|') {
            self.advance_char();
            pipe_count += 1;
        }
        let mut backtick_count = 0usize;
        while self.peek() == Some('`') {
            self.advance_char();
            backtick_count += 1;
        }
        // Optional language tag (e.g., `md`, `go`, `rust`, `sql`).
        let mut tag = String::new();
        while let Some(ch) = self.peek() {
            if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' || ch == '+' {
                tag.push(ch);
                self.advance_char();
            } else {
                break;
            }
        }
        let tag_opt = (!tag.is_empty()).then(|| tag.to_ascii_lowercase());
        self.skip_horiz_ws();

        let closing_delim = if backtick_count > 0 {
            format!("{}{}", "`".repeat(backtick_count), "|".repeat(pipe_count))
        } else {
            "|".repeat(pipe_count)
        };

        // Optional immediate newline after `|md`.
        let multiline = if self.peek() == Some('\n') {
            self.advance_char();
            true
        } else if self.rest().starts_with("\r\n") {
            self.pos += 2;
            self.line += 1;
            true
        } else {
            false
        };

        let mut raw_body = String::new();
        let mut closed = false;
        while !self.is_eof() {
            if self.rest().starts_with(&closing_delim) {
                for _ in 0..closing_delim.len() {
                    self.advance_char();
                }
                closed = true;
                break;
            }
            if let Some(ch) = self.advance_char() {
                raw_body.push(ch);
            }
        }
        if !closed {
            return Err(self.err(
                start_line,
                "syntax_error",
                "unterminated `|...|` block string",
                &format!("close the block string with `{closing_delim}`"),
            ));
        }

        let text = if multiline {
            dedent_block_string(&raw_body)
        } else {
            raw_body.trim().to_string()
        };

        Ok(AstValue::BlockString { tag: tag_opt, text })
    }
}

fn dedent_block_string(raw: &str) -> String {
    let mut lines: Vec<&str> = raw.split('\n').map(|l| l.trim_end_matches('\r')).collect();
    while lines.first().is_some_and(|l| l.trim().is_empty()) {
        lines.remove(0);
    }
    while lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines.pop();
    }
    if lines.is_empty() {
        return String::new();
    }
    let min_indent = lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.chars().take_while(|c| *c == ' ' || *c == '\t').count())
        .min()
        .unwrap_or(0);
    lines
        .into_iter()
        .map(|l| {
            if l.trim().is_empty() {
                ""
            } else {
                let byte_skip = l
                    .char_indices()
                    .nth(min_indent)
                    .map(|(idx, _)| idx)
                    .unwrap_or(l.len());
                &l[byte_skip..]
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn unquoted_hex_len(rest: &str) -> Option<usize> {
    let hex = rest.strip_prefix('#')?;
    let n = hex.bytes().take_while(|b| b.is_ascii_hexdigit()).count();
    if !matches!(n, 3 | 4 | 6 | 8) {
        return None;
    }
    let after = rest.as_bytes().get(1 + n).copied();
    let valid_end = matches!(
        after,
        None | Some(b' ' | b'\t' | b'\r' | b'\n' | b';' | b'}' | b'{')
    );
    valid_end.then_some(1 + n)
}

fn is_color_property_name(seg: &str) -> bool {
    matches!(
        seg.trim().to_ascii_lowercase().as_str(),
        "fill" | "stroke" | "font-color" | "color"
    )
}

fn forbidden_kw_suggestion(kw: &str) -> &'static str {
    match kw {
        "vars" => "inline concrete values directly instead of using `vars`",
        "scenarios" | "layers" | "steps" => {
            "render each scenario, layer, or step as its own standalone D2 diagram"
        }
        _ => "use supported single-board D2 declarations",
    }
}

// ── Hierarchical AST Construction ─────────────────────────────────────────────

#[derive(Clone, Debug, Default)]
struct AstEntity {
    line: usize,
    value: Option<AstValue>,
    had_block: bool,
    children: Vec<(String, AstEntity)>,
    child_index: HashMap<String, usize>,
}

impl AstEntity {
    fn get_or_insert_child(&mut self, key: &str, line: usize) -> &mut AstEntity {
        if let Some(&idx) = self.child_index.get(key) {
            return &mut self.children[idx].1;
        }
        let idx = self.children.len();
        self.child_index.insert(key.to_string(), idx);
        self.children.push((
            key.to_string(),
            AstEntity {
                line,
                value: None,
                had_block: false,
                children: Vec::new(),
                child_index: HashMap::new(),
            },
        ));
        &mut self.children[idx].1
    }

    fn get_child(&self, key: &str) -> Option<&AstEntity> {
        self.child_index.get(key).map(|&idx| &self.children[idx].1)
    }

    fn apply_assign(
        &mut self,
        path: &[String],
        value: AstValue,
        block: Option<AstBlock>,
        line: usize,
        scope: &[String],
        edges: &mut Vec<ScopedEdgeStmt>,
    ) -> Result<()> {
        // Resolve `_` parent traversal if path starts with `_` at a child level.
        if path.is_empty() {
            return Ok(());
        }
        let mut cur = self;
        let mut cur_scope = scope.to_vec();
        for seg in &path[..path.len() - 1] {
            cur_scope.push(seg.clone());
            cur = cur.get_or_insert_child(seg, line);
        }
        let leaf_key = &path[path.len() - 1];
        cur_scope.push(leaf_key.clone());
        let target = cur.get_or_insert_child(leaf_key, line);
        if target.line == 0 {
            target.line = line;
        }
        if !value.is_empty() {
            target.value = Some(value);
        }
        if let Some(blk) = block {
            target.had_block = true;
            for stmt in blk.stmts {
                target.apply_stmt(stmt, &cur_scope, edges)?;
            }
        }
        Ok(())
    }

    fn apply_stmt(
        &mut self,
        stmt: AstStmt,
        scope: &[String],
        edges: &mut Vec<ScopedEdgeStmt>,
    ) -> Result<()> {
        match stmt {
            AstStmt::Assign {
                line,
                path,
                value,
                block,
            } => {
                // Handle `_` parent jumps if target starts with `_` inside a nested block.
                if path.first().is_some_and(|s| s == "_") {
                    edges.push(ScopedEdgeStmt::RootReassigned {
                        scope: scope.to_vec(),
                        line,
                        path,
                        value,
                        block,
                    });
                    return Ok(());
                }
                self.apply_assign(&path, value, block, line, scope, edges)
            }
            AstStmt::Edge {
                line,
                chain,
                override_idx,
                sub_path,
                value,
                block,
            } => {
                edges.push(ScopedEdgeStmt::Edge {
                    scope: scope.to_vec(),
                    line,
                    chain,
                    override_idx,
                    sub_path,
                    value,
                    block,
                });
                Ok(())
            }
        }
    }
}

enum ScopedEdgeStmt {
    Edge {
        scope: Vec<String>,
        line: usize,
        chain: Vec<(Vec<String>, Option<D2EdgeOp>)>,
        override_idx: Option<EdgeIndex>,
        sub_path: Vec<String>,
        value: AstValue,
        block: Option<AstBlock>,
    },
    RootReassigned {
        scope: Vec<String>,
        line: usize,
        path: Vec<String>,
        value: AstValue,
        block: Option<AstBlock>,
    },
}

// ── Lowering Helpers ──────────────────────────────────────────────────────────

fn parse_direction(raw: &str, line: usize) -> Result<LayoutDirection> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "down" => Ok(LayoutDirection::TopBottom),
        "up" => Ok(LayoutDirection::BottomTop),
        "right" => Ok(LayoutDirection::LeftRight),
        "left" => Ok(LayoutDirection::RightLeft),
        other => Err(Error::Diagram {
            language: "d2",
            line: Some(line),
            code: "invalid_direction",
            message: format!("unsupported D2 direction `{other}`"),
            suggestion: Some("use `direction: right`, `left`, `down`, or `up`".to_string()),
        }),
    }
}

fn parse_color_strict(raw: &str, line: usize, key: &str) -> Result<Color> {
    if let Some(c) = parse_css_color(raw).or_else(|| parse_hsl_color(raw)) {
        return Ok(c);
    }
    Err(d2_tagged_err(
        line,
        super::super::error_codes::ErrorCode::InvalidStyle,
        super::super::error_codes::FeatureTag::D2UnsupportedStyle,
        format!("invalid color `{raw}` for `style.{key}`"),
        "use a hex color like `\"#3b82f6\"`, `rgb(...)`, or a CSS color name",
    ))
}

fn parse_hsl_color(raw: &str) -> Option<Color> {
    let trimmed = raw.trim().to_ascii_lowercase();
    let (with_alpha, body) = if let Some(b) = trimmed.strip_prefix("hsla(") {
        (true, b.strip_suffix(')')?)
    } else {
        let b = trimmed.strip_prefix("hsl(")?;
        (false, b.strip_suffix(')')?)
    };
    let parts: Vec<&str> = body.split(',').map(str::trim).collect();
    if parts.len() != if with_alpha { 4 } else { 3 } {
        return None;
    }
    let h = parts[0].trim_end_matches("deg").parse::<f32>().ok()?;
    let s = parts[1].strip_suffix('%')?.trim().parse::<f32>().ok()? / 100.0;
    let l = parts[2].strip_suffix('%')?.trim().parse::<f32>().ok()? / 100.0;
    if !h.is_finite() || !(0.0..=1.0).contains(&s) || !(0.0..=1.0).contains(&l) {
        return None;
    }
    let a = if with_alpha {
        let av = parts[3].parse::<f32>().ok()?;
        if !(0.0..=1.0).contains(&av) {
            return None;
        }
        (av * 255.0).round() as u8
    } else {
        255
    };
    let h_norm = ((h % 360.0) + 360.0) % 360.0 / 60.0;
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - (h_norm % 2.0 - 1.0).abs());
    let m = l - c * 0.5;
    let (r1, g1, b1) = if h_norm < 1.0 {
        (c, x, 0.0)
    } else if h_norm < 2.0 {
        (x, c, 0.0)
    } else if h_norm < 3.0 {
        (0.0, c, x)
    } else if h_norm < 4.0 {
        (0.0, x, c)
    } else if h_norm < 5.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    Some(Color {
        r: ((r1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        g: ((g1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        b: ((b1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        a,
    })
}

fn parse_bool_strict(raw: &str, line: usize, key: &str) -> Result<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" => Ok(true),
        "false" | "0" | "no" => Ok(false),
        other => Err(d2_tagged_err(
            line,
            super::super::error_codes::ErrorCode::InvalidStyle,
            super::super::error_codes::FeatureTag::D2UnsupportedStyle,
            format!("expected boolean (`true` or `false`) for `{key}`, got `{other}`"),
            format!("set `{key}: true` or `{key}: false`"),
        )),
    }
}

fn parse_f32_strict(raw: &str, line: usize, key: &str, min: f32, max: f32) -> Result<f32> {
    let trimmed = raw.trim().trim_end_matches("px");
    match trimmed.parse::<f32>() {
        Ok(v) if v.is_finite() && (min..=max).contains(&v) => Ok(v),
        _ => Err(d2_tagged_err(
            line,
            super::super::error_codes::ErrorCode::InvalidStyle,
            super::super::error_codes::FeatureTag::D2UnsupportedStyle,
            format!("invalid numeric value `{raw}` for `{key}` (expected {min}..={max})"),
            format!("set `{key}` to a number between {min} and {max}"),
        )),
    }
}

fn parse_style_entity(entity: &AstEntity, style: &mut D2Style) -> Result<()> {
    for (k, child) in &entity.children {
        let key = k.to_ascii_lowercase();
        let val = child
            .value
            .as_ref()
            .and_then(AstValue::as_text)
            .unwrap_or_default();
        let line = child.line;
        match key.as_str() {
            "fill" => {
                style.fill = Some(parse_color_strict(&val, line, "fill")?);
            }
            "stroke" => {
                style.stroke = Some(parse_color_strict(&val, line, "stroke")?);
            }
            "font-color" | "color" => {
                style.font_color = Some(parse_color_strict(&val, line, "font-color")?);
            }
            "stroke-width" => {
                style.stroke_width = Some(parse_f32_strict(
                    &val,
                    line,
                    "style.stroke-width",
                    0.0,
                    24.0,
                )?);
            }
            "stroke-dash" => {
                if let Ok(n) = val.trim().parse::<f32>() {
                    if !n.is_finite() || n < 0.0 {
                        return Err(d2_tagged_err(
                            line,
                            super::super::error_codes::ErrorCode::InvalidStyle,
                            super::super::error_codes::FeatureTag::D2UnsupportedStyle,
                            format!("invalid `style.stroke-dash` value `{val}`"),
                            "set `style.stroke-dash` to a non-negative number (e.g. `3`)",
                        ));
                    }
                    style.stroke_dash = Some(n);
                    style.stroke_dash_str = None;
                } else {
                    let parts: Vec<&str> = val
                        .split(|c: char| c.is_whitespace() || c == ',')
                        .filter(|s| !s.is_empty())
                        .collect();
                    if parts.is_empty()
                        || !parts
                            .iter()
                            .all(|p| p.parse::<f32>().is_ok_and(|x| x >= 0.0))
                    {
                        return Err(d2_tagged_err(
                            line,
                            super::super::error_codes::ErrorCode::InvalidStyle,
                            super::super::error_codes::FeatureTag::D2UnsupportedStyle,
                            format!("invalid `style.stroke-dash` value `{val}`"),
                            "set `style.stroke-dash` to a number like `3` or `5`",
                        ));
                    }
                    style.stroke_dash_str = Some(parts.join(","));
                }
            }
            "border-radius" => {
                style.border_radius = Some(parse_f32_strict(
                    &val,
                    line,
                    "style.border-radius",
                    0.0,
                    100.0,
                )?);
            }
            "opacity" => {
                style.opacity = Some(parse_f32_strict(&val, line, "style.opacity", 0.0, 1.0)?);
            }
            "font-size" => {
                style.font_size =
                    Some(parse_f32_strict(&val, line, "style.font-size", 6.0, 128.0)?);
            }
            "bold" => {
                style.bold = Some(parse_bool_strict(&val, line, "style.bold")?);
            }
            "italic" => {
                style.italic = Some(parse_bool_strict(&val, line, "style.italic")?);
            }
            "underline" => {
                style.underline = Some(parse_bool_strict(&val, line, "style.underline")?);
            }
            "shadow" => {
                style.shadow = parse_bool_strict(&val, line, "style.shadow")?;
            }
            "multiple" => {
                style.multiple = parse_bool_strict(&val, line, "style.multiple")?;
            }
            "3d" => {
                style.three_d = parse_bool_strict(&val, line, "style.3d")?;
            }
            "double-border" => {
                style.double_border = parse_bool_strict(&val, line, "style.double-border")?;
            }
            "animated" => {
                style.animated = parse_bool_strict(&val, line, "style.animated")?;
            }
            "font" => {
                if val.trim().eq_ignore_ascii_case("mono") {
                    style.mono_font = true;
                }
            }
            "text-transform" => {
                style.text_transform = match val.trim().to_ascii_lowercase().as_str() {
                    "uppercase" => Some(TextTransform::Uppercase),
                    "lowercase" => Some(TextTransform::Lowercase),
                    "capitalize" => Some(TextTransform::Capitalize),
                    "none" => None,
                    other => {
                        return Err(d2_tagged_err(
                            line,
                            super::super::error_codes::ErrorCode::InvalidStyle,
                            super::super::error_codes::FeatureTag::D2UnsupportedStyle,
                            format!("unsupported `style.text-transform` value `{other}`"),
                            "use `uppercase`, `lowercase`, `capitalize`, or `none`",
                        ));
                    }
                };
            }
            "fill-pattern" => {
                // Validated cleanly against known D2 patterns; rendered cleanly as solid/tinted fill.
                let pat = val.trim().to_ascii_lowercase();
                if !matches!(pat.as_str(), "dots" | "lines" | "grain" | "none") {
                    return Err(d2_tagged_err(
                        line,
                        super::super::error_codes::ErrorCode::InvalidStyle,
                        super::super::error_codes::FeatureTag::D2UnsupportedStyle,
                        format!("unsupported `style.fill-pattern` value `{val}`"),
                        "use `dots`, `lines`, `grain`, or `none`",
                    ));
                }
            }
            other => {
                return Err(d2_tagged_err(
                    line,
                    super::super::error_codes::ErrorCode::InvalidStyle,
                    super::super::error_codes::FeatureTag::D2UnsupportedStyle,
                    format!("unsupported D2 style property `style.{other}`"),
                    "supported style keys: fill, stroke, stroke-width, stroke-dash, \
                     border-radius, opacity, font-size, font-color, bold, italic, \
                     shadow, multiple, 3d",
                ));
            }
        }
    }
    Ok(())
}

fn parse_arrowhead_entity(entity: &AstEntity, ah: &mut D2Arrowhead) -> Result<()> {
    if let Some(ref val) = entity.value
        && let Some(t) = val.as_text()
        && !t.is_empty()
    {
        ah.label = Some(t);
    }
    for (k, child) in &entity.children {
        match k.to_ascii_lowercase().as_str() {
            "shape" => {
                if let Some(t) = child.value.as_ref().and_then(AstValue::as_text) {
                    ah.shape = Some(D2ArrowShape::parse(&t, child.line)?);
                }
            }
            "label" => {
                if let Some(t) = child.value.as_ref().and_then(AstValue::as_text) {
                    ah.label = Some(t);
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn is_reserved_attr_key(key_lower: &str) -> bool {
    matches!(
        key_lower,
        "label"
            | "shape"
            | "style"
            | "class"
            | "direction"
            | "near"
            | "tooltip"
            | "link"
            | "icon"
            | "width"
            | "height"
            | "grid-rows"
            | "grid-columns"
            | "grid-gap"
            | "constraint"
            | "source-arrowhead"
            | "target-arrowhead"
    )
}

fn looks_like_sql_column_override(key_lower: &str, child: &AstEntity) -> bool {
    if key_lower == "shape" {
        return false;
    }
    if key_lower == "style" {
        // `style: { ... }` or `style.fill` is table style; `style: jsonb` is a column.
        return child.children.is_empty()
            && child.value.as_ref().and_then(AstValue::as_text).is_some();
    }
    if child.get_child("constraint").is_some() {
        return true;
    }
    if matches!(key_lower, "width" | "height") {
        let is_num = child
            .value
            .as_ref()
            .and_then(AstValue::as_text)
            .is_some_and(|t| t.trim().trim_end_matches("px").parse::<f32>().is_ok());
        return !is_num;
    }
    if matches!(
        key_lower,
        "label" | "icon" | "link" | "class" | "tooltip" | "direction" | "near"
    ) {
        let val = child
            .value
            .as_ref()
            .and_then(AstValue::as_text)
            .unwrap_or_default();
        let lower_v = val.trim().to_ascii_lowercase();
        let looks_sql_type = matches!(
            lower_v.split('(').next().unwrap_or(""),
            "int"
                | "integer"
                | "bigint"
                | "smallint"
                | "varchar"
                | "text"
                | "char"
                | "bool"
                | "boolean"
                | "timestamp"
                | "timestamptz"
                | "date"
                | "json"
                | "jsonb"
                | "uuid"
                | "float"
                | "double"
                | "decimal"
                | "numeric"
                | "blob"
                | "bytea"
        );
        return looks_sql_type;
    }
    true
}

fn parse_class_def(entity: &AstEntity) -> Result<ClassDef> {
    let mut def = ClassDef::default();
    if let Some(ref val) = entity.value
        && let Some(t) = val.as_text()
    {
        def.label = Some(t);
    }
    for (k, child) in &entity.children {
        let kl = k.to_ascii_lowercase();
        match kl.as_str() {
            "label" => {
                if let Some(t) = child.value.as_ref().and_then(AstValue::as_text) {
                    def.label = Some(t);
                }
            }
            "shape" => {
                if let Some(t) = child.value.as_ref().and_then(AstValue::as_text) {
                    def.shape = Some(D2Shape::parse(&t, child.line)?);
                }
            }
            "style" => parse_style_entity(child, &mut def.style)?,
            "link" => {
                def.link = child.value.as_ref().and_then(AstValue::as_text);
            }
            "tooltip" => {
                def.tooltip = child.value.as_ref().and_then(AstValue::as_text);
            }
            "near" => {
                def.near = child.value.as_ref().and_then(AstValue::as_text);
            }
            "width" => {
                if let Some(t) = child.value.as_ref().and_then(AstValue::as_text) {
                    def.width = Some(parse_f32_strict(&t, child.line, "width", 10.0, 4096.0)?);
                }
            }
            "height" => {
                if let Some(t) = child.value.as_ref().and_then(AstValue::as_text) {
                    def.height = Some(parse_f32_strict(&t, child.line, "height", 10.0, 4096.0)?);
                }
            }
            "source-arrowhead" => parse_arrowhead_entity(child, &mut def.source_arrowhead)?,
            "target-arrowhead" => parse_arrowhead_entity(child, &mut def.target_arrowhead)?,
            _ => {}
        }
    }
    Ok(def)
}

fn parse_class_member(
    raw_key: &str,
    child: &AstEntity,
    force_method: Option<bool>,
) -> D2ClassMember {
    let trimmed = raw_key.trim();
    let (visibility, rest) = if let Some(first) = trimmed.chars().next()
        && matches!(first, '+' | '-' | '#' | '~')
    {
        (Some(first), trimmed[first.len_utf8()..].trim())
    } else {
        (None, trimmed)
    };
    let is_method = force_method.unwrap_or_else(|| rest.contains('('));
    let type_or_return = child
        .value
        .as_ref()
        .and_then(AstValue::as_text)
        .unwrap_or_default();
    D2ClassMember {
        name: rest.to_string(),
        type_or_return,
        is_method,
        visibility,
    }
}

fn parse_sql_column(name: &str, child: &AstEntity) -> Result<D2SqlColumn> {
    let col_type = child
        .value
        .as_ref()
        .and_then(AstValue::as_text)
        .unwrap_or_default();
    let mut constraints = Vec::new();
    let mut fill = None;
    for (k, sub) in &child.children {
        match k.to_ascii_lowercase().as_str() {
            "constraint" | "constraints" => {
                if let Some(ref val) = sub.value {
                    for item in val.as_array() {
                        constraints.push(SqlConstraint::parse(&item, sub.line)?);
                    }
                }
            }
            "style" => {
                let mut st = D2Style::default();
                parse_style_entity(sub, &mut st)?;
                fill = st.fill;
            }
            _ => {}
        }
    }
    Ok(D2SqlColumn {
        name: name.to_string(),
        col_type,
        constraints,
        fill,
    })
}

fn resolve_scope_path(scope: &[String], segs: &[String], line: usize) -> Result<Vec<String>> {
    let mut out = scope.to_vec();
    let mut idx = 0usize;
    while idx < segs.len() && segs[idx] == "_" {
        if out.is_empty() {
            return Err(Error::Diagram {
                language: "d2",
                line: Some(line),
                code: "syntax_error",
                message: "parent scope reference `_` cannot climb above the root diagram"
                    .to_string(),
                suggestion: Some("remove extra `_.` prefixes".to_string()),
            });
        }
        out.pop();
        idx += 1;
    }
    for seg in &segs[idx..] {
        if seg == "_" {
            return Err(Error::Diagram {
                language: "d2",
                line: Some(line),
                code: "syntax_error",
                message: "`_` parent scope reference is only allowed at the start of a path"
                    .to_string(),
                suggestion: Some("place `_.` at the beginning of the path".to_string()),
            });
        }
        out.push(seg.clone());
    }
    Ok(out)
}

struct NodeAttrs {
    label: Option<String>,
    is_markdown: bool,
    is_code_block: bool,
    shape: Option<D2Shape>,
    style: D2Style,
    link: Option<String>,
    tooltip: Option<String>,
    near_raw: Option<String>,
    explicit_width: Option<f32>,
    explicit_height: Option<f32>,
}

fn apply_node_attributes(
    entity: &AstEntity,
    classes: &HashMap<String, ClassDef>,
    is_sql_or_class: bool,
) -> Result<NodeAttrs> {
    let mut label = None;
    let mut is_markdown = false;
    let mut is_code_block = false;
    let mut shape: Option<D2Shape> = None;
    let mut style = D2Style::default();
    let mut link = None;
    let mut tooltip = None;
    let mut near_raw = None;
    let mut explicit_width = None;
    let mut explicit_height = None;

    // 1. Apply referenced classes first so inline properties override them.
    if let Some(cls_child) = entity.get_child("class")
        && let Some(ref val) = cls_child.value
    {
        let apply_cls = !is_sql_or_class || !looks_like_sql_column_override("class", cls_child);
        if apply_cls {
            for cls_name in val.as_array() {
                if let Some(def) = classes.get(&cls_name) {
                    if let Some(ref l) = def.label {
                        label = Some(l.clone());
                    }
                    if let Some(s) = def.shape {
                        shape = Some(s);
                    }
                    style.merge_from(&def.style);
                    if let Some(ref lk) = def.link {
                        link = Some(lk.clone());
                    }
                    if let Some(ref tt) = def.tooltip {
                        tooltip = Some(tt.clone());
                    }
                    if let Some(ref nr) = def.near {
                        near_raw = Some(nr.clone());
                    }
                    if let Some(w) = def.width {
                        explicit_width = Some(w);
                    }
                    if let Some(h) = def.height {
                        explicit_height = Some(h);
                    }
                }
            }
        }
    }

    // 2. Apply entity's own value (`a: Label` or `a: |md ... |`).
    if let Some(ref val) = entity.value {
        match val {
            AstValue::BlockString { tag, text } => {
                label = Some(text.clone());
                match tag.as_deref() {
                    Some("md" | "markdown") => is_markdown = true,
                    Some(t) if !t.is_empty() && t != "tex" && t != "latex" => {
                        is_code_block = true;
                        if shape.is_none() {
                            shape = Some(D2Shape::Code);
                        }
                    }
                    _ => {}
                }
            }
            AstValue::Scalar(text) => {
                label = Some(text.clone());
            }
            AstValue::Array(items) if !items.is_empty() => {
                label = Some(items.join(", "));
            }
            _ => {}
        }
    }

    // 3. Apply explicit attribute children.
    for (k, child) in &entity.children {
        let kl = k.to_ascii_lowercase();
        if is_sql_or_class && looks_like_sql_column_override(&kl, child) {
            continue;
        }
        match kl.as_str() {
            "label" => {
                if let Some(ref val) = child.value {
                    match val {
                        AstValue::BlockString { tag, text } => {
                            label = Some(text.clone());
                            if matches!(tag.as_deref(), Some("md" | "markdown")) {
                                is_markdown = true;
                            } else if tag.is_some() {
                                is_code_block = true;
                            }
                        }
                        AstValue::Scalar(text) => label = Some(text.clone()),
                        _ => {}
                    }
                }
            }
            "shape" => {
                if let Some(t) = child.value.as_ref().and_then(AstValue::as_text) {
                    shape = Some(D2Shape::parse(&t, child.line)?);
                }
            }
            "style" => parse_style_entity(child, &mut style)?,
            "link" => {
                if let Some(t) = child.value.as_ref().and_then(AstValue::as_text) {
                    link = Some(t);
                }
            }
            "tooltip" => {
                if let Some(t) = child.value.as_ref().and_then(AstValue::as_text) {
                    tooltip = Some(t);
                }
            }
            "near" => {
                if let Some(t) = child.value.as_ref().and_then(AstValue::as_text) {
                    near_raw = Some(t);
                }
            }
            "width" => {
                if let Some(t) = child.value.as_ref().and_then(AstValue::as_text) {
                    explicit_width = Some(parse_f32_strict(&t, child.line, "width", 10.0, 4096.0)?);
                }
            }
            "height" => {
                if let Some(t) = child.value.as_ref().and_then(AstValue::as_text) {
                    explicit_height =
                        Some(parse_f32_strict(&t, child.line, "height", 10.0, 4096.0)?);
                }
            }
            _ => {}
        }
    }

    if matches!(shape, Some(D2Shape::Code)) {
        is_code_block = true;
    }

    Ok(NodeAttrs {
        label,
        is_markdown,
        is_code_block,
        shape,
        style,
        link,
        tooltip,
        near_raw,
        explicit_width,
        explicit_height,
    })
}

struct LowerCtx {
    direction: LayoutDirection,
    classes: HashMap<String, ClassDef>,
    nodes: Vec<D2Node>,
    node_map: HashMap<String, usize>,
    containers: Vec<D2Container>,
    container_map: HashMap<String, usize>,
    edges: Vec<D2Edge>,
    /// Containers that have internal child edges or children.
    container_paths: std::collections::HashSet<String>,
}

impl LowerCtx {
    fn new() -> Self {
        Self {
            direction: LayoutDirection::TopBottom,
            classes: HashMap::new(),
            nodes: Vec::new(),
            node_map: HashMap::new(),
            containers: Vec::new(),
            container_map: HashMap::new(),
            edges: Vec::new(),
            container_paths: std::collections::HashSet::new(),
        }
    }

    fn ensure_container_path(&mut self, segs: &[String], line: usize) -> Result<Option<usize>> {
        if segs.is_empty() {
            return Ok(None);
        }
        limits::check_nesting_diagram("d2", Some(line), segs.len(), "D2 container")?;
        let mut parent = None;
        let mut cur_path = String::new();
        for seg in segs {
            if !cur_path.is_empty() {
                cur_path.push('.');
            }
            cur_path.push_str(seg);
            if let Some(&idx) = self.container_map.get(&cur_path) {
                parent = Some(idx);
            } else {
                limits::charge_nodes_diagram("d2", Some(line), 1, "D2 node")?;
                let idx = self.containers.len();
                self.container_map.insert(cur_path.clone(), idx);
                self.containers.push(D2Container {
                    id: seg.clone(),
                    label: None,
                    parent,
                    direction: None,
                    style: D2Style::default(),
                    link: None,
                    tooltip: None,
                    explicit_width: None,
                    explicit_height: None,
                });
                parent = Some(idx);
            }
        }
        Ok(parent)
    }

    fn ensure_node_path(&mut self, segs: &[String], line: usize) -> Result<usize> {
        let full_path = segs.join(".");
        if let Some(&idx) = self.node_map.get(&full_path) {
            return Ok(idx);
        }
        let container = if segs.len() > 1 {
            self.ensure_container_path(&segs[..segs.len() - 1], line)?
        } else {
            None
        };
        limits::charge_nodes_diagram("d2", Some(line), 1, "D2 node")?;
        let id = segs.last().cloned().unwrap_or_default();
        let idx = self.nodes.len();
        self.node_map.insert(full_path.clone(), idx);
        self.nodes.push(D2Node {
            id,
            label: None,
            is_markdown: false,
            is_code_block: false,
            shape: D2Shape::Rectangle,
            container,
            style: D2Style::default(),
            sql_columns: Vec::new(),
            class_fields: Vec::new(),
            class_methods: Vec::new(),
            link: None,
            tooltip: None,
            near: None,
            explicit_width: None,
            explicit_height: None,
        });
        Ok(idx)
    }

    fn resolve_endpoint(&mut self, full_segs: &[String], line: usize) -> Result<D2Endpoint> {
        let full_path = full_segs.join(".");
        if let Some(&c_idx) = self.container_map.get(&full_path) {
            return Ok(D2Endpoint::Container(c_idx));
        }
        if let Some(&n_idx) = self.node_map.get(&full_path) {
            return Ok(D2Endpoint::Node {
                index: n_idx,
                member: None,
            });
        }
        // Check if a prefix matches an existing `sql_table` or `class` node (e.g. `orders.user_id`).
        for split in (1..full_segs.len()).rev() {
            let prefix = full_segs[..split].join(".");
            if let Some(&n_idx) = self.node_map.get(&prefix)
                && matches!(self.nodes[n_idx].shape, D2Shape::SqlTable | D2Shape::Class)
            {
                let member = full_segs[split..].join(".");
                return Ok(D2Endpoint::Node {
                    index: n_idx,
                    member: Some(member),
                });
            }
        }
        let n_idx = self.ensure_node_path(full_segs, line)?;
        Ok(D2Endpoint::Node {
            index: n_idx,
            member: None,
        })
    }

    fn lower_entity(
        &mut self,
        path_segs: &[String],
        entity: &AstEntity,
        parent_container: Option<usize>,
    ) -> Result<()> {
        // Peek shape to decide whether children are attributes, sql columns, class members, or nested nodes.
        let mut peek_shape: Option<D2Shape> = None;
        if let Some(cls_child) = entity.get_child("class")
            && let Some(ref val) = cls_child.value
        {
            for cls_name in val.as_array() {
                if let Some(def) = self.classes.get(&cls_name)
                    && def.shape.is_some()
                {
                    peek_shape = def.shape;
                }
            }
        }
        if let Some(sh_child) = entity.get_child("shape")
            && let Some(t) = sh_child.value.as_ref().and_then(AstValue::as_text)
        {
            peek_shape = Some(D2Shape::parse(&t, sh_child.line)?);
        }

        let is_sql = matches!(peek_shape, Some(D2Shape::SqlTable));
        let is_class = matches!(peek_shape, Some(D2Shape::Class));
        let full_path = path_segs.join(".");

        if !is_sql && !is_class {
            for (k, child) in &entity.children {
                let kl = k.to_ascii_lowercase();
                if matches!(kl.as_str(), "grid-rows" | "grid-columns" | "grid-gap") {
                    return Err(d2_tagged_err(
                        child.line,
                        super::super::error_codes::ErrorCode::UnsupportedSyntax,
                        super::super::error_codes::FeatureTag::D2UnsupportedSyntax,
                        format!("D2 grid layout property `{k}` is outside the supported subset"),
                        "use nested containers and `direction` instead of D2 grid layout",
                    ));
                }
            }
        }

        // Determine whether this entity has child nodes/containers or internal edges.
        let has_child_entities = !is_sql
            && !is_class
            && entity
                .children
                .iter()
                .any(|(k, _)| !is_reserved_attr_key(&k.to_ascii_lowercase()));
        let has_internal_edges = !is_sql && !is_class && self.container_paths.contains(&full_path);
        let is_empty_explicit_container =
            entity.had_block && entity.children.is_empty() && !is_sql && !is_class;
        let is_container = has_child_entities || has_internal_edges || is_empty_explicit_container;
        let depth = if is_container {
            path_segs.len()
        } else {
            path_segs.len().saturating_sub(1)
        };
        if depth > 0 {
            limits::check_nesting_diagram("d2", Some(entity.line), depth, "D2 container")?;
        }

        if is_container {
            let mut dir = None;
            if let Some(dir_child) = entity.get_child("direction")
                && let Some(t) = dir_child.value.as_ref().and_then(AstValue::as_text)
            {
                dir = Some(parse_direction(&t, dir_child.line)?);
            }
            let attrs = apply_node_attributes(entity, &self.classes, false)?;
            limits::charge_nodes_diagram("d2", Some(entity.line), 1, "D2 node")?;
            let idx = self.containers.len();
            self.container_map.insert(full_path.clone(), idx);
            self.containers.push(D2Container {
                id: path_segs.last().cloned().unwrap_or_default(),
                label: attrs.label,
                parent: parent_container,
                direction: dir,
                style: attrs.style,
                link: attrs.link,
                tooltip: attrs.tooltip,
                explicit_width: attrs.explicit_width,
                explicit_height: attrs.explicit_height,
            });
            for (k, child) in &entity.children {
                if is_reserved_attr_key(&k.to_ascii_lowercase()) {
                    continue;
                }
                let mut child_path = path_segs.to_vec();
                child_path.push(k.clone());
                self.lower_entity(&child_path, child, Some(idx))?;
            }
            return Ok(());
        }

        // Leaf node (or `sql_table` / `class`).
        let attrs = apply_node_attributes(entity, &self.classes, is_sql || is_class)?;

        let mut sql_columns = Vec::new();
        let mut class_fields = Vec::new();
        let mut class_methods = Vec::new();

        if is_sql {
            for (k, child) in &entity.children {
                let kl = k.to_ascii_lowercase();
                if !looks_like_sql_column_override(&kl, child) {
                    continue;
                }
                sql_columns.push(parse_sql_column(k, child)?);
            }
        } else if is_class {
            for (k, child) in &entity.children {
                let kl = k.to_ascii_lowercase();
                if matches!(
                    kl.as_str(),
                    "shape"
                        | "style"
                        | "near"
                        | "tooltip"
                        | "link"
                        | "icon"
                        | "width"
                        | "height"
                        | "label"
                        | "class"
                ) && !looks_like_sql_column_override(&kl, child)
                {
                    continue;
                }
                if kl == "fields" && child.had_block {
                    for (fk, fchild) in &child.children {
                        class_fields.push(parse_class_member(fk, fchild, Some(false)));
                    }
                } else if kl == "methods" && child.had_block {
                    for (mk, mchild) in &child.children {
                        class_methods.push(parse_class_member(mk, mchild, Some(true)));
                    }
                } else {
                    let member = parse_class_member(k, child, None);
                    if member.is_method {
                        class_methods.push(member);
                    } else {
                        class_fields.push(member);
                    }
                }
            }
        }

        let near = if let Some(nr) = attrs.near_raw {
            if let Some(pos) = NearPosition::parse(&nr) {
                Some(D2Near::Position(pos))
            } else {
                // Resolve node path relative to enclosing container scope.
                let scope_prefix = &path_segs[..path_segs.len().saturating_sub(1)];
                let parts: Vec<String> = nr.split('.').map(|s| s.trim().to_string()).collect();
                let resolved =
                    resolve_scope_path(scope_prefix, &parts, entity.line).unwrap_or(parts);
                Some(D2Near::NodePath(resolved.join(".")))
            }
        } else {
            None
        };

        limits::charge_nodes_diagram("d2", Some(entity.line), 1, "D2 node")?;
        let idx = self.nodes.len();
        self.node_map.insert(full_path.clone(), idx);
        self.nodes.push(D2Node {
            id: path_segs.last().cloned().unwrap_or_default(),
            label: attrs.label,
            is_markdown: attrs.is_markdown,
            is_code_block: attrs.is_code_block,
            shape: attrs.shape.unwrap_or(D2Shape::Rectangle),
            container: parent_container,
            style: attrs.style,
            sql_columns,
            class_fields,
            class_methods,
            link: attrs.link,
            tooltip: attrs.tooltip,
            near,
            explicit_width: attrs.explicit_width,
            explicit_height: attrs.explicit_height,
        });
        Ok(())
    }
}

fn apply_edge_block(
    edge: &mut D2Edge,
    classes: &HashMap<String, ClassDef>,
    value: &AstValue,
    block: Option<&AstBlock>,
    sub_path: &[String],
    line: usize,
) -> Result<()> {
    // Direct sub-path override like `(a -> b)[0].style.stroke: red`
    if !sub_path.is_empty() {
        let mut fake = AstEntity::default();
        let mut dummy_edges = Vec::new();
        fake.apply_assign(
            sub_path,
            value.clone(),
            block.cloned(),
            line,
            &[],
            &mut dummy_edges,
        )?;
        apply_edge_entity_props(edge, classes, &fake)?;
        return Ok(());
    }

    if let Some(lbl) = value.as_text() {
        edge.label = Some(lbl);
    }
    if let Some(blk) = block {
        let mut fake = AstEntity::default();
        let mut dummy_edges = Vec::new();
        for stmt in &blk.stmts {
            fake.apply_stmt(stmt.clone(), &[], &mut dummy_edges)?;
        }
        if !dummy_edges.is_empty() {
            return Err(Error::Diagram {
                language: "d2",
                line: Some(line),
                code: "syntax_error",
                message: "edge attribute blocks cannot contain nested edge statements".to_string(),
                suggestion: Some(
                    "place edge style properties such as `style.stroke: red` inside the block"
                        .to_string(),
                ),
            });
        }
        apply_edge_entity_props(edge, classes, &fake)?;
    }
    Ok(())
}

fn apply_edge_entity_props(
    edge: &mut D2Edge,
    classes: &HashMap<String, ClassDef>,
    entity: &AstEntity,
) -> Result<()> {
    if let Some(cls_child) = entity.get_child("class")
        && let Some(ref val) = cls_child.value
    {
        for cls_name in val.as_array() {
            if let Some(def) = classes.get(&cls_name) {
                if let Some(ref l) = def.label {
                    edge.label = Some(l.clone());
                }
                edge.style.merge_from(&def.style);
                if def.source_arrowhead.label.is_some() {
                    edge.source_arrowhead.label = def.source_arrowhead.label.clone();
                }
                if def.source_arrowhead.shape.is_some() {
                    edge.source_arrowhead.shape = def.source_arrowhead.shape;
                }
                if def.target_arrowhead.label.is_some() {
                    edge.target_arrowhead.label = def.target_arrowhead.label.clone();
                }
                if def.target_arrowhead.shape.is_some() {
                    edge.target_arrowhead.shape = def.target_arrowhead.shape;
                }
            }
        }
    }
    for (k, child) in &entity.children {
        match k.to_ascii_lowercase().as_str() {
            "label" => {
                if let Some(t) = child.value.as_ref().and_then(AstValue::as_text) {
                    edge.label = Some(t);
                }
            }
            "style" => parse_style_entity(child, &mut edge.style)?,
            "source-arrowhead" => parse_arrowhead_entity(child, &mut edge.source_arrowhead)?,
            "target-arrowhead" => parse_arrowhead_entity(child, &mut edge.target_arrowhead)?,
            _ => {}
        }
    }
    Ok(())
}

/// Parses and validates a D2 diagram source string into a lowered [`D2Graph`].
pub(crate) fn parse_d2(source: &str) -> Result<D2Graph> {
    if source.trim().is_empty() {
        return Err(Error::Diagram {
            language: "d2",
            line: None,
            code: "syntax_error",
            message: "D2 source is empty".to_string(),
            suggestion: Some("provide D2 declarations such as `a -> b: label`".to_string()),
        });
    }

    let mut parser = Parser::new(source);
    let root_block = parser.parse_block(None)?;

    let mut root_ast = AstEntity::default();
    let mut scoped_stmts: Vec<ScopedEdgeStmt> = Vec::new();
    for stmt in root_block.stmts {
        root_ast.apply_stmt(stmt, &[], &mut scoped_stmts)?;
    }

    // Resolve any `_` parent assignments generated inside nested blocks.
    let mut queue: VecDeque<ScopedEdgeStmt> = scoped_stmts.into();
    let mut edge_stmts: Vec<ScopedEdgeStmt> = Vec::new();
    while let Some(item) = queue.pop_front() {
        match item {
            ScopedEdgeStmt::RootReassigned {
                scope,
                line,
                path,
                value,
                block,
            } => {
                let resolved = resolve_scope_path(&scope, &path, line)?;
                if resolved.is_empty() {
                    return Err(Error::Diagram {
                        language: "d2",
                        line: Some(line),
                        code: "syntax_error",
                        message: "empty resolved target path".to_string(),
                        suggestion: Some("provide a valid node or property name".to_string()),
                    });
                }
                let mut nested = Vec::new();
                root_ast.apply_assign(&resolved, value, block, line, &[], &mut nested)?;
                for n in nested {
                    queue.push_back(n);
                }
            }
            other => edge_stmts.push(other),
        }
    }

    let mut ctx = LowerCtx::new();

    // Mark every container scope that directly contains an edge statement, plus
    // all strict prefixes of dotted endpoint paths across every scope.
    for item in &edge_stmts {
        if let ScopedEdgeStmt::Edge {
            scope, line, chain, ..
        } = item
        {
            if !scope.is_empty() {
                ctx.container_paths.insert(scope.join("."));
            }
            for (raw_segs, _) in chain {
                if let Ok(full_segs) = resolve_scope_path(scope, raw_segs, *line) {
                    for split in 1..full_segs.len() {
                        ctx.container_paths.insert(full_segs[..split].join("."));
                    }
                }
            }
        }
    }

    // 1. Extract root `direction` and `classes` first so all nodes/edges see them.
    if let Some(dir_ent) = root_ast.get_child("direction")
        && let Some(t) = dir_ent.value.as_ref().and_then(AstValue::as_text)
    {
        ctx.direction = parse_direction(&t, dir_ent.line)?;
    }
    if let Some(classes_ent) = root_ast.get_child("classes") {
        for (cls_name, cls_ent) in &classes_ent.children {
            ctx.classes
                .insert(cls_name.clone(), parse_class_def(cls_ent)?);
        }
    }

    // 2. Lower all root entities (recursively creating containers and nodes).
    for (k, child) in &root_ast.children {
        let kl = k.to_ascii_lowercase();
        if matches!(kl.as_str(), "direction" | "classes") {
            continue;
        }
        if matches!(kl.as_str(), "grid-rows" | "grid-columns" | "grid-gap") {
            return Err(d2_tagged_err(
                child.line,
                super::super::error_codes::ErrorCode::UnsupportedSyntax,
                super::super::error_codes::FeatureTag::D2UnsupportedSyntax,
                format!("D2 grid layout property `{k}` is outside the supported subset"),
                "use nested containers and `direction` instead of D2 grid layout",
            ));
        }
        if kl == "icon" {
            return Err(d2_tagged_err(
                child.line,
                super::super::error_codes::ErrorCode::UnsupportedSyntax,
                super::super::error_codes::FeatureTag::D2UnsupportedSyntax,
                "root-level `icon` is outside the supported D2 subset",
                "attach `icon` inside a node with `shape: image` instead of diagram root",
            ));
        }
        if kl == "style" {
            let err_line = child
                .children
                .first()
                .map(|(_, c)| c.line)
                .filter(|&l| l > 0)
                .unwrap_or(child.line);
            return Err(d2_tagged_err(
                err_line,
                super::super::error_codes::ErrorCode::UnsupportedSyntax,
                super::super::error_codes::FeatureTag::D2UnsupportedStyle,
                "root-level `style.*` is outside the supported D2 subset",
                "set canvas styling via `background_color` or `theme` in chart options instead",
            ));
        }
        if matches!(kl.as_str(), "vars" | "scenarios" | "layers" | "steps")
            && (child.had_block || !child.children.is_empty())
        {
            return Err(d2_tagged_err(
                child.line,
                super::super::error_codes::ErrorCode::UnsupportedSyntax,
                d2_forbidden_kw_tag(&kl),
                format!("D2 `{k}` blocks are outside the supported subset"),
                forbidden_kw_suggestion(&kl),
            ));
        }
        ctx.lower_entity(std::slice::from_ref(k), child, None)?;
    }

    // 3. Lower all edge declarations and `(a -> b)[idx]` overrides.
    // Track edges in deterministic order per normalized key for `[idx]` / `[*]`.
    type EdgeKey = (
        (bool, usize, Option<String>),
        D2EdgeOp,
        (bool, usize, Option<String>),
    );
    let mut keyed_indices: BTreeMap<EdgeKey, Vec<usize>> = BTreeMap::new();

    for item in edge_stmts {
        let ScopedEdgeStmt::Edge {
            scope,
            line,
            chain,
            override_idx,
            sub_path,
            value,
            block,
        } = item
        else {
            continue;
        };

        if let Some(idx_spec) = override_idx {
            // Override existing edge(s) for each segment of `(a -> b)[idx]` (usually 1 segment).
            for w in chain.windows(2) {
                let (ref raw_from, op_opt) = w[0];
                let (ref raw_to, _) = w[1];
                let op = op_opt.unwrap_or(D2EdgeOp::Forward);
                let from_segs = resolve_scope_path(&scope, raw_from, line)?;
                let to_segs = resolve_scope_path(&scope, raw_to, line)?;
                let from_ep = ctx.resolve_endpoint(&from_segs, line)?;
                let to_ep = ctx.resolve_endpoint(&to_segs, line)?;
                let key = (from_ep.base_key(), op, to_ep.base_key());
                let matched = keyed_indices.get(&key).cloned().unwrap_or_default();
                let targets: Vec<usize> = match idx_spec {
                    EdgeIndex::Wildcard => {
                        if matched.is_empty() {
                            return Err(Error::Diagram {
                                language: "d2",
                                line: Some(line),
                                code: "unknown_edge",
                                message: format!(
                                    "no matching edge found for `({} {} {})[*]`",
                                    raw_from.join("."),
                                    op_symbol(op),
                                    raw_to.join(".")
                                ),
                                suggestion: Some(
                                    "declare the edge before overriding it with `[*]`".to_string(),
                                ),
                            });
                        }
                        matched
                    }
                    EdgeIndex::Exact(idx) => {
                        let Some(&e_idx) = matched.get(idx) else {
                            return Err(Error::Diagram {
                                language: "d2",
                                line: Some(line),
                                code: "unknown_edge",
                                message: format!(
                                    "edge index `[{idx}]` out of range for `{} {} {}` (found {} matching edges)",
                                    raw_from.join("."),
                                    op_symbol(op),
                                    raw_to.join("."),
                                    matched.len()
                                ),
                                suggestion: Some(if matched.is_empty() {
                                    "declare the edge before overriding it".to_string()
                                } else {
                                    format!("use index `< {}` or `[*]`", matched.len())
                                }),
                            });
                        };
                        vec![e_idx]
                    }
                };
                for e_idx in targets {
                    apply_edge_block(
                        &mut ctx.edges[e_idx],
                        &ctx.classes,
                        &value,
                        block.as_ref(),
                        &sub_path,
                        line,
                    )?;
                }
            }
            continue;
        }

        // Normal edge creation across chain (`a -> b -> c`).
        for w in chain.windows(2) {
            let (ref raw_from, op_opt) = w[0];
            let (ref raw_to, _) = w[1];
            let op = op_opt.unwrap_or(D2EdgeOp::Forward);
            let from_segs = resolve_scope_path(&scope, raw_from, line)?;
            let to_segs = resolve_scope_path(&scope, raw_to, line)?;
            let from_ep = ctx.resolve_endpoint(&from_segs, line)?;
            let to_ep = ctx.resolve_endpoint(&to_segs, line)?;

            let mut edge = D2Edge {
                from: from_ep.clone(),
                to: to_ep.clone(),
                op,
                label: None,
                style: D2Style::default(),
                source_arrowhead: D2Arrowhead::default(),
                target_arrowhead: D2Arrowhead::default(),
            };
            apply_edge_block(&mut edge, &ctx.classes, &value, block.as_ref(), &[], line)?;

            limits::charge_edges_diagram("d2", Some(line), 1, "D2 edge")?;
            let e_idx = ctx.edges.len();
            ctx.edges.push(edge);
            let key = (from_ep.base_key(), op, to_ep.base_key());
            keyed_indices.entry(key).or_default().push(e_idx);
        }
    }

    if ctx.nodes.is_empty() && ctx.containers.is_empty() {
        return Err(Error::Diagram {
            language: "d2",
            line: None,
            code: "syntax_error",
            message: "D2 diagram contains no nodes, containers, or edges".to_string(),
            suggestion: Some("add at least one node or edge such as `a -> b`".to_string()),
        });
    }

    Ok(D2Graph {
        direction: ctx.direction,
        nodes: ctx.nodes,
        node_map: ctx.node_map,
        containers: ctx.containers,
        edges: ctx.edges,
    })
}

fn op_symbol(op: D2EdgeOp) -> &'static str {
    match op {
        D2EdgeOp::Forward => "->",
        D2EdgeOp::Backward => "<-",
        D2EdgeOp::Bidirectional => "<->",
        D2EdgeOp::Undirected => "--",
    }
}
