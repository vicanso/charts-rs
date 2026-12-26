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

//! Transpiler from Protobuf (`proto2` / `proto3`) `.proto` schemas to Mermaid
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
    LAngle,
    RAngle,
    Semi,
    Comma,
    Eq,
    Dot,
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

    fn is_kw(&self, kw: &str) -> bool {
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

        if ch.is_whitespace() {
            if ch == '\n' {
                line += 1;
            }
            i += ch.len_utf8();
            continue;
        }

        if input[i..].starts_with("//") {
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }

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
                return Err(diagram_err(
                    SourceFormat::Protobuf,
                    Some(start_line),
                    "syntax_error",
                    "unterminated `/* ... */` block comment in `.proto` input",
                    "Close the comment block with `*/`.",
                ));
            }
            continue;
        }

        let tok_line = line;

        if ch == '"' || ch == '\'' {
            let quote = ch;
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
                if c == quote {
                    i += 1;
                    closed = true;
                    break;
                }
                if c == '\n' {
                    return Err(diagram_err(
                        SourceFormat::Protobuf,
                        Some(tok_line),
                        "syntax_error",
                        "unterminated string literal in `.proto` input",
                        "Close the string literal on the same line.",
                    ));
                }
                buf.push(c);
                i += c.len_utf8();
            }
            if !closed {
                return Err(diagram_err(
                    SourceFormat::Protobuf,
                    Some(tok_line),
                    "syntax_error",
                    "unterminated string literal in `.proto` input",
                    "Close the string literal.",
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
            '<' => Some(TokKind::LAngle),
            '>' => Some(TokKind::RAngle),
            ';' => Some(TokKind::Semi),
            ',' => Some(TokKind::Comma),
            '=' => Some(TokKind::Eq),
            '.' => Some(TokKind::Dot),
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
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'.') {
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
enum EntityKind {
    Message,
    Enum,
    Service,
}

#[derive(Clone, Debug)]
struct ProtoField {
    name: String,
    display_type: String,
    ref_types: Vec<String>,
    is_repeated: bool,
    oneof_group: Option<String>,
}

#[derive(Clone, Debug)]
struct ProtoRpc {
    name: String,
    req: String,
    resp: String,
    req_stream: bool,
    resp_stream: bool,
}

#[derive(Clone, Debug)]
struct ProtoEntity {
    kind: EntityKind,
    parent_message: Option<String>,
    fields: Vec<ProtoField>,
    enum_values: Vec<String>,
    rpcs: Vec<ProtoRpc>,
}

struct ProtoModel {
    package: Option<String>,
    entities: BTreeMap<String, ProtoEntity>,
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
    model: ProtoModel,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn err(&self, line: Option<usize>, msg: impl Into<String>, suggestion: &str) -> crate::Error {
        diagram_err(
            SourceFormat::Protobuf,
            line,
            "syntax_error",
            msg,
            suggestion,
        )
    }

    fn expect_ident(&mut self, ctx: &str) -> Result<String> {
        let tok = self.peek().ok_or_else(|| {
            self.err(
                None,
                format!("expected identifier for {ctx}"),
                "Check `.proto` syntax.",
            )
        })?;
        let Some(name) = tok.as_ident().map(str::to_string) else {
            return Err(self.err(
                Some(tok.line),
                format!("expected identifier for {ctx}"),
                "Check `.proto` syntax.",
            ));
        };
        self.pos += 1;
        Ok(name)
    }

    fn read_dotted_name(&mut self) -> Result<String> {
        let mut out = String::new();
        if matches!(self.peek().map(|t| &t.kind), Some(TokKind::Dot)) {
            out.push('.');
            self.pos += 1;
        }
        out.push_str(&self.expect_ident("type or package name")?);
        while matches!(self.peek().map(|t| &t.kind), Some(TokKind::Dot)) {
            self.pos += 1;
            out.push('.');
            out.push_str(&self.expect_ident("qualified name segment")?);
        }
        Ok(out)
    }

    fn skip_until_semi(&mut self) -> Result<()> {
        let mut brace_depth = 0usize;
        while let Some(tok) = self.peek() {
            match tok.kind {
                TokKind::LBrace => {
                    brace_depth += 1;
                    check_source_nesting(
                        SourceFormat::Protobuf,
                        Some(tok.line),
                        brace_depth,
                        "Protobuf message",
                    )?;
                }
                TokKind::RBrace => {
                    if brace_depth == 0 {
                        return Ok(());
                    }
                    brace_depth -= 1;
                }
                TokKind::Semi if brace_depth == 0 => {
                    self.pos += 1;
                    return Ok(());
                }
                _ => {}
            }
            self.pos += 1;
        }
        Ok(())
    }

    fn skip_bracket_options(&mut self) -> Result<()> {
        if !matches!(self.peek().map(|t| &t.kind), Some(TokKind::LBracket)) {
            return Ok(());
        }
        let open_line = self.peek().unwrap().line;
        self.pos += 1;
        let mut depth = 1usize;
        check_source_nesting(
            SourceFormat::Protobuf,
            Some(open_line),
            depth,
            "Protobuf message",
        )?;
        while let Some(tok) = self.peek() {
            match tok.kind {
                TokKind::LBracket => {
                    depth += 1;
                    check_source_nesting(
                        SourceFormat::Protobuf,
                        Some(tok.line),
                        depth,
                        "Protobuf message",
                    )?;
                }
                TokKind::RBracket => {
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
            Some(open_line),
            "unclosed `[` in field/enum options",
            "Add closing `]`.",
        ))
    }

    fn skip_brace_block(&mut self) -> Result<()> {
        let Some(open) = self.peek().cloned() else {
            return Ok(());
        };
        if !matches!(open.kind, TokKind::LBrace) {
            return Ok(());
        }
        self.pos += 1;
        let mut depth = 1usize;
        check_source_nesting(
            SourceFormat::Protobuf,
            Some(open.line),
            depth,
            "Protobuf message",
        )?;
        while let Some(tok) = self.peek() {
            match tok.kind {
                TokKind::LBrace => {
                    depth += 1;
                    check_source_nesting(
                        SourceFormat::Protobuf,
                        Some(tok.line),
                        depth,
                        "Protobuf message",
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
            "unclosed `{` block in `.proto`",
            "Add closing `}`.",
        ))
    }

    fn parse_top_level(&mut self) -> Result<()> {
        while let Some(tok) = self.peek().cloned() {
            match tok.kind {
                TokKind::Semi => {
                    self.pos += 1;
                }
                TokKind::Ident(ref kw) => match kw.as_str() {
                    "syntax" | "edition" | "import" | "option" => {
                        self.pos += 1;
                        self.skip_until_semi()?;
                    }
                    "package" => {
                        self.pos += 1;
                        if let Ok(pkg) = self.read_dotted_name() {
                            self.model.package = Some(pkg);
                        }
                        self.skip_until_semi()?;
                    }
                    "message" => {
                        self.pos += 1;
                        self.parse_message(None, 1, tok.line)?;
                    }
                    "enum" => {
                        self.pos += 1;
                        self.parse_enum(None)?;
                    }
                    "service" => {
                        self.pos += 1;
                        self.parse_service()?;
                    }
                    "extend" => {
                        self.pos += 1;
                        let target = self.read_dotted_name()?;
                        self.parse_message_body(&target, 1)?;
                    }
                    other => {
                        return Err(super::common::diagram_err_tagged(
                            SourceFormat::Protobuf,
                            Some(tok.line),
                            crate::charts::error_codes::ErrorCode::UnsupportedSyntax,
                            crate::charts::error_codes::FeatureTag::ProtobufUnsupportedSyntax,
                            format!("unexpected top-level Protobuf token `{other}`"),
                            "Top-level `.proto` items should be `syntax`, `package`, `import`, `option`, `message`, `enum`, or `service`.",
                        ));
                    }
                },
                _ => {
                    return Err(self.err(
                        Some(tok.line),
                        format!("unexpected token `{:?}` in `.proto`", tok.kind),
                        "Check `.proto` syntax.",
                    ));
                }
            }
        }
        Ok(())
    }

    fn parse_message(
        &mut self,
        parent_prefix: Option<&str>,
        msg_depth: usize,
        line: usize,
    ) -> Result<()> {
        let name = self.expect_ident("message name")?;
        let full_name = match parent_prefix {
            Some(p) => format!("{p}.{name}"),
            None => name,
        };
        if !self.model.entities.contains_key(&full_name) {
            charge_source_nodes(SourceFormat::Protobuf, Some(line), 1, "Protobuf entity")?;
        }
        self.model
            .entities
            .entry(full_name.clone())
            .or_insert(ProtoEntity {
                kind: EntityKind::Message,
                parent_message: parent_prefix.map(str::to_string),
                fields: Vec::new(),
                enum_values: Vec::new(),
                rpcs: Vec::new(),
            });
        self.parse_message_body(&full_name, msg_depth)
    }

    fn parse_message_body(&mut self, owner_name: &str, msg_depth: usize) -> Result<()> {
        let open = self.peek().cloned();
        if !matches!(open.as_ref().map(|t| &t.kind), Some(TokKind::LBrace)) {
            return Err(self.err(
                open.map(|t| t.line),
                format!("expected `{{` after `message {owner_name}`"),
                "Enclose message fields in `{ ... }`.",
            ));
        }
        let open_line = open.unwrap().line;
        check_source_nesting(
            SourceFormat::Protobuf,
            Some(open_line),
            msg_depth,
            "Protobuf message",
        )?;
        self.pos += 1;

        while let Some(tok) = self.peek().cloned() {
            if matches!(tok.kind, TokKind::RBrace) {
                self.pos += 1;
                return Ok(());
            }
            if matches!(tok.kind, TokKind::Semi) {
                self.pos += 1;
                continue;
            }
            if tok.is_kw("message") {
                self.pos += 1;
                self.parse_message(Some(owner_name), msg_depth + 1, tok.line)?;
                continue;
            }
            if tok.is_kw("enum") {
                self.pos += 1;
                self.parse_enum(Some(owner_name))?;
                continue;
            }
            if tok.is_kw("oneof") {
                self.pos += 1;
                let oneof_name = self.expect_ident("oneof name")?;
                self.parse_oneof_body(owner_name, &oneof_name)?;
                continue;
            }
            if tok.is_kw("option") || tok.is_kw("reserved") || tok.is_kw("extensions") {
                self.pos += 1;
                self.skip_until_semi()?;
                continue;
            }
            if tok.is_kw("extend") {
                self.pos += 1;
                let target = self.read_dotted_name()?;
                self.parse_message_body(&target, msg_depth + 1)?;
                continue;
            }
            let field = self.parse_field(None)?;
            if !self.model.entities.contains_key(owner_name) {
                charge_source_nodes(SourceFormat::Protobuf, Some(tok.line), 1, "Protobuf entity")?;
            }
            self.model
                .entities
                .entry(owner_name.to_string())
                .or_insert(ProtoEntity {
                    kind: EntityKind::Message,
                    parent_message: None,
                    fields: Vec::new(),
                    enum_values: Vec::new(),
                    rpcs: Vec::new(),
                })
                .fields
                .push(field);
        }

        Err(self.err(
            Some(open_line),
            format!("unclosed `{{` in `message {owner_name}`"),
            "Add closing `}`.",
        ))
    }

    fn parse_oneof_body(&mut self, owner_name: &str, oneof_name: &str) -> Result<()> {
        let open = self.peek().cloned();
        if !matches!(open.as_ref().map(|t| &t.kind), Some(TokKind::LBrace)) {
            return Err(self.err(
                open.map(|t| t.line),
                format!("expected `{{` after `oneof {oneof_name}`"),
                "Enclose oneof alternatives in `{ ... }`.",
            ));
        }
        let open_line = open.unwrap().line;
        self.pos += 1;
        while let Some(tok) = self.peek().cloned() {
            if matches!(tok.kind, TokKind::RBrace) {
                self.pos += 1;
                return Ok(());
            }
            if matches!(tok.kind, TokKind::Semi) {
                self.pos += 1;
                continue;
            }
            if tok.is_kw("option") {
                self.pos += 1;
                self.skip_until_semi()?;
                continue;
            }
            let field = self.parse_field(Some(oneof_name))?;
            if let Some(ent) = self.model.entities.get_mut(owner_name) {
                ent.fields.push(field);
            }
        }
        Err(self.err(
            Some(open_line),
            format!("unclosed `{{` in `oneof {oneof_name}`"),
            "Add closing `}`.",
        ))
    }

    fn parse_field(&mut self, oneof_group: Option<&str>) -> Result<ProtoField> {
        let mut is_repeated = false;
        if let Some(tok) = self.peek()
            && (tok.is_kw("repeated") || tok.is_kw("optional") || tok.is_kw("required"))
        {
            is_repeated = tok.is_kw("repeated");
            self.pos += 1;
        }

        let (display_type, ref_types) = if self.peek().is_some_and(|t| t.is_kw("map"))
            && matches!(
                self.tokens.get(self.pos + 1).map(|t| &t.kind),
                Some(TokKind::LAngle)
            ) {
            self.pos += 2; // `map` `<`
            let key_ty = self.read_dotted_name()?;
            if !matches!(self.peek().map(|t| &t.kind), Some(TokKind::Comma)) {
                let l = self.peek().map(|t| t.line);
                return Err(self.err(
                    l,
                    "expected `,` inside `map<K, V>`",
                    "Use `map<string, ValueType>`.",
                ));
            }
            self.pos += 1;
            let val_ty = self.read_dotted_name()?;
            if !matches!(self.peek().map(|t| &t.kind), Some(TokKind::RAngle)) {
                let l = self.peek().map(|t| t.line);
                return Err(self.err(
                    l,
                    "expected `>` closing `map<K, V>`",
                    "Close the map type with `>`.",
                ));
            }
            self.pos += 1;
            is_repeated = true;
            (format!("Map~{key_ty}, {val_ty}~"), vec![val_ty])
        } else {
            let ty = self.read_dotted_name()?;
            let disp = if is_repeated {
                format!("List~{ty}~")
            } else {
                ty.clone()
            };
            (disp, vec![ty])
        };

        let field_name = self.expect_ident("field name")?;
        // Handle proto2 `group` fields if encountered
        if matches!(self.peek().map(|t| &t.kind), Some(TokKind::Eq)) {
            self.pos += 1;
            if matches!(self.peek().map(|t| &t.kind), Some(TokKind::Number(_))) {
                self.pos += 1;
            }
            self.skip_bracket_options()?;
            if matches!(self.peek().map(|t| &t.kind), Some(TokKind::LBrace)) {
                self.skip_brace_block()?;
            } else if matches!(self.peek().map(|t| &t.kind), Some(TokKind::Semi)) {
                self.pos += 1;
            }
        } else {
            self.skip_until_semi()?;
        }

        Ok(ProtoField {
            name: field_name,
            display_type,
            ref_types,
            is_repeated,
            oneof_group: oneof_group.map(str::to_string),
        })
    }

    fn parse_enum(&mut self, parent_prefix: Option<&str>) -> Result<()> {
        let name = self.expect_ident("enum name")?;
        let full_name = match parent_prefix {
            Some(p) => format!("{p}.{name}"),
            None => name,
        };
        let open = self.peek().cloned();
        if !matches!(open.as_ref().map(|t| &t.kind), Some(TokKind::LBrace)) {
            return Err(self.err(
                open.map(|t| t.line),
                format!("expected `{{` after `enum {full_name}`"),
                "Enclose enum constants in `{ ... }`.",
            ));
        }
        let open_line = open.unwrap().line;
        self.pos += 1;

        let mut values = Vec::new();
        while let Some(tok) = self.peek().cloned() {
            if matches!(tok.kind, TokKind::RBrace) {
                self.pos += 1;
                if !self.model.entities.contains_key(&full_name) {
                    charge_source_nodes(
                        SourceFormat::Protobuf,
                        Some(open_line),
                        1,
                        "Protobuf entity",
                    )?;
                }
                self.model.entities.insert(
                    full_name.clone(),
                    ProtoEntity {
                        kind: EntityKind::Enum,
                        parent_message: parent_prefix.map(str::to_string),
                        fields: Vec::new(),
                        enum_values: values,
                        rpcs: Vec::new(),
                    },
                );
                return Ok(());
            }
            if matches!(tok.kind, TokKind::Semi) {
                self.pos += 1;
                continue;
            }
            if tok.is_kw("option") || tok.is_kw("reserved") {
                self.pos += 1;
                self.skip_until_semi()?;
                continue;
            }
            let val_name = self.expect_ident("enum constant")?;
            if matches!(self.peek().map(|t| &t.kind), Some(TokKind::Eq)) {
                self.pos += 1;
                if matches!(self.peek().map(|t| &t.kind), Some(TokKind::Number(_))) {
                    self.pos += 1;
                }
            }
            self.skip_bracket_options()?;
            if matches!(self.peek().map(|t| &t.kind), Some(TokKind::Semi)) {
                self.pos += 1;
            }
            values.push(val_name);
        }

        Err(self.err(
            Some(open_line),
            format!("unclosed `{{` in `enum {full_name}`"),
            "Add closing `}`.",
        ))
    }

    fn parse_service(&mut self) -> Result<()> {
        let name = self.expect_ident("service name")?;
        let open = self.peek().cloned();
        if !matches!(open.as_ref().map(|t| &t.kind), Some(TokKind::LBrace)) {
            return Err(self.err(
                open.map(|t| t.line),
                format!("expected `{{` after `service {name}`"),
                "Enclose RPC methods in `{ ... }`.",
            ));
        }
        let open_line = open.unwrap().line;
        self.pos += 1;

        let mut rpcs = Vec::new();
        while let Some(tok) = self.peek().cloned() {
            if matches!(tok.kind, TokKind::RBrace) {
                self.pos += 1;
                if !self.model.entities.contains_key(&name) {
                    charge_source_nodes(
                        SourceFormat::Protobuf,
                        Some(open_line),
                        1,
                        "Protobuf entity",
                    )?;
                }
                self.model.entities.insert(
                    name.clone(),
                    ProtoEntity {
                        kind: EntityKind::Service,
                        parent_message: None,
                        fields: Vec::new(),
                        enum_values: Vec::new(),
                        rpcs,
                    },
                );
                return Ok(());
            }
            if matches!(tok.kind, TokKind::Semi) {
                self.pos += 1;
                continue;
            }
            if tok.is_kw("option") {
                self.pos += 1;
                self.skip_until_semi()?;
                continue;
            }
            if tok.is_kw("rpc") {
                self.pos += 1;
                let rpc_name = self.expect_ident("rpc method name")?;
                if !matches!(self.peek().map(|t| &t.kind), Some(TokKind::LParen)) {
                    let l = self.peek().map(|t| t.line);
                    return Err(self.err(
                        l,
                        format!("expected `(` in `rpc {rpc_name}`"),
                        "Write `rpc Name(Req) returns (Resp);`.",
                    ));
                }
                self.pos += 1;
                let req_stream = self.peek().is_some_and(|t| t.is_kw("stream"));
                if req_stream {
                    self.pos += 1;
                }
                let req = self.read_dotted_name()?;
                if !matches!(self.peek().map(|t| &t.kind), Some(TokKind::RParen)) {
                    let l = self.peek().map(|t| t.line);
                    return Err(self.err(
                        l,
                        "expected `)` after RPC request type",
                        "Write `rpc Name(Req) returns (Resp);`.",
                    ));
                }
                self.pos += 1;
                if !self.peek().is_some_and(|t| t.is_kw("returns")) {
                    let l = self.peek().map(|t| t.line);
                    return Err(self.err(
                        l,
                        "expected `returns` in RPC definition",
                        "Write `rpc Name(Req) returns (Resp);`.",
                    ));
                }
                self.pos += 1;
                if !matches!(self.peek().map(|t| &t.kind), Some(TokKind::LParen)) {
                    let l = self.peek().map(|t| t.line);
                    return Err(self.err(
                        l,
                        "expected `(` after `returns`",
                        "Write `returns (ResponseType)`.",
                    ));
                }
                self.pos += 1;
                let resp_stream = self.peek().is_some_and(|t| t.is_kw("stream"));
                if resp_stream {
                    self.pos += 1;
                }
                let resp = self.read_dotted_name()?;
                if !matches!(self.peek().map(|t| &t.kind), Some(TokKind::RParen)) {
                    let l = self.peek().map(|t| t.line);
                    return Err(self.err(
                        l,
                        "expected `)` after RPC response type",
                        "Write `returns (ResponseType)`.",
                    ));
                }
                self.pos += 1;
                if matches!(self.peek().map(|t| &t.kind), Some(TokKind::LBrace)) {
                    self.skip_brace_block()?;
                } else if matches!(self.peek().map(|t| &t.kind), Some(TokKind::Semi)) {
                    self.pos += 1;
                }
                rpcs.push(ProtoRpc {
                    name: rpc_name,
                    req,
                    resp,
                    req_stream,
                    resp_stream,
                });
                continue;
            }
            return Err(self.err(
                Some(tok.line),
                "expected `rpc` or `option` inside `service`",
                "Define RPC methods as `rpc MethodName(Request) returns (Response);`.",
            ));
        }

        Err(self.err(
            Some(open_line),
            format!("unclosed `{{` in `service {name}`"),
            "Add closing `}`.",
        ))
    }
}

fn resolve_entity<'a>(
    entities: &'a BTreeMap<String, ProtoEntity>,
    owner: &str,
    package: Option<&str>,
    raw_ref: &str,
) -> Option<&'a str> {
    let trimmed = raw_ref.trim_start_matches('.');
    // 1. Check nested inside enclosing message (or ancestor scopes)
    let mut scope = Some(owner);
    while let Some(s) = scope {
        let candidate = format!("{s}.{trimmed}");
        if let Some((k, _)) = entities.get_key_value(&candidate) {
            return Some(k.as_str());
        }
        scope = s.rsplit_once('.').map(|(parent, _)| parent);
    }
    // 2. Exact top-level match
    if let Some((k, _)) = entities.get_key_value(trimmed) {
        return Some(k.as_str());
    }
    // 3. Strip current package prefix (`pkg.Msg` -> `Msg`)
    if let Some(pkg) = package
        && let Some(stripped) = trimmed
            .strip_prefix(pkg)
            .and_then(|rest| rest.strip_prefix('.'))
        && let Some((k, _)) = entities.get_key_value(stripped)
    {
        return Some(k.as_str());
    }
    // 4. Short-name fallback if unique
    let short = trimmed.rsplit('.').next().unwrap_or(trimmed);
    let mut matches = entities
        .keys()
        .filter(|k| k.rsplit('.').next().unwrap_or(k) == short);
    let first = matches.next()?;
    matches.next().is_none().then_some(first.as_str())
}

/// Transpiles `.proto` (`proto2` / `proto3`) schema into Mermaid `classDiagram`.
pub(crate) fn transpile(input: &str) -> Result<String> {
    let clean = prepare_input(SourceFormat::Protobuf, input)?;
    let tokens = tokenize(clean)?;
    if tokens.is_empty() {
        return Err(diagram_err(
            SourceFormat::Protobuf,
            None,
            "empty_input",
            "Protobuf input contains only comments or whitespace",
            "Define at least one `message`, `enum`, or `service`.",
        ));
    }

    let mut parser = Parser {
        tokens: &tokens,
        pos: 0,
        model: ProtoModel {
            package: None,
            entities: BTreeMap::new(),
        },
    };
    parser.parse_top_level()?;

    if parser.model.entities.is_empty() {
        return Err(diagram_err(
            SourceFormat::Protobuf,
            Some(1),
            "no_definitions",
            "no Protobuf `message`, `enum`, or `service` definitions found",
            "Include at least one `message`, `enum`, or `service` block.",
        ));
    }

    let mut ids = IdRegistry::default();
    let mut entity_ids = BTreeMap::new();
    for name in parser.model.entities.keys() {
        entity_ids.insert(name.clone(), ids.intern_mermaid(name, "Msg"));
    }

    let mut out = String::from("classDiagram\n");
    for (name, ent) in &parser.model.entities {
        let id = &entity_ids[name];
        let display = escape_mermaid_quoted(name, 64).replace(['[', ']'], "_");
        if id == name {
            let _ = writeln!(out, "    class {id} {{");
        } else {
            let _ = writeln!(out, "    class {id}[\"{display}\"] {{");
        }
        match ent.kind {
            EntityKind::Enum => out.push_str("        <<enumeration>>\n"),
            EntityKind::Service => out.push_str("        <<service>>\n"),
            EntityKind::Message => {}
        }
        for val in &ent.enum_values {
            let _ = writeln!(out, "        {}", sanitize_class_field_type(val));
        }
        for field in &ent.fields {
            let ftype = sanitize_class_field_type(&field.display_type);
            let fname = match &field.oneof_group {
                Some(group) => sanitize_class_field_type(&format!("{group}.{}", field.name)),
                None => sanitize_class_field_type(&field.name),
            };
            let _ = writeln!(out, "        +{fname}: {ftype}");
        }
        for rpc in &ent.rpcs {
            let req_prefix = if rpc.req_stream { "stream " } else { "" };
            let resp_prefix = if rpc.resp_stream { "stream " } else { "" };
            let sig = sanitize_class_method_text(&format!(
                "+{}({req_prefix}{}): {resp_prefix}{}",
                rpc.name, rpc.req, rpc.resp
            ));
            let _ = writeln!(out, "        {sig}");
        }
        out.push_str("    }\n");
    }

    let pkg = parser.model.package.as_deref();
    let mut seen_edges = BTreeSet::new();
    for (name, ent) in &parser.model.entities {
        let from_id = &entity_ids[name];
        if let Some(parent_name) = &ent.parent_message
            && let Some(parent_id) = entity_ids.get(parent_name)
            && seen_edges.insert((parent_id.clone(), from_id.clone(), "nest".to_string()))
        {
            charge_source_edges(SourceFormat::Protobuf, Some(1), 1, "Protobuf relation")?;
            let _ = writeln!(out, "    {parent_id} *-- {from_id} : nested");
        }
        for field in &ent.fields {
            for r in &field.ref_types {
                if let Some(target_name) = resolve_entity(&parser.model.entities, name, pkg, r) {
                    let target_id = &entity_ids[target_name];
                    let lbl = escape_mermaid_quoted(&field.name, 36);
                    if seen_edges.insert((from_id.clone(), target_id.clone(), lbl.clone())) {
                        charge_source_edges(
                            SourceFormat::Protobuf,
                            Some(1),
                            1,
                            "Protobuf relation",
                        )?;
                        let card = if field.is_repeated { " \"*\"" } else { "" };
                        let _ = writeln!(out, "    {from_id} -->{card} {target_id} : \"{lbl}\"");
                    }
                }
            }
        }
        for rpc in &ent.rpcs {
            if let Some(req_target) = resolve_entity(&parser.model.entities, name, pkg, &rpc.req) {
                let target_id = &entity_ids[req_target];
                let lbl = escape_mermaid_quoted(&rpc.name, 36);
                if seen_edges.insert((from_id.clone(), target_id.clone(), format!("req:{lbl}"))) {
                    charge_source_edges(SourceFormat::Protobuf, Some(1), 1, "Protobuf relation")?;
                    let _ = writeln!(out, "    {from_id} ..> {target_id} : \"{lbl}\"");
                }
            }
            if let Some(resp_target) = resolve_entity(&parser.model.entities, name, pkg, &rpc.resp)
            {
                let target_id = &entity_ids[resp_target];
                let lbl = escape_mermaid_quoted(&format!("returns {}", rpc.resp), 36);
                if seen_edges.insert((from_id.clone(), target_id.clone(), format!("resp:{lbl}"))) {
                    charge_source_edges(SourceFormat::Protobuf, Some(1), 1, "Protobuf relation")?;
                    let _ = writeln!(out, "    {from_id} ..> {target_id} : \"{lbl}\"");
                }
            }
        }
    }

    Ok(out)
}
