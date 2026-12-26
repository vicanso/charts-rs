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

//! Graphviz DOT lexer and scoped recursive-descent parser.

use std::collections::{BTreeMap, HashMap};

use super::super::error::{Error, Result};
use super::super::limits;

const MAX_DOT_NODES: usize = 4_000;
const MAX_DOT_EDGES: usize = 16_000;
const MAX_SUBGRAPH_DEPTH: usize = 64;

pub(crate) type AttrMap = BTreeMap<String, DotVal>;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum DotVal {
    /// Text string (bare identifier, numeral, or double-quoted raw interior).
    Text { raw: String, quoted: bool },
    /// HTML-like `<...>` label body (outer `<` and `>` stripped).
    Html(String),
}

impl DotVal {
    pub(crate) fn as_plain(&self) -> String {
        match self {
            DotVal::Text { raw, quoted } => {
                if *quoted {
                    unescape_plain(raw)
                } else {
                    raw.clone()
                }
            }
            DotVal::Html(html) => html_to_plain(html),
        }
    }

    pub(crate) fn as_raw(&self) -> &str {
        match self {
            DotVal::Text { raw, .. } => raw,
            DotVal::Html(html) => html,
        }
    }

    pub(crate) fn is_html(&self) -> bool {
        matches!(self, DotVal::Html(_))
    }

    pub(crate) fn into_escaped_for_id(self) -> String {
        match self {
            DotVal::Text { raw, quoted } => {
                if quoted {
                    unescape_plain(&raw)
                } else {
                    raw
                }
            }
            DotVal::Html(html) => html,
        }
    }
}

pub(crate) fn unescape_plain(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.peek().copied() {
                Some('"') => {
                    chars.next();
                    out.push('"');
                }
                Some('\\') => {
                    chars.next();
                    out.push('\\');
                }
                Some('\r') => {
                    chars.next();
                    if chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                }
                Some('\n') => {
                    chars.next();
                }
                Some('n' | 'l' | 'r') => {
                    chars.next();
                    out.push('\n');
                }
                Some('t') => {
                    chars.next();
                    out.push('\t');
                }
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                    chars.next();
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn html_to_plain(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    let mut tag_buf = String::new();
    for c in html.chars() {
        if in_tag {
            if c == '>' {
                in_tag = false;
                let tag_name = tag_buf
                    .trim()
                    .trim_start_matches('/')
                    .split(|ch: char| ch.is_whitespace() || ch == '/')
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if tag_name == "br" || tag_name == "tr" {
                    if !out.ends_with('\n') && !out.is_empty() {
                        out.push('\n');
                    }
                } else if tag_name == "td" && !out.is_empty() && !out.ends_with('\n') {
                    out.push(' ');
                }
                tag_buf.clear();
            } else {
                tag_buf.push(c);
            }
        } else if c == '<' {
            in_tag = true;
            tag_buf.clear();
        } else {
            out.push(c);
        }
    }
    decode_html_entities(out.trim())
}

pub(crate) fn decode_html_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp..];
        if let Some(semi) = after.find(';')
            && semi <= 12
        {
            let entity = &after[1..semi];
            let decoded = match entity.to_ascii_lowercase().as_str() {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some(' '),
                _ if entity.starts_with('#') => {
                    let num = &entity[1..];
                    let code = if let Some(hex) = num.strip_prefix(['x', 'X']) {
                        u32::from_str_radix(hex, 16).ok()
                    } else {
                        num.parse::<u32>().ok()
                    };
                    code.and_then(char::from_u32)
                }
                _ => None,
            };
            if let Some(ch) = decoded {
                out.push(ch);
                rest = &after[semi + 1..];
                continue;
            }
        }
        out.push('&');
        rest = &after[1..];
    }
    out.push_str(rest);
    out
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DotNode {
    pub(crate) id: String,
    pub(crate) attrs: AttrMap,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DotEdge {
    pub(crate) from: usize,
    pub(crate) to: usize,
    pub(crate) from_port: Option<String>,
    pub(crate) from_compass: Option<String>,
    pub(crate) to_port: Option<String>,
    pub(crate) to_compass: Option<String>,
    pub(crate) attrs: AttrMap,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DotCluster {
    pub(crate) id: String,
    pub(crate) parent: Option<usize>,
    pub(crate) attrs: AttrMap,
    pub(crate) node_indices: Vec<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RankKind {
    Same,
    Min,
    Source,
    Max,
    Sink,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RankGroup {
    pub(crate) kind: RankKind,
    pub(crate) node_indices: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DotGraph {
    pub(crate) name: Option<String>,
    pub(crate) is_directed: bool,
    pub(crate) strict: bool,
    pub(crate) graph_attrs: AttrMap,
    pub(crate) nodes: Vec<DotNode>,
    pub(crate) edges: Vec<DotEdge>,
    pub(crate) clusters: Vec<DotCluster>,
    pub(crate) rank_groups: Vec<RankGroup>,
}

#[derive(Clone, Debug, PartialEq)]
enum TokenKind {
    Strict,
    Graph,
    Digraph,
    Subgraph,
    Node,
    Edge,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Semicolon,
    Comma,
    Equal,
    Colon,
    Plus,
    DirectedEdge,
    UndirectedEdge,
    Ident(String),
    Number(String),
    Quoted(String),
    Html(String),
}

#[derive(Clone, Debug)]
struct Token {
    kind: TokenKind,
    line: usize,
}

fn dot_err(line: usize, msg: impl Into<String>) -> Error {
    Error::Dot {
        line: Some(line),
        message: msg.into(),
    }
}

fn is_bare_ident_start(ch: char) -> bool {
    ch.is_ascii_alphabetic() || ch == '_' || !ch.is_ascii()
}

fn is_bare_ident_cont(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_' || !ch.is_ascii()
}

fn tokenize(input: &str) -> Result<Vec<Token>> {
    let input = input.strip_prefix('\u{feff}').unwrap_or(input);
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut line = 1usize;
    let mut tokens = Vec::new();

    while i < len {
        let ch = input[i..].chars().next().unwrap();

        // Whitespace
        if ch.is_whitespace() {
            if ch == '\n' {
                line += 1;
            }
            i += ch.len_utf8();
            continue;
        }

        // Line comments: `// ...` or `# ...`
        if input[i..].starts_with("//") || ch == '#' {
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }

        // Block comments: `/* ... */`
        if input[i..].starts_with("/*") {
            let start_line = line;
            i += 2;
            let mut closed = false;
            while i < len {
                if input[i..].starts_with("*/") {
                    i += 2;
                    closed = true;
                    break;
                }
                if bytes[i] == b'\n' {
                    line += 1;
                }
                i += 1;
            }
            if !closed {
                return Err(dot_err(start_line, "unterminated block comment"));
            }
            continue;
        }

        let tok_line = line;

        // Multi-char operators before `-` numeral parsing
        if input[i..].starts_with("->") {
            tokens.push(Token {
                kind: TokenKind::DirectedEdge,
                line: tok_line,
            });
            i += 2;
            continue;
        }
        if input[i..].starts_with("--") {
            tokens.push(Token {
                kind: TokenKind::UndirectedEdge,
                line: tok_line,
            });
            i += 2;
            continue;
        }

        // Single-char punctuation
        let single = match ch {
            '{' => Some(TokenKind::LBrace),
            '}' => Some(TokenKind::RBrace),
            '[' => Some(TokenKind::LBracket),
            ']' => Some(TokenKind::RBracket),
            ';' => Some(TokenKind::Semicolon),
            ',' => Some(TokenKind::Comma),
            '=' => Some(TokenKind::Equal),
            ':' => Some(TokenKind::Colon),
            '+' => Some(TokenKind::Plus),
            _ => None,
        };
        if let Some(kind) = single {
            tokens.push(Token {
                kind,
                line: tok_line,
            });
            i += 1;
            continue;
        }

        // Quoted string `"..."`
        if ch == '"' {
            i += 1;
            let mut raw = String::new();
            let mut closed = false;
            while i < len {
                let c = input[i..].chars().next().unwrap();
                if c == '\\' && i + 1 < len {
                    let next = input[i + 1..].chars().next().unwrap();
                    if next == '"' || next == '\\' {
                        raw.push('\\');
                        raw.push(next);
                        i += 1 + next.len_utf8();
                        continue;
                    }
                    if next == '\r' {
                        i += 2;
                        if i < len && bytes[i] == b'\n' {
                            i += 1;
                        }
                        line += 1;
                        continue;
                    }
                    if next == '\n' {
                        i += 2;
                        line += 1;
                        continue;
                    }
                    raw.push('\\');
                    raw.push(next);
                    i += 1 + next.len_utf8();
                    continue;
                }
                if c == '"' {
                    i += 1;
                    closed = true;
                    break;
                }
                if c == '\n' {
                    line += 1;
                }
                raw.push(c);
                i += c.len_utf8();
            }
            if !closed {
                return Err(dot_err(tok_line, "unterminated quoted string"));
            }
            tokens.push(Token {
                kind: TokenKind::Quoted(raw),
                line: tok_line,
            });
            continue;
        }

        // HTML-like literal `< ... >`
        if ch == '<' {
            i += 1;
            let mut depth = 1usize;
            let mut html = String::new();
            let mut in_quote: Option<u8> = None;
            while i < len && depth > 0 {
                if in_quote.is_none() && input[i..].starts_with("<!--") {
                    i += 4;
                    while i < len && !input[i..].starts_with("-->") {
                        if bytes[i] == b'\n' {
                            line += 1;
                        }
                        i += 1;
                    }
                    if input[i..].starts_with("-->") {
                        i += 3;
                    }
                    continue;
                }
                let c = input[i..].chars().next().unwrap();
                if c == '\n' {
                    line += 1;
                }
                if let Some(q) = in_quote {
                    if bytes[i] == q {
                        in_quote = None;
                    }
                    html.push(c);
                    i += c.len_utf8();
                    continue;
                }
                match bytes[i] {
                    b'"' | b'\'' => {
                        in_quote = Some(bytes[i]);
                        html.push(c);
                    }
                    b'<' => {
                        depth += 1;
                        if limits::is_active() {
                            limits::check_nesting_diagram(
                                "dot",
                                Some(tok_line),
                                depth,
                                "DOT HTML label",
                            )?;
                        }
                        html.push('<');
                    }
                    b'>' => {
                        depth -= 1;
                        if depth > 0 {
                            html.push('>');
                        }
                    }
                    _ => html.push(c),
                }
                i += c.len_utf8();
            }
            if depth != 0 {
                return Err(dot_err(tok_line, "unterminated HTML-like `<...>` label"));
            }
            tokens.push(Token {
                kind: TokenKind::Html(html),
                line: tok_line,
            });
            continue;
        }

        // Numerals: `[-]?(?:\.[0-9]+|[0-9]+(?:\.[0-9]*)?)`
        let is_neg_num = ch == '-'
            && i + 1 < len
            && (bytes[i + 1].is_ascii_digit()
                || (bytes[i + 1] == b'.' && i + 2 < len && bytes[i + 2].is_ascii_digit()));
        let is_pos_num =
            ch.is_ascii_digit() || (ch == '.' && i + 1 < len && bytes[i + 1].is_ascii_digit());
        if is_neg_num || is_pos_num {
            let start = i;
            if ch == '-' {
                i += 1;
            }
            while i < len && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if i < len && bytes[i] == b'.' {
                i += 1;
                while i < len && bytes[i].is_ascii_digit() {
                    i += 1;
                }
            }
            tokens.push(Token {
                kind: TokenKind::Number(input[start..i].to_string()),
                line: tok_line,
            });
            continue;
        }

        // Bare identifiers & keywords
        if is_bare_ident_start(ch) {
            let start = i;
            i += ch.len_utf8();
            while i < len {
                let c = input[i..].chars().next().unwrap();
                if is_bare_ident_cont(c) {
                    i += c.len_utf8();
                } else {
                    break;
                }
            }
            let word = &input[start..i];
            let kind = match word.to_ascii_lowercase().as_str() {
                "strict" => TokenKind::Strict,
                "graph" => TokenKind::Graph,
                "digraph" => TokenKind::Digraph,
                "subgraph" => TokenKind::Subgraph,
                "node" => TokenKind::Node,
                "edge" => TokenKind::Edge,
                _ => TokenKind::Ident(word.to_string()),
            };
            tokens.push(Token {
                kind,
                line: tok_line,
            });
            continue;
        }

        return Err(dot_err(
            tok_line,
            format!("unexpected character `{ch}` in DOT input"),
        ));
    }

    Ok(tokens)
}

#[derive(Clone)]
struct Scope {
    node_defaults: AttrMap,
    edge_defaults: AttrMap,
    graph_attrs: AttrMap,
    cluster_idx: Option<usize>,
    collected_nodes: Vec<usize>,
}

#[derive(Clone, Debug)]
struct NodeEndpoint {
    idx: usize,
    port: Option<String>,
    compass: Option<String>,
}

enum EdgeEndpoint {
    Nodes(Vec<NodeEndpoint>),
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
    is_directed: bool,
    strict: bool,
    nodes: Vec<DotNode>,
    node_map: HashMap<String, usize>,
    node_first_cluster: HashMap<usize, usize>,
    edges: Vec<DotEdge>,
    edge_dedup: HashMap<(usize, Option<String>, usize, Option<String>), usize>,
    clusters: Vec<DotCluster>,
    rank_groups: Vec<RankGroup>,
    scopes: Vec<Scope>,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn peek_n(&self, offset: usize) -> Option<&Token> {
        self.tokens.get(self.pos + offset)
    }

    fn last_line(&self) -> usize {
        self.tokens
            .get(self.pos)
            .or_else(|| self.tokens.last())
            .map_or(1, |t| t.line)
    }

    fn current_scope(&self) -> &Scope {
        self.scopes.last().expect("root scope always active")
    }

    fn current_scope_mut(&mut self) -> &mut Scope {
        self.scopes.last_mut().expect("root scope always active")
    }

    fn record_node_in_scopes(&mut self, idx: usize) {
        let top_cluster = self.scopes.iter().rev().find_map(|s| s.cluster_idx);
        if let Some(cid) = top_cluster
            && !self.node_first_cluster.contains_key(&idx)
        {
            self.node_first_cluster.insert(idx, cid);
            self.clusters[cid].node_indices.push(idx);
        }
        // Only record into the innermost active scope cleanly; nested scopes
        // also bubble to parent edge-subgraph endpoints if `{ ... } -> ...`.
        if let Some(scope) = self.scopes.last_mut()
            && !scope.collected_nodes.contains(&idx)
        {
            scope.collected_nodes.push(idx);
        }
    }

    fn get_or_create_node(
        &mut self,
        id: String,
        explicit_attrs: Option<&AttrMap>,
        line: usize,
    ) -> Result<usize> {
        let idx = if let Some(&idx) = self.node_map.get(&id) {
            if let Some(attrs) = explicit_attrs {
                for (k, v) in attrs {
                    self.nodes[idx].attrs.insert(k.clone(), v.clone());
                }
            }
            idx
        } else {
            if limits::is_active() {
                limits::charge_nodes_diagram("dot", Some(line), 1, "DOT node")?;
            } else if self.nodes.len() >= MAX_DOT_NODES {
                return Err(dot_err(
                    line,
                    format!("node count exceeds maximum supported limit ({MAX_DOT_NODES})"),
                ));
            }
            let mut attrs = self.current_scope().node_defaults.clone();
            if let Some(explicit) = explicit_attrs {
                for (k, v) in explicit {
                    attrs.insert(k.clone(), v.clone());
                }
            }
            let idx = self.nodes.len();
            self.node_map.insert(id.clone(), idx);
            self.nodes.push(DotNode { id, attrs });
            idx
        };
        self.record_node_in_scopes(idx);
        Ok(idx)
    }

    fn push_edge(
        &mut self,
        from: NodeEndpoint,
        to: NodeEndpoint,
        explicit_attrs: &AttrMap,
        line: usize,
    ) -> Result<()> {
        let mut attrs = self.current_scope().edge_defaults.clone();
        for (k, v) in explicit_attrs {
            attrs.insert(k.clone(), v.clone());
        }

        if self.strict {
            let (k_from, k_fp, k_to, k_tp) = if !self.is_directed && from.idx > to.idx {
                (to.idx, to.port.clone(), from.idx, from.port.clone())
            } else {
                (from.idx, from.port.clone(), to.idx, to.port.clone())
            };
            let key = (k_from, k_fp, k_to, k_tp);
            if let Some(&existing) = self.edge_dedup.get(&key) {
                for (k, v) in explicit_attrs {
                    self.edges[existing].attrs.insert(k.clone(), v.clone());
                }
                return Ok(());
            }
            if limits::is_active() {
                limits::charge_edges_diagram("dot", Some(line), 1, "DOT edge")?;
            } else if self.edges.len() >= MAX_DOT_EDGES {
                return Err(dot_err(
                    line,
                    format!("edge count exceeds maximum supported limit ({MAX_DOT_EDGES})"),
                ));
            }
            let idx = self.edges.len();
            self.edge_dedup.insert(key, idx);
            self.edges.push(DotEdge {
                from: from.idx,
                to: to.idx,
                from_port: from.port,
                from_compass: from.compass,
                to_port: to.port,
                to_compass: to.compass,
                attrs,
            });
            return Ok(());
        }

        if limits::is_active() {
            limits::charge_edges_diagram("dot", Some(line), 1, "DOT edge")?;
        } else if self.edges.len() >= MAX_DOT_EDGES {
            return Err(dot_err(
                line,
                format!("edge count exceeds maximum supported limit ({MAX_DOT_EDGES})"),
            ));
        }
        self.edges.push(DotEdge {
            from: from.idx,
            to: to.idx,
            from_port: from.port,
            from_compass: from.compass,
            to_port: to.port,
            to_compass: to.compass,
            attrs,
        });
        Ok(())
    }

    fn read_id_value(&mut self, allow_keywords: bool) -> Result<DotVal> {
        let tok = self
            .peek()
            .ok_or_else(|| dot_err(self.last_line(), "unexpected end of DOT input"))?
            .clone();
        match tok.kind {
            TokenKind::Quoted(mut raw) => {
                self.pos += 1;
                while matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Plus)) {
                    self.pos += 1;
                    let next = self
                        .peek()
                        .ok_or_else(|| dot_err(tok.line, "expected quoted string after `+`"))?;
                    if let TokenKind::Quoted(more) = &next.kind {
                        raw.push_str(more);
                        self.pos += 1;
                    } else {
                        return Err(dot_err(
                            next.line,
                            "string concatenation `+` requires a quoted string literal",
                        ));
                    }
                }
                Ok(DotVal::Text { raw, quoted: true })
            }
            TokenKind::Html(html) => {
                self.pos += 1;
                Ok(DotVal::Html(html))
            }
            TokenKind::Ident(s) | TokenKind::Number(s) => {
                self.pos += 1;
                Ok(DotVal::Text {
                    raw: s,
                    quoted: false,
                })
            }
            TokenKind::Strict if allow_keywords => {
                self.pos += 1;
                Ok(DotVal::Text {
                    raw: "strict".to_string(),
                    quoted: false,
                })
            }
            TokenKind::Graph if allow_keywords => {
                self.pos += 1;
                Ok(DotVal::Text {
                    raw: "graph".to_string(),
                    quoted: false,
                })
            }
            TokenKind::Digraph if allow_keywords => {
                self.pos += 1;
                Ok(DotVal::Text {
                    raw: "digraph".to_string(),
                    quoted: false,
                })
            }
            TokenKind::Subgraph if allow_keywords => {
                self.pos += 1;
                Ok(DotVal::Text {
                    raw: "subgraph".to_string(),
                    quoted: false,
                })
            }
            TokenKind::Node if allow_keywords => {
                self.pos += 1;
                Ok(DotVal::Text {
                    raw: "node".to_string(),
                    quoted: false,
                })
            }
            TokenKind::Edge if allow_keywords => {
                self.pos += 1;
                Ok(DotVal::Text {
                    raw: "edge".to_string(),
                    quoted: false,
                })
            }
            other => Err(dot_err(
                tok.line,
                format!("expected identifier or literal, found {other:?}"),
            )),
        }
    }

    fn is_id_start(tok: &Token, allow_keywords: bool) -> bool {
        match &tok.kind {
            TokenKind::Ident(_)
            | TokenKind::Number(_)
            | TokenKind::Quoted(_)
            | TokenKind::Html(_) => true,
            TokenKind::Strict
            | TokenKind::Graph
            | TokenKind::Digraph
            | TokenKind::Subgraph
            | TokenKind::Node
            | TokenKind::Edge => allow_keywords,
            _ => false,
        }
    }

    fn parse_attr_list(&mut self) -> Result<AttrMap> {
        let mut attrs = AttrMap::new();
        while matches!(self.peek().map(|t| &t.kind), Some(TokenKind::LBracket)) {
            let open_line = self.peek().unwrap().line;
            self.pos += 1;
            loop {
                match self.peek().map(|t| &t.kind) {
                    Some(TokenKind::RBracket) => {
                        self.pos += 1;
                        break;
                    }
                    Some(TokenKind::Semicolon | TokenKind::Comma) => {
                        self.pos += 1;
                    }
                    None => {
                        return Err(dot_err(open_line, "unterminated `[...]` attribute list"));
                    }
                    _ => {
                        let key_line = self.peek().unwrap().line;
                        let key = self
                            .read_id_value(true)?
                            .into_escaped_for_id()
                            .to_ascii_lowercase();
                        match self.peek() {
                            Some(t) if matches!(t.kind, TokenKind::Equal) => {
                                self.pos += 1;
                                let val = self.read_id_value(true)?;
                                attrs.insert(key, val);
                            }
                            Some(t) => {
                                return Err(dot_err(
                                    t.line,
                                    format!("expected `=` after attribute `{key}`"),
                                ));
                            }
                            None => {
                                return Err(dot_err(
                                    key_line,
                                    format!("expected `=` after attribute `{key}`"),
                                ));
                            }
                        }
                    }
                }
            }
        }
        Ok(attrs)
    }

    fn parse_port_part(&mut self) -> Result<(Option<String>, Option<String>)> {
        let Some(tok) = self.peek() else {
            return Ok((None, None));
        };
        if !matches!(tok.kind, TokenKind::Colon) {
            return Ok((None, None));
        }
        self.pos += 1;
        let first = self.read_id_value(true)?.into_escaped_for_id();
        if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Colon)) {
            self.pos += 1;
            let second = self.read_id_value(true)?.into_escaped_for_id();
            return Ok((Some(first), Some(normalize_compass(&second))));
        }
        Ok((Some(first), None))
    }

    fn parse_node_id(&mut self, attrs: Option<&AttrMap>) -> Result<NodeEndpoint> {
        let line = self.peek().map_or_else(|| self.last_line(), |t| t.line);
        let id = self.read_id_value(false)?.into_escaped_for_id();
        let (port, compass) = self.parse_port_part()?;
        let idx = self.get_or_create_node(id, attrs, line)?;
        Ok(NodeEndpoint { idx, port, compass })
    }

    fn is_edge_op(&self) -> bool {
        matches!(
            self.peek().map(|t| &t.kind),
            Some(TokenKind::DirectedEdge | TokenKind::UndirectedEdge)
        )
    }

    fn consume_edge_op(&mut self) -> Result<usize> {
        let tok = self
            .peek()
            .ok_or_else(|| dot_err(self.last_line(), "expected edge operator"))?
            .clone();
        match tok.kind {
            TokenKind::DirectedEdge => {
                if !self.is_directed {
                    return Err(dot_err(
                        tok.line,
                        "use `--` for edges in an undirected `graph`, not `->`",
                    ));
                }
                self.pos += 1;
                Ok(tok.line)
            }
            TokenKind::UndirectedEdge => {
                if self.is_directed {
                    return Err(dot_err(
                        tok.line,
                        "use `->` for edges in a `digraph`, not `--`",
                    ));
                }
                self.pos += 1;
                Ok(tok.line)
            }
            _ => Err(dot_err(tok.line, "expected edge operator")),
        }
    }

    fn parse_subgraph(&mut self, force_cluster: bool) -> Result<EdgeEndpoint> {
        let start_line = self.peek().map_or_else(|| self.last_line(), |t| t.line);
        if limits::is_active() {
            limits::check_nesting_diagram(
                "dot",
                Some(start_line),
                self.scopes.len(),
                "DOT subgraph",
            )?;
        } else if self.scopes.len() >= MAX_SUBGRAPH_DEPTH {
            return Err(dot_err(
                start_line,
                format!("subgraph nesting exceeds limit ({MAX_SUBGRAPH_DEPTH})"),
            ));
        }

        let mut sub_id: Option<String> = None;
        if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Subgraph)) {
            self.pos += 1;
            if let Some(next) = self.peek()
                && !matches!(next.kind, TokenKind::LBrace)
                && Self::is_id_start(next, false)
            {
                sub_id = Some(self.read_id_value(false)?.into_escaped_for_id());
            }
        }

        match self.peek() {
            Some(t) if matches!(t.kind, TokenKind::LBrace) => self.pos += 1,
            Some(t) => {
                return Err(dot_err(
                    t.line,
                    "expected `{` to begin subgraph statement block",
                ));
            }
            None => {
                return Err(dot_err(
                    start_line,
                    "expected `{` to begin subgraph statement block",
                ));
            }
        }

        let parent_scope = self.current_scope().clone();
        let parent_cluster = self.scopes.iter().rev().find_map(|s| s.cluster_idx);
        let initial_cluster = force_cluster
            || sub_id
                .as_deref()
                .is_some_and(|s| s.to_ascii_lowercase().starts_with("cluster"));
        let cluster_idx = if initial_cluster {
            let cid = self.clusters.len();
            self.clusters.push(DotCluster {
                id: sub_id
                    .clone()
                    .unwrap_or_else(|| format!("__anon_cluster_{cid}")),
                parent: parent_cluster,
                attrs: AttrMap::new(),
                node_indices: Vec::new(),
            });
            Some(cid)
        } else {
            None
        };

        self.scopes.push(Scope {
            node_defaults: parent_scope.node_defaults,
            edge_defaults: parent_scope.edge_defaults,
            graph_attrs: AttrMap::new(),
            cluster_idx,
            collected_nodes: Vec::new(),
        });

        self.parse_stmt_list()?;

        match self.peek() {
            Some(t) if matches!(t.kind, TokenKind::RBrace) => self.pos += 1,
            _ => {
                return Err(dot_err(start_line, "unclosed `{` in subgraph"));
            }
        }

        let finished = self.scopes.pop().expect("balanced subgraph scope");
        if let Some(cid) = finished.cluster_idx {
            self.clusters[cid].attrs = finished.graph_attrs.clone();
        } else if let Some(cluster_flag) = finished.graph_attrs.get("cluster")
            && cluster_flag.as_plain().eq_ignore_ascii_case("true")
        {
            // Support `cluster=true` without `cluster_*` prefix.
            let cid = self.clusters.len();
            let mut node_indices = Vec::new();
            for &ni in &finished.collected_nodes {
                if let std::collections::hash_map::Entry::Vacant(e) =
                    self.node_first_cluster.entry(ni)
                {
                    e.insert(cid);
                    node_indices.push(ni);
                }
            }
            self.clusters.push(DotCluster {
                id: sub_id.unwrap_or_else(|| format!("__cluster_{cid}")),
                parent: parent_cluster,
                attrs: finished.graph_attrs.clone(),
                node_indices,
            });
        }

        if let Some(rank_val) = finished.graph_attrs.get("rank")
            && let Some(kind) = parse_rank_kind(&rank_val.as_plain())
            && !finished.collected_nodes.is_empty()
        {
            self.rank_groups.push(RankGroup {
                kind,
                node_indices: finished.collected_nodes.clone(),
            });
        }

        let endpoints = finished
            .collected_nodes
            .iter()
            .map(|&idx| NodeEndpoint {
                idx,
                port: None,
                compass: None,
            })
            .collect();
        // Propagate nodes to parent scope so outer `{ { A } -> B }` works cleanly.
        for idx in finished.collected_nodes {
            if let Some(parent) = self.scopes.last_mut()
                && !parent.collected_nodes.contains(&idx)
            {
                parent.collected_nodes.push(idx);
            }
        }

        Ok(EdgeEndpoint::Nodes(endpoints))
    }

    fn parse_stmt_list(&mut self) -> Result<()> {
        while let Some(tok) = self.peek() {
            match tok.kind {
                TokenKind::RBrace => break,
                TokenKind::Semicolon | TokenKind::Comma => {
                    self.pos += 1;
                }
                _ => {
                    self.parse_stmt()?;
                }
            }
        }
        Ok(())
    }

    fn parse_stmt(&mut self) -> Result<()> {
        let tok = self
            .peek()
            .ok_or_else(|| dot_err(self.last_line(), "unexpected end of statement"))?
            .clone();

        match tok.kind {
            TokenKind::Node => {
                self.pos += 1;
                if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::LBracket)) {
                    let attrs = self.parse_attr_list()?;
                    for (k, v) in attrs {
                        self.current_scope_mut().node_defaults.insert(k, v);
                    }
                    return Ok(());
                }
                return Err(dot_err(
                    tok.line,
                    "expected `[...]` after `node` default attribute statement",
                ));
            }
            TokenKind::Edge => {
                self.pos += 1;
                if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::LBracket)) {
                    let attrs = self.parse_attr_list()?;
                    for (k, v) in attrs {
                        self.current_scope_mut().edge_defaults.insert(k, v);
                    }
                    return Ok(());
                }
                return Err(dot_err(
                    tok.line,
                    "expected `[...]` after `edge` default attribute statement",
                ));
            }
            TokenKind::Graph => {
                self.pos += 1;
                if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::LBracket)) {
                    let attrs = self.parse_attr_list()?;
                    for (k, v) in attrs {
                        self.current_scope_mut().graph_attrs.insert(k, v);
                    }
                    return Ok(());
                }
                return Err(dot_err(
                    tok.line,
                    "expected `[...]` after `graph` attribute statement",
                ));
            }
            TokenKind::Subgraph | TokenKind::LBrace => {
                let lhs = self.parse_subgraph(false)?;
                if self.is_edge_op() {
                    return self.parse_edge_chain(lhs);
                }
                return Ok(());
            }
            _ => {}
        }

        // Check `ID = ID` graph-level attribute statement BEFORE consuming as node_id
        if Self::is_id_start(&tok, false) {
            // Quoted + Quoted = val is rare, handle standard `ID = ID` first:
            if matches!(self.peek_n(1).map(|t| &t.kind), Some(TokenKind::Equal)) {
                let key = self
                    .read_id_value(false)?
                    .into_escaped_for_id()
                    .to_ascii_lowercase();
                self.pos += 1; // skip `=`
                let val = self.read_id_value(true)?;
                self.current_scope_mut().graph_attrs.insert(key, val);
                return Ok(());
            }

            // Otherwise node statement or edge statement starting with node_id
            // Parse ID + optional `:port[:compass]`, look ahead for edge op or attr list.
            let line = tok.line;
            let node_id = self.read_id_value(false)?.into_escaped_for_id();
            // Handle edge case `"k1" + "k2" = val`
            if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Equal)) {
                self.pos += 1;
                let val = self.read_id_value(true)?;
                self.current_scope_mut()
                    .graph_attrs
                    .insert(node_id.to_ascii_lowercase(), val);
                return Ok(());
            }
            let (port, compass) = self.parse_port_part()?;
            if self.is_edge_op() {
                let idx = self.get_or_create_node(node_id, None, line)?;
                let lhs = EdgeEndpoint::Nodes(vec![NodeEndpoint { idx, port, compass }]);
                return self.parse_edge_chain(lhs);
            }

            let attrs = if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::LBracket)) {
                Some(self.parse_attr_list()?)
            } else {
                None
            };
            self.get_or_create_node(node_id, attrs.as_ref(), line)?;
            return Ok(());
        }

        Err(dot_err(
            tok.line,
            format!("unexpected token {:?} in statement", tok.kind),
        ))
    }

    fn parse_edge_chain(&mut self, first: EdgeEndpoint) -> Result<()> {
        let mut chain = vec![first];
        let mut edge_line = self.last_line();
        while self.is_edge_op() {
            edge_line = self.consume_edge_op()?;
            let rhs = if matches!(
                self.peek().map(|t| &t.kind),
                Some(TokenKind::Subgraph | TokenKind::LBrace)
            ) {
                self.parse_subgraph(false)?
            } else {
                let ep = self.parse_node_id(None)?;
                EdgeEndpoint::Nodes(vec![ep])
            };
            chain.push(rhs);
        }

        let attrs = if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::LBracket)) {
            self.parse_attr_list()?
        } else {
            AttrMap::new()
        };

        for pair in chain.windows(2) {
            let EdgeEndpoint::Nodes(left) = &pair[0];
            let EdgeEndpoint::Nodes(right) = &pair[1];
            for src in left {
                for dst in right {
                    self.push_edge(src.clone(), dst.clone(), &attrs, edge_line)?;
                }
            }
        }
        Ok(())
    }
}

fn normalize_compass(s: &str) -> String {
    s.trim().to_ascii_lowercase()
}

pub(crate) fn is_compass_pt(s: &str) -> bool {
    matches!(
        s.trim().to_ascii_lowercase().as_str(),
        "n" | "ne" | "e" | "se" | "s" | "sw" | "w" | "nw" | "c" | "_"
    )
}

fn parse_rank_kind(s: &str) -> Option<RankKind> {
    match s.trim().to_ascii_lowercase().as_str() {
        "same" => Some(RankKind::Same),
        "min" => Some(RankKind::Min),
        "source" => Some(RankKind::Source),
        "max" => Some(RankKind::Max),
        "sink" => Some(RankKind::Sink),
        _ => None,
    }
}

pub(crate) fn parse_dot(source: &str) -> Result<DotGraph> {
    let tokens = tokenize(source)?;
    if tokens.is_empty() {
        return Err(Error::Dot {
            line: None,
            message: "DOT source is empty".to_string(),
        });
    }

    let mut parser = Parser {
        tokens: &tokens,
        pos: 0,
        is_directed: true,
        strict: false,
        nodes: Vec::new(),
        node_map: HashMap::new(),
        node_first_cluster: HashMap::new(),
        edges: Vec::new(),
        edge_dedup: HashMap::new(),
        clusters: Vec::new(),
        rank_groups: Vec::new(),
        scopes: vec![Scope {
            node_defaults: AttrMap::new(),
            edge_defaults: AttrMap::new(),
            graph_attrs: AttrMap::new(),
            cluster_idx: None,
            collected_nodes: Vec::new(),
        }],
    };

    if matches!(parser.peek().map(|t| &t.kind), Some(TokenKind::Strict)) {
        parser.strict = true;
        parser.pos += 1;
    }

    let header = parser
        .peek()
        .ok_or_else(|| {
            super::super::diag::Diag::dot(
                super::super::error_codes::ErrorCode::SyntaxError,
                Some(1),
                "expected `graph` or `digraph` header",
            )
            .with_suggestion("begin DOT input with `digraph G { ... }` or `graph G { ... }`")
            .into_tagged_error()
        })?
        .clone();
    match header.kind {
        TokenKind::Digraph => {
            parser.is_directed = true;
            parser.pos += 1;
        }
        TokenKind::Graph => {
            parser.is_directed = false;
            parser.pos += 1;
        }
        _ => {
            return Err(dot_err(
                header.line,
                "DOT diagram must begin with `[strict] digraph` or `[strict] graph`",
            ));
        }
    }

    let name = if let Some(next) = parser.peek()
        && !matches!(next.kind, TokenKind::LBrace)
        && Parser::is_id_start(next, false)
    {
        Some(parser.read_id_value(false)?.into_escaped_for_id())
    } else {
        None
    };

    match parser.peek() {
        Some(t) if matches!(t.kind, TokenKind::LBrace) => parser.pos += 1,
        Some(t) => {
            return Err(dot_err(
                t.line,
                format!("expected `{{` after graph header, found {:?}", t.kind),
            ));
        }
        None => {
            return Err(dot_err(header.line, "expected `{` after graph header"));
        }
    }

    parser.parse_stmt_list()?;

    match parser.peek() {
        Some(t) if matches!(t.kind, TokenKind::RBrace) => parser.pos += 1,
        _ => {
            return Err(dot_err(
                header.line,
                "unclosed `{` at top level of DOT graph",
            ));
        }
    }

    // Consume any optional trailing semicolons after closing `}`.
    while matches!(parser.peek().map(|t| &t.kind), Some(TokenKind::Semicolon)) {
        parser.pos += 1;
    }

    if let Some(extra) = parser.peek() {
        return Err(dot_err(
            extra.line,
            "unexpected tokens after closing `}` (multiple graphs in one DOT input are not supported)",
        ));
    }

    let root = parser.scopes.pop().expect("root scope");
    Ok(DotGraph {
        name,
        is_directed: parser.is_directed,
        strict: parser.strict,
        graph_attrs: root.graph_attrs,
        nodes: parser.nodes,
        edges: parser.edges,
        clusters: parser.clusters,
        rank_groups: parser.rank_groups,
    })
}
