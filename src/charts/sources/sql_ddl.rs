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

//! Transpiler from SQL DDL (`CREATE TABLE`, `ALTER TABLE ... FOREIGN KEY`,
//! PostgreSQL / MySQL / SQLite common subset) to Mermaid `erDiagram`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use super::SourceFormat;
use super::common::{
    IdRegistry, charge_source_edges, charge_source_nodes, check_source_nesting, diagram_err,
    escape_mermaid_quoted, prepare_input,
};
use crate::Result;

#[derive(Clone, Debug, PartialEq, Eq)]
enum TokKind {
    Word(String),
    QuotedIdent(String),
    StringLit(String),
    Number(String),
    LParen,
    RParen,
    Comma,
    Semi,
    Dot,
    Eq,
    Other(char),
}

#[derive(Clone, Debug)]
struct Token {
    kind: TokKind,
    line: usize,
}

impl Token {
    fn is_kw(&self, kw: &str) -> bool {
        matches!(&self.kind, TokKind::Word(w) if w.eq_ignore_ascii_case(kw))
    }

    fn as_ident(&self) -> Option<&str> {
        match &self.kind {
            TokKind::Word(s) | TokKind::QuotedIdent(s) => Some(s.as_str()),
            _ => None,
        }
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

        // `-- ...` line comment or MySQL `# ...` line comment
        if input[i..].starts_with("--") || ch == '#' {
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }

        // `/* ... */` block comment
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
                    SourceFormat::SqlDdl,
                    Some(start_line),
                    "syntax_error",
                    "unterminated SQL `/* ... */` block comment",
                    "Close the block comment with `*/`.",
                ));
            }
            continue;
        }

        let tok_line = line;

        // Quoted identifiers: `"..."`, `` `...` ``
        if ch == '"' || ch == '`' {
            let quote = ch;
            i += 1;
            let mut buf = String::new();
            let mut closed = false;
            while i < len {
                let c = input[i..].chars().next().unwrap();
                if c == quote {
                    if i + 1 < len && bytes[i + 1] == quote as u8 {
                        buf.push(quote);
                        i += 2;
                        continue;
                    }
                    i += 1;
                    closed = true;
                    break;
                }
                if c == '\n' {
                    line += 1;
                }
                buf.push(c);
                i += c.len_utf8();
            }
            if !closed {
                return Err(diagram_err(
                    SourceFormat::SqlDdl,
                    Some(tok_line),
                    "syntax_error",
                    format!("unterminated quoted identifier `{quote}...`"),
                    format!("Add the closing `{quote}` around the identifier."),
                ));
            }
            tokens.push(Token {
                kind: TokKind::QuotedIdent(buf),
                line: tok_line,
            });
            continue;
        }

        // Single-quoted string literal `'...'`
        if ch == '\'' {
            i += 1;
            let mut buf = String::new();
            let mut closed = false;
            while i < len {
                let c = input[i..].chars().next().unwrap();
                if c == '\\' && i + 1 < len {
                    let next = input[i + 1..].chars().next().unwrap();
                    buf.push(next);
                    if next == '\n' {
                        line += 1;
                    }
                    i += 1 + next.len_utf8();
                    continue;
                }
                if c == '\'' {
                    if i + 1 < len && bytes[i + 1] == b'\'' {
                        buf.push('\'');
                        i += 2;
                        continue;
                    }
                    i += 1;
                    closed = true;
                    break;
                }
                if c == '\n' {
                    line += 1;
                }
                buf.push(c);
                i += c.len_utf8();
            }
            if !closed {
                return Err(diagram_err(
                    SourceFormat::SqlDdl,
                    Some(tok_line),
                    "syntax_error",
                    "unterminated SQL string literal `'...'`",
                    "Close the single-quoted string literal with `'`.",
                ));
            }
            tokens.push(Token {
                kind: TokKind::StringLit(buf),
                line: tok_line,
            });
            continue;
        }

        // Single-character punctuation
        let punct = match ch {
            '(' => Some(TokKind::LParen),
            ')' => Some(TokKind::RParen),
            ',' => Some(TokKind::Comma),
            ';' => Some(TokKind::Semi),
            '.' => Some(TokKind::Dot),
            '=' => Some(TokKind::Eq),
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

        // Numeric literal
        if ch.is_ascii_digit() {
            let start = i;
            while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                i += 1;
            }
            tokens.push(Token {
                kind: TokKind::Number(input[start..i].to_string()),
                line: tok_line,
            });
            continue;
        }

        // Word / unquoted identifier
        if ch.is_ascii_alphabetic() || ch == '_' || !ch.is_ascii() {
            let start = i;
            i += ch.len_utf8();
            while i < len {
                let c = input[i..].chars().next().unwrap();
                if c.is_ascii_alphanumeric() || c == '_' || c == '$' || !c.is_ascii() {
                    i += c.len_utf8();
                } else {
                    break;
                }
            }
            tokens.push(Token {
                kind: TokKind::Word(input[start..i].to_string()),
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

#[derive(Clone, Debug)]
struct SqlColumn {
    name: String,
    sql_type: String,
    pk: bool,
    fk: bool,
    uk: bool,
    not_null: bool,
    comment: Option<String>,
}

#[derive(Clone, Debug)]
struct SqlTable {
    key: String,
    display_name: String,
    columns: Vec<SqlColumn>,
}

#[derive(Clone, Debug)]
struct SqlRelation {
    from_table: String,
    to_table: String,
    from_cols: Vec<String>,
    nullable: bool,
    one_to_one: bool,
}

#[derive(Default)]
struct Schema {
    tables: Vec<SqlTable>,
    table_index: BTreeMap<String, usize>,
    relations: Vec<SqlRelation>,
}

impl Schema {
    fn ensure_table(&mut self, name: &str, line: usize) -> Result<usize> {
        let key = name.to_ascii_lowercase();
        if let Some(&idx) = self.table_index.get(&key) {
            return Ok(idx);
        }
        charge_source_nodes(SourceFormat::SqlDdl, Some(line), 1, "SQL table")?;
        let idx = self.tables.len();
        self.table_index.insert(key, idx);
        self.tables.push(SqlTable {
            key: name.to_string(),
            display_name: name.to_string(),
            columns: Vec::new(),
        });
        Ok(idx)
    }

    fn find_table(&self, name: &str) -> Option<usize> {
        let key = name.to_ascii_lowercase();
        if let Some(&idx) = self.table_index.get(&key) {
            return Some(idx);
        }
        let short = key.rsplit('.').next().unwrap_or(&key);
        let mut matches = self.tables.iter().enumerate().filter(|(_, t)| {
            let tk = t.key.to_ascii_lowercase();
            tk.rsplit('.').next().unwrap_or(&tk) == short
        });
        let first = matches.next()?;
        if matches.next().is_none() {
            Some(first.0)
        } else {
            None
        }
    }

    fn resolve_or_stub_table(&mut self, name: &str, line: usize) -> Result<usize> {
        if let Some(idx) = self.find_table(name) {
            Ok(idx)
        } else {
            self.ensure_table(name, line)
        }
    }
}

fn split_statements(tokens: &[Token]) -> Result<Vec<&[Token]>> {
    let mut stmts = Vec::new();
    let mut start = 0usize;
    let mut depth = 0usize;
    let mut open_line = 1usize;

    for (idx, tok) in tokens.iter().enumerate() {
        match tok.kind {
            TokKind::LParen => {
                if depth == 0 {
                    open_line = tok.line;
                }
                depth += 1;
                check_source_nesting(
                    SourceFormat::SqlDdl,
                    Some(tok.line),
                    depth,
                    "SQL parentheses",
                )?;
            }
            TokKind::RParen => {
                if depth == 0 {
                    return Err(diagram_err(
                        SourceFormat::SqlDdl,
                        Some(tok.line),
                        "syntax_error",
                        "unexpected `)` without matching `(`",
                        "Check parentheses in column types or constraints.",
                    ));
                }
                depth -= 1;
            }
            TokKind::Semi if depth == 0 => {
                if idx > start {
                    stmts.push(&tokens[start..idx]);
                }
                start = idx + 1;
            }
            _ => {}
        }
    }

    if depth > 0 {
        return Err(diagram_err(
            SourceFormat::SqlDdl,
            Some(open_line),
            "syntax_error",
            "unclosed `(` in SQL DDL statement",
            "Close the parenthesized column or constraint list with `)`.",
        ));
    }
    if start < tokens.len() {
        stmts.push(&tokens[start..]);
    }
    Ok(stmts)
}

fn split_top_level_commas(tokens: &[Token]) -> Vec<&[Token]> {
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut depth = 0usize;
    for (idx, tok) in tokens.iter().enumerate() {
        match tok.kind {
            TokKind::LParen => depth += 1,
            TokKind::RParen => depth = depth.saturating_sub(1),
            TokKind::Comma if depth == 0 => {
                if idx > start {
                    parts.push(&tokens[start..idx]);
                }
                start = idx + 1;
            }
            _ => {}
        }
    }
    if start < tokens.len() {
        parts.push(&tokens[start..]);
    }
    parts
}

fn parse_qualified_name(tokens: &[Token], pos: &mut usize) -> Option<String> {
    let first = tokens.get(*pos)?.as_ident()?.to_string();
    *pos += 1;
    let mut name = first;
    while matches!(tokens.get(*pos).map(|t| &t.kind), Some(TokKind::Dot)) {
        if let Some(next_ident) = tokens.get(*pos + 1).and_then(Token::as_ident) {
            name.push('.');
            name.push_str(next_ident);
            *pos += 2;
        } else {
            break;
        }
    }
    Some(name)
}

fn find_matching_paren(tokens: &[Token], open_idx: usize) -> Option<usize> {
    if !matches!(tokens.get(open_idx).map(|t| &t.kind), Some(TokKind::LParen)) {
        return None;
    }
    let mut depth = 0usize;
    for (i, tok) in tokens.iter().enumerate().skip(open_idx) {
        match tok.kind {
            TokKind::LParen => depth += 1,
            TokKind::RParen => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

fn parse_ident_list(tokens: &[Token], pos: &mut usize) -> Option<Vec<String>> {
    if !matches!(tokens.get(*pos).map(|t| &t.kind), Some(TokKind::LParen)) {
        return None;
    }
    let close = find_matching_paren(tokens, *pos)?;
    let inner = &tokens[*pos + 1..close];
    let cols: Vec<String> = split_top_level_commas(inner)
        .into_iter()
        .filter_map(|part| part.first().and_then(Token::as_ident).map(str::to_string))
        .collect();
    *pos = close + 1;
    Some(cols)
}

fn is_column_constraint_start(tok: &Token) -> bool {
    let TokKind::Word(w) = &tok.kind else {
        return false;
    };
    matches!(
        w.to_ascii_uppercase().as_str(),
        "NOT"
            | "NULL"
            | "PRIMARY"
            | "UNIQUE"
            | "DEFAULT"
            | "REFERENCES"
            | "CHECK"
            | "CONSTRAINT"
            | "GENERATED"
            | "AUTO_INCREMENT"
            | "AUTOINCREMENT"
            | "IDENTITY"
            | "COLLATE"
            | "COMMENT"
            | "ON"
            | "AS"
            | "VIRTUAL"
            | "STORED"
    )
}

fn format_type_tokens(tokens: &[Token]) -> String {
    let mut out = String::new();
    let mut paren_depth = 0usize;
    for tok in tokens {
        match &tok.kind {
            TokKind::Word(w) | TokKind::QuotedIdent(w) => {
                if !out.is_empty() && !out.ends_with('(') && !out.ends_with(',') && paren_depth == 0
                {
                    out.push('_');
                }
                out.push_str(&w.replace('"', ""));
            }
            TokKind::Number(n) => {
                if !out.is_empty()
                    && !out.ends_with('(')
                    && !out.ends_with(',')
                    && !out.ends_with('_')
                {
                    out.push('_');
                }
                out.push_str(n);
            }
            TokKind::StringLit(s) => {
                out.push('\'');
                for c in s.chars() {
                    if c == '"' {
                        continue;
                    }
                    if c.is_whitespace() {
                        out.push('_');
                    } else {
                        out.push(c);
                    }
                }
                out.push('\'');
            }
            TokKind::LParen => {
                out.push('(');
                paren_depth += 1;
            }
            TokKind::RParen => {
                out.push(')');
                paren_depth = paren_depth.saturating_sub(1);
            }
            TokKind::Comma => out.push(','),
            TokKind::Dot => out.push('.'),
            TokKind::Other('[') => out.push('['),
            TokKind::Other(']') => out.push(']'),
            TokKind::Eq => out.push('='),
            TokKind::Semi => {}
            TokKind::Other(c) => out.push(*c),
        }
    }
    if out.is_empty() {
        "any".to_string()
    } else {
        out
    }
}

fn skip_balanced_if_paren(tokens: &[Token], pos: &mut usize) {
    if matches!(tokens.get(*pos).map(|t| &t.kind), Some(TokKind::LParen))
        && let Some(close) = find_matching_paren(tokens, *pos)
    {
        *pos = close + 1;
    }
}

fn is_table_constraint_item(item: &[Token]) -> bool {
    let Some(first) = item.first() else {
        return false;
    };
    let TokKind::Word(w) = &first.kind else {
        return false;
    };
    let upper = w.to_ascii_uppercase();
    match upper.as_str() {
        "CONSTRAINT" | "PRIMARY" | "FOREIGN" | "CHECK" | "EXCLUDE" => true,
        "UNIQUE" => item.get(1).is_some_and(|t| {
            matches!(t.kind, TokKind::LParen)
                || t.is_kw("KEY")
                || t.is_kw("INDEX")
                || matches!(&t.kind, TokKind::Word(_) | TokKind::QuotedIdent(_))
                    && item
                        .get(2)
                        .is_some_and(|n| matches!(n.kind, TokKind::LParen))
        }),
        "KEY" | "INDEX" | "FULLTEXT" | "SPATIAL" => item.get(1).is_some_and(|t| {
            matches!(t.kind, TokKind::LParen)
                || t.is_kw("KEY")
                || t.is_kw("INDEX")
                || item
                    .get(2)
                    .is_some_and(|n| matches!(n.kind, TokKind::LParen))
        }),
        _ => false,
    }
}

fn apply_table_constraint(
    item: &[Token],
    table_idx: usize,
    schema: &mut Schema,
    pending_fks: &mut Vec<(usize, Vec<String>, String, usize)>,
) {
    let mut pos = 0usize;
    if item.get(pos).is_some_and(|t| t.is_kw("CONSTRAINT")) {
        pos += 1;
        if item.get(pos).and_then(Token::as_ident).is_some() {
            pos += 1;
        }
    }
    let Some(kw) = item.get(pos) else {
        return;
    };
    if kw.is_kw("PRIMARY") && item.get(pos + 1).is_some_and(|t| t.is_kw("KEY")) {
        pos += 2;
        if let Some(cols) = parse_ident_list(item, &mut pos) {
            for col in cols {
                if let Some(c) = schema.tables[table_idx]
                    .columns
                    .iter_mut()
                    .find(|c| c.name.eq_ignore_ascii_case(&col))
                {
                    c.pk = true;
                    c.not_null = true;
                }
            }
        }
        return;
    }
    if kw.is_kw("UNIQUE") {
        pos += 1;
        if item
            .get(pos)
            .is_some_and(|t| t.is_kw("KEY") || t.is_kw("INDEX"))
        {
            pos += 1;
        }
        if !matches!(item.get(pos).map(|t| &t.kind), Some(TokKind::LParen))
            && item.get(pos).and_then(Token::as_ident).is_some()
        {
            pos += 1;
        }
        if let Some(cols) = parse_ident_list(item, &mut pos) {
            for col in cols {
                if let Some(c) = schema.tables[table_idx]
                    .columns
                    .iter_mut()
                    .find(|c| c.name.eq_ignore_ascii_case(&col))
                {
                    c.uk = true;
                }
            }
        }
        return;
    }
    if kw.is_kw("FOREIGN") && item.get(pos + 1).is_some_and(|t| t.is_kw("KEY")) {
        pos += 2;
        if !matches!(item.get(pos).map(|t| &t.kind), Some(TokKind::LParen))
            && item.get(pos).and_then(Token::as_ident).is_some()
        {
            pos += 1;
        }
        let Some(fk_cols) = parse_ident_list(item, &mut pos) else {
            return;
        };
        while pos < item.len() && !item[pos].is_kw("REFERENCES") {
            pos += 1;
        }
        if item.get(pos).is_some_and(|t| t.is_kw("REFERENCES")) {
            let ref_line = item[pos].line;
            pos += 1;
            if let Some(ref_table) = parse_qualified_name(item, &mut pos) {
                for col in &fk_cols {
                    if let Some(c) = schema.tables[table_idx]
                        .columns
                        .iter_mut()
                        .find(|c| c.name.eq_ignore_ascii_case(col))
                    {
                        c.fk = true;
                    }
                }
                pending_fks.push((table_idx, fk_cols, ref_table, ref_line));
            }
        }
    }
}

fn parse_column_item(
    item: &[Token],
    table_idx: usize,
    schema: &mut Schema,
    pending_fks: &mut Vec<(usize, Vec<String>, String, usize)>,
) -> Result<()> {
    let Some(name) = item.first().and_then(Token::as_ident).map(str::to_string) else {
        let line = item.first().map(|t| t.line);
        return Err(diagram_err(
            SourceFormat::SqlDdl,
            line,
            "syntax_error",
            "expected column name in CREATE TABLE definition",
            "Each column entry must start with `<column_name> <type>`.",
        ));
    };

    let mut pos = 1usize;
    let mut type_end = pos;
    let mut paren_depth = 0usize;
    while type_end < item.len() {
        let tok = &item[type_end];
        match tok.kind {
            TokKind::LParen => {
                paren_depth += 1;
                type_end += 1;
                continue;
            }
            TokKind::RParen => {
                paren_depth = paren_depth.saturating_sub(1);
                type_end += 1;
                continue;
            }
            _ => {}
        }
        if paren_depth == 0 && is_column_constraint_start(tok) {
            break;
        }
        type_end += 1;
    }

    let sql_type = if type_end > pos {
        format_type_tokens(&item[pos..type_end])
    } else {
        "any".to_string()
    };
    pos = type_end;

    let mut pk = false;
    let mut fk = false;
    let mut uk = false;
    let mut not_null = false;
    let mut comment: Option<String> = None;

    while pos < item.len() {
        let tok = &item[pos];
        if tok.is_kw("PRIMARY") && item.get(pos + 1).is_some_and(|t| t.is_kw("KEY")) {
            pk = true;
            not_null = true;
            pos += 2;
            continue;
        }
        if tok.is_kw("NOT") && item.get(pos + 1).is_some_and(|t| t.is_kw("NULL")) {
            not_null = true;
            pos += 2;
            continue;
        }
        if tok.is_kw("UNIQUE") {
            uk = true;
            pos += 1;
            continue;
        }
        if tok.is_kw("COMMENT")
            && let Some(TokKind::StringLit(text)) = item.get(pos + 1).map(|t| &t.kind)
        {
            comment = Some(text.clone());
            pos += 2;
            continue;
        }
        if tok.is_kw("REFERENCES") {
            let ref_line = tok.line;
            pos += 1;
            if let Some(ref_table) = parse_qualified_name(item, &mut pos) {
                fk = true;
                let _ = parse_ident_list(item, &mut pos);
                pending_fks.push((table_idx, vec![name.clone()], ref_table, ref_line));
                continue;
            }
        }
        if tok.is_kw("CHECK") || tok.is_kw("DEFAULT") || tok.is_kw("AS") {
            pos += 1;
            skip_balanced_if_paren(item, &mut pos);
            continue;
        }
        pos += 1;
    }

    schema.tables[table_idx].columns.push(SqlColumn {
        name,
        sql_type,
        pk,
        fk,
        uk,
        not_null,
        comment,
    });
    Ok(())
}

fn parse_create_table(
    stmt: &[Token],
    schema: &mut Schema,
    pending_fks: &mut Vec<(usize, Vec<String>, String, usize)>,
) -> Result<()> {
    let mut pos = 1usize; // after CREATE
    if stmt
        .get(pos)
        .is_some_and(|t| t.is_kw("TEMP") || t.is_kw("TEMPORARY"))
    {
        pos += 1;
    }
    if !stmt.get(pos).is_some_and(|t| t.is_kw("TABLE")) {
        return Ok(());
    }
    pos += 1;
    if stmt.get(pos).is_some_and(|t| t.is_kw("IF"))
        && stmt.get(pos + 1).is_some_and(|t| t.is_kw("NOT"))
        && stmt.get(pos + 2).is_some_and(|t| t.is_kw("EXISTS"))
    {
        pos += 3;
    }
    let Some(table_name) = parse_qualified_name(stmt, &mut pos) else {
        return Err(diagram_err(
            SourceFormat::SqlDdl,
            stmt.first().map(|t| t.line),
            "syntax_error",
            "expected table name after `CREATE TABLE`",
            "Write `CREATE TABLE table_name (column_name type, ...);`.",
        ));
    };
    let Some(open_paren) = stmt.get(pos) else {
        return Err(diagram_err(
            SourceFormat::SqlDdl,
            stmt.last().map(|t| t.line),
            "syntax_error",
            format!("expected `(` after `CREATE TABLE {table_name}`"),
            "Include column definitions in parentheses: `CREATE TABLE name (id INT PRIMARY KEY);`.",
        ));
    };
    if !matches!(open_paren.kind, TokKind::LParen) {
        return Err(diagram_err(
            SourceFormat::SqlDdl,
            Some(open_paren.line),
            "syntax_error",
            format!("expected `(` after `CREATE TABLE {table_name}`"),
            "Include column definitions in parentheses.",
        ));
    }
    let close_paren = find_matching_paren(stmt, pos).ok_or_else(|| {
        diagram_err(
            SourceFormat::SqlDdl,
            Some(open_paren.line),
            "syntax_error",
            format!("unclosed `(` in `CREATE TABLE {table_name}`"),
            "Add closing `)` after the column definitions.",
        )
    })?;

    let table_line = stmt.first().map_or(open_paren.line, |t| t.line);
    let table_idx = schema.ensure_table(&table_name, table_line)?;
    let body = &stmt[pos + 1..close_paren];
    let items = split_top_level_commas(body);

    let mut table_constraints: Vec<&[Token]> = Vec::new();
    for item in items {
        if item.is_empty() {
            continue;
        }
        if is_table_constraint_item(item) {
            table_constraints.push(item);
        } else {
            parse_column_item(item, table_idx, schema, pending_fks)?;
        }
    }
    for item in table_constraints {
        apply_table_constraint(item, table_idx, schema, pending_fks);
    }
    Ok(())
}

fn parse_alter_table(
    stmt: &[Token],
    schema: &mut Schema,
    pending_fks: &mut Vec<(usize, Vec<String>, String, usize)>,
) -> Result<()> {
    let mut pos = 1usize; // after ALTER
    if !stmt.get(pos).is_some_and(|t| t.is_kw("TABLE")) {
        return Ok(());
    }
    pos += 1;
    if stmt.get(pos).is_some_and(|t| t.is_kw("ONLY")) {
        pos += 1;
    }
    if stmt.get(pos).is_some_and(|t| t.is_kw("IF"))
        && stmt.get(pos + 1).is_some_and(|t| t.is_kw("EXISTS"))
    {
        pos += 2;
    }
    let Some(table_name) = parse_qualified_name(stmt, &mut pos) else {
        return Ok(());
    };
    let table_line = stmt.first().map_or(1, |t| t.line);
    let table_idx = schema.resolve_or_stub_table(&table_name, table_line)?;
    for clause in split_top_level_commas(&stmt[pos..]) {
        let mut cpos = 0usize;
        if clause.get(cpos).is_some_and(|t| t.is_kw("ADD")) {
            cpos += 1;
            if cpos < clause.len() {
                if is_table_constraint_item(&clause[cpos..]) {
                    apply_table_constraint(&clause[cpos..], table_idx, schema, pending_fks);
                } else {
                    if clause.get(cpos).is_some_and(|t| t.is_kw("COLUMN")) {
                        cpos += 1;
                    }
                    let _ = parse_column_item(&clause[cpos..], table_idx, schema, pending_fks);
                }
            }
        }
    }
    Ok(())
}

fn is_benign_ddl_statement(stmt: &[Token]) -> bool {
    let Some(first) = stmt.first() else {
        return true;
    };
    let TokKind::Word(w) = &first.kind else {
        return false;
    };
    let upper = w.to_ascii_uppercase();
    match upper.as_str() {
        "SET" | "PRAGMA" | "USE" | "BEGIN" | "COMMIT" | "START" | "COMMENT" | "DROP" => true,
        "CREATE" => stmt.get(1).is_some_and(|t| {
            t.is_kw("INDEX")
                || t.is_kw("UNIQUE")
                || t.is_kw("SCHEMA")
                || t.is_kw("DATABASE")
                || t.is_kw("TYPE")
                || t.is_kw("SEQUENCE")
                || t.is_kw("EXTENSION")
                || t.is_kw("OR")
                || t.is_kw("VIEW")
        }),
        "ALTER" => !stmt.get(1).is_some_and(|t| t.is_kw("TABLE")),
        _ => false,
    }
}

/// Transpiles SQL DDL statements to Mermaid `erDiagram` source text.
pub(crate) fn transpile(input: &str) -> Result<String> {
    let clean = prepare_input(SourceFormat::SqlDdl, input)?;
    let tokens = tokenize(clean)?;
    if tokens.is_empty() {
        return Err(diagram_err(
            SourceFormat::SqlDdl,
            None,
            "empty_input",
            "SQL DDL input contains only comments or whitespace",
            "Provide at least one `CREATE TABLE` statement.",
        ));
    }
    let stmts = split_statements(&tokens)?;

    let mut schema = Schema::default();
    let mut pending_fks: Vec<(usize, Vec<String>, String, usize)> = Vec::new();
    let mut create_table_count = 0usize;
    let mut unrecognized_stmt: Option<(usize, String)> = None;

    for stmt in stmts {
        let Some(first) = stmt.first() else {
            continue;
        };
        if first.is_kw("CREATE")
            && (stmt.get(1).is_some_and(|t| t.is_kw("TABLE"))
                || ((stmt
                    .get(1)
                    .is_some_and(|t| t.is_kw("TEMP") || t.is_kw("TEMPORARY")))
                    && stmt.get(2).is_some_and(|t| t.is_kw("TABLE"))))
        {
            parse_create_table(stmt, &mut schema, &mut pending_fks)?;
            create_table_count += 1;
        } else if first.is_kw("ALTER") && stmt.get(1).is_some_and(|t| t.is_kw("TABLE")) {
            parse_alter_table(stmt, &mut schema, &mut pending_fks)?;
        } else if !is_benign_ddl_statement(stmt) && unrecognized_stmt.is_none() {
            let head: String = stmt
                .iter()
                .take(4)
                .filter_map(Token::as_ident)
                .collect::<Vec<_>>()
                .join(" ");
            unrecognized_stmt = Some((first.line, head));
        }
    }

    if create_table_count == 0 && schema.tables.is_empty() {
        if let Some((line, head)) = unrecognized_stmt {
            return Err(super::common::diagram_err_tagged(
                SourceFormat::SqlDdl,
                Some(line),
                crate::charts::error_codes::ErrorCode::UnsupportedSyntax,
                crate::charts::error_codes::FeatureTag::SqlDdlUnsupportedSyntax,
                format!("unsupported or non-DDL SQL statement `{head}` with no `CREATE TABLE`"),
                "Provide SQL DDL statements (`CREATE TABLE`, `ALTER TABLE ... ADD FOREIGN KEY`) from the PostgreSQL/MySQL/SQLite subset.",
            ));
        }
        return Err(diagram_err(
            SourceFormat::SqlDdl,
            Some(1),
            "no_tables",
            "no `CREATE TABLE` statements found in SQL DDL input",
            "Include at least one `CREATE TABLE` statement.",
        ));
    }

    for (from_idx, fk_cols, ref_name, fk_line) in pending_fks {
        let to_idx = schema.resolve_or_stub_table(&ref_name, fk_line)?;
        let from_table = &schema.tables[from_idx];
        let mut nullable = true;
        let mut one_to_one = false;
        if fk_cols.len() == 1
            && let Some(col) = from_table
                .columns
                .iter()
                .find(|c| c.name.eq_ignore_ascii_case(&fk_cols[0]))
        {
            nullable = !col.not_null;
            let pk_count = from_table.columns.iter().filter(|c| c.pk).count();
            one_to_one = col.uk || (col.pk && pk_count == 1);
        }
        schema.relations.push(SqlRelation {
            from_table: from_table.key.clone(),
            to_table: schema.tables[to_idx].key.clone(),
            from_cols: fk_cols,
            nullable,
            one_to_one,
        });
    }

    let mut ids = IdRegistry::default();
    let mut table_ids = BTreeMap::new();
    for table in &schema.tables {
        let id = ids.intern_mermaid(&table.key, "tbl");
        table_ids.insert(table.key.clone(), id);
    }

    let mut out = String::from("erDiagram\n");
    for table in &schema.tables {
        let id = &table_ids[&table.key];
        let display = escape_mermaid_quoted(&table.display_name, 64).replace(['[', ']'], "_");
        if id == &table.display_name {
            let _ = writeln!(out, "    {id} {{");
        } else {
            let _ = writeln!(out, "    {id}[\"{display}\"] {{");
        }
        for col in &table.columns {
            let col_type = col.sql_type.replace('"', "");
            let col_name = col.name.replace(['"', ' '], "_");
            let mut keys = Vec::new();
            if col.pk {
                keys.push("PK");
            }
            if col.fk {
                keys.push("FK");
            }
            if col.uk {
                keys.push("UK");
            }
            let _ = write!(out, "        {col_type} {col_name}");
            if !keys.is_empty() {
                let _ = write!(out, " {}", keys.join(","));
            }
            if let Some(comment) = &col.comment {
                let safe_c = escape_mermaid_quoted(comment, 48);
                if !safe_c.is_empty() {
                    let _ = write!(out, " \"{safe_c}\"");
                }
            }
            out.push('\n');
        }
        out.push_str("    }\n");
    }

    let mut seen_rels = BTreeSet::new();
    for rel in &schema.relations {
        let parent_id = &table_ids[&rel.to_table];
        let child_id = &table_ids[&rel.from_table];
        let label = escape_mermaid_quoted(&rel.from_cols.join(", "), 48);
        let dedup_key = (
            parent_id.clone(),
            child_id.clone(),
            label.clone(),
            rel.nullable,
            rel.one_to_one,
        );
        if !seen_rels.insert(dedup_key) {
            continue;
        }
        charge_source_edges(SourceFormat::SqlDdl, Some(1), 1, "SQL foreign key")?;
        let left_sym = if rel.nullable { "|o" } else { "||" };
        let right_sym = if rel.one_to_one { "o|" } else { "o{" };
        let _ = writeln!(
            out,
            "    {parent_id} {left_sym}--{right_sym} {child_id} : \"{label}\""
        );
    }

    Ok(out)
}
