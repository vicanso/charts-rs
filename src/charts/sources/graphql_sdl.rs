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

//! Transpiler from GraphQL Schema Definition Language (SDL) into Mermaid
//! `classDiagram`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use super::SourceFormat;
use super::common::{
    IdRegistry, charge_source_edges, charge_source_nodes, check_source_nesting, diagram_err,
    escape_mermaid_quoted, prepare_input, sanitize_class_field_type, sanitize_class_method_text,
};
use crate::Result;

#[derive(Clone, Debug, PartialEq, Eq)]
enum TokKind {
    Ident(String),
    StringLit(String),
    Number(String),
    LBrace,
    RBrace,
    LParen,
    RParen,
    LBracket,
    RBracket,
    Colon,
    Eq,
    Amp,
    Pipe,
    Bang,
    At,
    Other(char),
}

#[derive(Clone, Debug)]
struct Token {
    kind: TokKind,
    line: usize,
}

impl Token {
    fn as_ident(&self) -> Option<&str> {
        match &self.kind {
            TokKind::Ident(s) => Some(s.as_str()),
            _ => None,
        }
    }

    fn is_ident(&self, kw: &str) -> bool {
        matches!(&self.kind, TokKind::Ident(s) if s == kw)
    }
}

fn tokenize(input: &str) -> Result<Vec<Token>> {
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut line = 1usize;
    let mut tokens = Vec::new();

    while i < len {
        let ch = input[i..].chars().next().unwrap();

        // Whitespace and insignificant commas
        if ch.is_whitespace() || ch == ',' {
            if ch == '\n' {
                line += 1;
            }
            i += ch.len_utf8();
            continue;
        }

        // `# ...` comments
        if ch == '#' {
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }

        let tok_line = line;

        // Block string `""" ... """`
        if input[i..].starts_with("\"\"\"") {
            i += 3;
            let mut buf = String::new();
            let mut closed = false;
            while i < len {
                if input[i..].starts_with("\"\"\"") {
                    i += 3;
                    closed = true;
                    break;
                }
                let c = input[i..].chars().next().unwrap();
                if c == '\n' {
                    line += 1;
                }
                buf.push(c);
                i += c.len_utf8();
            }
            if !closed {
                return Err(diagram_err(
                    SourceFormat::GraphqlSdl,
                    Some(tok_line),
                    "syntax_error",
                    "unterminated GraphQL `\"\"\"...\"\"\"` block string",
                    "Add closing `\"\"\"` to the description string.",
                ));
            }
            tokens.push(Token {
                kind: TokKind::StringLit(buf),
                line: tok_line,
            });
            continue;
        }

        // Single-line string `"..."`
        if ch == '"' {
            i += 1;
            let mut buf = String::new();
            let mut closed = false;
            while i < len {
                let c = input[i..].chars().next().unwrap();
                if c == '\\' && i + 1 < len {
                    let next = input[i + 1..].chars().next().unwrap();
                    buf.push(next);
                    i += 1 + next.len_utf8();
                    continue;
                }
                if c == '"' {
                    i += 1;
                    closed = true;
                    break;
                }
                if c == '\n' {
                    return Err(diagram_err(
                        SourceFormat::GraphqlSdl,
                        Some(tok_line),
                        "syntax_error",
                        "unterminated GraphQL string literal `\"...\"`",
                        "Close the string literal on the same line or use `\"\"\"...\"\"\"`.",
                    ));
                }
                buf.push(c);
                i += c.len_utf8();
            }
            if !closed {
                return Err(diagram_err(
                    SourceFormat::GraphqlSdl,
                    Some(tok_line),
                    "syntax_error",
                    "unterminated GraphQL string literal",
                    "Close the string literal with `\"`.",
                ));
            }
            tokens.push(Token {
                kind: TokKind::StringLit(buf),
                line: tok_line,
            });
            continue;
        }

        let punct = match ch {
            '{' => Some(TokKind::LBrace),
            '}' => Some(TokKind::RBrace),
            '(' => Some(TokKind::LParen),
            ')' => Some(TokKind::RParen),
            '[' => Some(TokKind::LBracket),
            ']' => Some(TokKind::RBracket),
            ':' => Some(TokKind::Colon),
            '=' => Some(TokKind::Eq),
            '&' => Some(TokKind::Amp),
            '|' => Some(TokKind::Pipe),
            '!' => Some(TokKind::Bang),
            '@' => Some(TokKind::At),
            _ => None,
        };
        if let Some(kind) = punct {
            tokens.push(Token {
                kind,
                line: tok_line,
            });
            i += 1;
            continue;
        }

        if ch.is_ascii_digit() || (ch == '-' && i + 1 < len && bytes[i + 1].is_ascii_digit()) {
            let start = i;
            i += 1;
            while i < len
                && (bytes[i].is_ascii_alphanumeric() || matches!(bytes[i], b'.' | b'+' | b'-'))
            {
                i += 1;
            }
            tokens.push(Token {
                kind: TokKind::Number(input[start..i].to_string()),
                line: tok_line,
            });
            continue;
        }

        if ch.is_ascii_alphabetic() || ch == '_' {
            let start = i;
            i += 1;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            tokens.push(Token {
                kind: TokKind::Ident(input[start..i].to_string()),
                line: tok_line,
            });
            continue;
        }

        tokens.push(Token {
            kind: TokKind::Other(ch),
            line: tok_line,
        });
        i += ch.len_utf8();
    }

    Ok(tokens)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GqlKind {
    Type,
    Interface,
    Input,
    Enum,
    Union,
}

#[derive(Clone, Debug)]
struct GqlField {
    name: String,
    args: Vec<(String, String)>,
    return_type: String,
    base_type: String,
    is_list: bool,
}

#[derive(Clone, Debug)]
struct GqlDef {
    kind: GqlKind,
    implements: Vec<String>,
    fields: Vec<GqlField>,
    enum_values: Vec<String>,
    union_members: Vec<String>,
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
    defs: BTreeMap<String, GqlDef>,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn err(&self, line: Option<usize>, msg: impl Into<String>, suggestion: &str) -> crate::Error {
        diagram_err(
            SourceFormat::GraphqlSdl,
            line,
            "syntax_error",
            msg,
            suggestion,
        )
    }

    fn skip_descriptions(&mut self) {
        while matches!(self.peek().map(|t| &t.kind), Some(TokKind::StringLit(_))) {
            self.pos += 1;
        }
    }

    fn ensure_def(
        &mut self,
        name: String,
        line: usize,
        init: impl FnOnce() -> GqlDef,
    ) -> Result<&mut GqlDef> {
        if !self.defs.contains_key(&name) {
            charge_source_nodes(
                SourceFormat::GraphqlSdl,
                Some(line),
                1,
                "GraphQL definition",
            )?;
        }
        Ok(self.defs.entry(name).or_insert_with(init))
    }

    fn skip_parens(&mut self) -> Result<()> {
        let Some(open) = self.peek().cloned() else {
            return Ok(());
        };
        if !matches!(open.kind, TokKind::LParen) {
            return Ok(());
        }
        self.pos += 1;
        let mut depth = 1usize;
        check_source_nesting(
            SourceFormat::GraphqlSdl,
            Some(open.line),
            depth,
            "GraphQL block",
        )?;
        while let Some(tok) = self.peek() {
            match tok.kind {
                TokKind::LParen => {
                    depth += 1;
                    check_source_nesting(
                        SourceFormat::GraphqlSdl,
                        Some(tok.line),
                        depth,
                        "GraphQL block",
                    )?;
                }
                TokKind::RParen => {
                    depth -= 1;
                    self.pos += 1;
                    if depth == 0 {
                        return Ok(());
                    }
                    continue;
                }
                _ => {}
            }
            self.pos += 1;
        }
        Err(self.err(
            Some(open.line),
            "unclosed `(` in GraphQL arguments or directive",
            "Close the argument list with `)`.",
        ))
    }

    fn skip_braces(&mut self) -> Result<()> {
        let Some(open) = self.peek().cloned() else {
            return Ok(());
        };
        if !matches!(open.kind, TokKind::LBrace) {
            return Ok(());
        }
        self.pos += 1;
        let mut depth = 1usize;
        check_source_nesting(
            SourceFormat::GraphqlSdl,
            Some(open.line),
            depth,
            "GraphQL block",
        )?;
        while let Some(tok) = self.peek() {
            match tok.kind {
                TokKind::LBrace => {
                    depth += 1;
                    check_source_nesting(
                        SourceFormat::GraphqlSdl,
                        Some(tok.line),
                        depth,
                        "GraphQL block",
                    )?;
                }
                TokKind::RBrace => {
                    depth -= 1;
                    self.pos += 1;
                    if depth == 0 {
                        return Ok(());
                    }
                    continue;
                }
                _ => {}
            }
            self.pos += 1;
        }
        Err(self.err(
            Some(open.line),
            "unclosed `{` in GraphQL block",
            "Add closing `}`.",
        ))
    }

    fn skip_directives(&mut self) -> Result<()> {
        while matches!(self.peek().map(|t| &t.kind), Some(TokKind::At)) {
            self.pos += 1;
            if self.peek().and_then(Token::as_ident).is_some() {
                self.pos += 1;
            }
            if matches!(self.peek().map(|t| &t.kind), Some(TokKind::LParen)) {
                self.skip_parens()?;
            }
        }
        Ok(())
    }

    fn skip_default_value(&mut self) -> Result<()> {
        if !matches!(self.peek().map(|t| &t.kind), Some(TokKind::Eq)) {
            return Ok(());
        }
        self.pos += 1;
        let Some(tok) = self.peek().cloned() else {
            return Err(self.err(
                None,
                "expected default value after `=`",
                "Provide a default literal.",
            ));
        };
        match tok.kind {
            TokKind::LBrace => self.skip_braces()?,
            TokKind::LBracket => {
                let open_line = tok.line;
                self.pos += 1;
                let mut depth = 1usize;
                check_source_nesting(
                    SourceFormat::GraphqlSdl,
                    Some(open_line),
                    depth,
                    "GraphQL block",
                )?;
                while let Some(t) = self.peek() {
                    match t.kind {
                        TokKind::LBracket => {
                            depth += 1;
                            check_source_nesting(
                                SourceFormat::GraphqlSdl,
                                Some(t.line),
                                depth,
                                "GraphQL block",
                            )?;
                        }
                        TokKind::RBracket => {
                            depth -= 1;
                            self.pos += 1;
                            if depth == 0 {
                                break;
                            }
                            continue;
                        }
                        _ => {}
                    }
                    self.pos += 1;
                }
            }
            _ => {
                self.pos += 1;
            }
        }
        Ok(())
    }

    fn parse_type_ref(&mut self) -> Result<(String, String, bool)> {
        let mut display = String::new();
        let mut base = String::new();
        let mut is_list = false;
        let mut bracket_depth = 0usize;
        let start_line = self.peek().map(|t| t.line);

        while let Some(tok) = self.peek().cloned() {
            match tok.kind {
                TokKind::LBracket => {
                    is_list = true;
                    bracket_depth += 1;
                    check_source_nesting(
                        SourceFormat::GraphqlSdl,
                        Some(tok.line),
                        bracket_depth,
                        "GraphQL block",
                    )?;
                    display.push('[');
                    self.pos += 1;
                }
                TokKind::RBracket if bracket_depth > 0 => {
                    bracket_depth -= 1;
                    display.push(']');
                    self.pos += 1;
                    if matches!(self.peek().map(|t| &t.kind), Some(TokKind::Bang)) {
                        display.push('!');
                        self.pos += 1;
                    }
                    if bracket_depth == 0 {
                        break;
                    }
                }
                TokKind::Ident(ref name) => {
                    base = name.clone();
                    display.push_str(name);
                    self.pos += 1;
                    if matches!(self.peek().map(|t| &t.kind), Some(TokKind::Bang)) {
                        display.push('!');
                        self.pos += 1;
                    }
                    if bracket_depth == 0 {
                        break;
                    }
                }
                _ => break,
            }
        }

        if bracket_depth > 0 || base.is_empty() {
            return Err(self.err(
                start_line,
                "invalid or unclosed GraphQL type reference",
                "Expected a GraphQL type such as `String`, `ID!`, or `[Item!]!`.",
            ));
        }

        Ok((display, base, is_list))
    }

    fn parse_args(&mut self) -> Result<Vec<(String, String)>> {
        if !matches!(self.peek().map(|t| &t.kind), Some(TokKind::LParen)) {
            return Ok(Vec::new());
        }
        let open_line = self.peek().unwrap().line;
        self.pos += 1;
        let mut args = Vec::new();
        while let Some(tok) = self.peek() {
            if matches!(tok.kind, TokKind::RParen) {
                self.pos += 1;
                return Ok(args);
            }
            self.skip_descriptions();
            if matches!(self.peek().map(|t| &t.kind), Some(TokKind::RParen)) {
                self.pos += 1;
                return Ok(args);
            }
            let Some(arg_name) = self.peek().and_then(Token::as_ident).map(str::to_string) else {
                let l = self.peek().map(|t| t.line);
                return Err(self.err(l, "expected argument name", "Write `argName: Type`."));
            };
            self.pos += 1;
            if !matches!(self.peek().map(|t| &t.kind), Some(TokKind::Colon)) {
                let l = self.peek().map(|t| t.line);
                return Err(self.err(
                    l,
                    "expected `:` after argument name",
                    "Write `argName: Type`.",
                ));
            }
            self.pos += 1;
            let (ty_disp, _, _) = self.parse_type_ref()?;
            self.skip_default_value()?;
            self.skip_directives()?;
            args.push((arg_name, ty_disp));
        }
        Err(self.err(
            Some(open_line),
            "unclosed `(` in field arguments",
            "Close the field argument list with `)`.",
        ))
    }

    fn parse_fields_block(&mut self) -> Result<Vec<GqlField>> {
        let open_line = self.peek().map(|t| t.line);
        if !matches!(self.peek().map(|t| &t.kind), Some(TokKind::LBrace)) {
            return Err(self.err(
                open_line,
                "expected `{` to open GraphQL field list",
                "Enclose fields in `{ ... }`.",
            ));
        }
        let brace_line = self.peek().unwrap().line;
        self.pos += 1;
        let mut fields = Vec::new();

        while let Some(tok) = self.peek() {
            if matches!(tok.kind, TokKind::RBrace) {
                self.pos += 1;
                return Ok(fields);
            }
            self.skip_descriptions();
            if matches!(self.peek().map(|t| &t.kind), Some(TokKind::RBrace)) {
                self.pos += 1;
                return Ok(fields);
            }
            let Some(field_name) = self.peek().and_then(Token::as_ident).map(str::to_string) else {
                let l = self.peek().map(|t| t.line);
                return Err(self.err(
                    l,
                    "expected field name inside `{ ... }`",
                    "Provide `fieldName: Type`.",
                ));
            };
            self.pos += 1;
            let args = self.parse_args()?;
            if !matches!(self.peek().map(|t| &t.kind), Some(TokKind::Colon)) {
                let l = self.peek().map(|t| t.line);
                return Err(self.err(
                    l,
                    format!("expected `:` after field `{field_name}`"),
                    "Write `fieldName: ReturnType`.",
                ));
            }
            self.pos += 1;
            let (return_type, base_type, is_list) = self.parse_type_ref()?;
            self.skip_default_value()?;
            self.skip_directives()?;
            fields.push(GqlField {
                name: field_name,
                args,
                return_type,
                base_type,
                is_list,
            });
        }

        Err(self.err(
            Some(brace_line),
            "unclosed `{` in GraphQL type definition",
            "Add closing `}`.",
        ))
    }

    fn parse_enum_block(&mut self) -> Result<Vec<String>> {
        let open_line = self.peek().map(|t| t.line);
        if !matches!(self.peek().map(|t| &t.kind), Some(TokKind::LBrace)) {
            return Err(self.err(
                open_line,
                "expected `{` for GraphQL enum",
                "Write `enum Name { VALUE }`.",
            ));
        }
        let brace_line = self.peek().unwrap().line;
        self.pos += 1;
        let mut values = Vec::new();
        while let Some(tok) = self.peek() {
            if matches!(tok.kind, TokKind::RBrace) {
                self.pos += 1;
                return Ok(values);
            }
            self.skip_descriptions();
            if matches!(self.peek().map(|t| &t.kind), Some(TokKind::RBrace)) {
                self.pos += 1;
                return Ok(values);
            }
            let Some(val) = self.peek().and_then(Token::as_ident).map(str::to_string) else {
                let l = self.peek().map(|t| t.line);
                return Err(self.err(
                    l,
                    "expected enum value identifier",
                    "Enum members must be valid identifiers.",
                ));
            };
            self.pos += 1;
            self.skip_directives()?;
            values.push(val);
        }
        Err(self.err(
            Some(brace_line),
            "unclosed `{` in GraphQL enum",
            "Add closing `}`.",
        ))
    }

    fn parse_all(&mut self) -> Result<()> {
        while self.peek().is_some() {
            self.skip_descriptions();
            let Some(tok) = self.peek().cloned() else {
                break;
            };
            let Some(kw) = tok.as_ident() else {
                return Err(self.err(
                    Some(tok.line),
                    format!("unexpected token `{:?}` at top level of GraphQL SDL", tok.kind),
                    "Top-level GraphQL SDL definitions must start with `type`, `interface`, `input`, `enum`, `union`, `scalar`, `schema`, or `extend`.",
                ));
            };

            let is_extend = kw == "extend";
            if is_extend {
                self.pos += 1;
            }
            let Some(kind_tok) = self.peek().cloned() else {
                return Err(self.err(
                    Some(tok.line),
                    "expected definition keyword after `extend`",
                    "Write `extend type Name { ... }`.",
                ));
            };
            let Some(kind_kw) = kind_tok.as_ident() else {
                return Err(self.err(
                    Some(kind_tok.line),
                    "expected GraphQL definition keyword",
                    "Use `type`, `interface`, `input`, `enum`, or `union`.",
                ));
            };
            self.pos += 1;

            match kind_kw {
                "schema" => {
                    self.skip_directives()?;
                    self.skip_braces()?;
                }
                "scalar" => {
                    if self.peek().and_then(Token::as_ident).is_some() {
                        self.pos += 1;
                    }
                    self.skip_directives()?;
                }
                "directive" => {
                    if matches!(self.peek().map(|t| &t.kind), Some(TokKind::At)) {
                        self.pos += 1;
                    }
                    if self.peek().and_then(Token::as_ident).is_some() {
                        self.pos += 1;
                    }
                    self.skip_parens()?;
                    if self.peek().is_some_and(|t| t.is_ident("repeatable")) {
                        self.pos += 1;
                    }
                    if self.peek().is_some_and(|t| t.is_ident("on")) {
                        self.pos += 1;
                        while self.peek().is_some() {
                            if matches!(self.peek().map(|t| &t.kind), Some(TokKind::Pipe)) {
                                self.pos += 1;
                            }
                            if self.peek().and_then(Token::as_ident).is_some() {
                                self.pos += 1;
                            } else {
                                break;
                            }
                            if !matches!(self.peek().map(|t| &t.kind), Some(TokKind::Pipe)) {
                                break;
                            }
                        }
                    }
                }
                "type" | "interface" => {
                    let gql_kind = if kind_kw == "interface" {
                        GqlKind::Interface
                    } else {
                        GqlKind::Type
                    };
                    let Some(name) = self.peek().and_then(Token::as_ident).map(str::to_string)
                    else {
                        return Err(self.err(
                            Some(kind_tok.line),
                            "expected type name",
                            "Provide a name after `type` / `interface`.",
                        ));
                    };
                    self.pos += 1;
                    let mut implements = Vec::new();
                    if self.peek().is_some_and(|t| t.is_ident("implements")) {
                        self.pos += 1;
                        if matches!(self.peek().map(|t| &t.kind), Some(TokKind::Amp)) {
                            self.pos += 1;
                        }
                        while let Some(iface) = self.peek().and_then(Token::as_ident) {
                            implements.push(iface.to_string());
                            self.pos += 1;
                            if matches!(self.peek().map(|t| &t.kind), Some(TokKind::Amp)) {
                                self.pos += 1;
                            } else if self.peek().is_some_and(|t| t.as_ident().is_some()) {
                                // Legacy comma-separated implements (commas skipped by lexer)
                                continue;
                            } else {
                                break;
                            }
                        }
                    }
                    self.skip_directives()?;
                    let fields = if matches!(self.peek().map(|t| &t.kind), Some(TokKind::LBrace)) {
                        self.parse_fields_block()?
                    } else {
                        Vec::new()
                    };
                    let entry = self.ensure_def(name, kind_tok.line, || GqlDef {
                        kind: gql_kind,
                        implements: Vec::new(),
                        fields: Vec::new(),
                        enum_values: Vec::new(),
                        union_members: Vec::new(),
                    })?;
                    entry.implements.extend(implements);
                    entry.fields.extend(fields);
                }
                "input" => {
                    let Some(name) = self.peek().and_then(Token::as_ident).map(str::to_string)
                    else {
                        return Err(self.err(
                            Some(kind_tok.line),
                            "expected input name",
                            "Provide a name after `input`.",
                        ));
                    };
                    self.pos += 1;
                    self.skip_directives()?;
                    let fields = if matches!(self.peek().map(|t| &t.kind), Some(TokKind::LBrace)) {
                        self.parse_fields_block()?
                    } else {
                        Vec::new()
                    };
                    let entry = self.ensure_def(name, kind_tok.line, || GqlDef {
                        kind: GqlKind::Input,
                        implements: Vec::new(),
                        fields: Vec::new(),
                        enum_values: Vec::new(),
                        union_members: Vec::new(),
                    })?;
                    entry.fields.extend(fields);
                }
                "enum" => {
                    let Some(name) = self.peek().and_then(Token::as_ident).map(str::to_string)
                    else {
                        return Err(self.err(
                            Some(kind_tok.line),
                            "expected enum name",
                            "Provide a name after `enum`.",
                        ));
                    };
                    self.pos += 1;
                    self.skip_directives()?;
                    let vals = if matches!(self.peek().map(|t| &t.kind), Some(TokKind::LBrace)) {
                        self.parse_enum_block()?
                    } else {
                        Vec::new()
                    };
                    let entry = self.ensure_def(name, kind_tok.line, || GqlDef {
                        kind: GqlKind::Enum,
                        implements: Vec::new(),
                        fields: Vec::new(),
                        enum_values: Vec::new(),
                        union_members: Vec::new(),
                    })?;
                    entry.enum_values.extend(vals);
                }
                "union" => {
                    let Some(name) = self.peek().and_then(Token::as_ident).map(str::to_string)
                    else {
                        return Err(self.err(
                            Some(kind_tok.line),
                            "expected union name",
                            "Provide a name after `union`.",
                        ));
                    };
                    self.pos += 1;
                    self.skip_directives()?;
                    let mut members = Vec::new();
                    if matches!(self.peek().map(|t| &t.kind), Some(TokKind::Eq)) {
                        self.pos += 1;
                        if matches!(self.peek().map(|t| &t.kind), Some(TokKind::Pipe)) {
                            self.pos += 1;
                        }
                        while let Some(m) = self.peek().and_then(Token::as_ident) {
                            members.push(m.to_string());
                            self.pos += 1;
                            if matches!(self.peek().map(|t| &t.kind), Some(TokKind::Pipe)) {
                                self.pos += 1;
                            } else {
                                break;
                            }
                        }
                    }
                    let entry = self.ensure_def(name, kind_tok.line, || GqlDef {
                        kind: GqlKind::Union,
                        implements: Vec::new(),
                        fields: Vec::new(),
                        enum_values: Vec::new(),
                        union_members: Vec::new(),
                    })?;
                    entry.union_members.extend(members);
                }
                other => {
                    return Err(super::common::diagram_err_tagged(
                        SourceFormat::GraphqlSdl,
                        Some(kind_tok.line),
                        crate::charts::error_codes::ErrorCode::UnsupportedSyntax,
                        crate::charts::error_codes::FeatureTag::GraphqlSdlUnsupportedSyntax,
                        format!("unsupported GraphQL SDL statement `{other}`"),
                        "Use GraphQL SDL type definitions: `type`, `interface`, `input`, `enum`, `union`, `scalar`, `schema`.",
                    ));
                }
            }
        }
        Ok(())
    }
}

/// Transpiles GraphQL SDL into Mermaid `classDiagram`.
pub(crate) fn transpile(input: &str) -> Result<String> {
    let clean = prepare_input(SourceFormat::GraphqlSdl, input)?;
    let tokens = tokenize(clean)?;
    if tokens.is_empty() {
        return Err(diagram_err(
            SourceFormat::GraphqlSdl,
            None,
            "empty_input",
            "GraphQL SDL input contains only comments or whitespace",
            "Define at least one `type`, `interface`, `input`, `enum`, or `union`.",
        ));
    }

    let mut parser = Parser {
        tokens: &tokens,
        pos: 0,
        defs: BTreeMap::new(),
    };
    parser.parse_all()?;

    if parser.defs.is_empty() {
        return Err(diagram_err(
            SourceFormat::GraphqlSdl,
            Some(1),
            "no_definitions",
            "no GraphQL type, interface, input, enum, or union definitions found",
            "Include at least one `type`, `interface`, `input`, `enum`, or `union` block.",
        ));
    }

    let mut ids = IdRegistry::default();
    let mut type_ids = BTreeMap::new();
    for name in parser.defs.keys() {
        type_ids.insert(name.clone(), ids.intern_mermaid(name, "Type"));
    }

    let mut out = String::from("classDiagram\n");
    for (name, def) in &parser.defs {
        let id = &type_ids[name];
        let display = escape_mermaid_quoted(name, 64).replace(['[', ']'], "_");
        if id == name {
            let _ = writeln!(out, "    class {id} {{");
        } else {
            let _ = writeln!(out, "    class {id}[\"{display}\"] {{");
        }
        match def.kind {
            GqlKind::Interface => out.push_str("        <<interface>>\n"),
            GqlKind::Input => out.push_str("        <<input>>\n"),
            GqlKind::Enum => out.push_str("        <<enumeration>>\n"),
            GqlKind::Union => out.push_str("        <<union>>\n"),
            GqlKind::Type => {}
        }
        for v in &def.enum_values {
            let _ = writeln!(out, "        {}", sanitize_class_field_type(v));
        }
        for m in &def.union_members {
            let _ = writeln!(out, "        +member: {}", sanitize_class_field_type(m));
        }
        for f in &def.fields {
            if f.args.is_empty() {
                let rty = sanitize_class_field_type(&f.return_type);
                let _ = writeln!(
                    out,
                    "        +{}: {rty}",
                    sanitize_class_field_type(&f.name)
                );
            } else {
                let arg_str: Vec<String> = f
                    .args
                    .iter()
                    .map(|(an, at)| format!("{an}: {at}"))
                    .collect();
                let sig = sanitize_class_method_text(&format!(
                    "+{}({}): {}",
                    f.name,
                    arg_str.join(", "),
                    f.return_type
                ));
                let _ = writeln!(out, "        {sig}");
            }
        }
        out.push_str("    }\n");
    }

    let mut seen_edges = BTreeSet::new();
    for (name, def) in &parser.defs {
        let from_id = &type_ids[name];
        for iface in &def.implements {
            if let Some(iface_id) = type_ids.get(iface)
                && seen_edges.insert((iface_id.clone(), from_id.clone(), "impl".to_string()))
            {
                charge_source_edges(SourceFormat::GraphqlSdl, Some(1), 1, "GraphQL relation")?;
                let _ = writeln!(out, "    {iface_id} <|.. {from_id} : implements");
            }
        }
        for member in &def.union_members {
            if let Some(member_id) = type_ids.get(member)
                && seen_edges.insert((from_id.clone(), member_id.clone(), "union".to_string()))
            {
                charge_source_edges(SourceFormat::GraphqlSdl, Some(1), 1, "GraphQL relation")?;
                let _ = writeln!(out, "    {from_id} ..> {member_id} : union");
            }
        }
        for f in &def.fields {
            if let Some(target_id) = type_ids.get(&f.base_type) {
                let lbl = escape_mermaid_quoted(&f.name, 36);
                if seen_edges.insert((from_id.clone(), target_id.clone(), lbl.clone())) {
                    charge_source_edges(SourceFormat::GraphqlSdl, Some(1), 1, "GraphQL relation")?;
                    let card = if f.is_list { " \"*\"" } else { "" };
                    let _ = writeln!(out, "    {from_id} -->{card} {target_id} : \"{lbl}\"");
                }
            }
            for (arg_name, arg_ty) in &f.args {
                let base_arg = arg_ty.trim_matches(|c| matches!(c, '[' | ']' | '!'));
                if let Some(target_id) = type_ids.get(base_arg) {
                    let lbl = escape_mermaid_quoted(arg_name, 36);
                    if seen_edges.insert((from_id.clone(), target_id.clone(), format!("arg:{lbl}")))
                    {
                        charge_source_edges(
                            SourceFormat::GraphqlSdl,
                            Some(1),
                            1,
                            "GraphQL relation",
                        )?;
                        let _ = writeln!(out, "    {from_id} ..> {target_id} : \"{lbl}\"");
                    }
                }
            }
        }
    }

    Ok(out)
}
