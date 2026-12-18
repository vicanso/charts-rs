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

use super::catalog::{CHILD_CHART_TYPES, chart_schema_meta};
use super::limits::{RenderLimits, validate_chart_json_with_limits};
use super::tables::*;
use super::validate::{
    IssueSink, PathPart, ValidationIssue, collect_value, edit_distance, format_path, join, lookup,
    validate_chart_json, with_extra_tables,
};
use crate::charts::color::Color;
use crate::charts::diagram_lang::{DiagramLanguage, repair_diagram_text};
use crate::charts::error::Result;
use crate::charts::theme::list_themes;

/// One deterministic, non-ambiguous fix applied by [`repair_chart_json`] or
/// [`repair_diagram`](crate::repair_diagram).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[non_exhaustive]
pub struct AppliedFix {
    /// Stable lowercase `snake_case` fix category:
    /// - JSON (`"rename_field"`, `"number_from_string"`, `"bool_from_string"`,
    ///   `"normalize_enum_case"`, `"prepend_color_hash"`)
    /// - Diagram source (`"strip_bom"`, `"normalize_crlf"`,
    ///   `"strip_markdown_fence"`)
    pub code: &'static str,
    /// Dotted/indexed JSON field path where the fix occurred (for JSON repairs).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// 1-based line number where the fix occurred (for diagram source repairs).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
    /// Original key or value representation before repair.
    pub from: String,
    /// Repaired key or value representation after repair.
    pub to: String,
    /// Concise human-readable description of the applied fix.
    pub message: String,
}

impl AppliedFix {
    pub(crate) fn json(
        fix_code: &'static str,
        path: String,
        from: String,
        to: String,
        message: String,
    ) -> Self {
        Self {
            code: fix_code,
            path: Some(path),
            line: None,
            from,
            to,
            message,
        }
    }

    pub(crate) fn diagram(
        fix_code: &'static str,
        line: Option<usize>,
        from: String,
        to: String,
        message: String,
    ) -> Self {
        Self {
            code: fix_code,
            path: None,
            line,
            from,
            to,
            message,
        }
    }
}

/// Configuration controlling [`repair_chart_json_with_options`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct RepairOptions {
    /// Maximum number of fixes to apply in a single call (default: `50`).
    pub max_fixes: usize,
    /// Whether to apply diagram source repairs (`strip_bom`, `normalize_crlf`,
    /// `strip_markdown_fence`) to `"source"` fields on diagram charts and
    /// `"multi"` diagram children (default: `true`).
    pub repair_diagram_source: bool,
}

impl Default for RepairOptions {
    fn default() -> Self {
        Self {
            max_fixes: MAX_VALIDATION_ISSUES,
            repair_diagram_source: true,
        }
    }
}

/// Outcome returned by [`repair_chart_json`], [`repair_chart_json_with_limits`],
/// and [`repair_chart_json_with_options`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[non_exhaustive]
pub struct RepairOutcome {
    /// Repaired JSON options document (identical to input when no fixes applied).
    pub value: serde_json::Value,
    /// Deterministic fixes applied in traversal order.
    pub applied_fixes: Vec<AppliedFix>,
    /// Remaining validation issues after applying fixes (empty iff `value` is valid).
    pub remaining: Vec<ValidationIssue>,
}

const MAX_REPAIR_DEPTH: usize = 64;

fn diagram_language_for_chart_type(chart_type: &str) -> Option<DiagramLanguage> {
    match chart_type {
        "mermaid" => Some(DiagramLanguage::Mermaid),
        "dot" => Some(DiagramLanguage::Dot),
        "dbml" => Some(DiagramLanguage::Dbml),
        "wavedrom" => Some(DiagramLanguage::WaveDrom),
        "svgbob" => Some(DiagramLanguage::Svgbob),
        "plantuml" => Some(DiagramLanguage::PlantUml),
        "c4" => Some(DiagramLanguage::C4),
        "d2" => Some(DiagramLanguage::D2),
        _ => None,
    }
}

fn unique_typo_target<'a>(tables: &[&'a [Field]], key: &str) -> Option<&'a str> {
    let mut seen: Vec<&'a str> = Vec::new();
    let mut match_candidate: Option<&'a str> = None;
    for table in tables {
        for field in *table {
            if seen.contains(&field.name) {
                continue;
            }
            seen.push(field.name);
            let dist = edit_distance(field.name, key);
            if (1..=2).contains(&dist) {
                if match_candidate.is_some() {
                    return None;
                }
                match_candidate = Some(field.name);
            }
        }
    }
    match_candidate
}

fn parse_strict_uint(s: &str) -> Option<u64> {
    let t = s.trim();
    let digits = t.strip_prefix('+').unwrap_or(t);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse::<u64>().ok()
}

fn parse_strict_number(s: &str) -> Option<serde_json::Number> {
    let t = s.trim();
    if t.is_empty() || t.contains(',') || t.contains('_') || t.chars().any(char::is_whitespace) {
        return None;
    }
    if !t.contains(['.', 'e', 'E'])
        && t != "-0"
        && let Ok(i) = t.parse::<i64>()
    {
        return Some(serde_json::Number::from(i));
    }
    let n: f64 = t.parse().ok()?;
    if !n.is_finite() {
        return None;
    }
    serde_json::Number::from_f64(n)
}

fn repair_bare_hex_color(s: &str) -> Option<String> {
    if Color::parse(s).is_some() {
        return None;
    }
    let t = s.trim();
    if matches!(t.len(), 3 | 4 | 6 | 8) && t.bytes().all(|b| b.is_ascii_hexdigit()) {
        let candidate = format!("#{t}");
        return Color::parse(&candidate).map(|_| candidate);
    }
    None
}

fn canonical_enum_match(values: &[&'static str], raw: &str) -> Option<&'static str> {
    if values.contains(&raw) {
        return None;
    }
    let trimmed = raw.trim();
    values
        .iter()
        .copied()
        .find(|cand| cand.eq_ignore_ascii_case(trimmed))
}

fn repair_theme_name(s: &str) -> Option<&'static str> {
    if s.is_empty()
        || list_themes().contains(&s)
        || crate::charts::theme::list_theme_name()
            .iter()
            .any(|t| t == s)
    {
        return None;
    }
    let trimmed = s.trim();
    let mut found: Option<&'static str> = None;
    for &built_in in list_themes() {
        if built_in.eq_ignore_ascii_case(trimmed) {
            if found.is_some() {
                return None;
            }
            found = Some(built_in);
        }
    }
    found
}

fn push_json_fix(
    fixes: &mut Vec<AppliedFix>,
    max_fixes: usize,
    fix_code: &'static str,
    path: &[PathPart<'_>],
    old_val: &serde_json::Value,
    new_val: &serde_json::Value,
    message: String,
) -> bool {
    if fixes.len() >= max_fixes {
        return false;
    }
    let from = serde_json::to_string(old_val).unwrap_or_default();
    let to = serde_json::to_string(new_val).unwrap_or_default();
    fixes.push(AppliedFix::json(
        fix_code,
        format_path(path),
        from,
        to,
        message,
    ));
    true
}

fn repair_object_value<'a>(
    chart_type: Option<&str>,
    value: &mut serde_json::Value,
    tables: &[&'a [Field]],
    path: &mut Vec<PathPart<'a>>,
    fixes: &mut Vec<AppliedFix>,
    opts: &RepairOptions,
    depth: usize,
) {
    if fixes.len() >= opts.max_fixes || depth > MAX_REPAIR_DEPTH {
        return;
    }
    let Some(old_map) = value.as_object() else {
        return;
    };

    let mut target_counts: std::collections::HashMap<&'a str, usize> =
        std::collections::HashMap::new();
    let mut proposals: Vec<Option<&'a str>> = Vec::with_capacity(old_map.len());
    for key in old_map.keys() {
        if lookup(tables, key).is_some() {
            proposals.push(None);
            continue;
        }
        let target = unique_typo_target(tables, key).filter(|t| !old_map.contains_key(*t));
        if let Some(t) = target {
            *target_counts.entry(t).or_insert(0) += 1;
        }
        proposals.push(target);
    }

    let base_path = format_path(path);
    let mut owned_entries: Vec<(String, serde_json::Value)> = Vec::with_capacity(old_map.len());
    for ((orig_key, orig_val), proposal) in old_map.iter().zip(proposals) {
        let mut key_out = orig_key.clone();
        let mut val_out = orig_val.clone();
        if let Some(target) = proposal
            && target_counts.get(target).copied() == Some(1)
            && fixes.len() < opts.max_fixes
        {
            let full_from = join(&base_path, orig_key);
            fixes.push(AppliedFix::json(
                "rename_field",
                full_from.clone(),
                orig_key.clone(),
                target.to_string(),
                format!("renamed unknown field `{full_from}` to `{target}`"),
            ));
            key_out = target.to_string();
        }
        if !val_out.is_null()
            && fixes.len() < opts.max_fixes
            && let Some(field) = lookup(tables, &key_out)
        {
            path.push(PathPart::Key(field.name));
            if let Kind::SelfArray = field.kind {
                repair_array_of_value(None, &mut val_out, tables, path, fixes, opts, depth + 1);
            } else {
                repair_value(&mut val_out, field.kind, path, fixes, opts, depth + 1);
            }
            path.pop();
        }
        owned_entries.push((key_out, val_out));
    }

    if opts.repair_diagram_source
        && fixes.len() < opts.max_fixes
        && let Some(ct) = chart_type
        && let Some(lang) = diagram_language_for_chart_type(ct)
    {
        for (k, v) in &mut owned_entries {
            if k == "source"
                && let serde_json::Value::String(src) = v
                && fixes.len() < opts.max_fixes
            {
                let src_path = join(&base_path, "source");
                let repaired_src =
                    repair_diagram_text(lang, src, opts.max_fixes, fixes, Some(&src_path));
                if repaired_src != *src {
                    *v = serde_json::Value::String(repaired_src);
                }
            }
        }
    }

    let mut new_map = serde_json::Map::with_capacity(owned_entries.len());
    for (k, v) in owned_entries {
        new_map.insert(k, v);
    }
    *value = serde_json::Value::Object(new_map);
}

fn repair_array_of_value<'a>(
    chart_type: Option<&str>,
    value: &mut serde_json::Value,
    tables: &[&'a [Field]],
    path: &mut Vec<PathPart<'a>>,
    fixes: &mut Vec<AppliedFix>,
    opts: &RepairOptions,
    depth: usize,
) {
    if fixes.len() >= opts.max_fixes || depth > MAX_REPAIR_DEPTH {
        return;
    }
    let Some(items) = value.as_array_mut() else {
        return;
    };
    for (i, item) in items.iter_mut().enumerate() {
        if fixes.len() >= opts.max_fixes {
            break;
        }
        path.push(PathPart::Index(i));
        repair_object_value(chart_type, item, tables, path, fixes, opts, depth + 1);
        path.pop();
    }
}

fn repair_value<'a>(
    value: &mut serde_json::Value,
    kind: Kind,
    path: &mut Vec<PathPart<'a>>,
    fixes: &mut Vec<AppliedFix>,
    opts: &RepairOptions,
    depth: usize,
) {
    if fixes.len() >= opts.max_fixes || depth > MAX_REPAIR_DEPTH || value.is_null() {
        return;
    }
    match kind {
        Kind::Number => {
            if let Some(s) = value.as_str()
                && let Some(num) = parse_strict_number(s)
            {
                let new_val = serde_json::Value::Number(num);
                if push_json_fix(
                    fixes,
                    opts.max_fixes,
                    "number_from_string",
                    path,
                    value,
                    &new_val,
                    format!("converted numeric string `{}` to number", format_path(path)),
                ) {
                    *value = new_val;
                }
            }
        }
        Kind::Size => {
            if let Some(s) = value.as_str()
                && let Some(num) = parse_strict_number(s)
                && num.as_f64().is_some_and(|x| x.is_finite() && x > 0.0)
            {
                let new_val = serde_json::Value::Number(num);
                if push_json_fix(
                    fixes,
                    opts.max_fixes,
                    "number_from_string",
                    path,
                    value,
                    &new_val,
                    format!(
                        "converted positive numeric string `{}` to number",
                        format_path(path)
                    ),
                ) {
                    *value = new_val;
                }
            }
        }
        Kind::NonNegative => {
            if let Some(s) = value.as_str()
                && let Some(num) = parse_strict_number(s)
                && num.as_f64().is_some_and(|x| x.is_finite() && x >= 0.0)
            {
                let new_val = serde_json::Value::Number(num);
                if push_json_fix(
                    fixes,
                    opts.max_fixes,
                    "number_from_string",
                    path,
                    value,
                    &new_val,
                    format!(
                        "converted non-negative numeric string `{}` to number",
                        format_path(path)
                    ),
                ) {
                    *value = new_val;
                }
            }
        }
        Kind::Uint => {
            if let Some(s) = value.as_str()
                && let Some(n) = parse_strict_uint(s)
            {
                let new_val = serde_json::Value::Number(serde_json::Number::from(n));
                if push_json_fix(
                    fixes,
                    opts.max_fixes,
                    "number_from_string",
                    path,
                    value,
                    &new_val,
                    format!(
                        "converted integer string `{}` to integer",
                        format_path(path)
                    ),
                ) {
                    *value = new_val;
                }
            }
        }
        Kind::Count => {
            if let Some(s) = value.as_str()
                && let Some(n) = parse_strict_uint(s).filter(|&n| n <= MAX_COUNT)
            {
                let new_val = serde_json::Value::Number(serde_json::Number::from(n));
                if push_json_fix(
                    fixes,
                    opts.max_fixes,
                    "number_from_string",
                    path,
                    value,
                    &new_val,
                    format!(
                        "converted integer string `{}` to integer",
                        format_path(path)
                    ),
                ) {
                    *value = new_val;
                }
            }
        }
        Kind::Index => {
            if let Some(s) = value.as_str()
                && let Some(n) = parse_strict_uint(s).filter(|&n| n <= MAX_INDEX)
            {
                let new_val = serde_json::Value::Number(serde_json::Number::from(n));
                if push_json_fix(
                    fixes,
                    opts.max_fixes,
                    "number_from_string",
                    path,
                    value,
                    &new_val,
                    format!("converted index string `{}` to integer", format_path(path)),
                ) {
                    *value = new_val;
                }
            }
        }
        Kind::IntRange(min, max) => {
            if let Some(s) = value.as_str()
                && let Some(n) = parse_strict_uint(s).filter(|n| (min..=max).contains(n))
            {
                let new_val = serde_json::Value::Number(serde_json::Number::from(n));
                if push_json_fix(
                    fixes,
                    opts.max_fixes,
                    "number_from_string",
                    path,
                    value,
                    &new_val,
                    format!(
                        "converted integer string `{}` to integer",
                        format_path(path)
                    ),
                ) {
                    *value = new_val;
                }
            }
        }
        Kind::NumberRange(min, max) => {
            if let Some(s) = value.as_str()
                && let Some(num) = parse_strict_number(s)
                && num
                    .as_f64()
                    .is_some_and(|x| x.is_finite() && (min..=max).contains(&x))
            {
                let new_val = serde_json::Value::Number(num);
                if push_json_fix(
                    fixes,
                    opts.max_fixes,
                    "number_from_string",
                    path,
                    value,
                    &new_val,
                    format!("converted numeric string `{}` to number", format_path(path)),
                ) {
                    *value = new_val;
                }
            }
        }
        Kind::Bool => {
            if let Some(s) = value.as_str() {
                let t = s.trim();
                let parsed = if t.eq_ignore_ascii_case("true") {
                    Some(true)
                } else if t.eq_ignore_ascii_case("false") {
                    Some(false)
                } else {
                    None
                };
                if let Some(b) = parsed {
                    let new_val = serde_json::Value::Bool(b);
                    if push_json_fix(
                        fixes,
                        opts.max_fixes,
                        "bool_from_string",
                        path,
                        value,
                        &new_val,
                        format!(
                            "converted boolean string `{}` to boolean",
                            format_path(path)
                        ),
                    ) {
                        *value = new_val;
                    }
                }
            }
        }
        Kind::ThemeName => {
            if let Some(s) = value.as_str()
                && let Some(canon) = repair_theme_name(s)
            {
                let new_val = serde_json::Value::String(canon.to_string());
                if push_json_fix(
                    fixes,
                    opts.max_fixes,
                    "normalize_enum_case",
                    path,
                    value,
                    &new_val,
                    format!("normalized theme name `{}` to `{canon}`", format_path(path)),
                ) {
                    *value = new_val;
                }
            }
        }
        Kind::Theme => match value {
            serde_json::Value::String(s) => {
                if let Some(canon) = repair_theme_name(s) {
                    let new_val = serde_json::Value::String(canon.to_string());
                    if push_json_fix(
                        fixes,
                        opts.max_fixes,
                        "normalize_enum_case",
                        path,
                        value,
                        &new_val,
                        format!("normalized theme name `{}` to `{canon}`", format_path(path)),
                    ) {
                        *value = new_val;
                    }
                }
            }
            serde_json::Value::Object(_) => {
                repair_object_value(
                    None,
                    value,
                    &[THEME_OBJECT_FIELDS],
                    path,
                    fixes,
                    opts,
                    depth + 1,
                );
            }
            _ => {}
        },
        Kind::DarkTheme => match value {
            serde_json::Value::String(s) => {
                if let Some(canon) = repair_theme_name(s) {
                    let new_val = serde_json::Value::String(canon.to_string());
                    if push_json_fix(
                        fixes,
                        opts.max_fixes,
                        "normalize_enum_case",
                        path,
                        value,
                        &new_val,
                        format!("normalized theme name `{}` to `{canon}`", format_path(path)),
                    ) {
                        *value = new_val;
                    }
                }
            }
            serde_json::Value::Object(_) => {
                repair_object_value(
                    None,
                    value,
                    &[DARK_THEME_OBJECT_FIELDS],
                    path,
                    fixes,
                    opts,
                    depth + 1,
                );
            }
            _ => {}
        },
        Kind::Color => {
            if let Some(s) = value.as_str()
                && let Some(fixed) = repair_bare_hex_color(s)
            {
                let new_val = serde_json::Value::String(fixed);
                if push_json_fix(
                    fixes,
                    opts.max_fixes,
                    "prepend_color_hash",
                    path,
                    value,
                    &new_val,
                    format!("prepended `#` to hex color `{}`", format_path(path)),
                ) {
                    *value = new_val;
                }
            }
        }
        Kind::ColorArray => {
            if let Some(items) = value.as_array_mut() {
                for (i, item) in items.iter_mut().enumerate() {
                    if fixes.len() >= opts.max_fixes {
                        break;
                    }
                    path.push(PathPart::Index(i));
                    repair_value(item, Kind::Color, path, fixes, opts, depth + 1);
                    path.pop();
                }
            }
        }
        Kind::NumberArray => {
            if let Some(items) = value.as_array_mut() {
                for (i, item) in items.iter_mut().enumerate() {
                    if fixes.len() >= opts.max_fixes {
                        break;
                    }
                    path.push(PathPart::Index(i));
                    repair_value(item, Kind::Number, path, fixes, opts, depth + 1);
                    path.pop();
                }
            }
        }
        Kind::Enum(values) => {
            if let Some(s) = value.as_str()
                && let Some(canon) = canonical_enum_match(values, s)
            {
                let new_val = serde_json::Value::String(canon.to_string());
                if push_json_fix(
                    fixes,
                    opts.max_fixes,
                    "normalize_enum_case",
                    path,
                    value,
                    &new_val,
                    format!("normalized enum `{}` to `{canon}`", format_path(path)),
                ) {
                    *value = new_val;
                }
            }
        }
        Kind::Margin => {
            if value.is_string() {
                repair_value(value, Kind::Number, path, fixes, opts, depth + 1);
            } else if value.is_object() {
                repair_object_value(None, value, &[MARGIN_FIELDS], path, fixes, opts, depth + 1);
            }
        }
        Kind::Scale => {
            const SCALES: &[&str] = &["linear", "log", "log10", "log2"];
            const SCALE_OBJ: &[Field] = &[
                f("type", Kind::Enum(&["log", "linear"])),
                f("base", Kind::Size),
            ];
            if value.is_string() {
                repair_value(value, Kind::Enum(SCALES), path, fixes, opts, depth + 1);
            } else if value.is_object() {
                repair_object_value(None, value, &[SCALE_OBJ], path, fixes, opts, depth + 1);
            }
        }
        Kind::XValue => {
            if crate::charts::params::get_x_value(value).is_none() {
                repair_value(value, Kind::Number, path, fixes, opts, depth + 1);
            }
        }
        Kind::XValues => {
            if let Some(items) = value.as_array_mut() {
                for (i, item) in items.iter_mut().enumerate() {
                    if fixes.len() >= opts.max_fixes {
                        break;
                    }
                    path.push(PathPart::Index(i));
                    repair_value(item, Kind::XValue, path, fixes, opts, depth + 1);
                    path.pop();
                }
            }
        }
        Kind::MarkValue => {
            if let Some(s) = value.as_str() {
                if let Some(canon) = canonical_enum_match(&["average", "min", "max"], s) {
                    let new_val = serde_json::Value::String(canon.to_string());
                    if push_json_fix(
                        fixes,
                        opts.max_fixes,
                        "normalize_enum_case",
                        path,
                        value,
                        &new_val,
                        format!("normalized mark value `{}` to `{canon}`", format_path(path)),
                    ) {
                        *value = new_val;
                    }
                } else if !["average", "min", "max"]
                    .iter()
                    .any(|k| k.eq_ignore_ascii_case(s))
                {
                    repair_value(value, Kind::Number, path, fixes, opts, depth + 1);
                }
            }
        }
        Kind::Items(item_kind) => {
            if let Some(items) = value.as_array_mut() {
                for (i, item) in items.iter_mut().enumerate() {
                    if fixes.len() >= opts.max_fixes {
                        break;
                    }
                    path.push(PathPart::Index(i));
                    repair_value(item, *item_kind, path, fixes, opts, depth + 1);
                    path.pop();
                }
            }
        }
        Kind::Tuple(kinds) => {
            if let Some(items) = value.as_array_mut()
                && items.len() == kinds.len()
            {
                for (i, (item, item_kind)) in items.iter_mut().zip(kinds.iter()).enumerate() {
                    if fixes.len() >= opts.max_fixes {
                        break;
                    }
                    path.push(PathPart::Index(i));
                    repair_value(item, *item_kind, path, fixes, opts, depth + 1);
                    path.pop();
                }
            }
        }
        Kind::AnyOf(variants) => {
            if value.is_string() && variants.iter().any(|k| matches!(k, Kind::String)) {
                return;
            }
            if value.is_string()
                && let Some(&enum_kind @ Kind::Enum(_)) =
                    variants.iter().find(|k| matches!(k, Kind::Enum(_)))
            {
                let before_len = fixes.len();
                repair_value(value, enum_kind, path, fixes, opts, depth + 1);
                if fixes.len() > before_len {
                    return;
                }
            }
            let already_valid = variants.iter().any(|&k| {
                let mut probe_path = Vec::new();
                let mut probe = IssueSink::Probe { failed: false };
                collect_value(value, k, &mut probe_path, &mut probe, 0, depth);
                !probe.is_full()
            });
            if already_valid {
                return;
            }
            let branch = if value.is_object() {
                variants.iter().find(|k| matches!(k, Kind::Object(_)))
            } else if value.is_array() {
                variants.iter().find(|k| {
                    matches!(
                        k,
                        Kind::Tuple(_)
                            | Kind::Items(_)
                            | Kind::NumberArray
                            | Kind::StringArray
                            | Kind::ColorArray
                            | Kind::XValues
                    )
                })
            } else if value.is_string() {
                variants.iter().find(|k| {
                    matches!(
                        k,
                        Kind::Bool
                            | Kind::Number
                            | Kind::Size
                            | Kind::NonNegative
                            | Kind::Uint
                            | Kind::Count
                            | Kind::Index
                            | Kind::IntRange(_, _)
                            | Kind::NumberRange(_, _)
                            | Kind::Color
                    )
                })
            } else {
                None
            };
            if let Some(&target_kind) = branch {
                repair_value(value, target_kind, path, fixes, opts, depth + 1);
            }
        }
        Kind::Object(fields) => {
            repair_object_value(None, value, &[fields], path, fixes, opts, depth + 1);
        }
        Kind::ArrayOf(fields) => {
            repair_array_of_value(None, value, &[fields], path, fixes, opts, depth + 1);
        }
        Kind::Null
        | Kind::String
        | Kind::Date
        | Kind::GeoJson
        | Kind::Array
        | Kind::StringArray
        | Kind::SelfArray
        | Kind::ScalarMap => {}
    }
}

/// Applies deterministic, non-ambiguous repairs to JSON chart `options` without
/// touching the global theme/map registries and returns the repaired document,
/// applied fixes, and remaining validation issues.
///
/// Default render entrypoints such as [`render_chart_from_value`](super::render_chart_from_value) never invoke
/// this repair pass automatically.
pub fn repair_chart_json(chart_type: &str, options: &serde_json::Value) -> Result<RepairOutcome> {
    repair_chart_json_with_options(chart_type, options, &RepairOptions::default(), None)
}

/// Like [`repair_chart_json`], validating the repaired document against `limits`.
pub fn repair_chart_json_with_limits(
    chart_type: &str,
    options: &serde_json::Value,
    limits: &RenderLimits,
) -> Result<RepairOutcome> {
    repair_chart_json_with_options(chart_type, options, &RepairOptions::default(), Some(limits))
}

/// Applies deterministic, non-ambiguous repairs to JSON chart `options` using
/// explicit [`RepairOptions`] and optional [`RenderLimits`](super::RenderLimits).
pub fn repair_chart_json_with_options(
    chart_type: &str,
    options: &serde_json::Value,
    repair_options: &RepairOptions,
    limits: Option<&RenderLimits>,
) -> Result<RepairOutcome> {
    let meta = chart_schema_meta(chart_type)?;
    let _guard = limits.map(crate::charts::limits::LimitsGuard::enter);
    let mut repaired = options.clone();
    let mut fixes = Vec::new();

    with_extra_tables(meta.tables(), &[ENVELOPE_FIELDS], |tables| {
        let mut path = Vec::new();
        repair_object_value(
            Some(chart_type),
            &mut repaired,
            tables,
            &mut path,
            &mut fixes,
            repair_options,
            0,
        );
    });

    if chart_type == "multi"
        && fixes.len() < repair_options.max_fixes
        && let Some(children) = repaired
            .get_mut("child_charts")
            .and_then(|v| v.as_array_mut())
    {
        for (i, child) in children.iter_mut().enumerate() {
            if fixes.len() >= repair_options.max_fixes {
                break;
            }
            if !child.is_object() {
                continue;
            }

            let mut resolved_type = "bar".to_string();
            if let Some(obj) = child.as_object_mut()
                && let Some(type_val) = obj.get_mut("type")
                && let Some(raw_type) = type_val.as_str().map(str::to_string)
                && !raw_type.is_empty()
            {
                if CHILD_CHART_TYPES.contains(&raw_type.as_str()) {
                    resolved_type = raw_type;
                } else if let Some(canon) = canonical_enum_match(CHILD_CHART_TYPES, &raw_type) {
                    if fixes.len() < repair_options.max_fixes {
                        let type_path = [
                            PathPart::Key("child_charts"),
                            PathPart::Index(i),
                            PathPart::Key("type"),
                        ];
                        let new_val = serde_json::Value::String(canon.to_string());
                        if push_json_fix(
                            &mut fixes,
                            repair_options.max_fixes,
                            "normalize_enum_case",
                            &type_path,
                            type_val,
                            &new_val,
                            format!("normalized enum `{}` to `{canon}`", format_path(&type_path)),
                        ) {
                            *type_val = new_val;
                        }
                    }
                    resolved_type = canon.to_string();
                } else {
                    continue;
                }
            }

            if let Ok(child_meta) = chart_schema_meta(&resolved_type) {
                with_extra_tables(
                    child_meta.tables(),
                    &[CHILD_CHART_FIELDS, ENVELOPE_FIELDS],
                    |child_tables| {
                        let mut child_path =
                            vec![PathPart::Key("child_charts"), PathPart::Index(i)];
                        repair_object_value(
                            Some(&resolved_type),
                            child,
                            child_tables,
                            &mut child_path,
                            &mut fixes,
                            repair_options,
                            1,
                        );
                    },
                );
            }
        }
    }

    let remaining = match limits {
        Some(lim) => validate_chart_json_with_limits(chart_type, &repaired, lim)?,
        None => validate_chart_json(chart_type, &repaired)?,
    };

    Ok(RepairOutcome {
        value: repaired,
        applied_fixes: fixes,
        remaining,
    })
}
