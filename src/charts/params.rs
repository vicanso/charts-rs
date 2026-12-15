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

use super::common::{
    AnimationConfig, FontConfig, LineStep, MarkArea, SeriesBand, SketchConfig, TextConfig,
};
use super::{Align, Box, Color, LegendCategory, Series, SeriesCategory, Theme, YAxisConfig};
use crate::{
    AxisScale, MarkLine, MarkLineCategory, MarkPoint, MarkPointCategory, NIL_VALUE, Position,
    Symbol,
};
use std::sync::Arc;

/// Gets bool value from serde json.
pub(crate) fn get_bool_from_value(value: &serde_json::Value, key: &str) -> Option<bool> {
    if let Some(value) = value.get(key)
        && let Some(b) = value.as_bool()
    {
        return Some(b);
    }
    None
}

/// Gets usize value from serde json.
pub(crate) fn get_usize_from_value(value: &serde_json::Value, key: &str) -> Option<usize> {
    if let Some(value) = value.get(key)
        && let Some(u) = value.as_u64()
    {
        return Some(u as usize);
    }
    None
}

/// Gets usize slice value from serde json.
pub(crate) fn get_usize_slice_from_value(
    value: &serde_json::Value,
    key: &str,
) -> Option<Vec<usize>> {
    let values = value.get(key)?.as_array()?;
    let mut list = Vec::with_capacity(values.len());
    for item in values {
        list.push(item.as_u64().unwrap_or(0) as usize);
    }
    Some(list)
}

/// Gets float32 value from serde json.
pub(crate) fn get_f32_from_value(value: &serde_json::Value, key: &str) -> Option<f32> {
    if let Some(value) = value.get(key) {
        if value.is_null() {
            return None;
        }
        if let Some(v) = value.as_f64() {
            return Some(v as f32);
        }
    }
    None
}

/// Gets float32 slice value from serde json, the value can be null.
pub(crate) fn get_f32_slice_from_value_support_nil(
    value: &serde_json::Value,
    key: &str,
) -> Option<Vec<Option<f32>>> {
    let values = value.get(key)?.as_array()?;
    let mut list = Vec::with_capacity(values.len());
    for item in values {
        if item.is_null() {
            list.push(None);
        } else {
            // The legacy sentinel is also treated as a missing point so
            // that callers passing `NIL_VALUE` numerically keep working.
            list.push(match item.as_f64() {
                Some(v) if v as f32 != NIL_VALUE => Some(v as f32),
                Some(_) => None,
                None => Some(0.0),
            });
        }
    }
    Some(list)
}

/// Gets float32 slice value from serde json, the value will set as 0.0 if not float32.
pub(crate) fn get_f32_slice_from_value(value: &serde_json::Value, key: &str) -> Option<Vec<f32>> {
    let values = value.get(key)?.as_array()?;
    let mut list = Vec::with_capacity(values.len());
    for item in values {
        list.push(item.as_f64().map_or(0.0, |v| v as f32));
    }
    Some(list)
}

fn convert_to_align(value: &serde_json::Value) -> Option<Align> {
    let s = value.as_str()?;
    Some(if s.eq_ignore_ascii_case("left") {
        Align::Left
    } else if s.eq_ignore_ascii_case("right") {
        Align::Right
    } else {
        Align::Center
    })
}

/// Gets align slice value from serde json.
pub(crate) fn get_align_slice_from_value(
    value: &serde_json::Value,
    key: &str,
) -> Option<Vec<Align>> {
    if let Some(arr) = value.get(key) {
        if let Some(values) = arr.as_array() {
            let mut align_list = Vec::with_capacity(values.len());
            for item in values.iter() {
                if let Some(align) = convert_to_align(item) {
                    align_list.push(align);
                }
            }
            return Some(align_list);
        }
        return Some(vec![]);
    }
    None
}

/// Gets align value from serde json.
pub(crate) fn get_align_from_value(value: &serde_json::Value, key: &str) -> Option<Align> {
    if let Some(value) = value.get(key) {
        return convert_to_align(value);
    }
    None
}

/// Gets legend category value from serde json.
pub(crate) fn get_legend_category_from_value(
    value: &serde_json::Value,
    key: &str,
) -> Option<LegendCategory> {
    let s = value.get(key)?.as_str()?;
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

/// Gets margin box value from serde json.
pub(crate) fn get_margin_from_value(value: &serde_json::Value, key: &str) -> Option<Box> {
    if let Some(data) = value.get(key) {
        if data.is_null() {
            return None;
        }
        return Some(get_box_from_value(data));
    }
    None
}

fn get_box_from_value(value: &serde_json::Value) -> Box {
    // A bare number applies to all four sides, like `Box::from(f32)`.
    if let Some(v) = value.as_f64() {
        return (v as f32).into();
    }
    Box {
        left: get_f32_from_value(value, "left").unwrap_or_default(),
        top: get_f32_from_value(value, "top").unwrap_or_default(),
        right: get_f32_from_value(value, "right").unwrap_or_default(),
        bottom: get_f32_from_value(value, "bottom").unwrap_or_default(),
    }
}

/// Gets string slice value from serde json.
/// One x value: a number, or a date / date-time string (unix seconds).
/// The flag tells whether it was a time string.
pub(crate) fn get_x_value(value: &serde_json::Value) -> Option<(f64, bool)> {
    if let Some(v) = value.as_f64() {
        return Some((v, false));
    }
    value
        .as_str()
        .and_then(super::x_axis::parse_time)
        .map(|v| (v, true))
}

/// Gets the x values of a continuous axis: numbers, or date / date-time
/// strings (converted to unix seconds). `null` is a missing value. The flag
/// tells whether any value was a time string.
pub(crate) fn get_x_values_from_value(
    value: &serde_json::Value,
    key: &str,
) -> Option<(Vec<f64>, bool)> {
    let values = value.get(key)?.as_array()?;
    let mut has_time = false;
    let mut xs = Vec::with_capacity(values.len());
    for item in values {
        match get_x_value(item) {
            Some((v, is_time)) => {
                has_time |= is_time;
                xs.push(v);
            }
            None => xs.push(f64::NAN),
        }
    }
    Some((xs, has_time))
}

pub(crate) fn get_string_slice_from_value(
    value: &serde_json::Value,
    key: &str,
) -> Option<Vec<String>> {
    let values = value.get(key)?.as_array()?;
    let mut list = Vec::with_capacity(values.len());
    for item in values {
        list.push(item.as_str().unwrap_or_default().to_string());
    }
    Some(list)
}

/// Gets y axis config value from serde json.
pub(crate) fn get_y_axis_config_from_value(t: Arc<Theme>, item: &serde_json::Value) -> YAxisConfig {
    let mut y_config = t.y_axis.clone();
    if let Some(axis_font_size) = get_f32_from_value(item, "axis_font_size") {
        y_config.font.size = axis_font_size;
    }
    if let Some(axis_font_color) = get_color_from_value(item, "axis_font_color") {
        y_config.font.color = axis_font_color;
    }
    if let Some(axis_font_weight) = get_string_from_value(item, "axis_font_weight") {
        y_config.font.weight = Some(axis_font_weight);
    }
    if let Some(axis_stroke_color) = get_color_from_value(item, "axis_stroke_color") {
        y_config.stroke_color = axis_stroke_color;
    }
    if let Some(axis_stroke_width) = get_f32_from_value(item, "axis_stroke_width") {
        y_config.stroke_width = Some(axis_stroke_width);
    }
    if let Some(axis_width) = get_f32_from_value(item, "axis_width") {
        y_config.width = Some(axis_width);
    }
    if let Some(axis_split_number) = get_usize_from_value(item, "axis_split_number") {
        y_config.split_number = axis_split_number;
    }
    if let Some(axis_name_gap) = get_f32_from_value(item, "axis_name_gap") {
        y_config.name_gap = axis_name_gap;
    }
    if let Some(axis_formatter) = get_string_from_value(item, "axis_formatter") {
        y_config.formatter = Some(axis_formatter);
    }
    if let Some(axis_precision) = get_usize_from_value(item, "axis_precision") {
        y_config.precision = Some(axis_precision);
    }
    if let Some(axis_margin) = get_margin_from_value(item, "axis_margin") {
        y_config.margin = Some(axis_margin);
    }
    if let Some(axis_min) = get_f32_from_value(item, "axis_min") {
        y_config.min = Some(axis_min);
    }
    if let Some(axis_max) = get_f32_from_value(item, "axis_max") {
        y_config.max = Some(axis_max);
    }
    if let Some(scale) = get_axis_scale_from_value(item, "axis_scale") {
        y_config.scale = scale;
    }
    if let Some(axis_inverse) = get_bool_from_value(item, "axis_inverse") {
        y_config.inverse = axis_inverse;
    }
    if let Some(axis_title) = get_string_from_value(item, "axis_title") {
        y_config.title = Some(axis_title);
    }
    y_config
}

/// Gets axis scale value from serde json.
/// Accepts a string `"log"` / `"log10"` / `"log2"` / `"linear"`,
/// or an object `{"type": "log", "base": 10}`.
pub(crate) fn get_axis_scale_from_value(value: &serde_json::Value, key: &str) -> Option<AxisScale> {
    let v = value.get(key)?;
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
    // {"type": "log", "base": 2.0}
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

/// Gets y axis config value from serde json.
pub(crate) fn get_y_axis_configs_from_value(
    t: Arc<Theme>,
    value: &serde_json::Value,
    key: &str,
) -> Option<Vec<YAxisConfig>> {
    let values = value.get(key)?.as_array()?;
    let mut configs = Vec::with_capacity(values.len());
    for item in values {
        configs.push(get_y_axis_config_from_value(t.clone(), item));
    }
    Some(configs)
}

/// Gets color value from serde json.
pub(crate) fn get_color_slice_from_value(
    value: &serde_json::Value,
    key: &str,
) -> Option<Vec<Color>> {
    let values = value.get(key)?.as_array()?;
    // Keep positions: a bad entry becomes the transparent default rather
    // than shifting every later color up by one.
    let mut colors = Vec::with_capacity(values.len());
    for item in values {
        colors.push(Color::parse(item.as_str().unwrap_or_default()).unwrap_or_default());
    }
    Some(colors)
}

/// Gets string value from serde json.
pub(crate) fn get_string_from_value(value: &serde_json::Value, key: &str) -> Option<String> {
    if let Some(s) = value.get(key) {
        if s.is_null() {
            return None;
        }
        if let Some(v) = s.as_str() {
            return Some(v.to_string());
        }
    }
    None
}

/// Gets position value from serde json.
pub(crate) fn get_position_from_value(value: &serde_json::Value, key: &str) -> Option<Position> {
    let s = value.get(key)?.as_str()?;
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

/// Gets color value from serde json. An unparsable color string is ignored
/// (the theme default stays in effect) instead of becoming transparent.
pub(crate) fn get_color_from_value(value: &serde_json::Value, key: &str) -> Option<Color> {
    value.get(key)?.as_str().and_then(Color::parse)
}

fn get_series_category_from_value(value: &serde_json::Value, key: &str) -> Option<SeriesCategory> {
    let s = value.get(key)?.as_str()?;
    if s.eq_ignore_ascii_case("line") {
        Some(SeriesCategory::Line)
    } else if s.eq_ignore_ascii_case("bar") {
        Some(SeriesCategory::Bar)
    } else {
        None
    }
}

/// Gets the step of a line series: `start`, `middle` or `end`.
fn get_line_step_from_value(value: &serde_json::Value, key: &str) -> Option<LineStep> {
    let s = value.get(key)?.as_str()?;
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

/// Gets series symbol value from serde json.
/// Accepts `null` (→ None marker), or an object with optional fields:
/// `type` ("circle"|"rect"|"triangle"|"diamond", or "none" for no marker),
/// `size`/`radius`, `color`.
pub(crate) fn get_series_symbol_from_value(value: &serde_json::Value, key: &str) -> Option<Symbol> {
    let v = value.get(key)?;
    if v.is_null() {
        return Some(Symbol::None);
    }
    Some(get_symbol_from_object(v))
}

/// The symbol a JSON object describes: its `type`, `size` / `radius` and
/// `color`.
pub(crate) fn get_symbol_from_object(v: &serde_json::Value) -> Symbol {
    let color = get_color_from_value(v, "color");
    let size = get_f32_from_value(v, "size")
        .or_else(|| get_f32_from_value(v, "radius"))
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

/// Gets the texts written over a chart; `None` where the key is not given.
pub(crate) fn get_texts_from_value(
    value: &serde_json::Value,
    key: &str,
) -> Option<Vec<TextConfig>> {
    let items = value.get(key)?.as_array()?;
    let mut texts = Vec::with_capacity(items.len());
    for item in items {
        let Some(text) = get_string_from_value(item, "text").filter(|text| !text.is_empty()) else {
            continue;
        };
        texts.push(TextConfig {
            text,
            left: get_f32_from_value(item, "left"),
            top: get_f32_from_value(item, "top"),
            right: get_f32_from_value(item, "right"),
            bottom: get_f32_from_value(item, "bottom"),
            font: FontConfig {
                size: get_f32_from_value(item, "font_size").unwrap_or_default(),
                color: get_color_from_value(item, "font_color").unwrap_or_default(),
                weight: get_string_from_value(item, "font_weight"),
            },
            rotate: get_f32_from_value(item, "rotate").unwrap_or_default(),
            reserve: get_bool_from_value(item, "reserve").unwrap_or_default(),
        });
    }
    Some(texts)
}

fn get_mark_lines(value: &serde_json::Value, key: &str) -> Vec<MarkLine> {
    let Some(arr) = value.get(key).and_then(|data| data.as_array()) else {
        return Vec::new();
    };
    let mut mark_lines = Vec::with_capacity(arr.len());
    for item in arr.iter() {
        if let Some(value) = item.get("category") {
            let s = value.as_str().unwrap_or_default();
            let category = if s.eq_ignore_ascii_case("max") {
                MarkLineCategory::Max
            } else if s.eq_ignore_ascii_case("min") {
                MarkLineCategory::Min
            } else if s.eq_ignore_ascii_case("value") {
                MarkLineCategory::Value(get_f32_from_value(item, "value").unwrap_or_default())
            } else {
                MarkLineCategory::Average
            };
            mark_lines.push(MarkLine {
                category,
                color: get_color_from_value(item, "color"),
                stroke_width: get_f32_from_value(item, "stroke_width"),
                stroke_dash_array: get_string_from_value(item, "stroke_dash_array"),
            });
        }
    }
    mark_lines
}

/// One edge of a mark area: a number, or `"average"` / `"min"` / `"max"`.
fn get_mark_value(value: Option<&serde_json::Value>) -> Option<MarkLineCategory> {
    let value = value?;
    if let Some(v) = value.as_f64() {
        return Some(MarkLineCategory::Value(v as f32));
    }
    let s = value.as_str()?;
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

fn get_mark_areas(value: &serde_json::Value, key: &str) -> Vec<MarkArea> {
    let Some(arr) = value.get(key).and_then(|data| data.as_array()) else {
        return Vec::new();
    };
    let mut mark_areas = Vec::with_capacity(arr.len());
    for item in arr.iter() {
        if let (Some(from), Some(to)) = (
            get_mark_value(item.get("from")),
            get_mark_value(item.get("to")),
        ) {
            mark_areas.push(MarkArea {
                from,
                to,
                color: get_color_from_value(item, "color"),
                opacity: get_f32_from_value(item, "opacity"),
            });
        }
    }
    mark_areas
}

fn get_mark_points(value: &serde_json::Value, key: &str) -> Vec<MarkPoint> {
    let Some(arr) = value.get(key).and_then(|data| data.as_array()) else {
        return Vec::new();
    };
    let mut mark_points = Vec::with_capacity(arr.len());
    for item in arr.iter() {
        if let Some(value) = item.get("category") {
            let s = value.as_str().unwrap_or_default();
            let category = if s.eq_ignore_ascii_case("max") {
                MarkPointCategory::Max
            } else if s.eq_ignore_ascii_case("index") {
                // Which point it is is in `index`: without one there
                // is none to mark.
                match get_usize_from_value(item, "index") {
                    Some(index) => MarkPointCategory::Index(index),
                    None => continue,
                }
            } else {
                MarkPointCategory::Min
            };
            mark_points.push(MarkPoint { category });
        }
    }
    mark_points
}

fn get_series_colors_from_value(
    value: &serde_json::Value,
    key: &str,
) -> Option<Vec<Option<Color>>> {
    let arr = value.get(key)?.as_array()?;
    // One slot per entry, so a null or bad value leaves the series
    // color in place instead of shifting the later overrides.
    let mut colors = Vec::with_capacity(arr.len());
    for item in arr {
        colors.push(item.as_str().and_then(Color::parse));
    }
    Some(colors)
}

/// Gets the band of a series: `{"lower": [...], "upper": [...]}`.
fn get_series_band_from_value(value: &serde_json::Value, key: &str) -> Option<SeriesBand> {
    let band = value.get(key)?;
    if band.is_null() {
        return None;
    }
    Some(SeriesBand {
        lower: get_f32_slice_from_value_support_nil(band, "lower").unwrap_or_default(),
        upper: get_f32_slice_from_value_support_nil(band, "upper").unwrap_or_default(),
        stroke_width: get_f32_from_value(band, "stroke_width"),
    })
}

/// Parses `"sketch"` as `Some(None)` (`false`), `Some(Some(cfg))` (`true` or object),
/// or `None` when absent / `null`.
pub(crate) fn get_sketch_from_value(
    value: &serde_json::Value,
    key: &str,
) -> Option<Option<SketchConfig>> {
    let data = value.get(key)?;
    if data.is_null() {
        return None;
    }
    if let Some(enabled) = data.as_bool() {
        return Some(enabled.then(SketchConfig::default));
    }
    let obj = data.as_object()?;
    let mut cfg = SketchConfig::default();
    if let Some(roughness) = obj
        .get("roughness")
        .and_then(|v| v.as_f64())
        .map(|v| (v as f32).max(0.0))
        && roughness.is_finite()
    {
        cfg.roughness = roughness;
    }
    if let Some(seed) = obj.get("seed").and_then(|v| {
        v.as_u64()
            .or_else(|| v.as_i64().filter(|&n| n >= 0).map(|n| n as u64))
    }) {
        cfg.seed = seed;
    }
    if let Some(font_family) = obj
        .get("font_family")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        cfg.font_family = Some(font_family.to_string());
    }
    Some(Some(cfg))
}

/// Parses `"animation"` as `Some(None)` (`false`), `Some(Some(cfg))` (`true` or object),
/// or `None` when absent / `null`. Accepts both R-48 (`duration_ms`, `stagger_ms`,
/// `easing`) and legacy (`duration`, `delay`, `easing`) keys.
pub(crate) fn get_animation_from_value(
    value: &serde_json::Value,
    key: &str,
) -> Option<Option<AnimationConfig>> {
    let data = value.get(key)?;
    if data.is_null() {
        return None;
    }
    if let Some(enabled) = data.as_bool() {
        return Some(enabled.then(AnimationConfig::default));
    }
    let _obj = data.as_object()?;
    let mut cfg = AnimationConfig::default();
    if let Some(d) = get_usize_from_value(data, "duration") {
        cfg.duration = d as u32;
    }
    if let Some(d) = get_usize_from_value(data, "duration_ms") {
        cfg.duration = d as u32;
    }
    if let Some(d) = get_usize_from_value(data, "delay") {
        cfg.delay = d as u32;
    }
    if let Some(d) = get_usize_from_value(data, "stagger_ms") {
        cfg.delay = d as u32;
    }
    if let Some(e) = get_string_from_value(data, "easing") {
        cfg.easing = e;
    }
    Some(Some(cfg))
}

fn get_series_from_value(value: &serde_json::Value) -> Option<Series> {
    let name = get_string_from_value(value, "name").unwrap_or_default();
    // An empty series is kept (it still has a legend entry) rather than
    // silently dropped, which shifted the palette of every later series.
    let data = get_f32_slice_from_value_support_nil(value, "data").unwrap_or_default();
    Some(Series {
        name,
        data,
        index: get_usize_from_value(value, "index"),
        y_axis_index: get_usize_from_value(value, "y_axis_index").unwrap_or_default(),
        label_show: get_bool_from_value(value, "label_show").unwrap_or_default(),
        category: get_series_category_from_value(value, "category"),
        start_index: get_usize_from_value(value, "start_index").unwrap_or_default(),
        mark_lines: get_mark_lines(value, "mark_lines"),
        mark_points: get_mark_points(value, "mark_points"),
        mark_areas: get_mark_areas(value, "mark_areas"),
        colors: get_series_colors_from_value(value, "colors"),
        stroke_dash_array: get_string_from_value(value, "stroke_dash_array"),
        stack: get_string_from_value(value, "stack"),
        smooth: get_bool_from_value(value, "smooth"),
        fill: get_bool_from_value(value, "fill"),
        symbol: get_series_symbol_from_value(value, "symbol"),
        x_values: get_x_values_from_value(value, "x_values").map(|(values, _)| values),
        band: get_series_band_from_value(value, "band"),
        step: get_line_step_from_value(value, "step"),
        error_bar: get_series_band_from_value(value, "error_bar"),
        ring: get_usize_from_value(value, "ring").unwrap_or_default(),
    })
}

/// Gets series list value from serde json.
pub(crate) fn get_series_list_from_value(value: &serde_json::Value) -> Option<Vec<Series>> {
    let arr = value.get("series_list")?.as_array()?;
    let mut series_list = Vec::with_capacity(arr.len());
    for (index, item) in arr.iter().enumerate() {
        if let Some(mut series) = get_series_from_value(item) {
            if series.index.is_none() {
                series.index = Some(index)
            }
            series_list.push(series);
        }
    }
    Some(series_list)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn case_insensitive_enum_getters() {
        let v = json!({
            "align": "LEFT",
            "align_list": ["Right", "CENTER", "unknown"],
            "align_bad": "not_array",
            "legend": "Round_Rect",
            "scale_str": "LOG2",
            "scale_obj": {"type": "LOG", "base": 2.0},
            "pos": "InSiDe",
            "cat": "LINE",
            "step": "Middle",
            "symbol": {"type": "SQUARE", "size": 5.0},
            "mark_lines": [{"category": "MAX"}, {"category": "Value", "value": 42.0}],
            "mark_areas": [{"from": "MIN", "to": "Average"}],
            "mark_points": [{"category": "MAX"}, {"category": "INDEX", "index": 1}],
        });

        assert_eq!(get_align_from_value(&v, "align"), Some(Align::Left));
        assert_eq!(
            get_align_slice_from_value(&v, "align_list"),
            Some(vec![Align::Right, Align::Center, Align::Center])
        );
        assert_eq!(get_align_slice_from_value(&v, "align_bad"), Some(vec![]));
        assert_eq!(get_align_slice_from_value(&v, "missing"), None);

        assert_eq!(
            get_legend_category_from_value(&v, "legend"),
            Some(LegendCategory::RoundRect)
        );
        assert_eq!(
            get_axis_scale_from_value(&v, "scale_str"),
            Some(AxisScale::Log(2.0))
        );
        assert_eq!(
            get_axis_scale_from_value(&v, "scale_obj"),
            Some(AxisScale::Log(2.0))
        );
        assert_eq!(get_position_from_value(&v, "pos"), Some(Position::Inside));
        assert_eq!(
            get_series_category_from_value(&v, "cat"),
            Some(SeriesCategory::Line)
        );
        assert_eq!(get_line_step_from_value(&v, "step"), Some(LineStep::Middle));
        assert_eq!(
            get_symbol_from_object(&v["symbol"]),
            Symbol::Rect(5.0, None)
        );

        let lines = get_mark_lines(&v, "mark_lines");
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].category, MarkLineCategory::Max);
        assert_eq!(lines[1].category, MarkLineCategory::Value(42.0));

        let areas = get_mark_areas(&v, "mark_areas");
        assert_eq!(areas.len(), 1);
        assert_eq!(areas[0].from, MarkLineCategory::Min);
        assert_eq!(areas[0].to, MarkLineCategory::Average);

        let points = get_mark_points(&v, "mark_points");
        assert_eq!(points.len(), 2);
        assert_eq!(points[0].category, MarkPointCategory::Max);
        assert_eq!(points[1].category, MarkPointCategory::Index(1));
    }

    #[test]
    fn slice_getters_preserve_values_and_nils() {
        let v = json!({
            "u": [1, "bad", 3],
            "f": [1.5, "bad", 3.5],
            "fnil": [1.5, null, "bad"],
            "s": ["a", 2, "c"],
        });
        assert_eq!(get_usize_slice_from_value(&v, "u"), Some(vec![1, 0, 3]));
        assert_eq!(get_f32_slice_from_value(&v, "f"), Some(vec![1.5, 0.0, 3.5]));
        assert_eq!(
            get_f32_slice_from_value_support_nil(&v, "fnil"),
            Some(vec![Some(1.5), None, Some(0.0)])
        );
        assert_eq!(
            get_string_slice_from_value(&v, "s"),
            Some(vec!["a".to_string(), String::new(), "c".to_string()])
        );
    }
}
