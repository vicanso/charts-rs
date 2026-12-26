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

//! Shared option specs for [`ChartBase`], `Series`, `YAxisConfig`, inline
//! themes, envelopes, and `TreeNode`.

use std::sync::Arc;

use super::{
    ChartId, DefaultMeta, EssentialMask, EvalCtx, NullPolicy, ValueShape, engine, scalars,
};
use crate::charts::adaptive;
use crate::charts::base::ChartBase;
use crate::charts::color::Color;
use crate::charts::common::{
    AnimationConfig, AxisType, MarkArea, MarkLine, MarkLineCategory, MarkPoint, MarkPointCategory,
    Series, SeriesBand, SketchConfig, Symbol, TextConfig, YAxisConfig,
};
use crate::charts::diag::Diag;
use crate::charts::error_codes::ErrorCode;
use crate::charts::theme::Theme;
use crate::charts::util::MAX_AXIS_PRECISION;

pub(crate) const ANIMATION_VARIANTS: &[ValueShape] =
    &[ValueShape::Bool, ValueShape::Object(&ANIMATION_SPEC.meta)];
pub(crate) const SKETCH_VARIANTS: &[ValueShape] =
    &[ValueShape::Bool, ValueShape::Object(&SKETCH_SPEC.meta)];

const Y_AXIS_ESSENTIAL_ALL: EssentialMask = EssentialMask::only(&[ChartId::Bar, ChartId::Line]);
const Y_AXIS_TITLE_ESSENTIAL: EssentialMask =
    EssentialMask::only(&[ChartId::Bar, ChartId::Line, ChartId::Scatter]);

const SERIES_COMMON_ESSENTIAL: EssentialMask = EssentialMask::only(&[
    ChartId::Bar,
    ChartId::Candlestick,
    ChartId::Funnel,
    ChartId::Gauge,
    ChartId::Histogram,
    ChartId::HorizontalBar,
    ChartId::Line,
    ChartId::Parallel,
    ChartId::Pie,
    ChartId::PolarBar,
    ChartId::Radar,
    ChartId::Scatter,
    ChartId::ThemeRiver,
]);

define_meta_object! {
    pub(crate) static ENVELOPE_META: ObjectMeta {
        doc_section: "",
        fields: [
            "type" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE,
            "quality" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE,
        ]
    }
}

define_meta_object! {
    pub(crate) static MARGIN_META: ObjectMeta {
        doc_section: "",
        fields: [
            "left" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE,
            "top" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE,
            "right" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE,
            "bottom" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE,
        ]
    }
}

define_meta_object! {
    pub(crate) static SCALE_OBJ_META: ObjectMeta {
        doc_section: "",
        fields: [
            "type" => ValueShape::Enum(&["log", "linear"]), default = DefaultMeta::None, essential = EssentialMask::NONE,
            "base" => ValueShape::Size, default = DefaultMeta::None, essential = EssentialMask::NONE,
        ]
    }
}

define_meta_object! {
    pub(crate) static CHILD_CHART_EXTRA_META: ObjectMeta {
        doc_section: "child_charts",
        fields: [
            "type" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE,
            "x" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE,
            "y" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE,
            "col_span" => ValueShape::Count, default = DefaultMeta::Int(1), essential = EssentialMask::NONE,
            "row_span" => ValueShape::Count, default = DefaultMeta::Int(1), essential = EssentialMask::NONE,
        ]
    }
}

define_meta_object! {
    pub(crate) static TREE_NODE_META: ObjectMeta {
        doc_section: "series_data",
        schema_def: "tree_node",
        fields: [
            "name" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE,
            "value" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE,
            "color" => ValueShape::Color, default = DefaultMeta::None, essential = EssentialMask::NONE,
            "children" => ValueShape::SelfArray, default = DefaultMeta::None, essential = EssentialMask::NONE,
        ]
    }
}

#[derive(Default)]
pub(crate) struct SymbolDecode {
    pub(crate) kind: Option<String>,
    pub(crate) size: Option<f32>,
    pub(crate) radius: Option<f32>,
    pub(crate) color: Option<Color>,
}

impl SymbolDecode {
    pub(crate) fn into_symbol(self) -> Symbol {
        let size = self.size.or(self.radius).unwrap_or(3.0);
        let ty = self.kind.as_deref().unwrap_or("circle");
        if ty.eq_ignore_ascii_case("none") {
            Symbol::None
        } else if ty.eq_ignore_ascii_case("rect") || ty.eq_ignore_ascii_case("square") {
            Symbol::Rect(size, self.color)
        } else if ty.eq_ignore_ascii_case("triangle") {
            Symbol::Triangle(size, self.color)
        } else if ty.eq_ignore_ascii_case("diamond") {
            Symbol::Diamond(size, self.color)
        } else {
            Symbol::Circle(size, self.color)
        }
    }
}

define_object_spec! {
    pub(crate) static SYMBOL_SPEC: ObjectSpec<SymbolDecode> {
        doc_section: "series_list.symbol",
        doc_fallback: ("base", "series_list.symbol"),
        fields: [
            "type" => ValueShape::Enum(scalars::SYMBOL_TYPE_VALUES),
                default = DefaultMeta::None,
                essential = EssentialMask::NONE
                => |t, v, _| { t.kind = scalars::parse_string(v); },
            "size" => ValueShape::Number,
                default = DefaultMeta::None,
                essential = EssentialMask::NONE
                => |t, v, _| { t.size = scalars::parse_f32(v); },
            "radius" => ValueShape::Number,
                default = DefaultMeta::None,
                essential = EssentialMask::NONE
                => |t, v, _| { t.radius = scalars::parse_f32(v); },
            "color" => ValueShape::Color,
                default = DefaultMeta::None,
                essential = EssentialMask::NONE
                => |t, v, _| { t.color = scalars::parse_color(v); },
        ]
    }
}

pub(crate) fn decode_symbol_opt<'doc>(
    v: &'doc serde_json::Value,
    ctx: &mut EvalCtx<'doc, '_>,
) -> Option<Symbol> {
    if v.is_null() {
        return Some(Symbol::None);
    }
    let mut dec = SymbolDecode::default();
    if engine::evaluate_object(&SYMBOL_SPEC, &mut dec, v, ctx, 0) {
        Some(dec.into_symbol())
    } else {
        None
    }
}

#[derive(Default)]
struct MarkLineDecode {
    category: Option<MarkLineCategory>,
    value: Option<f32>,
    color: Option<Color>,
    stroke_width: Option<f32>,
    stroke_dash_array: Option<String>,
}

define_object_spec! {
    static MARK_LINE_SPEC: ObjectSpec<MarkLineDecode> {
        doc_section: "series_list.mark_lines",
        fields: [
            "category" => ValueShape::Enum(&["average", "min", "max", "value"]),
                default = DefaultMeta::None,
                essential = EssentialMask::NONE
                => |t, v, _| {
                    if let Some(s) = v.as_str() {
                        t.category = Some(if s.eq_ignore_ascii_case("max") {
                            MarkLineCategory::Max
                        } else if s.eq_ignore_ascii_case("min") {
                            MarkLineCategory::Min
                        } else if s.eq_ignore_ascii_case("value") {
                            MarkLineCategory::Value(0.0)
                        } else {
                            MarkLineCategory::Average
                        });
                    }
                },
            "value" => ValueShape::Number,
                default = DefaultMeta::None,
                essential = EssentialMask::NONE
                => |t, v, _| { t.value = scalars::parse_f32(v); },
            "color" => ValueShape::Color,
                default = DefaultMeta::None,
                essential = EssentialMask::NONE
                => |t, v, _| { t.color = scalars::parse_color(v); },
            "stroke_width" => ValueShape::Number,
                default = DefaultMeta::Int(1),
                essential = EssentialMask::NONE
                => |t, v, _| { t.stroke_width = scalars::parse_f32(v); },
            "stroke_dash_array" => ValueShape::String,
                default = DefaultMeta::Str("4,2"),
                essential = EssentialMask::NONE
                => |t, v, _| { t.stroke_dash_array = scalars::parse_string(v); },
        ]
    }
}

#[derive(Default)]
struct MarkPointDecode {
    raw_category: Option<String>,
    index: Option<usize>,
}

define_object_spec! {
    static MARK_POINT_SPEC: ObjectSpec<MarkPointDecode> {
        doc_section: "series_list.mark_points",
        fields: [
            "category" => ValueShape::Enum(&["min", "max", "index"]),
                default = DefaultMeta::None,
                essential = EssentialMask::NONE
                => |t, v, _| { t.raw_category = scalars::parse_string(v); },
            "index" => ValueShape::Index,
                default = DefaultMeta::None,
                essential = EssentialMask::NONE
                => |t, v, _| { t.index = scalars::parse_usize(v); },
        ]
    }
}

#[derive(Default)]
struct MarkAreaDecode {
    from: Option<MarkLineCategory>,
    to: Option<MarkLineCategory>,
    color: Option<Color>,
    opacity: Option<f32>,
}

define_object_spec! {
    static MARK_AREA_SPEC: ObjectSpec<MarkAreaDecode> {
        doc_section: "series_list.mark_areas",
        fields: [
            "from" => ValueShape::MarkValue,
                default = DefaultMeta::None,
                essential = EssentialMask::NONE
                => |t, v, _| { t.from = scalars::parse_mark_value(v); },
            "to" => ValueShape::MarkValue,
                default = DefaultMeta::None,
                essential = EssentialMask::NONE
                => |t, v, _| { t.to = scalars::parse_mark_value(v); },
            "color" => ValueShape::Color,
                default = DefaultMeta::None,
                essential = EssentialMask::NONE
                => |t, v, _| { t.color = scalars::parse_color(v); },
            "opacity" => ValueShape::Number,
                default = DefaultMeta::Float(0.16),
                essential = EssentialMask::NONE
                => |t, v, _| { t.opacity = scalars::parse_f32(v); },
        ]
    }
}

define_object_spec! {
    static BAND_SPEC: ObjectSpec<SeriesBand> {
        doc_section: "series_list.band",
        fields: [
            "lower" => ValueShape::NumberArray,
                default = DefaultMeta::None,
                essential = EssentialMask::NONE
                => |t, v, _| {
                    if let Some(vals) = scalars::parse_f32_slice_nil(v) {
                        t.lower = vals;
                    }
                },
            "upper" => ValueShape::NumberArray,
                default = DefaultMeta::None,
                essential = EssentialMask::NONE
                => |t, v, _| {
                    if let Some(vals) = scalars::parse_f32_slice_nil(v) {
                        t.upper = vals;
                    }
                },
        ]
    }
}

define_object_spec! {
    static ERROR_BAR_SPEC: ObjectSpec<SeriesBand> {
        doc_section: "series_list.error_bar",
        fields: [
            "lower" => ValueShape::NumberArray,
                default = DefaultMeta::None,
                essential = EssentialMask::NONE
                => |t, v, _| {
                    if let Some(vals) = scalars::parse_f32_slice_nil(v) {
                        t.lower = vals;
                    }
                },
            "upper" => ValueShape::NumberArray,
                default = DefaultMeta::None,
                essential = EssentialMask::NONE
                => |t, v, _| {
                    if let Some(vals) = scalars::parse_f32_slice_nil(v) {
                        t.upper = vals;
                    }
                },
            "stroke_width" => ValueShape::Number,
                default = DefaultMeta::Float(1.5),
                essential = EssentialMask::NONE
                => |t, v, _| { t.stroke_width = scalars::parse_f32(v); },
        ]
    }
}

define_object_spec! {
    pub(crate) static TEXT_SPEC: ObjectSpec<TextConfig> {
        doc_section: "texts",
        fields: [
            "text" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(s) = scalars::parse_string(v) { t.text = s; } },
            "left" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.left = scalars::parse_f32(v); },
            "top" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.top = scalars::parse_f32(v); },
            "right" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.right = scalars::parse_f32(v); },
            "bottom" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.bottom = scalars::parse_f32(v); },
            "font_size" => ValueShape::Number, default = DefaultMeta::Int(12), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.font.size = n; } },
            "font_color" => ValueShape::Color, default = DefaultMeta::Theme, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.font.color = c; } },
            "font_weight" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.font.weight = scalars::parse_string(v); },
            "rotate" => ValueShape::Number, default = DefaultMeta::Int(0), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.rotate = n; } },
            "reserve" => ValueShape::Bool, default = DefaultMeta::Bool(false), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(b) = scalars::parse_bool(v) { t.reserve = b; } },
        ]
    }
}

pub(crate) fn decode_texts<'doc>(
    v: &'doc serde_json::Value,
    ctx: &mut EvalCtx<'doc, '_>,
) -> Option<Vec<TextConfig>> {
    let items = engine::evaluate_array_of(&TEXT_SPEC, TextConfig::default, v, ctx)?;
    Some(items.into_iter().filter(|t| !t.text.is_empty()).collect())
}

define_object_spec! {
    pub(crate) static ANIMATION_SPEC: ObjectSpec<AnimationConfig> {
        doc_section: "animation",
        fields: [
            "duration_ms" => ValueShape::Uint, default = DefaultMeta::Int(600), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(d) = scalars::parse_usize(v) { t.duration = d as u32; } },
            "stagger_ms" => ValueShape::Uint, default = DefaultMeta::Int(30), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(d) = scalars::parse_usize(v) { t.delay = d as u32; } },
            "easing" => ValueShape::String, default = DefaultMeta::Str("ease-out"), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(e) = scalars::parse_string(v) { t.easing = e; } },
            "duration" => ValueShape::Uint, default = DefaultMeta::Int(600), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(d) = scalars::parse_usize(v) { t.duration = d as u32; } },
            "delay" => ValueShape::Uint, default = DefaultMeta::Int(30), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(d) = scalars::parse_usize(v) { t.delay = d as u32; } },
        ]
    }
}

define_object_spec! {
    pub(crate) static SKETCH_SPEC: ObjectSpec<SketchConfig> {
        doc_section: "sketch",
        fields: [
            "roughness" => ValueShape::Number, default = DefaultMeta::Int(1), essential = EssentialMask::NONE
                => |t, v, _| {
                    if let Some(n) = v.as_f64().map(|x| (x as f32).max(0.0)) && n.is_finite() {
                        t.roughness = n;
                    }
                },
            "seed" => ValueShape::Uint, default = DefaultMeta::Int(42), essential = EssentialMask::NONE
                => |t, v, _| {
                    if let Some(seed) = v.as_u64().or_else(|| v.as_i64().filter(|&n| n >= 0).map(|n| n as u64)) {
                        t.seed = seed;
                    }
                },
            "font_family" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| {
                    if let Some(ff) = v.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                        t.font_family = Some(ff.to_string());
                    }
                },
        ]
    }
}

pub(crate) fn decode_animation<'doc>(
    v: &'doc serde_json::Value,
    ctx: &mut EvalCtx<'doc, '_>,
) -> Option<Option<AnimationConfig>> {
    if let Some(enabled) = v.as_bool() {
        return Some(enabled.then(AnimationConfig::default));
    }
    if v.is_object() {
        let mut cfg = AnimationConfig::default();
        if engine::evaluate_object(&ANIMATION_SPEC, &mut cfg, v, ctx, 0) {
            return Some(Some(cfg));
        }
        return None;
    }
    ctx.push_expect(ErrorCode::InvalidType, || {
        "true/false or an object".to_string()
    });
    None
}

pub(crate) fn decode_sketch<'doc>(
    v: &'doc serde_json::Value,
    ctx: &mut EvalCtx<'doc, '_>,
) -> Option<Option<SketchConfig>> {
    if let Some(enabled) = v.as_bool() {
        return Some(enabled.then(SketchConfig::default));
    }
    if v.is_object() {
        let mut cfg = SketchConfig::default();
        if engine::evaluate_object(&SKETCH_SPEC, &mut cfg, v, ctx, 0) {
            return Some(Some(cfg));
        }
        return None;
    }
    ctx.push_expect(ErrorCode::InvalidType, || {
        "true/false or an object".to_string()
    });
    None
}

define_object_spec! {
    pub(crate) static SERIES_SPEC: ObjectSpec<Series> {
        doc_section: "series_list",
        fields: [
            "name" => ValueShape::String, default = DefaultMeta::None, essential = SERIES_COMMON_ESSENTIAL
                => |t, v, _| { if let Some(s) = scalars::parse_string(v) { t.name = s; } },
            "data" => ValueShape::NumberArray, default = DefaultMeta::None, essential = SERIES_COMMON_ESSENTIAL
                => |t, v, _| { if let Some(d) = scalars::parse_f32_slice_nil(v) { t.data = d; } },
            "index" => ValueShape::Index, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.index = scalars::parse_usize(v); },
            "y_axis_index" => ValueShape::Index, default = DefaultMeta::Int(0), essential = Y_AXIS_ESSENTIAL_ALL
                => |t, v, _| { if let Some(i) = scalars::parse_usize(v) { t.y_axis_index = i; } },
            "label_show" => ValueShape::Bool, default = DefaultMeta::Bool(false), essential = EssentialMask::only(&[ChartId::Bar, ChartId::HorizontalBar, ChartId::Line, ChartId::PolarBar])
                => |t, v, _| { if let Some(b) = scalars::parse_bool(v) { t.label_show = b; } },
            "category" => ValueShape::Enum(&["line", "bar"]), default = DefaultMeta::None, essential = EssentialMask::only(&[ChartId::Bar])
                => |t, v, _| { t.category = scalars::parse_series_category(v); },
            "start_index" => ValueShape::Index, default = DefaultMeta::Int(0), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(i) = scalars::parse_usize(v) { t.start_index = i; } },
            "mark_lines" => ValueShape::ArrayOf(&MARK_LINE_SPEC.meta), default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, ctx| {
                    if let Some(items) = engine::evaluate_array_of(&MARK_LINE_SPEC, MarkLineDecode::default, v, ctx) {
                        t.mark_lines = items
                            .into_iter()
                            .filter_map(|m| {
                                let cat = match m.category? {
                                    MarkLineCategory::Value(_) => MarkLineCategory::Value(m.value.unwrap_or_default()),
                                    other => other,
                                };
                                Some(MarkLine {
                                    category: cat,
                                    color: m.color,
                                    stroke_width: m.stroke_width,
                                    stroke_dash_array: m.stroke_dash_array,
                                })
                            })
                            .collect();
                    }
                },
            "mark_points" => ValueShape::ArrayOf(&MARK_POINT_SPEC.meta), default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, ctx| {
                    if let Some(items) = engine::evaluate_array_of(&MARK_POINT_SPEC, MarkPointDecode::default, v, ctx) {
                        t.mark_points = items
                            .into_iter()
                            .filter_map(|m| {
                                let s = m.raw_category?;
                                let category = if s.eq_ignore_ascii_case("max") {
                                    MarkPointCategory::Max
                                } else if s.eq_ignore_ascii_case("index") {
                                    MarkPointCategory::Index(m.index?)
                                } else {
                                    MarkPointCategory::Min
                                };
                                Some(MarkPoint { category })
                            })
                            .collect();
                    }
                },
            "mark_areas" => ValueShape::ArrayOf(&MARK_AREA_SPEC.meta), default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, ctx| {
                    if let Some(items) = engine::evaluate_array_of(&MARK_AREA_SPEC, MarkAreaDecode::default, v, ctx) {
                        t.mark_areas = items
                            .into_iter()
                            .filter_map(|m| Some(MarkArea {
                                from: m.from?,
                                to: m.to?,
                                color: m.color,
                                opacity: m.opacity,
                            }))
                            .collect();
                    }
                },
            "colors" => ValueShape::ColorArray, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.colors = scalars::parse_color_slice_opt(v); },
            "stroke_dash_array" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.stroke_dash_array = scalars::parse_string(v); },
            "stack" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::only(&[ChartId::Bar, ChartId::HorizontalBar, ChartId::PolarBar])
                => |t, v, _| { t.stack = scalars::parse_string(v); },
            "smooth" => ValueShape::Bool, default = DefaultMeta::None, essential = EssentialMask::only(&[ChartId::Line])
                => |t, v, _| { t.smooth = scalars::parse_bool(v); },
            "fill" => ValueShape::Bool, default = DefaultMeta::None, essential = EssentialMask::only(&[ChartId::Line])
                => |t, v, _| { t.fill = scalars::parse_bool(v); },
            "symbol" => ValueShape::Object(&SYMBOL_SPEC.meta), default = DefaultMeta::None, essential = EssentialMask::NONE, null = NullPolicy::Accept
                => |t, v, ctx| { t.symbol = decode_symbol_opt(v, ctx); },
            "x_values" => ValueShape::XValues, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, ctx| {
                    if let Some((vals, has_time)) = scalars::parse_x_values(v) {
                        t.x_values = Some(vals);
                        ctx.saw_time_x_values |= has_time;
                    }
                },
            "band" => ValueShape::Object(&BAND_SPEC.meta), default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, ctx| {
                    let mut band = SeriesBand::default();
                    if engine::evaluate_object(&BAND_SPEC, &mut band, v, ctx, 0) {
                        t.band = Some(band);
                    }
                },
            "step" => ValueShape::Enum(&["start", "middle", "end"]), default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.step = scalars::parse_line_step(v); },
            "error_bar" => ValueShape::Object(&ERROR_BAR_SPEC.meta), default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, ctx| {
                    let mut eb = SeriesBand::default();
                    if engine::evaluate_object(&ERROR_BAR_SPEC, &mut eb, v, ctx, 0) {
                        t.error_bar = Some(eb);
                    }
                },
            "ring" => ValueShape::Index, default = DefaultMeta::Int(0), essential = EssentialMask::only(&[ChartId::Pie])
                => |t, v, _| { if let Some(r) = scalars::parse_usize(v) { t.ring = r; } },
        ]
    }
}

define_object_spec! {
    pub(crate) static Y_AXIS_SPEC: ObjectSpec<YAxisConfig> {
        doc_section: "y_axis_configs",
        fields: [
            "axis_font_size" => ValueShape::Number, default = DefaultMeta::Int(14), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.font.size = n; } },
            "axis_font_color" => ValueShape::Color, default = DefaultMeta::Theme, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.font.color = c; } },
            "axis_font_weight" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.font.weight = scalars::parse_string(v); },
            "axis_stroke_color" => ValueShape::Color, default = DefaultMeta::Str("transparent"), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.stroke_color = c; } },
            "axis_stroke_width" => ValueShape::Number, default = DefaultMeta::Int(1), essential = EssentialMask::NONE
                => |t, v, _| { t.stroke_width = scalars::parse_f32(v); },
            "axis_width" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.width = scalars::parse_f32(v); },
            "axis_split_number" => ValueShape::Count, default = DefaultMeta::Int(6), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_usize(v) { t.split_number = n; } },
            "axis_name_gap" => ValueShape::Number, default = DefaultMeta::Int(8), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.name_gap = n; } },
            "axis_formatter" => ValueShape::String, default = DefaultMeta::None, essential = Y_AXIS_ESSENTIAL_ALL
                => |t, v, _| { t.formatter = scalars::parse_string(v); },
            "axis_margin" => ValueShape::Margin, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.margin = scalars::parse_margin(v); },
            "axis_min" => ValueShape::Number, default = DefaultMeta::None, essential = Y_AXIS_ESSENTIAL_ALL
                => |t, v, _| { t.min = scalars::parse_f32(v); },
            "axis_max" => ValueShape::Number, default = DefaultMeta::None, essential = Y_AXIS_ESSENTIAL_ALL
                => |t, v, _| { t.max = scalars::parse_f32(v); },
            "axis_scale" => ValueShape::Scale, default = DefaultMeta::Str("linear"), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(s) = scalars::parse_axis_scale(v) { t.scale = s; } },
            "axis_title" => ValueShape::String, default = DefaultMeta::None, essential = Y_AXIS_TITLE_ESSENTIAL
                => |t, v, _| { t.title = scalars::parse_string(v); },
            "axis_inverse" => ValueShape::Bool, default = DefaultMeta::Bool(false), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(b) = scalars::parse_bool(v) { t.inverse = b; } },
            "axis_precision" => ValueShape::IntRange(0, MAX_AXIS_PRECISION as u64), default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.precision = scalars::parse_usize(v); },
        ]
    }
}

define_object_spec! {
    pub(crate) static DARK_THEME_OBJECT_SPEC: ObjectSpec<Theme> {
        doc_section: "dark_theme",
        finish: |theme, obj, _| {
            let explicit_is_light = obj.get("is_light").is_some_and(|v| !v.is_null());
            let has_bg = obj.get("background_color").is_some_and(|v| !v.is_null());
            if has_bg && !explicit_is_light && !theme.background_color.is_transparent() {
                theme.is_light = theme.background_color.is_light();
            }
        },
        fields: [
            "extends" => ValueShape::ThemeName, default = DefaultMeta::Str("dark"), essential = EssentialMask::NONE => |_, _, _| {},
            "is_light" => ValueShape::Bool, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(b) = scalars::parse_bool(v) { t.is_light = b; } },
            "background_color" => ValueShape::Color, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.background_color = c; } },
            "title_font_color" => ValueShape::Color, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.title.font.color = c; } },
            "sub_title_font_color" => ValueShape::Color, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.sub_title.font.color = c; } },
            "legend_font_color" => ValueShape::Color, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.legend.font.color = c; } },
            "x_axis_stroke_color" => ValueShape::Color, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.x_axis.stroke_color = c; } },
            "x_axis_font_color" => ValueShape::Color, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.x_axis.font.color = c; } },
            "y_axis_stroke_color" => ValueShape::Color, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.y_axis.stroke_color = c; } },
            "y_axis_font_color" => ValueShape::Color, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.y_axis.font.color = c; } },
            "grid_stroke_color" => ValueShape::Color, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.grid.stroke_color = c; } },
            "series_colors" => ValueShape::ColorArray, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(cs) = scalars::parse_color_slice(v) { t.series.colors = cs; } },
            "series_label_font_color" => ValueShape::Color, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.series.label.font.color = c; } },
            "table_header_color" => ValueShape::Color, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.table_header_color = c; } },
            "table_body_colors" => ValueShape::ColorArray, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(cs) = scalars::parse_color_slice(v) { t.table_body_colors = cs; } },
            "table_border_color" => ValueShape::Color, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.table_border_color = c; } },
        ]
    }
}

define_object_spec! {
    pub(crate) static THEME_OBJECT_SPEC: ObjectSpec<Theme> {
        doc_section: "theme",
        finish: |theme, obj, ctx| {
            let explicit_is_light = obj.get("is_light").is_some_and(|v| !v.is_null());
            let has_bg = obj.get("background_color").is_some_and(|v| !v.is_null());
            if has_bg && !explicit_is_light && !theme.background_color.is_transparent() {
                theme.is_light = theme.background_color.is_light();
            }
            if ctx.saw_time_x_values && theme.x_axis.kind == AxisType::Category {
                theme.x_axis.kind = AxisType::Time;
            }
        },
        fields: [
            "extends" => ValueShape::ThemeName, default = DefaultMeta::Str("light"), essential = EssentialMask::NONE => |_, _, _| {},
            "is_light" => ValueShape::Bool, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(b) = scalars::parse_bool(v) { t.is_light = b; } },
            "font_family" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(s) = scalars::parse_string(v) { t.font_family = s; } },
            "margin" => ValueShape::Margin, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(m) = scalars::parse_margin(v) { t.margin = m; } },
            "width" => ValueShape::Size, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(w) = scalars::parse_f32(v) { t.width = w; } },
            "height" => ValueShape::Size, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(h) = scalars::parse_f32(v) { t.height = h; } },
            "background_color" => ValueShape::Color, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.background_color = c; } },
            "title_text" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(s) = scalars::parse_string(v) { t.title.text = s; } },
            "title_font_size" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.title.font.size = n; } },
            "title_font_color" => ValueShape::Color, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.title.font.color = c; } },
            "title_font_weight" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.title.font.weight = scalars::parse_string(v); },
            "title_margin" => ValueShape::Margin, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(m) = scalars::parse_margin(v) { t.title.margin = Some(m); } },
            "title_align" => ValueShape::Enum(scalars::ALIGN_VALUES), default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(a) = scalars::parse_align(v) { t.title.align = a; } },
            "title_height" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(h) = scalars::parse_f32(v) { t.title.height = h; } },
            "sub_title_text" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(s) = scalars::parse_string(v) { t.sub_title.text = s; } },
            "sub_title_font_size" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.sub_title.font.size = n; } },
            "sub_title_font_color" => ValueShape::Color, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.sub_title.font.color = c; } },
            "sub_title_font_weight" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.sub_title.font.weight = scalars::parse_string(v); },
            "sub_title_margin" => ValueShape::Margin, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(m) = scalars::parse_margin(v) { t.sub_title.margin = Some(m); } },
            "sub_title_align" => ValueShape::Enum(scalars::ALIGN_VALUES), default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(a) = scalars::parse_align(v) { t.sub_title.align = a; } },
            "sub_title_height" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(h) = scalars::parse_f32(v) { t.sub_title.height = h; } },
            "legend_font_size" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.legend.font.size = n; } },
            "legend_font_color" => ValueShape::Color, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.legend.font.color = c; } },
            "legend_font_weight" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.legend.font.weight = scalars::parse_string(v); },
            "legend_align" => ValueShape::Enum(scalars::ALIGN_VALUES), default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(a) = scalars::parse_align(v) { t.legend.align = a; } },
            "legend_margin" => ValueShape::Margin, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(m) = scalars::parse_margin(v) { t.legend.margin = Some(m); } },
            "legend_category" => ValueShape::Enum(scalars::LEGEND_CATEGORY_VALUES), default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_legend_category(v) { t.legend.category = c; } },
            "legend_show" => ValueShape::Bool, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(b) = scalars::parse_bool(v) { t.legend.show = Some(b); } },
            "legend_position" => ValueShape::Enum(scalars::LEGEND_POSITION_VALUES), default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(p) = scalars::parse_position(v) { t.legend.position = Some(p); } },
            "x_axis_height" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.x_axis.height = n; } },
            "x_axis_stroke_color" => ValueShape::Color, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.x_axis.stroke_color = c; } },
            "x_axis_stroke_width" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.x_axis.stroke_width = scalars::parse_f32(v); },
            "x_axis_font_size" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.x_axis.font.size = n; } },
            "x_axis_font_color" => ValueShape::Color, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.x_axis.font.color = c; } },
            "x_axis_font_weight" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.x_axis.font.weight = scalars::parse_string(v); },
            "x_axis_name_gap" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.x_axis.name_gap = n; } },
            "x_axis_name_rotate" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.x_axis.name_rotate = n; } },
            "x_axis_margin" => ValueShape::Margin, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.x_axis.margin = scalars::parse_margin(v); },
            "x_boundary_gap" => ValueShape::Bool, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.x_axis.boundary_gap = scalars::parse_bool(v); },
            "x_axis_label_overflow" => ValueShape::Enum(scalars::X_AXIS_LABEL_OVERFLOW_VALUES), default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(o) = scalars::parse_axis_label_overflow(v) { t.x_axis.label_overflow = o; } },
            "x_axis_type" => ValueShape::Enum(scalars::X_AXIS_TYPE_VALUES), default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(k) = scalars::parse_axis_type(v) { t.x_axis.kind = k; } },
            "x_axis_min" => ValueShape::XValue, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, ctx| { if let Some((val, ht)) = scalars::parse_x_value(v) { t.x_axis.min = Some(val); ctx.saw_time_x_values |= ht; } },
            "x_axis_max" => ValueShape::XValue, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, ctx| { if let Some((val, ht)) = scalars::parse_x_value(v) { t.x_axis.max = Some(val); ctx.saw_time_x_values |= ht; } },
            "x_axis_formatter" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.x_axis.formatter = scalars::parse_string(v); },
            "x_axis_time_offset" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(o) = scalars::parse_f32(v) { t.x_axis.time_offset = o as i32; } },
            "x_axis_title" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(s) = scalars::parse_string(v) { t.x_axis.title = s; } },
            "x_axis_hidden" => ValueShape::Bool, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(b) = scalars::parse_bool(v) { t.x_axis.hidden = b; } },
            "y_axis_font_size" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.y_axis.font.size = n; } },
            "y_axis_font_color" => ValueShape::Color, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.y_axis.font.color = c; } },
            "y_axis_font_weight" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.y_axis.font.weight = scalars::parse_string(v); },
            "y_axis_stroke_color" => ValueShape::Color, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.y_axis.stroke_color = c; } },
            "y_axis_stroke_width" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.y_axis.stroke_width = scalars::parse_f32(v); },
            "y_axis_width" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.y_axis.width = scalars::parse_f32(v); },
            "y_axis_split_number" => ValueShape::Count, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_usize(v) { t.y_axis.split_number = n; } },
            "y_axis_name_gap" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.y_axis.name_gap = n; } },
            "y_axis_name_align" => ValueShape::Enum(scalars::ALIGN_VALUES), default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.y_axis.name_align = scalars::parse_align(v); },
            "y_axis_margin" => ValueShape::Margin, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.y_axis.margin = scalars::parse_margin(v); },
            "y_axis_formatter" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.y_axis.formatter = scalars::parse_string(v); },
            "y_axis_precision" => ValueShape::IntRange(0, MAX_AXIS_PRECISION as u64), default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.y_axis.precision = scalars::parse_usize(v); },
            "y_axis_min" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.y_axis.min = scalars::parse_f32(v); },
            "y_axis_max" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.y_axis.max = scalars::parse_f32(v); },
            "y_axis_scale" => ValueShape::Scale, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(s) = scalars::parse_axis_scale(v) { t.y_axis.scale = s; } },
            "y_axis_title" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.y_axis.title = scalars::parse_string(v); },
            "y_axis_inverse" => ValueShape::Bool, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(b) = scalars::parse_bool(v) { t.y_axis.inverse = b; } },
            "grid_stroke_color" => ValueShape::Color, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.grid.stroke_color = c; } },
            "grid_stroke_width" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(w) = scalars::parse_f32(v) { t.grid.stroke_width = w; } },
            "grid_stroke_dash_array" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.grid.stroke_dash_array = scalars::parse_string(v); },
            "grid_left" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.grid.left = scalars::parse_f32(v); },
            "grid_right" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.grid.right = scalars::parse_f32(v); },
            "series_stroke_width" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(w) = scalars::parse_f32(v) { t.series.stroke_width = w; } },
            "series_colors" => ValueShape::ColorArray, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(cs) = scalars::parse_color_slice(v) { t.series.colors = cs; } },
            "series_symbol" => ValueShape::Object(&SYMBOL_SPEC.meta), default = DefaultMeta::None, essential = EssentialMask::NONE, null = NullPolicy::Accept
                => |t, v, ctx| { if let Some(sym) = decode_symbol_opt(v, ctx) { t.series.symbol = Some(sym); } },
            "series_smooth" => ValueShape::Bool, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(b) = scalars::parse_bool(v) { t.series.smooth = b; } },
            "series_fill" => ValueShape::Bool, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(b) = scalars::parse_bool(v) { t.series.fill = b; } },
            "series_fill_opacity" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.series.fill_opacity = scalars::parse_f32(v); },
            "series_label_font_size" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.series.label.font.size = n; } },
            "series_label_font_color" => ValueShape::Color, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.series.label.font.color = c; } },
            "series_label_font_weight" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.series.label.font.weight = scalars::parse_string(v); },
            "series_label_formatter" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(s) = scalars::parse_string(v) { t.series.label.formatter = s; } },
            "series_label_hide_overlap" => ValueShape::Bool, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(b) = scalars::parse_bool(v) { t.series.label.hide_overlap = b; } },
            "texts" => ValueShape::ArrayOf(&TEXT_SPEC.meta), default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, ctx| { if let Some(texts) = decode_texts(v, ctx) { t.texts = texts; } },
            "table_header_color" => ValueShape::Color, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.table_header_color = c; } },
            "table_body_colors" => ValueShape::ColorArray, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(cs) = scalars::parse_color_slice(v) { t.table_body_colors = cs; } },
            "table_border_color" => ValueShape::Color, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.table_border_color = c; } },
        ]
    }
}

/// Target container for decoding [`ChartBase`] and per-chart `y_axis_configs`
/// cleanly regardless of JSON key order.
#[derive(Default)]
pub(crate) struct BaseDecodeTarget {
    pub(crate) base: ChartBase,
    pub(crate) y_axis_configs: Vec<YAxisConfig>,
    pub(crate) theme_arc: Option<Arc<Theme>>,
    pub(crate) has_time_strings: bool,
}

impl BaseDecodeTarget {
    pub(crate) fn init_with_theme(&mut self, theme: Arc<Theme>) {
        self.base
            .fill_theme(Arc::clone(&theme), &mut self.y_axis_configs);
        self.theme_arc = Some(theme);
    }
}

const BASE_THEME_ESSENTIAL: EssentialMask =
    EssentialMask::COMMON_CORE.union(EssentialMask::bit(ChartId::Calendar));
const BASE_LEGEND_SHOW_ESSENTIAL: EssentialMask = EssentialMask::only(&[
    ChartId::Bar,
    ChartId::BoxPlot,
    ChartId::Funnel,
    ChartId::HorizontalBar,
    ChartId::Line,
    ChartId::Parallel,
    ChartId::Pie,
    ChartId::PolarBar,
    ChartId::Radar,
    ChartId::Scatter,
    ChartId::ThemeRiver,
]);
const BASE_X_AXIS_DATA_ESSENTIAL: EssentialMask = EssentialMask::only(&[
    ChartId::Bar,
    ChartId::BoxPlot,
    ChartId::Candlestick,
    ChartId::Heatmap,
    ChartId::HorizontalBar,
    ChartId::Line,
    ChartId::Parallel,
    ChartId::PolarBar,
    ChartId::ThemeRiver,
    ChartId::Waterfall,
]);
const BASE_X_AXIS_TITLE_ESSENTIAL: EssentialMask = EssentialMask::only(&[
    ChartId::Bar,
    ChartId::Histogram,
    ChartId::Line,
    ChartId::Scatter,
]);

define_object_spec! {
    pub(crate) static BASE_SPEC: ObjectSpec<BaseDecodeTarget> {
        doc_section: "",
        finish: |t, _, ctx| {
            // Keep default circle symbol fill synchronized with custom `background_color`
            // regardless of JSON key order, unless `series_symbol` was explicitly set.
            if !ctx.explicit_series_symbol
                && let Some(theme) = &t.theme_arc
                && t.base.background_color != theme.background_color
                && let Some(Symbol::Circle(_, Some(fill))) = t.base.series.symbol.as_mut()
                && *fill == theme.background_color
            {
                *fill = t.base.background_color;
            }
            if (t.has_time_strings || ctx.saw_time_x_values)
                && t.base.x_axis.kind == AxisType::Category
            {
                t.base.x_axis.kind = AxisType::Time;
            }
        },
        fields: [
            "theme" => ValueShape::Theme, default = DefaultMeta::Str("light"), essential = BASE_THEME_ESSENTIAL => |_, _, _| {},
            "dark_theme" => ValueShape::DarkTheme, default = DefaultMeta::None, essential = EssentialMask::NONE => |_, _, _| {},
            "width" => ValueShape::Size, default = DefaultMeta::Int(600), essential = EssentialMask::COMMON_CORE
                => |t, v, _| { if let Some(w) = scalars::parse_f32(v) { t.base.width = w; } },
            "height" => ValueShape::Size, default = DefaultMeta::Int(400), essential = EssentialMask::COMMON_CORE
                => |t, v, _| { if let Some(h) = scalars::parse_f32(v) { t.base.height = h; } },
            "x" => ValueShape::Number, default = DefaultMeta::Int(0), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(x) = scalars::parse_f32(v) { t.base.x = x; } },
            "y" => ValueShape::Number, default = DefaultMeta::Int(0), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(y) = scalars::parse_f32(v) { t.base.y = y; } },
            "margin" => ValueShape::Margin, default = DefaultMeta::Int(5), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(m) = scalars::parse_margin(v) { t.base.margin = m; } },
            "font_family" => ValueShape::String, default = DefaultMeta::Str("Roboto"), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(s) = scalars::parse_string(v) { t.base.set_explicit_font_family(s); } },
            "background_color" => ValueShape::Color, default = DefaultMeta::Theme, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.base.set_explicit_background(c); } },
            "title_text" => ValueShape::String, default = DefaultMeta::None, essential = BASE_THEME_ESSENTIAL
                => |t, v, _| { if let Some(s) = scalars::parse_string(v) { t.base.title.text = s; } },
            "title_font_size" => ValueShape::Number, default = DefaultMeta::Int(18), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.base.title.font.size = n; } },
            "title_font_color" => ValueShape::Color, default = DefaultMeta::Theme, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.base.title.font.color = c; } },
            "title_font_weight" => ValueShape::String, default = DefaultMeta::Str("bold"), essential = EssentialMask::NONE
                => |t, v, _| { t.base.title.font.weight = scalars::parse_string(v); },
            "title_margin" => ValueShape::Margin, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(m) = scalars::parse_margin(v) { t.base.title.margin = Some(m); } },
            "title_align" => ValueShape::Enum(scalars::ALIGN_VALUES), default = DefaultMeta::Str("center"), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(a) = scalars::parse_align(v) { t.base.title.align = a; } },
            "title_height" => ValueShape::Number, default = DefaultMeta::Int(30), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(h) = scalars::parse_f32(v) { t.base.title.height = h; } },
            "sub_title_text" => ValueShape::String, default = DefaultMeta::None, essential = BASE_THEME_ESSENTIAL
                => |t, v, _| { if let Some(s) = scalars::parse_string(v) { t.base.sub_title.text = s; } },
            "sub_title_font_size" => ValueShape::Number, default = DefaultMeta::Int(14), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.base.sub_title.font.size = n; } },
            "sub_title_font_color" => ValueShape::Color, default = DefaultMeta::Theme, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.base.sub_title.font.color = c; } },
            "sub_title_font_weight" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.base.sub_title.font.weight = scalars::parse_string(v); },
            "sub_title_margin" => ValueShape::Margin, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(m) = scalars::parse_margin(v) { t.base.sub_title.margin = Some(m); } },
            "sub_title_align" => ValueShape::Enum(scalars::ALIGN_VALUES), default = DefaultMeta::Str("center"), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(a) = scalars::parse_align(v) { t.base.sub_title.align = a; } },
            "sub_title_height" => ValueShape::Number, default = DefaultMeta::Int(20), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(h) = scalars::parse_f32(v) { t.base.sub_title.height = h; } },
            "legend_font_size" => ValueShape::Number, default = DefaultMeta::Int(14), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.base.legend.font.size = n; } },
            "legend_font_color" => ValueShape::Color, default = DefaultMeta::Theme, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.base.legend.font.color = c; } },
            "legend_font_weight" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.base.legend.font.weight = scalars::parse_string(v); },
            "legend_align" => ValueShape::Enum(scalars::ALIGN_VALUES), default = DefaultMeta::Str("center"), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(a) = scalars::parse_align(v) { t.base.legend.align = a; } },
            "legend_margin" => ValueShape::Margin, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(m) = scalars::parse_margin(v) { t.base.legend.margin = Some(m); } },
            "legend_category" => ValueShape::Enum(scalars::LEGEND_CATEGORY_VALUES), default = DefaultMeta::Str("normal"), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_legend_category(v) { t.base.legend.category = c; } },
            "legend_show" => ValueShape::Bool, default = DefaultMeta::None, essential = BASE_LEGEND_SHOW_ESSENTIAL
                => |t, v, _| { if let Some(b) = scalars::parse_bool(v) { t.base.legend.show = Some(b); } },
            "empty_text" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.base.empty_text = scalars::parse_string(v); },
            "compact" => ValueShape::Bool, default = DefaultMeta::Bool(false), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(b) = scalars::parse_bool(v) { t.base.compact = b; } },
            "text_as_paths" => ValueShape::Bool, default = DefaultMeta::Bool(false), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(b) = scalars::parse_bool(v) { t.base.text_as_paths = b; } },
            "legend_position" => ValueShape::Enum(scalars::LEGEND_POSITION_VALUES), default = DefaultMeta::Str("top"), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(p) = scalars::parse_position(v) { t.base.legend.position = Some(p); } },
            "x_axis_data" => ValueShape::StringArray, default = DefaultMeta::None, essential = BASE_X_AXIS_DATA_ESSENTIAL
                => |t, v, _| { if let Some(d) = scalars::parse_string_slice(v) { t.base.x_axis.data = d; } },
            "x_axis_height" => ValueShape::Number, default = DefaultMeta::Int(30), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(h) = scalars::parse_f32(v) { t.base.x_axis.height = h; } },
            "x_axis_stroke_color" => ValueShape::Color, default = DefaultMeta::Theme, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.base.x_axis.stroke_color = c; } },
            "x_axis_stroke_width" => ValueShape::Number, default = DefaultMeta::Int(1), essential = EssentialMask::NONE
                => |t, v, _| { t.base.x_axis.stroke_width = scalars::parse_f32(v); },
            "x_axis_font_size" => ValueShape::Number, default = DefaultMeta::Int(14), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.base.x_axis.font.size = n; } },
            "x_axis_font_color" => ValueShape::Color, default = DefaultMeta::Theme, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.base.x_axis.font.color = c; } },
            "x_axis_font_weight" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.base.x_axis.font.weight = scalars::parse_string(v); },
            "x_axis_name_gap" => ValueShape::Number, default = DefaultMeta::Int(5), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.base.x_axis.name_gap = n; } },
            "x_axis_name_rotate" => ValueShape::Number, default = DefaultMeta::Int(0), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.base.x_axis.name_rotate = n; } },
            "x_axis_margin" => ValueShape::Margin, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.base.x_axis.margin = scalars::parse_margin(v); },
            "x_boundary_gap" => ValueShape::Bool, default = DefaultMeta::Bool(true), essential = EssentialMask::NONE
                => |t, v, _| { t.base.x_axis.boundary_gap = scalars::parse_bool(v); },
            "x_axis_label_overflow" => ValueShape::Enum(scalars::X_AXIS_LABEL_OVERFLOW_VALUES), default = DefaultMeta::Str("thin"), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(o) = scalars::parse_axis_label_overflow(v) { t.base.x_axis.label_overflow = o; } },
            "x_axis_hidden" => ValueShape::Bool, default = DefaultMeta::Bool(false), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(b) = scalars::parse_bool(v) { t.base.x_axis.hidden = b; } },
            "y_axis_hidden" => ValueShape::Bool, default = DefaultMeta::Bool(false), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(b) = scalars::parse_bool(v) { t.base.y_axis_hidden = b; } },
            "y_axis_configs" => ValueShape::ArrayOf(&Y_AXIS_SPEC.meta), default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, ctx| {
                    let base_y = ctx.light_theme().y_axis.clone();
                    if let Some(cfgs) =
                        engine::evaluate_array_of(&Y_AXIS_SPEC, move || base_y.clone(), v, ctx)
                    {
                        t.y_axis_configs = if cfgs.is_empty() {
                            vec![ctx.light_theme().y_axis.clone()]
                        } else {
                            cfgs
                        };
                    }
                },
            "grid_stroke_color" => ValueShape::Color, default = DefaultMeta::Theme, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.base.grid.stroke_color = c; } },
            "grid_stroke_width" => ValueShape::Number, default = DefaultMeta::Int(1), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(w) = scalars::parse_f32(v) { t.base.grid.stroke_width = w; } },
            "grid_stroke_dash_array" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.base.grid.stroke_dash_array = scalars::parse_string(v); },
            "grid_left" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.base.grid.left = scalars::parse_f32(v); },
            "grid_right" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.base.grid.right = scalars::parse_f32(v); },
            "series_stroke_width" => ValueShape::Number, default = DefaultMeta::Int(2), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(w) = scalars::parse_f32(v) { t.base.series.stroke_width = w; } },
            "series_label_font_color" => ValueShape::Color, default = DefaultMeta::Theme, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.base.series.label.font.color = c; } },
            "series_label_font_size" => ValueShape::Number, default = DefaultMeta::Int(14), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.base.series.label.font.size = n; } },
            "series_label_font_weight" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.base.series.label.font.weight = scalars::parse_string(v); },
            "series_label_formatter" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(s) = scalars::parse_string(v) { t.base.series.label.formatter = s; } },
            "series_label_hide_overlap" => ValueShape::Bool, default = DefaultMeta::Bool(false), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(b) = scalars::parse_bool(v) { t.base.series.label.hide_overlap = b; } },
            "stack_percent" => ValueShape::Bool, default = DefaultMeta::Bool(false), essential = EssentialMask::only(&[ChartId::Bar])
                => |t, v, _| { if let Some(b) = scalars::parse_bool(v) { t.base.stack_percent = b; } },
            "x_axis_type" => ValueShape::Enum(scalars::X_AXIS_TYPE_VALUES), default = DefaultMeta::Str("category"), essential = EssentialMask::only(&[ChartId::Line])
                => |t, v, _| { if let Some(k) = scalars::parse_axis_type(v) { t.base.x_axis.kind = k; } },
            "x_axis_values" => ValueShape::XValues, default = DefaultMeta::None, essential = EssentialMask::only(&[ChartId::Line])
                => |t, v, _| { if let Some((vals, ht)) = scalars::parse_x_values(v) { t.base.x_axis.values = vals; t.has_time_strings |= ht; } },
            "x_axis_min" => ValueShape::XValue, default = DefaultMeta::None, essential = EssentialMask::only(&[ChartId::Histogram])
                => |t, v, _| { if let Some((val, ht)) = scalars::parse_x_value(v) { t.base.x_axis.min = Some(val); t.has_time_strings |= ht; } },
            "x_axis_max" => ValueShape::XValue, default = DefaultMeta::None, essential = EssentialMask::only(&[ChartId::Histogram])
                => |t, v, _| { if let Some((val, ht)) = scalars::parse_x_value(v) { t.base.x_axis.max = Some(val); t.has_time_strings |= ht; } },
            "x_axis_formatter" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.base.x_axis.formatter = scalars::parse_string(v); },
            "x_axis_time_offset" => ValueShape::Number, default = DefaultMeta::Int(0), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(o) = scalars::parse_f32(v) { t.base.x_axis.time_offset = o as i32; } },
            "x_axis_title" => ValueShape::String, default = DefaultMeta::None, essential = BASE_X_AXIS_TITLE_ESSENTIAL
                => |t, v, _| { if let Some(s) = scalars::parse_string(v) { t.base.x_axis.title = s; } },
            "series_colors" => ValueShape::ColorArray, default = DefaultMeta::Theme, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(cs) = scalars::parse_color_slice(v) { t.base.series.colors = cs; } },
            "series_symbol" => ValueShape::Object(&SYMBOL_SPEC.meta), default = DefaultMeta::None, essential = EssentialMask::NONE, null = NullPolicy::Accept
                => |t, v, ctx| {
                    if let Some(sym) = decode_symbol_opt(v, ctx) {
                        t.base.series.symbol = Some(sym);
                        ctx.explicit_series_symbol = true;
                    }
                },
            "series_smooth" => ValueShape::Bool, default = DefaultMeta::Bool(false), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(b) = scalars::parse_bool(v) { t.base.series.smooth = b; } },
            "series_fill" => ValueShape::Bool, default = DefaultMeta::Bool(false), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(b) = scalars::parse_bool(v) { t.base.series.fill = b; } },
            "series_fill_opacity" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.base.series.fill_opacity = scalars::parse_f32(v); },
            "animation" => ValueShape::AnyOf(ANIMATION_VARIANTS), default = DefaultMeta::Bool(false), essential = EssentialMask::NONE
                => |t, v, ctx| {
                    if let Some(anim) = decode_animation(v, ctx) {
                        t.base.set_explicit_animation(anim);
                    }
                },
            "sketch" => ValueShape::AnyOf(SKETCH_VARIANTS), default = DefaultMeta::Bool(false), essential = EssentialMask::NONE
                => |t, v, ctx| {
                    if let Some(sk) = decode_sketch(v, ctx) {
                        t.base.set_explicit_sketch(sk);
                    }
                },
            "tooltip_show" => ValueShape::Bool, default = DefaultMeta::Bool(false), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(b) = scalars::parse_bool(v) { t.base.tooltip.show = b; } },
            "tooltip_font_size" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.base.tooltip.font.size = n; } },
            "tooltip_font_color" => ValueShape::Color, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.base.tooltip.font.color = c; } },
            "tooltip_font_weight" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.base.tooltip.font.weight = scalars::parse_string(v); },
            "texts" => ValueShape::ArrayOf(&TEXT_SPEC.meta), default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, ctx| { if let Some(texts) = decode_texts(v, ctx) { t.base.texts = texts; } },
            "series_list" => ValueShape::ArrayOf(&SERIES_SPEC.meta), default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, ctx| {
                    if let Some(mut list) = engine::evaluate_array_of(&SERIES_SPEC, Series::default, v, ctx) {
                        for (idx, s) in list.iter_mut().enumerate() {
                            if s.index.is_none() {
                                s.index = Some(idx);
                            }
                        }
                        t.base.series_list = list;
                    }
                },
        ]
    }
}

pub(crate) fn resolve_theme_value_with_lookup<'doc>(
    value: &'doc serde_json::Value,
    ctx: &mut EvalCtx<'doc, '_>,
) -> Option<(Arc<Theme>, Option<String>)> {
    match value {
        serde_json::Value::Null => {
            let def = ctx.registry.default_theme_name();
            Some((ctx.registry.resolve_theme(&def), None))
        }
        serde_json::Value::String(name) => {
            if !ctx.registry.has_theme(name) {
                scalars::validate_theme_name_str(name, ctx);
                return None;
            }
            Some((ctx.registry.resolve_theme(name), None))
        }
        serde_json::Value::Object(obj) => {
            let base_name = match obj.get("extends") {
                None | Some(serde_json::Value::Null) => ctx.registry.default_theme_name(),
                Some(serde_json::Value::String(s)) => {
                    if !ctx.registry.has_theme(s) {
                        ctx.path.push(super::PathPart::Key("extends"));
                        scalars::validate_theme_name_str(s, ctx);
                        ctx.path.pop();
                        if ctx.mode == super::DecodeMode::FailFast {
                            return None;
                        }
                        ctx.registry.default_theme_name()
                    } else if s.is_empty() {
                        ctx.registry.default_theme_name()
                    } else {
                        s.clone()
                    }
                }
                Some(_) => {
                    ctx.path.push(super::PathPart::Key("extends"));
                    ctx.push_expect(ErrorCode::InvalidType, || "a string".to_string());
                    ctx.path.pop();
                    if ctx.mode == super::DecodeMode::FailFast {
                        return None;
                    }
                    ctx.registry.default_theme_name()
                }
            };
            let mut theme = (*ctx.registry.resolve_theme(&base_name)).clone();
            let saved_time = ctx.saw_time_x_values;
            ctx.saw_time_x_values = false;
            let ok = engine::evaluate_object(&THEME_OBJECT_SPEC, &mut theme, value, ctx, 1);
            ctx.saw_time_x_values = saved_time;
            ok.then(|| (Arc::new(theme), Some(base_name)))
        }
        _ => {
            ctx.push_expect(ErrorCode::InvalidType, || {
                "a theme name string or inline theme object".to_string()
            });
            None
        }
    }
}

pub(crate) fn resolve_dark_theme_value_with_lookup<'doc>(
    value: &'doc serde_json::Value,
    light_theme: &Theme,
    light_base_name: Option<&str>,
    ctx: &mut EvalCtx<'doc, '_>,
) -> Option<Option<Arc<Theme>>> {
    let compare_arc;
    let compare_light: &Theme = if let Some(base_name) = light_base_name {
        compare_arc = ctx.registry.resolve_theme(base_name);
        compare_arc.as_ref()
    } else {
        light_theme
    };

    match value {
        serde_json::Value::Null => Some(None),
        serde_json::Value::String(name) if name.is_empty() => Some(None),
        serde_json::Value::String(name) => {
            if !ctx.registry.has_theme(name) {
                scalars::validate_theme_name_str(name, ctx);
                return None;
            }
            let dark = ctx.registry.resolve_theme(name);
            if let Err(err) = adaptive::check_themes_geometry_compatible(compare_light, &dark) {
                ctx.push_diag(
                    Diag::from_public_error(None, err, None).with_path(ctx.current_path()),
                );
                return None;
            }
            if light_base_name.is_some() {
                let mut merged = light_theme.clone();
                copy_theme_colors(&dark, &mut merged);
                Some(Some(Arc::new(merged)))
            } else {
                Some(Some(dark))
            }
        }
        serde_json::Value::Object(obj) => {
            let mut valid_extends = true;
            let base_name = match obj.get("extends") {
                None | Some(serde_json::Value::Null) => {
                    crate::charts::theme::THEME_DARK.to_string()
                }
                Some(serde_json::Value::String(s)) => {
                    if !ctx.registry.has_theme(s) {
                        ctx.path.push(super::PathPart::Key("extends"));
                        scalars::validate_theme_name_str(s, ctx);
                        ctx.path.pop();
                        if ctx.mode == super::DecodeMode::FailFast {
                            return None;
                        }
                        valid_extends = false;
                        crate::charts::theme::THEME_DARK.to_string()
                    } else if s.is_empty() {
                        crate::charts::theme::THEME_DARK.to_string()
                    } else {
                        s.clone()
                    }
                }
                Some(_) => {
                    ctx.path.push(super::PathPart::Key("extends"));
                    ctx.push_expect(ErrorCode::InvalidType, || "a string".to_string());
                    ctx.path.pop();
                    if ctx.mode == super::DecodeMode::FailFast {
                        return None;
                    }
                    valid_extends = false;
                    crate::charts::theme::THEME_DARK.to_string()
                }
            };
            let dark_base = ctx.registry.resolve_theme(&base_name);
            if valid_extends
                && let Err(err) =
                    adaptive::check_themes_geometry_compatible(compare_light, &dark_base)
            {
                ctx.push_diag(
                    Diag::from_public_error(None, err, None).with_path(ctx.current_path()),
                );
                return None;
            }
            let mut merged = light_theme.clone();
            copy_theme_colors(&dark_base, &mut merged);
            if !engine::evaluate_object(&DARK_THEME_OBJECT_SPEC, &mut merged, value, ctx, 1) {
                return None;
            }
            Some(Some(Arc::new(merged)))
        }
        _ => {
            ctx.push_expect(ErrorCode::InvalidType, || {
                "a theme name string or inline dark_theme color object".to_string()
            });
            None
        }
    }
}

pub(crate) fn copy_theme_colors(src: &Theme, dst: &mut Theme) {
    dst.is_light = src.is_light;
    dst.background_color = src.background_color;
    dst.title.font.color = src.title.font.color;
    dst.sub_title.font.color = src.sub_title.font.color;
    dst.legend.font.color = src.legend.font.color;
    dst.x_axis.stroke_color = src.x_axis.stroke_color;
    dst.x_axis.font.color = src.x_axis.font.color;
    dst.y_axis.stroke_color = src.y_axis.stroke_color;
    dst.y_axis.font.color = src.y_axis.font.color;
    dst.grid.stroke_color = src.grid.stroke_color;
    dst.series.colors = src.series.colors.clone();
    dst.series.label.font.color = src.series.label.font.color;
    dst.table_header_color = src.table_header_color;
    dst.table_body_colors = src.table_body_colors.clone();
    dst.table_border_color = src.table_border_color;
}
