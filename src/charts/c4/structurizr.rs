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

//! Structurizr DSL subset front-end parser (`workspace { model { ... } views { ... } }`)
//! lowering into [`ParsedC4Diagram`].

use std::collections::{HashMap, HashSet};

use super::super::diagram::ClickLink;
use super::super::diagram::c4::{
    C4Boundary, C4BoundaryKind, C4DiagramKind, C4Element, C4ElementKind, C4Endpoint,
    C4RelDirection, C4Relation, C4StyleOverride, ParsedC4Diagram,
};
use super::super::error::Result;
use super::super::layout::LayoutDirection;
use super::super::limits;
use super::macro_common::{c4_err, c4_tagged_err, parse_c4_color, parse_c4_shape, split_tags};

// ── Tokenizer ─────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq, Eq)]
enum TokKind {
    Ident(String),
    Str(String),
    Eq,
    Arrow,
    LBrace,
    RBrace,
    Semi,
    Newline,
}

#[derive(Clone, Debug)]
struct Token {
    kind: TokKind,
    line: usize,
}

fn is_hex_color_token(chars: &[char], idx: usize) -> bool {
    if idx >= chars.len() || chars[idx] != '#' {
        return false;
    }
    let mut len = 0usize;
    while idx + 1 + len < chars.len() && chars[idx + 1 + len].is_ascii_hexdigit() {
        len += 1;
    }
    let after = idx + 1 + len;
    let delim_ok = after >= chars.len()
        || chars[after].is_whitespace()
        || matches!(chars[after], '{' | '}' | ';');
    delim_ok && matches!(len, 3 | 4 | 6 | 8)
}

fn tokenize(source: &str) -> Result<Vec<Token>> {
    let chars: Vec<char> = source.chars().collect();
    let n = chars.len();
    let mut tokens = Vec::new();
    let mut i = 0usize;
    let mut line = 1usize;

    while i < n {
        let ch = chars[i];
        if ch == '\u{feff}' {
            i += 1;
            continue;
        }
        if ch == '\r' {
            i += 1;
            continue;
        }
        if ch == '\n' {
            tokens.push(Token {
                kind: TokKind::Newline,
                line,
            });
            line += 1;
            i += 1;
            continue;
        }
        if ch.is_whitespace() {
            i += 1;
            continue;
        }
        // Line comment `// ...`
        if ch == '/' && i + 1 < n && chars[i + 1] == '/' {
            i += 2;
            while i < n && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        // Block comment `/* ... */`
        if ch == '/' && i + 1 < n && chars[i + 1] == '*' {
            let start_line = line;
            i += 2;
            let mut closed = false;
            while i < n {
                if chars[i] == '\n' {
                    line += 1;
                    i += 1;
                    continue;
                }
                if chars[i] == '*' && i + 1 < n && chars[i + 1] == '/' {
                    i += 2;
                    closed = true;
                    break;
                }
                i += 1;
            }
            if !closed {
                return Err(c4_err(
                    Some(start_line),
                    "syntax_error",
                    "unterminated `/* ... */` block comment in Structurizr DSL",
                    Some("add closing `*/`".to_string()),
                ));
            }
            continue;
        }
        // `#` line comment (unless it's a hex color like `#08427b`)
        if ch == '#' && !is_hex_color_token(&chars, i) {
            i += 1;
            while i < n && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if ch == '{' {
            tokens.push(Token {
                kind: TokKind::LBrace,
                line,
            });
            i += 1;
            continue;
        }
        if ch == '}' {
            tokens.push(Token {
                kind: TokKind::RBrace,
                line,
            });
            i += 1;
            continue;
        }
        if ch == '=' {
            tokens.push(Token {
                kind: TokKind::Eq,
                line,
            });
            i += 1;
            continue;
        }
        if ch == ';' {
            tokens.push(Token {
                kind: TokKind::Semi,
                line,
            });
            i += 1;
            continue;
        }
        if ch == '-' && i + 1 < n && chars[i + 1] == '>' {
            tokens.push(Token {
                kind: TokKind::Arrow,
                line,
            });
            i += 2;
            continue;
        }
        if ch == '"' || ch == '\'' {
            let q = ch;
            let start_line = line;
            i += 1;
            let mut s = String::new();
            let mut closed = false;
            while i < n {
                let c = chars[i];
                if c == '\\' && i + 1 < n {
                    let next = chars[i + 1];
                    match next {
                        'n' => s.push('\n'),
                        't' => s.push('\t'),
                        'r' => {}
                        _ => s.push(next),
                    }
                    i += 2;
                    continue;
                }
                if c == '\n' {
                    line += 1;
                }
                if c == q {
                    closed = true;
                    i += 1;
                    break;
                }
                s.push(c);
                i += 1;
            }
            if !closed {
                return Err(c4_err(
                    Some(start_line),
                    "syntax_error",
                    "unterminated quoted string in Structurizr DSL",
                    Some(format!("add closing `{q}` quote")),
                ));
            }
            tokens.push(Token {
                kind: TokKind::Str(s),
                line: start_line,
            });
            continue;
        }

        // Word / identifier / `#hex`
        let start_line = line;
        let mut word = String::new();
        while i < n {
            let c = chars[i];
            if c.is_whitespace() || matches!(c, '{' | '}' | '=' | ';' | '"' | '\'') {
                break;
            }
            if c == '-' && i + 1 < n && chars[i + 1] == '>' {
                break;
            }
            if c == '/' && i + 1 < n && (chars[i + 1] == '/' || chars[i + 1] == '*') {
                break;
            }
            word.push(c);
            i += 1;
        }
        tokens.push(Token {
            kind: TokKind::Ident(word),
            line: start_line,
        });
    }

    Ok(tokens)
}

// ── AST Structures ────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ModelKind {
    Person,
    SoftwareSystem,
    Container,
    Component,
    DeploymentEnvironment,
    DeploymentNode,
    InfrastructureNode,
    ContainerInstance,
    SoftwareSystemInstance,
}

impl ModelKind {
    fn from_kw(kw: &str) -> Option<Self> {
        match kw.to_ascii_lowercase().as_str() {
            "person" => Some(Self::Person),
            "softwaresystem" => Some(Self::SoftwareSystem),
            "container" => Some(Self::Container),
            "component" => Some(Self::Component),
            "deploymentenvironment" => Some(Self::DeploymentEnvironment),
            "deploymentnode" => Some(Self::DeploymentNode),
            "infrastructurenode" => Some(Self::InfrastructureNode),
            "containerinstance" => Some(Self::ContainerInstance),
            "softwaresysteminstance" => Some(Self::SoftwareSystemInstance),
            _ => None,
        }
    }

    fn base_tag(self) -> &'static str {
        match self {
            Self::Person => "person",
            Self::SoftwareSystem => "software system",
            Self::Container => "container",
            Self::Component => "component",
            Self::DeploymentEnvironment => "deployment environment",
            Self::DeploymentNode => "deployment node",
            Self::InfrastructureNode => "infrastructure node",
            Self::ContainerInstance => "container instance",
            Self::SoftwareSystemInstance => "software system instance",
        }
    }
}

#[derive(Clone, Debug)]
struct ModelGroup {
    name: String,
    is_enterprise: bool,
    parent_group: Option<usize>,
    parent_element: Option<usize>,
}

#[derive(Clone, Debug)]
struct ModelElement {
    local_id: String,
    fqn: String,
    kind: ModelKind,
    name: String,
    description: Option<String>,
    technology: Option<String>,
    tags: Vec<String>,
    url: Option<String>,
    parent_element: Option<usize>,
    group: Option<usize>,
    env: Option<usize>,
    instance_target: Option<String>,
}

#[derive(Clone, Debug)]
struct RawRel {
    line: usize,
    scope_element: Option<usize>,
    scope_env: Option<usize>,
    from_ref: String,
    to_ref: String,
    description: String,
    technology: Option<String>,
    tags: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ViewKind {
    SystemLandscape,
    SystemContext,
    Container,
    Component,
    Deployment,
    Dynamic,
}

#[derive(Clone, Debug)]
struct ViewSpec {
    line: usize,
    kind: ViewKind,
    target_ref: Option<String>,
    env_ref: Option<String>,
    title: Option<String>,
    description: Option<String>,
    include_all: bool,
    includes: Vec<String>,
    excludes: Vec<String>,
    direction: LayoutDirection,
    is_default: bool,
    dynamic_rels: Vec<RawRel>,
}

#[derive(Clone, Debug)]
struct ElementStyleRule {
    tag: String,
    style: C4StyleOverride,
}

#[derive(Clone, Debug)]
struct RelStyleRule {
    tag: String,
    style: C4StyleOverride,
}

struct WorkspaceAst {
    title: Option<String>,
    description: Option<String>,
    hierarchical_ids: bool,
    implied_relationships: bool,
    constants: HashMap<String, String>,
    groups: Vec<ModelGroup>,
    elements: Vec<ModelElement>,
    rels: Vec<RawRel>,
    views: Vec<ViewSpec>,
    element_styles: Vec<ElementStyleRule>,
    rel_styles: Vec<RelStyleRule>,
}

impl WorkspaceAst {
    fn new() -> Self {
        Self {
            title: None,
            description: None,
            hierarchical_ids: false,
            implied_relationships: true,
            constants: HashMap::new(),
            groups: Vec::new(),
            elements: Vec::new(),
            rels: Vec::new(),
            views: Vec::new(),
            element_styles: Vec::new(),
            rel_styles: Vec::new(),
        }
    }

    fn expand_constants(&self, raw: &str) -> String {
        if !raw.contains("${") || self.constants.is_empty() {
            return raw.to_string();
        }
        let mut out = raw.to_string();
        for (k, v) in &self.constants {
            let pat = format!("${{{k}}}");
            if out.contains(&pat) {
                out = out.replace(&pat, v);
            }
        }
        out
    }

    fn resolve_ref(
        &self,
        raw_ref: &str,
        scope_element: Option<usize>,
        scope_env: Option<usize>,
    ) -> Option<usize> {
        let r = raw_ref.trim();
        if r.eq_ignore_ascii_case("this") {
            return scope_element;
        }

        // 1. Exact FQN match
        if let Some(idx) = self.elements.iter().position(|e| e.fqn == r) {
            return Some(idx);
        }

        // 2. Scoped relative lookup (walk up from scope_element)
        let mut cur = scope_element;
        let mut guard = 0usize;
        while let Some(el_idx) = cur {
            let prefix = &self.elements[el_idx].fqn;
            let candidate = format!("{prefix}.{r}");
            if let Some(found) = self.elements.iter().position(|e| e.fqn == candidate) {
                return Some(found);
            }
            cur = self.elements[el_idx].parent_element;
            guard += 1;
            if guard > self.elements.len() {
                break;
            }
        }

        // 3. Deployment environment scoped match
        if let Some(env_idx) = scope_env {
            let env_prefix = &self.elements[env_idx].fqn;
            let candidate = format!("{env_prefix}.{r}");
            if let Some(found) = self.elements.iter().position(|e| e.fqn == candidate) {
                return Some(found);
            }
            if let Some(found) = self
                .elements
                .iter()
                .position(|e| e.env == Some(env_idx) && e.local_id == r)
            {
                return Some(found);
            }
        }

        // 4. Local ID match (always allowed when non-hierarchical, or if unique)
        let matches: Vec<usize> = self
            .elements
            .iter()
            .enumerate()
            .filter(|(_, e)| e.local_id == r)
            .map(|(i, _)| i)
            .collect();
        if matches.len() == 1 || (!self.hierarchical_ids && !matches.is_empty()) {
            return Some(matches[0]);
        }

        // 5. Dotted suffix match (when enterprise/env prefixes were omitted or added)
        let suffix = format!(".{r}");
        let suffix_matches: Vec<usize> = self
            .elements
            .iter()
            .enumerate()
            .filter(|(_, e)| e.fqn.ends_with(&suffix))
            .map(|(i, _)| i)
            .collect();
        if suffix_matches.len() == 1 {
            return Some(suffix_matches[0]);
        }

        None
    }
}

// ── Recursive Descent Parser ──────────────────────────────────────────────────

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    ast: WorkspaceAst,
    auto_id_seq: usize,
}

impl Parser {
    fn new(tokens: Vec<Token>) -> Self {
        Self {
            tokens,
            pos: 0,
            ast: WorkspaceAst::new(),
            auto_id_seq: 0,
        }
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn skip_separators(&mut self) {
        while let Some(tok) = self.peek() {
            if matches!(tok.kind, TokKind::Newline | TokKind::Semi) {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn last_line(&self) -> usize {
        self.tokens.last().map_or(1, |t| t.line)
    }

    /// Reads tokens of one logical statement up to newline, `;`, `{`, or `}`.
    fn read_stmt_head(&mut self) -> (usize, Vec<Token>, bool) {
        let start_line = self.peek().map_or_else(|| self.last_line(), |t| t.line);
        let mut out = Vec::new();
        let mut opens_block = false;
        while let Some(tok) = self.peek() {
            match tok.kind {
                TokKind::Newline | TokKind::Semi => {
                    self.pos += 1;
                    break;
                }
                TokKind::LBrace => {
                    opens_block = true;
                    self.pos += 1;
                    break;
                }
                TokKind::RBrace => {
                    break;
                }
                _ => {
                    out.push(tok.clone());
                    self.pos += 1;
                }
            }
        }
        // Handle `{` placed on the very next line after statement args (rare, but valid).
        if !opens_block && !out.is_empty() {
            let save = self.pos;
            while let Some(tok) = self.peek() {
                if tok.kind == TokKind::Newline {
                    self.pos += 1;
                } else {
                    break;
                }
            }
            if let Some(tok) = self.peek()
                && tok.kind == TokKind::LBrace
            {
                opens_block = true;
                self.pos += 1;
            } else {
                self.pos = save;
            }
        }
        (start_line, out, opens_block)
    }

    fn skip_braced_block(&mut self, open_line: usize) -> Result<()> {
        let mut depth = 1usize;
        limits::check_nesting_diagram("c4", Some(open_line), depth, "Structurizr block")?;
        while let Some(tok) = self.peek() {
            let line = tok.line;
            match tok.kind {
                TokKind::LBrace => {
                    depth += 1;
                    self.pos += 1;
                    limits::check_nesting_diagram("c4", Some(line), depth, "Structurizr block")?;
                }
                TokKind::RBrace => {
                    depth -= 1;
                    self.pos += 1;
                    if depth == 0 {
                        return Ok(());
                    }
                }
                _ => self.pos += 1,
            }
        }
        Err(c4_err(
            Some(open_line),
            "unbalanced_brace",
            "unclosed `{` block in Structurizr DSL",
            Some("add a matching `}`".to_string()),
        ))
    }

    fn tok_text(&self, tok: &Token) -> String {
        match &tok.kind {
            TokKind::Ident(s) | TokKind::Str(s) => self.ast.expand_constants(s),
            TokKind::Eq => "=".to_string(),
            TokKind::Arrow => "->".to_string(),
            _ => String::new(),
        }
    }

    fn handle_directive(&mut self, line: usize, stmt: &[Token], opens_block: bool) -> Result<()> {
        let kw = self.tok_text(&stmt[0]).to_ascii_lowercase();
        match kw.as_str() {
            "!include" | "!include_many" | "!include_once" => {
                let target = stmt.get(1).map(|t| self.tok_text(t)).unwrap_or_default();
                Err(c4_tagged_err(
                    Some(line),
                    super::super::error_codes::ErrorCode::UnsafeInclude,
                    super::super::error_codes::FeatureTag::C4UnsafeInclude,
                    format!("Structurizr `!include {target}` is forbidden"),
                    Some(
                        "inline model and view definitions directly inside the workspace (local files and URLs are never read)"
                            .to_string(),
                    ),
                ))
            }
            "!plugin" | "!script" => Err(c4_tagged_err(
                Some(line),
                super::super::error_codes::ErrorCode::UnsupportedSyntax,
                super::super::error_codes::FeatureTag::C4UnsupportedSyntax,
                format!("Structurizr `{kw}` is outside the supported static subset"),
                Some(
                    "remove dynamic plugin/script blocks and use static model/view declarations"
                        .to_string(),
                ),
            )),
            "!identifiers" => {
                if let Some(mode) = stmt.get(1).map(|t| self.tok_text(t).to_ascii_lowercase()) {
                    match mode.as_str() {
                        "hierarchical" => self.ast.hierarchical_ids = true,
                        "flat" => self.ast.hierarchical_ids = false,
                        other => {
                            return Err(c4_err(
                                Some(line),
                                "syntax_error",
                                format!("invalid `!identifiers` mode `{other}`"),
                                Some(
                                    "use `!identifiers hierarchical` or `!identifiers flat`"
                                        .to_string(),
                                ),
                            ));
                        }
                    }
                }
                if opens_block {
                    self.skip_braced_block(line)?;
                }
                Ok(())
            }
            "!impliedrelationships" => {
                if let Some(val) = stmt.get(1).map(|t| self.tok_text(t).to_ascii_lowercase()) {
                    self.ast.implied_relationships = val != "false";
                }
                if opens_block {
                    self.skip_braced_block(line)?;
                }
                Ok(())
            }
            "!constant" | "!const" => {
                if let (Some(k), Some(v)) = (stmt.get(1), stmt.get(2)) {
                    self.ast
                        .constants
                        .insert(self.tok_text(k), self.tok_text(v));
                }
                if opens_block {
                    self.skip_braced_block(line)?;
                }
                Ok(())
            }
            "!docs" | "!adrs" => {
                if opens_block {
                    self.skip_braced_block(line)?;
                }
                Ok(())
            }
            _ => {
                if opens_block {
                    self.skip_braced_block(line)?;
                }
                Ok(())
            }
        }
    }

    fn parse_workspace(&mut self) -> Result<()> {
        self.skip_separators();
        let mut saw_workspace = false;
        while let Some(tok) = self.peek().cloned() {
            if tok.kind == TokKind::RBrace {
                return Err(c4_err(
                    Some(tok.line),
                    "unbalanced_brace",
                    "unexpected `}` at top level",
                    Some("check matching `{` and `}` braces".to_string()),
                ));
            }
            let (line, stmt, opens_block) = self.read_stmt_head();
            if stmt.is_empty() {
                self.skip_separators();
                continue;
            }
            let first = self.tok_text(&stmt[0]);
            if first.starts_with('!') {
                self.handle_directive(line, &stmt, opens_block)?;
                self.skip_separators();
                continue;
            }
            if first.eq_ignore_ascii_case("workspace") {
                saw_workspace = true;
                if stmt
                    .get(1)
                    .is_some_and(|t| self.tok_text(t).eq_ignore_ascii_case("extends"))
                {
                    return Err(c4_tagged_err(
                        Some(line),
                        super::super::error_codes::ErrorCode::UnsafeInclude,
                        super::super::error_codes::FeatureTag::C4UnsafeInclude,
                        "`workspace extends ...` external inheritance is forbidden",
                        Some("declare the full workspace inline without external file/URL references".to_string()),
                    ));
                }
                if let Some(t) = stmt.get(1) {
                    let name = self.tok_text(t);
                    if !name.is_empty() {
                        self.ast.title = Some(name);
                    }
                }
                if let Some(t) = stmt.get(2) {
                    let desc = self.tok_text(t);
                    if !desc.is_empty() {
                        self.ast.description = Some(desc);
                    }
                }
                if !opens_block {
                    return Err(c4_err(
                        Some(line),
                        "syntax_error",
                        "`workspace` must open a `{ ... }` block",
                        Some("write `workspace \"Name\" { model { ... } }`".to_string()),
                    ));
                }
                self.parse_workspace_body(line)?;
                self.skip_separators();
                continue;
            }

            return Err(c4_err(
                Some(line),
                "syntax_error",
                format!("expected `workspace`, found `{first}`"),
                Some(
                    "wrap Structurizr DSL inside `workspace { model { ... } views { ... } }`"
                        .to_string(),
                ),
            ));
        }
        if !saw_workspace {
            return Err(c4_err(
                None,
                "syntax_error",
                "missing `workspace { ... }` block in Structurizr DSL",
                Some("start with `workspace { model { ... } }`".to_string()),
            ));
        }
        Ok(())
    }

    fn parse_workspace_body(&mut self, open_line: usize) -> Result<()> {
        loop {
            self.skip_separators();
            let Some(tok) = self.peek().cloned() else {
                return Err(c4_err(
                    Some(open_line),
                    "unbalanced_brace",
                    "unclosed `workspace {` block: missing `}`",
                    Some("add closing `}` at the end of the workspace".to_string()),
                ));
            };
            if tok.kind == TokKind::RBrace {
                self.pos += 1;
                return Ok(());
            }
            let (line, stmt, opens_block) = self.read_stmt_head();
            if stmt.is_empty() {
                continue;
            }
            let kw = self.tok_text(&stmt[0]).to_ascii_lowercase();
            if kw.starts_with('!') {
                self.handle_directive(line, &stmt, opens_block)?;
                continue;
            }
            match kw.as_str() {
                "name" => {
                    if let Some(v) = stmt.get(1) {
                        self.ast.title = Some(self.tok_text(v));
                    }
                    if opens_block {
                        self.skip_braced_block(line)?;
                    }
                }
                "description" => {
                    if let Some(v) = stmt.get(1) {
                        self.ast.description = Some(self.tok_text(v));
                    }
                    if opens_block {
                        self.skip_braced_block(line)?;
                    }
                }
                "model" => {
                    if !opens_block {
                        return Err(c4_err(
                            Some(line),
                            "syntax_error",
                            "`model` must open a `{ ... }` block",
                            Some("write `model { ... }`".to_string()),
                        ));
                    }
                    self.parse_model_block(line, None, None, None, 0)?;
                }
                "views" => {
                    if !opens_block {
                        return Err(c4_err(
                            Some(line),
                            "syntax_error",
                            "`views` must open a `{ ... }` block",
                            Some("write `views { ... }`".to_string()),
                        ));
                    }
                    self.parse_views_block(line)?;
                }
                "properties" | "configuration" | "themes" => {
                    if opens_block {
                        self.skip_braced_block(line)?;
                    }
                }
                _ => {
                    return Err(c4_tagged_err(
                        Some(line),
                        super::super::error_codes::ErrorCode::UnsupportedSyntax,
                        super::super::error_codes::FeatureTag::C4UnsupportedSyntax,
                        format!("unsupported workspace directive `{}`", self.tok_text(&stmt[0])),
                        Some("place elements inside `model { ... }` and views inside `views { ... }`".to_string()),
                    ));
                }
            }
        }
    }

    fn make_auto_id(&mut self, name: &str) -> String {
        let mut slug = String::new();
        for ch in name.chars() {
            if ch.is_ascii_alphanumeric() {
                slug.push(ch.to_ascii_lowercase());
            } else if (ch.is_whitespace() || ch == '-' || ch == '_') && !slug.ends_with('_') {
                slug.push('_');
            }
        }
        let slug = slug.trim_matches('_').to_string();
        self.auto_id_seq += 1;
        if slug.is_empty() {
            format!("el_{}", self.auto_id_seq)
        } else {
            format!("{slug}_{}", self.auto_id_seq)
        }
    }

    fn parse_model_block(
        &mut self,
        open_line: usize,
        scope_el: Option<usize>,
        scope_group: Option<usize>,
        scope_env: Option<usize>,
        depth: usize,
    ) -> Result<()> {
        limits::check_nesting_diagram("c4", Some(open_line), depth, "Structurizr block")?;
        loop {
            self.skip_separators();
            let Some(tok) = self.peek().cloned() else {
                return Err(c4_err(
                    Some(open_line),
                    "unbalanced_brace",
                    "unclosed `{` in Structurizr `model`",
                    Some("add a matching `}`".to_string()),
                ));
            };
            if tok.kind == TokKind::RBrace {
                self.pos += 1;
                return Ok(());
            }
            let (line, stmt, opens_block) = self.read_stmt_head();
            if stmt.is_empty() {
                continue;
            }
            let first = self.tok_text(&stmt[0]);
            let first_lower = first.to_ascii_lowercase();

            if first.starts_with('!') {
                self.handle_directive(line, &stmt, opens_block)?;
                continue;
            }

            // Inside an element block: metadata properties (`description`, `technology`, `tags`, `url`, `properties`)
            if let Some(el_idx) = scope_el {
                match first_lower.as_str() {
                    "description" => {
                        if let Some(v) = stmt.get(1) {
                            self.ast.elements[el_idx].description = Some(self.tok_text(v));
                        }
                        if opens_block {
                            self.skip_braced_block(line)?;
                        }
                        continue;
                    }
                    "technology" => {
                        if let Some(v) = stmt.get(1) {
                            self.ast.elements[el_idx].technology = Some(self.tok_text(v));
                        }
                        if opens_block {
                            self.skip_braced_block(line)?;
                        }
                        continue;
                    }
                    "tags" => {
                        for arg in &stmt[1..] {
                            let tag_str = self.tok_text(arg);
                            self.ast.elements[el_idx].tags.extend(split_tags(&tag_str));
                        }
                        if opens_block {
                            self.skip_braced_block(line)?;
                        }
                        continue;
                    }
                    "url" => {
                        if let Some(v) = stmt.get(1) {
                            self.ast.elements[el_idx].url = Some(self.tok_text(v));
                        }
                        if opens_block {
                            self.skip_braced_block(line)?;
                        }
                        continue;
                    }
                    "properties" | "perspectives" => {
                        if opens_block {
                            self.skip_braced_block(line)?;
                        }
                        continue;
                    }
                    _ => {}
                }
            }

            // Relationship: `from -> to [desc] [tech] [tags] [{ ... }]`
            if stmt.len() >= 3 && stmt[1].kind == TokKind::Arrow {
                let from_ref = self.tok_text(&stmt[0]);
                let to_ref = self.tok_text(&stmt[2]);
                let mut description = stmt.get(3).map(|t| self.tok_text(t)).unwrap_or_default();
                let mut technology = stmt
                    .get(4)
                    .map(|t| self.tok_text(t))
                    .filter(|s| !s.is_empty());
                let mut tags = stmt
                    .get(5)
                    .map(|t| split_tags(&self.tok_text(t)))
                    .unwrap_or_default();
                if opens_block {
                    self.parse_rel_body(line, &mut description, &mut technology, &mut tags)?;
                }
                limits::charge_edges_diagram("c4", Some(line), 1, "C4 relationship")?;
                self.ast.rels.push(RawRel {
                    line,
                    scope_element: scope_el,
                    scope_env,
                    from_ref,
                    to_ref,
                    description,
                    technology,
                    tags,
                });
                continue;
            }

            // `enterprise [name] { ... }`
            if first_lower == "enterprise" {
                if !opens_block {
                    return Err(c4_err(
                        Some(line),
                        "syntax_error",
                        "`enterprise` requires a `{ ... }` block",
                        Some("write `enterprise \"Org\" { ... }`".to_string()),
                    ));
                }
                let name = stmt
                    .get(1)
                    .map(|t| self.tok_text(t))
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "Enterprise".to_string());
                limits::charge_nodes_diagram("c4", Some(line), 1, "C4 element")?;
                let g_idx = self.ast.groups.len();
                self.ast.groups.push(ModelGroup {
                    name,
                    is_enterprise: true,
                    parent_group: scope_group,
                    parent_element: scope_el,
                });
                self.parse_model_block(line, scope_el, Some(g_idx), scope_env, depth + 1)?;
                continue;
            }

            // `group "Name" { ... }`
            if first_lower == "group" {
                if !opens_block {
                    return Err(c4_err(
                        Some(line),
                        "syntax_error",
                        "`group` requires a `{ ... }` block",
                        Some("write `group \"Group Name\" { ... }`".to_string()),
                    ));
                }
                let name = stmt
                    .get(1)
                    .map(|t| self.tok_text(t))
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "Group".to_string());
                limits::charge_nodes_diagram("c4", Some(line), 1, "C4 element")?;
                let g_idx = self.ast.groups.len();
                self.ast.groups.push(ModelGroup {
                    name,
                    is_enterprise: false,
                    parent_group: scope_group,
                    parent_element: scope_el,
                });
                self.parse_model_block(line, scope_el, Some(g_idx), scope_env, depth + 1)?;
                continue;
            }

            // Element declaration: either `id = kind ...` or `kind ...`
            let (explicit_id, kw_tok_idx) = if stmt.len() >= 2 && stmt[1].kind == TokKind::Eq {
                if stmt.len() < 3 {
                    return Err(c4_err(
                        Some(line),
                        "syntax_error",
                        "expected element keyword after `=`",
                        Some("example: `user = person \"User\"`".to_string()),
                    ));
                }
                (Some(self.tok_text(&stmt[0])), 2usize)
            } else {
                (None, 0usize)
            };

            let kind_kw = self.tok_text(&stmt[kw_tok_idx]);
            let Some(kind) = ModelKind::from_kw(&kind_kw) else {
                return Err(c4_err(
                    Some(line),
                    "syntax_error",
                    format!("unexpected statement `{kind_kw}` in Structurizr `model`"),
                    Some(
                        "use `person`, `softwareSystem`, `container`, `component`, `deploymentEnvironment`, `deploymentNode`, `group`, or `a -> b`"
                            .to_string(),
                    ),
                ));
            };

            let args = &stmt[kw_tok_idx + 1..];
            if args.is_empty() && explicit_id.is_none() {
                return Err(c4_err(
                    Some(line),
                    "syntax_error",
                    format!("`{kind_kw}` requires a name"),
                    Some(format!("example: `id = {kind_kw} \"Name\"`")),
                ));
            }
            let arg_str = |i: usize| -> Option<String> {
                args.get(i)
                    .map(|t| self.tok_text(t))
                    .filter(|s| !s.is_empty())
            };

            let (name, description, technology, tags, instance_target) = match kind {
                ModelKind::Person | ModelKind::SoftwareSystem => {
                    let name = arg_str(0)
                        .or_else(|| explicit_id.clone())
                        .unwrap_or_default();
                    let desc = arg_str(1);
                    let tags = arg_str(2).map(|t| split_tags(&t)).unwrap_or_default();
                    (name, desc, None, tags, None)
                }
                ModelKind::Container
                | ModelKind::Component
                | ModelKind::DeploymentNode
                | ModelKind::InfrastructureNode => {
                    let name = arg_str(0)
                        .or_else(|| explicit_id.clone())
                        .unwrap_or_default();
                    let desc = arg_str(1);
                    let tech = arg_str(2);
                    let tags = arg_str(3).map(|t| split_tags(&t)).unwrap_or_default();
                    (name, desc, tech, tags, None)
                }
                ModelKind::DeploymentEnvironment => {
                    let name = arg_str(0)
                        .or_else(|| explicit_id.clone())
                        .unwrap_or_else(|| "Live".to_string());
                    (name, None, None, Vec::new(), None)
                }
                ModelKind::ContainerInstance | ModelKind::SoftwareSystemInstance => {
                    let target = arg_str(0).ok_or_else(|| {
                        c4_err(
                            Some(line),
                            "syntax_error",
                            format!("`{kind_kw}` requires a target identifier"),
                            Some(format!("example: `{kind_kw} mySystem.api`")),
                        )
                    })?;
                    let (tags, desc) = match (arg_str(1), arg_str(2)) {
                        (Some(a), Some(b)) => (split_tags(&b), Some(a)),
                        (Some(a), None) => (split_tags(&a), None),
                        _ => (Vec::new(), None),
                    };
                    (target.clone(), desc, None, tags, Some(target))
                }
            };

            let local_id = explicit_id.unwrap_or_else(|| self.make_auto_id(&name));
            let fqn = match scope_el {
                Some(p_idx) => format!("{}.{local_id}", self.ast.elements[p_idx].fqn),
                None => local_id.clone(),
            };

            limits::charge_nodes_diagram("c4", Some(line), 1, "C4 element")?;
            let el_idx = self.ast.elements.len();
            let child_env = if kind == ModelKind::DeploymentEnvironment {
                Some(el_idx)
            } else {
                scope_env
            };

            self.ast.elements.push(ModelElement {
                local_id,
                fqn,
                kind,
                name,
                description,
                technology,
                tags,
                url: None,
                parent_element: scope_el,
                group: scope_group,
                env: child_env,
                instance_target,
            });

            if opens_block {
                self.parse_model_block(line, Some(el_idx), None, child_env, depth + 1)?;
            }
        }
    }

    fn parse_rel_body(
        &mut self,
        open_line: usize,
        description: &mut String,
        technology: &mut Option<String>,
        tags: &mut Vec<String>,
    ) -> Result<()> {
        loop {
            self.skip_separators();
            let Some(tok) = self.peek().cloned() else {
                return Err(c4_err(
                    Some(open_line),
                    "unbalanced_brace",
                    "unclosed `{` in relationship block",
                    Some("add closing `}`".to_string()),
                ));
            };
            if tok.kind == TokKind::RBrace {
                self.pos += 1;
                return Ok(());
            }
            let (line, stmt, opens_block) = self.read_stmt_head();
            if stmt.is_empty() {
                continue;
            }
            let kw = self.tok_text(&stmt[0]).to_ascii_lowercase();
            match kw.as_str() {
                "description" => {
                    if let Some(v) = stmt.get(1) {
                        *description = self.tok_text(v);
                    }
                }
                "technology" => {
                    if let Some(v) = stmt.get(1) {
                        *technology = Some(self.tok_text(v));
                    }
                }
                "tags" => {
                    for arg in &stmt[1..] {
                        tags.extend(split_tags(&self.tok_text(arg)));
                    }
                }
                _ => {}
            }
            if opens_block {
                self.skip_braced_block(line)?;
            }
        }
    }

    fn parse_views_block(&mut self, open_line: usize) -> Result<()> {
        loop {
            self.skip_separators();
            let Some(tok) = self.peek().cloned() else {
                return Err(c4_err(
                    Some(open_line),
                    "unbalanced_brace",
                    "unclosed `views {` block",
                    Some("add closing `}`".to_string()),
                ));
            };
            if tok.kind == TokKind::RBrace {
                self.pos += 1;
                return Ok(());
            }
            let (line, stmt, opens_block) = self.read_stmt_head();
            if stmt.is_empty() {
                continue;
            }
            let kw = self.tok_text(&stmt[0]).to_ascii_lowercase();
            if kw.starts_with('!') {
                self.handle_directive(line, &stmt, opens_block)?;
                continue;
            }
            match kw.as_str() {
                "systemlandscape" => {
                    let mut view = ViewSpec {
                        line,
                        kind: ViewKind::SystemLandscape,
                        target_ref: None,
                        env_ref: None,
                        title: None,
                        description: stmt.get(2).map(|t| self.tok_text(t)),
                        include_all: false,
                        includes: Vec::new(),
                        excludes: Vec::new(),
                        direction: LayoutDirection::TopBottom,
                        is_default: false,
                        dynamic_rels: Vec::new(),
                    };
                    if opens_block {
                        self.parse_view_body(line, &mut view)?;
                    }
                    self.ast.views.push(view);
                }
                "systemcontext" | "container" | "component" => {
                    let vkind = match kw.as_str() {
                        "systemcontext" => ViewKind::SystemContext,
                        "container" => ViewKind::Container,
                        _ => ViewKind::Component,
                    };
                    let target_ref = stmt.get(1).map(|t| self.tok_text(t));
                    let mut view = ViewSpec {
                        line,
                        kind: vkind,
                        target_ref,
                        env_ref: None,
                        title: None,
                        description: stmt.get(3).map(|t| self.tok_text(t)),
                        include_all: false,
                        includes: Vec::new(),
                        excludes: Vec::new(),
                        direction: LayoutDirection::TopBottom,
                        is_default: false,
                        dynamic_rels: Vec::new(),
                    };
                    if opens_block {
                        self.parse_view_body(line, &mut view)?;
                    }
                    self.ast.views.push(view);
                }
                "deployment" => {
                    let target_ref = stmt.get(1).map(|t| self.tok_text(t));
                    let env_ref = stmt.get(2).map(|t| self.tok_text(t));
                    let mut view = ViewSpec {
                        line,
                        kind: ViewKind::Deployment,
                        target_ref,
                        env_ref,
                        title: None,
                        description: stmt.get(4).map(|t| self.tok_text(t)),
                        include_all: false,
                        includes: Vec::new(),
                        excludes: Vec::new(),
                        direction: LayoutDirection::TopBottom,
                        is_default: false,
                        dynamic_rels: Vec::new(),
                    };
                    if opens_block {
                        self.parse_view_body(line, &mut view)?;
                    }
                    self.ast.views.push(view);
                }
                "dynamic" => {
                    let target_ref = stmt.get(1).map(|t| self.tok_text(t));
                    let mut view = ViewSpec {
                        line,
                        kind: ViewKind::Dynamic,
                        target_ref,
                        env_ref: None,
                        title: None,
                        description: stmt.get(3).map(|t| self.tok_text(t)),
                        include_all: false,
                        includes: Vec::new(),
                        excludes: Vec::new(),
                        direction: LayoutDirection::TopBottom,
                        is_default: false,
                        dynamic_rels: Vec::new(),
                    };
                    if opens_block {
                        self.parse_view_body(line, &mut view)?;
                    }
                    self.ast.views.push(view);
                }
                "styles" => {
                    if !opens_block {
                        return Err(c4_err(
                            Some(line),
                            "syntax_error",
                            "`styles` must open a `{ ... }` block",
                            Some("write `styles { element \"Person\" { ... } }`".to_string()),
                        ));
                    }
                    self.parse_styles_block(line)?;
                }
                "theme" | "themes" | "branding" | "terminology" | "properties" | "filtered"
                | "custom" | "image" => {
                    if opens_block {
                        self.skip_braced_block(line)?;
                    }
                }
                _ => {
                    return Err(c4_tagged_err(
                        Some(line),
                        super::super::error_codes::ErrorCode::UnsupportedSyntax,
                        super::super::error_codes::FeatureTag::C4UnsupportedView,
                        format!("unsupported Structurizr view statement `{}`", self.tok_text(&stmt[0])),
                        Some(
                            "supported views are `systemLandscape`, `systemContext`, `container`, `component`, `deployment`, `dynamic`, and `styles`"
                                .to_string(),
                        ),
                    ));
                }
            }
        }
    }

    fn parse_view_body(&mut self, open_line: usize, view: &mut ViewSpec) -> Result<()> {
        loop {
            self.skip_separators();
            let Some(tok) = self.peek().cloned() else {
                return Err(c4_err(
                    Some(open_line),
                    "unbalanced_brace",
                    "unclosed `{` in Structurizr view block",
                    Some("add closing `}`".to_string()),
                ));
            };
            if tok.kind == TokKind::RBrace {
                self.pos += 1;
                return Ok(());
            }
            let (line, stmt, opens_block) = self.read_stmt_head();
            if stmt.is_empty() {
                continue;
            }
            if stmt.len() >= 3 && stmt[1].kind == TokKind::Arrow {
                let from_ref = self.tok_text(&stmt[0]);
                let to_ref = self.tok_text(&stmt[2]);
                let mut description = stmt.get(3).map(|t| self.tok_text(t)).unwrap_or_default();
                let mut technology = stmt
                    .get(4)
                    .map(|t| self.tok_text(t))
                    .filter(|s| !s.is_empty());
                let mut tags = stmt
                    .get(5)
                    .map(|t| split_tags(&self.tok_text(t)))
                    .unwrap_or_default();
                if opens_block {
                    self.parse_rel_body(line, &mut description, &mut technology, &mut tags)?;
                }
                limits::charge_edges_diagram("c4", Some(line), 1, "C4 relationship")?;
                view.dynamic_rels.push(RawRel {
                    line,
                    scope_element: None,
                    scope_env: None,
                    from_ref,
                    to_ref,
                    description,
                    technology,
                    tags,
                });
                continue;
            }
            let kw = self.tok_text(&stmt[0]).to_ascii_lowercase();
            match kw.as_str() {
                "include" => {
                    for arg in &stmt[1..] {
                        let txt = self.tok_text(arg);
                        if txt == "*" {
                            view.include_all = true;
                        } else {
                            view.includes.push(txt);
                        }
                    }
                    if opens_block {
                        self.skip_braced_block(line)?;
                    }
                }
                "exclude" => {
                    for arg in &stmt[1..] {
                        view.excludes.push(self.tok_text(arg));
                    }
                    if opens_block {
                        self.skip_braced_block(line)?;
                    }
                }
                "autolayout" => {
                    if let Some(dir) = stmt.get(1).map(|t| self.tok_text(t).to_ascii_lowercase()) {
                        match dir.as_str() {
                            "lr" => view.direction = LayoutDirection::LeftRight,
                            "rl" => view.direction = LayoutDirection::RightLeft,
                            "bt" => view.direction = LayoutDirection::BottomTop,
                            "tb" => view.direction = LayoutDirection::TopBottom,
                            _ => {}
                        }
                    }
                    if opens_block {
                        self.skip_braced_block(line)?;
                    }
                }
                "title" => {
                    if let Some(v) = stmt.get(1) {
                        view.title = Some(self.tok_text(v));
                    }
                    if opens_block {
                        self.skip_braced_block(line)?;
                    }
                }
                "description" => {
                    if let Some(v) = stmt.get(1) {
                        view.description = Some(self.tok_text(v));
                    }
                    if opens_block {
                        self.skip_braced_block(line)?;
                    }
                }
                "default" => {
                    view.is_default = true;
                    if opens_block {
                        self.skip_braced_block(line)?;
                    }
                }
                "animation" | "properties" => {
                    if opens_block {
                        self.skip_braced_block(line)?;
                    }
                }
                _ => {
                    if opens_block {
                        self.skip_braced_block(line)?;
                    }
                }
            }
        }
    }

    fn parse_styles_block(&mut self, open_line: usize) -> Result<()> {
        loop {
            self.skip_separators();
            let Some(tok) = self.peek().cloned() else {
                return Err(c4_err(
                    Some(open_line),
                    "unbalanced_brace",
                    "unclosed `styles {` block",
                    Some("add closing `}`".to_string()),
                ));
            };
            if tok.kind == TokKind::RBrace {
                self.pos += 1;
                return Ok(());
            }
            let (line, stmt, opens_block) = self.read_stmt_head();
            if stmt.is_empty() {
                continue;
            }
            let kw = self.tok_text(&stmt[0]).to_ascii_lowercase();
            let tag = stmt
                .get(1)
                .map(|t| self.tok_text(t).to_ascii_lowercase())
                .unwrap_or_default();
            if kw == "element" && opens_block {
                let style = self.parse_style_props_block(line)?;
                if !tag.is_empty() {
                    self.ast
                        .element_styles
                        .push(ElementStyleRule { tag, style });
                }
            } else if kw == "relationship" && opens_block {
                let style = self.parse_style_props_block(line)?;
                if !tag.is_empty() {
                    self.ast.rel_styles.push(RelStyleRule { tag, style });
                }
            } else if opens_block {
                self.skip_braced_block(line)?;
            }
        }
    }

    fn parse_style_props_block(&mut self, open_line: usize) -> Result<C4StyleOverride> {
        let mut style = C4StyleOverride::default();
        loop {
            self.skip_separators();
            let Some(tok) = self.peek().cloned() else {
                return Err(c4_err(
                    Some(open_line),
                    "unbalanced_brace",
                    "unclosed `{` in Structurizr style rule",
                    Some("add closing `}`".to_string()),
                ));
            };
            if tok.kind == TokKind::RBrace {
                self.pos += 1;
                return Ok(style);
            }
            let (line, stmt, opens_block) = self.read_stmt_head();
            if opens_block {
                self.skip_braced_block(line)?;
            }
            if stmt.len() < 2 {
                continue;
            }
            let prop = self.tok_text(&stmt[0]).to_ascii_lowercase();
            let val = self.tok_text(&stmt[1]);
            match prop.as_str() {
                "background" => style.bg_color = parse_c4_color(&val),
                "color" => {
                    let c = parse_c4_color(&val);
                    style.font_color = c;
                    style.text_color = c;
                    style.line_color = style.line_color.or(c);
                }
                "stroke" => {
                    let c = parse_c4_color(&val);
                    style.border_color = c;
                }
                "strokewidth" | "thickness" => {
                    if let Ok(w) = val.parse::<f32>()
                        && w.is_finite()
                        && w > 0.0
                    {
                        style.stroke_width = Some(w);
                    }
                }
                "border" => {
                    let lower = val.to_ascii_lowercase();
                    style.border_dashed = Some(lower == "dashed" || lower == "dotted");
                }
                "dashed" => {
                    style.border_dashed = Some(!val.eq_ignore_ascii_case("false"));
                }
                "shape" => style.shape = parse_c4_shape(&val),
                _ => {}
            }
        }
    }
}

// ── Lowering WorkspaceAst + ViewSpec to ParsedC4Diagram ──────────────────────

fn resolve_element_style(ast: &WorkspaceAst, el: &ModelElement) -> C4StyleOverride {
    let mut tags = vec!["element".to_string(), el.kind.base_tag().to_string()];
    tags.extend(el.tags.iter().cloned());

    let mut out = C4StyleOverride::default();
    for rule in &ast.element_styles {
        if tags.iter().any(|t| t == &rule.tag) {
            out.merge_from(&rule.style);
        }
    }
    out
}

fn resolve_rel_style(ast: &WorkspaceAst, rel_tags: &[String]) -> C4StyleOverride {
    let mut tags = vec!["relationship".to_string()];
    tags.extend(rel_tags.iter().cloned());
    let mut out = C4StyleOverride::default();
    for rule in &ast.rel_styles {
        if tags.iter().any(|t| t == &rule.tag) {
            out.merge_from(&rule.style);
        }
    }
    out
}

fn element_kind_for_model(el: &ModelElement) -> C4ElementKind {
    let is_ext = el
        .tags
        .iter()
        .any(|t| t.contains("external") || t.contains("existing"));
    let is_db = el.tags.iter().any(|t| t == "database" || t == "db");
    let is_queue = el
        .tags
        .iter()
        .any(|t| t == "queue" || t == "pipe" || t == "messagebus");
    match el.kind {
        ModelKind::Person => {
            if is_ext {
                C4ElementKind::PersonExt
            } else {
                C4ElementKind::Person
            }
        }
        ModelKind::SoftwareSystem => match (is_ext, is_db, is_queue) {
            (true, true, _) => C4ElementKind::SystemDbExt,
            (false, true, _) => C4ElementKind::SystemDb,
            (true, _, true) => C4ElementKind::SystemQueueExt,
            (false, _, true) => C4ElementKind::SystemQueue,
            (true, false, false) => C4ElementKind::SystemExt,
            (false, false, false) => C4ElementKind::System,
        },
        ModelKind::Container => match (is_ext, is_db, is_queue) {
            (true, true, _) => C4ElementKind::ContainerDbExt,
            (false, true, _) => C4ElementKind::ContainerDb,
            (true, _, true) => C4ElementKind::ContainerQueueExt,
            (false, _, true) => C4ElementKind::ContainerQueue,
            (true, false, false) => C4ElementKind::ContainerExt,
            (false, false, false) => C4ElementKind::Container,
        },
        ModelKind::Component => match (is_ext, is_db, is_queue) {
            (true, true, _) => C4ElementKind::ComponentDbExt,
            (false, true, _) => C4ElementKind::ComponentDb,
            (true, _, true) => C4ElementKind::ComponentQueueExt,
            (false, _, true) => C4ElementKind::ComponentQueue,
            (true, false, false) => C4ElementKind::ComponentExt,
            (false, false, false) => C4ElementKind::Component,
        },
        ModelKind::DeploymentNode | ModelKind::DeploymentEnvironment => {
            C4ElementKind::DeploymentNode
        }
        ModelKind::InfrastructureNode => C4ElementKind::InfrastructureNode,
        ModelKind::ContainerInstance => C4ElementKind::ContainerInstance,
        ModelKind::SoftwareSystemInstance => C4ElementKind::SoftwareSystemInstance,
    }
}

fn ancestor_with_kind(ast: &WorkspaceAst, mut idx: usize, kind: ModelKind) -> Option<usize> {
    let mut guard = 0usize;
    loop {
        if ast.elements[idx].kind == kind {
            return Some(idx);
        }
        let p = ast.elements[idx].parent_element?;
        idx = p;
        guard += 1;
        if guard > ast.elements.len() {
            return None;
        }
    }
}

fn is_descendant(ast: &WorkspaceAst, mut idx: usize, ancestor: usize) -> bool {
    let mut guard = 0usize;
    while let Some(p) = ast.elements[idx].parent_element {
        if p == ancestor {
            return true;
        }
        idx = p;
        guard += 1;
        if guard > ast.elements.len() {
            break;
        }
    }
    false
}

fn top_level_system_or_person(ast: &WorkspaceAst, idx: usize) -> Option<usize> {
    if ast.elements[idx].kind == ModelKind::Person {
        return Some(idx);
    }
    ancestor_with_kind(ast, idx, ModelKind::SoftwareSystem)
}

fn lower_to_diagram(ast: &WorkspaceAst) -> Result<ParsedC4Diagram> {
    // Resolve all raw model relationships first so invalid refs always surface cleanly.
    let mut resolved_model_rels: Vec<(usize, usize, &RawRel)> = Vec::new();
    for rel in &ast.rels {
        let from = ast
            .resolve_ref(&rel.from_ref, rel.scope_element, rel.scope_env)
            .ok_or_else(|| {
                c4_err(
                    Some(rel.line),
                    "unknown_element",
                    format!("relationship references unknown source `{}`", rel.from_ref),
                    Some(format!(
                        "declare `{}` inside `model` or use a hierarchical path like `system.container`",
                        rel.from_ref
                    )),
                )
            })?;
        let to = ast
            .resolve_ref(&rel.to_ref, rel.scope_element, rel.scope_env)
            .ok_or_else(|| {
                c4_err(
                    Some(rel.line),
                    "unknown_element",
                    format!("relationship references unknown target `{}`", rel.to_ref),
                    Some(format!(
                        "declare `{}` inside `model` or use a hierarchical path like `system.container`",
                        rel.to_ref
                    )),
                )
            })?;
        resolved_model_rels.push((from, to, rel));
    }

    // Resolve containerInstance / softwareSystemInstance targets if present.
    let mut instance_targets: HashMap<usize, usize> = HashMap::new();
    for (idx, el) in ast.elements.iter().enumerate() {
        if let Some(ref tref) = el.instance_target
            && let Some(target_idx) = ast.resolve_ref(tref, el.parent_element, None)
        {
            instance_targets.insert(idx, target_idx);
        }
    }

    // Pick view (first marked `default`, or first view, or None => full model).
    let selected_view = ast
        .views
        .iter()
        .find(|v| v.is_default)
        .or_else(|| ast.views.first());

    let mut diagram = ParsedC4Diagram {
        title: ast.title.clone(),
        subtitle: ast.description.clone(),
        direction: LayoutDirection::TopBottom,
        ..Default::default()
    };

    if let Some(view) = selected_view {
        diagram.direction = view.direction;
        if view.title.is_some() {
            diagram.title = view.title.clone();
        }
        if view.description.is_some() {
            diagram.subtitle = view.description.clone();
        }
        diagram.kind = match view.kind {
            ViewKind::SystemLandscape => C4DiagramKind::Landscape,
            ViewKind::SystemContext => C4DiagramKind::Context,
            ViewKind::Container => C4DiagramKind::Container,
            ViewKind::Component => C4DiagramKind::Component,
            ViewKind::Deployment => C4DiagramKind::Deployment,
            ViewKind::Dynamic => C4DiagramKind::Dynamic,
        };
    }

    // Helper to lazily emit group/enterprise boundary chain into `diagram.boundaries`.
    let mut group_to_boundary: HashMap<usize, usize> = HashMap::new();
    let mut sys_to_boundary: HashMap<usize, usize> = HashMap::new();

    fn ensure_group_boundary(
        ast: &WorkspaceAst,
        g_idx: usize,
        diagram: &mut ParsedC4Diagram,
        group_to_boundary: &mut HashMap<usize, usize>,
        sys_to_boundary: &HashMap<usize, usize>,
    ) -> usize {
        if let Some(&b_idx) = group_to_boundary.get(&g_idx) {
            return b_idx;
        }
        let g = &ast.groups[g_idx];
        let parent = if let Some(pg) = g.parent_group {
            Some(ensure_group_boundary(
                ast,
                pg,
                diagram,
                group_to_boundary,
                sys_to_boundary,
            ))
        } else if let Some(pe) = g.parent_element {
            sys_to_boundary.get(&pe).copied()
        } else {
            None
        };
        let b_idx = diagram.boundaries.len();
        let kind = if g.is_enterprise {
            C4BoundaryKind::Enterprise
        } else {
            C4BoundaryKind::Group
        };
        diagram.boundaries.push(C4Boundary {
            id: format!("__grp_{g_idx}"),
            kind,
            label: g.name.clone(),
            type_label: None,
            description: None,
            parent,
            tags: Vec::new(),
            style: C4StyleOverride::default(),
            link: None,
        });
        group_to_boundary.insert(g_idx, b_idx);
        b_idx
    }

    // Determine visible model elements & boundary mapping depending on view kind.
    let mut model_to_diagram_el: HashMap<usize, usize> = HashMap::new();
    let mut model_to_diagram_b: HashMap<usize, usize> = HashMap::new();

    let push_model_el = |ast: &WorkspaceAst,
                         m_idx: usize,
                         boundary: Option<usize>,
                         override_kind: Option<C4ElementKind>,
                         diagram: &mut ParsedC4Diagram,
                         map: &mut HashMap<usize, usize>|
     -> usize {
        if let Some(&existing) = map.get(&m_idx) {
            return existing;
        }
        let el = &ast.elements[m_idx];
        let (label, desc, tech, kind, style) =
            if let Some(&target_idx) = instance_targets.get(&m_idx) {
                let target = &ast.elements[target_idx];
                let mut st = resolve_element_style(ast, target);
                st.merge_from(&resolve_element_style(ast, el));
                (
                    target.name.clone(),
                    target
                        .description
                        .clone()
                        .or_else(|| el.description.clone()),
                    target.technology.clone().or_else(|| el.technology.clone()),
                    override_kind.unwrap_or_else(|| element_kind_for_model(el)),
                    st,
                )
            } else {
                (
                    el.name.clone(),
                    el.description.clone(),
                    el.technology.clone(),
                    override_kind.unwrap_or_else(|| element_kind_for_model(el)),
                    resolve_element_style(ast, el),
                )
            };
        let d_idx = diagram.elements.len();
        diagram.elements.push(C4Element {
            id: el.fqn.clone(),
            kind,
            label,
            technology: tech,
            description: desc,
            stereotype: None,
            boundary,
            tags: el.tags.clone(),
            style,
            link: el.url.clone().map(|href| ClickLink {
                href,
                tooltip: None,
                target: None,
            }),
        });
        map.insert(m_idx, d_idx);
        d_idx
    };

    let has_child_elements =
        |m_idx: usize| -> bool { ast.elements.iter().any(|e| e.parent_element == Some(m_idx)) };

    match selected_view {
        None => {
            // Full model rendering: Systems with containers become SystemBoundary,
            // Containers with components become ContainerBoundary, DeploymentNodes with children become DeploymentNode boundaries.
            for (m_idx, el) in ast.elements.iter().enumerate() {
                if el.kind == ModelKind::DeploymentEnvironment {
                    continue;
                }
                let parent_b = if let Some(g) = el.group {
                    Some(ensure_group_boundary(
                        ast,
                        g,
                        &mut diagram,
                        &mut group_to_boundary,
                        &sys_to_boundary,
                    ))
                } else if let Some(pe) = el.parent_element {
                    sys_to_boundary
                        .get(&pe)
                        .copied()
                        .or_else(|| model_to_diagram_b.get(&pe).copied())
                } else {
                    None
                };

                let is_container_boundary = matches!(
                    el.kind,
                    ModelKind::SoftwareSystem | ModelKind::Container | ModelKind::DeploymentNode
                ) && has_child_elements(m_idx);

                if is_container_boundary {
                    let b_kind = match el.kind {
                        ModelKind::SoftwareSystem => C4BoundaryKind::System,
                        ModelKind::Container => C4BoundaryKind::Container,
                        _ => C4BoundaryKind::DeploymentNode,
                    };
                    let b_idx = diagram.boundaries.len();
                    diagram.boundaries.push(C4Boundary {
                        id: el.fqn.clone(),
                        kind: b_kind,
                        label: el.name.clone(),
                        type_label: el.technology.clone(),
                        description: el.description.clone(),
                        parent: parent_b,
                        tags: el.tags.clone(),
                        style: resolve_element_style(ast, el),
                        link: el.url.clone().map(|href| ClickLink {
                            href,
                            tooltip: None,
                            target: None,
                        }),
                    });
                    sys_to_boundary.insert(m_idx, b_idx);
                    model_to_diagram_b.insert(m_idx, b_idx);
                } else {
                    push_model_el(
                        ast,
                        m_idx,
                        parent_b,
                        None,
                        &mut diagram,
                        &mut model_to_diagram_el,
                    );
                }
            }
        }

        Some(view) => {
            let include_all = view.include_all || view.includes.is_empty();
            let explicit_inc: HashSet<usize> = view
                .includes
                .iter()
                .filter_map(|r| ast.resolve_ref(r, None, None))
                .collect();
            let explicit_exc: HashSet<usize> = view
                .excludes
                .iter()
                .filter_map(|r| ast.resolve_ref(r, None, None))
                .collect();

            match view.kind {
                ViewKind::SystemLandscape | ViewKind::SystemContext => {
                    let focus_sys = if view.kind == ViewKind::SystemContext {
                        let tref = view.target_ref.as_deref().ok_or_else(|| {
                            c4_err(
                                Some(view.line),
                                "syntax_error",
                                "`systemContext` view requires a softwareSystem identifier",
                                Some("write `systemContext mySystem { include * }`".to_string()),
                            )
                        })?;
                        let idx = ast.resolve_ref(tref, None, None).ok_or_else(|| {
                            c4_err(
                                Some(view.line),
                                "unknown_element",
                                format!("`systemContext` references unknown system `{tref}`"),
                                Some("check the softwareSystem identifier in `model`".to_string()),
                            )
                        })?;
                        Some(idx)
                    } else {
                        None
                    };

                    // Determine connected top-level systems/persons for `systemContext`
                    let mut connected: HashSet<usize> = HashSet::new();
                    if let Some(fs) = focus_sys {
                        connected.insert(fs);
                        for &(u, v, _) in &resolved_model_rels {
                            let tu = top_level_system_or_person(ast, u);
                            let tv = top_level_system_or_person(ast, v);
                            if tu == Some(fs)
                                && let Some(other) = tv
                            {
                                connected.insert(other);
                            }
                            if tv == Some(fs)
                                && let Some(other) = tu
                            {
                                connected.insert(other);
                            }
                        }
                    }

                    for (m_idx, el) in ast.elements.iter().enumerate() {
                        if !matches!(el.kind, ModelKind::Person | ModelKind::SoftwareSystem) {
                            continue;
                        }
                        if explicit_exc.contains(&m_idx) {
                            continue;
                        }
                        let included = if let Some(fs) = focus_sys {
                            if !explicit_inc.is_empty() && !view.include_all {
                                m_idx == fs || explicit_inc.contains(&m_idx)
                            } else if connected.len() > 1 {
                                connected.contains(&m_idx)
                            } else {
                                true
                            }
                        } else if include_all {
                            true
                        } else {
                            explicit_inc.contains(&m_idx)
                        };
                        if !included {
                            continue;
                        }
                        let b_idx = el.group.map(|g| {
                            ensure_group_boundary(
                                ast,
                                g,
                                &mut diagram,
                                &mut group_to_boundary,
                                &sys_to_boundary,
                            )
                        });
                        push_model_el(
                            ast,
                            m_idx,
                            b_idx,
                            None,
                            &mut diagram,
                            &mut model_to_diagram_el,
                        );
                    }
                }

                ViewKind::Container => {
                    let tref = view.target_ref.as_deref().ok_or_else(|| {
                        c4_err(
                            Some(view.line),
                            "syntax_error",
                            "`container` view requires a softwareSystem identifier",
                            Some("write `container mySystem { include * }`".to_string()),
                        )
                    })?;
                    let focus_sys = ast.resolve_ref(tref, None, None).ok_or_else(|| {
                        c4_err(
                            Some(view.line),
                            "unknown_element",
                            format!("`container` view references unknown system `{tref}`"),
                            Some("check the softwareSystem identifier in `model`".to_string()),
                        )
                    })?;

                    let focus_el = &ast.elements[focus_sys];
                    let focus_parent_b = focus_el.group.map(|g| {
                        ensure_group_boundary(
                            ast,
                            g,
                            &mut diagram,
                            &mut group_to_boundary,
                            &sys_to_boundary,
                        )
                    });
                    let sys_b_idx = diagram.boundaries.len();
                    diagram.boundaries.push(C4Boundary {
                        id: focus_el.fqn.clone(),
                        kind: C4BoundaryKind::System,
                        label: focus_el.name.clone(),
                        type_label: None,
                        description: focus_el.description.clone(),
                        parent: focus_parent_b,
                        tags: focus_el.tags.clone(),
                        style: resolve_element_style(ast, focus_el),
                        link: None,
                    });
                    sys_to_boundary.insert(focus_sys, sys_b_idx);
                    model_to_diagram_b.insert(focus_sys, sys_b_idx);

                    // Include containers inside focus_sys
                    for (m_idx, el) in ast.elements.iter().enumerate() {
                        if el.kind == ModelKind::Container && el.parent_element == Some(focus_sys) {
                            if explicit_exc.contains(&m_idx) {
                                continue;
                            }
                            let b_idx = if let Some(g) = el.group {
                                ensure_group_boundary(
                                    ast,
                                    g,
                                    &mut diagram,
                                    &mut group_to_boundary,
                                    &sys_to_boundary,
                                )
                            } else {
                                sys_b_idx
                            };
                            push_model_el(
                                ast,
                                m_idx,
                                Some(b_idx),
                                None,
                                &mut diagram,
                                &mut model_to_diagram_el,
                            );
                        }
                    }

                    // External persons & other systems interacting with focus_sys (or explicitly included)
                    let mut external_connected: HashSet<usize> = HashSet::new();
                    for &(u, v, _) in &resolved_model_rels {
                        let u_in = u == focus_sys || is_descendant(ast, u, focus_sys);
                        let v_in = v == focus_sys || is_descendant(ast, v, focus_sys);
                        if u_in
                            && !v_in
                            && let Some(ext) = top_level_system_or_person(ast, v)
                        {
                            external_connected.insert(ext);
                        }
                        if v_in
                            && !u_in
                            && let Some(ext) = top_level_system_or_person(ast, u)
                        {
                            external_connected.insert(ext);
                        }
                    }
                    for (m_idx, el) in ast.elements.iter().enumerate() {
                        if m_idx == focus_sys || explicit_exc.contains(&m_idx) {
                            continue;
                        }
                        if !matches!(el.kind, ModelKind::Person | ModelKind::SoftwareSystem) {
                            continue;
                        }
                        let include_ext = if !explicit_inc.is_empty() && !view.include_all {
                            explicit_inc.contains(&m_idx)
                        } else if !external_connected.is_empty() {
                            external_connected.contains(&m_idx)
                        } else {
                            true
                        };
                        if !include_ext {
                            continue;
                        }
                        let b_idx = el.group.map(|g| {
                            ensure_group_boundary(
                                ast,
                                g,
                                &mut diagram,
                                &mut group_to_boundary,
                                &sys_to_boundary,
                            )
                        });
                        push_model_el(
                            ast,
                            m_idx,
                            b_idx,
                            None,
                            &mut diagram,
                            &mut model_to_diagram_el,
                        );
                    }
                }

                ViewKind::Component => {
                    let tref = view.target_ref.as_deref().ok_or_else(|| {
                        c4_err(
                            Some(view.line),
                            "syntax_error",
                            "`component` view requires a container identifier",
                            Some("write `component mySystem.api { include * }`".to_string()),
                        )
                    })?;
                    let focus_cont = ast.resolve_ref(tref, None, None).ok_or_else(|| {
                        c4_err(
                            Some(view.line),
                            "unknown_element",
                            format!("`component` view references unknown container `{tref}`"),
                            Some("use the container identifier (e.g. `mySystem.api`)".to_string()),
                        )
                    })?;

                    let focus_el = &ast.elements[focus_cont];
                    let cont_b_idx = diagram.boundaries.len();
                    diagram.boundaries.push(C4Boundary {
                        id: focus_el.fqn.clone(),
                        kind: C4BoundaryKind::Container,
                        label: focus_el.name.clone(),
                        type_label: focus_el.technology.clone(),
                        description: focus_el.description.clone(),
                        parent: None,
                        tags: focus_el.tags.clone(),
                        style: resolve_element_style(ast, focus_el),
                        link: None,
                    });
                    sys_to_boundary.insert(focus_cont, cont_b_idx);
                    model_to_diagram_b.insert(focus_cont, cont_b_idx);

                    for (m_idx, el) in ast.elements.iter().enumerate() {
                        if el.kind == ModelKind::Component
                            && el.parent_element == Some(focus_cont)
                            && !explicit_exc.contains(&m_idx)
                        {
                            let b_idx = if let Some(g) = el.group {
                                ensure_group_boundary(
                                    ast,
                                    g,
                                    &mut diagram,
                                    &mut group_to_boundary,
                                    &sys_to_boundary,
                                )
                            } else {
                                cont_b_idx
                            };
                            push_model_el(
                                ast,
                                m_idx,
                                Some(b_idx),
                                None,
                                &mut diagram,
                                &mut model_to_diagram_el,
                            );
                        }
                    }

                    // Connected sibling containers / external persons / external systems
                    let parent_sys = focus_el.parent_element;
                    let lift_for_component = |idx: usize| -> Option<usize> {
                        if idx == focus_cont || is_descendant(ast, idx, focus_cont) {
                            None
                        } else if ast.elements[idx].kind == ModelKind::Container {
                            Some(idx)
                        } else if ast.elements[idx].kind == ModelKind::Component {
                            ast.elements[idx].parent_element
                        } else {
                            top_level_system_or_person(ast, idx)
                        }
                    };
                    let mut connected_ext = HashSet::new();
                    for &(u, v, _) in &resolved_model_rels {
                        let u_in = u == focus_cont || is_descendant(ast, u, focus_cont);
                        let v_in = v == focus_cont || is_descendant(ast, v, focus_cont);
                        if u_in
                            && !v_in
                            && let Some(other) = lift_for_component(v)
                        {
                            connected_ext.insert(other);
                        }
                        if v_in
                            && !u_in
                            && let Some(other) = lift_for_component(u)
                        {
                            connected_ext.insert(other);
                        }
                    }
                    for (m_idx, el) in ast.elements.iter().enumerate() {
                        if m_idx == focus_cont || explicit_exc.contains(&m_idx) {
                            continue;
                        }
                        let is_candidate =
                            matches!(el.kind, ModelKind::Person | ModelKind::SoftwareSystem)
                                || (el.kind == ModelKind::Container
                                    && el.parent_element == parent_sys);
                        if !is_candidate {
                            continue;
                        }
                        let inc = if !explicit_inc.is_empty() && !view.include_all {
                            explicit_inc.contains(&m_idx)
                        } else {
                            connected_ext.contains(&m_idx)
                        };
                        if inc {
                            push_model_el(
                                ast,
                                m_idx,
                                None,
                                None,
                                &mut diagram,
                                &mut model_to_diagram_el,
                            );
                        }
                    }
                }

                ViewKind::Deployment => {
                    let env_name = view
                        .env_ref
                        .as_deref()
                        .or(view.target_ref.as_deref())
                        .unwrap_or("");
                    let env_idx = ast.elements.iter().position(|e| {
                        e.kind == ModelKind::DeploymentEnvironment
                            && (e.name.eq_ignore_ascii_case(env_name)
                                || e.local_id.eq_ignore_ascii_case(env_name)
                                || env_name.is_empty())
                    });
                    for (m_idx, el) in ast.elements.iter().enumerate() {
                        if el.kind == ModelKind::DeploymentEnvironment {
                            continue;
                        }
                        if env_idx.is_some() && el.env != env_idx {
                            continue;
                        }
                        if !matches!(
                            el.kind,
                            ModelKind::DeploymentNode
                                | ModelKind::InfrastructureNode
                                | ModelKind::ContainerInstance
                                | ModelKind::SoftwareSystemInstance
                        ) {
                            continue;
                        }
                        let parent_b = el
                            .parent_element
                            .and_then(|pe| model_to_diagram_b.get(&pe).copied());
                        if el.kind == ModelKind::DeploymentNode && has_child_elements(m_idx) {
                            let b_idx = diagram.boundaries.len();
                            diagram.boundaries.push(C4Boundary {
                                id: el.fqn.clone(),
                                kind: C4BoundaryKind::DeploymentNode,
                                label: el.name.clone(),
                                type_label: el.technology.clone(),
                                description: el.description.clone(),
                                parent: parent_b,
                                tags: el.tags.clone(),
                                style: resolve_element_style(ast, el),
                                link: None,
                            });
                            model_to_diagram_b.insert(m_idx, b_idx);
                        } else {
                            push_model_el(
                                ast,
                                m_idx,
                                parent_b,
                                None,
                                &mut diagram,
                                &mut model_to_diagram_el,
                            );
                        }
                    }
                }

                ViewKind::Dynamic => {
                    // Add elements referenced in dynamic view relationships (or all in scope).
                    for (step_idx, drel) in view.dynamic_rels.iter().enumerate() {
                        let u = ast.resolve_ref(&drel.from_ref, None, None).ok_or_else(|| {
                            c4_err(
                                Some(drel.line),
                                "unknown_element",
                                format!(
                                    "dynamic view references unknown source `{}`",
                                    drel.from_ref
                                ),
                                None,
                            )
                        })?;
                        let v = ast.resolve_ref(&drel.to_ref, None, None).ok_or_else(|| {
                            c4_err(
                                Some(drel.line),
                                "unknown_element",
                                format!("dynamic view references unknown target `{}`", drel.to_ref),
                                None,
                            )
                        })?;
                        let du = push_model_el(
                            ast,
                            u,
                            None,
                            None,
                            &mut diagram,
                            &mut model_to_diagram_el,
                        );
                        let dv = push_model_el(
                            ast,
                            v,
                            None,
                            None,
                            &mut diagram,
                            &mut model_to_diagram_el,
                        );
                        diagram.relations.push(C4Relation {
                            from: C4Endpoint::Element(du),
                            to: C4Endpoint::Element(dv),
                            label: drel.description.clone(),
                            technology: drel.technology.clone(),
                            index: Some((step_idx + 1).to_string()),
                            bidirectional: false,
                            rel_dir: C4RelDirection::Auto,
                            style: resolve_rel_style(ast, &drel.tags),
                            hidden: false,
                        });
                    }
                    if !diagram.elements.is_empty() {
                        return Ok(diagram);
                    }
                }
            }
        }
    }

    // Lift & emit relationships between visible elements / boundaries.
    let map_endpoint = |mut idx: usize| -> Option<C4Endpoint> {
        // Walk up element ancestry until we find a visible element or boundary.
        let mut guard = 0usize;
        loop {
            if let Some(&d_el) = model_to_diagram_el.get(&idx) {
                return Some(C4Endpoint::Element(d_el));
            }
            // In a container/component view, do NOT collapse the focus boundary onto itself
            // unless there's no child element. Check parent only when collapsing external systems.
            match ast.elements[idx].parent_element {
                Some(p) => idx = p,
                None => {
                    return model_to_diagram_b
                        .get(&idx)
                        .copied()
                        .map(C4Endpoint::Boundary);
                }
            }
            guard += 1;
            if guard > ast.elements.len() {
                return None;
            }
        }
    };

    let mut seen_edges: HashSet<(usize, usize, String, Option<String>)> = HashSet::new();
    let ep_key = |ep: C4Endpoint| -> usize {
        match ep {
            C4Endpoint::Element(u) => u * 2,
            C4Endpoint::Boundary(b) => b * 2 + 1,
        }
    };

    for (u, v, rel) in &resolved_model_rels {
        let Some(from_ep) = map_endpoint(*u) else {
            continue;
        };
        let Some(to_ep) = map_endpoint(*v) else {
            continue;
        };
        if from_ep == to_ep {
            continue;
        }
        // Only emit if direct or impliedRelationships is enabled.
        let is_direct = model_to_diagram_el.contains_key(u) && model_to_diagram_el.contains_key(v);
        if !is_direct && !ast.implied_relationships {
            continue;
        }
        let key = (
            ep_key(from_ep),
            ep_key(to_ep),
            rel.description.clone(),
            rel.technology.clone(),
        );
        if !seen_edges.insert(key) {
            continue;
        }
        diagram.relations.push(C4Relation {
            from: from_ep,
            to: to_ep,
            label: rel.description.clone(),
            technology: rel.technology.clone(),
            index: None,
            bidirectional: false,
            rel_dir: C4RelDirection::Auto,
            style: resolve_rel_style(ast, &rel.tags),
            hidden: false,
        });
    }

    // In deployment views, also lift model relationships between containers to their containerInstances!
    if selected_view.is_some_and(|v| v.kind == ViewKind::Deployment) && ast.implied_relationships {
        let mut target_to_instances: HashMap<usize, Vec<usize>> = HashMap::new();
        for (&inst_idx, &target_idx) in &instance_targets {
            if model_to_diagram_el.contains_key(&inst_idx) {
                target_to_instances
                    .entry(target_idx)
                    .or_default()
                    .push(inst_idx);
            }
        }
        let max_edges = limits::effective_max_edges(usize::MAX);
        for (u, v, rel) in &resolved_model_rels {
            let Some(u_insts) = target_to_instances.get(u) else {
                continue;
            };
            let Some(v_insts) = target_to_instances.get(v) else {
                continue;
            };
            for &ui in u_insts {
                for &vi in v_insts {
                    if ui == vi {
                        continue;
                    }
                    let from_ep = C4Endpoint::Element(model_to_diagram_el[&ui]);
                    let to_ep = C4Endpoint::Element(model_to_diagram_el[&vi]);
                    let key = (
                        ep_key(from_ep),
                        ep_key(to_ep),
                        rel.description.clone(),
                        rel.technology.clone(),
                    );
                    if seen_edges.insert(key) {
                        if diagram.relations.len() >= max_edges {
                            return Err(c4_tagged_err(
                                Some(rel.line),
                                super::super::error_codes::ErrorCode::LimitExceeded,
                                super::super::error_codes::FeatureTag::LimitMaxEdges,
                                format!(
                                    "C4 lifted relationship count ({}) exceeds max_edges ({max_edges})",
                                    diagram.relations.len() + 1
                                ),
                                Some(format!(
                                    "reduce container instances or increase `RenderLimits::max_edges` (currently {max_edges})"
                                )),
                            ));
                        }
                        diagram.relations.push(C4Relation {
                            from: from_ep,
                            to: to_ep,
                            label: rel.description.clone(),
                            technology: rel.technology.clone(),
                            index: None,
                            bidirectional: false,
                            rel_dir: C4RelDirection::Auto,
                            style: resolve_rel_style(ast, &rel.tags),
                            hidden: false,
                        });
                    }
                }
            }
        }
    }

    if diagram.elements.is_empty() && diagram.boundaries.is_empty() {
        return Err(c4_err(
            selected_view.map(|v| v.line),
            "empty_diagram",
            "Structurizr view produced an empty diagram with no elements",
            Some("check `model` declarations and view `include` filters".to_string()),
        ));
    }

    Ok(diagram)
}

/// Parses a Structurizr DSL workspace into the shared C4 IR.
pub(crate) fn parse_structurizr(source: &str) -> Result<ParsedC4Diagram> {
    let tokens = tokenize(source)?;
    let mut parser = Parser::new(tokens);
    parser.parse_workspace()?;
    lower_to_diagram(&parser.ast)
}
