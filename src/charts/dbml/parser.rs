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

//! Lexer and recursive-descent parser for the DBML subset (R-22).

use std::collections::HashSet;

use super::super::color::parse_css_color;
use super::super::error::{Error, Result};
use super::super::limits;

/// Parsed DBML document AST.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DbmlDocument {
    pub(crate) project: Option<DbmlProject>,
    pub(crate) tables: Vec<DbmlTable>,
    pub(crate) enums: Vec<DbmlEnum>,
    pub(crate) table_groups: Vec<DbmlTableGroup>,
    pub(crate) refs: Vec<DbmlRef>,
    pub(crate) notes: Vec<DbmlNote>,
}

/// Optional `Project` metadata block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DbmlProject {
    pub(crate) name: Option<String>,
    pub(crate) database_type: Option<String>,
    pub(crate) note: Option<String>,
}

/// Qualified or unqualified table reference (`[schema.]name`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DbmlTableRef {
    pub(crate) schema: Option<String>,
    pub(crate) name: String,
    pub(crate) line: usize,
}

/// Parsed `Table` declaration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DbmlTable {
    pub(crate) schema: Option<String>,
    pub(crate) name: String,
    pub(crate) alias: Option<String>,
    pub(crate) header_color: Option<String>,
    pub(crate) note: Option<String>,
    pub(crate) columns: Vec<DbmlColumn>,
    pub(crate) indexes: Vec<DbmlIndex>,
    pub(crate) line: usize,
}

/// Parsed column inside a `Table` block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DbmlColumn {
    pub(crate) name: String,
    pub(crate) col_type: String,
    pub(crate) pk: bool,
    pub(crate) not_null: bool,
    pub(crate) nullable: bool,
    pub(crate) unique: bool,
    pub(crate) increment: bool,
    pub(crate) default: Option<String>,
    pub(crate) note: Option<String>,
    pub(crate) inline_refs: Vec<DbmlInlineRef>,
    pub(crate) line: usize,
}

/// Relationship cardinality operator in DBML.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DbmlRefOp {
    /// `<`: one-to-many (left = one, right = many).
    OneToMany,
    /// `>`: many-to-one (left = many, right = one).
    ManyToOne,
    /// `-`: one-to-one.
    OneToOne,
    /// `<>`: many-to-many.
    ManyToMany,
}

/// Target endpoint (`[schema.]table.col` or `[schema.]table.(col1, col2)`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DbmlEndpoint {
    pub(crate) schema: Option<String>,
    pub(crate) table: String,
    pub(crate) columns: Vec<String>,
}

/// Inline `[ref: <op> <target>]` attached to a column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DbmlInlineRef {
    pub(crate) op: DbmlRefOp,
    pub(crate) target: DbmlEndpoint,
    pub(crate) delete: Option<String>,
    pub(crate) update: Option<String>,
    pub(crate) line: usize,
}

/// Standalone `Ref` declaration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DbmlRef {
    pub(crate) name: Option<String>,
    pub(crate) op: DbmlRefOp,
    pub(crate) left: DbmlEndpoint,
    pub(crate) right: DbmlEndpoint,
    pub(crate) delete: Option<String>,
    pub(crate) update: Option<String>,
    pub(crate) color: Option<String>,
    pub(crate) line: usize,
}

/// Parsed entry inside an `indexes { ... }` block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DbmlIndex {
    pub(crate) columns: Vec<String>,
    pub(crate) pk: bool,
    pub(crate) unique: bool,
    pub(crate) name: Option<String>,
    pub(crate) index_type: Option<String>,
    pub(crate) note: Option<String>,
}

/// Single enum member inside `Enum { ... }`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DbmlEnumValue {
    pub(crate) name: String,
    pub(crate) note: Option<String>,
}

/// Parsed `Enum` block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DbmlEnum {
    pub(crate) schema: Option<String>,
    pub(crate) name: String,
    pub(crate) values: Vec<DbmlEnumValue>,
    pub(crate) line: usize,
}

/// Parsed `TableGroup` block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DbmlTableGroup {
    pub(crate) name: String,
    pub(crate) color: Option<String>,
    pub(crate) note: Option<String>,
    pub(crate) tables: Vec<DbmlTableRef>,
    pub(crate) line: usize,
}

/// Standalone top-level `Note` block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DbmlNote {
    pub(crate) name: Option<String>,
    pub(crate) content: String,
    pub(crate) line: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum QuoteKind {
    Single,
    Double,
    TripleSingle,
    TripleDouble,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum TokenKind {
    Ident(String),
    String(String, QuoteKind),
    Backtick(String),
    Number(String),
    HexColor(String),
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    LParen,
    RParen,
    Colon,
    Comma,
    Dot,
    Gt,
    Lt,
    Dash,
    LtGt,
    Arrow,
    BackArrow,
    FatArrow,
    Equal,
    Symbol(char),
    Semicolon,
    Tilde,
    At,
    Newline,
}

#[derive(Clone, Debug)]
struct Token {
    kind: TokenKind,
    line: usize,
}

fn dbml_error(
    line: Option<usize>,
    code: &'static str,
    message: impl Into<String>,
    suggestion: Option<impl Into<String>>,
) -> Error {
    Error::Diagram {
        language: "dbml",
        line,
        code,
        message: message.into(),
        suggestion: suggestion.map(Into::into),
    }
}

fn syntax_err(line: usize, message: impl Into<String>, suggestion: impl Into<String>) -> Error {
    dbml_error(Some(line), "syntax_error", message, Some(suggestion))
}

fn unsupported_tagged_err(
    line: usize,
    feature: super::super::error_codes::FeatureTag,
    message: impl Into<String>,
    suggestion: impl Into<String>,
) -> Error {
    let sug: String = suggestion.into();
    super::super::diag::Diag::diagram(
        "dbml",
        super::super::error_codes::ErrorCode::UnsupportedSyntax,
        Some(line),
        message,
    )
    .with_feature(feature)
    .with_suggestion(sug)
    .into_tagged_error()
}

fn unsupported_err(
    line: usize,
    message: impl Into<String>,
    suggestion: impl Into<String>,
) -> Error {
    unsupported_tagged_err(
        line,
        super::super::error_codes::FeatureTag::DbmlUnsupportedSyntax,
        message,
        suggestion,
    )
}

fn is_ident_start(ch: char) -> bool {
    ch.is_alphabetic() || ch == '_'
}

fn is_ident_cont(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_' || ch == '$'
}

fn tokenize(source: &str) -> Result<Vec<Token>> {
    let chars: Vec<char> = source.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0usize;
    let mut line = 1usize;

    // Strip leading UTF-8 BOM if present.
    if chars.first() == Some(&'\u{feff}') {
        i += 1;
    }

    while i < chars.len() {
        let ch = chars[i];
        match ch {
            ' ' | '\t' => {
                i += 1;
            }
            '\r' => {
                i += 1;
                if i < chars.len() && chars[i] == '\n' {
                    i += 1;
                }
                if tokens
                    .last()
                    .is_some_and(|t: &Token| !matches!(t.kind, TokenKind::Newline))
                {
                    tokens.push(Token {
                        kind: TokenKind::Newline,
                        line,
                    });
                }
                line += 1;
            }
            '\n' => {
                if tokens
                    .last()
                    .is_some_and(|t: &Token| !matches!(t.kind, TokenKind::Newline))
                {
                    tokens.push(Token {
                        kind: TokenKind::Newline,
                        line,
                    });
                }
                line += 1;
                i += 1;
            }
            '/' if i + 1 < chars.len() && chars[i + 1] == '/' => {
                i += 2;
                while i < chars.len() && chars[i] != '\n' && chars[i] != '\r' {
                    i += 1;
                }
            }
            '/' if i + 1 < chars.len() && chars[i + 1] == '*' => {
                let start_line = line;
                i += 2;
                let mut closed = false;
                while i < chars.len() {
                    if chars[i] == '*' && i + 1 < chars.len() && chars[i + 1] == '/' {
                        i += 2;
                        closed = true;
                        break;
                    }
                    if chars[i] == '\r' {
                        i += 1;
                        if i < chars.len() && chars[i] == '\n' {
                            i += 1;
                        }
                        line += 1;
                    } else if chars[i] == '\n' {
                        line += 1;
                        i += 1;
                    } else {
                        i += 1;
                    }
                }
                if !closed {
                    return Err(syntax_err(
                        start_line,
                        "unterminated block comment `/*`",
                        "close the comment with `*/`",
                    ));
                }
            }
            '\'' | '"' => {
                let start_line = line;
                let is_triple = i + 2 < chars.len() && chars[i + 1] == ch && chars[i + 2] == ch;
                let quote_kind = match (ch, is_triple) {
                    ('\'', true) => QuoteKind::TripleSingle,
                    ('\'', false) => QuoteKind::Single,
                    ('"', true) => QuoteKind::TripleDouble,
                    ('"', false) => QuoteKind::Double,
                    _ => unreachable!(),
                };
                i += if is_triple { 3 } else { 1 };
                let mut val = String::new();
                let mut closed = false;
                while i < chars.len() {
                    let c = chars[i];
                    if is_triple {
                        if c == ch
                            && i + 2 < chars.len()
                            && chars[i + 1] == ch
                            && chars[i + 2] == ch
                        {
                            i += 3;
                            closed = true;
                            break;
                        }
                    } else if c == ch {
                        i += 1;
                        closed = true;
                        break;
                    }

                    if c == '\\' && i + 1 < chars.len() {
                        let next = chars[i + 1];
                        match next {
                            'n' => {
                                val.push('\n');
                                i += 2;
                            }
                            't' => {
                                val.push('\t');
                                i += 2;
                            }
                            'r' => {
                                val.push('\r');
                                i += 2;
                            }
                            '\\' | '\'' | '"' => {
                                val.push(next);
                                i += 2;
                            }
                            '\n' | '\r' => {
                                i += 2;
                                if next == '\r' && i < chars.len() && chars[i] == '\n' {
                                    i += 1;
                                }
                                line += 1;
                            }
                            other => {
                                val.push('\\');
                                val.push(other);
                                i += 2;
                            }
                        }
                    } else if c == '\r' {
                        val.push('\n');
                        i += 1;
                        if i < chars.len() && chars[i] == '\n' {
                            i += 1;
                        }
                        line += 1;
                    } else if c == '\n' {
                        val.push('\n');
                        line += 1;
                        i += 1;
                    } else {
                        val.push(c);
                        i += 1;
                    }
                }
                if !closed {
                    let delim = match quote_kind {
                        QuoteKind::Single => "'",
                        QuoteKind::Double => "\"",
                        QuoteKind::TripleSingle => "'''",
                        QuoteKind::TripleDouble => "\"\"\"",
                    };
                    return Err(syntax_err(
                        start_line,
                        format!("unterminated string literal starting with {delim}"),
                        format!("add a closing {delim}"),
                    ));
                }
                if is_triple {
                    val = dedent_triple_string(&val);
                }
                tokens.push(Token {
                    kind: TokenKind::String(val, quote_kind),
                    line: start_line,
                });
            }
            '`' => {
                let start_line = line;
                i += 1;
                let mut val = String::new();
                let mut closed = false;
                while i < chars.len() {
                    let c = chars[i];
                    if c == '`' {
                        i += 1;
                        closed = true;
                        break;
                    }
                    if c == '\\' && i + 1 < chars.len() && chars[i + 1] == '`' {
                        val.push('`');
                        i += 2;
                        continue;
                    }
                    if c == '\n' || c == '\r' {
                        return Err(syntax_err(
                            start_line,
                            "unterminated backtick expression `` ` ``",
                            "close the backtick expression with `` ` `` on the same line",
                        ));
                    }
                    val.push(c);
                    i += 1;
                }
                if !closed {
                    return Err(syntax_err(
                        start_line,
                        "unterminated backtick expression `` ` ``",
                        "close the backtick expression with `` ` ``",
                    ));
                }
                tokens.push(Token {
                    kind: TokenKind::Backtick(val),
                    line: start_line,
                });
            }
            '#' => {
                let start = i;
                i += 1;
                while i < chars.len() && chars[i].is_ascii_hexdigit() {
                    i += 1;
                }
                let hex_len = i - start - 1;
                let trailing_ident = i < chars.len() && is_ident_cont(chars[i]);
                if matches!(hex_len, 3 | 4 | 6 | 8) && !trailing_ident {
                    let hex: String = chars[start..i].iter().collect();
                    tokens.push(Token {
                        kind: TokenKind::HexColor(hex),
                        line,
                    });
                } else if hex_len > 0 {
                    let bad: String = chars[start..i].iter().collect();
                    return Err(syntax_err(
                        line,
                        format!("invalid hex color or `#` token `{bad}`"),
                        "use 3/4/6/8 hex digits like `#3498DB`, or use `//` for comments",
                    ));
                } else {
                    return Err(syntax_err(
                        line,
                        "unexpected `#` character",
                        "DBML uses `//` or `/* ... */` for comments, not `#`",
                    ));
                }
            }
            '{' => {
                tokens.push(Token {
                    kind: TokenKind::LBrace,
                    line,
                });
                i += 1;
            }
            '}' => {
                tokens.push(Token {
                    kind: TokenKind::RBrace,
                    line,
                });
                i += 1;
            }
            '[' => {
                tokens.push(Token {
                    kind: TokenKind::LBracket,
                    line,
                });
                i += 1;
            }
            ']' => {
                tokens.push(Token {
                    kind: TokenKind::RBracket,
                    line,
                });
                i += 1;
            }
            '(' => {
                tokens.push(Token {
                    kind: TokenKind::LParen,
                    line,
                });
                i += 1;
            }
            ')' => {
                tokens.push(Token {
                    kind: TokenKind::RParen,
                    line,
                });
                i += 1;
            }
            ':' => {
                tokens.push(Token {
                    kind: TokenKind::Colon,
                    line,
                });
                i += 1;
            }
            ',' => {
                tokens.push(Token {
                    kind: TokenKind::Comma,
                    line,
                });
                i += 1;
            }
            '.' => {
                tokens.push(Token {
                    kind: TokenKind::Dot,
                    line,
                });
                i += 1;
            }
            ';' => {
                tokens.push(Token {
                    kind: TokenKind::Semicolon,
                    line,
                });
                i += 1;
            }
            '~' => {
                tokens.push(Token {
                    kind: TokenKind::Tilde,
                    line,
                });
                i += 1;
            }
            '@' => {
                tokens.push(Token {
                    kind: TokenKind::At,
                    line,
                });
                i += 1;
            }
            '<' => {
                if i + 1 < chars.len() && chars[i + 1] == '>' {
                    tokens.push(Token {
                        kind: TokenKind::LtGt,
                        line,
                    });
                    i += 2;
                } else if i + 1 < chars.len() && chars[i + 1] == '-' {
                    tokens.push(Token {
                        kind: TokenKind::BackArrow,
                        line,
                    });
                    i += 2;
                } else {
                    tokens.push(Token {
                        kind: TokenKind::Lt,
                        line,
                    });
                    i += 1;
                }
            }
            '>' => {
                tokens.push(Token {
                    kind: TokenKind::Gt,
                    line,
                });
                i += 1;
            }
            '-' => {
                if i + 1 < chars.len() && chars[i + 1] == '>' {
                    tokens.push(Token {
                        kind: TokenKind::Arrow,
                        line,
                    });
                    i += 2;
                } else {
                    tokens.push(Token {
                        kind: TokenKind::Dash,
                        line,
                    });
                    i += 1;
                }
            }
            '=' => {
                if i + 1 < chars.len() && chars[i + 1] == '>' {
                    tokens.push(Token {
                        kind: TokenKind::FatArrow,
                        line,
                    });
                    i += 2;
                } else {
                    tokens.push(Token {
                        kind: TokenKind::Equal,
                        line,
                    });
                    i += 1;
                }
            }
            c if c.is_ascii_digit() => {
                let start = i;
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1;
                }
                if i + 1 < chars.len() && chars[i] == '.' && chars[i + 1].is_ascii_digit() {
                    i += 1;
                    while i < chars.len() && chars[i].is_ascii_digit() {
                        i += 1;
                    }
                }
                let num: String = chars[start..i].iter().collect();
                tokens.push(Token {
                    kind: TokenKind::Number(num),
                    line,
                });
            }
            c if is_ident_start(c) => {
                let start = i;
                i += 1;
                while i < chars.len() && is_ident_cont(chars[i]) {
                    i += 1;
                }
                let ident: String = chars[start..i].iter().collect();
                tokens.push(Token {
                    kind: TokenKind::Ident(ident),
                    line,
                });
            }
            other => {
                tokens.push(Token {
                    kind: TokenKind::Symbol(other),
                    line,
                });
                i += 1;
            }
        }
    }

    Ok(tokens)
}

fn dedent_triple_string(raw: &str) -> String {
    let trimmed = raw.trim_matches('\n');
    let lines: Vec<&str> = trimmed.split('\n').collect();
    let min_indent = lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.len() - l.trim_start().len())
        .min()
        .unwrap_or(0);
    lines
        .iter()
        .map(|l| {
            if l.len() >= min_indent {
                &l[min_indent..]
            } else {
                l.trim_start()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn new(tokens: Vec<Token>) -> Self {
        Self { tokens, pos: 0 }
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn peek_at(&self, offset: usize) -> Option<&Token> {
        self.tokens.get(self.pos + offset)
    }

    fn last_line(&self) -> usize {
        self.tokens.last().map(|t| t.line).unwrap_or(1)
    }

    fn current_line(&self) -> usize {
        self.peek()
            .map(|t| t.line)
            .unwrap_or_else(|| self.last_line())
    }

    fn skip_newlines(&mut self) {
        while matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Newline)) {
            self.pos += 1;
        }
    }

    fn skip_block_separators(&mut self) {
        while matches!(
            self.peek().map(|t| &t.kind),
            Some(TokenKind::Newline | TokenKind::Semicolon)
        ) {
            self.pos += 1;
        }
    }

    fn peek_non_nl(&self) -> Option<&Token> {
        let mut idx = self.pos;
        while let Some(tok) = self.tokens.get(idx) {
            if !matches!(tok.kind, TokenKind::Newline) {
                return Some(tok);
            }
            idx += 1;
        }
        None
    }

    fn eat(&mut self) -> Option<Token> {
        let tok = self.tokens.get(self.pos).cloned();
        if tok.is_some() {
            self.pos += 1;
        }
        tok
    }

    fn expect_lbrace(&mut self, ctx: &str) -> Result<usize> {
        self.skip_newlines();
        match self.peek() {
            Some(Token {
                kind: TokenKind::LBrace,
                line,
            }) => {
                let line = *line;
                self.pos += 1;
                Ok(line)
            }
            Some(tok) => Err(syntax_err(
                tok.line,
                format!(
                    "expected `{{` to open {ctx}, got `{}`",
                    describe_token(&tok.kind)
                ),
                format!("add `{{ ... }}` after {ctx}"),
            )),
            None => Err(syntax_err(
                self.last_line(),
                format!("expected `{{` to open {ctx} before end of file"),
                format!("add `{{ ... }}` after {ctx}"),
            )),
        }
    }

    fn expect_rbrace(&mut self, open_line: usize, ctx: &str) -> Result<()> {
        self.skip_newlines();
        match self.peek() {
            Some(Token {
                kind: TokenKind::RBrace,
                ..
            }) => {
                self.pos += 1;
                Ok(())
            }
            Some(tok) => Err(syntax_err(
                tok.line,
                format!(
                    "expected `}}` to close {ctx} opened at line {open_line}, got `{}`",
                    describe_token(&tok.kind)
                ),
                "close the block with `}`",
            )),
            None => Err(syntax_err(
                open_line,
                format!("unclosed {ctx} block (missing `}}`)"),
                "add a closing `}`",
            )),
        }
    }

    fn consume_stmt_end(&mut self, ctx: &str) -> Result<()> {
        match self.peek() {
            None
            | Some(Token {
                kind: TokenKind::Newline | TokenKind::RBrace,
                ..
            }) => {
                if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Newline)) {
                    self.pos += 1;
                }
                Ok(())
            }
            Some(Token {
                kind: TokenKind::Semicolon,
                line,
            }) => Err(syntax_err(
                *line,
                format!("unexpected `;` after {ctx}"),
                "DBML statements are separated by newlines rather than semicolons",
            )),
            Some(tok) => Err(syntax_err(
                tok.line,
                format!(
                    "unexpected trailing token `{}` after {ctx}",
                    describe_token(&tok.kind)
                ),
                "put each statement on its own line",
            )),
        }
    }

    fn consume_block_stmt_end(&mut self, ctx: &str) -> Result<()> {
        match self.peek() {
            None
            | Some(Token {
                kind: TokenKind::Newline | TokenKind::Semicolon | TokenKind::RBrace,
                ..
            }) => {
                if matches!(
                    self.peek().map(|t| &t.kind),
                    Some(TokenKind::Newline | TokenKind::Semicolon)
                ) {
                    self.pos += 1;
                }
                Ok(())
            }
            Some(Token {
                kind: TokenKind::Equal,
                line,
            }) => Err(syntax_err(
                *line,
                "unexpected `=` outside a quoted string",
                "DBML uses `:` for key-value settings (e.g. `default: 0`) and `>`, `<`, `-`, `<>` for relationships",
            )),
            Some(tok) => Err(syntax_err(
                tok.line,
                format!(
                    "unexpected trailing token `{}` after {ctx}",
                    describe_token(&tok.kind)
                ),
                "put each statement on its own line",
            )),
        }
    }

    /// Parses an identifier, double-quoted string, or backticked identifier.
    fn parse_ident_name(&mut self, role: &str) -> Result<(String, usize)> {
        match self.peek().cloned() {
            Some(Token {
                kind: TokenKind::Ident(s),
                line,
            })
            | Some(Token {
                kind: TokenKind::Backtick(s),
                line,
            }) => {
                self.pos += 1;
                Ok((s, line))
            }
            Some(Token {
                kind: TokenKind::String(s, QuoteKind::Double),
                line,
            }) => {
                self.pos += 1;
                Ok((s, line))
            }
            Some(Token {
                kind: TokenKind::String(_, QuoteKind::Single | QuoteKind::TripleSingle),
                line,
            }) => Err(syntax_err(
                line,
                format!("expected {role} identifier, got single-quoted string"),
                "use an unquoted name or double-quoted `\"name\"` for identifiers",
            )),
            Some(tok) => Err(syntax_err(
                tok.line,
                format!("expected {role}, got `{}`", describe_token(&tok.kind)),
                format!("provide a valid {role}"),
            )),
            None => Err(syntax_err(
                self.last_line(),
                format!("expected {role} before end of file"),
                format!("provide a valid {role}"),
            )),
        }
    }

    /// Parses `[schema.]name`.
    fn parse_qualified_name(&mut self, role: &str) -> Result<(Option<String>, String, usize)> {
        let (first, line) = self.parse_ident_name(role)?;
        if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Dot)) {
            self.pos += 1;
            let (second, _) = self.parse_ident_name(role)?;
            Ok((Some(first), second, line))
        } else {
            Ok((None, first, line))
        }
    }

    fn parse_string_literal(&mut self, role: &str) -> Result<(String, usize)> {
        match self.peek().cloned() {
            Some(Token {
                kind: TokenKind::String(s, _),
                line,
            }) => {
                self.pos += 1;
                Ok((s, line))
            }
            Some(tok) => Err(syntax_err(
                tok.line,
                format!(
                    "expected string literal for {role}, got `{}`",
                    describe_token(&tok.kind)
                ),
                format!("wrap {role} in quotes, e.g. `'...'`"),
            )),
            None => Err(syntax_err(
                self.last_line(),
                format!("expected string literal for {role} before end of file"),
                format!("wrap {role} in quotes, e.g. `'...'`"),
            )),
        }
    }

    fn parse_color_literal(&mut self, role: &str) -> Result<(String, usize)> {
        let (raw, line) = match self.peek().cloned() {
            Some(Token {
                kind: TokenKind::HexColor(c),
                line,
            })
            | Some(Token {
                kind: TokenKind::Ident(c),
                line,
            })
            | Some(Token {
                kind: TokenKind::String(c, _),
                line,
            }) => {
                self.pos += 1;
                (c, line)
            }
            Some(tok) => {
                return Err(syntax_err(
                    tok.line,
                    format!(
                        "expected color value for {role}, got `{}`",
                        describe_token(&tok.kind)
                    ),
                    "use a hex color like `#3498DB` or a CSS color name",
                ));
            }
            None => {
                return Err(syntax_err(
                    self.last_line(),
                    format!("expected color value for {role} before end of file"),
                    "use a hex color like `#3498DB`",
                ));
            }
        };
        if parse_css_color(&raw).is_none() {
            return Err(syntax_err(
                line,
                format!("invalid color `{raw}` for {role}"),
                "use a valid hex color like `#3498DB` or CSS color name like `steelblue`",
            ));
        }
        Ok((raw, line))
    }

    fn parse_note_directive(&mut self, in_block: bool) -> Result<(String, usize)> {
        let note_tok = self.eat().expect("note token");
        let line = note_tok.line;
        match self.peek().map(|t| &t.kind) {
            Some(TokenKind::Colon) => {
                self.pos += 1;
                let (text, _) = self.parse_string_literal("Note")?;
                if in_block {
                    self.consume_block_stmt_end("Note")?;
                } else {
                    self.consume_stmt_end("Note")?;
                }
                Ok((text, line))
            }
            Some(TokenKind::LBrace) | Some(TokenKind::Newline) => {
                let open_line = self.expect_lbrace("Note")?;
                let depth = if in_block { 2 } else { 1 };
                limits::check_nesting_diagram("dbml", Some(open_line), depth, "DBML block")?;
                self.skip_newlines();
                let (text, _) = self.parse_string_literal("Note")?;
                self.expect_rbrace(open_line, "Note")?;
                if in_block {
                    self.consume_block_stmt_end("Note")?;
                } else {
                    self.consume_stmt_end("Note")?;
                }
                Ok((text, line))
            }
            Some(tok) => Err(syntax_err(
                line,
                format!(
                    "expected `:` or `{{` after `Note`, got `{}`",
                    describe_token(tok)
                ),
                "write `Note: 'description'` or `Note { 'description' }`",
            )),
            None => Err(syntax_err(
                line,
                "expected `:` or `{` after `Note`",
                "write `Note: 'description'`",
            )),
        }
    }

    fn parse_document(&mut self) -> Result<DbmlDocument> {
        let mut doc = DbmlDocument::default();
        let mut seen_tables: HashSet<(Option<String>, String)> = HashSet::new();
        let mut seen_enums: HashSet<(Option<String>, String)> = HashSet::new();

        loop {
            self.skip_newlines();
            let Some(tok) = self.peek().cloned() else {
                break;
            };
            match &tok.kind {
                TokenKind::RBrace => {
                    return Err(syntax_err(
                        tok.line,
                        "unexpected `}` at top level with no matching `{`",
                        "remove the stray `}` or open the preceding block with `{`",
                    ));
                }
                TokenKind::Semicolon => {
                    return Err(syntax_err(
                        tok.line,
                        "unexpected `;` at top level",
                        "DBML does not use semicolons; remove `;`",
                    ));
                }
                TokenKind::LBrace => {
                    return Err(syntax_err(
                        tok.line,
                        "unexpected `{` at top level",
                        "DBML expects a keyword like `Table`, `Ref`, `Enum`, `TableGroup`, `Project`, or `Note` before `{`",
                    ));
                }
                TokenKind::At => {
                    if self
                        .peek_at(1)
                        .is_some_and(|t| matches!(&t.kind, TokenKind::Ident(s) if s.to_ascii_lowercase().starts_with("start")))
                    {
                        return Err(dbml_error(
                            Some(tok.line),
                            "language_mismatch",
                            "input appears to be PlantUML (`@start...`), not DBML",
                            Some("pass `DiagramLanguage::PlantUml` or convert to DBML `Table` / `Ref` syntax"),
                        ));
                    }
                    return Err(syntax_err(
                        tok.line,
                        "unexpected `@` at top level",
                        "start declarations with `Table`, `Ref`, `Enum`, `TableGroup`, `Project`, or `Note`",
                    ));
                }
                TokenKind::Ident(kw) => {
                    let lower = kw.to_ascii_lowercase();
                    match lower.as_str() {
                        "project" => {
                            let proj = self.parse_project()?;
                            if doc.project.is_some() {
                                return Err(syntax_err(
                                    tok.line,
                                    "duplicate `Project` block",
                                    "DBML allows at most one `Project` block per document",
                                ));
                            }
                            doc.project = Some(proj);
                        }
                        "table" => {
                            let table = self.parse_table()?;
                            let key = (table.schema.clone(), table.name.clone());
                            if !seen_tables.insert(key) {
                                let disp = match &table.schema {
                                    Some(s) => format!("{s}.{}", table.name),
                                    None => table.name.clone(),
                                };
                                return Err(syntax_err(
                                    table.line,
                                    format!("duplicate table `{disp}`"),
                                    "give each table a unique name (or qualify with distinct schema names)",
                                ));
                            }
                            limits::charge_nodes_diagram(
                                "dbml",
                                Some(table.line),
                                1,
                                "DBML element",
                            )?;
                            doc.tables.push(table);
                        }
                        "enum" => {
                            let en = self.parse_enum()?;
                            let key = (en.schema.clone(), en.name.clone());
                            if !seen_enums.insert(key) {
                                let disp = match &en.schema {
                                    Some(s) => format!("{s}.{}", en.name),
                                    None => en.name.clone(),
                                };
                                return Err(syntax_err(
                                    en.line,
                                    format!("duplicate enum `{disp}`"),
                                    "rename or merge duplicate Enum definitions",
                                ));
                            }
                            limits::charge_nodes_diagram("dbml", Some(en.line), 1, "DBML element")?;
                            doc.enums.push(en);
                        }
                        "tablegroup" => {
                            let tg = self.parse_table_group()?;
                            limits::charge_nodes_diagram("dbml", Some(tg.line), 1, "DBML element")?;
                            doc.table_groups.push(tg);
                        }
                        "ref" => {
                            let mut refs = self.parse_top_ref()?;
                            doc.refs.append(&mut refs);
                        }
                        "note" => {
                            let note = self.parse_top_note()?;
                            limits::charge_nodes_diagram(
                                "dbml",
                                Some(note.line),
                                1,
                                "DBML element",
                            )?;
                            doc.notes.push(note);
                        }
                        "tablepartial" => {
                            return Err(unsupported_tagged_err(
                                tok.line,
                                super::super::error_codes::FeatureTag::DbmlTablePartial,
                                "`TablePartial` is outside the supported DBML subset",
                                "inline shared columns directly into each `Table` block",
                            ));
                        }
                        "records" => {
                            return Err(unsupported_tagged_err(
                                tok.line,
                                super::super::error_codes::FeatureTag::DbmlRecords,
                                "`Records` data blocks are outside the supported DBML subset",
                                "remove `Records` blocks; DBML ER diagrams render schema definitions only",
                            ));
                        }
                        "create" | "alter" | "drop" | "select" | "insert" | "update" | "delete"
                        | "with" => {
                            return Err(unsupported_err(
                                tok.line,
                                format!("SQL statement `{kw}` is not valid DBML syntax"),
                                "convert SQL DDL to DBML (`Table name { col type [constraints] }` and `Ref: a.col > b.col`)",
                            ));
                        }
                        "erdiagram" | "flowchart" | "sequencediagram" | "classdiagram"
                        | "statediagram" | "statediagram-v2" | "mindmap" | "graph" => {
                            return Err(dbml_error(
                                Some(tok.line),
                                "language_mismatch",
                                format!("input appears to be Mermaid (`{kw}`), not DBML"),
                                Some("pass `DiagramLanguage::Mermaid` or convert to DBML syntax"),
                            ));
                        }
                        "digraph" | "strict" => {
                            return Err(dbml_error(
                                Some(tok.line),
                                "language_mismatch",
                                format!("input appears to be Graphviz DOT (`{kw}`), not DBML"),
                                Some("pass `DiagramLanguage::Dot` or convert to DBML syntax"),
                            ));
                        }
                        other => {
                            return Err(syntax_err(
                                tok.line,
                                format!("unexpected top-level keyword `{kw}`"),
                                if other == "tables" || other == "tbl" {
                                    "did you mean `Table`? Top-level blocks must start with `Table`, `Ref`, `Enum`, `TableGroup`, `Project`, or `Note`"
                                } else {
                                    "top-level declarations must start with `Table`, `Ref`, `Enum`, `TableGroup`, `Project`, or `Note`"
                                },
                            ));
                        }
                    }
                }
                TokenKind::Equal => {
                    return Err(syntax_err(
                        tok.line,
                        "unexpected `=` outside a quoted string",
                        "DBML uses `:` for key-value settings (e.g. `default: 0`) and `>`, `<`, `-`, `<>` for relationships",
                    ));
                }
                other => {
                    return Err(syntax_err(
                        tok.line,
                        format!("unexpected top-level token `{}`", describe_token(other)),
                        "start top-level declarations with `Table`, `Ref`, `Enum`, `TableGroup`, `Project`, or `Note`",
                    ));
                }
            }
        }

        if doc.tables.is_empty()
            && doc.enums.is_empty()
            && doc.refs.is_empty()
            && doc.notes.is_empty()
        {
            return Err(dbml_error(
                None,
                "syntax_error",
                "DBML source contains no tables or entities",
                Some("define at least one table with `Table users { id int [pk] }`"),
            ));
        }

        Ok(doc)
    }

    fn parse_project(&mut self) -> Result<DbmlProject> {
        let proj_tok = self.eat().expect("project keyword");
        let name = if !matches!(self.peek_non_nl().map(|t| &t.kind), Some(TokenKind::LBrace)) {
            Some(self.parse_ident_name("Project name")?.0)
        } else {
            None
        };
        let open_line = self.expect_lbrace("Project")?;
        limits::check_nesting_diagram("dbml", Some(open_line), 1, "DBML block")?;
        let mut database_type = None;
        let mut note = None;

        loop {
            self.skip_block_separators();
            if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::RBrace)) {
                break;
            }
            if self.peek().is_none() {
                break;
            }
            let (key, key_line) = self.parse_ident_name("Project setting key")?;
            let key_lower = key.to_ascii_lowercase();
            if key_lower == "note" {
                // Rewind one token so `parse_note_directive` handles both `Note: '...'` and `Note { '...' }`.
                self.pos -= 1;
                let (n, _) = self.parse_note_directive(true)?;
                note = Some(n);
                continue;
            }
            if !matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Colon)) {
                return Err(syntax_err(
                    key_line,
                    format!("expected `:` after Project setting `{key}`"),
                    format!("write `{key}: '...'` inside the Project block"),
                ));
            }
            self.pos += 1;
            let val = self.parse_scalar_value("Project setting value")?;
            if key_lower == "database_type" {
                database_type = Some(val);
            }
            self.consume_block_stmt_end("Project setting")?;
        }

        self.expect_rbrace(open_line, "Project")?;
        self.consume_stmt_end("Project")?;
        let _ = proj_tok;
        Ok(DbmlProject {
            name,
            database_type,
            note,
        })
    }

    fn parse_scalar_value(&mut self, role: &str) -> Result<String> {
        match self.peek().cloned() {
            Some(Token {
                kind: TokenKind::String(s, _) | TokenKind::Backtick(s) | TokenKind::Ident(s),
                ..
            }) => {
                self.pos += 1;
                Ok(s)
            }
            Some(Token {
                kind: TokenKind::Number(n),
                ..
            }) => {
                self.pos += 1;
                Ok(n)
            }
            Some(tok) => Err(syntax_err(
                tok.line,
                format!("expected {role}, got `{}`", describe_token(&tok.kind)),
                format!("provide a quoted string or identifier for {role}"),
            )),
            None => Err(syntax_err(
                self.last_line(),
                format!("expected {role} before end of file"),
                format!("provide a value for {role}"),
            )),
        }
    }

    fn parse_table(&mut self) -> Result<DbmlTable> {
        let tbl_tok = self.eat().expect("table keyword");
        let (schema, name, _) = self.parse_qualified_name("table name")?;

        // Catch SQL DDL `CREATE TABLE`-style parens `Table users (...)`
        if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::LParen)) {
            return Err(syntax_err(
                self.current_line(),
                "DBML `Table` blocks use curly braces `{ ... }`, not parentheses `(...)`",
                format!("write `Table {name} {{ ... }}`"),
            ));
        }

        let mut alias = None;
        if matches!(
            self.peek().map(|t| &t.kind),
            Some(TokenKind::Ident(s)) if s.eq_ignore_ascii_case("as")
        ) {
            self.pos += 1;
            let (a, _) = self.parse_ident_name("table alias")?;
            alias = Some(a);
        }

        let mut header_color = None;
        let mut table_note = None;
        if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::LBracket)) {
            self.parse_bracket_settings("Table settings", |p| {
                let (key, key_line) = p.parse_ident_name("table setting")?;
                match key.to_ascii_lowercase().as_str() {
                    "headercolor" => {
                        p.expect_colon(key_line, "headercolor")?;
                        let (c, _) = p.parse_color_literal("headercolor")?;
                        header_color = Some(c);
                    }
                    "note" => {
                        p.expect_colon(key_line, "note")?;
                        let (n, _) = p.parse_string_literal("table note")?;
                        table_note = Some(n);
                    }
                    other => {
                        return Err(unsupported_err(
                            key_line,
                            format!("unsupported Table setting `{other}`"),
                            "supported Table settings are `headercolor` and `note`",
                        ));
                    }
                }
                Ok(())
            })?;
        }

        if alias.is_none()
            && matches!(
                self.peek().map(|t| &t.kind),
                Some(TokenKind::Ident(s)) if s.eq_ignore_ascii_case("as")
            )
        {
            self.pos += 1;
            let (a, _) = self.parse_ident_name("table alias")?;
            alias = Some(a);
        }

        let open_line = self.expect_lbrace(&format!("Table `{name}`"))?;
        limits::check_nesting_diagram("dbml", Some(open_line), 1, "DBML block")?;
        let mut columns = Vec::new();
        let mut indexes = Vec::new();
        let mut seen_cols: HashSet<String> = HashSet::new();

        loop {
            self.skip_block_separators();
            if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::RBrace)) {
                break;
            }
            if self.peek().is_none() {
                break;
            }

            // Check `~partial` unsupported inclusion
            if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Tilde)) {
                let line = self.current_line();
                return Err(unsupported_tagged_err(
                    line,
                    super::super::error_codes::FeatureTag::DbmlTablePartial,
                    "`~partial` inclusion is outside the supported DBML subset",
                    "inline the shared columns directly into this Table block",
                ));
            }

            // Check `Note: '...'` / `Note { '...' }`
            if matches!(
                self.peek().map(|t| &t.kind),
                Some(TokenKind::Ident(s)) if s.eq_ignore_ascii_case("note")
            ) && matches!(
                self.peek_non_nl_after(1).map(|t| &t.kind),
                Some(TokenKind::Colon | TokenKind::LBrace)
            ) {
                let (n, _) = self.parse_note_directive(true)?;
                table_note = Some(n);
                continue;
            }

            // Check `indexes { ... }`
            if matches!(
                self.peek().map(|t| &t.kind),
                Some(TokenKind::Ident(s)) if s.eq_ignore_ascii_case("indexes")
            ) && matches!(
                self.peek_non_nl_after(1).map(|t| &t.kind),
                Some(TokenKind::LBrace)
            ) {
                let mut idxs = self.parse_indexes_block()?;
                indexes.append(&mut idxs);
                continue;
            }

            // Helpful diagnostic for `index { ... }` typo
            if matches!(
                self.peek().map(|t| &t.kind),
                Some(TokenKind::Ident(s)) if s.eq_ignore_ascii_case("index")
            ) && matches!(
                self.peek_non_nl_after(1).map(|t| &t.kind),
                Some(TokenKind::LBrace)
            ) {
                let line = self.current_line();
                return Err(syntax_err(
                    line,
                    "`index { ... }` must be plural `indexes { ... }` in DBML",
                    "rename `index {` to `indexes {`",
                ));
            }

            // Helpful diagnostic for `checks { ... }` out-of-subset block
            if matches!(
                self.peek().map(|t| &t.kind),
                Some(TokenKind::Ident(s)) if s.eq_ignore_ascii_case("checks")
            ) && matches!(
                self.peek_non_nl_after(1).map(|t| &t.kind),
                Some(TokenKind::LBrace)
            ) {
                let line = self.current_line();
                return Err(unsupported_err(
                    line,
                    "`checks { ... }` blocks are outside the supported DBML subset",
                    "remove the `checks` block or document rules via column `note:` settings",
                ));
            }

            // Helpful diagnostic for `Ref:` mistakenly placed inside `Table`
            if matches!(
                self.peek().map(|t| &t.kind),
                Some(TokenKind::Ident(s)) if s.eq_ignore_ascii_case("ref")
            ) && matches!(self.peek_at(1).map(|t| &t.kind), Some(TokenKind::Colon))
            {
                let line = self.current_line();
                return Err(syntax_err(
                    line,
                    "standalone `Ref:` declarations cannot be placed inside a `Table` block",
                    "move `Ref:` outside the `Table` block, or use inline `[ref: > table.col]` on a column",
                ));
            }

            let col = self.parse_column()?;
            if !seen_cols.insert(col.name.clone()) {
                return Err(syntax_err(
                    col.line,
                    format!("duplicate column `{}` in table `{name}`", col.name),
                    "remove or rename the duplicate column",
                ));
            }
            limits::charge_constructive_work_diagram("dbml", Some(col.line), 1, "DBML column")?;
            columns.push(col);
        }

        self.expect_rbrace(open_line, &format!("Table `{name}`"))?;
        self.consume_stmt_end("Table")?;

        Ok(DbmlTable {
            schema,
            name,
            alias,
            header_color,
            note: table_note,
            columns,
            indexes,
            line: tbl_tok.line,
        })
    }

    fn peek_non_nl_after(&self, start_offset: usize) -> Option<&Token> {
        let mut idx = self.pos + start_offset;
        while let Some(tok) = self.tokens.get(idx) {
            if !matches!(tok.kind, TokenKind::Newline) {
                return Some(tok);
            }
            idx += 1;
        }
        None
    }

    fn expect_colon(&mut self, line: usize, key: &str) -> Result<()> {
        match self.peek() {
            Some(Token {
                kind: TokenKind::Colon,
                ..
            }) => {
                self.pos += 1;
                Ok(())
            }
            Some(tok) => Err(syntax_err(
                tok.line,
                format!(
                    "expected `:` after `{key}`, got `{}`",
                    describe_token(&tok.kind)
                ),
                format!("write `{key}: <value>`"),
            )),
            None => Err(syntax_err(
                line,
                format!("expected `:` after `{key}`"),
                format!("write `{key}: <value>`"),
            )),
        }
    }

    fn parse_bracket_settings<F>(&mut self, ctx: &str, mut parse_entry: F) -> Result<()>
    where
        F: FnMut(&mut Self) -> Result<()>,
    {
        let open_line = self.eat().expect("[").line;
        loop {
            self.skip_newlines();
            match self.peek().map(|t| &t.kind) {
                Some(TokenKind::RBracket) => {
                    self.pos += 1;
                    return Ok(());
                }
                Some(TokenKind::LBrace | TokenKind::RBrace) | None => {
                    return Err(syntax_err(
                        open_line,
                        format!("unclosed `[` in {ctx}"),
                        "add a closing `]`",
                    ));
                }
                _ => {}
            }
            parse_entry(self)?;
            self.skip_newlines();
            match self.peek() {
                Some(Token {
                    kind: TokenKind::Comma,
                    ..
                }) => {
                    self.pos += 1;
                }
                Some(Token {
                    kind: TokenKind::RBracket,
                    ..
                }) => {}
                Some(Token {
                    kind: TokenKind::LBrace | TokenKind::RBrace,
                    ..
                })
                | None => {
                    return Err(syntax_err(
                        open_line,
                        format!("unclosed `[` in {ctx}"),
                        "add a closing `]`",
                    ));
                }
                Some(tok) => {
                    return Err(syntax_err(
                        tok.line,
                        format!(
                            "expected `,` or `]` in {ctx}, got `{}`",
                            describe_token(&tok.kind)
                        ),
                        format!("separate {ctx} with `,` and close with `]`"),
                    ));
                }
            }
        }
    }

    fn parse_column(&mut self) -> Result<DbmlColumn> {
        let (name, col_line) = self.parse_ident_name("column name")?;
        let col_type = self.parse_column_type(&name, col_line)?;

        let mut col = DbmlColumn {
            name,
            col_type,
            pk: false,
            not_null: false,
            nullable: false,
            unique: false,
            increment: false,
            default: None,
            note: None,
            inline_refs: Vec::new(),
            line: col_line,
        };

        if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::LBracket)) {
            self.parse_column_settings(&mut col)?;
        }

        self.consume_block_stmt_end("column declaration")?;
        Ok(col)
    }

    fn parse_column_type(&mut self, col_name: &str, col_line: usize) -> Result<String> {
        let mut type_tokens: Vec<Token> = Vec::new();
        let mut paren_depth = 0usize;
        let mut angle_depth = 0usize;

        while let Some(tok) = self.peek().cloned() {
            if paren_depth == 0 && angle_depth == 0 {
                match tok.kind {
                    TokenKind::Newline | TokenKind::RBrace | TokenKind::Semicolon => break,
                    TokenKind::LBracket => {
                        // Distinguish array suffix `[]` from column settings `[...]`.
                        if matches!(self.peek_at(1).map(|t| &t.kind), Some(TokenKind::RBracket)) {
                            type_tokens.push(self.eat().unwrap());
                            type_tokens.push(self.eat().unwrap());
                            continue;
                        }
                        break;
                    }
                    TokenKind::LBrace => {
                        return Err(syntax_err(
                            tok.line,
                            format!("unexpected `{{` in column `{col_name}`"),
                            "check block syntax or wrap constraints in `[...]`",
                        ));
                    }
                    TokenKind::Equal => {
                        return Err(syntax_err(
                            tok.line,
                            "unexpected `=` in column declaration",
                            "use `[default: <value>]` for default values in DBML",
                        ));
                    }
                    TokenKind::Symbol(c) => {
                        return Err(syntax_err(
                            tok.line,
                            format!("unexpected character `{c}` in column `{col_name}`"),
                            "quote special characters or check column type syntax",
                        ));
                    }
                    _ => {}
                }
            }
            match tok.kind {
                TokenKind::LParen => {
                    paren_depth += 1;
                    limits::check_nesting_diagram(
                        "dbml",
                        Some(tok.line),
                        1 + paren_depth + angle_depth,
                        "DBML block",
                    )?;
                }
                TokenKind::RParen => {
                    if paren_depth == 0 {
                        return Err(syntax_err(
                            tok.line,
                            "unmatched `)` in column type",
                            "balance parentheses in the column type",
                        ));
                    }
                    paren_depth -= 1;
                }
                TokenKind::Lt => {
                    angle_depth += 1;
                    limits::check_nesting_diagram(
                        "dbml",
                        Some(tok.line),
                        1 + paren_depth + angle_depth,
                        "DBML block",
                    )?;
                }
                TokenKind::Gt => angle_depth = angle_depth.saturating_sub(1),
                TokenKind::Newline if paren_depth > 0 => {
                    self.pos += 1;
                    continue;
                }
                TokenKind::Newline => break,
                _ => {}
            }
            type_tokens.push(self.eat().unwrap());
        }

        if paren_depth > 0 {
            return Err(syntax_err(
                col_line,
                format!("unclosed `(` in column type for `{col_name}`"),
                "add a closing `)` to the column type",
            ));
        }

        if type_tokens.is_empty() {
            return Err(syntax_err(
                col_line,
                format!("missing column type for `{col_name}`"),
                format!("provide a column type, e.g. `{col_name} varchar(255)`"),
            ));
        }

        // Validate unparenthesized words so SQL DDL constraints like `id int PRIMARY KEY`
        // or `id int pk` outside `[...]` are caught cleanly instead of swallowed into the type.
        let mut p_depth = 0usize;
        let mut a_depth = 0usize;
        let mut word_count = 0usize;
        let mut base_words: Vec<String> = Vec::new();
        for tok in &type_tokens {
            match &tok.kind {
                TokenKind::LParen => p_depth += 1,
                TokenKind::RParen => p_depth = p_depth.saturating_sub(1),
                TokenKind::Lt => a_depth += 1,
                TokenKind::Gt => a_depth = a_depth.saturating_sub(1),
                TokenKind::Ident(w) if p_depth == 0 && a_depth == 0 => {
                    let lower = w.to_ascii_lowercase();
                    if word_count > 0 {
                        if is_unbracketed_constraint_kw(&lower) {
                            let sample_base = base_words.join(" ");
                            return Err(syntax_err(
                                tok.line,
                                format!("column constraint `{w}` must be inside `[...]`"),
                                format!("write `{col_name} {sample_base} [pk, not null]`"),
                            ));
                        }
                        if !is_sql_type_modifier_kw(&lower) {
                            return Err(syntax_err(
                                tok.line,
                                format!("unexpected token `{w}` in column type for `{col_name}`"),
                                "quote multi-word custom types with `\"...\"` or wrap constraints in `[...]`",
                            ));
                        }
                    }
                    // Do not increment word_count across `schema.type` dot chains.
                    word_count += 1;
                    base_words.push(w.clone());
                }
                TokenKind::Dot if p_depth == 0 && a_depth == 0 => {
                    word_count = 0;
                }
                TokenKind::String(_, QuoteKind::Single | QuoteKind::TripleSingle)
                    if p_depth == 0 && a_depth == 0 =>
                {
                    return Err(syntax_err(
                        tok.line,
                        format!("unexpected string literal in column type for `{col_name}`"),
                        "provide a column type name before `[note: '...']`",
                    ));
                }
                _ => {}
            }
        }

        Ok(format_type_tokens(&type_tokens))
    }

    fn parse_column_settings(&mut self, col: &mut DbmlColumn) -> Result<()> {
        let mut pending_delete: Option<String> = None;
        let mut pending_update: Option<String> = None;
        let mut saw_delete_or_update_line: Option<usize> = None;

        self.parse_bracket_settings("column settings", |p| {
            let (kw, kw_line) = p.parse_ident_name("column setting")?;
            let lower = kw.to_ascii_lowercase();
            match lower.as_str() {
                "pk" => col.pk = true,
                "primary" => {
                    if matches!(
                        p.peek().map(|t| &t.kind),
                        Some(TokenKind::Ident(s)) if s.eq_ignore_ascii_case("key")
                    ) {
                        p.pos += 1;
                        col.pk = true;
                    } else {
                        return Err(syntax_err(
                            kw_line,
                            "expected `key` after `primary`",
                            "write `[primary key]` or `[pk]`",
                        ));
                    }
                }
                "not" => {
                    if matches!(
                        p.peek().map(|t| &t.kind),
                        Some(TokenKind::Ident(s)) if s.eq_ignore_ascii_case("null")
                    ) {
                        p.pos += 1;
                        col.not_null = true;
                    } else {
                        return Err(syntax_err(
                            kw_line,
                            "expected `null` after `not`",
                            "write `[not null]`",
                        ));
                    }
                }
                "null" => col.nullable = true,
                "unique" => col.unique = true,
                "increment" => col.increment = true,
                "default" => {
                    p.expect_colon(kw_line, "default")?;
                    let val = p.parse_default_value(kw_line)?;
                    col.default = Some(val);
                }
                "note" => {
                    p.expect_colon(kw_line, "note")?;
                    let (n, _) = p.parse_string_literal("column note")?;
                    col.note = Some(n);
                }
                "ref" => {
                    p.expect_colon(kw_line, "ref")?;
                    let op = p.parse_ref_op()?;
                    let target = p.parse_endpoint()?;
                    limits::charge_edges_diagram(
                        "dbml",
                        Some(kw_line),
                        1,
                        "DBML column or ref",
                    )?;
                    col.inline_refs.push(DbmlInlineRef {
                        op,
                        target,
                        delete: None,
                        update: None,
                        line: kw_line,
                    });
                }
                "delete" => {
                    p.expect_colon(kw_line, "delete")?;
                    let action = p.parse_ref_action(kw_line)?;
                    pending_delete = Some(action);
                    saw_delete_or_update_line = Some(kw_line);
                }
                "update" => {
                    p.expect_colon(kw_line, "update")?;
                    let action = p.parse_ref_action(kw_line)?;
                    pending_update = Some(action);
                    saw_delete_or_update_line = Some(kw_line);
                }
                other => {
                    return Err(unsupported_err(
                        kw_line,
                        format!("unknown column setting `{other}`"),
                        "supported settings are `pk`, `primary key`, `not null`, `null`, `unique`, `increment`, `default: ...`, `note: '...'`, and `ref: > table.col`",
                    ));
                }
            }
            Ok(())
        })?;

        if let Some(err_line) = saw_delete_or_update_line {
            if col.inline_refs.is_empty() {
                return Err(syntax_err(
                    err_line,
                    "`delete`/`update` actions inside column settings require a `ref:` setting",
                    "add `ref: > table.col` or move `delete:`/`update:` to a standalone `Ref:`",
                ));
            }
            for iref in &mut col.inline_refs {
                if pending_delete.is_some() {
                    iref.delete = pending_delete.clone();
                }
                if pending_update.is_some() {
                    iref.update = pending_update.clone();
                }
            }
        }

        Ok(())
    }

    fn parse_default_value(&mut self, line: usize) -> Result<String> {
        match self.peek().cloned() {
            Some(Token {
                kind: TokenKind::String(s, _),
                ..
            }) => {
                self.pos += 1;
                Ok(format!("'{s}'"))
            }
            Some(Token {
                kind: TokenKind::Backtick(s),
                ..
            }) => {
                self.pos += 1;
                Ok(s)
            }
            Some(Token {
                kind: TokenKind::Number(n),
                ..
            }) => {
                self.pos += 1;
                Ok(n)
            }
            Some(Token {
                kind: TokenKind::Dash,
                line: dash_line,
            }) => {
                self.pos += 1;
                match self.peek().cloned() {
                    Some(Token {
                        kind: TokenKind::Number(n),
                        ..
                    }) => {
                        self.pos += 1;
                        Ok(format!("-{n}"))
                    }
                    _ => Err(syntax_err(
                        dash_line,
                        "expected number after `-` in `default:`",
                        "provide a numeric literal like `default: -1` or quote string values",
                    )),
                }
            }
            Some(Token {
                kind: TokenKind::Ident(s),
                ..
            }) => {
                self.pos += 1;
                let mut out = s;
                // Allow unquoted function call like `default: now()`
                if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::LParen)) {
                    let mut depth = 0usize;
                    while let Some(tok) = self.peek().cloned() {
                        match tok.kind {
                            TokenKind::LParen => {
                                depth += 1;
                                limits::check_nesting_diagram(
                                    "dbml",
                                    Some(tok.line),
                                    1 + depth,
                                    "DBML block",
                                )?;
                                out.push('(');
                                self.pos += 1;
                            }
                            TokenKind::RParen => {
                                depth -= 1;
                                out.push(')');
                                self.pos += 1;
                                if depth == 0 {
                                    break;
                                }
                            }
                            TokenKind::Newline => {
                                return Err(syntax_err(
                                    line,
                                    "unclosed `(` in `default:` expression",
                                    "close the parentheses or wrap the expression in backticks `` `...` ``",
                                ));
                            }
                            other => {
                                out.push_str(&describe_token(&other));
                                self.pos += 1;
                            }
                        }
                    }
                }
                Ok(out)
            }
            Some(tok) => Err(syntax_err(
                tok.line,
                format!(
                    "expected value after `default:`, got `{}`",
                    describe_token(&tok.kind)
                ),
                "provide a literal or expression like `default: 'active'`, `default: 0`, or `` default: `now()` ``",
            )),
            None => Err(syntax_err(
                line,
                "expected value after `default:`",
                "provide a default value before `]`",
            )),
        }
    }

    fn parse_ref_action(&mut self, line: usize) -> Result<String> {
        match self.peek().cloned() {
            Some(Token {
                kind: TokenKind::String(s, _),
                ..
            }) => {
                self.pos += 1;
                Ok(s)
            }
            Some(Token {
                kind: TokenKind::Ident(first),
                ..
            }) => {
                self.pos += 1;
                let mut action = first.to_ascii_lowercase();
                if matches!(action.as_str(), "set" | "no")
                    && let Some(Token {
                        kind: TokenKind::Ident(second),
                        ..
                    }) = self.peek().cloned()
                {
                    self.pos += 1;
                    action.push(' ');
                    action.push_str(&second.to_ascii_lowercase());
                }
                if matches!(
                    action.as_str(),
                    "cascade" | "restrict" | "no action" | "set null" | "set default"
                ) {
                    Ok(action)
                } else {
                    Err(syntax_err(
                        line,
                        format!("unknown referential action `{action}`"),
                        "supported actions are `cascade`, `restrict`, `no action`, `set null`, and `set default`",
                    ))
                }
            }
            Some(tok) => Err(syntax_err(
                tok.line,
                format!(
                    "expected referential action, got `{}`",
                    describe_token(&tok.kind)
                ),
                "use `cascade`, `restrict`, `no action`, `set null`, or `set default`",
            )),
            None => Err(syntax_err(
                line,
                "expected referential action before end of file",
                "use `cascade`, `restrict`, `no action`, `set null`, or `set default`",
            )),
        }
    }

    fn parse_ref_op(&mut self) -> Result<DbmlRefOp> {
        match self.peek().cloned() {
            Some(Token {
                kind: TokenKind::Lt,
                ..
            }) => {
                self.pos += 1;
                Ok(DbmlRefOp::OneToMany)
            }
            Some(Token {
                kind: TokenKind::Gt,
                ..
            }) => {
                self.pos += 1;
                Ok(DbmlRefOp::ManyToOne)
            }
            Some(Token {
                kind: TokenKind::Dash,
                ..
            }) => {
                self.pos += 1;
                Ok(DbmlRefOp::OneToOne)
            }
            Some(Token {
                kind: TokenKind::LtGt,
                ..
            }) => {
                self.pos += 1;
                Ok(DbmlRefOp::ManyToMany)
            }
            Some(Token {
                kind: TokenKind::Arrow | TokenKind::BackArrow | TokenKind::FatArrow,
                line,
            }) => Err(syntax_err(
                line,
                "invalid DBML relationship operator",
                "DBML uses `<` (one-to-many), `>` (many-to-one), `-` (one-to-one), or `<>` (many-to-many)",
            )),
            Some(tok) => Err(syntax_err(
                tok.line,
                format!(
                    "expected relationship operator (`>`, `<`, `-`, `<>`), got `{}`",
                    describe_token(&tok.kind)
                ),
                "use `>` (many-to-one), `<` (one-to-many), `-` (one-to-one), or `<>` (many-to-many)",
            )),
            None => Err(syntax_err(
                self.last_line(),
                "expected relationship operator before end of file",
                "use `>`, `<`, `-`, or `<>`",
            )),
        }
    }

    /// Parses `[schema.]table.col` or `[schema.]table.(col1, col2)`.
    fn parse_endpoint(&mut self) -> Result<DbmlEndpoint> {
        let (first, start_line) = self.parse_ident_name("table name in Ref")?;
        if !matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Dot)) {
            return Err(syntax_err(
                start_line,
                format!("Ref endpoint `{first}` is missing `.column`"),
                format!("specify both table and column, e.g. `{first}.id`"),
            ));
        }
        self.pos += 1;

        // Could be `table.(col1, col2)` or `table.col` or `schema.table.(col1, col2)` or `schema.table.col`
        if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::LParen)) {
            let cols = self.parse_column_tuple()?;
            return Ok(DbmlEndpoint {
                schema: None,
                table: first,
                columns: cols,
            });
        }

        let (second, _) = self.parse_ident_name("table or column name in Ref")?;
        if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Dot)) {
            self.pos += 1;
            if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::LParen)) {
                let cols = self.parse_column_tuple()?;
                Ok(DbmlEndpoint {
                    schema: Some(first),
                    table: second,
                    columns: cols,
                })
            } else {
                let (col, col_line) = self.parse_ident_name("column name in Ref")?;
                if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Dot)) {
                    return Err(syntax_err(
                        col_line,
                        "too many `.` segments in Ref endpoint",
                        "expected `table.column` or `schema.table.column`",
                    ));
                }
                Ok(DbmlEndpoint {
                    schema: Some(first),
                    table: second,
                    columns: vec![col],
                })
            }
        } else {
            Ok(DbmlEndpoint {
                schema: None,
                table: first,
                columns: vec![second],
            })
        }
    }

    fn parse_column_tuple(&mut self) -> Result<Vec<String>> {
        let open_line = self.eat().expect("(").line;
        let mut cols = Vec::new();
        loop {
            self.skip_newlines();
            if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::RParen)) {
                self.pos += 1;
                break;
            }
            let (col, _) = self.parse_ident_name("column name in composite Ref")?;
            cols.push(col);
            self.skip_newlines();
            match self.peek() {
                Some(Token {
                    kind: TokenKind::Comma,
                    ..
                }) => {
                    self.pos += 1;
                }
                Some(Token {
                    kind: TokenKind::RParen,
                    ..
                }) => {}
                Some(tok) => {
                    return Err(syntax_err(
                        tok.line,
                        format!(
                            "expected `,` or `)` in composite Ref, got `{}`",
                            describe_token(&tok.kind)
                        ),
                        "write composite columns as `(col1, col2)`",
                    ));
                }
                None => {
                    return Err(syntax_err(
                        open_line,
                        "unclosed `(` in composite Ref",
                        "add a closing `)`",
                    ));
                }
            }
        }
        if cols.is_empty() {
            return Err(syntax_err(
                open_line,
                "composite Ref column list `()` cannot be empty",
                "list at least one column inside `(...)`",
            ));
        }
        Ok(cols)
    }

    fn parse_indexes_block(&mut self) -> Result<Vec<DbmlIndex>> {
        let _kw = self.eat().expect("indexes keyword");
        let open_line = self.expect_lbrace("indexes")?;
        limits::check_nesting_diagram("dbml", Some(open_line), 2, "DBML block")?;
        let mut out = Vec::new();

        loop {
            self.skip_block_separators();
            if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::RBrace)) {
                break;
            }
            if self.peek().is_none() {
                break;
            }

            let columns = if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::LParen)) {
                let paren_line = self.eat().unwrap().line;
                let mut cols = Vec::new();
                loop {
                    self.skip_newlines();
                    if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::RParen)) {
                        self.pos += 1;
                        break;
                    }
                    let (col, _) = self.parse_index_col_item()?;
                    cols.push(col);
                    self.skip_newlines();
                    match self.peek() {
                        Some(Token {
                            kind: TokenKind::Comma,
                            ..
                        }) => {
                            self.pos += 1;
                        }
                        Some(Token {
                            kind: TokenKind::RParen,
                            ..
                        }) => {}
                        Some(tok) => {
                            return Err(syntax_err(
                                tok.line,
                                format!(
                                    "expected `,` or `)` in composite index, got `{}`",
                                    describe_token(&tok.kind)
                                ),
                                "separate index columns with `,`",
                            ));
                        }
                        None => {
                            return Err(syntax_err(
                                paren_line,
                                "unclosed `(` in composite index",
                                "add a closing `)`",
                            ));
                        }
                    }
                }
                if cols.is_empty() {
                    return Err(syntax_err(
                        paren_line,
                        "composite index `()` cannot be empty",
                        "specify at least one column inside `(...)`",
                    ));
                }
                cols
            } else {
                let (col, _) = self.parse_index_col_item()?;
                vec![col]
            };

            let mut idx = DbmlIndex {
                columns,
                pk: false,
                unique: false,
                name: None,
                index_type: None,
                note: None,
            };

            if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::LBracket)) {
                self.parse_bracket_settings("index settings", |p| {
                    let (key, key_line) = p.parse_ident_name("index setting")?;
                    match key.to_ascii_lowercase().as_str() {
                        "pk" => idx.pk = true,
                        "primary" => {
                            if matches!(
                                p.peek().map(|t| &t.kind),
                                Some(TokenKind::Ident(s)) if s.eq_ignore_ascii_case("key")
                            ) {
                                p.pos += 1;
                                idx.pk = true;
                            } else {
                                return Err(syntax_err(
                                    key_line,
                                    "expected `key` after `primary` in index settings",
                                    "write `[pk]` or `[primary key]`",
                                ));
                            }
                        }
                        "unique" => idx.unique = true,
                        "name" => {
                            p.expect_colon(key_line, "name")?;
                            let (n, _) = p.parse_string_literal("index name")?;
                            idx.name = Some(n);
                        }
                        "type" => {
                            p.expect_colon(key_line, "type")?;
                            let ty = p.parse_scalar_value("index type")?;
                            idx.index_type = Some(ty);
                        }
                        "note" => {
                            p.expect_colon(key_line, "note")?;
                            let (n, _) = p.parse_string_literal("index note")?;
                            idx.note = Some(n);
                        }
                        other => {
                            return Err(unsupported_err(
                                key_line,
                                format!("unknown index setting `{other}`"),
                                "supported index settings are `pk`, `unique`, `name: '...'`, `type: btree|hash`, and `note: '...'`",
                            ));
                        }
                    }
                    Ok(())
                })?;
            }

            self.consume_block_stmt_end("index entry")?;
            out.push(idx);
        }

        self.expect_rbrace(open_line, "indexes")?;
        self.consume_block_stmt_end("indexes")?;
        Ok(out)
    }

    fn parse_index_col_item(&mut self) -> Result<(String, usize)> {
        match self.peek().cloned() {
            Some(Token {
                kind: TokenKind::Ident(s) | TokenKind::Backtick(s) | TokenKind::String(s, _),
                line,
            }) => {
                self.pos += 1;
                Ok((s, line))
            }
            Some(tok) => Err(syntax_err(
                tok.line,
                format!(
                    "expected column or expression in index, got `{}`",
                    describe_token(&tok.kind)
                ),
                "specify a column name or backtick expression like `` `lower(email)` ``",
            )),
            None => Err(syntax_err(
                self.last_line(),
                "expected column in index before end of file",
                "specify a column name inside `indexes { ... }`",
            )),
        }
    }

    fn parse_enum(&mut self) -> Result<DbmlEnum> {
        let enum_tok = self.eat().expect("enum keyword");
        let (schema, name, _) = self.parse_qualified_name("Enum name")?;
        let open_line = self.expect_lbrace(&format!("Enum `{name}`"))?;
        limits::check_nesting_diagram("dbml", Some(open_line), 1, "DBML block")?;
        let mut values = Vec::new();

        loop {
            self.skip_block_separators();
            if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::RBrace)) {
                break;
            }
            if self.peek().is_none() {
                break;
            }

            let val_name = match self.peek().cloned() {
                Some(Token {
                    kind: TokenKind::Ident(s) | TokenKind::String(s, _) | TokenKind::Backtick(s),
                    ..
                }) => {
                    self.pos += 1;
                    s
                }
                Some(tok) => {
                    return Err(syntax_err(
                        tok.line,
                        format!("expected enum value, got `{}`", describe_token(&tok.kind)),
                        "write one identifier or quoted string per line inside `Enum { ... }`",
                    ));
                }
                None => break,
            };

            let mut val_note = None;
            if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::LBracket)) {
                self.parse_bracket_settings("enum value settings", |p| {
                    let (key, key_line) = p.parse_ident_name("enum value setting")?;
                    if key.eq_ignore_ascii_case("note") {
                        p.expect_colon(key_line, "note")?;
                        let (n, _) = p.parse_string_literal("enum value note")?;
                        val_note = Some(n);
                        Ok(())
                    } else {
                        Err(unsupported_err(
                            key_line,
                            format!("unsupported enum value setting `{key}`"),
                            "enum values only support `[note: '...']`",
                        ))
                    }
                })?;
            }

            self.consume_block_stmt_end("enum value")?;
            values.push(DbmlEnumValue {
                name: val_name,
                note: val_note,
            });
        }

        self.expect_rbrace(open_line, &format!("Enum `{name}`"))?;
        self.consume_stmt_end("Enum")?;
        if values.is_empty() {
            return Err(syntax_err(
                enum_tok.line,
                format!("Enum `{name}` has no values"),
                "add at least one enum value inside `{ ... }`",
            ));
        }

        Ok(DbmlEnum {
            schema,
            name,
            values,
            line: enum_tok.line,
        })
    }

    fn parse_table_group(&mut self) -> Result<DbmlTableGroup> {
        let tg_tok = self.eat().expect("tablegroup keyword");
        let (name, _) = self.parse_ident_name("TableGroup name")?;

        let mut color = None;
        let mut group_note = None;
        if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::LBracket)) {
            self.parse_bracket_settings("TableGroup settings", |p| {
                let (key, key_line) = p.parse_ident_name("TableGroup setting")?;
                match key.to_ascii_lowercase().as_str() {
                    "color" => {
                        p.expect_colon(key_line, "color")?;
                        let (c, _) = p.parse_color_literal("TableGroup color")?;
                        color = Some(c);
                    }
                    "note" => {
                        p.expect_colon(key_line, "note")?;
                        let (n, _) = p.parse_string_literal("TableGroup note")?;
                        group_note = Some(n);
                    }
                    other => {
                        return Err(unsupported_err(
                            key_line,
                            format!("unsupported TableGroup setting `{other}`"),
                            "supported TableGroup settings are `color` and `note`",
                        ));
                    }
                }
                Ok(())
            })?;
        }

        let open_line = self.expect_lbrace(&format!("TableGroup `{name}`"))?;
        limits::check_nesting_diagram("dbml", Some(open_line), 1, "DBML block")?;
        let mut tables = Vec::new();

        loop {
            self.skip_block_separators();
            if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::RBrace)) {
                break;
            }
            if self.peek().is_none() {
                break;
            }

            if matches!(
                self.peek().map(|t| &t.kind),
                Some(TokenKind::Ident(s)) if s.eq_ignore_ascii_case("note")
            ) && matches!(
                self.peek_non_nl_after(1).map(|t| &t.kind),
                Some(TokenKind::Colon | TokenKind::LBrace)
            ) {
                let (n, _) = self.parse_note_directive(true)?;
                group_note = Some(n);
                continue;
            }

            let (schema, tbl_name, line) = self.parse_qualified_name("table name in TableGroup")?;
            tables.push(DbmlTableRef {
                schema,
                name: tbl_name,
                line,
            });

            if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Comma)) {
                self.pos += 1;
            } else {
                self.consume_block_stmt_end("TableGroup entry")?;
            }
        }

        self.expect_rbrace(open_line, &format!("TableGroup `{name}`"))?;
        self.consume_stmt_end("TableGroup")?;

        Ok(DbmlTableGroup {
            name,
            color,
            note: group_note,
            tables,
            line: tg_tok.line,
        })
    }

    fn parse_top_ref(&mut self) -> Result<Vec<DbmlRef>> {
        let ref_tok = self.eat().expect("ref keyword");
        let name = match self.peek().map(|t| &t.kind) {
            Some(TokenKind::Colon | TokenKind::LBrace | TokenKind::Newline) => None,
            _ => {
                let (n, n_line) = self.parse_ident_name("Ref name")?;
                // Check common typo `Ref a.id > b.a_id` (forgot `:`)
                if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Dot)) {
                    return Err(syntax_err(
                        n_line,
                        "expected `:` or `{` after `Ref` (missing `:` before table endpoint)",
                        "write `Ref: table1.col > table2.col` or `Ref name: table1.col > table2.col`",
                    ));
                }
                Some(n)
            }
        };

        self.skip_newlines();
        match self.peek().map(|t| &t.kind) {
            Some(TokenKind::Colon) => {
                self.pos += 1;
                let r = self.parse_ref_body(name, ref_tok.line)?;
                limits::charge_edges_diagram("dbml", Some(r.line), 1, "DBML column or ref")?;
                self.consume_stmt_end("Ref")?;
                Ok(vec![r])
            }
            Some(TokenKind::LBrace) => {
                let open_line = self.eat().unwrap().line;
                limits::check_nesting_diagram("dbml", Some(open_line), 1, "DBML block")?;
                let mut refs = Vec::new();
                loop {
                    self.skip_block_separators();
                    if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::RBrace)) {
                        break;
                    }
                    if self.peek().is_none() {
                        break;
                    }
                    let r = self.parse_ref_body(name.clone(), self.current_line())?;
                    limits::charge_edges_diagram("dbml", Some(r.line), 1, "DBML column or ref")?;
                    self.consume_block_stmt_end("Ref entry")?;
                    refs.push(r);
                }
                self.expect_rbrace(open_line, "Ref")?;
                self.consume_stmt_end("Ref")?;
                if refs.is_empty() {
                    return Err(syntax_err(
                        open_line,
                        "empty `Ref { ... }` block",
                        "add a relationship inside `Ref { table1.col > table2.col }`",
                    ));
                }
                Ok(refs)
            }
            Some(tok) => Err(syntax_err(
                ref_tok.line,
                format!(
                    "expected `:` or `{{` after `Ref`, got `{}`",
                    describe_token(tok)
                ),
                "write `Ref: table1.col > table2.col`",
            )),
            None => Err(syntax_err(
                ref_tok.line,
                "expected `:` or `{` after `Ref`",
                "write `Ref: table1.col > table2.col`",
            )),
        }
    }

    fn parse_ref_body(&mut self, name: Option<String>, line: usize) -> Result<DbmlRef> {
        let left = self.parse_endpoint()?;
        let op = self.parse_ref_op()?;
        let right = self.parse_endpoint()?;

        if left.columns.len() != right.columns.len() {
            return Err(syntax_err(
                line,
                format!(
                    "composite Ref column count mismatch ({} vs {})",
                    left.columns.len(),
                    right.columns.len()
                ),
                "ensure both sides of the composite Ref list the same number of columns",
            ));
        }

        let mut delete = None;
        let mut update = None;
        let mut color = None;

        if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::LBracket)) {
            self.parse_bracket_settings("Ref settings", |p| {
                let (key, key_line) = p.parse_ident_name("Ref setting")?;
                match key.to_ascii_lowercase().as_str() {
                    "delete" => {
                        p.expect_colon(key_line, "delete")?;
                        delete = Some(p.parse_ref_action(key_line)?);
                    }
                    "update" => {
                        p.expect_colon(key_line, "update")?;
                        update = Some(p.parse_ref_action(key_line)?);
                    }
                    "color" => {
                        p.expect_colon(key_line, "color")?;
                        color = Some(p.parse_color_literal("Ref color")?.0);
                    }
                    "note" => {
                        p.expect_colon(key_line, "note")?;
                        let _ = p.parse_string_literal("Ref note")?;
                    }
                    other => {
                        return Err(unsupported_err(
                            key_line,
                            format!("unsupported Ref setting `{other}`"),
                            "supported Ref settings are `delete`, `update`, `color`, and `note`",
                        ));
                    }
                }
                Ok(())
            })?;
        }

        Ok(DbmlRef {
            name,
            op,
            left,
            right,
            delete,
            update,
            color,
            line,
        })
    }

    fn parse_top_note(&mut self) -> Result<DbmlNote> {
        let note_tok = self.eat().expect("note keyword");
        match self.peek().map(|t| &t.kind) {
            Some(TokenKind::Colon) => {
                self.pos += 1;
                let (content, _) = self.parse_string_literal("Note")?;
                self.consume_stmt_end("Note")?;
                Ok(DbmlNote {
                    name: None,
                    content,
                    line: note_tok.line,
                })
            }
            Some(TokenKind::LBrace) | Some(TokenKind::Newline) => {
                let open_line = self.expect_lbrace("Note")?;
                limits::check_nesting_diagram("dbml", Some(open_line), 1, "DBML block")?;
                self.skip_newlines();
                let (content, _) = self.parse_string_literal("Note")?;
                self.expect_rbrace(open_line, "Note")?;
                self.consume_stmt_end("Note")?;
                Ok(DbmlNote {
                    name: None,
                    content,
                    line: note_tok.line,
                })
            }
            _ => {
                let (name, _) = self.parse_ident_name("Note name")?;
                let open_line = self.expect_lbrace(&format!("Note `{name}`"))?;
                limits::check_nesting_diagram("dbml", Some(open_line), 1, "DBML block")?;
                self.skip_newlines();
                let (content, _) = self.parse_string_literal("Note")?;
                self.expect_rbrace(open_line, &format!("Note `{name}`"))?;
                self.consume_stmt_end("Note")?;
                Ok(DbmlNote {
                    name: Some(name),
                    content,
                    line: note_tok.line,
                })
            }
        }
    }
}

fn is_unbracketed_constraint_kw(lower: &str) -> bool {
    matches!(
        lower,
        "pk" | "primary"
            | "unique"
            | "increment"
            | "auto_increment"
            | "autoincrement"
            | "references"
            | "null"
            | "not"
            | "default"
            | "note"
            | "ref"
    )
}

fn is_sql_type_modifier_kw(lower: &str) -> bool {
    matches!(
        lower,
        "precision"
            | "varying"
            | "with"
            | "without"
            | "time"
            | "zone"
            | "local"
            | "unsigned"
            | "signed"
            | "zerofill"
            | "national"
            | "character"
            | "char"
            | "long"
            | "int"
            | "integer"
            | "bigint"
            | "smallint"
            | "tinyint"
            | "mediumint"
            | "year"
            | "month"
            | "day"
            | "hour"
            | "minute"
            | "second"
            | "to"
            | "double"
    )
}

fn format_type_tokens(tokens: &[Token]) -> String {
    let mut out = String::new();
    for (idx, tok) in tokens.iter().enumerate() {
        let prev = idx.checked_sub(1).and_then(|p| tokens.get(p));
        let need_space = match (&tok.kind, prev.map(|t| &t.kind)) {
            (_, None) => false,
            (
                TokenKind::LParen
                | TokenKind::RParen
                | TokenKind::LBracket
                | TokenKind::RBracket
                | TokenKind::Comma
                | TokenKind::Dot
                | TokenKind::Lt
                | TokenKind::Gt,
                _,
            ) => false,
            (_, Some(TokenKind::Comma)) => true,
            (_, Some(TokenKind::LParen | TokenKind::LBracket | TokenKind::Dot | TokenKind::Lt)) => {
                false
            }
            _ => true,
        };
        if need_space {
            out.push(' ');
        }
        match &tok.kind {
            TokenKind::String(s, QuoteKind::Double) if tokens.len() == 1 => {
                out.push_str(s);
            }
            TokenKind::String(s, QuoteKind::Single) => {
                out.push('\'');
                out.push_str(s);
                out.push('\'');
            }
            TokenKind::String(s, QuoteKind::Double) => {
                out.push('"');
                out.push_str(s);
                out.push('"');
            }
            TokenKind::String(s, _) => {
                out.push('\'');
                out.push_str(s);
                out.push('\'');
            }
            kind => out.push_str(&describe_token(kind)),
        }
    }
    out
}

fn describe_token(kind: &TokenKind) -> String {
    match kind {
        TokenKind::Ident(s)
        | TokenKind::String(s, _)
        | TokenKind::Backtick(s)
        | TokenKind::Number(s)
        | TokenKind::HexColor(s) => s.clone(),
        TokenKind::LBrace => "{".to_string(),
        TokenKind::RBrace => "}".to_string(),
        TokenKind::LBracket => "[".to_string(),
        TokenKind::RBracket => "]".to_string(),
        TokenKind::LParen => "(".to_string(),
        TokenKind::RParen => ")".to_string(),
        TokenKind::Colon => ":".to_string(),
        TokenKind::Comma => ",".to_string(),
        TokenKind::Dot => ".".to_string(),
        TokenKind::Gt => ">".to_string(),
        TokenKind::Lt => "<".to_string(),
        TokenKind::Dash => "-".to_string(),
        TokenKind::LtGt => "<>".to_string(),
        TokenKind::Arrow => "->".to_string(),
        TokenKind::BackArrow => "<-".to_string(),
        TokenKind::FatArrow => "=>".to_string(),
        TokenKind::Equal => "=".to_string(),
        TokenKind::Symbol(c) => c.to_string(),
        TokenKind::Semicolon => ";".to_string(),
        TokenKind::Tilde => "~".to_string(),
        TokenKind::At => "@".to_string(),
        TokenKind::Newline => "<newline>".to_string(),
    }
}

pub(crate) fn parse_dbml(source: &str) -> Result<DbmlDocument> {
    if source.trim().is_empty() {
        return Err(dbml_error(
            None,
            "syntax_error",
            "DBML source is empty",
            Some("define tables with `Table users { id int [pk] }`"),
        ));
    }
    let tokens = tokenize(source)?;
    let mut parser = Parser::new(tokens);
    parser.parse_document()
}
