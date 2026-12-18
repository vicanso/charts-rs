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
use super::limits::RenderLimits;
use super::tables::*;
use crate::charts::color::Color;
use crate::charts::error::{Error, Result};
use crate::charts::theme::list_themes;

/// One validation issue reported by [`validate_chart_json`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[non_exhaustive]
pub struct ValidationIssue {
    /// Machine-readable issue category (`"unknown_field"`, `"invalid_type"`,
    /// `"invalid_enum"`, `"out_of_range"`, `"invalid_color"`,
    /// `"unknown_theme"`, `"missing_required"`, `"mermaid_syntax"`,
    /// `"dot_syntax"`, …).
    pub code: &'static str,
    /// Dotted/indexed field path (e.g. `"series_list[0].lable_show"`), or `""`
    /// for the root options object.
    pub path: String,
    /// Human-readable diagnostic message (matching `Error::Params`).
    pub message: String,
    /// Expected value shape or valid options, when applicable.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected: Option<String>,
    /// Suggested replacement path when an unknown key looks like a typo.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggestion: Option<String>,
    /// 1-based source line number for Mermaid syntax errors.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
    /// Stable machine-readable construct or limit tag (e.g. `"mermaid.journey"`,
    /// `"plantuml.legacy_activity"`, `"limit.max_nodes"`), when applicable.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub feature: Option<&'static str>,
}

#[derive(Clone, Copy)]
pub(super) enum PathPart<'a> {
    Key(&'a str),
    Index(usize),
}

pub(super) fn format_path(parts: &[PathPart<'_>]) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    for part in parts {
        match *part {
            PathPart::Key(key) => {
                if !out.is_empty() {
                    out.push('.');
                }
                out.push_str(key);
            }
            PathPart::Index(index) => {
                let _ = write!(out, "[{index}]");
            }
        }
    }
    out
}

pub(super) enum IssueSink<'a> {
    Collect {
        issues: &'a mut Vec<ValidationIssue>,
        limit: usize,
    },
    Probe {
        failed: bool,
    },
}

impl IssueSink<'_> {
    #[inline]
    pub(super) fn is_full(&self) -> bool {
        match self {
            IssueSink::Collect { issues, limit } => issues.len() >= *limit,
            IssueSink::Probe { failed } => *failed,
        }
    }

    #[inline]
    fn is_probe(&self) -> bool {
        matches!(self, IssueSink::Probe { .. })
    }

    #[inline]
    fn mark_failed(&mut self) {
        if let IssueSink::Probe { failed } = self {
            *failed = true;
        }
    }

    #[inline]
    fn push_raw(&mut self, build: impl FnOnce() -> ValidationIssue) {
        match self {
            IssueSink::Collect { issues, limit } => {
                if issues.len() < *limit {
                    issues.push(build());
                }
            }
            IssueSink::Probe { failed } => {
                *failed = true;
            }
        }
    }

    #[inline]
    fn push_expect(
        &mut self,
        code: &'static str,
        path: &[PathPart<'_>],
        what: impl FnOnce() -> String,
    ) {
        self.push_raw(|| {
            let path_str = format_path(path);
            let what_str = what();
            ValidationIssue {
                code,
                message: format!("field `{path_str}` must be {what_str}"),
                path: path_str,
                expected: Some(what_str),
                suggestion: None,
                line: None,
                feature: None,
            }
        });
    }
}

pub(super) fn with_extra_tables<T>(
    tables: &[&[Field]],
    extra: &[&[Field]],
    f: impl FnOnce(&[&[Field]]) -> T,
) -> T {
    let total = tables.len() + extra.len();
    if total <= 4 {
        let mut buf = [ENVELOPE_FIELDS; 4];
        for (dst, &src) in buf.iter_mut().zip(tables.iter().chain(extra.iter())) {
            *dst = src;
        }
        f(&buf[..total])
    } else {
        let mut vec = Vec::with_capacity(total);
        vec.extend_from_slice(tables);
        vec.extend_from_slice(extra);
        f(&vec)
    }
}

/// Checks a chart's JSON options against the given field tables: unknown
/// keys, wrongly typed values, unknown enum values and out-of-range sizes
/// are errors. `null` is accepted for any known key and means "not set".
pub(crate) fn validate(value: &serde_json::Value, tables: &[&[Field]]) -> Result<()> {
    let mut issues = Vec::new();
    let mut path = Vec::new();
    with_extra_tables(tables, &[ENVELOPE_FIELDS], |all_tables| {
        let mut sink = IssueSink::Collect {
            issues: &mut issues,
            limit: 1,
        };
        collect_object(value, all_tables, &mut path, &mut sink, 0, 0);
    });
    match issues.into_iter().next() {
        Some(issue) => Err(params(issue.message)),
        None => Ok(()),
    }
}

pub(super) fn params(message: String) -> Error {
    Error::Params { message }
}

pub(super) fn lookup<'a>(tables: &[&'a [Field]], key: &str) -> Option<&'a Field> {
    for table in tables {
        for field in *table {
            if field.name == key {
                return Some(field);
            }
        }
    }
    None
}

fn check_collection_nesting(
    path: &[PathPart<'_>],
    sink: &mut IssueSink<'_>,
    tree_depth: usize,
    json_depth: usize,
) -> bool {
    let Some(lim) = crate::charts::limits::active_limits() else {
        return false;
    };
    let max_nesting = lim.max_nesting_depth;
    let max_json_depth = max_nesting.saturating_mul(2).saturating_add(8);
    if tree_depth > max_nesting || json_depth > max_json_depth {
        if sink.is_probe() {
            sink.mark_failed();
        } else {
            let observed = if tree_depth > max_nesting {
                tree_depth
            } else {
                json_depth
            };
            sink.push_raw(|| ValidationIssue {
                code: "limit_exceeded",
                path: format_path(path),
                message: format!(
                    "nesting depth ({observed}) exceeds max_nesting_depth ({max_nesting})"
                ),
                expected: Some(format!("<= {max_nesting}")),
                suggestion: None,
                line: None,
                feature: Some("limit.max_nesting_depth"),
            });
        }
        return true;
    }
    false
}

fn collect_object<'a>(
    value: &'a serde_json::Value,
    tables: &[&[Field]],
    path: &mut Vec<PathPart<'a>>,
    sink: &mut IssueSink<'_>,
    tree_depth: usize,
    json_depth: usize,
) {
    if sink.is_full() || check_collection_nesting(path, sink, tree_depth, json_depth) {
        return;
    }
    let Some(obj) = value.as_object() else {
        sink.push_raw(|| {
            let path_str = format_path(path);
            ValidationIssue {
                code: "invalid_type",
                message: format!(
                    "{} must be a JSON object",
                    if path_str.is_empty() {
                        "the chart options"
                    } else {
                        &path_str
                    }
                ),
                path: path_str,
                expected: Some("a JSON object".to_string()),
                suggestion: None,
                line: None,
                feature: None,
            }
        });
        return;
    };
    for (key, v) in obj {
        if sink.is_full() {
            break;
        }
        let Some(field) = lookup(tables, key) else {
            sink.push_raw(|| {
                let base = format_path(path);
                let name = join(&base, key);
                let suggestion = suggest(tables, key).map(|s| join(&base, s));
                let hint = suggestion
                    .as_deref()
                    .map(|s| format!(", did you mean `{s}`?"))
                    .unwrap_or_default();
                ValidationIssue {
                    code: "unknown_field",
                    path: name.clone(),
                    message: format!("unknown field `{name}`{hint}"),
                    expected: None,
                    suggestion,
                    line: None,
                    feature: None,
                }
            });
            continue;
        };
        if v.is_null() {
            continue;
        }
        path.push(PathPart::Key(key.as_str()));
        if let Kind::SelfArray = field.kind {
            collect_array_of(
                v,
                tables,
                path,
                sink,
                tree_depth.saturating_add(1),
                json_depth.saturating_add(1),
            );
        } else {
            collect_value(
                v,
                field.kind,
                path,
                sink,
                tree_depth,
                json_depth.saturating_add(1),
            );
        }
        path.pop();
    }
}

fn collect_array_of<'a>(
    v: &'a serde_json::Value,
    tables: &[&[Field]],
    path: &mut Vec<PathPart<'a>>,
    sink: &mut IssueSink<'_>,
    tree_depth: usize,
    json_depth: usize,
) {
    if sink.is_full() || check_collection_nesting(path, sink, tree_depth, json_depth) {
        return;
    }
    let Some(items) = v.as_array() else {
        sink.push_raw(|| {
            let name = format_path(path);
            ValidationIssue {
                code: "invalid_type",
                message: format!("field `{name}` must be an array of objects"),
                path: name,
                expected: Some("an array of objects".to_string()),
                suggestion: None,
                line: None,
                feature: None,
            }
        });
        return;
    };
    for (i, item) in items.iter().enumerate() {
        if sink.is_full() {
            break;
        }
        path.push(PathPart::Index(i));
        collect_object(
            item,
            tables,
            path,
            sink,
            tree_depth,
            json_depth.saturating_add(1),
        );
        path.pop();
    }
}

pub(super) fn join(path: &str, key: &str) -> String {
    if path.is_empty() {
        key.to_string()
    } else {
        format!("{path}.{key}")
    }
}

fn is_valid_date(s: &str) -> bool {
    let mut parts = s.split('-');
    let Some(_year) = parts.next().and_then(|p| p.parse::<i32>().ok()) else {
        return false;
    };
    let Some(month) = parts.next().and_then(|p| p.parse::<u32>().ok()) else {
        return false;
    };
    let Some(day) = parts.next().and_then(|p| p.parse::<u32>().ok()) else {
        return false;
    };
    parts.next().is_none() && (1..=12).contains(&month) && (1..=31).contains(&day)
}

fn validate_theme_name_str(s: &str, path: &[PathPart<'_>], sink: &mut IssueSink<'_>) {
    if s.is_empty()
        || list_themes().contains(&s)
        || crate::charts::theme::list_theme_name()
            .iter()
            .any(|t| t == s)
    {
        return;
    }
    sink.push_raw(|| {
        let registered = crate::charts::theme::list_theme_name();
        let list = registered.join(", ");
        ValidationIssue {
            code: "unknown_theme",
            path: format_path(path),
            message: format!("unknown theme `{s}`; registered themes: {list}"),
            expected: Some(list),
            suggestion: None,
            line: None,
            feature: None,
        }
    });
}

pub(super) fn collect_value<'a>(
    v: &'a serde_json::Value,
    kind: Kind,
    path: &mut Vec<PathPart<'a>>,
    sink: &mut IssueSink<'_>,
    tree_depth: usize,
    json_depth: usize,
) {
    if sink.is_full() || check_collection_nesting(path, sink, tree_depth, json_depth) {
        return;
    }
    match kind {
        Kind::Number if v.is_number() => {}
        Kind::Number => sink.push_expect("invalid_type", path, || "a number".to_string()),
        Kind::Size => match v.as_f64() {
            Some(n) if n.is_finite() && n > 0.0 => {}
            _ => sink.push_expect(
                if v.is_number() {
                    "out_of_range"
                } else {
                    "invalid_type"
                },
                path,
                || "a positive number".to_string(),
            ),
        },
        Kind::NonNegative => match v.as_f64() {
            Some(n) if n.is_finite() && n >= 0.0 => {}
            _ => sink.push_expect(
                if v.is_number() {
                    "out_of_range"
                } else {
                    "invalid_type"
                },
                path,
                || "a non-negative number".to_string(),
            ),
        },
        Kind::Uint => {
            if v.as_u64().is_none() {
                sink.push_expect(
                    if v.is_number() {
                        "out_of_range"
                    } else {
                        "invalid_type"
                    },
                    path,
                    || "a non-negative integer".to_string(),
                );
            }
        }
        Kind::Count => match v.as_u64() {
            Some(n) if n <= MAX_COUNT => {}
            _ => sink.push_expect(
                if v.is_number() {
                    "out_of_range"
                } else {
                    "invalid_type"
                },
                path,
                || format!("an integer between 0 and {MAX_COUNT}"),
            ),
        },
        Kind::Index => match v.as_u64() {
            Some(n) if n <= MAX_INDEX => {}
            _ => sink.push_expect(
                if v.is_number() {
                    "out_of_range"
                } else {
                    "invalid_type"
                },
                path,
                || format!("an integer between 0 and {MAX_INDEX}"),
            ),
        },
        Kind::IntRange(min, max) => match v.as_u64() {
            Some(n) if (min..=max).contains(&n) => {}
            _ => sink.push_expect(
                if v.is_number() {
                    "out_of_range"
                } else {
                    "invalid_type"
                },
                path,
                || format!("an integer between {min} and {max}"),
            ),
        },
        Kind::NumberRange(min, max) => match v.as_f64() {
            Some(n) if n.is_finite() && (min..=max).contains(&n) => {}
            _ => sink.push_expect(
                if v.is_number() {
                    "out_of_range"
                } else {
                    "invalid_type"
                },
                path,
                || format!("a number between {min} and {max}"),
            ),
        },
        Kind::Bool if v.is_boolean() => {}
        Kind::Bool => sink.push_expect("invalid_type", path, || "true or false".to_string()),
        Kind::Null if v.is_null() => {}
        Kind::Null => sink.push_expect("invalid_type", path, || "null".to_string()),
        Kind::String if v.is_string() => {}
        Kind::String => sink.push_expect("invalid_type", path, || "a string".to_string()),
        Kind::ThemeName => match v.as_str() {
            Some(s) => validate_theme_name_str(s, path, sink),
            None => sink.push_expect("invalid_type", path, || "a string".to_string()),
        },
        Kind::Theme => match v {
            serde_json::Value::String(s) => validate_theme_name_str(s, path, sink),
            serde_json::Value::Object(_) => collect_object(
                v,
                &[THEME_OBJECT_FIELDS],
                path,
                sink,
                tree_depth,
                json_depth + 1,
            ),
            _ => sink.push_expect("invalid_type", path, || {
                "a theme name string or inline theme object".to_string()
            }),
        },
        Kind::DarkTheme => match v {
            serde_json::Value::Null => {}
            serde_json::Value::String(s) => validate_theme_name_str(s, path, sink),
            serde_json::Value::Object(_) => collect_object(
                v,
                &[DARK_THEME_OBJECT_FIELDS],
                path,
                sink,
                tree_depth,
                json_depth + 1,
            ),
            _ => sink.push_expect("invalid_type", path, || {
                "a theme name string or inline dark_theme color object".to_string()
            }),
        },
        Kind::Date => match v.as_str() {
            Some(s) if is_valid_date(s) => {}
            _ => sink.push_expect("invalid_type", path, || {
                "a date string such as \"2024-01-05\"".to_string()
            }),
        },
        Kind::Color => match v.as_str().and_then(Color::parse) {
            Some(_) => {}
            None => sink.push_expect(
                if v.is_string() {
                    "invalid_color"
                } else {
                    "invalid_type"
                },
                path,
                || "a color such as \"#345\", \"#ffcc00\" or \"rgba(255,204,0,0.5)\"".to_string(),
            ),
        },
        Kind::Enum(values) => match v.as_str() {
            Some(s) if values.iter().any(|x| x.eq_ignore_ascii_case(s)) => {}
            _ => sink.push_expect(
                if v.is_string() {
                    "invalid_enum"
                } else {
                    "invalid_type"
                },
                path,
                || format!("one of {}", values.join(", ")),
            ),
        },
        Kind::Margin => {
            if v.is_number() {
            } else if v.is_object() {
                collect_object(
                    v,
                    &[MARGIN_FIELDS],
                    path,
                    sink,
                    tree_depth,
                    json_depth.saturating_add(1),
                );
            } else {
                sink.push_expect("invalid_type", path, || {
                    "a number or {left, top, right, bottom}".to_string()
                });
            }
        }
        Kind::Scale => {
            const SCALES: &[&str] = &["linear", "log", "log10", "log2"];
            match v {
                serde_json::Value::String(s)
                    if SCALES.iter().any(|x| x.eq_ignore_ascii_case(s)) => {}
                serde_json::Value::String(_) => sink.push_expect("invalid_enum", path, || {
                    "\"linear\", \"log\", \"log2\", \"log10\" or {type, base}".to_string()
                }),
                serde_json::Value::Object(_) => collect_object(
                    v,
                    &[&[
                        f("type", Kind::Enum(&["log", "linear"])),
                        f("base", Kind::Size),
                    ]],
                    path,
                    sink,
                    tree_depth,
                    json_depth.saturating_add(1),
                ),
                _ => sink.push_expect("invalid_type", path, || {
                    "\"linear\", \"log\", \"log2\", \"log10\" or {type, base}".to_string()
                }),
            }
        }
        Kind::XValue => {
            if crate::charts::params::get_x_value(v).is_none() {
                sink.push_expect("invalid_type", path, || {
                    "a number or a date such as \"2024-01-05\" or \"2024-01-05 08:30\"".to_string()
                });
            }
        }
        Kind::XValues => match v.as_array() {
            Some(items)
                if items
                    .iter()
                    .all(|i| i.is_null() || crate::charts::params::get_x_value(i).is_some()) => {}
            _ => sink.push_expect("invalid_type", path, || {
                "an array of numbers or dates such as \"2024-01-05\" (null for a missing value)"
                    .to_string()
            }),
        },
        Kind::MarkValue => match v {
            serde_json::Value::Number(_) => {}
            serde_json::Value::String(s)
                if ["average", "min", "max"]
                    .iter()
                    .any(|x| x.eq_ignore_ascii_case(s)) => {}
            serde_json::Value::String(_) => sink.push_expect("invalid_enum", path, || {
                "a number or one of average, min, max".to_string()
            }),
            _ => sink.push_expect("invalid_type", path, || {
                "a number or one of average, min, max".to_string()
            }),
        },
        Kind::GeoJson => match v {
            serde_json::Value::Object(_) => {}
            serde_json::Value::String(s) => {
                if crate::charts::map_chart::get_geo_json(s).is_none() {
                    sink.push_raw(|| {
                        let registered = crate::charts::map_chart::list_geo_json();
                        let (message, expected) = if registered.is_empty() {
                            (
                                format!(
                                    "unknown map `{s}`; no maps are registered (call register_geo_json or pass a GeoJSON object)"
                                ),
                                "a GeoJSON object or registered map name".to_string(),
                            )
                        } else {
                            let list = registered.join(", ");
                            (format!("unknown map `{s}`; registered maps: {list}"), list)
                        };
                        ValidationIssue {
                            code: "unknown_map",
                            path: format_path(path),
                            message,
                            expected: Some(expected),
                            suggestion: None,
                            line: None,
                            feature: None,
                        }
                    });
                }
            }
            _ => sink.push_expect("invalid_type", path, || {
                "a GeoJSON object or registered map name".to_string()
            }),
        },
        Kind::Array if v.is_array() => {}
        Kind::Array => sink.push_expect("invalid_type", path, || "an array".to_string()),
        Kind::Items(item_kind) => match v.as_array() {
            Some(items) => {
                for (i, item) in items.iter().enumerate() {
                    if sink.is_full() {
                        break;
                    }
                    path.push(PathPart::Index(i));
                    collect_value(
                        item,
                        *item_kind,
                        path,
                        sink,
                        tree_depth,
                        json_depth.saturating_add(1),
                    );
                    path.pop();
                }
            }
            None => sink.push_expect("invalid_type", path, || "an array".to_string()),
        },
        Kind::Tuple(kinds) => match v.as_array() {
            Some(items) if items.len() == kinds.len() => {
                for (i, (item, item_kind)) in items.iter().zip(kinds.iter()).enumerate() {
                    if sink.is_full() {
                        break;
                    }
                    path.push(PathPart::Index(i));
                    collect_value(
                        item,
                        *item_kind,
                        path,
                        sink,
                        tree_depth,
                        json_depth.saturating_add(1),
                    );
                    path.pop();
                }
            }
            _ => sink.push_expect("invalid_type", path, || {
                format!("an array of {} items", kinds.len())
            }),
        },
        Kind::AnyOf(variants) => {
            let matched = variants.iter().any(|&k| {
                let mut probe = IssueSink::Probe { failed: false };
                collect_value(v, k, path, &mut probe, tree_depth, json_depth);
                !probe.is_full()
            });
            if matched {
                return;
            }
            if sink.is_probe() {
                sink.mark_failed();
                return;
            }
            let preferred = if v.is_object() {
                variants.iter().find(|k| matches!(k, Kind::Object(_)))
            } else if v.is_array() {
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
            } else if v.is_string() {
                variants
                    .iter()
                    .find(|k| matches!(k, Kind::Enum(_) | Kind::Date | Kind::Color))
            } else {
                None
            };
            if let Some(branch) = preferred {
                collect_value(v, *branch, path, sink, tree_depth, json_depth);
            } else {
                sink.push_expect("invalid_type", path, || {
                    let mut out = String::new();
                    for (i, k) in variants.iter().enumerate() {
                        if i > 0 {
                            out.push_str(" or ");
                        }
                        out.push_str(match k {
                            Kind::String => "a string",
                            Kind::Number => "a number",
                            Kind::Bool => "true/false",
                            Kind::Null => "null",
                            Kind::NumberArray => "an array of numbers",
                            Kind::Tuple(_) => "a tuple array",
                            Kind::Items(_) => "an array",
                            Kind::Object(_) => "an object",
                            Kind::Enum(_) => "an allowed name",
                            _ => "a valid value",
                        });
                    }
                    out
                });
            }
        }
        Kind::NumberArray => match v.as_array() {
            Some(items) if items.iter().all(|i| i.is_number() || i.is_null()) => {}
            _ => sink.push_expect("invalid_type", path, || {
                "an array of numbers (null for a missing value)".to_string()
            }),
        },
        Kind::StringArray => match v.as_array() {
            Some(items) if items.iter().all(|i| i.is_string()) => {}
            _ => sink.push_expect("invalid_type", path, || "an array of strings".to_string()),
        },
        Kind::ColorArray => match v.as_array() {
            Some(items) => {
                let mut has_bad = false;
                let mut all_strings = true;
                for i in items {
                    if !i.is_null() && i.as_str().and_then(Color::parse).is_none() {
                        has_bad = true;
                        if !i.is_string() {
                            all_strings = false;
                            break;
                        }
                    }
                }
                if has_bad {
                    let code = if all_strings {
                        "invalid_color"
                    } else {
                        "invalid_type"
                    };
                    sink.push_expect(code, path, || {
                        "an array of colors (null keeps the default)".to_string()
                    });
                }
            }
            None => sink.push_expect("invalid_type", path, || {
                "an array of colors (null keeps the default)".to_string()
            }),
        },
        Kind::Object(fields) => collect_object(
            v,
            &[fields],
            path,
            sink,
            tree_depth,
            json_depth.saturating_add(1),
        ),
        Kind::ArrayOf(fields) => collect_array_of(
            v,
            &[fields],
            path,
            sink,
            tree_depth,
            json_depth.saturating_add(1),
        ),
        // Resolved by `collect_object`, which knows the enclosing tables.
        Kind::SelfArray => {}
        Kind::ScalarMap => match v.as_object() {
            Some(map) => {
                for (k, val) in map {
                    if sink.is_full() {
                        break;
                    }
                    let valid_scalar = val.is_string()
                        || val.is_boolean()
                        || val.as_f64().is_some_and(f64::is_finite);
                    if !valid_scalar {
                        path.push(PathPart::Key(k.as_str()));
                        sink.push_raw(|| {
                            let full_path = format_path(path);
                            ValidationIssue {
                                code: "invalid_type",
                                message: format!(
                                    "{full_path} must be a string, number, or boolean"
                                ),
                                path: full_path,
                                expected: Some("a string, number, or boolean".to_string()),
                                suggestion: None,
                                line: None,
                                feature: None,
                            }
                        });
                        path.pop();
                    }
                }
            }
            None => sink.push_expect("invalid_type", path, || {
                "an object mapping variable names to string, number, or boolean values".to_string()
            }),
        },
    }
}

/// The known key closest to `key`, when it is close enough to be a typo.
fn suggest<'a>(tables: &[&'a [Field]], key: &str) -> Option<&'a str> {
    let limit = (key.len() / 3).clamp(1, 3);
    tables
        .iter()
        .flat_map(|t| t.iter())
        .map(|f| (edit_distance(f.name, key), f.name))
        .filter(|(d, _)| *d <= limit)
        .min_by_key(|(d, _)| *d)
        .map(|(_, name)| name)
}

pub(super) fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0; b.len() + 1];
    for (i, ca) in a.iter().enumerate() {
        cur[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            cur[j + 1] = (prev[j + 1] + 1).min(cur[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

/// Validates a parsed JSON options document for `chart_type` without
/// rendering, returning all detected issues (up to 50) in a structured list.
///
/// An empty `Vec` means the document is valid. Returns `Err(Error::Params)`
/// when `chart_type` itself is unknown.
pub fn validate_chart_json(
    chart_type: &str,
    options: &serde_json::Value,
) -> Result<Vec<ValidationIssue>> {
    validate_chart_json_inner(chart_type, options, None)
}

#[allow(dead_code)]
pub(super) fn max_source_bytes_for(chart_type: &str, limits: &RenderLimits) -> Option<usize> {
    match chart_type {
        "mermaid" => Some(limits.max_mermaid_source),
        "dot" => Some(limits.max_dot_source),
        "wavedrom" => Some(limits.max_wavedrom_source),
        "svgbob" => Some(limits.max_svgbob_source),
        "c4" => Some(limits.max_c4_source),
        "dbml" => Some(limits.max_dbml_source),
        "plantuml" => Some(limits.max_plantuml_source),
        "d2" => Some(limits.max_d2_source),
        _ => None,
    }
}

pub(super) fn validate_chart_json_inner(
    chart_type: &str,
    options: &serde_json::Value,
    #[cfg_attr(
        not(any(
            feature = "mermaid",
            feature = "dot",
            feature = "wavedrom",
            feature = "svgbob",
            feature = "c4",
            feature = "dbml",
            feature = "plantuml",
            feature = "d2"
        )),
        allow(unused_variables)
    )]
    limits: Option<&RenderLimits>,
) -> Result<Vec<ValidationIssue>> {
    let meta = chart_schema_meta(chart_type)?;
    let mut issues = Vec::new();
    let mut path = Vec::new();
    with_extra_tables(meta.tables(), &[ENVELOPE_FIELDS], |tables| {
        let mut sink = IssueSink::Collect {
            issues: &mut issues,
            limit: MAX_VALIDATION_ISSUES,
        };
        collect_object(options, tables, &mut path, &mut sink, 0, 0);
    });

    if let Some(obj) = options.as_object() {
        for &req in meta.required {
            if issues.len() >= MAX_VALIDATION_ISSUES {
                break;
            }
            if obj.get(req).is_none_or(|v| v.is_null()) {
                issues.push(ValidationIssue {
                    code: "missing_required",
                    path: req.to_string(),
                    message: format!("missing required field `{req}`"),
                    expected: None,
                    suggestion: None,
                    line: None,
                    feature: None,
                });
            }
        }
    }

    if chart_type == "multi"
        && let Some(children) = options.get("child_charts").and_then(|v| v.as_array())
    {
        for (i, child) in children.iter().enumerate() {
            if issues.len() >= MAX_VALIDATION_ISSUES {
                break;
            }
            path.clear();
            path.push(PathPart::Key("child_charts"));
            path.push(PathPart::Index(i));
            let Some(obj) = child.as_object() else {
                let mut sink = IssueSink::Collect {
                    issues: &mut issues,
                    limit: MAX_VALIDATION_ISSUES,
                };
                collect_object(child, &[], &mut path, &mut sink, 0, 0);
                continue;
            };
            let child_type = match obj.get("type") {
                None | Some(serde_json::Value::Null) => "bar",
                Some(serde_json::Value::String(s)) if s.is_empty() => "bar",
                Some(serde_json::Value::String(s)) => {
                    if !CHILD_CHART_TYPES.contains(&s.as_str()) {
                        path.push(PathPart::Key("type"));
                        let type_path = format_path(&path);
                        let valid = CHILD_CHART_TYPES.join(", ");
                        let feature = if matches!(
                            s.as_str(),
                            "mermaid"
                                | "dot"
                                | "dbml"
                                | "wavedrom"
                                | "svgbob"
                                | "plantuml"
                                | "c4"
                                | "d2"
                        ) {
                            "chart.feature_disabled"
                        } else {
                            "chart.unknown_type"
                        };
                        issues.push(ValidationIssue {
                            code: "invalid_enum",
                            message: format!("field `{type_path}` must be one of {valid}"),
                            path: type_path,
                            expected: Some(valid),
                            suggestion: None,
                            line: None,
                            feature: Some(feature),
                        });
                        continue;
                    }
                    s.as_str()
                }
                Some(_) => {
                    path.push(PathPart::Key("type"));
                    let type_path = format_path(&path);
                    issues.push(ValidationIssue {
                        code: "invalid_type",
                        message: format!("field `{type_path}` must be a string"),
                        path: type_path,
                        expected: Some("a string".to_string()),
                        suggestion: None,
                        line: None,
                        feature: None,
                    });
                    continue;
                }
            };
            let child_meta = chart_schema_meta(child_type)?;
            with_extra_tables(
                child_meta.tables(),
                &[CHILD_CHART_FIELDS, ENVELOPE_FIELDS],
                |child_tables| {
                    let mut sink = IssueSink::Collect {
                        issues: &mut issues,
                        limit: MAX_VALIDATION_ISSUES,
                    };
                    collect_object(child, child_tables, &mut path, &mut sink, 0, 0);
                },
            );
            for &req in child_meta.required {
                if issues.len() >= MAX_VALIDATION_ISSUES {
                    break;
                }
                if obj.get(req).is_none_or(|v| v.is_null()) {
                    path.push(PathPart::Key(req));
                    issues.push(ValidationIssue {
                        code: "missing_required",
                        path: format_path(&path),
                        message: format!("missing required field `{req}`"),
                        expected: None,
                        suggestion: None,
                        line: None,
                        feature: None,
                    });
                    path.pop();
                }
            }
            #[cfg(feature = "mermaid")]
            if child_type == "mermaid"
                && issues.len() < MAX_VALIDATION_ISSUES
                && let Some(src) = obj.get("source").and_then(|v| v.as_str())
                && limits.is_none_or(|lim| src.len() <= lim.max_mermaid_source)
                && let Err(err) = crate::charts::mermaid::mermaid_validate(src)
            {
                path.push(PathPart::Key("source"));
                push_diagram_validation_issue(
                    &mut issues,
                    "mermaid_syntax",
                    format_path(&path),
                    err,
                );
                path.pop();
            }
            #[cfg(feature = "dot")]
            if child_type == "dot"
                && issues.len() < MAX_VALIDATION_ISSUES
                && let Some(src) = obj.get("source").and_then(|v| v.as_str())
                && limits.is_none_or(|lim| src.len() <= lim.max_dot_source)
                && let Err(err) = crate::charts::dot::dot_validate(src)
            {
                path.push(PathPart::Key("source"));
                push_diagram_validation_issue(&mut issues, "dot_syntax", format_path(&path), err);
                path.pop();
            }
            #[cfg(feature = "wavedrom")]
            if child_type == "wavedrom"
                && issues.len() < MAX_VALIDATION_ISSUES
                && let Some(src) = obj.get("source").and_then(|v| v.as_str())
                && limits.is_none_or(|lim| src.len() <= lim.max_wavedrom_source)
                && let Err(err) = crate::charts::wavedrom::wavedrom_validate(src)
            {
                path.push(PathPart::Key("source"));
                push_diagram_validation_issue(
                    &mut issues,
                    "wavedrom_syntax",
                    format_path(&path),
                    err,
                );
                path.pop();
            }
            #[cfg(feature = "svgbob")]
            if child_type == "svgbob"
                && issues.len() < MAX_VALIDATION_ISSUES
                && let Some(src) = obj.get("source").and_then(|v| v.as_str())
                && limits.is_none_or(|lim| src.len() <= lim.max_svgbob_source)
                && let Err(err) = crate::charts::svgbob::svgbob_validate(src)
            {
                path.push(PathPart::Key("source"));
                push_diagram_validation_issue(
                    &mut issues,
                    "svgbob_syntax",
                    format_path(&path),
                    err,
                );
                path.pop();
            }
            #[cfg(feature = "c4")]
            if child_type == "c4"
                && issues.len() < MAX_VALIDATION_ISSUES
                && let Some(src) = obj.get("source").and_then(|v| v.as_str())
                && limits.is_none_or(|lim| src.len() <= lim.max_c4_source)
                && let Err(err) = crate::charts::c4::c4_validate(src)
            {
                path.push(PathPart::Key("source"));
                push_diagram_validation_issue(&mut issues, "c4_syntax", format_path(&path), err);
                path.pop();
            }
            #[cfg(feature = "dbml")]
            if child_type == "dbml"
                && issues.len() < MAX_VALIDATION_ISSUES
                && let Some(src) = obj.get("source").and_then(|v| v.as_str())
                && limits.is_none_or(|lim| src.len() <= lim.max_dbml_source)
                && let Err(err) = crate::charts::dbml::dbml_validate(src)
            {
                path.push(PathPart::Key("source"));
                push_diagram_validation_issue(&mut issues, "dbml_syntax", format_path(&path), err);
                path.pop();
            }
            #[cfg(feature = "plantuml")]
            if child_type == "plantuml"
                && issues.len() < MAX_VALIDATION_ISSUES
                && let Some(src) = obj.get("source").and_then(|v| v.as_str())
                && limits.is_none_or(|lim| src.len() <= lim.max_plantuml_source)
                && let Err(err) = crate::charts::plantuml::plantuml_validate(src)
            {
                path.push(PathPart::Key("source"));
                push_diagram_validation_issue(
                    &mut issues,
                    "plantuml_syntax",
                    format_path(&path),
                    err,
                );
                path.pop();
            }
            if child_type == "sunburst" && issues.len() < MAX_VALIDATION_ISSUES {
                path.push(PathPart::Key("folded"));
                let folded_path = format_path(&path);
                path.pop();
                validate_sunburst_folded(obj, folded_path, &mut issues);
            }
            if child_type == "venn" && issues.len() < MAX_VALIDATION_ISSUES {
                let prefix = format_path(&path);
                validate_venn_object(obj, &prefix, &mut issues);
            }
            #[cfg(feature = "d2")]
            if child_type == "d2"
                && issues.len() < MAX_VALIDATION_ISSUES
                && let Some(src) = obj.get("source").and_then(|v| v.as_str())
                && limits.is_none_or(|lim| src.len() <= lim.max_d2_source)
                && let Err(err) = crate::charts::d2::d2_validate(src)
            {
                path.push(PathPart::Key("source"));
                push_diagram_validation_issue(&mut issues, "d2_syntax", format_path(&path), err);
                path.pop();
            }
        }
    }

    #[cfg(feature = "mermaid")]
    if chart_type == "mermaid"
        && issues.len() < MAX_VALIDATION_ISSUES
        && let Some(src) = options.get("source").and_then(|v| v.as_str())
        && limits.is_none_or(|lim| src.len() <= lim.max_mermaid_source)
        && let Err(err) = crate::charts::mermaid::mermaid_validate(src)
    {
        push_diagram_validation_issue(&mut issues, "mermaid_syntax", "source".to_string(), err);
    }

    #[cfg(feature = "dot")]
    if chart_type == "dot"
        && issues.len() < MAX_VALIDATION_ISSUES
        && let Some(src) = options.get("source").and_then(|v| v.as_str())
        && limits.is_none_or(|lim| src.len() <= lim.max_dot_source)
        && let Err(err) = crate::charts::dot::dot_validate(src)
    {
        push_diagram_validation_issue(&mut issues, "dot_syntax", "source".to_string(), err);
    }

    #[cfg(feature = "wavedrom")]
    if chart_type == "wavedrom"
        && issues.len() < MAX_VALIDATION_ISSUES
        && let Some(src) = options.get("source").and_then(|v| v.as_str())
        && limits.is_none_or(|lim| src.len() <= lim.max_wavedrom_source)
        && let Err(err) = crate::charts::wavedrom::wavedrom_validate(src)
    {
        push_diagram_validation_issue(&mut issues, "wavedrom_syntax", "source".to_string(), err);
    }

    #[cfg(feature = "svgbob")]
    if chart_type == "svgbob"
        && issues.len() < MAX_VALIDATION_ISSUES
        && let Some(src) = options.get("source").and_then(|v| v.as_str())
        && limits.is_none_or(|lim| src.len() <= lim.max_svgbob_source)
        && let Err(err) = crate::charts::svgbob::svgbob_validate(src)
    {
        push_diagram_validation_issue(&mut issues, "svgbob_syntax", "source".to_string(), err);
    }

    #[cfg(feature = "c4")]
    if chart_type == "c4"
        && issues.len() < MAX_VALIDATION_ISSUES
        && let Some(src) = options.get("source").and_then(|v| v.as_str())
        && limits.is_none_or(|lim| src.len() <= lim.max_c4_source)
        && let Err(err) = crate::charts::c4::c4_validate(src)
    {
        push_diagram_validation_issue(&mut issues, "c4_syntax", "source".to_string(), err);
    }

    #[cfg(feature = "dbml")]
    if chart_type == "dbml"
        && issues.len() < MAX_VALIDATION_ISSUES
        && let Some(src) = options.get("source").and_then(|v| v.as_str())
        && limits.is_none_or(|lim| src.len() <= lim.max_dbml_source)
        && let Err(err) = crate::charts::dbml::dbml_validate(src)
    {
        push_diagram_validation_issue(&mut issues, "dbml_syntax", "source".to_string(), err);
    }

    #[cfg(feature = "plantuml")]
    if chart_type == "plantuml"
        && issues.len() < MAX_VALIDATION_ISSUES
        && let Some(src) = options.get("source").and_then(|v| v.as_str())
        && limits.is_none_or(|lim| src.len() <= lim.max_plantuml_source)
        && let Err(err) = crate::charts::plantuml::plantuml_validate(src)
    {
        push_diagram_validation_issue(&mut issues, "plantuml_syntax", "source".to_string(), err);
    }

    if chart_type == "sunburst"
        && issues.len() < MAX_VALIDATION_ISSUES
        && let Some(obj) = options.as_object()
    {
        validate_sunburst_folded(obj, "folded".to_string(), &mut issues);
    }

    if chart_type == "venn"
        && issues.len() < MAX_VALIDATION_ISSUES
        && let Some(obj) = options.as_object()
    {
        validate_venn_object(obj, "", &mut issues);
    }

    #[cfg(feature = "d2")]
    if chart_type == "d2"
        && issues.len() < MAX_VALIDATION_ISSUES
        && let Some(src) = options.get("source").and_then(|v| v.as_str())
        && limits.is_none_or(|lim| src.len() <= lim.max_d2_source)
        && let Err(err) = crate::charts::d2::d2_validate(src)
    {
        push_diagram_validation_issue(&mut issues, "d2_syntax", "source".to_string(), err);
    }

    issues.truncate(MAX_VALIDATION_ISSUES);
    Ok(issues)
}

fn validate_sunburst_folded(
    obj: &serde_json::Map<String, serde_json::Value>,
    folded_path: String,
    issues: &mut Vec<ValidationIssue>,
) {
    let has_folded = obj.get("folded").is_some_and(|v| !v.is_null());
    let has_series_data = obj.get("series_data").is_some_and(|v| !v.is_null());
    if has_folded && has_series_data {
        issues.push(ValidationIssue {
            code: "params",
            path: folded_path,
            message: "sunburst chart cannot specify both `series_data` and `folded`".to_string(),
            expected: Some("either `series_data` or `folded`, not both".to_string()),
            suggestion: Some("provide either `series_data` or `folded`, not both".to_string()),
            line: None,
            feature: None,
        });
        return;
    }
    if let Some(folded) = obj.get("folded").and_then(|v| v.as_str())
        && let Err((line, message)) = crate::charts::sunburst_chart::validate_folded_syntax(folded)
    {
        issues.push(ValidationIssue {
            code: "params",
            path: folded_path,
            message,
            expected: Some("lines formatted as `frame1;frame2 count`".to_string()),
            suggestion: None,
            line,
            feature: None,
        });
    }
}

fn validate_venn_object(
    obj: &serde_json::Map<String, serde_json::Value>,
    prefix: &str,
    issues: &mut Vec<ValidationIssue>,
) {
    let Some(data_val) = obj.get("data") else {
        return;
    };
    let (_, _, venn_issues) = crate::charts::venn_chart::inspect_venn_json(data_val);
    for (subpath, code, message, expected, suggestion) in venn_issues {
        if issues.len() >= MAX_VALIDATION_ISSUES {
            break;
        }
        let path = if prefix.is_empty() {
            subpath
        } else {
            format!("{prefix}.{subpath}")
        };
        issues.push(ValidationIssue {
            code,
            path,
            message,
            expected,
            suggestion,
            line: None,
            feature: None,
        });
    }
}

#[cfg(any(
    feature = "mermaid",
    feature = "dot",
    feature = "dbml",
    feature = "wavedrom",
    feature = "svgbob",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
fn push_diagram_validation_issue(
    issues: &mut Vec<ValidationIssue>,
    code: &'static str,
    path: String,
    err: Error,
) {
    let (lang, inner_code, line, message, suggestion) = match err {
        #[cfg(feature = "mermaid")]
        Error::Mermaid { line, message } => ("mermaid", "mermaid", line, message, None),
        #[cfg(feature = "dot")]
        Error::Dot { line, message } => ("dot", "dot", line, message, None),
        Error::Diagram {
            language,
            code,
            line,
            message,
            suggestion,
        } => (language, code, line, message, suggestion),
        other => ("", other.code(), None, other.to_string(), None),
    };
    let issue_code = if inner_code == "limit_exceeded" {
        "limit_exceeded"
    } else {
        code
    };
    let feature = crate::charts::error_codes::classify_diagram_feature(lang, inner_code, &message);
    issues.push(ValidationIssue {
        code: issue_code,
        path,
        message,
        expected: None,
        suggestion,
        line,
        feature,
    });
}
