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

//! Pure-Rust relaxed JSON5 parser with 1-based line tracking for WaveDrom.
//!
//! Supports standard JSON plus JSON5 extensions commonly emitted in WaveDrom
//! documentation and LLM output: `//` line comments, `/* ... */` block
//! comments, trailing commas in objects and arrays, single-quoted strings,
//! unquoted identifier keys, leading `+` / `.` / trailing `.` numbers, and
//! hexadecimal integer literals.

use super::super::error::{Error, Result};
use super::super::limits;

const MAX_NESTING_DEPTH: usize = 64;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SpannedValue {
    pub(crate) kind: ValueKind,
    pub(crate) line: usize,
    pub(crate) col: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ObjectEntry {
    pub(crate) key: String,
    pub(crate) key_line: usize,
    pub(crate) value: SpannedValue,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum JsonNumber {
    Int(i64),
    Float(f64),
}

impl JsonNumber {
    pub(crate) fn as_f64(self) -> f64 {
        match self {
            JsonNumber::Int(v) => v as f64,
            JsonNumber::Float(v) => v,
        }
    }

    pub(crate) fn as_i64(self) -> Option<i64> {
        match self {
            JsonNumber::Int(v) => Some(v),
            JsonNumber::Float(v) => {
                if v.is_finite()
                    && v.fract() == 0.0
                    && v >= (i64::MIN as f64)
                    && v <= (i64::MAX as f64)
                {
                    Some(v as i64)
                } else {
                    None
                }
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ValueKind {
    Null,
    Bool(bool),
    Number(JsonNumber),
    Str(String),
    Array(Vec<SpannedValue>),
    Object(Vec<ObjectEntry>),
}

impl SpannedValue {
    pub(crate) fn type_name(&self) -> &'static str {
        match self.kind {
            ValueKind::Null => "null",
            ValueKind::Bool(_) => "boolean",
            ValueKind::Number(_) => "number",
            ValueKind::Str(_) => "string",
            ValueKind::Array(_) => "array",
            ValueKind::Object(_) => "object",
        }
    }
}

pub(crate) fn parse_json5(source: &str) -> Result<SpannedValue> {
    let mut parser = Parser::new(source);
    parser.skip_ws_and_comments()?;
    if parser.is_eof() {
        return Err(Error::Diagram {
            language: "wavedrom",
            line: None,
            code: "empty_input",
            message: "WaveDrom source is empty".to_string(),
            suggestion: Some(
                "Provide a WaveDrom JSON/JSON5 object with `signal` or `reg`, e.g. `{ \"signal\": [{ \"name\": \"clk\", \"wave\": \"p....\" }] }`."
                    .to_string(),
            ),
        });
    }

    let value = parser.parse_value(0)?;
    parser.skip_ws_and_comments()?;
    if !parser.is_eof() {
        let line = parser.line;
        let preview = parser.peek_snippet();
        return Err(syntax_err(
            line,
            format!("unexpected trailing token `{preview}` after WaveDrom root value"),
            "Ensure the input contains a single valid JSON or JSON5 object.",
        ));
    }
    Ok(value)
}

fn syntax_err(line: usize, message: impl Into<String>, suggestion: impl Into<String>) -> Error {
    Error::Diagram {
        language: "wavedrom",
        line: Some(line),
        code: "syntax_error",
        message: message.into(),
        suggestion: Some(suggestion.into()),
    }
}

struct Parser<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
    line: usize,
    col: usize,
}

impl<'a> Parser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: 0,
            line: 1,
            col: 1,
        }
    }

    fn is_eof(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn peek_char(&self) -> Option<char> {
        self.src[self.pos..].chars().next()
    }

    fn peek_byte(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn next_char(&mut self) -> Option<char> {
        let ch = self.peek_char()?;
        self.pos += ch.len_utf8();
        if ch == '\r' {
            if self.peek_byte() == Some(b'\n') {
                self.pos += 1;
            }
            self.line += 1;
            self.col = 1;
        } else if ch == '\n' {
            self.line += 1;
            self.col = 1;
        } else {
            self.col += 1;
        }
        Some(ch)
    }

    fn advance_ascii(&mut self, n: usize) {
        self.pos += n;
        self.col += n;
    }

    fn peek_snippet(&self) -> String {
        self.src[self.pos..]
            .chars()
            .take(16)
            .take_while(|c| !c.is_control())
            .collect()
    }

    fn skip_ws_and_comments(&mut self) -> Result<()> {
        loop {
            while let Some(ch) = self.peek_char() {
                if is_json5_whitespace(ch) {
                    self.next_char();
                } else {
                    break;
                }
            }

            if self.src[self.pos..].starts_with("//") {
                self.advance_ascii(2);
                while let Some(ch) = self.peek_char() {
                    if ch == '\n' || ch == '\r' {
                        break;
                    }
                    self.next_char();
                }
                continue;
            }

            if self.src[self.pos..].starts_with("/*") {
                let start_line = self.line;
                self.advance_ascii(2);
                let mut closed = false;
                while !self.is_eof() {
                    if self.src[self.pos..].starts_with("*/") {
                        self.advance_ascii(2);
                        closed = true;
                        break;
                    }
                    self.next_char();
                }
                if !closed {
                    return Err(syntax_err(
                        start_line,
                        "unterminated `/* ... */` block comment",
                        "Close the block comment with `*/`.",
                    ));
                }
                continue;
            }

            break;
        }
        Ok(())
    }

    fn parse_value(&mut self, depth: usize) -> Result<SpannedValue> {
        if limits::is_active() {
            let max_d = limits::effective_max_nesting(MAX_NESTING_DEPTH);
            // Allow 5 wrapper levels for valid `{ signal: [ <G groups> { data: [...] } ] }` JSON5 overhead.
            if max_d == 0 || depth > max_d.saturating_add(5) {
                return Err(super::super::diag::Diag::diagram_limit(
                    "wavedrom",
                    "max_nesting_depth",
                    super::super::error_codes::FeatureTag::LimitMaxNestingDepth,
                    Some(self.line),
                    format!("WaveDrom JSON5 depth ({depth}) exceeds max_nesting_depth ({max_d})"),
                )
                .with_suggestion("Flatten deeply nested signal groups or arrays.")
                .into_tagged_error());
            }
        } else if depth > MAX_NESTING_DEPTH {
            return Err(super::super::diag::Diag::diagram(
                "wavedrom",
                super::super::error_codes::ErrorCode::NestingLimit,
                Some(self.line),
                format!("WaveDrom JSON5 nesting exceeds maximum depth ({MAX_NESTING_DEPTH})"),
            )
            .with_feature(super::super::error_codes::FeatureTag::LimitMaxNestingDepth)
            .with_suggestion("Flatten deeply nested signal groups or arrays.")
            .into_tagged_error());
        }

        self.skip_ws_and_comments()?;
        let line = self.line;
        let col = self.col;
        let Some(ch) = self.peek_char() else {
            return Err(syntax_err(
                line,
                "unexpected end of input while expecting a value",
                "Complete the JSON/JSON5 value or object.",
            ));
        };

        let kind = match ch {
            '{' => self.parse_object(depth + 1)?,
            '[' => self.parse_array(depth + 1)?,
            '"' | '\'' => ValueKind::Str(self.parse_string()?),
            '0'..='9' | '+' | '-' | '.' => ValueKind::Number(self.parse_number()?),
            _ if is_ident_start(ch) => {
                let word = self.parse_ident();
                match word.as_str() {
                    "true" => ValueKind::Bool(true),
                    "false" => ValueKind::Bool(false),
                    "null" => ValueKind::Null,
                    "NaN" | "Infinity" => {
                        return Err(syntax_err(
                            line,
                            format!("non-finite literal `{word}` is not valid in WaveDrom"),
                            "Use a finite numeric value instead.",
                        ));
                    }
                    _ => {
                        return Err(syntax_err(
                            line,
                            format!("unexpected bare identifier `{word}`"),
                            "Quote string values (`\"...\"` or `'...'`), or wrap the diagram in `{ \"signal\": [...] }` / `{ \"reg\": [...] }`.",
                        ));
                    }
                }
            }
            other => {
                return Err(syntax_err(
                    line,
                    format!("unexpected character `{other}`"),
                    "Check for missing quotes, commas, or unmatched delimiters.",
                ));
            }
        };

        Ok(SpannedValue { kind, line, col })
    }

    fn parse_object(&mut self, depth: usize) -> Result<ValueKind> {
        let open_line = self.line;
        self.next_char(); // '{'
        let mut entries = Vec::new();

        loop {
            self.skip_ws_and_comments()?;
            if self.peek_char() == Some('}') {
                self.next_char();
                return Ok(ValueKind::Object(entries));
            }
            if self.is_eof() {
                return Err(syntax_err(
                    open_line,
                    "unclosed `{` object",
                    "Add a matching `}` to close the object.",
                ));
            }

            let key_line = self.line;
            let key = match self.peek_char() {
                Some('"' | '\'') => self.parse_string()?,
                Some(ch) if is_ident_start(ch) => self.parse_ident(),
                Some(other) => {
                    return Err(syntax_err(
                        key_line,
                        format!("expected object key, found `{other}`"),
                        "Use a quoted string or unquoted identifier as the object key.",
                    ));
                }
                None => unreachable!(),
            };

            self.skip_ws_and_comments()?;
            if self.peek_char() != Some(':') {
                let err_line = self.line;
                return Err(syntax_err(
                    err_line,
                    format!("expected `:` after object key `{key}`"),
                    "Separate object keys and values with `:`.",
                ));
            }
            self.next_char(); // ':'

            let value = self.parse_value(depth)?;
            entries.push(ObjectEntry {
                key,
                key_line,
                value,
            });

            self.skip_ws_and_comments()?;
            match self.peek_char() {
                Some(',') => {
                    self.next_char();
                }
                Some('}') => {
                    self.next_char();
                    return Ok(ValueKind::Object(entries));
                }
                Some(other) => {
                    let err_line = self.line;
                    return Err(syntax_err(
                        err_line,
                        format!("expected `,` or `}}` in object, found `{other}`"),
                        "Add a `,` between object fields or close with `}`.",
                    ));
                }
                None => {
                    return Err(syntax_err(
                        open_line,
                        "unclosed `{` object",
                        "Add a matching `}` to close the object.",
                    ));
                }
            }
        }
    }

    fn parse_array(&mut self, depth: usize) -> Result<ValueKind> {
        let open_line = self.line;
        self.next_char(); // '['
        let mut items = Vec::new();

        loop {
            self.skip_ws_and_comments()?;
            if self.peek_char() == Some(']') {
                self.next_char();
                return Ok(ValueKind::Array(items));
            }
            if self.is_eof() {
                return Err(syntax_err(
                    open_line,
                    "unclosed `[` array",
                    "Add a matching `]` to close the array.",
                ));
            }
            if self.peek_char() == Some(',') {
                let err_line = self.line;
                return Err(syntax_err(
                    err_line,
                    "empty array slot (unexpected `,`)",
                    "Use `{}` for blank spacer rows in `signal` arrays, and remove extra commas.",
                ));
            }

            items.push(self.parse_value(depth)?);

            self.skip_ws_and_comments()?;
            match self.peek_char() {
                Some(',') => {
                    self.next_char();
                }
                Some(']') => {
                    self.next_char();
                    return Ok(ValueKind::Array(items));
                }
                Some(other) => {
                    let err_line = self.line;
                    return Err(syntax_err(
                        err_line,
                        format!("expected `,` or `]` in array, found `{other}`"),
                        "Separate array elements with `,` or close with `]`.",
                    ));
                }
                None => {
                    return Err(syntax_err(
                        open_line,
                        "unclosed `[` array",
                        "Add a matching `]` to close the array.",
                    ));
                }
            }
        }
    }

    fn parse_ident(&mut self) -> String {
        let start = self.pos;
        self.next_char();
        while let Some(ch) = self.peek_char() {
            if is_ident_continue(ch) {
                self.next_char();
            } else {
                break;
            }
        }
        self.src[start..self.pos].to_string()
    }

    fn parse_string(&mut self) -> Result<String> {
        let start_line = self.line;
        let quote = self.next_char().unwrap_or('"');
        let mut out = String::new();

        loop {
            let Some(ch) = self.peek_char() else {
                return Err(syntax_err(
                    start_line,
                    format!("unterminated string literal starting with `{quote}`"),
                    format!("Close the string with a matching `{quote}`."),
                ));
            };
            if ch == quote {
                self.next_char();
                return Ok(out);
            }
            if ch == '\n' || ch == '\r' {
                return Err(syntax_err(
                    start_line,
                    "unescaped newline inside string literal",
                    "Use `\\n` for newlines or `\\` at the end of a line for line continuation.",
                ));
            }
            if ch == '\\' {
                let esc_line = self.line;
                self.next_char(); // '\'
                let Some(esc) = self.peek_char() else {
                    return Err(syntax_err(
                        start_line,
                        "unterminated escape sequence at end of string",
                        format!("Close the string with `{quote}`."),
                    ));
                };
                match esc {
                    '"' | '\'' | '\\' | '/' => {
                        self.next_char();
                        out.push(esc);
                    }
                    'b' => {
                        self.next_char();
                        out.push('\x08');
                    }
                    'f' => {
                        self.next_char();
                        out.push('\x0C');
                    }
                    'n' => {
                        self.next_char();
                        out.push('\n');
                    }
                    'r' => {
                        self.next_char();
                        out.push('\r');
                    }
                    't' => {
                        self.next_char();
                        out.push('\t');
                    }
                    'v' => {
                        self.next_char();
                        out.push('\x0B');
                    }
                    '0' => {
                        self.next_char();
                        if self.peek_char().is_some_and(|c| c.is_ascii_digit()) {
                            return Err(syntax_err(
                                esc_line,
                                "octal escape sequences are not supported in JSON5 strings",
                                "Use `\\u00XX` or `\\xXX` instead.",
                            ));
                        }
                        out.push('\0');
                    }
                    '\n' | '\r' => {
                        self.next_char();
                    }
                    'x' => {
                        self.next_char();
                        let val = self.parse_hex_digits(2, esc_line)?;
                        if let Some(c) = char::from_u32(val) {
                            out.push(c);
                        }
                    }
                    'u' => {
                        self.next_char();
                        if self.peek_char() == Some('{') {
                            self.next_char();
                            let mut val: u32 = 0;
                            let mut count = 0;
                            while let Some(c) = self.peek_char() {
                                if c == '}' {
                                    break;
                                }
                                let Some(d) = c.to_digit(16) else {
                                    return Err(syntax_err(
                                        esc_line,
                                        "invalid hex digit in `\\u{...}` escape",
                                        "Use 1 to 6 hexadecimal digits inside `\\u{...}`.",
                                    ));
                                };
                                val = val.saturating_mul(16).saturating_add(d);
                                count += 1;
                                if count > 6 {
                                    return Err(syntax_err(
                                        esc_line,
                                        "unicode escape `\\u{...}` is out of range",
                                        "Use a valid Unicode scalar value <= 10FFFF.",
                                    ));
                                }
                                self.next_char();
                            }
                            if self.peek_char() != Some('}') || count == 0 {
                                return Err(syntax_err(
                                    esc_line,
                                    "malformed `\\u{...}` escape",
                                    "Close the escape with `}`.",
                                ));
                            }
                            self.next_char();
                            let Some(decoded) = char::from_u32(val) else {
                                return Err(syntax_err(
                                    esc_line,
                                    "unicode escape `\\u{...}` is not a valid scalar value",
                                    "Provide a valid Unicode code point.",
                                ));
                            };
                            out.push(decoded);
                        } else {
                            let code = self.parse_hex_digits(4, esc_line)?;
                            if (0xD800..=0xDBFF).contains(&code) {
                                if self.src[self.pos..].starts_with("\\u") {
                                    self.advance_ascii(2);
                                    let low = self.parse_hex_digits(4, esc_line)?;
                                    if (0xDC00..=0xDFFF).contains(&low) {
                                        let combined =
                                            0x10000 + (((code - 0xD800) << 10) | (low - 0xDC00));
                                        let Some(decoded) = char::from_u32(combined) else {
                                            return Err(syntax_err(
                                                esc_line,
                                                "invalid UTF-16 surrogate pair",
                                                "Provide a valid Unicode escape.",
                                            ));
                                        };
                                        out.push(decoded);
                                    } else {
                                        return Err(syntax_err(
                                            esc_line,
                                            "unpaired high surrogate in string escape",
                                            "Provide a valid low surrogate `\\uDC00..\\uDFFF`.",
                                        ));
                                    }
                                } else {
                                    return Err(syntax_err(
                                        esc_line,
                                        "unpaired high surrogate in string escape",
                                        "Provide a valid Unicode code point.",
                                    ));
                                }
                            } else if let Some(decoded) = char::from_u32(code) {
                                out.push(decoded);
                            } else {
                                return Err(syntax_err(
                                    esc_line,
                                    "invalid unicode code point in string escape",
                                    "Provide a valid `\\uXXXX` escape.",
                                ));
                            }
                        }
                    }
                    other => {
                        self.next_char();
                        out.push(other);
                    }
                }
            } else {
                self.next_char();
                out.push(ch);
            }
        }
    }

    fn parse_hex_digits(&mut self, count: usize, err_line: usize) -> Result<u32> {
        let mut val = 0u32;
        for _ in 0..count {
            let Some(ch) = self.peek_char() else {
                return Err(syntax_err(
                    err_line,
                    "truncated hex escape in string",
                    "Complete the hex escape digits.",
                ));
            };
            let Some(digit) = ch.to_digit(16) else {
                return Err(syntax_err(
                    err_line,
                    format!("invalid hex digit `{ch}` in string escape"),
                    "Use hexadecimal digits `0-9`, `a-f`, `A-F`.",
                ));
            };
            self.next_char();
            val = (val << 4) | digit;
        }
        Ok(val)
    }

    fn parse_number(&mut self) -> Result<JsonNumber> {
        let line = self.line;
        let start = self.pos;

        let sign: i64 = match self.peek_char() {
            Some('+') => {
                self.next_char();
                1
            }
            Some('-') => {
                self.next_char();
                -1
            }
            _ => 1,
        };

        if self.src[self.pos..].starts_with("Infinity") {
            return Err(syntax_err(
                line,
                "non-finite numeric literal `Infinity` is not valid in WaveDrom",
                "Use a finite number instead.",
            ));
        }
        if self.src[self.pos..].starts_with("NaN") {
            return Err(syntax_err(
                line,
                "non-finite numeric literal `NaN` is not valid in WaveDrom",
                "Use a finite number instead.",
            ));
        }

        if self.src[self.pos..].starts_with("0x") || self.src[self.pos..].starts_with("0X") {
            self.advance_ascii(2);
            let hex_start = self.pos;
            while self.peek_char().is_some_and(|c| c.is_ascii_hexdigit()) {
                self.next_char();
            }
            if self.pos == hex_start {
                return Err(syntax_err(
                    line,
                    "expected hex digits after `0x`",
                    "Provide at least one hexadecimal digit, e.g. `0x1f`.",
                ));
            }
            let hex_str = &self.src[hex_start..self.pos];
            if let Ok(mag) = u64::from_str_radix(hex_str, 16) {
                if sign > 0 && mag <= i64::MAX as u64 {
                    return Ok(JsonNumber::Int(mag as i64));
                }
                if sign < 0 && mag <= (i64::MAX as u64) + 1 {
                    if mag == (i64::MAX as u64) + 1 {
                        return Ok(JsonNumber::Int(i64::MIN));
                    }
                    return Ok(JsonNumber::Int(-(mag as i64)));
                }
                return Ok(JsonNumber::Float((sign as f64) * (mag as f64)));
            }
            return Err(syntax_err(
                line,
                format!("hexadecimal literal `0x{hex_str}` overflows numeric range"),
                "Use a smaller integer literal.",
            ));
        }

        let int_start = self.pos;
        while self.peek_char().is_some_and(|c| c.is_ascii_digit()) {
            self.next_char();
        }
        let has_int = self.pos > int_start;

        let mut has_dot = false;
        let mut has_frac = false;
        if self.peek_char() == Some('.') {
            has_dot = true;
            self.next_char();
            let frac_start = self.pos;
            while self.peek_char().is_some_and(|c| c.is_ascii_digit()) {
                self.next_char();
            }
            has_frac = self.pos > frac_start;
        }

        if !has_int && !has_frac {
            return Err(syntax_err(
                line,
                format!("invalid number starting near `{}`", self.peek_snippet()),
                "Provide a valid JSON/JSON5 numeric literal.",
            ));
        }

        let mut has_exp = false;
        if matches!(self.peek_char(), Some('e' | 'E')) {
            has_exp = true;
            self.next_char();
            if matches!(self.peek_char(), Some('+' | '-')) {
                self.next_char();
            }
            let exp_start = self.pos;
            while self.peek_char().is_some_and(|c| c.is_ascii_digit()) {
                self.next_char();
            }
            if self.pos == exp_start {
                return Err(syntax_err(
                    line,
                    "missing exponent digits in numeric literal",
                    "Provide digits after `e`/`E`, e.g. `1e3`.",
                ));
            }
        }

        // Check that a number is not immediately glued to an identifier (e.g. `12px`).
        if let Some(next) = self.peek_char()
            && is_ident_start(next)
        {
            return Err(syntax_err(
                line,
                format!(
                    "unexpected trailing identifier `{next}` in number `{}`",
                    &self.src[start..self.pos]
                ),
                "Quote non-numeric strings such as `\"12px\"`.",
            ));
        }

        let raw = &self.src[start..self.pos];
        if !has_dot
            && !has_exp
            && let Ok(iv) = raw.parse::<i64>()
        {
            return Ok(JsonNumber::Int(iv));
        }
        let normalized;
        let parse_str = if raw.starts_with("+.") {
            normalized = format!("0{}", &raw[1..]);
            normalized.as_str()
        } else if raw.starts_with("-.") {
            normalized = format!("-0{}", &raw[1..]);
            normalized.as_str()
        } else if raw.starts_with('.') {
            normalized = format!("0{raw}");
            normalized.as_str()
        } else if raw.ends_with('.') {
            normalized = format!("{raw}0");
            normalized.as_str()
        } else {
            raw
        };
        let Ok(fv) = parse_str.parse::<f64>() else {
            return Err(syntax_err(
                line,
                format!("invalid numeric literal `{raw}`"),
                "Provide a finite number.",
            ));
        };
        if !fv.is_finite() {
            return Err(syntax_err(
                line,
                format!("numeric literal `{raw}` overflows finite range"),
                "Use a smaller finite number.",
            ));
        }
        Ok(JsonNumber::Float(fv))
    }
}

fn is_json5_whitespace(ch: char) -> bool {
    matches!(
        ch,
        ' ' | '\t' | '\n' | '\r' | '\x0B' | '\x0C' | '\u{00A0}' | '\u{FEFF}'
    ) || (ch > '\x7F' && ch.is_whitespace())
}

fn is_ident_start(ch: char) -> bool {
    ch.is_ascii_alphabetic() || ch == '_' || ch == '$' || (!ch.is_ascii() && ch.is_alphabetic())
}

fn is_ident_continue(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_' || ch == '$' || (!ch.is_ascii() && ch.is_alphanumeric())
}
