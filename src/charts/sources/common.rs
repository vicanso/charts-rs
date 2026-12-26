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

//! Shared sanitization, deterministic ID allocation, and error helpers for
//! source-format transpilers.

use std::collections::{BTreeMap, HashSet};

use super::SourceFormat;
use crate::{Error, Result};

/// Constructs a structured [`Error::Diagram`] for a source-format transpiler.
pub(crate) fn diagram_err(
    format: SourceFormat,
    line: Option<usize>,
    code: &'static str,
    message: impl Into<String>,
    suggestion: impl Into<String>,
) -> Error {
    Error::Diagram {
        language: format.as_str(),
        line,
        code,
        message: message.into(),
        suggestion: Some(suggestion.into()),
    }
}

/// Constructs a structured [`Error::Diagram`] carrying a compile-time [`FeatureTag`].
pub(crate) fn diagram_err_tagged(
    format: SourceFormat,
    line: Option<usize>,
    code: crate::charts::error_codes::ErrorCode,
    feature: crate::charts::error_codes::FeatureTag,
    message: impl Into<String>,
    suggestion: impl Into<String>,
) -> Error {
    let sug: String = suggestion.into();
    crate::charts::diag::Diag::diagram(format.as_str(), code, line, message)
        .with_feature(feature)
        .with_suggestion(sug)
        .into_tagged_error()
}

/// Converts a `serde_json::Error` into a structured [`Error::Diagram`].
pub(crate) fn json_parse_err(
    format: SourceFormat,
    err: &serde_json::Error,
    suggestion: &str,
) -> Error {
    let line = (err.line() > 0).then_some(err.line());
    diagram_err(
        format,
        line,
        "invalid_json",
        format!("invalid JSON input: {err}"),
        suggestion,
    )
}

pub(crate) fn charge_source_nodes(
    format: SourceFormat,
    line: Option<usize>,
    count: usize,
    label: &str,
) -> Result<()> {
    crate::charts::limits::charge_nodes_diagram(format.as_str(), line, count, label)
}

pub(crate) fn charge_source_edges(
    format: SourceFormat,
    line: Option<usize>,
    count: usize,
    label: &str,
) -> Result<()> {
    crate::charts::limits::charge_edges_diagram(format.as_str(), line, count, label)
}

pub(crate) fn check_source_nesting(
    format: SourceFormat,
    line: Option<usize>,
    depth: usize,
    label: &str,
) -> Result<()> {
    crate::charts::limits::check_nesting_diagram(format.as_str(), line, depth, label)
}

/// Validates JSON container nesting depth against `RenderLimits::max_nesting_depth`
/// when a limits guard is active (root array/object has depth `1`).
pub(crate) fn check_json_depth(format: SourceFormat, value: &serde_json::Value) -> Result<()> {
    let Some(limits) = crate::charts::limits::active_limits() else {
        return Ok(());
    };
    let max_depth = limits.max_nesting_depth;
    let mut stack: Vec<(&serde_json::Value, usize)> = vec![(value, 0)];
    while let Some((cur, depth)) = stack.pop() {
        match cur {
            serde_json::Value::Array(items) => {
                let next_depth = depth + 1;
                if next_depth > max_depth {
                    return Err(diagram_err_tagged(
                        format,
                        Some(1),
                        crate::charts::error_codes::ErrorCode::LimitExceeded,
                        crate::charts::error_codes::FeatureTag::LimitMaxNestingDepth,
                        format!(
                            "{} JSON depth ({next_depth}) exceeds max_nesting_depth ({max_depth})",
                            format.as_str()
                        ),
                        format!(
                            "flatten JSON structure to <= {max_depth} levels or increase `RenderLimits::max_nesting_depth`"
                        ),
                    ));
                }
                for item in items {
                    if item.is_array() || item.is_object() {
                        stack.push((item, next_depth));
                    }
                }
            }
            serde_json::Value::Object(map) => {
                let next_depth = depth + 1;
                if next_depth > max_depth {
                    return Err(diagram_err_tagged(
                        format,
                        Some(1),
                        crate::charts::error_codes::ErrorCode::LimitExceeded,
                        crate::charts::error_codes::FeatureTag::LimitMaxNestingDepth,
                        format!(
                            "{} JSON depth ({next_depth}) exceeds max_nesting_depth ({max_depth})",
                            format.as_str()
                        ),
                        format!(
                            "flatten JSON structure to <= {max_depth} levels or increase `RenderLimits::max_nesting_depth`"
                        ),
                    ));
                }
                for v in map.values() {
                    if v.is_array() || v.is_object() {
                        stack.push((v, next_depth));
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// Strips an optional UTF-8 BOM and ensures the input is non-empty.
pub(crate) fn prepare_input(format: SourceFormat, input: &str) -> Result<&str> {
    let stripped = input.strip_prefix('\u{feff}').unwrap_or(input);
    if stripped.trim().is_empty() {
        return Err(diagram_err(
            format,
            None,
            "empty_input",
            format!("{} input is empty", format.as_str()),
            format!(
                "Provide non-empty {} input (see `list_source_formats()` for a minimal example).",
                format.as_str()
            ),
        ));
    }
    Ok(stripped)
}

/// Deterministic, collision-free identifier registry.
#[derive(Debug, Default)]
pub(crate) struct IdRegistry {
    key_to_id: BTreeMap<String, String>,
    used_ids: HashSet<String>,
}

impl IdRegistry {
    /// Returns a deterministic safe ASCII identifier (`[A-Za-z_][A-Za-z0-9_]*`)
    /// for Mermaid `erDiagram` / `classDiagram`, disambiguating collisions.
    pub(crate) fn intern_mermaid(&mut self, key: &str, fallback_prefix: &str) -> String {
        self.intern_with(key, fallback_prefix, is_reserved_mermaid_keyword)
    }

    /// Returns a deterministic safe ASCII identifier (`[A-Za-z_][A-Za-z0-9_]*`)
    /// for Graphviz DOT, disambiguating collisions and DOT keywords.
    pub(crate) fn intern_dot(&mut self, key: &str, fallback_prefix: &str) -> String {
        self.intern_with(key, fallback_prefix, is_reserved_dot_keyword)
    }

    fn intern_with(
        &mut self,
        key: &str,
        fallback_prefix: &str,
        is_reserved: fn(&str) -> bool,
    ) -> String {
        if let Some(existing) = self.key_to_id.get(key) {
            return existing.clone();
        }
        let base = sanitize_ident(key, fallback_prefix, is_reserved);
        let mut candidate = base.clone();
        let mut n = 2usize;
        while self.used_ids.contains(&candidate) {
            candidate = format!("{base}_{n}");
            n += 1;
        }
        self.used_ids.insert(candidate.clone());
        self.key_to_id.insert(key.to_string(), candidate.clone());
        candidate
    }
}

/// Sanitizes an arbitrary string into a safe ASCII identifier matching
/// `[A-Za-z_][A-Za-z0-9_]*` and avoiding reserved keywords.
pub(crate) fn sanitize_ident(
    raw: &str,
    fallback_prefix: &str,
    is_reserved: fn(&str) -> bool,
) -> String {
    let mut out = String::with_capacity(raw.len().max(4));
    let mut prev_underscore = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            prev_underscore = false;
        } else if !prev_underscore && !out.is_empty() {
            out.push('_');
            prev_underscore = true;
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    if out.is_empty() {
        out = fallback_prefix.to_string();
    }
    if out.as_bytes()[0].is_ascii_digit() {
        out = format!("{fallback_prefix}_{out}");
    }
    if is_reserved(&out) {
        out.push_str("_item");
    }
    out
}

fn is_reserved_mermaid_keyword(ident: &str) -> bool {
    matches!(
        ident.to_ascii_lowercase().as_str(),
        "class"
            | "classdef"
            | "cssclass"
            | "style"
            | "namespace"
            | "direction"
            | "note"
            | "click"
            | "link"
            | "acctitle"
            | "accdescr"
    )
}

fn is_reserved_dot_keyword(ident: &str) -> bool {
    matches!(
        ident.to_ascii_lowercase().as_str(),
        "graph" | "digraph" | "subgraph" | "strict" | "node" | "edge"
    )
}

/// Collapses ASCII/Unicode whitespace runs into single spaces and truncates
/// cleanly to `max_chars` (preserving valid UTF-8 boundaries).
pub(crate) fn normalize_and_truncate(raw: &str, max_chars: usize) -> String {
    let mut collapsed = String::with_capacity(raw.len().min(max_chars + 8));
    let mut prev_space = true;
    for ch in raw.chars() {
        if ch.is_whitespace() || ch.is_control() {
            if !prev_space {
                collapsed.push(' ');
                prev_space = true;
            }
        } else {
            collapsed.push(ch);
            prev_space = false;
        }
    }
    let trimmed = collapsed.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let keep = max_chars.saturating_sub(3);
    let mut out: String = trimmed.chars().take(keep).collect();
    out.push_str("...");
    out
}

/// Escapes text for use inside Mermaid double-quoted strings (`"..."`),
/// avoiding literal `"` and `` ` `` sequences that confuse Mermaid's
/// preprocessor or inline class splitter.
pub(crate) fn escape_mermaid_quoted(raw: &str, max_chars: usize) -> String {
    let normalized = normalize_and_truncate(raw, max_chars);
    let mut out = String::with_capacity(normalized.len() + 8);
    for ch in normalized.chars() {
        match ch {
            '"' => out.push_str("#quot;"),
            '`' => out.push_str("&#96;"),
            '\\' => out.push('/'),
            _ => out.push(ch),
        }
    }
    out
}

/// Sanitizes a label for Mermaid `mindmap` nodes emitted as `id["..."]`.
pub(crate) fn escape_mindmap_label(raw: &str, max_chars: usize) -> String {
    let escaped = escape_mermaid_quoted(raw, max_chars);
    if escaped.is_empty() {
        "(empty)".to_string()
    } else {
        escaped
    }
}

/// Sanitizes text for a Mermaid `classDiagram` member line (inside `class X { ... }`)
/// when the member is a field (NOT a method): removes `(` and `)` so the
/// parser never misclassifies it as a method, and prevents trailing `*`/`$`.
pub(crate) fn sanitize_class_field_type(raw: &str) -> String {
    let normalized = normalize_and_truncate(raw, 64);
    let mut out = String::with_capacity(normalized.len());
    for ch in normalized.chars() {
        match ch {
            '(' | ')' => out.push('_'),
            '"' => out.push('\''),
            '`' => out.push('\''),
            '\\' => out.push('/'),
            _ => out.push(ch),
        }
    }
    while out.ends_with('*') || out.ends_with('$') {
        out.pop();
    }
    let trimmed = out.trim();
    if trimmed.is_empty() {
        "any".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Sanitizes text for a Mermaid `classDiagram` method line (preserves `(` and `)`).
pub(crate) fn sanitize_class_method_text(raw: &str) -> String {
    let normalized = normalize_and_truncate(raw, 96);
    let mut out = String::with_capacity(normalized.len());
    for ch in normalized.chars() {
        match ch {
            '"' => out.push('\''),
            '`' => out.push('\''),
            '\\' => out.push('/'),
            _ => out.push(ch),
        }
    }
    while out.ends_with('*') || out.ends_with('$') {
        out.pop();
    }
    out.trim().to_string()
}

/// Escapes text for use inside a Graphviz DOT double-quoted string (`"..."`).
pub(crate) fn escape_dot_quoted(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 4);
    for ch in raw.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            '\t' => out.push(' '),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}
