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

//! Pure scalar/leaf validation, repair, schema emission, and typed decoding
//! helpers for [`super::ValueShape`].

use crate::charts::color::Color;
use crate::charts::common::{
    Align, AxisLabelOverflow, AxisScale, AxisType, LineStep, MarkLineCategory, Position,
    SeriesCategory, Symbol,
};
use crate::charts::component::LegendCategory;
use crate::charts::schema::AppliedFix;
use crate::charts::util::{Box as MarginBox, NIL_VALUE};
use crate::charts::x_axis::parse_time;

use super::{
    DecodeMode, EvalCtx, MAX_COUNT, MAX_INDEX, PathPart, RegistryLookup, ValueShape, format_path,
};
use crate::charts::diag::Diag;
use crate::charts::error_codes::{ErrorCode, FeatureTag};

pub(crate) const ALIGN_VALUES: &[&str] = &["left", "center", "right"];
#[allow(dead_code)]
pub(crate) const POSITION_VALUES: &[&str] = &["left", "right", "top", "bottom", "inside"];
pub(crate) const LEGEND_POSITION_VALUES: &[&str] = &["top", "bottom", "left", "right"];
pub(crate) const LEGEND_CATEGORY_VALUES: &[&str] = &["normal", "rect", "round_rect", "circle"];
pub(crate) const X_AXIS_LABEL_OVERFLOW_VALUES: &[&str] = &["thin", "rotate", "ellipsis"];
pub(crate) const X_AXIS_TYPE_VALUES: &[&str] = &["category", "value", "time"];
pub(crate) const SYMBOL_TYPE_VALUES: &[&str] =
    &["circle", "rect", "square", "triangle", "diamond", "none"];
pub(crate) const SCALE_STRING_VALUES: &[&str] = &["linear", "log", "log10", "log2"];
pub(crate) const MARK_VALUE_ENUMS: &[&str] = &["average", "min", "max"];
pub(crate) const COLOR_PATTERN: &str =
    r"^\s*(#([0-9a-fA-F]{3,4}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})|rgba?\([^)]*\)|[Tt]ransparent)\s*$";

pub(crate) fn is_valid_date(s: &str) -> bool {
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

pub(crate) fn validate_theme_name_str(s: &str, ctx: &mut EvalCtx<'_, '_>) {
    if ctx.registry.has_theme(s) {
        return;
    }
    let registered = ctx.registry.theme_names();
    let list = registered.join(", ");
    let path = ctx.current_path();
    ctx.push_diag(
        Diag::params(
            ErrorCode::UnknownTheme,
            path,
            format!("unknown theme `{s}`; registered themes: {list}"),
        )
        .with_expected(list),
    );
}

pub(crate) fn validate_x_value(v: &serde_json::Value) -> bool {
    parse_x_value(v).is_some()
}

pub(crate) fn check_collection_nesting(
    ctx: &mut EvalCtx<'_, '_>,
    probe: bool,
    tree_depth: usize,
    json_depth: usize,
) -> Option<bool> {
    let lim = crate::charts::limits::active_limits()?;
    let max_nesting = lim.max_nesting_depth;
    let max_json_depth = max_nesting.saturating_mul(2).saturating_add(8);
    if tree_depth > max_nesting || json_depth > max_json_depth {
        if !probe {
            let observed = if tree_depth > max_nesting {
                tree_depth
            } else {
                json_depth
            };
            ctx.push_diag(Diag::runtime_limit(
                "max_nesting_depth",
                FeatureTag::LimitMaxNestingDepth,
                ctx.current_path(),
                format!("nesting depth ({observed}) exceeds max_nesting_depth ({max_nesting})"),
                Some(format!("<= {max_nesting}")),
            ));
        }
        return Some(true);
    }
    None
}

// ── Strict repair helpers ────────────────────────────────────────────────────

pub(crate) fn parse_strict_uint(s: &str) -> Option<u64> {
    let t = s.trim();
    let digits = t.strip_prefix('+').unwrap_or(t);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse::<u64>().ok()
}

pub(crate) fn parse_strict_number(s: &str) -> Option<serde_json::Number> {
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

pub(crate) fn repair_bare_hex_color(s: &str) -> Option<String> {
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

pub(crate) fn canonical_enum_match(values: &[&'static str], raw: &str) -> Option<&'static str> {
    if values.contains(&raw) {
        return None;
    }
    let trimmed = raw.trim();
    values
        .iter()
        .copied()
        .find(|cand| cand.eq_ignore_ascii_case(trimmed))
}

pub(crate) fn repair_theme_name(s: &str, registry: &dyn RegistryLookup) -> Option<String> {
    if registry.has_theme(s) {
        return None;
    }
    let trimmed = s.trim();
    let mut found: Option<String> = None;
    for name in registry.theme_names() {
        if name.eq_ignore_ascii_case(trimmed) {
            if found.is_some() {
                return None;
            }
            found = Some(name);
        }
    }
    found
}

pub(crate) fn push_json_fix(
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

// ── Schema primitives ────────────────────────────────────────────────────────

pub(crate) fn margin_schema() -> serde_json::Value {
    let mut props = serde_json::Map::new();
    for name in ["left", "top", "right", "bottom"] {
        props.insert(
            name.to_string(),
            serde_json::json!({
                "type": "number",
                "description": format!("{name} margin in pixels."),
            }),
        );
    }
    serde_json::json!({
        "oneOf": [
            {"type": "number"},
            {
                "type": "object",
                "properties": props,
                "additionalProperties": false
            }
        ]
    })
}

pub(crate) fn scale_schema() -> serde_json::Value {
    serde_json::json!({
        "oneOf": [
            {"type": "string", "enum": ["linear", "log", "log2", "log10"]},
            {
                "type": "object",
                "properties": {
                    "type": {
                        "type": "string",
                        "enum": ["log", "linear"],
                        "description": "Axis scale type."
                    },
                    "base": {
                        "type": "number",
                        "exclusiveMinimum": 0,
                        "description": "Logarithm base when `type` is \"log\"."
                    }
                },
                "additionalProperties": false
            }
        ]
    })
}

pub(crate) fn validate_leaf_shape<'doc>(
    v: &'doc serde_json::Value,
    shape: ValueShape,
    ctx: &mut EvalCtx<'doc, '_>,
) -> bool {
    let before = ctx.diags.len();
    match shape {
        ValueShape::Number => {
            if !v.is_number() {
                ctx.push_expect(ErrorCode::InvalidType, || "a number".to_string());
            }
        }
        ValueShape::Size => match v.as_f64() {
            Some(n) if n.is_finite() && n > 0.0 => {}
            _ => {
                let code = if v.is_number() {
                    ErrorCode::OutOfRange
                } else {
                    ErrorCode::InvalidType
                };
                ctx.push_expect(code, || "a positive number".to_string());
            }
        },
        ValueShape::NonNegative => match v.as_f64() {
            Some(n) if n.is_finite() && n >= 0.0 => {}
            _ => {
                let code = if v.is_number() {
                    ErrorCode::OutOfRange
                } else {
                    ErrorCode::InvalidType
                };
                ctx.push_expect(code, || "a non-negative number".to_string());
            }
        },
        ValueShape::Uint => {
            if v.as_u64().is_none() {
                let code = if v.is_number() {
                    ErrorCode::OutOfRange
                } else {
                    ErrorCode::InvalidType
                };
                ctx.push_expect(code, || "a non-negative integer".to_string());
            }
        }
        ValueShape::Count => match v.as_u64() {
            Some(n) if n <= MAX_COUNT => {}
            _ => {
                let code = if v.is_number() {
                    ErrorCode::OutOfRange
                } else {
                    ErrorCode::InvalidType
                };
                ctx.push_expect(code, || format!("an integer between 0 and {MAX_COUNT}"));
            }
        },
        ValueShape::Index => match v.as_u64() {
            Some(n) if n <= MAX_INDEX => {}
            _ => {
                let code = if v.is_number() {
                    ErrorCode::OutOfRange
                } else {
                    ErrorCode::InvalidType
                };
                ctx.push_expect(code, || format!("an integer between 0 and {MAX_INDEX}"));
            }
        },
        ValueShape::IntRange(min, max) => match v.as_u64() {
            Some(n) if (min..=max).contains(&n) => {}
            _ => {
                let code = if v.is_number() {
                    ErrorCode::OutOfRange
                } else {
                    ErrorCode::InvalidType
                };
                ctx.push_expect(code, || format!("an integer between {min} and {max}"));
            }
        },
        ValueShape::NumberRange(min, max) => match v.as_f64() {
            Some(n) if n.is_finite() && (min..=max).contains(&n) => {}
            _ => {
                let code = if v.is_number() {
                    ErrorCode::OutOfRange
                } else {
                    ErrorCode::InvalidType
                };
                ctx.push_expect(code, || format!("a number between {min} and {max}"));
            }
        },
        ValueShape::Bool => {
            if !v.is_boolean() {
                ctx.push_expect(ErrorCode::InvalidType, || "true or false".to_string());
            }
        }
        ValueShape::Null => {
            if !v.is_null() {
                ctx.push_expect(ErrorCode::InvalidType, || "null".to_string());
            }
        }
        ValueShape::String => {
            if !v.is_string() {
                ctx.push_expect(ErrorCode::InvalidType, || "a string".to_string());
            }
        }
        ValueShape::ThemeName => match v.as_str() {
            Some(s) => validate_theme_name_str(s, ctx),
            None => ctx.push_expect(ErrorCode::InvalidType, || "a string".to_string()),
        },
        ValueShape::Date => match v.as_str() {
            Some(s) if is_valid_date(s) => {}
            _ => ctx.push_expect(ErrorCode::InvalidType, || {
                "a date string such as \"2024-01-05\"".to_string()
            }),
        },
        ValueShape::Color => match v.as_str().and_then(Color::parse) {
            Some(_) => {}
            None => {
                let code = if v.is_string() {
                    ErrorCode::InvalidColor
                } else {
                    ErrorCode::InvalidType
                };
                ctx.push_expect(code, || {
                    "a color such as \"#345\", \"#ffcc00\" or \"rgba(255,204,0,0.5)\"".to_string()
                });
            }
        },
        ValueShape::Enum(values) => match v.as_str() {
            Some(s) if values.iter().any(|x| x.eq_ignore_ascii_case(s)) => {}
            _ => {
                let code = if v.is_string() {
                    ErrorCode::InvalidEnum
                } else {
                    ErrorCode::InvalidType
                };
                ctx.push_expect(code, || format!("one of {}", values.join(", ")));
            }
        },
        ValueShape::XValue => {
            if !validate_x_value(v) {
                ctx.push_expect(ErrorCode::InvalidType, || {
                    "a number or a date such as \"2024-01-05\" or \"2024-01-05 08:30\"".to_string()
                });
            }
        }
        ValueShape::XValues => match v.as_array() {
            Some(items) if items.iter().all(|i| i.is_null() || validate_x_value(i)) => {}
            _ => ctx.push_expect(ErrorCode::InvalidType, || {
                "an array of numbers or dates such as \"2024-01-05\" (null for a missing value)"
                    .to_string()
            }),
        },
        ValueShape::MarkValue => match v {
            serde_json::Value::Number(_) => {}
            serde_json::Value::String(s)
                if MARK_VALUE_ENUMS.iter().any(|x| x.eq_ignore_ascii_case(s)) => {}
            serde_json::Value::String(_) => ctx.push_expect(ErrorCode::InvalidEnum, || {
                "a number or one of average, min, max".to_string()
            }),
            _ => ctx.push_expect(ErrorCode::InvalidType, || {
                "a number or one of average, min, max".to_string()
            }),
        },
        ValueShape::GeoJson => match v {
            serde_json::Value::Object(_) => {}
            serde_json::Value::String(s) => {
                if !ctx.registry.has_geo_json(s) {
                    let registered = ctx.registry.geo_json_names();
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
                    let path = ctx.current_path();
                    ctx.push_diag(
                        Diag::params(ErrorCode::UnknownMap, path, message).with_expected(expected),
                    );
                }
            }
            _ => ctx.push_expect(ErrorCode::InvalidType, || {
                "a GeoJSON object or registered map name".to_string()
            }),
        },
        ValueShape::Array | ValueShape::ChildCharts => {
            if !v.is_array() {
                ctx.push_expect(ErrorCode::InvalidType, || "an array".to_string());
            }
        }
        ValueShape::NumberArray => match v.as_array() {
            Some(items) if items.iter().all(|i| i.is_number() || i.is_null()) => {}
            _ => ctx.push_expect(ErrorCode::InvalidType, || {
                "an array of numbers (null for a missing value)".to_string()
            }),
        },
        ValueShape::StringArray => match v.as_array() {
            Some(items) if items.iter().all(|i| i.is_string()) => {}
            _ => ctx.push_expect(ErrorCode::InvalidType, || "an array of strings".to_string()),
        },
        ValueShape::ColorArray => match v.as_array() {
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
                        ErrorCode::InvalidColor
                    } else {
                        ErrorCode::InvalidType
                    };
                    ctx.push_expect(code, || {
                        "an array of colors (null keeps the default)".to_string()
                    });
                }
            }
            None => ctx.push_expect(ErrorCode::InvalidType, || {
                "an array of colors (null keeps the default)".to_string()
            }),
        },
        ValueShape::ScalarMap => match v.as_object() {
            Some(map) => {
                for (k, val) in map {
                    if ctx.is_full() {
                        break;
                    }
                    let valid_scalar = val.is_string()
                        || val.is_boolean()
                        || val.as_f64().is_some_and(f64::is_finite);
                    if !valid_scalar {
                        ctx.path.push(PathPart::Key(k.as_str()));
                        let full_path = ctx.current_path();
                        ctx.push_diag(
                            Diag::params(
                                ErrorCode::InvalidType,
                                full_path.clone(),
                                format!("{full_path} must be a string, number, or boolean"),
                            )
                            .with_expected("a string, number, or boolean"),
                        );
                        ctx.path.pop();
                        if ctx.mode == DecodeMode::FailFast {
                            break;
                        }
                    }
                }
            }
            None => ctx.push_expect(ErrorCode::InvalidType, || {
                "an object mapping variable names to string, number, or boolean values".to_string()
            }),
        },
        _ => unreachable!("handled by engine"),
    }
    ctx.diags.len() == before
}

// ── Typed scalar value parsers ───────────────────────────────────────────────

#[inline]
#[allow(dead_code)]
pub(crate) fn parse_bool(v: &serde_json::Value) -> Option<bool> {
    v.as_bool()
}

#[inline]
#[allow(dead_code)]
pub(crate) fn parse_usize(v: &serde_json::Value) -> Option<usize> {
    v.as_u64().map(|u| u as usize)
}

#[inline]
#[allow(dead_code)]
pub(crate) fn parse_f32(v: &serde_json::Value) -> Option<f32> {
    if v.is_null() {
        return None;
    }
    v.as_f64().map(|x| x as f32)
}

#[inline]
#[allow(dead_code)]
pub(crate) fn parse_string(v: &serde_json::Value) -> Option<String> {
    v.as_str().map(str::to_string)
}

#[allow(dead_code)]
pub(crate) fn parse_enum_string(values: &[&'static str], v: &serde_json::Value) -> Option<String> {
    let s = v.as_str()?;
    let trimmed = s.trim();
    values
        .iter()
        .copied()
        .find(|cand| cand.eq_ignore_ascii_case(trimmed))
        .map(str::to_string)
}

#[inline]
#[allow(dead_code)]
pub(crate) fn parse_color(v: &serde_json::Value) -> Option<Color> {
    v.as_str().and_then(Color::parse)
}

#[allow(dead_code)]
pub(crate) fn parse_f32_slice_nil(v: &serde_json::Value) -> Option<Vec<Option<f32>>> {
    let values = v.as_array()?;
    let mut list = Vec::with_capacity(values.len());
    for item in values {
        if item.is_null() {
            list.push(None);
        } else {
            list.push(match item.as_f64() {
                Some(n) if n as f32 != NIL_VALUE => Some(n as f32),
                Some(_) => None,
                None => Some(0.0),
            });
        }
    }
    Some(list)
}

#[allow(dead_code)]
pub(crate) fn parse_f32_slice(v: &serde_json::Value) -> Option<Vec<f32>> {
    let values = v.as_array()?;
    let mut list = Vec::with_capacity(values.len());
    for item in values {
        list.push(item.as_f64().map_or(0.0, |n| n as f32));
    }
    Some(list)
}

#[allow(dead_code)]
pub(crate) fn parse_usize_slice(v: &serde_json::Value) -> Option<Vec<usize>> {
    let values = v.as_array()?;
    let mut list = Vec::with_capacity(values.len());
    for item in values {
        list.push(item.as_u64().unwrap_or(0) as usize);
    }
    Some(list)
}

#[allow(dead_code)]
pub(crate) fn parse_string_slice(v: &serde_json::Value) -> Option<Vec<String>> {
    let values = v.as_array()?;
    let mut list = Vec::with_capacity(values.len());
    for item in values {
        list.push(item.as_str().unwrap_or_default().to_string());
    }
    Some(list)
}

#[allow(dead_code)]
pub(crate) fn parse_color_slice_opt(v: &serde_json::Value) -> Option<Vec<Option<Color>>> {
    let arr = v.as_array()?;
    let mut colors = Vec::with_capacity(arr.len());
    for item in arr {
        colors.push(item.as_str().and_then(Color::parse));
    }
    Some(colors)
}

#[allow(dead_code)]
pub(crate) fn parse_color_slice(v: &serde_json::Value) -> Option<Vec<Color>> {
    let arr = v.as_array()?;
    let mut colors = Vec::with_capacity(arr.len());
    for item in arr {
        colors.push(item.as_str().and_then(Color::parse).unwrap_or_default());
    }
    Some(colors)
}

#[allow(dead_code)]
pub(crate) fn parse_align(v: &serde_json::Value) -> Option<Align> {
    let s = v.as_str()?;
    Some(if s.eq_ignore_ascii_case("left") {
        Align::Left
    } else if s.eq_ignore_ascii_case("right") {
        Align::Right
    } else {
        Align::Center
    })
}

#[allow(dead_code)]
pub(crate) fn parse_align_slice(v: &serde_json::Value) -> Option<Vec<Align>> {
    if let Some(values) = v.as_array() {
        let mut align_list = Vec::with_capacity(values.len());
        for item in values {
            if let Some(align) = parse_align(item) {
                align_list.push(align);
            }
        }
        return Some(align_list);
    }
    Some(Vec::new())
}

#[allow(dead_code)]
pub(crate) fn parse_position(v: &serde_json::Value) -> Option<Position> {
    let s = v.as_str()?;
    Some(if s.eq_ignore_ascii_case("inside") {
        Position::Inside
    } else if s.eq_ignore_ascii_case("top") {
        Position::Top
    } else if s.eq_ignore_ascii_case("right") {
        Position::Right
    } else if s.eq_ignore_ascii_case("bottom") {
        Position::Bottom
    } else {
        Position::Left
    })
}

#[allow(dead_code)]
pub(crate) fn parse_legend_category(v: &serde_json::Value) -> Option<LegendCategory> {
    let s = v.as_str()?;
    Some(if s.eq_ignore_ascii_case("rect") {
        LegendCategory::Rect
    } else if s.eq_ignore_ascii_case("round_rect") {
        LegendCategory::RoundRect
    } else if s.eq_ignore_ascii_case("circle") {
        LegendCategory::Circle
    } else {
        LegendCategory::Normal
    })
}

#[allow(dead_code)]
pub(crate) fn parse_axis_label_overflow(v: &serde_json::Value) -> Option<AxisLabelOverflow> {
    let s = v.as_str()?;
    Some(if s.eq_ignore_ascii_case("rotate") {
        AxisLabelOverflow::Rotate
    } else if s.eq_ignore_ascii_case("ellipsis") {
        AxisLabelOverflow::Ellipsis
    } else {
        AxisLabelOverflow::Thin
    })
}

#[allow(dead_code)]
pub(crate) fn parse_axis_type(v: &serde_json::Value) -> Option<AxisType> {
    let s = v.as_str()?;
    Some(if s.eq_ignore_ascii_case("value") {
        AxisType::Value
    } else if s.eq_ignore_ascii_case("time") {
        AxisType::Time
    } else {
        AxisType::Category
    })
}

#[allow(dead_code)]
pub(crate) fn parse_series_category(v: &serde_json::Value) -> Option<SeriesCategory> {
    let s = v.as_str()?;
    if s.eq_ignore_ascii_case("line") {
        Some(SeriesCategory::Line)
    } else if s.eq_ignore_ascii_case("bar") {
        Some(SeriesCategory::Bar)
    } else {
        None
    }
}

#[allow(dead_code)]
pub(crate) fn parse_line_step(v: &serde_json::Value) -> Option<LineStep> {
    let s = v.as_str()?;
    if s.eq_ignore_ascii_case("start") {
        Some(LineStep::Start)
    } else if s.eq_ignore_ascii_case("middle") {
        Some(LineStep::Middle)
    } else if s.eq_ignore_ascii_case("end") {
        Some(LineStep::End)
    } else {
        None
    }
}

#[allow(dead_code)]
pub(crate) fn parse_margin(v: &serde_json::Value) -> Option<MarginBox> {
    if v.is_null() {
        return None;
    }
    if let Some(n) = v.as_f64() {
        return Some((n as f32).into());
    }
    Some(MarginBox {
        left: v.get("left").and_then(parse_f32).unwrap_or_default(),
        top: v.get("top").and_then(parse_f32).unwrap_or_default(),
        right: v.get("right").and_then(parse_f32).unwrap_or_default(),
        bottom: v.get("bottom").and_then(parse_f32).unwrap_or_default(),
    })
}

#[allow(dead_code)]
pub(crate) fn parse_axis_scale(v: &serde_json::Value) -> Option<AxisScale> {
    if v.is_null() {
        return None;
    }
    if let Some(s) = v.as_str() {
        return Some(
            if s.eq_ignore_ascii_case("log") || s.eq_ignore_ascii_case("log10") {
                AxisScale::Log(10.0)
            } else if s.eq_ignore_ascii_case("log2") {
                AxisScale::Log(2.0)
            } else {
                AxisScale::Linear
            },
        );
    }
    if v.is_object()
        && v.get("type")
            .and_then(|t| t.as_str())
            .is_some_and(|t| t.eq_ignore_ascii_case("log"))
    {
        let base = v.get("base").and_then(|b| b.as_f64()).unwrap_or(10.0) as f32;
        return Some(AxisScale::Log(base));
    }
    None
}

#[allow(dead_code)]
pub(crate) fn parse_x_value(v: &serde_json::Value) -> Option<(f64, bool)> {
    if let Some(n) = v.as_f64() {
        return Some((n, false));
    }
    v.as_str().and_then(parse_time).map(|n| (n, true))
}

#[allow(dead_code)]
pub(crate) fn parse_x_values(v: &serde_json::Value) -> Option<(Vec<f64>, bool)> {
    let values = v.as_array()?;
    let mut has_time = false;
    let mut xs = Vec::with_capacity(values.len());
    for item in values {
        match parse_x_value(item) {
            Some((val, is_time)) => {
                has_time |= is_time;
                xs.push(val);
            }
            None => xs.push(f64::NAN),
        }
    }
    Some((xs, has_time))
}

#[allow(dead_code)]
pub(crate) fn parse_mark_value(v: &serde_json::Value) -> Option<MarkLineCategory> {
    if let Some(n) = v.as_f64() {
        return Some(MarkLineCategory::Value(n as f32));
    }
    let s = v.as_str()?;
    if s.eq_ignore_ascii_case("max") {
        Some(MarkLineCategory::Max)
    } else if s.eq_ignore_ascii_case("min") {
        Some(MarkLineCategory::Min)
    } else if s.eq_ignore_ascii_case("average") {
        Some(MarkLineCategory::Average)
    } else {
        None
    }
}

#[allow(dead_code)]
pub(crate) fn parse_symbol_object(v: &serde_json::Value) -> Symbol {
    let color = v.get("color").and_then(parse_color);
    let size = v
        .get("size")
        .and_then(parse_f32)
        .or_else(|| v.get("radius").and_then(parse_f32))
        .unwrap_or(3.0);
    let symbol_type = v.get("type").and_then(|t| t.as_str()).unwrap_or("circle");
    if symbol_type.eq_ignore_ascii_case("none") {
        Symbol::None
    } else if symbol_type.eq_ignore_ascii_case("rect") || symbol_type.eq_ignore_ascii_case("square")
    {
        Symbol::Rect(size, color)
    } else if symbol_type.eq_ignore_ascii_case("triangle") {
        Symbol::Triangle(size, color)
    } else if symbol_type.eq_ignore_ascii_case("diamond") {
        Symbol::Diamond(size, color)
    } else {
        Symbol::Circle(size, color)
    }
}
