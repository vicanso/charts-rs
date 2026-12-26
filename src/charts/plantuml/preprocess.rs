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

//! PlantUML preprocessing: comment stripping, security/preprocessor checks,
//! `@start*` / `@end*` block framing, allowlisted `skinparam` extraction with
//! structured warnings for non-allowlisted keys, rejection of out-of-subset
//! diagram types, and deterministic `@startuml` diagram classification.

use super::super::color::{Color, parse_css_color};
use super::super::diagram_lang::{DiagramIssue, DiagramSeverity};
use super::super::error::{Error, Result};
use super::super::layout::LayoutDirection;

/// Supported PlantUML diagram kinds after preprocessing and classification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PlantUmlKind {
    Sequence,
    Class,
    Activity,
    State,
    Component,
    Mindmap,
    Wbs,
    Gantt,
    #[cfg(feature = "c4")]
    C4,
}

/// A non-empty preprocessed PlantUML source line with 1-based line number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SourceLine {
    pub(crate) line_no: usize,
    pub(crate) indent: usize,
    pub(crate) text: String,
}

/// Allowlisted `skinparam` options honored by the PlantUML renderer.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SkinParamConfig {
    pub(crate) background_color: Option<Color>,
    pub(crate) handwritten: Option<bool>,
    pub(crate) monochrome: Option<bool>,
    pub(crate) default_font_name: Option<String>,
    pub(crate) default_font_size: Option<f32>,
    pub(crate) title_font_size: Option<f32>,
    pub(crate) direction: Option<LayoutDirection>,
}

/// Preprocessed PlantUML document ready for per-diagram parsing.
#[derive(Clone, Debug)]
pub(crate) struct Preprocessed {
    pub(crate) kind: PlantUmlKind,
    pub(crate) title: Option<String>,
    pub(crate) hide_footbox: bool,
    pub(crate) skinparam: SkinParamConfig,
    pub(crate) warnings: Vec<DiagramIssue>,
    pub(crate) lines: Vec<SourceLine>,
}

pub(crate) fn diagram_err(
    line: Option<usize>,
    code: &'static str,
    message: impl Into<String>,
    suggestion: Option<&str>,
) -> Error {
    Error::Diagram {
        language: "plantuml",
        line,
        code,
        message: message.into(),
        suggestion: suggestion.map(str::to_string),
    }
}

pub(crate) fn tagged_err(
    line: Option<usize>,
    code: super::super::error_codes::ErrorCode,
    feature: super::super::error_codes::FeatureTag,
    message: impl Into<String>,
    suggestion: Option<&str>,
) -> Error {
    let mut d =
        super::super::diag::Diag::diagram("plantuml", code, line, message).with_feature(feature);
    if let Some(s) = suggestion {
        d = d.with_suggestion(s);
    }
    d.into_tagged_error()
}

pub(crate) fn syntax_err(
    line: usize,
    message: impl Into<String>,
    suggestion: impl Into<String>,
) -> Error {
    Error::Diagram {
        language: "plantuml",
        line: Some(line),
        code: "syntax_error",
        message: message.into(),
        suggestion: Some(suggestion.into()),
    }
}

pub(crate) fn unsupported_err(
    line: usize,
    feature: super::super::error_codes::FeatureTag,
    message: impl Into<String>,
    suggestion: impl Into<String>,
) -> Error {
    let msg: String = message.into();
    let sug: String = suggestion.into();
    super::super::diag::Diag::diagram(
        "plantuml",
        super::super::error_codes::ErrorCode::UnsupportedSyntax,
        Some(line),
        msg,
    )
    .with_feature(feature)
    .with_suggestion(sug)
    .into_tagged_error()
}

/// Parses a PlantUML color specification (`#RGB`, `#RRGGBB`, `#Name`, `Name`,
/// `rgb(...)`, gradients like `#LightBlue/White`, or `transparent`).
pub(crate) fn parse_puml_color(raw: &str) -> Option<Color> {
    let mut s = raw.trim().trim_end_matches(';').trim();
    if s.is_empty() {
        return None;
    }
    // Strip gradient secondary color (`#LightBlue/White`, `#Red|Pink`).
    if let Some(sep) = s.find(['/', '|'])
        && sep > 0
    {
        s = s[..sep].trim();
    }
    if let Some(c) = parse_css_color(s) {
        return Some(c);
    }
    // PlantUML allows `#NamedColor` (e.g. `#LightBlue`, `#AliceBlue`, `#PaleGreen`).
    if let Some(rest) = s.strip_prefix('#') {
        if let Some(c) = parse_css_color(rest) {
            return Some(c);
        }
        // PlantUML also allows `#AARRGGBB` (8 hex digits).
        if rest.len() == 8 && rest.bytes().all(|b| b.is_ascii_hexdigit()) {
            let a = u8::from_str_radix(&rest[0..2], 16).ok()?;
            let r = u8::from_str_radix(&rest[2..4], 16).ok()?;
            let g = u8::from_str_radix(&rest[4..6], 16).ok()?;
            let b = u8::from_str_radix(&rest[6..8], 16).ok()?;
            return Some(Color::from((r, g, b, a)));
        }
    }
    None
}

/// Strips matching surrounding double or single quotes and unescapes `\"`.
pub(crate) fn unquote(raw: &str) -> String {
    let t = raw.trim();
    if t.len() >= 2
        && ((t.starts_with('"') && t.ends_with('"')) || (t.starts_with('\'') && t.ends_with('\'')))
    {
        t[1..t.len() - 1].replace("\\\"", "\"")
    } else {
        t.to_string()
    }
}

/// Normalizes PlantUML newline/alignment escapes (`\l`, `\r`) to `\n` for
/// multiline label formatting.
pub(crate) fn normalize_puml_label(raw: &str) -> String {
    let s = unquote(raw);
    let mut out = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\\' && i + 1 < chars.len() {
            match chars[i + 1] {
                'n' | 'l' | 'r' => {
                    out.push('\n');
                    i += 2;
                    continue;
                }
                _ => {}
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Splits an `as` keyword outside quotes, `[...]`, `(...)`, and `<<...>>`.
pub(crate) fn split_as_alias(input: &str) -> Option<(&str, &str)> {
    let mut in_quotes = false;
    let mut escaped = false;
    let mut bracket = 0i32;
    let mut paren = 0i32;
    let mut angle = 0i32;

    for (i, ch) in input.char_indices() {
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
            '<' if input[i..].starts_with("<<") => angle += 1,
            '>' if input[i..].starts_with(">>") => angle = (angle - 1).max(0),
            _ if bracket == 0
                && paren == 0
                && angle == 0
                && i > 0
                && input[..i].ends_with(char::is_whitespace)
                && input[i..]
                    .get(..2)
                    .is_some_and(|kw| kw.eq_ignore_ascii_case("as"))
                && input[i + 2..].starts_with(char::is_whitespace) =>
            {
                return Some((input[..i].trim(), input[i + 2..].trim()));
            }
            _ => {}
        }
    }
    None
}

/// Extracts `<<stereotype>>` outside quotes, returning `(remaining_text, stereotype)`.
pub(crate) fn extract_stereotype(raw: &str) -> (String, Option<String>) {
    let mut in_quotes = false;
    let mut escaped = false;
    let mut start_pos = None;
    for (i, ch) in raw.char_indices() {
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
        } else if start_pos.is_none() && raw[i..].starts_with("<<") {
            start_pos = Some(i);
        } else if let Some(s) = start_pos
            && i >= s + 2
            && raw[i..].starts_with(">>")
        {
            let stereo = raw[s + 2..i].trim().to_string();
            let before = raw[..s].trim_end();
            let after = raw[i + 2..].trim_start();
            let joined = match (before.is_empty(), after.is_empty()) {
                (true, true) => String::new(),
                (false, true) => before.to_string(),
                (true, false) => after.to_string(),
                (false, false) => format!("{before} {after}"),
            };
            return (joined, (!stereo.is_empty()).then_some(stereo));
        }
    }
    (raw.trim().to_string(), None)
}

/// Extracts a trailing `#Color` token outside quotes if valid.
pub(crate) fn strip_trailing_color(raw: &str) -> (&str, Option<Color>) {
    let trimmed = raw.trim();
    let mut in_quotes = false;
    let mut escaped = false;
    let mut last_hash_ws: Option<usize> = None;
    for (i, ch) in trimmed.char_indices() {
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
        } else if ch == '#' && (i == 0 || trimmed[..i].ends_with(char::is_whitespace)) {
            last_hash_ws = Some(i);
        }
    }
    if let Some(pos) = last_hash_ws {
        let color_tok = trimmed[pos..].trim();
        if !color_tok.contains(char::is_whitespace)
            && let Some(c) = parse_puml_color(color_tok)
        {
            return (trimmed[..pos].trim(), Some(c));
        }
    }
    (trimmed, None)
}

/// Strips inline `<<...>>` and trailing `#color` from a declaration tail.
pub(crate) fn extract_stereo_and_color(raw: &str) -> (String, Option<String>, Option<Color>) {
    let (no_color_str, c1) = strip_trailing_color(raw);
    let (no_stereo, stereo) = extract_stereotype(no_color_str);
    if c1.is_some() {
        (no_stereo, stereo, c1)
    } else {
        let (rest, c2) = strip_trailing_color(&no_stereo);
        (rest.to_string(), stereo, c2)
    }
}

/// Checks if `trimmed` starts with ASCII `kw` (case-insensitive) followed by end-of-line or whitespace.
pub(crate) fn strip_kw_ci<'a>(trimmed: &'a str, kw: &str) -> Option<&'a str> {
    let prefix = trimmed.get(..kw.len())?;
    if !prefix.eq_ignore_ascii_case(kw) {
        return None;
    }
    let rest = &trimmed[kw.len()..];
    if rest.is_empty() || rest.starts_with(char::is_whitespace) {
        Some(rest.trim_start())
    } else {
        None
    }
}

fn leading_indent(s: &str) -> usize {
    let mut n = 0;
    for b in s.bytes() {
        match b {
            b' ' => n += 1,
            b'\t' => n += 4,
            _ => break,
        }
    }
    n
}

/// Strips `/' ... '/` block comments (respecting quotes) and leading `'` single-line comments.
fn strip_comments(source: &str) -> Vec<SourceLine> {
    let normalized = source.replace("\r\n", "\n").replace('\r', "\n");
    let mut out = Vec::new();
    let mut in_block_comment = false;

    for (idx, raw_line) in normalized.split('\n').enumerate() {
        let line_no = idx + 1;
        let line = if idx == 0 {
            raw_line.trim_start_matches('\u{feff}')
        } else {
            raw_line
        };
        let indent = leading_indent(line);

        let mut cleaned = String::with_capacity(line.len());
        let mut rest = line;
        let mut in_quotes = false;
        let mut escaped = false;

        while !rest.is_empty() {
            if in_block_comment {
                if let Some(end_pos) = rest.find("'/") {
                    in_block_comment = false;
                    rest = &rest[end_pos + 2..];
                    if !cleaned.is_empty() && !rest.is_empty() && !cleaned.ends_with(' ') {
                        cleaned.push(' ');
                    }
                } else {
                    rest = "";
                }
                continue;
            }

            let mut found_comment = None;
            for (i, ch) in rest.char_indices() {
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
                } else if ch == '/' && rest[i..].starts_with("/'") {
                    found_comment = Some(i);
                    break;
                }
            }

            if let Some(pos) = found_comment {
                cleaned.push_str(&rest[..pos]);
                in_block_comment = true;
                rest = &rest[pos + 2..];
            } else {
                cleaned.push_str(rest);
                rest = "";
            }
        }

        let trimmed = cleaned.trim();
        if trimmed.is_empty() || trimmed.starts_with('\'') {
            continue;
        }
        out.push(SourceLine {
            line_no,
            indent,
            text: trimmed.to_string(),
        });
    }

    out
}

fn is_c4_stdlib_include(arg: &str) -> bool {
    let trimmed = arg.trim();
    let Some(after_lt) = trimmed.strip_prefix('<') else {
        return false;
    };
    let Some(gt_pos) = after_lt.find('>') else {
        return false;
    };
    let trailing = after_lt[gt_pos + 1..].trim();
    if !trailing.is_empty() && !trailing.starts_with('\'') {
        return false;
    }
    let inner = after_lt[..gt_pos].trim();
    if inner.contains("..") || inner.contains(':') || inner.contains('\\') {
        return false;
    }
    let lower = inner.to_ascii_lowercase();
    lower.starts_with("c4/") || lower == "c4"
}

fn check_preprocessor_directive(trimmed: &str, line_no: usize) -> Result<()> {
    if !trimmed.starts_with('!') {
        return Ok(());
    }
    let after_bang = &trimmed[1..];
    if after_bang.is_empty()
        || (!after_bang.starts_with(char::is_alphabetic) && !after_bang.starts_with('_'))
    {
        return Ok(());
    }
    let end = trimmed[1..]
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .map_or(trimmed.len(), |i| i + 1);
    let directive = &trimmed[..end];
    let lower = directive.to_ascii_lowercase();
    let rest = trimmed[end..].trim();

    if matches!(
        lower.as_str(),
        "!include" | "!include_once" | "!include_many" | "!includesub"
    ) {
        if is_c4_stdlib_include(rest) {
            #[cfg(feature = "c4")]
            return Ok(());
            #[cfg(not(feature = "c4"))]
            return Err(tagged_err(
                Some(line_no),
                super::super::error_codes::ErrorCode::FeatureDisabled,
                super::super::error_codes::FeatureTag::ChartFeatureDisabled,
                "PlantUML C4 stdlib requires the c4 engine integration",
                Some("Enable the `c4` feature or use DiagramLanguage::C4"),
            ));
        }
        return Err(tagged_err(
            Some(line_no),
            super::super::error_codes::ErrorCode::UnsafeInclude,
            super::super::error_codes::FeatureTag::PlantUmlUnsafeInclude,
            format!("PlantUML `{directive}` target `{rest}` is not allowed"),
            Some(
                "remove local file or URL `!include` directives and inline elements directly; only built-in `<C4/...>` stdlib references are recognized",
            ),
        ));
    }

    let suggestion = if lower == "!theme" {
        "pass the theme name to `PlantUmlChart::new_with_theme` or `DiagramRenderOptions::theme` instead"
    } else {
        "general preprocessor directives (`!define`, `!procedure`, `!function`, `!if`, `!foreach`) are not supported; pass pre-expanded PlantUML"
    };
    Err(tagged_err(
        Some(line_no),
        super::super::error_codes::ErrorCode::UnsupportedPreprocessor,
        super::super::error_codes::FeatureTag::PlantUmlPreprocessorDefine,
        format!("PlantUML preprocessor directive `{directive}` is not supported"),
        Some(suggestion),
    ))
}

fn skinparam_warning(line_no: usize, key: &str) -> DiagramIssue {
    DiagramIssue {
        severity: DiagramSeverity::Warning,
        code: "ignored_skinparam",
        line: Some(line_no),
        message: format!("non-allowlisted skinparam `{key}` was ignored"),
        suggestion: Some(
            "supported skinparam keys: backgroundColor, handwritten, monochrome, defaultFontName, defaultFontSize, titleFontSize"
                .to_string(),
        ),
        feature: Some("plantuml.ignored_skinparam"),
    }
}

fn parse_bool_flag(val: &str) -> Option<bool> {
    match val
        .trim()
        .trim_end_matches(';')
        .to_ascii_lowercase()
        .as_str()
    {
        "true" | "1" | "yes" | "on" => Some(true),
        "false" | "0" | "no" | "off" => Some(false),
        _ => None,
    }
}

fn apply_allowlisted_skinparam(
    key: &str,
    val: &str,
    line_no: usize,
    cfg: &mut SkinParamConfig,
    warnings: &mut Vec<DiagramIssue>,
) -> bool {
    let lower_key = key.to_ascii_lowercase();
    let v = val.trim().trim_end_matches(';').trim();
    match lower_key.as_str() {
        "backgroundcolor" => {
            if let Some(c) = parse_puml_color(v) {
                cfg.background_color = Some(c);
            } else {
                warnings.push(DiagramIssue {
                    severity: DiagramSeverity::Warning,
                    code: "ignored_skinparam",
                    line: Some(line_no),
                    message: format!("invalid skinparam `backgroundColor` value `{v}` was ignored"),
                    suggestion: Some(
                        "use a valid CSS/hex color such as `#FFFFFF` or `transparent`".to_string(),
                    ),
                    feature: Some("plantuml.ignored_skinparam"),
                });
            }
            true
        }
        "handwritten" => {
            if let Some(b) = parse_bool_flag(v) {
                cfg.handwritten = Some(b);
            } else {
                warnings.push(skinparam_warning(line_no, key));
            }
            true
        }
        "monochrome" => {
            if let Some(b) = parse_bool_flag(v) {
                cfg.monochrome = Some(b);
            } else {
                warnings.push(skinparam_warning(line_no, key));
            }
            true
        }
        "defaultfontname" => {
            let name = unquote(v);
            if !name.is_empty() {
                cfg.default_font_name = Some(name);
            }
            true
        }
        "defaultfontsize" => {
            let num = v.trim_end_matches("px").trim_end_matches("pt").trim();
            if let Ok(fs) = num.parse::<f32>()
                && fs.is_finite()
                && fs > 0.0
            {
                cfg.default_font_size = Some(fs.clamp(6.0, 72.0));
            } else {
                warnings.push(skinparam_warning(line_no, key));
            }
            true
        }
        "titlefontsize" => {
            let num = v.trim_end_matches("px").trim_end_matches("pt").trim();
            if let Ok(fs) = num.parse::<f32>()
                && fs.is_finite()
                && fs > 0.0
            {
                cfg.title_font_size = Some(fs.clamp(8.0, 72.0));
            } else {
                warnings.push(skinparam_warning(line_no, key));
            }
            true
        }
        _ => false,
    }
}

fn check_direction_directive(trimmed: &str) -> Option<LayoutDirection> {
    let normalized = trimmed
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    match normalized.as_str() {
        "left to right direction" => Some(LayoutDirection::LeftRight),
        "top to bottom direction" => Some(LayoutDirection::TopBottom),
        _ => None,
    }
}

fn contains_outside_quotes(line: &str, needle: &str) -> bool {
    let mut in_quotes = false;
    let mut escaped = false;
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
        if ch == '"' {
            in_quotes = true;
        } else if line[i..].starts_with(needle) {
            return true;
        }
    }
    false
}

fn is_note_block_start(trimmed: &str) -> bool {
    let Some(rest) = strip_kw_ci(trimmed, "note")
        .or_else(|| strip_kw_ci(trimmed, "hnote"))
        .or_else(|| strip_kw_ci(trimmed, "rnote"))
    else {
        return false;
    };
    // Single-line `note ... : body` or `note "..." as N` has no `end note` block.
    if contains_outside_quotes(rest, ":") {
        return false;
    }
    if rest.starts_with('"') && split_as_alias(rest).is_some() {
        return false;
    }
    true
}

fn is_note_block_end(trimmed: &str) -> bool {
    let norm = trimmed
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    matches!(
        norm.as_str(),
        "end note" | "endnote" | "end hnote" | "end rnote"
    )
}

fn is_title_block_end(trimmed: &str) -> bool {
    let norm = trimmed
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    matches!(norm.as_str(), "end title" | "endtitle")
}

fn is_sync_bar_line(trimmed: &str) -> bool {
    trimmed.len() > 6
        && trimmed.starts_with("===")
        && trimmed.ends_with("===")
        && trimmed[3..trimmed.len() - 3].chars().all(|c| c != '=')
}

fn is_legacy_if_then(trimmed: &str) -> bool {
    if let Some(after_if) = strip_kw_ci(trimmed, "if") {
        let lower = after_if.to_ascii_lowercase();
        if after_if.starts_with('"') && lower.ends_with(" then") {
            return true;
        }
    }
    false
}

fn is_activity_action_line(trimmed: &str) -> bool {
    if !trimmed.starts_with(':') {
        return false;
    }
    // UseCase actor shorthand `:Actor Name:` (no trailing `;` / SDL delimiter,
    // closes with `:` either at end of token or before arrow / `as`).
    if let Some(second_colon) = trimmed[1..].find(':') {
        let after = trimmed[1 + second_colon + 1..].trim_start();
        if after.is_empty()
            || after.starts_with("-->")
            || after.starts_with("->")
            || after.starts_with("..")
            || after.starts_with("--")
            || after
                .get(..2)
                .is_some_and(|kw| kw.eq_ignore_ascii_case("as"))
        {
            return false;
        }
    }
    true
}

fn action_ends(trimmed: &str) -> bool {
    let t = trimmed.trim_end();
    t.ends_with(';')
        || t.ends_with('|')
        || t.ends_with('<')
        || t.ends_with('>')
        || t.ends_with('/')
        || t.ends_with(']')
        || t.ends_with('}')
}

fn strip_message_text_tail(line: &str) -> &str {
    let mut in_quotes = false;
    let mut escaped = false;
    let mut in_actor_colon = false;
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
        if ch == '"' {
            in_quotes = true;
        } else if ch == ':' && !line[i..].starts_with("::") {
            if in_actor_colon {
                in_actor_colon = false;
                continue;
            }
            if (i == 0 || line[..i].ends_with(char::is_whitespace))
                && line[i + 1..].contains(':')
                && !line[i + 1..].contains("->")
            {
                in_actor_colon = true;
                continue;
            }
            return &line[..i];
        }
    }
    line
}

fn has_usecase_parens(line: &str) -> bool {
    let line = strip_message_text_tail(line);
    let mut in_quotes = false;
    let mut escaped = false;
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
        if ch == '"' {
            in_quotes = true;
            continue;
        }
        if ch == '(' {
            // `()` lollipop interface is also component/usecase syntax.
            let prev_is_ident = i > 0
                && line[..i]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
            if !prev_is_ident && line[i + 1..].contains(')') {
                return true;
            }
        }
    }
    false
}

fn has_component_brackets(line: &str) -> bool {
    let line = strip_message_text_tail(line);
    let mut in_quotes = false;
    let mut escaped = false;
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
        if ch == '"' {
            in_quotes = true;
            continue;
        }
        if ch == '[' {
            let tail = &line[i..];
            if !tail.starts_with("[*]")
                && !tail.starts_with("[#")
                && !tail.starts_with("[-")
                && !tail.starts_with("[dashed")
                && !tail.starts_with("[dotted")
                && !tail.starts_with("[bold")
                && !tail.starts_with("[hidden")
                && !tail.starts_with("[norank")
                && !tail.starts_with("[->")
                && tail.contains(']')
            {
                // Make sure it's not inside `-[#red]->` arrow or sequence `[->`.
                let prev_dash = i > 0 && matches!(line[..i].chars().next_back(), Some('-' | '.'));
                if !prev_dash {
                    return true;
                }
            }
        }
    }
    false
}

fn has_usecase_colon_actor(line: &str) -> bool {
    let mut in_quotes = false;
    let mut escaped = false;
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
        if ch == '"' {
            in_quotes = true;
            continue;
        }
        if ch == ':' && !line[i..].starts_with("::") {
            // Check `:Name:` pattern before message `:` separator.
            if let Some(end_rel) = line[i + 1..].find(':') {
                let inner = &line[i + 1..i + 1 + end_rel];
                if !inner.is_empty() && !inner.contains("->") && !inner.contains(';') {
                    let prev_ok = i == 0 || line[..i].ends_with(char::is_whitespace);
                    let after = &line[i + 1 + end_rel + 1..];
                    let next_ok = after.is_empty()
                        || after.starts_with(char::is_whitespace)
                        || after.starts_with("-->")
                        || after.starts_with("->")
                        || after.starts_with("..")
                        || after.starts_with("--");
                    if prev_ok && next_ok {
                        return true;
                    }
                }
            }
            // Any other `:` outside quotes is message/label separator; stop scanning for `:Actor:`.
            return false;
        }
    }
    false
}

fn check_rejected_startuml_constructs(lines: &[SourceLine]) -> Result<()> {
    let mut in_note = false;
    let mut in_action = false;

    for sl in lines {
        let t = sl.text.trim();
        if in_note {
            if is_note_block_end(t) {
                in_note = false;
            }
            continue;
        }
        if in_action {
            if action_ends(t) {
                in_action = false;
            }
            continue;
        }
        if is_note_block_start(t) {
            in_note = true;
            continue;
        }
        if is_activity_action_line(t) {
            if !action_ends(t) {
                in_action = true;
            }
            continue;
        }

        // Reject legacy activity syntax.
        if contains_outside_quotes(t, "(*)")
            || contains_outside_quotes(t, "(*top)")
            || contains_outside_quotes(t, "(*bottom)")
            || is_sync_bar_line(t)
            || is_legacy_if_then(t)
            || t.starts_with("-->[")
        {
            return Err(tagged_err(
                Some(sl.line_no),
                super::super::error_codes::ErrorCode::LegacyActivityUnsupported,
                super::super::error_codes::FeatureTag::PlantUmlLegacyActivity,
                "legacy PlantUML activity syntax (`(*) --> ...`) is not supported",
                Some(
                    "use modern PlantUML activity syntax with `start`, `:action;`, `if (...) then (...) ... else ... endif`, and `stop`",
                ),
            ));
        }

        // Reject timing diagrams.
        for kw in ["robust", "concise", "clock", "binary", "analog"] {
            if strip_kw_ci(t, kw).is_some_and(|r| !r.is_empty()) {
                return Err(unsupported_err(
                    sl.line_no,
                    super::super::error_codes::FeatureTag::PlantUmlTiming,
                    format!(
                        "PlantUML timing diagram keyword `{kw}` is outside the supported subset"
                    ),
                    "use `DiagramLanguage::WaveDrom` (`wavedrom`) for timing waveforms",
                ));
            }
        }

        // Reject salt, nwdiag, archimate, ditaa, regex, ebnf blocks/keywords.
        if t.eq_ignore_ascii_case("salt")
            || strip_kw_ci(t, "salt").is_some_and(|r| r.starts_with('{'))
        {
            return Err(unsupported_err(
                sl.line_no,
                super::super::error_codes::FeatureTag::PlantUmlSalt,
                "PlantUML `salt` wireframes are outside the supported subset",
                "use component or activity diagrams instead of `salt`",
            ));
        }
        if t.eq_ignore_ascii_case("nwdiag")
            || strip_kw_ci(t, "nwdiag").is_some_and(|r| r.starts_with('{'))
        {
            return Err(unsupported_err(
                sl.line_no,
                super::super::error_codes::FeatureTag::PlantUmlNwdiag,
                "PlantUML `nwdiag` network diagrams are outside the supported subset",
                "use component/deployment syntax (`node`, `cloud`, `component`, `-->`) instead",
            ));
        }
        if strip_kw_ci(t, "archimate").is_some_and(|r| !r.is_empty()) {
            return Err(unsupported_err(
                sl.line_no,
                super::super::error_codes::FeatureTag::PlantUmlArchimate,
                "PlantUML `archimate` diagrams are outside the supported subset",
                "use component/deployment syntax (`node`, `component`, `package`) instead",
            ));
        }
        if t.eq_ignore_ascii_case("ditaa")
            || strip_kw_ci(t, "ditaa").is_some_and(|r| r.starts_with('{'))
        {
            return Err(unsupported_err(
                sl.line_no,
                super::super::error_codes::FeatureTag::PlantUmlDitaaDot,
                "PlantUML `ditaa` ASCII diagrams are outside the supported subset",
                "use `DiagramLanguage::Svgbob` (`svgbob`) for ASCII art diagrams",
            ));
        }
        if t.eq_ignore_ascii_case("ebnf")
            || t.eq_ignore_ascii_case("regex")
            || strip_kw_ci(t, "ebnf").is_some_and(|r| r.starts_with('{'))
            || strip_kw_ci(t, "regex").is_some_and(|r| r.starts_with('{'))
        {
            return Err(unsupported_err(
                sl.line_no,
                super::super::error_codes::FeatureTag::PlantUmlEbnfRegex,
                "PlantUML `regex`/`ebnf` diagrams are outside the supported subset",
                "use flowchart or state syntax to represent grammar state machines",
            ));
        }
        if t.eq_ignore_ascii_case("<style>") || t.to_ascii_lowercase().starts_with("<style>") {
            return Err(unsupported_err(
                sl.line_no,
                super::super::error_codes::FeatureTag::PlantUmlUnsupportedSyntax,
                "PlantUML `<style>` CSS blocks are outside the supported subset",
                "use allowlisted `skinparam` keys (`backgroundColor`, `handwritten`, `monochrome`, `defaultFontName`, `defaultFontSize`, `titleFontSize`) or `DiagramRenderOptions`",
            ));
        }
    }

    Ok(())
}

fn classify_startuml(lines: &[SourceLine]) -> PlantUmlKind {
    let mut in_note = false;
    let mut in_action = false;

    let mut has_activity = false;
    let mut has_state = false;
    let mut has_class_strong = false;
    let mut has_interface_block = false;
    let mut has_component_strong = false;
    let mut has_sequence_strong = false;
    let mut has_directional_arrow = false;

    for sl in lines {
        let t = sl.text.trim();
        if in_note {
            if is_note_block_end(t) {
                in_note = false;
            }
            continue;
        }
        if in_action {
            if action_ends(t) {
                in_action = false;
            }
            continue;
        }
        if is_note_block_start(t) {
            in_note = true;
            continue;
        }

        // 1. Modern Activity signals.
        if is_activity_action_line(t) {
            has_activity = true;
            if !action_ends(t) {
                in_action = true;
            }
            continue;
        }
        let lower = t.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "start"
                | "stop"
                | "kill"
                | "detach"
                | "endif"
                | "endwhile"
                | "fork"
                | "fork again"
                | "end fork"
                | "end merge"
                | "split"
                | "split again"
                | "end split"
                | "repeat"
        ) || (t.starts_with('|') && t.len() >= 3 && t[1..].contains('|'))
            || (strip_kw_ci(t, "if").is_some() && lower.contains("then"))
            || strip_kw_ci(t, "elseif").is_some()
            || strip_kw_ci(t, "while").is_some()
            || strip_kw_ci(t, "endwhile").is_some()
            || strip_kw_ci(t, "repeat").is_some()
            || strip_kw_ci(t, "partition").is_some()
        {
            has_activity = true;
        }

        // 2. State signals.
        if contains_outside_quotes(t, "[*]")
            || strip_kw_ci(t, "state").is_some()
            || t == "--"
            || t == "||"
        {
            has_state = true;
        }

        // 3. Class / Object strong signals.
        for kw in [
            "class",
            "abstract",
            "enum",
            "struct",
            "annotation",
            "object",
            "namespace",
            "protocol",
            "exception",
            "metaclass",
            "stereotype",
        ] {
            if strip_kw_ci(t, kw).is_some() {
                has_class_strong = true;
            }
        }
        if strip_kw_ci(t, "interface").is_some() && t.ends_with('{') {
            has_interface_block = true;
        }
        for op in [
            "<|--", "--|>", "<|..", "..|>", "*--", "--*", "o--", "--o", "<|-", "-|>", "<|.", ".|>",
        ] {
            if contains_outside_quotes(t, op) {
                has_class_strong = true;
            }
        }

        // 4. Component / Deployment / UseCase strong signals.
        for kw in [
            "component",
            "usecase",
            "usecase/",
            "node",
            "cloud",
            "folder",
            "frame",
            "artifact",
            "storage",
            "card",
            "rectangle",
            "agent",
            "hexagon",
            "stack",
            "file",
            "person",
        ] {
            if strip_kw_ci(t, kw).is_some() {
                has_component_strong = true;
            }
        }
        if has_component_brackets(t) || has_usecase_parens(t) || has_usecase_colon_actor(t) {
            has_component_strong = true;
        }
        if t.starts_with("()") && (t.len() == 2 || t[2..].starts_with(char::is_whitespace)) {
            has_component_strong = true;
        }

        // 5. Sequence strong signals.
        for kw in [
            "participant",
            "autonumber",
            "activate",
            "deactivate",
            "destroy",
            "box",
            "end box",
            "endbox",
            "alt",
            "opt",
            "loop",
            "par",
            "break",
            "critical",
            "return",
            "ref",
        ] {
            if strip_kw_ci(t, kw).is_some() {
                has_sequence_strong = true;
            }
        }
        if (t.starts_with("==") && t.ends_with("==") && t.len() > 4)
            || t.starts_with("...")
            || contains_outside_quotes(t, "->>")
            || contains_outside_quotes(t, "-->>")
            || contains_outside_quotes(t, "->x")
            || contains_outside_quotes(t, "-->x")
        {
            has_sequence_strong = true;
        }

        // Directional arrows (`-up->`, `-down->`, `-left->`, `-right->`) indicate
        // graph-based diagrams (component/class/state), not sequence.
        for d in [
            "-up-", "-down-", "-left-", "-right-", "-u-", "-d-", "-l-", "-r-", ".up.", ".down.",
            ".left.", ".right.",
        ] {
            if contains_outside_quotes(t, d) {
                has_directional_arrow = true;
            }
        }
    }

    if has_activity {
        PlantUmlKind::Activity
    } else if has_state {
        PlantUmlKind::State
    } else if has_class_strong || (has_interface_block && !has_component_strong) {
        PlantUmlKind::Class
    } else if has_sequence_strong {
        PlantUmlKind::Sequence
    } else if has_component_strong || has_directional_arrow {
        PlantUmlKind::Component
    } else {
        PlantUmlKind::Sequence
    }
}

/// Preprocesses raw PlantUML source text, enforcing security boundaries,
/// explicit `@start*` / `@end*` framing, rejection of unsupported diagram types,
/// allowlisted `skinparam` handling with warnings, and `@startuml` classification.
pub(crate) fn preprocess(source: &str) -> Result<Preprocessed> {
    let raw_lines = strip_comments(source);
    if raw_lines.is_empty() {
        return Err(syntax_err(
            1,
            "PlantUML source is empty",
            "wrap diagram statements in `@startuml` ... `@enduml`",
        ));
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum BlockState {
        BeforeStart,
        Inside {
            base_kind: Option<PlantUmlKind>,
            start_line: usize,
            expected_end: &'static str,
        },
        AfterEnd,
    }

    let mut state = BlockState::BeforeStart;
    let mut captured_base_kind: Option<PlantUmlKind> = None;
    let mut captured_start_line: usize = 1;
    #[cfg(feature = "c4")]
    let mut saw_c4_include = false;
    let mut body_lines: Vec<SourceLine> = Vec::new();
    let mut warnings: Vec<DiagramIssue> = Vec::new();
    let mut skinparam = SkinParamConfig::default();
    let mut title: Option<String> = None;
    let mut hide_footbox = false;

    let mut in_title_block: Option<usize> = None;
    let mut title_buf: Vec<String> = Vec::new();
    let mut skinparam_brace_depth: usize = 0;
    let mut skinparam_open_line: usize = 0;
    let mut pending_skinparam_brace = false;
    let mut in_note_block = false;
    let mut in_action_block = false;
    let mut brace_depth: usize = 0;

    let update_brace_depth = |line: &str, depth: &mut usize| {
        let mut in_q = false;
        let mut esc = false;
        for ch in line.chars() {
            if in_q {
                if esc {
                    esc = false;
                } else if ch == '\\' {
                    esc = true;
                } else if ch == '"' {
                    in_q = false;
                }
                continue;
            }
            match ch {
                '"' => in_q = true,
                '{' => *depth += 1,
                '}' => *depth = depth.saturating_sub(1),
                _ => {}
            }
        }
    };

    for sl in raw_lines {
        let t = sl.text.trim();
        let lower = t.to_ascii_lowercase();

        // Check `@start*` / `@end*` tokens first outside multiline note/title/action.
        let is_start_tag = lower.starts_with("@start");
        let is_end_tag = lower.starts_with("@end");

        if is_start_tag {
            let tag = lower.split_whitespace().next().unwrap_or("");
            match state {
                BlockState::AfterEnd | BlockState::Inside { .. } => {
                    return Err(unsupported_err(
                        sl.line_no,
                        super::super::error_codes::FeatureTag::PlantUmlUnsupportedSyntax,
                        "multiple `@start*` blocks in one PlantUML document are not supported",
                        "split each diagram into a separate `@startuml` ... `@enduml` input",
                    ));
                }
                BlockState::BeforeStart => {
                    let (base_kind, expected_end) = match tag {
                        "@startuml" => (None, "@enduml"),
                        "@startmindmap" => (Some(PlantUmlKind::Mindmap), "@endmindmap"),
                        "@startwbs" => (Some(PlantUmlKind::Wbs), "@endwbs"),
                        "@startgantt" => (Some(PlantUmlKind::Gantt), "@endgantt"),
                        "@startsalt" => {
                            return Err(unsupported_err(
                                sl.line_no,
                                super::super::error_codes::FeatureTag::PlantUmlSalt,
                                "PlantUML `@startsalt` UI wireframes are outside the supported subset",
                                "use component or activity diagrams instead of `@startsalt`",
                            ));
                        }
                        "@startditaa" => {
                            return Err(unsupported_err(
                                sl.line_no,
                                super::super::error_codes::FeatureTag::PlantUmlDitaaDot,
                                "PlantUML `@startditaa` ASCII diagrams are outside the supported subset",
                                "use `DiagramLanguage::Svgbob` (`svgbob`) for ASCII art diagrams",
                            ));
                        }
                        "@startjson" | "@startyaml" => {
                            return Err(unsupported_err(
                                sl.line_no,
                                super::super::error_codes::FeatureTag::PlantUmlJsonYaml,
                                format!(
                                    "PlantUML `{tag}` data visualization is outside the supported subset"
                                ),
                                "use `convert_source` (sources feature) or `@startmindmap` instead",
                            ));
                        }
                        "@startregex" | "@startebnf" => {
                            return Err(unsupported_err(
                                sl.line_no,
                                super::super::error_codes::FeatureTag::PlantUmlEbnfRegex,
                                format!(
                                    "PlantUML `{tag}` diagram type is outside the supported subset"
                                ),
                                "supported blocks are `@startuml`, `@startmindmap`, `@startwbs`, and `@startgantt`",
                            ));
                        }
                        "@startnwdiag" => {
                            return Err(unsupported_err(
                                sl.line_no,
                                super::super::error_codes::FeatureTag::PlantUmlNwdiag,
                                format!(
                                    "PlantUML `{tag}` diagram type is outside the supported subset"
                                ),
                                "supported blocks are `@startuml`, `@startmindmap`, `@startwbs`, and `@startgantt`",
                            ));
                        }
                        "@startarchimate" => {
                            return Err(unsupported_err(
                                sl.line_no,
                                super::super::error_codes::FeatureTag::PlantUmlArchimate,
                                format!(
                                    "PlantUML `{tag}` diagram type is outside the supported subset"
                                ),
                                "supported blocks are `@startuml`, `@startmindmap`, `@startwbs`, and `@startgantt`",
                            ));
                        }
                        "@startmath" | "@startlatex" | "@startcreole" | "@startboard"
                        | "@startgit" | "@startchen" => {
                            return Err(unsupported_err(
                                sl.line_no,
                                super::super::error_codes::FeatureTag::PlantUmlUnsupportedSyntax,
                                format!(
                                    "PlantUML `{tag}` diagram type is outside the supported subset"
                                ),
                                "supported blocks are `@startuml`, `@startmindmap`, `@startwbs`, and `@startgantt`",
                            ));
                        }
                        _ => {
                            return Err(unsupported_err(
                                sl.line_no,
                                super::super::error_codes::FeatureTag::PlantUmlUnsupportedSyntax,
                                format!("unknown PlantUML block header `{tag}`"),
                                "start the diagram with `@startuml`, `@startmindmap`, `@startwbs`, or `@startgantt`",
                            ));
                        }
                    };
                    captured_base_kind = base_kind;
                    captured_start_line = sl.line_no;
                    state = BlockState::Inside {
                        base_kind,
                        start_line: sl.line_no,
                        expected_end,
                    };
                    continue;
                }
            }
        }

        if is_end_tag {
            let tag = lower.split_whitespace().next().unwrap_or("");
            match state {
                BlockState::Inside { expected_end, .. } => {
                    if tag != expected_end {
                        return Err(syntax_err(
                            sl.line_no,
                            format!("mismatched closing tag `{tag}` (expected `{expected_end}`)"),
                            format!("replace `{tag}` with `{expected_end}`"),
                        ));
                    }
                    if let Some(open_line) = in_title_block {
                        return Err(syntax_err(
                            open_line,
                            "unclosed `title` block (missing `end title`)",
                            "close the multiline title with `end title`",
                        ));
                    }
                    if skinparam_brace_depth > 0 {
                        return Err(syntax_err(
                            skinparam_open_line,
                            "unclosed `skinparam` block (missing `}`)",
                            "add a matching `}` to close the `skinparam` block",
                        ));
                    }
                    state = BlockState::AfterEnd;
                    continue;
                }
                BlockState::BeforeStart | BlockState::AfterEnd => {
                    return Err(syntax_err(
                        sl.line_no,
                        format!("unexpected `{tag}` without matching `@start*` header"),
                        "start the diagram with `@startuml` before `@enduml`",
                    ));
                }
            }
        }

        // Security & preprocessor checks ALWAYS run outside note/title/action bodies.
        if in_title_block.is_none() && !in_note_block && !in_action_block {
            check_preprocessor_directive(t, sl.line_no)?;
            #[cfg(feature = "c4")]
            if matches!(state, BlockState::Inside { .. }) && is_c4_stdlib_include_line(t) {
                saw_c4_include = true;
                continue;
            }
        }

        match state {
            BlockState::BeforeStart => {
                return Err(syntax_err(
                    sl.line_no,
                    format!("unexpected statement before `@startuml`: `{t}`"),
                    "wrap diagram statements in `@startuml` ... `@enduml`",
                ));
            }
            BlockState::AfterEnd => {
                return Err(syntax_err(
                    sl.line_no,
                    format!("unexpected statement after `@end*`: `{t}`"),
                    "place all diagram statements inside `@startuml` ... `@enduml`",
                ));
            }
            BlockState::Inside { base_kind, .. } => {
                // Inside multiline `title ... end title`.
                if in_title_block.is_some() {
                    if is_title_block_end(t) {
                        in_title_block = None;
                        if !title_buf.is_empty() && title.is_none() {
                            title = Some(title_buf.join("\n"));
                        }
                        title_buf.clear();
                    } else {
                        title_buf.push(normalize_puml_label(t));
                    }
                    continue;
                }

                // Handle brace on the line immediately after `skinparam <scope>`.
                if pending_skinparam_brace {
                    pending_skinparam_brace = false;
                    if t.starts_with('{') {
                        let opens = t.chars().filter(|&c| c == '{').count();
                        let closes = t.chars().filter(|&c| c == '}').count();
                        if opens > closes {
                            skinparam_brace_depth = opens - closes;
                            skinparam_open_line = sl.line_no;
                        }
                        continue;
                    }
                }

                // Inside `skinparam scope { ... }` block.
                if skinparam_brace_depth > 0 {
                    for ch in t.chars() {
                        if ch == '{' {
                            skinparam_brace_depth += 1;
                        } else if ch == '}' {
                            skinparam_brace_depth = skinparam_brace_depth.saturating_sub(1);
                        }
                    }
                    let stripped = t.trim_matches(|c| c == '{' || c == '}' || c == ' ').trim();
                    if !stripped.is_empty() && !stripped.ends_with('{') {
                        let key = stripped.split_whitespace().next().unwrap_or(stripped);
                        warnings.push(skinparam_warning(sl.line_no, key));
                    }
                    continue;
                }

                // Track note & multiline action blocks so `title`/`skinparam` inside
                // a note body aren't misinterpreted.
                if in_note_block {
                    if is_note_block_end(t) {
                        in_note_block = false;
                    }
                    body_lines.push(sl);
                    continue;
                }
                if in_action_block {
                    if action_ends(t) {
                        in_action_block = false;
                    }
                    body_lines.push(sl);
                    continue;
                }
                if is_note_block_start(t) {
                    in_note_block = true;
                    body_lines.push(sl);
                    continue;
                }
                if base_kind.is_none() && is_activity_action_line(t) {
                    if !action_ends(t) {
                        in_action_block = true;
                    }
                    body_lines.push(sl);
                    continue;
                }

                // Standalone `left to right direction` / `top to bottom direction`.
                if let Some(dir) = check_direction_directive(t) {
                    skinparam.direction = Some(dir);
                    continue;
                }

                // `skinparam` (allowlisted or warned + ignored).
                if let Some(rest) = strip_kw_ci(t, "skinparam") {
                    if rest.is_empty() {
                        warnings.push(skinparam_warning(sl.line_no, "skinparam"));
                        continue;
                    }
                    if let Some(dir) = check_direction_directive(rest) {
                        skinparam.direction = Some(dir);
                        continue;
                    }
                    if rest.contains('{') {
                        let opens = rest.chars().filter(|&c| c == '{').count();
                        let closes = rest.chars().filter(|&c| c == '}').count();
                        let scope_key = rest
                            .split(|c: char| c.is_whitespace() || c == '{')
                            .next()
                            .unwrap_or("skinparam");
                        warnings.push(skinparam_warning(sl.line_no, scope_key));
                        if opens > closes {
                            skinparam_brace_depth = opens - closes;
                            skinparam_open_line = sl.line_no;
                        }
                        continue;
                    }
                    let mut parts = rest.splitn(2, char::is_whitespace);
                    let key = parts.next().unwrap_or("");
                    let val = parts.next().unwrap_or("").trim();
                    if val.is_empty() {
                        pending_skinparam_brace = true;
                        warnings.push(skinparam_warning(sl.line_no, key));
                        continue;
                    }
                    if !apply_allowlisted_skinparam(
                        key,
                        val,
                        sl.line_no,
                        &mut skinparam,
                        &mut warnings,
                    ) {
                        warnings.push(skinparam_warning(sl.line_no, key));
                    }
                    continue;
                }

                // `title` (single-line or multiline block) only at top-level (`brace_depth == 0`).
                if brace_depth == 0
                    && let Some(rest) = strip_kw_ci(t, "title")
                        .or_else(|| t.strip_prefix("title:").map(str::trim_start))
                {
                    let r = rest.trim_start_matches(':').trim();
                    if r.is_empty() {
                        in_title_block = Some(sl.line_no);
                        title_buf.clear();
                    } else {
                        title = Some(normalize_puml_label(r));
                    }
                    continue;
                }

                // `hide footbox` (sequence diagram).
                let norm_ws = t.split_whitespace().collect::<Vec<_>>().join(" ");
                if brace_depth == 0 && norm_ws.eq_ignore_ascii_case("hide footbox") {
                    hide_footbox = true;
                    continue;
                }

                update_brace_depth(t, &mut brace_depth);
                body_lines.push(sl);
            }
        }
    }

    match state {
        BlockState::BeforeStart => {
            return Err(syntax_err(
                1,
                "missing `@startuml` / `@startmindmap` / `@startwbs` / `@startgantt` header",
                "wrap diagram statements in `@startuml` ... `@enduml`",
            ));
        }
        BlockState::Inside {
            start_line,
            expected_end,
            ..
        } => {
            return Err(syntax_err(
                start_line,
                format!("unclosed PlantUML block (missing `{expected_end}`)"),
                format!("add `{expected_end}` at the end of the diagram"),
            ));
        }
        BlockState::AfterEnd => {}
    }

    if body_lines.is_empty() {
        return Err(syntax_err(
            captured_start_line,
            "PlantUML diagram has no statements",
            "add diagram statements inside `@startuml` ... `@enduml`",
        ));
    }

    let kind = match captured_base_kind {
        Some(k) => k,
        None => {
            #[cfg(feature = "c4")]
            if saw_c4_include
                || body_lines
                    .iter()
                    .any(|sl| looks_like_plantuml_c4_macro(sl.text.trim()))
            {
                PlantUmlKind::C4
            } else {
                check_rejected_startuml_constructs(&body_lines)?;
                classify_startuml(&body_lines)
            }
            #[cfg(not(feature = "c4"))]
            {
                check_rejected_startuml_constructs(&body_lines)?;
                classify_startuml(&body_lines)
            }
        }
    };

    Ok(Preprocessed {
        kind,
        title,
        hide_footbox,
        skinparam,
        warnings,
        lines: body_lines,
    })
}

#[cfg(feature = "c4")]
fn is_c4_stdlib_include_line(trimmed: &str) -> bool {
    let mut parts = trimmed.splitn(2, char::is_whitespace);
    let dir = parts.next().unwrap_or("").to_ascii_lowercase();
    let rest = parts.next().unwrap_or("").trim();
    matches!(
        dir.as_str(),
        "!include" | "!include_once" | "!include_many" | "!includesub"
    ) && is_c4_stdlib_include(rest)
}

#[cfg(feature = "c4")]
fn looks_like_plantuml_c4_macro(trimmed: &str) -> bool {
    let Some((ident, _)) = trimmed.split_once('(') else {
        return false;
    };
    matches!(
        ident.trim().to_ascii_lowercase().as_str(),
        "person"
            | "person_ext"
            | "system"
            | "system_ext"
            | "systemdb"
            | "systemdb_ext"
            | "systemqueue"
            | "systemqueue_ext"
            | "container"
            | "container_ext"
            | "containerdb"
            | "containerdb_ext"
            | "containerqueue"
            | "containerqueue_ext"
            | "component"
            | "component_ext"
            | "componentdb"
            | "componentdb_ext"
            | "componentqueue"
            | "componentqueue_ext"
            | "system_boundary"
            | "enterprise_boundary"
            | "container_boundary"
            | "boundary"
            | "deployment_node"
            | "deployment_node_l"
            | "deployment_node_r"
            | "node_l"
            | "node_r"
            | "rel"
            | "rel_u"
            | "rel_d"
            | "rel_l"
            | "rel_r"
            | "birel"
            | "birel_u"
            | "birel_d"
            | "birel_l"
            | "birel_r"
            | "rel_index"
            | "rel_back"
            | "updateelementstyle"
            | "updaterelstyle"
            | "updatelayoutconfig"
            | "show_legend"
            | "layout_top_down"
            | "layout_left_right"
            | "hide_stereotype"
    )
}
