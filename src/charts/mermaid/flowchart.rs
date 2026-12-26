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

//! Mermaid `flowchart` / `graph` parser delegating layout & rendering to
//! [`diagram::flowchart`].

use std::collections::HashMap;

use super::super::canvas::Canvas;
use super::super::diagram::flowchart as diag_fc;
pub(crate) use super::super::diagram::flowchart::{
    Endpoint, FcEdge, FcNode, FcSubgraph, FlowchartOptions, ParsedFlowchart,
};
use super::super::error::{Error, Result};
use super::super::limits::{charge_edges_diagram, charge_nodes_diagram, check_nesting_diagram};
use super::draw::{EdgeMarker, EdgeStroke, NodeShape};
use super::layout::EdgeRouting;
use super::preprocess::{Direction, EdgeCurve, MermaidInitConfig, SourceLine};
use super::style::{StyleProps, parse_style_props, unquote_text};
use super::{MermaidChart, parse_click_link};

impl ParsedFlowchart {
    fn new(direction: Direction) -> Self {
        Self {
            title: None,
            direction,
            nodes: Vec::new(),
            node_map: HashMap::new(),
            edges: Vec::new(),
            subgraphs: Vec::new(),
            subgraph_map: HashMap::new(),
            class_defs: HashMap::new(),
            link_styles: Vec::new(),
            links: HashMap::new(),
        }
    }

    #[cfg_attr(not(feature = "d2"), allow(clippy::needless_update))]
    fn ensure_node(
        &mut self,
        id: &str,
        label: Option<String>,
        shape: Option<NodeShape>,
        classes: &[String],
        current_subgraph: Option<usize>,
        line_no: usize,
    ) -> Result<usize> {
        if let Some(&idx) = self.node_map.get(id) {
            let n = &mut self.nodes[idx];
            if let Some(l) = label {
                n.label = Some(l);
            }
            if let Some(s) = shape {
                n.shape = Some(s);
            }
            for cls in classes {
                if !n.classes.contains(cls) {
                    n.classes.push(cls.clone());
                }
            }
            if n.subgraph.is_none() && current_subgraph.is_some() {
                n.subgraph = current_subgraph;
            }
            return Ok(idx);
        }
        charge_nodes_diagram("mermaid", Some(line_no), 1, "Mermaid node")?;
        let idx = self.nodes.len();
        self.node_map.insert(id.to_string(), idx);
        self.nodes.push(FcNode {
            id: id.to_string(),
            label,
            shape,
            subgraph: current_subgraph,
            classes: classes.to_vec(),
            inline_style: StyleProps::default(),
            ..Default::default()
        });
        Ok(idx)
    }

    fn resolve_endpoint(
        &mut self,
        token: &ParsedNodeToken,
        current_sg: Option<usize>,
        line_no: usize,
    ) -> Result<Endpoint> {
        if token.label.is_none()
            && token.shape.is_none()
            && let Some(&sg_idx) = self.subgraph_map.get(&token.id)
        {
            return Ok(Endpoint::Subgraph(sg_idx));
        }
        let idx = self.ensure_node(
            &token.id,
            token.label.clone(),
            token.shape,
            &token.classes,
            current_sg,
            line_no,
        )?;
        Ok(Endpoint::Node(idx))
    }
}

#[derive(Clone, Debug)]
struct ParsedNodeToken {
    id: String,
    label: Option<String>,
    shape: Option<NodeShape>,
    classes: Vec<String>,
}

/// Splits a statement line by `;` outside quotes and shape delimiters.
fn split_statements(line: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut in_quotes = false;
    let mut escaped = false;
    let mut bracket = 0i32;
    let mut paren = 0i32;
    let mut brace = 0i32;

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
            '[' => bracket += 1,
            ']' => bracket = (bracket - 1).max(0),
            '(' => paren += 1,
            ')' => paren = (paren - 1).max(0),
            '{' => brace += 1,
            '}' => brace = (brace - 1).max(0),
            ';' if bracket == 0 && paren == 0 && brace == 0 => {
                let s = line[start..i].trim();
                if !s.is_empty() {
                    out.push(s);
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

fn unquote_label(raw: &str) -> String {
    let t = raw.trim();
    if t.len() >= 2 && t.starts_with('"') && t.ends_with('"') {
        t[1..t.len() - 1].replace("\\\"", "\"")
    } else {
        t.to_string()
    }
}

struct ParsedEdgeOp {
    stroke: EdgeStroke,
    start_marker: EdgeMarker,
    end_marker: EdgeMarker,
    label: Option<String>,
    min_len: usize,
}

impl ParsedEdgeOp {
    fn new(
        stroke: EdgeStroke,
        start_marker: EdgeMarker,
        end_marker: EdgeMarker,
        label: Option<String>,
        min_len: usize,
    ) -> Self {
        Self {
            stroke,
            start_marker,
            end_marker,
            label,
            min_len,
        }
    }
}

/// Scanner over a single flowchart statement for nodes, chains, `&` groups and edges.
struct StmtScanner<'a> {
    src: &'a str,
    pos: usize,
    line_no: usize,
}

impl<'a> StmtScanner<'a> {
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
            || s.starts_with("-.")
            || s.starts_with("--")
            || s.starts_with("->")
            || s.starts_with("==")
            || s.starts_with("~~~")
            || s.starts_with("<--")
            || s.starts_with("<==")
            || s.starts_with("<-.")
            || s.starts_with("o--")
            || s.starts_with("x--")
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
                return Ok(Some(unquote_label(inner)));
            }
            let ch = rest.chars().next().unwrap();
            self.pos += ch.len_utf8();
        }
        Err(Error::Mermaid {
            line: Some(self.line_no),
            message: format!(
                "unclosed node shape delimiter `{open}` starting near `{}`",
                &self.src[open_pos..]
            ),
        })
    }

    fn read_v11_shape_block(&mut self) -> Result<(Option<NodeShape>, Option<String>)> {
        let open_pos = self.pos;
        self.pos += 2; // consume `@{`
        let start = self.pos;
        let mut in_quote: Option<char> = None;
        let mut escaped = false;
        let mut depth = 1usize;
        let mut end = None;
        while let Some(ch) = self.rest().chars().next() {
            if let Some(q) = in_quote {
                if escaped {
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == q {
                    in_quote = None;
                }
                self.pos += ch.len_utf8();
                continue;
            }
            match ch {
                '"' | '\'' => in_quote = Some(ch),
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(self.pos);
                        self.pos += 1;
                        break;
                    }
                }
                _ => {}
            }
            self.pos += ch.len_utf8();
        }
        let Some(end_pos) = end else {
            return Err(Error::Mermaid {
                line: Some(self.line_no),
                message: format!(
                    "unclosed v11 shape block starting near `{}`",
                    &self.src[open_pos..]
                ),
            });
        };
        let body = &self.src[start..end_pos];
        let mut shape: Option<NodeShape> = None;
        let mut label: Option<String> = None;

        // Split top-level comma-separated `key: value` pairs outside quotes.
        let mut entries = Vec::new();
        let mut cur_start = 0usize;
        let mut q: Option<char> = None;
        let mut q_escaped = false;
        for (i, ch) in body.char_indices() {
            if let Some(quote) = q {
                if q_escaped {
                    q_escaped = false;
                } else if ch == '\\' {
                    q_escaped = true;
                } else if ch == quote {
                    q = None;
                }
                continue;
            }
            if ch == '"' || ch == '\'' {
                q = Some(ch);
            } else if ch == ',' {
                entries.push(body[cur_start..i].trim());
                cur_start = i + 1;
            }
        }
        let tail = body[cur_start..].trim();
        if !tail.is_empty() {
            entries.push(tail);
        }

        for entry in entries {
            if entry.is_empty() {
                continue;
            }
            let Some((raw_k, raw_v)) = entry.split_once(':') else {
                return Err(Error::Mermaid {
                    line: Some(self.line_no),
                    message: format!("invalid v11 node property `{entry}` (expected `key: value`)"),
                });
            };
            let key = unquote_text(raw_k.trim()).to_ascii_lowercase();
            let val = unquote_text(raw_v.trim());
            match key.as_str() {
                "shape" => {
                    shape = Some(parse_v11_shape(&val, self.line_no)?);
                }
                "label" => {
                    label = Some(val);
                }
                _ => {}
            }
        }
        if matches!(
            shape,
            Some(NodeShape::SmallCircle | NodeShape::FramedCircle)
        ) && label.is_none()
        {
            label = Some(String::new());
        }
        Ok((shape, label))
    }

    /// Reads `[/...]` or `[\...]` where the closing delimiter may be either
    /// `/]` or `\]` (Parallelogram vs Trapezoid).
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
                return Ok((shape, unquote_label(inner)));
            }
            let ch = rest.chars().next().unwrap();
            self.pos += ch.len_utf8();
        }
        Err(Error::Mermaid {
            line: Some(self.line_no),
            message: format!(
                "unclosed node shape delimiter `{open}` starting near `{}`",
                &self.src[open_pos..]
            ),
        })
    }

    fn parse_node_ref(&mut self) -> Result<ParsedNodeToken> {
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
                message: format!("expected node identifier near `{}`", self.rest()),
            });
        }
        let id = self.src[id_start..self.pos].to_string();

        // Optional shape delimiter (longest openers first).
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

        let mut shape = None;
        let mut label = None;
        if self.rest().starts_with("@{") {
            let (v11_shape, v11_label) = self.read_v11_shape_block()?;
            shape = v11_shape;
            label = v11_label;
        } else if self.rest().starts_with("[/") {
            let (s, l) = self.read_slash_delimited("[/")?;
            shape = Some(s);
            label = Some(l);
        } else if self.rest().starts_with("[\\") {
            let (s, l) = self.read_slash_delimited("[\\")?;
            shape = Some(s);
            label = Some(l);
        } else {
            for &(open, close, kind) in delimiters {
                if self.rest().starts_with(open) {
                    let text = self.read_delimited(open, close)?.unwrap_or_default();
                    shape = Some(kind);
                    label = Some(text);
                    break;
                }
            }
        }

        // Optional `:::className` inline class attachment.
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
            if self.pos > cls_start {
                classes.push(self.src[cls_start..self.pos].to_string());
            }
        }

        Ok(ParsedNodeToken {
            id,
            label,
            shape,
            classes,
        })
    }

    fn parse_node_group(&mut self) -> Result<Vec<ParsedNodeToken>> {
        let mut nodes = vec![self.parse_node_ref()?];
        loop {
            let saved = self.pos;
            self.skip_ws();
            if self.rest().starts_with('&') {
                self.pos += 1;
                nodes.push(self.parse_node_ref()?);
            } else {
                self.pos = saved;
                break;
            }
        }
        Ok(nodes)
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
                return Ok(Some(unquote_label(raw)));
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

        // Invisible links `~~~`
        if rest.starts_with("~~~") {
            let mut len = 0usize;
            while self.rest().starts_with('~') {
                self.pos += 1;
                len += 1;
            }
            return Ok(Some(ParsedEdgeOp::new(
                EdgeStroke::Invisible,
                EdgeMarker::None,
                EdgeMarker::None,
                None,
                len.saturating_sub(2).max(1),
            )));
        }

        // Dotted links: `<-.->`, `-.->`, `-.-`, `-. text .->`, `-. text .-`
        if rest.starts_with("<-.") || rest.starts_with("-.") {
            let start_arrow = if rest.starts_with('<') {
                self.pos += 1;
                EdgeMarker::Arrow
            } else {
                EdgeMarker::None
            };
            self.pos += 2; // `-.`
            // Check pure `-.->` / `-.-`
            if self.rest().starts_with("->") {
                self.pos += 2;
                let label = self.read_pipe_label()?;
                return Ok(Some(ParsedEdgeOp::new(
                    EdgeStroke::Dotted,
                    start_arrow,
                    EdgeMarker::Arrow,
                    label,
                    1,
                )));
            }
            if self.rest().starts_with('-') {
                self.pos += 1;
                if self.rest().starts_with('>') {
                    self.pos += 1;
                    let label = self.read_pipe_label()?;
                    return Ok(Some(ParsedEdgeOp::new(
                        EdgeStroke::Dotted,
                        start_arrow,
                        EdgeMarker::Arrow,
                        label,
                        1,
                    )));
                }
                let label = self.read_pipe_label()?;
                return Ok(Some(ParsedEdgeOp::new(
                    EdgeStroke::Dotted,
                    start_arrow,
                    EdgeMarker::None,
                    label,
                    1,
                )));
            }
            // Inline text `-. text .->` or `-. text .-`
            if let Some(end_rel) = self.rest().find(".->") {
                let txt = unquote_label(&self.rest()[..end_rel]);
                self.pos += end_rel + 3;
                return Ok(Some(ParsedEdgeOp::new(
                    EdgeStroke::Dotted,
                    start_arrow,
                    EdgeMarker::Arrow,
                    (!txt.is_empty()).then_some(txt),
                    1,
                )));
            }
            if let Some(end_rel) = self.rest().find(".-") {
                let txt = unquote_label(&self.rest()[..end_rel]);
                self.pos += end_rel + 2;
                return Ok(Some(ParsedEdgeOp::new(
                    EdgeStroke::Dotted,
                    start_arrow,
                    EdgeMarker::None,
                    (!txt.is_empty()).then_some(txt),
                    1,
                )));
            }
            return Err(Error::Mermaid {
                line: Some(self.line_no),
                message: format!("malformed dotted edge near `{rest}`"),
            });
        }

        // Thick links: `<==>`, `==>`, `===`, `== text ==>`, `== text ===`
        if rest.starts_with("<==") || rest.starts_with("==") {
            let start_marker = if rest.starts_with('<') {
                self.pos += 1;
                EdgeMarker::Arrow
            } else {
                EdgeMarker::None
            };
            let mut eq_count = 0usize;
            while self.rest().starts_with('=') {
                self.pos += 1;
                eq_count += 1;
            }
            if self.rest().starts_with('>') {
                self.pos += 1;
                let label = self.read_pipe_label()?;
                return Ok(Some(ParsedEdgeOp::new(
                    EdgeStroke::Thick,
                    start_marker,
                    EdgeMarker::Arrow,
                    label,
                    eq_count.saturating_sub(1).max(1),
                )));
            }
            // If `===` without text (followed by whitespace or node)
            if eq_count >= 3
                && (self.rest().is_empty() || self.rest().starts_with(char::is_whitespace))
            {
                let label = self.read_pipe_label()?;
                return Ok(Some(ParsedEdgeOp::new(
                    EdgeStroke::Thick,
                    start_marker,
                    EdgeMarker::None,
                    label,
                    eq_count.saturating_sub(2).max(1),
                )));
            }
            // Inline label `== text ==>` or `== text ===`
            if let Some(end_rel) = self.rest().find("==>") {
                let txt = unquote_label(&self.rest()[..end_rel]);
                self.pos += end_rel + 3;
                return Ok(Some(ParsedEdgeOp::new(
                    EdgeStroke::Thick,
                    start_marker,
                    EdgeMarker::Arrow,
                    (!txt.is_empty()).then_some(txt),
                    1,
                )));
            }
            if let Some(end_rel) = self.rest().find("===") {
                let txt = unquote_label(&self.rest()[..end_rel]);
                self.pos += end_rel + 3;
                return Ok(Some(ParsedEdgeOp::new(
                    EdgeStroke::Thick,
                    start_marker,
                    EdgeMarker::None,
                    (!txt.is_empty()).then_some(txt),
                    1,
                )));
            }
            return Err(Error::Mermaid {
                line: Some(self.line_no),
                message: format!("malformed thick edge near `{rest}`"),
            });
        }

        // Solid links: `<-->`, `o--o`, `x--x`, `-->`, `---`, `--o`, `--x`, `-- text -->`, `->`
        let start_marker = if rest.starts_with("<--") {
            self.pos += 1;
            EdgeMarker::Arrow
        } else if rest.starts_with("o--") {
            self.pos += 1;
            EdgeMarker::Circle
        } else if rest.starts_with("x--") {
            self.pos += 1;
            EdgeMarker::Cross
        } else {
            EdgeMarker::None
        };

        if self.rest().starts_with('-') {
            let mut dash_count = 0usize;
            while self.rest().starts_with('-') {
                self.pos += 1;
                dash_count += 1;
            }
            if self.rest().starts_with(">>") {
                let arrow = format!("{}{}", "-".repeat(dash_count), ">>");
                return Err(Error::Mermaid {
                    line: Some(self.line_no),
                    message: format!(
                        "invalid flowchart arrow `{arrow}` (hint: `{arrow}` is sequenceDiagram syntax; use `-->` in flowchart)"
                    ),
                });
            }
            let end_marker = if self.rest().starts_with('>') {
                self.pos += 1;
                Some(EdgeMarker::Arrow)
            } else if self.rest().starts_with('o') && dash_count >= 2 {
                self.pos += 1;
                Some(EdgeMarker::Circle)
            } else if self.rest().starts_with('x') && dash_count >= 2 {
                self.pos += 1;
                Some(EdgeMarker::Cross)
            } else {
                None
            };
            if let Some(end_m) = end_marker {
                let label = self.read_pipe_label()?;
                let min_len = dash_count.saturating_sub(1).max(1);
                return Ok(Some(ParsedEdgeOp::new(
                    EdgeStroke::Solid,
                    start_marker,
                    end_m,
                    label,
                    min_len,
                )));
            }
            if dash_count >= 3 {
                let label = self.read_pipe_label()?;
                let min_len = dash_count.saturating_sub(2).max(1);
                return Ok(Some(ParsedEdgeOp::new(
                    EdgeStroke::Solid,
                    start_marker,
                    EdgeMarker::None,
                    label,
                    min_len,
                )));
            }
            if dash_count == 2 {
                // Inline label `-- text -->` or `-- text ---`
                if let Some(end_rel) = self.rest().find("-->") {
                    let txt = unquote_label(&self.rest()[..end_rel]);
                    self.pos += end_rel + 3;
                    return Ok(Some(ParsedEdgeOp::new(
                        EdgeStroke::Solid,
                        start_marker,
                        EdgeMarker::Arrow,
                        (!txt.is_empty()).then_some(txt),
                        1,
                    )));
                }
                if let Some(end_rel) = self.rest().find("---") {
                    let txt = unquote_label(&self.rest()[..end_rel]);
                    self.pos += end_rel + 3;
                    return Ok(Some(ParsedEdgeOp::new(
                        EdgeStroke::Solid,
                        start_marker,
                        EdgeMarker::None,
                        (!txt.is_empty()).then_some(txt),
                        1,
                    )));
                }
            }
        }

        Err(Error::Mermaid {
            line: Some(self.line_no),
            message: format!("unexpected syntax in flowchart near `{}`", self.rest()),
        })
    }
}

fn parse_subgraph_header(rest: &str, line_no: usize) -> Result<(String, String)> {
    let r = rest.trim();
    if r.is_empty() {
        return Err(Error::Mermaid {
            line: Some(line_no),
            message: "expected subgraph identifier or title".to_string(),
        });
    }
    if r.starts_with('"') {
        let title = unquote_label(r);
        let id = title.clone();
        return Ok((id, title));
    }
    if let Some(bracket) = r.find('[')
        && r.ends_with(']')
    {
        let id = r[..bracket].trim();
        let title = unquote_label(&r[bracket + 1..r.len() - 1]);
        let id = if id.is_empty() {
            title.clone()
        } else {
            id.to_string()
        };
        return Ok((id, title));
    }
    if let Some((first, tail)) = r.split_once(char::is_whitespace) {
        let tail = tail.trim();
        let title = if tail.starts_with('[') && tail.ends_with(']') {
            unquote_label(&tail[1..tail.len() - 1])
        } else {
            unquote_label(tail)
        };
        return Ok((first.to_string(), title));
    }
    Ok((r.to_string(), r.to_string()))
}

#[cfg_attr(not(feature = "d2"), allow(clippy::needless_update))]
fn parse_flowchart(direction: Direction, lines: &[SourceLine]) -> Result<ParsedFlowchart> {
    let mut fc = ParsedFlowchart::new(direction);
    let mut sg_stack: Vec<(usize, usize)> = Vec::new(); // (subgraph_idx, opening line_no)
    let mut in_acc_descr_block = false;

    for sl in lines {
        for stmt in split_statements(&sl.text) {
            let trimmed = stmt.trim();
            if trimmed.is_empty() {
                continue;
            }
            if in_acc_descr_block {
                if trimmed.contains('}') {
                    in_acc_descr_block = false;
                }
                continue;
            }
            if let Some(rest) = trimmed.strip_prefix("click ") {
                if let Some((id, link)) = parse_click_link(rest) {
                    fc.links.insert(id, link);
                }
                continue;
            }
            if trimmed.starts_with("accTitle") {
                continue;
            }
            if trimmed.starts_with("accDescr") {
                if trimmed.contains('{') && !trimmed.contains('}') {
                    in_acc_descr_block = true;
                }
                continue;
            }

            if trimmed == "end" {
                if sg_stack.pop().is_none() {
                    return Err(Error::Mermaid {
                        line: Some(sl.line_no),
                        message: "unexpected `end` with no matching `subgraph`".to_string(),
                    });
                }
                continue;
            }

            if let Some(rest) = trimmed.strip_prefix("subgraph")
                && rest.starts_with(char::is_whitespace)
            {
                let (id, title) = parse_subgraph_header(rest, sl.line_no)?;
                check_nesting_diagram(
                    "mermaid",
                    Some(sl.line_no),
                    sg_stack.len() + 1,
                    "Mermaid subgraph",
                )?;
                charge_nodes_diagram("mermaid", Some(sl.line_no), 1, "Mermaid node")?;
                let parent = sg_stack.last().map(|&(idx, _)| idx);
                let sg_idx = fc.subgraphs.len();
                fc.subgraph_map.insert(id.clone(), sg_idx);
                fc.subgraphs.push(FcSubgraph {
                    id,
                    title,
                    parent,
                    inline_style: StyleProps::default(),
                    direction: None,
                    ..Default::default()
                });
                sg_stack.push((sg_idx, sl.line_no));
                continue;
            }

            if let Some(rest) = trimmed.strip_prefix("direction")
                && rest.starts_with(char::is_whitespace)
            {
                let dir_tok = rest.trim();
                let dir = Direction::from_token(dir_tok).ok_or_else(|| Error::Mermaid {
                    line: Some(sl.line_no),
                    message: format!("unknown direction `{dir_tok}`"),
                })?;
                match sg_stack.last() {
                    None => fc.direction = dir,
                    Some(&(sg_idx, _)) => fc.subgraphs[sg_idx].direction = Some(dir),
                }
                continue;
            }

            if let Some(rest) = trimmed.strip_prefix("classDef")
                && rest.starts_with(char::is_whitespace)
            {
                let rest = rest.trim();
                let Some((cls_name, css)) = rest.split_once(char::is_whitespace) else {
                    return Err(Error::Mermaid {
                        line: Some(sl.line_no),
                        message: "expected `classDef <name> <styles>`".to_string(),
                    });
                };
                let props = parse_style_props(css.trim());
                fc.class_defs
                    .entry(cls_name.trim().to_string())
                    .or_default()
                    .merge_from(&props);
                continue;
            }

            if let Some(rest) = trimmed.strip_prefix("class")
                && rest.starts_with(char::is_whitespace)
            {
                let rest = rest.trim();
                let Some((ids_raw, cls_raw)) = rest.split_once(char::is_whitespace) else {
                    return Err(Error::Mermaid {
                        line: Some(sl.line_no),
                        message: "expected `class <nodeIds> <className>`".to_string(),
                    });
                };
                let cls_names: Vec<String> = cls_raw
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect();
                let current_sg = sg_stack.last().map(|&(idx, _)| idx);
                for id in ids_raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                    let idx = fc.ensure_node(id, None, None, &cls_names, current_sg, sl.line_no)?;
                    for cls in &cls_names {
                        if !fc.nodes[idx].classes.contains(cls) {
                            fc.nodes[idx].classes.push(cls.clone());
                        }
                    }
                }
                continue;
            }

            if let Some(rest) = trimmed.strip_prefix("style")
                && rest.starts_with(char::is_whitespace)
            {
                let rest = rest.trim();
                let Some((id_raw, css)) = rest.split_once(char::is_whitespace) else {
                    return Err(Error::Mermaid {
                        line: Some(sl.line_no),
                        message: "expected `style <id> <styles>`".to_string(),
                    });
                };
                let id = id_raw.trim();
                let props = parse_style_props(css.trim());
                if let Some(&sg_idx) = fc.subgraph_map.get(id) {
                    fc.subgraphs[sg_idx].inline_style.merge_from(&props);
                } else {
                    let current_sg = sg_stack.last().map(|&(idx, _)| idx);
                    let idx = fc.ensure_node(id, None, None, &[], current_sg, sl.line_no)?;
                    fc.nodes[idx].inline_style.merge_from(&props);
                }
                continue;
            }

            if let Some(rest) = trimmed.strip_prefix("linkStyle")
                && rest.starts_with(char::is_whitespace)
            {
                let rest = rest.trim();
                let Some((target_raw, css)) = rest.split_once(char::is_whitespace) else {
                    return Err(Error::Mermaid {
                        line: Some(sl.line_no),
                        message: "expected `linkStyle <index|default> <styles>`".to_string(),
                    });
                };
                let target_raw = target_raw.trim();
                let props = parse_style_props(css.trim());
                if target_raw.eq_ignore_ascii_case("default") {
                    fc.link_styles.push((None, props));
                } else {
                    for part in target_raw
                        .split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    {
                        let idx: usize = part.parse().map_err(|_| Error::Mermaid {
                            line: Some(sl.line_no),
                            message: format!("invalid link index `{part}` in linkStyle"),
                        })?;
                        fc.link_styles.push((Some(idx), props.clone()));
                    }
                }
                continue;
            }

            // Node and/or chained edge statement (`A & B --> C --> D`).
            let current_sg = sg_stack.last().map(|&(idx, _)| idx);
            let mut scanner = StmtScanner::new(trimmed, sl.line_no);
            let mut lhs = scanner.parse_node_group()?;
            let mut had_edge = false;

            while let Some(op) = scanner.parse_edge_op()? {
                had_edge = true;
                let rhs = scanner.parse_node_group()?;
                for l in &lhs {
                    let from_ep = fc.resolve_endpoint(l, current_sg, sl.line_no)?;
                    for r in &rhs {
                        let to_ep = fc.resolve_endpoint(r, current_sg, sl.line_no)?;
                        charge_edges_diagram("mermaid", Some(sl.line_no), 1, "Mermaid edge")?;
                        fc.edges.push(FcEdge {
                            from: from_ep.clone(),
                            to: to_ep,
                            stroke: op.stroke,
                            start_marker: op.start_marker,
                            end_marker: op.end_marker,
                            label: op.label.clone(),
                            min_len: op.min_len,
                            ..Default::default()
                        });
                    }
                }
                lhs = rhs;
            }

            if !had_edge {
                for tok in &lhs {
                    fc.resolve_endpoint(tok, current_sg, sl.line_no)?;
                }
            }
        }
    }

    if let Some(&(sg_idx, line_no)) = sg_stack.last() {
        return Err(Error::Mermaid {
            line: Some(line_no),
            message: format!(
                "unclosed `subgraph {}` (missing `end`)",
                fc.subgraphs[sg_idx].id
            ),
        });
    }

    Ok(fc)
}

fn parse_v11_shape(name: &str, line_no: usize) -> Result<NodeShape> {
    match name.trim().to_ascii_lowercase().as_str() {
        "rect" | "process" | "rectangle" => Ok(NodeShape::Rect),
        "rounded" | "event" => Ok(NodeShape::Rounded),
        "stadium" | "terminal" | "pill" => Ok(NodeShape::Stadium),
        "subproc" | "fr-rect" | "subprocess" => Ok(NodeShape::Subroutine),
        "cyl" | "cylinder" | "database" | "db" => Ok(NodeShape::Cylinder),
        "circle" | "circ" => Ok(NodeShape::Circle),
        "dbl-circ" | "double-circle" | "doublecircle" => Ok(NodeShape::DoubleCircle),
        "diam" | "diamond" | "decision" => Ok(NodeShape::Diamond),
        "hex" | "hexagon" | "prepare" => Ok(NodeShape::Hexagon),
        "lean-r" | "in-out" => Ok(NodeShape::Parallelogram),
        "lean-l" | "out-in" => Ok(NodeShape::ParallelogramAlt),
        "trap-b" | "priority" => Ok(NodeShape::Trapezoid),
        "trap-t" | "manual" => Ok(NodeShape::TrapezoidAlt),
        "odd" | "asym" | "asymmetric" => Ok(NodeShape::Asymmetric),
        "doc" | "document" => Ok(NodeShape::Doc),
        "docs" | "documents" => Ok(NodeShape::Docs),
        "delay" | "half-rounded-rectangle" => Ok(NodeShape::Delay),
        "tri" | "triangle" | "extract" => Ok(NodeShape::Triangle),
        "flag" | "notch-pent" => Ok(NodeShape::Flag),
        "sm-circ" | "start" => Ok(NodeShape::SmallCircle),
        "f-circ" | "junction" => Ok(NodeShape::FramedCircle),
        "text" => Ok(NodeShape::TextOnly),
        other => Err(Error::Mermaid {
            line: Some(line_no),
            message: format!("unknown flowchart v11 shape `{other}`"),
        }),
    }
}

pub(crate) fn render(
    chart: &MermaidChart,
    theme_name: &str,
    fm_title: Option<&str>,
    direction: Direction,
    init_cfg: &MermaidInitConfig,
    lines: &[SourceLine],
) -> Result<(Canvas, f32, f32)> {
    let mut fc = parse_flowchart(direction, lines)?;
    if fc.nodes.is_empty() && fc.subgraphs.is_empty() {
        return Err(Error::Mermaid {
            line: lines.first().map(|l| l.line_no),
            message: "flowchart has no nodes".to_string(),
        });
    }
    fc.title = fm_title.map(str::to_string);

    let ctx = chart.prepare_context(theme_name);
    let routing = match init_cfg.flowchart_curve {
        None | Some(EdgeCurve::Step) => EdgeRouting::Orthogonal,
        Some(EdgeCurve::Smooth) => EdgeRouting::Spline,
        Some(EdgeCurve::Linear) => EdgeRouting::Polyline,
    };
    let options = FlowchartOptions {
        font_size: init_cfg.font_size,
        routing,
        node_spacing: init_cfg.flowchart_node_spacing,
        rank_spacing: init_cfg.flowchart_rank_spacing,
        ..Default::default()
    };
    diag_fc::render(&ctx, &fc, &options)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_subgraphs_linear_renders() {
        let chart = MermaidChart::from_json(include_str!(
            "../../../asset/mermaid_chart/flowchart_nested_subgraphs.json"
        ))
        .unwrap();
        let svg = chart.svg().unwrap();
        assert!(svg.starts_with("<svg"));
        assert!(svg.contains("Storage Engine"));
    }
}
