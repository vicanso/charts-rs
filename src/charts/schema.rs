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

//! Validation of the JSON chart options before they are parsed.
//!
//! Every `from_json` first runs its input through [`validate`] with the
//! field table of its chart type (plus the shared [`BASE_FIELDS`]). A
//! misspelt key, a value of the wrong type, an unknown enum value or an
//! out-of-range size is reported as [`Error::Params`] instead of being
//! silently ignored, which used to leave the caller with a default-looking
//! chart and no hint why.

#[cfg(feature = "c4")]
use super::C4Chart;
#[cfg(feature = "d2")]
use super::D2Chart;
#[cfg(feature = "dbml")]
use super::DbmlChart;
#[cfg(feature = "dot")]
use super::DotChart;
#[cfg(feature = "mermaid")]
use super::MermaidChart;
#[cfg(feature = "plantuml")]
use super::PlantUmlChart;
#[cfg(feature = "svgbob")]
use super::SvgbobChart;
#[cfg(feature = "wavedrom")]
use super::WaveDromChart;
use super::color::Color;
use super::diagram_lang::{DiagramLanguage, repair_diagram_text};
use super::error::{Error, Result};
use super::theme::list_themes;
use super::util::MAX_AXIS_PRECISION;
use super::{
    BarChart, BoxPlotChart, BulletChart, CalendarChart, CandlestickChart, ChordChart, FunnelChart,
    GanttChart, GaugeChart, GraphChart, HeatmapChart, HistogramChart, HorizontalBarChart,
    LineChart, LinesChart, MapChart, MultiChart, ParallelChart, PieChart, PolarBarChart,
    RadarChart, SankeyChart, ScatterChart, StatChart, SunburstChart, TableChart, ThemeRiverChart,
    TimelineChart, TreeChart, TreemapChart, VennChart, WaterfallChart, WordCloudChart,
};

/// Largest accepted split / tick count. Each tick costs a grid line and a
/// label, so a huge value would only produce a huge SVG.
const MAX_COUNT: u64 = 1000;
/// Largest accepted data index (`start_index`, palette indexes, …).
const MAX_INDEX: u64 = 1_000_000;
/// Maximum number of validation issues returned by [`validate_chart_json`].
const MAX_VALIDATION_ISSUES: usize = 50;

/// What a field's value must look like.
#[derive(Clone, Copy)]
pub(crate) enum Kind {
    /// Any JSON number.
    Number,
    /// A finite number greater than 0 (widths, heights, radii).
    Size,
    /// A finite non-negative number (`>= 0`).
    NonNegative,
    /// A non-negative integer.
    Uint,
    /// A non-negative integer up to [`MAX_COUNT`].
    Count,
    /// A non-negative integer up to [`MAX_INDEX`].
    Index,
    Bool,
    /// JSON `null`.
    Null,
    String,
    /// A registered theme name (or `""` for the default theme), or an inline
    /// theme override object.
    Theme,
    /// A dark theme name (or `""` for default) or inline color-only override object.
    DarkTheme,
    /// A registered theme name string (or `""` for the default theme).
    ThemeName,
    /// A `"YYYY-MM-DD"` date string.
    Date,
    /// A string accepted by [`Color::parse`].
    Color,
    /// A non-negative integer in the inclusive range.
    IntRange(u64, u64),
    /// A finite number in the inclusive range.
    NumberRange(f64, f64),
    /// One of the listed values, matched case-insensitively.
    Enum(&'static [&'static str]),
    /// A margin: a number applied to all sides, or `{left, top, right, bottom}`.
    Margin,
    /// An axis scale: `"linear"`, `"log"`, `"log2"`, `"log10"` or
    /// `{"type": "log", "base": n}`.
    Scale,
    /// A GeoJSON object or the name of a map registered via `register_geo_json`.
    GeoJson,
    /// Any JSON array.
    Array,
    /// An array whose items match the given kind.
    Items(&'static Kind),
    /// A fixed-length array matching each positional kind.
    Tuple(&'static [Kind]),
    /// A value matching at least one of the listed kinds.
    AnyOf(&'static [Kind]),
    /// An array of numbers; `null` marks a missing point.
    NumberArray,
    /// An array of strings.
    StringArray,
    /// An array of colors; `null` keeps the default.
    ColorArray,
    /// An object with the given fields.
    Object(&'static [Field]),
    /// An array of objects with the given fields.
    ArrayOf(&'static [Field]),
    /// A mark value: a number or `average` / `min` / `max`.
    MarkValue,
    /// An x value: a number or a date / date-time string.
    XValue,
    /// An array of x values; `null` marks a missing one.
    XValues,
    /// An array of objects with the same fields as the enclosing object
    /// (tree children).
    SelfArray,
    /// An object mapping keys to string, number, or boolean values.
    ScalarMap,
}

/// One accepted key and the shape of its value.
#[derive(Clone, Copy)]
pub(crate) struct Field {
    pub name: &'static str,
    pub kind: Kind,
}

const fn f(name: &'static str, kind: Kind) -> Field {
    Field { name, kind }
}

const ALIGN: &[&str] = &["left", "center", "right"];
const POSITION: &[&str] = &["left", "right", "top", "bottom", "inside"];

pub(crate) static MARGIN_FIELDS: &[Field] = &[
    f("left", Kind::Number),
    f("top", Kind::Number),
    f("right", Kind::Number),
    f("bottom", Kind::Number),
];

const SYMBOL_TYPES: &[&str] = &["circle", "rect", "square", "triangle", "diamond", "none"];

static SYMBOL_FIELDS: &[Field] = &[
    f("type", Kind::Enum(SYMBOL_TYPES)),
    f("size", Kind::Number),
    f("radius", Kind::Number),
    f("color", Kind::Color),
];

static MARK_LINE_FIELDS: &[Field] = &[
    f("category", Kind::Enum(&["average", "min", "max", "value"])),
    f("value", Kind::Number),
    f("color", Kind::Color),
    f("stroke_width", Kind::Number),
    f("stroke_dash_array", Kind::String),
];
static MARK_POINT_FIELDS: &[Field] = &[
    f("category", Kind::Enum(&["min", "max", "index"])),
    f("index", Kind::Index),
];
static MARK_AREA_FIELDS: &[Field] = &[
    f("from", Kind::MarkValue),
    f("to", Kind::MarkValue),
    f("color", Kind::Color),
    f("opacity", Kind::Number),
];

static BAND_FIELDS: &[Field] = &[f("lower", Kind::NumberArray), f("upper", Kind::NumberArray)];
static ERROR_BAR_FIELDS: &[Field] = &[
    f("lower", Kind::NumberArray),
    f("upper", Kind::NumberArray),
    f("stroke_width", Kind::Number),
];

pub(crate) static SERIES_FIELDS: &[Field] = &[
    f("name", Kind::String),
    f("data", Kind::NumberArray),
    f("index", Kind::Index),
    f("y_axis_index", Kind::Index),
    f("label_show", Kind::Bool),
    f("category", Kind::Enum(&["line", "bar"])),
    f("start_index", Kind::Index),
    f("mark_lines", Kind::ArrayOf(MARK_LINE_FIELDS)),
    f("mark_points", Kind::ArrayOf(MARK_POINT_FIELDS)),
    f("mark_areas", Kind::ArrayOf(MARK_AREA_FIELDS)),
    f("colors", Kind::ColorArray),
    f("stroke_dash_array", Kind::String),
    f("stack", Kind::String),
    f("smooth", Kind::Bool),
    f("fill", Kind::Bool),
    f("symbol", Kind::Object(SYMBOL_FIELDS)),
    f("x_values", Kind::XValues),
    f("band", Kind::Object(BAND_FIELDS)),
    f("step", Kind::Enum(&["start", "middle", "end"])),
    f("error_bar", Kind::Object(ERROR_BAR_FIELDS)),
    f("ring", Kind::Index),
];

pub(crate) static Y_AXIS_FIELDS: &[Field] = &[
    f("axis_font_size", Kind::Number),
    f("axis_font_color", Kind::Color),
    f("axis_font_weight", Kind::String),
    f("axis_stroke_color", Kind::Color),
    f("axis_stroke_width", Kind::Number),
    f("axis_width", Kind::Number),
    f("axis_split_number", Kind::Count),
    f("axis_name_gap", Kind::Number),
    f("axis_formatter", Kind::String),
    f("axis_margin", Kind::Margin),
    f("axis_min", Kind::Number),
    f("axis_max", Kind::Number),
    f("axis_scale", Kind::Scale),
    f("axis_title", Kind::String),
    f("axis_inverse", Kind::Bool),
    f(
        "axis_precision",
        Kind::IntRange(0, MAX_AXIS_PRECISION as u64),
    ),
];

static TEXT_FIELDS: &[Field] = &[
    f("text", Kind::String),
    f("left", Kind::Number),
    f("top", Kind::Number),
    f("right", Kind::Number),
    f("bottom", Kind::Number),
    f("font_size", Kind::Number),
    f("font_color", Kind::Color),
    f("font_weight", Kind::String),
    f("rotate", Kind::Number),
    f("reserve", Kind::Bool),
];

static ANIMATION_FIELDS: &[Field] = &[
    f("duration_ms", Kind::Uint),
    f("stagger_ms", Kind::Uint),
    f("easing", Kind::String),
    f("duration", Kind::Uint),
    f("delay", Kind::Uint),
];
static ANIMATION_KIND: Kind = Kind::AnyOf(&[Kind::Bool, Kind::Object(ANIMATION_FIELDS)]);

/// Override fields accepted inside an inline `dark_theme` JSON object (color
/// and polarity overrides only; geometry/typography fields are rejected).
pub(crate) static DARK_THEME_OBJECT_FIELDS: &[Field] = &[
    f("extends", Kind::ThemeName),
    f("is_light", Kind::Bool),
    f("background_color", Kind::Color),
    f("title_font_color", Kind::Color),
    f("sub_title_font_color", Kind::Color),
    f("legend_font_color", Kind::Color),
    f("x_axis_stroke_color", Kind::Color),
    f("x_axis_font_color", Kind::Color),
    f("y_axis_stroke_color", Kind::Color),
    f("y_axis_font_color", Kind::Color),
    f("grid_stroke_color", Kind::Color),
    f("series_colors", Kind::ColorArray),
    f("series_label_font_color", Kind::Color),
    f("table_header_color", Kind::Color),
    f("table_body_colors", Kind::ColorArray),
    f("table_border_color", Kind::Color),
];

/// Override fields accepted inside an inline `theme` JSON object.
pub(crate) static THEME_OBJECT_FIELDS: &[Field] = &[
    f("extends", Kind::ThemeName),
    f("is_light", Kind::Bool),
    f("font_family", Kind::String),
    f("margin", Kind::Margin),
    f("width", Kind::Size),
    f("height", Kind::Size),
    f("background_color", Kind::Color),
    f("title_text", Kind::String),
    f("title_font_size", Kind::Number),
    f("title_font_color", Kind::Color),
    f("title_font_weight", Kind::String),
    f("title_margin", Kind::Margin),
    f("title_align", Kind::Enum(ALIGN)),
    f("title_height", Kind::Number),
    f("sub_title_text", Kind::String),
    f("sub_title_font_size", Kind::Number),
    f("sub_title_font_color", Kind::Color),
    f("sub_title_font_weight", Kind::String),
    f("sub_title_margin", Kind::Margin),
    f("sub_title_align", Kind::Enum(ALIGN)),
    f("sub_title_height", Kind::Number),
    f("legend_font_size", Kind::Number),
    f("legend_font_color", Kind::Color),
    f("legend_font_weight", Kind::String),
    f("legend_align", Kind::Enum(ALIGN)),
    f("legend_margin", Kind::Margin),
    f(
        "legend_category",
        Kind::Enum(&["normal", "rect", "round_rect", "circle"]),
    ),
    f("legend_show", Kind::Bool),
    f(
        "legend_position",
        Kind::Enum(&["top", "bottom", "left", "right"]),
    ),
    f("x_axis_height", Kind::Number),
    f("x_axis_stroke_color", Kind::Color),
    f("x_axis_stroke_width", Kind::Number),
    f("x_axis_font_size", Kind::Number),
    f("x_axis_font_color", Kind::Color),
    f("x_axis_font_weight", Kind::String),
    f("x_axis_name_gap", Kind::Number),
    f("x_axis_name_rotate", Kind::Number),
    f("x_axis_margin", Kind::Margin),
    f("x_boundary_gap", Kind::Bool),
    f(
        "x_axis_label_overflow",
        Kind::Enum(&["thin", "rotate", "ellipsis"]),
    ),
    f("x_axis_type", Kind::Enum(&["category", "value", "time"])),
    f("x_axis_min", Kind::XValue),
    f("x_axis_max", Kind::XValue),
    f("x_axis_formatter", Kind::String),
    f("x_axis_time_offset", Kind::Number),
    f("x_axis_title", Kind::String),
    f("x_axis_hidden", Kind::Bool),
    f("y_axis_font_size", Kind::Number),
    f("y_axis_font_color", Kind::Color),
    f("y_axis_font_weight", Kind::String),
    f("y_axis_stroke_color", Kind::Color),
    f("y_axis_stroke_width", Kind::Number),
    f("y_axis_width", Kind::Number),
    f("y_axis_split_number", Kind::Count),
    f("y_axis_name_gap", Kind::Number),
    f("y_axis_name_align", Kind::Enum(ALIGN)),
    f("y_axis_margin", Kind::Margin),
    f("y_axis_formatter", Kind::String),
    f(
        "y_axis_precision",
        Kind::IntRange(0, MAX_AXIS_PRECISION as u64),
    ),
    f("y_axis_min", Kind::Number),
    f("y_axis_max", Kind::Number),
    f("y_axis_scale", Kind::Scale),
    f("y_axis_title", Kind::String),
    f("y_axis_inverse", Kind::Bool),
    f("grid_stroke_color", Kind::Color),
    f("grid_stroke_width", Kind::Number),
    f("grid_stroke_dash_array", Kind::String),
    f("grid_left", Kind::Number),
    f("grid_right", Kind::Number),
    f("series_stroke_width", Kind::Number),
    f("series_colors", Kind::ColorArray),
    f("series_symbol", Kind::Object(SYMBOL_FIELDS)),
    f("series_smooth", Kind::Bool),
    f("series_fill", Kind::Bool),
    f("series_fill_opacity", Kind::Number),
    f("series_label_font_size", Kind::Number),
    f("series_label_font_color", Kind::Color),
    f("series_label_font_weight", Kind::String),
    f("series_label_formatter", Kind::String),
    f("series_label_hide_overlap", Kind::Bool),
    f("texts", Kind::ArrayOf(TEXT_FIELDS)),
    f("table_header_color", Kind::Color),
    f("table_body_colors", Kind::ColorArray),
    f("table_border_color", Kind::Color),
];

/// The fields every chart shares (`ChartBase`).
pub(crate) static BASE_FIELDS: &[Field] = &[
    f("theme", Kind::Theme),
    f("dark_theme", Kind::DarkTheme),
    f("width", Kind::Size),
    f("height", Kind::Size),
    f("x", Kind::Number),
    f("y", Kind::Number),
    f("margin", Kind::Margin),
    f("font_family", Kind::String),
    f("background_color", Kind::Color),
    f("title_text", Kind::String),
    f("title_font_size", Kind::Number),
    f("title_font_color", Kind::Color),
    f("title_font_weight", Kind::String),
    f("title_margin", Kind::Margin),
    f("title_align", Kind::Enum(ALIGN)),
    f("title_height", Kind::Number),
    f("sub_title_text", Kind::String),
    f("sub_title_font_size", Kind::Number),
    f("sub_title_font_color", Kind::Color),
    f("sub_title_font_weight", Kind::String),
    f("sub_title_margin", Kind::Margin),
    f("sub_title_align", Kind::Enum(ALIGN)),
    f("sub_title_height", Kind::Number),
    f("legend_font_size", Kind::Number),
    f("legend_font_color", Kind::Color),
    f("legend_font_weight", Kind::String),
    f("legend_align", Kind::Enum(ALIGN)),
    f("legend_margin", Kind::Margin),
    f(
        "legend_category",
        Kind::Enum(&["normal", "rect", "round_rect", "circle"]),
    ),
    f("legend_show", Kind::Bool),
    f("empty_text", Kind::String),
    f("compact", Kind::Bool),
    f("text_as_paths", Kind::Bool),
    f(
        "legend_position",
        Kind::Enum(&["top", "bottom", "left", "right"]),
    ),
    f("x_axis_data", Kind::StringArray),
    f("x_axis_height", Kind::Number),
    f("x_axis_stroke_color", Kind::Color),
    f("x_axis_stroke_width", Kind::Number),
    f("x_axis_font_size", Kind::Number),
    f("x_axis_font_color", Kind::Color),
    f("x_axis_font_weight", Kind::String),
    f("x_axis_name_gap", Kind::Number),
    f("x_axis_name_rotate", Kind::Number),
    f("x_axis_margin", Kind::Margin),
    f("x_boundary_gap", Kind::Bool),
    f(
        "x_axis_label_overflow",
        Kind::Enum(&["thin", "rotate", "ellipsis"]),
    ),
    f("x_axis_hidden", Kind::Bool),
    f("y_axis_hidden", Kind::Bool),
    f("y_axis_configs", Kind::ArrayOf(Y_AXIS_FIELDS)),
    f("grid_stroke_color", Kind::Color),
    f("grid_stroke_width", Kind::Number),
    f("grid_stroke_dash_array", Kind::String),
    f("grid_left", Kind::Number),
    f("grid_right", Kind::Number),
    f("series_stroke_width", Kind::Number),
    f("series_label_font_color", Kind::Color),
    f("series_label_font_size", Kind::Number),
    f("series_label_font_weight", Kind::String),
    f("series_label_formatter", Kind::String),
    f("series_label_hide_overlap", Kind::Bool),
    f("stack_percent", Kind::Bool),
    f("x_axis_type", Kind::Enum(&["category", "value", "time"])),
    f("x_axis_values", Kind::XValues),
    f("x_axis_min", Kind::XValue),
    f("x_axis_max", Kind::XValue),
    f("x_axis_formatter", Kind::String),
    f("x_axis_time_offset", Kind::Number),
    f("x_axis_title", Kind::String),
    f("series_colors", Kind::ColorArray),
    f("series_symbol", Kind::Object(SYMBOL_FIELDS)),
    f("series_smooth", Kind::Bool),
    f("series_fill", Kind::Bool),
    f("series_fill_opacity", Kind::Number),
    f("animation", ANIMATION_KIND),
    f("sketch", SKETCH_KIND),
    f("tooltip_show", Kind::Bool),
    f("tooltip_font_size", Kind::Number),
    f("tooltip_font_color", Kind::Color),
    f("tooltip_font_weight", Kind::String),
    f("texts", Kind::ArrayOf(TEXT_FIELDS)),
    f("series_list", Kind::ArrayOf(SERIES_FIELDS)),
];

static SKETCH_FIELDS: &[Field] = &[
    f("roughness", Kind::Number),
    f("seed", Kind::Uint),
    f("font_family", Kind::String),
];
static SKETCH_KIND: Kind = Kind::AnyOf(&[Kind::Bool, Kind::Object(SKETCH_FIELDS)]);

// Per-chart fields, in addition to `BASE_FIELDS`.

pub(crate) static BAR_FIELDS: &[Field] = &[
    f("radius", Kind::Number),
    f("series_label_position", Kind::Enum(&["top", "inside"])),
    f("bar_style", Kind::Enum(&["bar", "lollipop", "dumbbell"])),
];

static BOX_FIVE: Kind = Kind::Tuple(&[
    Kind::Number,
    Kind::Number,
    Kind::Number,
    Kind::Number,
    Kind::Number,
]);
static BOX_SERIES_FIELDS: &[Field] = &[
    f("name", Kind::String),
    f("index", Kind::Index),
    f("data", Kind::Items(&BOX_FIVE)),
];
static VIOLIN_SERIES_FIELDS: &[Field] = &[
    f("name", Kind::String),
    f("index", Kind::Index),
    f("data", Kind::Items(&Kind::NumberArray)),
];
pub(crate) static BOX_PLOT_FIELDS: &[Field] = &[
    f("box_series", Kind::ArrayOf(BOX_SERIES_FIELDS)),
    f("violin_series", Kind::ArrayOf(VIOLIN_SERIES_FIELDS)),
    f("box_style", Kind::Enum(&["box", "violin", "ridgeline"])),
    f("inner_box_show", Kind::Bool),
    f("bandwidth", Kind::Size),
    f("ridgeline_overlap", Kind::NumberRange(0.0, 1.0)),
];

static DOW_LABEL: Kind = Kind::IntRange(0, 6);
static CALENDAR_DATUM: Kind = Kind::Tuple(&[Kind::Date, Kind::Number]);
pub(crate) static CALENDAR_FIELDS: &[Field] = &[
    f("start_date", Kind::String),
    f("end_date", Kind::String),
    f("min", Kind::Number),
    f("max", Kind::Number),
    f("min_color", Kind::Color),
    f("max_color", Kind::Color),
    f("colors", Kind::ColorArray),
    f("steps", Kind::Count),
    f("thresholds", Kind::NumberArray),
    f("empty_color", Kind::Color),
    f("cell_size", Kind::Number),
    f("cell_gap", Kind::Number),
    f("month_label_height", Kind::Number),
    f("week_label_width", Kind::Number),
    f("show_dow_labels", Kind::Items(&DOW_LABEL)),
    f("data", Kind::Items(&CALENDAR_DATUM)),
];

pub(crate) static CANDLESTICK_FIELDS: &[Field] = &[
    f("candlestick_up_color", Kind::Color),
    f("candlestick_up_border_color", Kind::Color),
    f("candlestick_down_color", Kind::Color),
    f("candlestick_down_border_color", Kind::Color),
    f("candlestick_style", Kind::Enum(&["candle", "ohlc"])),
];

pub(crate) static FUNNEL_FIELDS: &[Field] = &[
    f("funnel_gap", Kind::Number),
    f("min_width", Kind::Number),
    f("sort_ascending", Kind::Bool),
    f(
        "series_label_position",
        Kind::Enum(&["inside", "left", "right"]),
    ),
    f("funnel_align", Kind::Enum(ALIGN)),
];

static GANTT_TASK_FIELDS: &[Field] = &[
    f("name", Kind::String),
    f("start", Kind::XValue),
    f("end", Kind::XValue),
    f("row", Kind::String),
    f("category", Kind::String),
    f("progress", Kind::Number),
    f("color", Kind::Color),
];
pub(crate) static GANTT_FIELDS: &[Field] = &[
    f("tasks", Kind::ArrayOf(GANTT_TASK_FIELDS)),
    f("bar_height", Kind::Number),
    f("radius", Kind::Number),
    f("label_show", Kind::Bool),
    f("now", Kind::XValue),
];

pub(crate) static GAUGE_FIELDS: &[Field] = &[
    f("min", Kind::Number),
    f("max", Kind::Number),
    f("start_angle", Kind::Number),
    f("sweep_angle", Kind::Number),
    f("radius", Kind::Number),
    f("arc_width", Kind::Number),
    f("background_arc_color", Kind::Color),
    f("show_pointer", Kind::Bool),
    f("pointer_color", Kind::Color),
    f("show_axis_label", Kind::Bool),
    f("split_number", Kind::Count),
    f("value_formatter", Kind::String),
    f(
        "value_precision",
        Kind::IntRange(0, MAX_AXIS_PRECISION as u64),
    ),
    f("thresholds", Kind::NumberArray),
    f("colors", Kind::ColorArray),
    f("multi_ring", Kind::Bool),
];

static GRAPH_NODE_FIELDS: &[Field] = &[
    f("name", Kind::String),
    f("value", Kind::Number),
    f("color", Kind::Color),
    f("category", Kind::Index),
];
static LINK_FIELDS: &[Field] = &[
    f("source", Kind::String),
    f("target", Kind::String),
    f("value", Kind::Number),
];
pub(crate) static GRAPH_FIELDS: &[Field] = &[
    f("nodes", Kind::ArrayOf(GRAPH_NODE_FIELDS)),
    f("links", Kind::ArrayOf(LINK_FIELDS)),
    f("symbol_size", Kind::Number),
    f("layout", Kind::Enum(&["force", "circular"])),
    f("categories", Kind::StringArray),
];

static HEATMAP_DATUM: Kind = Kind::Tuple(&[Kind::Index, Kind::Number]);
static HEATMAP_SERIES_FIELDS: &[Field] = &[
    f("min", Kind::Number),
    f("max", Kind::Number),
    f("min_color", Kind::Color),
    f("max_color", Kind::Color),
    f("min_font_color", Kind::Color),
    f("max_font_color", Kind::Color),
    f("colors", Kind::ColorArray),
    f("steps", Kind::Count),
    f("thresholds", Kind::NumberArray),
    f("symbol", Kind::Enum(&["rect", "circle"])),
    f("data", Kind::Items(&HEATMAP_DATUM)),
];
pub(crate) static HEATMAP_FIELDS: &[Field] = &[
    f("y_axis_data", Kind::StringArray),
    f("series", Kind::Object(HEATMAP_SERIES_FIELDS)),
];

static POINT_2D: Kind = Kind::Tuple(&[Kind::Number, Kind::Number]);
static GEO_COORD: Kind = Kind::Tuple(&[
    Kind::NumberRange(-180.0, 180.0),
    Kind::NumberRange(-90.0, 90.0),
]);
static MAP_DATUM: Kind = Kind::Tuple(&[Kind::String, Kind::Number]);
static MAP_POINT_FIELDS: &[Field] = &[
    f("name", Kind::String),
    f("coord", GEO_COORD),
    f("value", Kind::Number),
    f("color", Kind::Color),
    f("category", Kind::String),
];
pub(crate) static MAP_FIELDS: &[Field] = &[
    f("geo_json", Kind::GeoJson),
    f("name_property", Kind::String),
    f("data", Kind::Items(&MAP_DATUM)),
    f("projection", Kind::Enum(&["mercator", "equirectangular"])),
    f("min", Kind::Number),
    f("max", Kind::Number),
    f("min_color", Kind::Color),
    f("max_color", Kind::Color),
    f("colors", Kind::ColorArray),
    f("steps", Kind::Count),
    f("thresholds", Kind::NumberArray),
    f("empty_color", Kind::Color),
    f("border_color", Kind::Color),
    f("border_width", Kind::Number),
    f("label_show", Kind::Bool),
    f("visual_map_show", Kind::Bool),
    f("points", Kind::ArrayOf(MAP_POINT_FIELDS)),
    f("point_min_size", Kind::Number),
    f("point_max_size", Kind::Number),
    f("point_color", Kind::Color),
    f("point_colors", Kind::ColorArray),
    f("point_label_show", Kind::Bool),
    f("point_label_formatter", Kind::String),
];

static BULLET_ITEM_FIELDS: &[Field] = &[
    f("name", Kind::String),
    f("value", Kind::Number),
    f("target", Kind::Number),
    f("ranges", Kind::NumberArray),
    f("min", Kind::Number),
    f("max", Kind::Number),
    f("color", Kind::Color),
];

pub(crate) static BULLET_FIELDS: &[Field] = &[
    f("bullets", Kind::ArrayOf(BULLET_ITEM_FIELDS)),
    f("range_colors", Kind::ColorArray),
    f("target_color", Kind::Color),
    f("label_show", Kind::Bool),
];

static COORDS_PAIR: Kind = Kind::Tuple(&[POINT_2D, POINT_2D]);
pub(crate) static LINE_FIELDS: &[Field] = &[
    f("end_label", Kind::Enum(&["none", "end", "start", "both"])),
    f("end_label_formatter", Kind::String),
    f("end_label_avoid_overlap", Kind::Bool),
];

static FLOW_LINE_FIELDS: &[Field] = &[
    f("from", POINT_2D),
    f("to", POINT_2D),
    f("coords", COORDS_PAIR),
    f("value", Kind::Number),
    f("name", Kind::String),
];
pub(crate) static LINES_FIELDS: &[Field] = &[
    f("lines", Kind::ArrayOf(FLOW_LINE_FIELDS)),
    f("curveness", Kind::Number),
    f("min_width", Kind::Number),
    f("max_width", Kind::Number),
    f("arrow", Kind::Bool),
    f("geo_json", Kind::GeoJson),
    f("name_property", Kind::String),
    f("projection", Kind::Enum(&["mercator", "equirectangular"])),
];

pub(crate) static HISTOGRAM_FIELDS: &[Field] = &[
    f("bin_count", Kind::Count),
    f("bin_width", Kind::Size),
    f("percent", Kind::Bool),
    f("bar_gap", Kind::Number),
];

pub(crate) static HORIZONTAL_BAR_FIELDS: &[Field] = &[
    f("series_label_position", Kind::Enum(POSITION)),
    f("bar_style", Kind::Enum(&["bar", "lollipop", "dumbbell"])),
];

pub(crate) static POLAR_BAR_FIELDS: &[Field] = &[
    f("category_axis", Kind::Enum(&["angle", "radius"])),
    f("radius", Kind::Size),
    f("inner_radius", Kind::Number),
    f("start_angle", Kind::Number),
    f("end_angle", Kind::Number),
    f("round_cap", Kind::Bool),
    f("category_gap", Kind::Number),
];

pub(crate) static PIE_FIELDS: &[Field] = &[
    f("radius", Kind::Number),
    f("inner_radius", Kind::Number),
    f("rose_type", Kind::Bool),
    f("border_radius", Kind::Number),
    f("start_angle", Kind::Number),
    f("end_angle", Kind::Number),
    f("series_label_position", Kind::Enum(&["inside", "outside"])),
    f("min_show_label_angle", Kind::Number),
    f("ring_gap", Kind::Number),
];

static INDICATOR_FIELDS: &[Field] = &[
    f("name", Kind::String),
    f("min", Kind::Number),
    f("max", Kind::Number),
];
pub(crate) static RADAR_FIELDS: &[Field] = &[
    f("indicators", Kind::ArrayOf(INDICATOR_FIELDS)),
    f("split_number", Kind::Count),
    f("shape", Kind::Enum(&["polygon", "circle"])),
];

static SANKEY_NODE_FIELDS: &[Field] = &[f("name", Kind::String), f("color", Kind::Color)];
pub(crate) static SANKEY_FIELDS: &[Field] = &[
    f("nodes", Kind::ArrayOf(SANKEY_NODE_FIELDS)),
    f("links", Kind::ArrayOf(LINK_FIELDS)),
    f("node_width", Kind::Number),
    f("node_gap", Kind::Number),
    f("link_opacity", Kind::Number),
    f("node_align", Kind::Enum(&["left", "right", "justify"])),
    f("link_gradient", Kind::Bool),
    f("orient", Kind::Enum(&["horizontal", "vertical"])),
];

pub(crate) static CHORD_FIELDS: &[Field] = &[
    f("nodes", Kind::ArrayOf(SANKEY_NODE_FIELDS)),
    f("links", Kind::ArrayOf(LINK_FIELDS)),
    f("radius", Kind::Size),
    f("node_width", Kind::Number),
    f("node_gap", Kind::Number),
    f("start_angle", Kind::Number),
    f("link_opacity", Kind::Number),
    f("link_gradient", Kind::Bool),
];

static MARGINAL_FIELDS: &[Field] = &[
    f("size", Kind::Size),
    f("bin_count", Kind::Count),
    f("bar_gap", Kind::Number),
];
static CONTOUR_FIELDS: &[Field] = &[f("levels", Kind::Count), f("grid_size", Kind::Count)];
static SCATTER_SYMBOL: Kind = Kind::AnyOf(&[Kind::Enum(SYMBOL_TYPES), Kind::Object(SYMBOL_FIELDS)]);
pub(crate) static SCATTER_FIELDS: &[Field] = &[
    f("series_symbol_sizes", Kind::NumberArray),
    f("bubble", Kind::Bool),
    f("bubble_min_size", Kind::Number),
    f("bubble_max_size", Kind::Number),
    f("series_symbols", Kind::Items(&SCATTER_SYMBOL)),
    f("marginal", Kind::Object(MARGINAL_FIELDS)),
    f("contour", Kind::Object(CONTOUR_FIELDS)),
    f("x_axis_config", Kind::Object(Y_AXIS_FIELDS)),
    f(
        "regression",
        Kind::Enum(&["linear", "exponential", "logarithmic", "polynomial"]),
    ),
    f("regression_order", Kind::Count),
    f("regression_label_show", Kind::Bool),
];

static STAT_ITEM_FIELDS: &[Field] = &[
    f("label", Kind::String),
    f("value", Kind::Number),
    f("value_text", Kind::String),
    f("unit", Kind::String),
    f("delta", Kind::Number),
    f("delta_label", Kind::String),
    f("sparkline", Kind::NumberArray),
    f("color", Kind::Color),
];

pub(crate) static STAT_FIELDS: &[Field] = &[
    f("items", Kind::ArrayOf(STAT_ITEM_FIELDS)),
    f("columns", Kind::Count),
    f("gap", Kind::Number),
    f("card_height", Kind::Number),
    f("value_formatter", Kind::String),
    f("delta_formatter", Kind::String),
    f("up_color", Kind::Color),
    f("down_color", Kind::Color),
    f("card_background_color", Kind::Color),
    f("card_border_color", Kind::Color),
    f("card_radius", Kind::Number),
    f("value_font_size", Kind::Number),
    f("label_font_size", Kind::Number),
    f("sparkline_type", Kind::Enum(&["line", "bar"])),
];

static TIMELINE_PERIOD_FIELDS: &[Field] = &[
    f("label", Kind::String),
    f("events", Kind::StringArray),
    f("section", Kind::String),
    f("color", Kind::Color),
];

pub(crate) static TIMELINE_FIELDS: &[Field] = &[
    f("periods", Kind::ArrayOf(TIMELINE_PERIOD_FIELDS)),
    f("period_gap", Kind::Number),
    f("event_gap", Kind::Number),
    f("period_height", Kind::Number),
    f("period_font_size", Kind::Number),
    f("event_font_size", Kind::Number),
    f("event_max_lines", Kind::Count),
    f("line_color", Kind::Color),
];

static TREE_NODE_FIELDS: &[Field] = &[
    f("name", Kind::String),
    f("value", Kind::Number),
    f("color", Kind::Color),
    f("children", Kind::SelfArray),
];
pub(crate) static SUNBURST_FIELDS: &[Field] = &[
    f("series_data", Kind::ArrayOf(TREE_NODE_FIELDS)),
    f("folded", Kind::String),
    f("layout", Kind::Enum(&["sunburst", "icicle"])),
    f("icicle_orient", Kind::Enum(&["top_down", "bottom_up"])),
    f("min_frame_width", Kind::NumberRange(0.0, 10_000.0)),
    f("radius", Kind::Number),
    f("inner_radius", Kind::Number),
    f("start_angle", Kind::Number),
    f("level_thickness", Kind::NumberArray),
];

static TABLE_CELL: Kind = Kind::AnyOf(&[
    Kind::String,
    Kind::Number,
    Kind::Bool,
    Kind::Null,
    Kind::NumberArray,
]);
static TABLE_ROW: Kind = Kind::Items(&TABLE_CELL);
static CELL_INDEXES: Kind = Kind::Tuple(&[Kind::Index, Kind::Index]);
static CELL_STYLE_FIELDS: &[Field] = &[
    f("indexes", CELL_INDEXES),
    f("font_color", Kind::Color),
    f("font_weight", Kind::String),
    f("background_color", Kind::Color),
];
/// The table chart does not embed `ChartBase`, so this is its full field set.
pub(crate) static TABLE_FIELDS: &[Field] = &[
    f("theme", Kind::Theme),
    f("dark_theme", Kind::DarkTheme),
    f("width", Kind::Size),
    f("height", Kind::Size),
    f("x", Kind::Number),
    f("y", Kind::Number),
    f("font_family", Kind::String),
    f("background_color", Kind::Color),
    f("title_text", Kind::String),
    f("title_font_size", Kind::Number),
    f("title_font_color", Kind::Color),
    f("title_font_weight", Kind::String),
    f("title_margin", Kind::Margin),
    f("title_align", Kind::Enum(ALIGN)),
    f("title_height", Kind::Number),
    f("sub_title_text", Kind::String),
    f("sub_title_font_size", Kind::Number),
    f("sub_title_font_color", Kind::Color),
    f("sub_title_font_weight", Kind::String),
    f("sub_title_margin", Kind::Margin),
    f("sub_title_align", Kind::Enum(ALIGN)),
    f("sub_title_height", Kind::Number),
    f("data", Kind::Items(&TABLE_ROW)),
    f("spans", Kind::NumberArray),
    f("text_aligns", Kind::StringArray),
    f("sparkline_type", Kind::Enum(&["line", "bar"])),
    f("sparkline_color", Kind::Color),
    f("border_color", Kind::Color),
    f("border_width", Kind::Number),
    f("header_row_padding", Kind::Margin),
    f("header_row_height", Kind::Number),
    f("header_font_size", Kind::Number),
    f("header_font_color", Kind::Color),
    f("header_font_weight", Kind::String),
    f("header_background_color", Kind::Color),
    f("body_row_padding", Kind::Margin),
    f("body_row_height", Kind::Number),
    f("body_font_size", Kind::Number),
    f("body_font_color", Kind::Color),
    f("body_font_weight", Kind::String),
    f("body_background_colors", Kind::ColorArray),
    f("outlined", Kind::Bool),
    f("cell_styles", Kind::ArrayOf(CELL_STYLE_FIELDS)),
    f("texts", Kind::ArrayOf(TEXT_FIELDS)),
    f("compact", Kind::Bool),
    f("text_as_paths", Kind::Bool),
    f("animation", ANIMATION_KIND),
    f("sketch", SKETCH_KIND),
];

/// The Mermaid chart does not use `series_list` / axes from `ChartBase`, so
/// this is its full JSON field set.
#[cfg_attr(not(feature = "mermaid"), allow(dead_code))]
pub(crate) static MERMAID_FIELDS: &[Field] = &[
    f("source", Kind::String),
    f("theme", Kind::Theme),
    f("dark_theme", Kind::DarkTheme),
    f("width", Kind::Size),
    f("height", Kind::Size),
    f("x", Kind::Number),
    f("y", Kind::Number),
    f("margin", Kind::Margin),
    f("font_family", Kind::String),
    f("background_color", Kind::Color),
    f("title_text", Kind::String),
    f("title_font_size", Kind::Number),
    f("title_font_color", Kind::Color),
    f("title_font_weight", Kind::String),
    f("title_margin", Kind::Margin),
    f("title_align", Kind::Enum(ALIGN)),
    f("title_height", Kind::Number),
    f("sub_title_text", Kind::String),
    f("sub_title_font_size", Kind::Number),
    f("sub_title_font_color", Kind::Color),
    f("sub_title_font_weight", Kind::String),
    f("sub_title_margin", Kind::Margin),
    f("sub_title_align", Kind::Enum(ALIGN)),
    f("sub_title_height", Kind::Number),
    f("texts", Kind::ArrayOf(TEXT_FIELDS)),
    f("compact", Kind::Bool),
    f("text_as_paths", Kind::Bool),
    f("animation", ANIMATION_KIND),
    f("sketch", SKETCH_KIND),
    f("tooltip_show", Kind::Bool),
    f("allow_links", Kind::Bool),
    f("theme_variables", Kind::ScalarMap),
];

/// Graphviz DOT diagram fields; shares the same chart chrome / header /
static DIAGRAM_SOURCE_FIELDS: [Field; 31] = [
    f("source", Kind::String),
    f("theme", Kind::Theme),
    f("dark_theme", Kind::DarkTheme),
    f("width", Kind::Size),
    f("height", Kind::Size),
    f("x", Kind::Number),
    f("y", Kind::Number),
    f("margin", Kind::Margin),
    f("font_family", Kind::String),
    f("background_color", Kind::Color),
    f("title_text", Kind::String),
    f("title_font_size", Kind::Number),
    f("title_font_color", Kind::Color),
    f("title_font_weight", Kind::String),
    f("title_margin", Kind::Margin),
    f("title_align", Kind::Enum(ALIGN)),
    f("title_height", Kind::Number),
    f("sub_title_text", Kind::String),
    f("sub_title_font_size", Kind::Number),
    f("sub_title_font_color", Kind::Color),
    f("sub_title_font_weight", Kind::String),
    f("sub_title_margin", Kind::Margin),
    f("sub_title_align", Kind::Enum(ALIGN)),
    f("sub_title_height", Kind::Number),
    f("texts", Kind::ArrayOf(TEXT_FIELDS)),
    f("compact", Kind::Bool),
    f("text_as_paths", Kind::Bool),
    f("animation", ANIMATION_KIND),
    f("sketch", SKETCH_KIND),
    f("tooltip_show", Kind::Bool),
    f("allow_links", Kind::Bool),
];

/// Field table for [`DotChart::from_json`]: shares the standard diagram header,
/// layout, theme, compact, sketch, and overlay keys as `MermaidChart` minus
/// `theme_variables`.
#[cfg_attr(not(feature = "dot"), allow(dead_code))]
pub(crate) static DOT_FIELDS: &[Field] = &DIAGRAM_SOURCE_FIELDS;

/// Field table for `WaveDromChart::from_json`.
#[cfg_attr(not(feature = "wavedrom"), allow(dead_code))]
pub(crate) static WAVEDROM_FIELDS: &[Field] = &DIAGRAM_SOURCE_FIELDS;

/// Field table for `SvgbobChart::from_json`.
#[cfg_attr(not(feature = "svgbob"), allow(dead_code))]
pub(crate) static SVGBOB_FIELDS: &[Field] = &DIAGRAM_SOURCE_FIELDS;

/// Field table for `C4Chart::from_json`.
#[cfg_attr(not(feature = "c4"), allow(dead_code))]
pub(crate) static C4_FIELDS: &[Field] = &DIAGRAM_SOURCE_FIELDS;

/// Field table for `DbmlChart::from_json`.
#[cfg_attr(not(feature = "dbml"), allow(dead_code))]
pub(crate) static DBML_FIELDS: &[Field] = &DIAGRAM_SOURCE_FIELDS;

/// Field table for `PlantUmlChart::from_json`.
#[cfg_attr(not(feature = "plantuml"), allow(dead_code))]
pub(crate) static PLANTUML_FIELDS: &[Field] = &DIAGRAM_SOURCE_FIELDS;

/// Field table for `D2Chart::from_json`.
#[cfg_attr(not(feature = "d2"), allow(dead_code))]
pub(crate) static D2_FIELDS: &[Field] = &DIAGRAM_SOURCE_FIELDS;

pub(crate) static THEME_RIVER_FIELDS: &[Field] = &[f("stream_opacity", Kind::Number)];

pub(crate) static TREE_FIELDS: &[Field] = &[
    f("series_data", Kind::ArrayOf(TREE_NODE_FIELDS)),
    f("orient", Kind::Enum(&["LR", "RL", "TB", "BT"])),
    f("symbol_size", Kind::Number),
    f("layout", Kind::Enum(&["orthogonal", "radial"])),
    f("edge_shape", Kind::Enum(&["curve", "polyline"])),
];

pub(crate) static TREEMAP_FIELDS: &[Field] = &[
    f("item_gap", Kind::Number),
    f("series_data", Kind::ArrayOf(TREE_NODE_FIELDS)),
];

static VENN_DATA_FIELDS: &[Field] = &[
    f("sets", Kind::StringArray),
    f("value", Kind::Number),
    f("label", Kind::String),
    f("color", Kind::Color),
];
pub(crate) static VENN_FIELDS: &[Field] = &[
    f("data", Kind::ArrayOf(VENN_DATA_FIELDS)),
    f("proportional", Kind::Bool),
    f("label_show", Kind::Bool),
    f("fill_opacity", Kind::NumberRange(0.0, 1.0)),
    f("stroke_width", Kind::NonNegative),
    f("value_formatter", Kind::String),
];

static WATERFALL_DATUM: Kind =
    Kind::AnyOf(&[Kind::Number, Kind::Tuple(&[Kind::Number, Kind::Bool])]);
pub(crate) static WATERFALL_FIELDS: &[Field] = &[
    f("label_show", Kind::Bool),
    f("connector_line_show", Kind::Bool),
    f("connector_line_dash_array", Kind::String),
    f("bar_width_ratio", Kind::Number),
    f("increase_color", Kind::Color),
    f("decrease_color", Kind::Color),
    f("total_color", Kind::Color),
    f("data", Kind::Items(&WATERFALL_DATUM)),
];

static WORD_CLOUD_ITEM_FIELDS: &[Field] = &[
    f("name", Kind::String),
    f("value", Kind::Number),
    f("color", Kind::Color),
    f("category", Kind::String),
];
pub(crate) static WORD_CLOUD_FIELDS: &[Field] = &[
    f("words", Kind::ArrayOf(WORD_CLOUD_ITEM_FIELDS)),
    f("min_font_size", Kind::Number),
    f("max_font_size", Kind::Number),
    f("word_gap", Kind::Number),
    f("rotation_angles", Kind::NumberArray),
    f("seed", Kind::Uint),
    f("font_weight", Kind::String),
];

pub(crate) static MULTI_FIELDS: &[Field] = &[
    f("theme", Kind::Theme),
    f("dark_theme", Kind::DarkTheme),
    f("margin", Kind::Margin),
    f("gap", Kind::Number),
    f("background_color", Kind::Color),
    f("child_charts", Kind::Array),
    f("compact", Kind::Bool),
    f("text_as_paths", Kind::Bool),
    f("animation", ANIMATION_KIND),
    f("sketch", SKETCH_KIND),
    f("texts", Kind::ArrayOf(TEXT_FIELDS)),
    f("align_plots", Kind::Bool),
    f("columns", Kind::Count),
    f("width", Kind::Size),
    f("row_gap", Kind::Number),
    f("column_gap", Kind::Number),
];

/// Fields a multi chart child carries on top of its own chart's fields.
pub(crate) static CHILD_CHART_FIELDS: &[Field] = &[
    f("type", Kind::String),
    f("x", Kind::Number),
    f("y", Kind::Number),
    f("col_span", Kind::Count),
    f("row_span", Kind::Count),
];

/// Keys that tools around the library put next to the chart options, such
/// as the web editor's chart `type` and image `quality`. They are accepted
/// (and ignored) everywhere so such documents can be passed through as is.
static ENVELOPE_FIELDS: &[Field] = &[f("type", Kind::String), f("quality", Kind::Number)];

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
enum PathPart<'a> {
    Key(&'a str),
    Index(usize),
}

fn format_path(parts: &[PathPart<'_>]) -> String {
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

enum IssueSink<'a> {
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
    fn is_full(&self) -> bool {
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

fn with_extra_tables<T>(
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

fn params(message: String) -> Error {
    Error::Params { message }
}

fn lookup<'a>(tables: &[&'a [Field]], key: &str) -> Option<&'a Field> {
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
    let Some(lim) = super::limits::active_limits() else {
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

fn join(path: &str, key: &str) -> String {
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
        || super::theme::list_theme_name().iter().any(|t| t == s)
    {
        return;
    }
    sink.push_raw(|| {
        let registered = super::theme::list_theme_name();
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

fn collect_value<'a>(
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
            if super::params::get_x_value(v).is_none() {
                sink.push_expect("invalid_type", path, || {
                    "a number or a date such as \"2024-01-05\" or \"2024-01-05 08:30\"".to_string()
                });
            }
        }
        Kind::XValues => match v.as_array() {
            Some(items)
                if items
                    .iter()
                    .all(|i| i.is_null() || super::params::get_x_value(i).is_some()) => {}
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
                if super::map_chart::get_geo_json(s).is_none() {
                    sink.push_raw(|| {
                        let registered = super::map_chart::list_geo_json();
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

fn edit_distance(a: &str, b: &str) -> usize {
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

/// All supported chart type names accepted by [`chart_json_schema`] and
/// [`render_chart_from_json`].
const CHART_TYPES: &[&str] = &[
    "bar",
    "box_plot",
    "bullet",
    #[cfg(feature = "c4")]
    "c4",
    "calendar",
    "candlestick",
    "chord",
    #[cfg(feature = "d2")]
    "d2",
    #[cfg(feature = "dbml")]
    "dbml",
    #[cfg(feature = "dot")]
    "dot",
    "funnel",
    "gantt",
    "gauge",
    "graph",
    "heatmap",
    "histogram",
    "horizontal_bar",
    "line",
    "lines",
    "map",
    #[cfg(feature = "mermaid")]
    "mermaid",
    "multi",
    "parallel",
    "pie",
    #[cfg(feature = "plantuml")]
    "plantuml",
    "polar_bar",
    "radar",
    "sankey",
    "scatter",
    "stat",
    "sunburst",
    #[cfg(feature = "svgbob")]
    "svgbob",
    "table",
    "theme_river",
    "timeline",
    "tree",
    "treemap",
    "venn",
    "waterfall",
    #[cfg(feature = "wavedrom")]
    "wavedrom",
    "word_cloud",
];

/// All chart types that can be nested inside a `multi` chart's `child_charts`.
const CHILD_CHART_TYPES: &[&str] = &[
    "bar",
    "box_plot",
    "bullet",
    #[cfg(feature = "c4")]
    "c4",
    "calendar",
    "candlestick",
    "chord",
    #[cfg(feature = "d2")]
    "d2",
    #[cfg(feature = "dbml")]
    "dbml",
    #[cfg(feature = "dot")]
    "dot",
    "funnel",
    "gantt",
    "gauge",
    "graph",
    "heatmap",
    "histogram",
    "horizontal_bar",
    "line",
    "lines",
    "map",
    #[cfg(feature = "mermaid")]
    "mermaid",
    "parallel",
    "pie",
    #[cfg(feature = "plantuml")]
    "plantuml",
    "polar_bar",
    "radar",
    "sankey",
    "scatter",
    "stat",
    "sunburst",
    #[cfg(feature = "svgbob")]
    "svgbob",
    "table",
    "theme_river",
    "timeline",
    "tree",
    "treemap",
    "venn",
    "waterfall",
    #[cfg(feature = "wavedrom")]
    "wavedrom",
    "word_cloud",
];

/// Returns all supported chart type names in alphabetical order.
///
/// Includes the 32 core chart types plus `"multi"` composition (33 default
/// names), plus `"mermaid"`, `"dot"`, `"dbml"`, `"wavedrom"`, `"svgbob"`,
/// `"plantuml"`, `"c4"`, and `"d2"` when those optional features are enabled.
/// Every returned name is accepted by [`chart_json_schema`] and
/// [`render_chart_from_json`].
pub fn list_chart_types() -> &'static [&'static str] {
    CHART_TYPES
}

fn unknown_chart_type(chart_type: &str) -> Error {
    params(format!(
        "unknown chart type `{chart_type}`; valid types: {}",
        list_chart_types().join(", ")
    ))
}

struct ChartSchemaMeta {
    title: &'static str,
    description: &'static str,
    tables: [&'static [Field]; 2],
    table_count: usize,
    required: &'static [&'static str],
}

impl ChartSchemaMeta {
    fn tables(&self) -> &[&'static [Field]] {
        &self.tables[..self.table_count]
    }
}

fn chart_schema_meta(chart_type: &str) -> Result<ChartSchemaMeta> {
    let meta = match chart_type {
        "bar" => ChartSchemaMeta {
            title: "Bar chart options",
            description: "Vertical bar chart (supports grouped, stacked, percent-stacked, bar+line mixin, and error bars).",
            tables: [BASE_FIELDS, BAR_FIELDS],
            table_count: 2,
            required: &[],
        },
        "box_plot" => ChartSchemaMeta {
            title: "Box plot chart options",
            description: "Box-and-whisker or violin plot showing distribution quartiles and kernel density contours via `box_series` or `violin_series`.",
            tables: [BASE_FIELDS, BOX_PLOT_FIELDS],
            table_count: 2,
            required: &[],
        },
        "bullet" => ChartSchemaMeta {
            title: "Bullet chart options",
            description: "Compact KPI bullet chart comparing actual values against targets and qualitative ranges via `bullets`.",
            tables: [BASE_FIELDS, BULLET_FIELDS],
            table_count: 2,
            required: &[],
        },
        "calendar" => ChartSchemaMeta {
            title: "Calendar heatmap chart options",
            description: "GitHub-style daily calendar heatmap over a date range (`start_date`, `end_date`, `data`).",
            tables: [BASE_FIELDS, CALENDAR_FIELDS],
            table_count: 2,
            required: &[],
        },
        "candlestick" => ChartSchemaMeta {
            title: "Candlestick chart options",
            description: "Financial OHLC candlestick or bar chart (`series_list` with 4-value `[open, close, low, high]` chunks).",
            tables: [BASE_FIELDS, CANDLESTICK_FIELDS],
            table_count: 2,
            required: &[],
        },
        "chord" => ChartSchemaMeta {
            title: "Chord diagram options",
            description: "Circular chord diagram showing flows between `nodes` via weighted `links`.",
            tables: [BASE_FIELDS, CHORD_FIELDS],
            table_count: 2,
            required: &[],
        },
        "funnel" => ChartSchemaMeta {
            title: "Funnel chart options",
            description: "Conversion funnel chart displaying staged values from `series_list`.",
            tables: [BASE_FIELDS, FUNNEL_FIELDS],
            table_count: 2,
            required: &[],
        },
        "gantt" => ChartSchemaMeta {
            title: "Gantt chart options",
            description: "Project schedule timeline rendering `tasks` with start/end dates, rows, progress, and an optional `now` marker.",
            tables: [BASE_FIELDS, GANTT_FIELDS],
            table_count: 2,
            required: &[],
        },
        "gauge" => ChartSchemaMeta {
            title: "Gauge chart options",
            description: "Dial/arc gauge chart with configurable min/max, thresholds, pointer, and optional multi-ring mode.",
            tables: [BASE_FIELDS, GAUGE_FIELDS],
            table_count: 2,
            required: &[],
        },
        "graph" => ChartSchemaMeta {
            title: "Graph chart options",
            description: "Network graph with force-directed or circular layout defined by `nodes` and `links`.",
            tables: [BASE_FIELDS, GRAPH_FIELDS],
            table_count: 2,
            required: &[],
        },
        "heatmap" => ChartSchemaMeta {
            title: "Heatmap chart options",
            description: "2D matrix heatmap or punch-card chart configured via `x_axis_data`, `y_axis_data`, and `series`.",
            tables: [BASE_FIELDS, HEATMAP_FIELDS],
            table_count: 2,
            required: &[],
        },
        "histogram" => ChartSchemaMeta {
            title: "Histogram chart options",
            description: "Frequency distribution histogram with configurable `bin_count`, `bin_width`, and `percent` mode.",
            tables: [BASE_FIELDS, HISTOGRAM_FIELDS],
            table_count: 2,
            required: &[],
        },
        "horizontal_bar" => ChartSchemaMeta {
            title: "Horizontal bar chart options",
            description: "Horizontal bar chart with category labels on the y-axis and values on the x-axis.",
            tables: [BASE_FIELDS, HORIZONTAL_BAR_FIELDS],
            table_count: 2,
            required: &[],
        },
        "line" => ChartSchemaMeta {
            title: "Line chart options",
            description: "Line and area chart supporting smooth curves, step lines, slope-chart endpoint labels, confidence bands, time/value x-axes, and mark lines/points/areas.",
            tables: [BASE_FIELDS, LINE_FIELDS],
            table_count: 2,
            required: &[],
        },
        "lines" => ChartSchemaMeta {
            title: "Lines flow chart options",
            description: "Origin-destination curved flow lines, optionally overlaid on a `geo_json` map.",
            tables: [BASE_FIELDS, LINES_FIELDS],
            table_count: 2,
            required: &[],
        },
        "map" => ChartSchemaMeta {
            title: "Choropleth map chart options",
            description: "Geographic choropleth map rendered from a `geo_json` document and region `data`, with optional geo-scatter or bubble `points`.",
            tables: [BASE_FIELDS, MAP_FIELDS],
            table_count: 2,
            required: &[],
        },
        #[cfg(feature = "mermaid")]
        "mermaid" => ChartSchemaMeta {
            title: "Mermaid diagram options",
            description: "Pure-Rust Mermaid diagram renderer supporting 21 diagram types from a Mermaid `source` string.",
            tables: [MERMAID_FIELDS, &[]],
            table_count: 1,
            required: &["source"],
        },
        #[cfg(feature = "dot")]
        "dot" => ChartSchemaMeta {
            title: "Graphviz DOT diagram options",
            description: "Pure-Rust Graphviz DOT diagram renderer supporting `digraph` (layered Sugiyama) and `graph` (force/circular) from a DOT `source` string.",
            tables: [DOT_FIELDS, &[]],
            table_count: 1,
            required: &["source"],
        },
        #[cfg(feature = "wavedrom")]
        "wavedrom" => ChartSchemaMeta {
            title: "WaveDrom diagram options",
            description: "Pure-Rust WaveDrom timing waveform (`signal`) and register bitfield (`reg`) renderer from a WaveDrom JSON/JSON5 `source` string.",
            tables: [WAVEDROM_FIELDS, &[]],
            table_count: 1,
            required: &["source"],
        },
        #[cfg(feature = "svgbob")]
        "svgbob" => ChartSchemaMeta {
            title: "svgbob ASCII diagram options",
            description: "Pure-Rust svgbob ASCII and Unicode box-drawing diagram renderer from an ASCII art `source` string.",
            tables: [SVGBOB_FIELDS, &[]],
            table_count: 1,
            required: &["source"],
        },
        #[cfg(feature = "c4")]
        "c4" => ChartSchemaMeta {
            title: "C4 architecture diagram options",
            description: "Pure-Rust C4 architecture diagram renderer supporting Structurizr DSL (`workspace`), Mermaid C4 (`C4Context`..`C4Deployment`), and PlantUML C4 from a `source` string.",
            tables: [C4_FIELDS, &[]],
            table_count: 1,
            required: &["source"],
        },
        #[cfg(feature = "dbml")]
        "dbml" => ChartSchemaMeta {
            title: "DBML ER diagram options",
            description: "Pure-Rust Database Markup Language (DBML) entity-relationship diagram renderer from a `source` string.",
            tables: [DBML_FIELDS, &[]],
            table_count: 1,
            required: &["source"],
        },
        #[cfg(feature = "plantuml")]
        "plantuml" => ChartSchemaMeta {
            title: "PlantUML subset diagram options",
            description: "Pure-Rust PlantUML diagram renderer supporting sequence, class, modern activity, state, component, mindmap, WBS, and gantt (plus PlantUML C4 when `c4` is enabled) from a `source` string.",
            tables: [PLANTUML_FIELDS, &[]],
            table_count: 1,
            required: &["source"],
        },
        #[cfg(feature = "d2")]
        "d2" => ChartSchemaMeta {
            title: "D2 diagram options",
            description: "Pure-Rust D2 declarative diagram renderer supporting nodes, nested containers, edges, `sql_table`, and `class` shapes from a `source` string.",
            tables: [D2_FIELDS, &[]],
            table_count: 1,
            required: &["source"],
        },
        "multi" => ChartSchemaMeta {
            title: "Multi-chart composition options",
            description: "Composes multiple `child_charts` vertically or at explicit `(x, y)` coordinates into a single SVG.",
            tables: [MULTI_FIELDS, &[]],
            table_count: 1,
            required: &[],
        },
        "parallel" => ChartSchemaMeta {
            title: "Parallel coordinates chart options",
            description: "Multi-dimensional parallel coordinates chart plotting `series_list` across `x_axis_data` dimensions.",
            tables: [BASE_FIELDS, &[]],
            table_count: 1,
            required: &[],
        },
        "pie" => ChartSchemaMeta {
            title: "Pie / donut chart options",
            description: "Pie, donut, half-pie, nested-ring, or Nightingale rose chart.",
            tables: [BASE_FIELDS, PIE_FIELDS],
            table_count: 2,
            required: &[],
        },
        "polar_bar" => ChartSchemaMeta {
            title: "Polar bar chart options",
            description: "Radial or angular bar chart plotted in polar coordinates.",
            tables: [BASE_FIELDS, POLAR_BAR_FIELDS],
            table_count: 2,
            required: &[],
        },
        "radar" => ChartSchemaMeta {
            title: "Radar chart options",
            description: "Spider/radar chart plotting `series_list` across polygon or circular `indicators`.",
            tables: [BASE_FIELDS, RADAR_FIELDS],
            table_count: 2,
            required: &[],
        },
        "sankey" => ChartSchemaMeta {
            title: "Sankey diagram options",
            description: "Directed flow diagram showing weighted `links` between `nodes`.",
            tables: [BASE_FIELDS, SANKEY_FIELDS],
            table_count: 2,
            required: &[],
        },
        "scatter" => ChartSchemaMeta {
            title: "Scatter / bubble chart options",
            description: "Scatter and bubble plot supporting regression lines, marginal histograms, and density contours.",
            tables: [BASE_FIELDS, SCATTER_FIELDS],
            table_count: 2,
            required: &[],
        },
        "stat" => ChartSchemaMeta {
            title: "Stat (KPI card) chart options",
            description: "Grid of KPI cards showing primary values, period-over-period deltas, and optional sparklines.",
            tables: [BASE_FIELDS, STAT_FIELDS],
            table_count: 2,
            required: &[],
        },
        "sunburst" => ChartSchemaMeta {
            title: "Sunburst chart options",
            description: "Hierarchical radial sunburst chart rendered from recursive `series_data` nodes.",
            tables: [BASE_FIELDS, SUNBURST_FIELDS],
            table_count: 2,
            required: &[],
        },
        "table" => ChartSchemaMeta {
            title: "Table chart options",
            description: "Styled SVG data table with optional column spans, cell styles, and inline sparklines.",
            tables: [TABLE_FIELDS, &[]],
            table_count: 1,
            required: &[],
        },
        "theme_river" => ChartSchemaMeta {
            title: "Theme river chart options",
            description: "Stacked streamgraph / theme river chart showing evolution of categories over time.",
            tables: [BASE_FIELDS, THEME_RIVER_FIELDS],
            table_count: 2,
            required: &[],
        },
        "timeline" => ChartSchemaMeta {
            title: "Timeline chart options",
            description: "Horizontal milestone and roadmap timeline with optional section bands and stacked event cards per period.",
            tables: [BASE_FIELDS, TIMELINE_FIELDS],
            table_count: 2,
            required: &[],
        },
        "tree" => ChartSchemaMeta {
            title: "Tree chart options",
            description: "Hierarchical orthogonal or radial tree diagram rendered from recursive `series_data`.",
            tables: [BASE_FIELDS, TREE_FIELDS],
            table_count: 2,
            required: &[],
        },
        "treemap" => ChartSchemaMeta {
            title: "Treemap chart options",
            description: "Nested rectangular treemap rendered from `series_data` or flat `series_list`.",
            tables: [BASE_FIELDS, TREEMAP_FIELDS],
            table_count: 2,
            required: &[],
        },
        "venn" => ChartSchemaMeta {
            title: "Venn diagram options",
            description: "Area-proportional or classic equal-radius 1–3 set Venn diagram via `data`.",
            tables: [BASE_FIELDS, VENN_FIELDS],
            table_count: 2,
            required: &[],
        },
        "waterfall" => ChartSchemaMeta {
            title: "Waterfall chart options",
            description: "Cumulative bridge / waterfall chart showing positive, negative, and total steps via `data`.",
            tables: [BASE_FIELDS, WATERFALL_FIELDS],
            table_count: 2,
            required: &[],
        },
        "word_cloud" => ChartSchemaMeta {
            title: "Word cloud chart options",
            description: "Deterministic spiral word cloud sizing words from `words` by weight.",
            tables: [BASE_FIELDS, WORD_CLOUD_FIELDS],
            table_count: 2,
            required: &[],
        },
        _ => return Err(unknown_chart_type(chart_type)),
    };
    Ok(meta)
}

fn margin_schema() -> serde_json::Value {
    let mut props = serde_json::Map::new();
    for field in MARGIN_FIELDS {
        props.insert(
            field.name.to_string(),
            serde_json::json!({
                "type": "number",
                "description": format!("{} margin in pixels.", field.name),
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

fn scale_schema() -> serde_json::Value {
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

/// How much of a chart's options [`chart_json_schema_with`] describes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum SchemaLevel {
    /// The keys most charts of the type need: the data keys, the title, the
    /// theme and the size. A few hundred tokens instead of a few thousand,
    /// sized for the `inputSchema` of an MCP / LLM tool. Objects that list
    /// only some of their keys have `"additionalProperties": true`: every
    /// other documented key is still accepted (and validated) by
    /// `from_json`.
    Essential,
    /// Every accepted key, with `"additionalProperties": false`.
    #[default]
    Full,
}

const COMMON_ESSENTIAL: &[&str] = &["theme", "width", "height", "title_text", "sub_title_text"];
const Y_AXIS_ESSENTIAL: &[&str] = &[
    "y_axis_configs.axis_title",
    "y_axis_configs.axis_formatter",
    "y_axis_configs.axis_min",
    "y_axis_configs.axis_max",
];

/// The keys of [`SchemaLevel::Essential`], besides [`COMMON_ESSENTIAL`]: a
/// path names a key with everything inside it, `a.b` names `b` inside `a`
/// (and only the keys so named of `a`).
fn essential_paths(chart_type: &str) -> (bool, &'static [&'static str], &'static [&'static str]) {
    // (takes the common essential keys, takes the y axis keys, own keys)
    match chart_type {
        "bar" => (
            true,
            Y_AXIS_ESSENTIAL,
            &[
                "x_axis_data",
                "x_axis_title",
                "legend_show",
                "stack_percent",
                "series_list.name",
                "series_list.data",
                "series_list.stack",
                "series_list.label_show",
                "series_list.category",
                "series_list.y_axis_index",
            ],
        ),
        "horizontal_bar" => (
            true,
            &[],
            &[
                "x_axis_data",
                "legend_show",
                "series_list.name",
                "series_list.data",
                "series_list.stack",
                "series_list.label_show",
            ],
        ),
        "line" => (
            true,
            Y_AXIS_ESSENTIAL,
            &[
                "x_axis_data",
                "x_axis_type",
                "x_axis_values",
                "x_axis_title",
                "legend_show",
                "series_list.name",
                "series_list.data",
                "series_list.smooth",
                "series_list.fill",
                "series_list.label_show",
                "series_list.y_axis_index",
                "end_label",
                "end_label_formatter",
            ],
        ),
        "pie" => (
            true,
            &[],
            &[
                "legend_show",
                "radius",
                "inner_radius",
                "rose_type",
                "series_label_position",
                "series_list.name",
                "series_list.data",
                "series_list.ring",
            ],
        ),
        "radar" => (
            true,
            &[],
            &[
                "legend_show",
                "indicators",
                "shape",
                "series_list.name",
                "series_list.data",
            ],
        ),
        "scatter" => (
            true,
            &["y_axis_configs.axis_title"],
            &[
                "legend_show",
                "x_axis_title",
                "bubble",
                "regression",
                "series_list.name",
                "series_list.data",
            ],
        ),
        "candlestick" => (
            true,
            &[],
            &["x_axis_data", "series_list.name", "series_list.data"],
        ),
        "table" => (true, &[], &["data", "text_aligns", "spans"]),
        "heatmap" => (true, &[], &["x_axis_data", "y_axis_data", "series"]),
        "funnel" => (
            true,
            &[],
            &[
                "legend_show",
                "series_label_position",
                "series_list.name",
                "series_list.data",
            ],
        ),
        "waterfall" => (true, &[], &["x_axis_data", "data", "label_show"]),
        // As large as its cells: no `width` / `height`.
        "calendar" => (
            false,
            &[],
            &[
                "theme",
                "title_text",
                "sub_title_text",
                "start_date",
                "end_date",
                "data",
                "min_color",
                "max_color",
            ],
        ),
        "gauge" => (
            true,
            &[],
            &[
                "min",
                "max",
                "value_formatter",
                "thresholds",
                "colors",
                "multi_ring",
                "series_list.name",
                "series_list.data",
            ],
        ),
        "bullet" => (true, &[], &["bullets", "label_show"]),
        "stat" => (
            true,
            &[],
            &[
                "items",
                "items.label",
                "items.value",
                "items.unit",
                "items.delta",
                "items.sparkline",
                "columns",
            ],
        ),
        "treemap" => (true, &[], &["series_data"]),
        "venn" => (true, &[], &["data", "proportional", "label_show"]),
        "box_plot" => (
            true,
            &[],
            &[
                "x_axis_data",
                "legend_show",
                "box_series",
                "violin_series",
                "box_style",
            ],
        ),
        "sunburst" => (
            true,
            &[],
            &[
                "series_data",
                "folded",
                "layout",
                "icicle_orient",
                "inner_radius",
            ],
        ),
        "sankey" => (true, &[], &["nodes", "links", "orient"]),
        "tree" => (true, &[], &["series_data", "orient", "layout"]),
        "graph" => (true, &[], &["nodes", "links", "categories", "layout"]),
        "parallel" | "theme_river" => (
            true,
            &[],
            &[
                "x_axis_data",
                "legend_show",
                "series_list.name",
                "series_list.data",
            ],
        ),
        "timeline" => (
            true,
            &[],
            &[
                "periods",
                "periods.label",
                "periods.events",
                "periods.section",
            ],
        ),
        "word_cloud" => (
            true,
            &[],
            &["words", "min_font_size", "max_font_size", "rotation_angles"],
        ),
        "histogram" => (
            true,
            &[],
            &[
                "bin_count",
                "bin_width",
                "x_axis_title",
                "x_axis_min",
                "x_axis_max",
                "series_list.name",
                "series_list.data",
            ],
        ),
        "polar_bar" => (
            true,
            &[],
            &[
                "x_axis_data",
                "legend_show",
                "category_axis",
                "series_list.name",
                "series_list.data",
                "series_list.stack",
                "series_list.label_show",
            ],
        ),
        "chord" => (true, &[], &["nodes", "links"]),
        "gantt" => (true, &[], &["tasks", "now"]),
        "lines" => (true, &[], &["lines", "curveness", "geo_json"]),
        "map" => (
            true,
            &[],
            &[
                "geo_json",
                "data",
                "colors",
                "thresholds",
                "label_show",
                "points",
                "point_label_show",
            ],
        ),
        "mermaid" => (
            false,
            &[],
            &[
                "source",
                "theme",
                "width",
                "height",
                "title_text",
                "allow_links",
                "theme_variables",
            ],
        ),
        "dot" => (
            false,
            &[],
            &[
                "source",
                "theme",
                "width",
                "height",
                "background_color",
                "font_family",
                "title_text",
                "sub_title_text",
                "allow_links",
            ],
        ),
        "wavedrom" | "svgbob" | "c4" | "dbml" | "plantuml" | "d2" => (
            false,
            &[],
            &[
                "source",
                "theme",
                "width",
                "height",
                "background_color",
                "font_family",
                "title_text",
                "sub_title_text",
                "allow_links",
            ],
        ),
        "multi" => (
            false,
            &[],
            &[
                "theme",
                "gap",
                "child_charts",
                "align_plots",
                "columns",
                "row_gap",
                "column_gap",
            ],
        ),
        _ => (true, &[], &[]),
    }
}

/// What a property should hold to be accepted by [`Color::parse`].
const COLOR_PATTERN: &str =
    r"^\s*(#([0-9a-fA-F]{3,4}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})|rgba?\([^)]*\)|[Tt]ransparent)\s*$";

/// Which keys of an object the schema lists.
#[derive(Clone, Copy)]
enum Filter {
    /// Every key.
    All,
    /// The keys named by the essential paths, under this dotted path.
    Essential,
}

struct SchemaBuilder<'a> {
    chart_type: &'a str,
    level: SchemaLevel,
    essential: Vec<&'static str>,
    uses_tree_node: bool,
}

impl SchemaBuilder<'_> {
    /// Whether `path` is listed, and which of its keys are, when it is.
    fn keep(&self, filter: Filter, path: &str) -> Option<Filter> {
        match filter {
            Filter::All => Some(Filter::All),
            Filter::Essential => {
                if self.essential.contains(&path) {
                    Some(Filter::All)
                } else if self
                    .essential
                    .iter()
                    .any(|e| e.strip_prefix(path).is_some_and(|r| r.starts_with('.')))
                {
                    Some(Filter::Essential)
                } else {
                    None
                }
            }
        }
    }

    fn object(
        &mut self,
        tables: &[&[Field]],
        parent: &str,
        filter: Filter,
    ) -> serde_json::Map<String, serde_json::Value> {
        let reference = super::schema_doc::reference();
        let mut properties = serde_json::Map::new();
        for field in tables.iter().flat_map(|t| t.iter()) {
            let path = join(parent, field.name);
            let Some(inner) = self.keep(filter, &path) else {
                continue;
            };
            let mut prop = self.property(field, &path, inner);
            let row = reference
                .row(self.chart_type, parent, field.name)
                .or_else(|| {
                    (tables.len() == 1 && std::ptr::eq(tables[0], SYMBOL_FIELDS))
                        .then(|| reference.row("base", "series_list.symbol", field.name))
                        .flatten()
                });
            if let Some(obj) = prop.as_object_mut()
                && let Some(row) = row
            {
                let mut description = super::schema_doc::plain(row.description);
                match parse_default(row.default) {
                    DocDefault::None => {}
                    DocDefault::Value(value) => {
                        obj.insert("default".to_string(), value);
                    }
                    DocDefault::Note(note) => {
                        description.push_str(&format!(" Default: {note}."));
                    }
                }
                obj.insert(
                    "description".to_string(),
                    serde_json::Value::String(description),
                );
            }
            properties.insert(field.name.to_string(), prop);
        }
        properties
    }

    fn object_schema(&mut self, fields: &[Field], path: &str, filter: Filter) -> serde_json::Value {
        let props = self.object(&[fields], path, filter);
        serde_json::json!({
            "type": "object",
            "properties": props,
            "additionalProperties": matches!(filter, Filter::Essential),
        })
    }

    fn property(&mut self, field: &Field, path: &str, filter: Filter) -> serde_json::Value {
        if self.chart_type == "multi" && field.name == "child_charts" {
            let reference = super::schema_doc::reference();
            let describe = |key: &str| {
                reference
                    .row("multi", "child_charts", key)
                    .map(|row| super::schema_doc::plain(row.description))
                    .unwrap_or_default()
            };
            let mut props = serde_json::Map::new();
            props.insert(
                "type".to_string(),
                serde_json::json!({
                    "type": "string",
                    "enum": CHILD_CHART_TYPES,
                    "default": "bar",
                    "description": describe("type"),
                }),
            );
            if self.level == SchemaLevel::Full {
                props.insert(
                    "x".to_string(),
                    serde_json::json!({"type": "number", "description": describe("x")}),
                );
                props.insert(
                    "y".to_string(),
                    serde_json::json!({"type": "number", "description": describe("y")}),
                );
            }
            props.insert(
                "col_span".to_string(),
                serde_json::json!({
                    "type": "integer",
                    "minimum": 0,
                    "maximum": MAX_COUNT,
                    "default": 1,
                    "description": describe("col_span"),
                }),
            );
            props.insert(
                "row_span".to_string(),
                serde_json::json!({
                    "type": "integer",
                    "minimum": 0,
                    "maximum": MAX_COUNT,
                    "default": 1,
                    "description": describe("row_span"),
                }),
            );
            return serde_json::json!({
                "type": "array",
                "items": {
                    "type": "object",
                    "description": "Options of a child chart of `type` (defaults to `bar`). Fetch that child type's schema with chart_json_schema_with(type, SchemaLevel::Essential) (or Full).",
                    "properties": props,
                    "additionalProperties": true
                }
            });
        }
        self.kind_schema(field.kind, path, filter)
    }

    fn kind_schema(&mut self, kind: Kind, path: &str, filter: Filter) -> serde_json::Value {
        let color = || serde_json::json!({"type": "string", "pattern": COLOR_PATTERN});
        match kind {
            Kind::Number => serde_json::json!({"type": "number"}),
            Kind::Size => serde_json::json!({"type": "number", "exclusiveMinimum": 0}),
            Kind::NonNegative => serde_json::json!({"type": "number", "minimum": 0}),
            Kind::Uint => serde_json::json!({"type": "integer", "minimum": 0}),
            Kind::Count => {
                serde_json::json!({"type": "integer", "minimum": 0, "maximum": MAX_COUNT})
            }
            Kind::Index => {
                serde_json::json!({"type": "integer", "minimum": 0, "maximum": MAX_INDEX})
            }
            Kind::IntRange(min, max) => {
                serde_json::json!({"type": "integer", "minimum": min, "maximum": max})
            }
            Kind::NumberRange(min, max) => {
                serde_json::json!({"type": "number", "minimum": min, "maximum": max})
            }
            Kind::Bool => serde_json::json!({"type": "boolean"}),
            Kind::Null => serde_json::json!({"type": "null"}),
            Kind::String => serde_json::json!({"type": "string"}),
            Kind::ThemeName => serde_json::json!({
                "type": "string",
                "enum": list_themes(),
            }),
            Kind::Theme => {
                let object_schema = if self.level == SchemaLevel::Essential {
                    serde_json::json!({
                        "type": "object",
                        "additionalProperties": true,
                    })
                } else {
                    self.object_schema(THEME_OBJECT_FIELDS, path, Filter::All)
                };
                serde_json::json!({
                    "oneOf": [
                        {
                            "type": "string",
                            "enum": list_themes(),
                        },
                        object_schema,
                    ]
                })
            }
            Kind::DarkTheme => {
                let object_schema = if self.level == SchemaLevel::Essential {
                    serde_json::json!({
                        "type": "object",
                        "additionalProperties": true,
                    })
                } else {
                    self.object_schema(DARK_THEME_OBJECT_FIELDS, path, Filter::All)
                };
                serde_json::json!({
                    "oneOf": [
                        {
                            "type": "string",
                            "enum": list_themes(),
                        },
                        object_schema,
                    ]
                })
            }
            Kind::Date => serde_json::json!({
                "type": "string",
                "format": "date",
                "pattern": r"^\d{4}-\d{1,2}-\d{1,2}$"
            }),
            Kind::Color => color(),
            Kind::Enum(values) => serde_json::json!({"type": "string", "enum": values}),
            Kind::Margin => margin_schema(),
            Kind::Scale => scale_schema(),
            Kind::GeoJson => serde_json::json!({
                "oneOf": [{"type": "object"}, {"type": "string"}]
            }),
            Kind::Array => serde_json::json!({"type": "array"}),
            Kind::Items(item) => serde_json::json!({
                "type": "array",
                "items": self.kind_schema(*item, path, filter),
            }),
            Kind::Tuple(items) => {
                let prefix: Vec<_> = items
                    .iter()
                    .map(|k| self.kind_schema(*k, path, filter))
                    .collect();
                serde_json::json!({
                    "type": "array",
                    "prefixItems": prefix,
                    "minItems": items.len(),
                    "maxItems": items.len(),
                    "items": false,
                })
            }
            Kind::AnyOf(variants) => {
                let schemas: Vec<_> = variants
                    .iter()
                    .map(|k| self.kind_schema(*k, path, filter))
                    .collect();
                serde_json::json!({"anyOf": schemas})
            }
            Kind::NumberArray => serde_json::json!({
                "type": "array",
                "items": {"type": ["number", "null"]}
            }),
            Kind::StringArray => serde_json::json!({
                "type": "array",
                "items": {"type": "string"}
            }),
            Kind::ColorArray => serde_json::json!({
                "type": "array",
                "items": {"anyOf": [color(), {"type": "null"}]}
            }),
            Kind::MarkValue => serde_json::json!({
                "oneOf": [
                    {"type": "number"},
                    {"type": "string", "enum": ["average", "min", "max"]}
                ]
            }),
            Kind::XValue => serde_json::json!({
                "type": ["number", "string"],
                "description": "Numeric x value or date / date-time string (e.g. \"2024-01-05\")."
            }),
            Kind::XValues => serde_json::json!({
                "type": "array",
                "items": {"type": ["number", "string", "null"]}
            }),
            Kind::Object(fields) => self.object_schema(fields, path, filter),
            Kind::ArrayOf(fields) if std::ptr::eq(fields, TREE_NODE_FIELDS) => {
                self.uses_tree_node = true;
                serde_json::json!({"type": "array", "items": {"$ref": "#/$defs/tree_node"}})
            }
            Kind::ArrayOf(fields) => {
                let items = self.object_schema(fields, path, filter);
                serde_json::json!({"type": "array", "items": items})
            }
            Kind::SelfArray => {
                self.uses_tree_node = true;
                serde_json::json!({"type": "array", "items": {"$ref": "#/$defs/tree_node"}})
            }
            Kind::ScalarMap => serde_json::json!({
                "type": "object",
                "additionalProperties": {"type": ["string", "number", "boolean"]}
            }),
        }
    }
}

/// What the default column of the reference says.
enum DocDefault {
    None,
    /// A JSON value: `` `600` ``, `` `"light"` ``, `` `[1, 3, 5]` ``, or a
    /// bare string such as `` `#EE6666` ``.
    Value(serde_json::Value),
    /// Words: `theme`, `auto`.
    Note(&'static str),
}

fn parse_default(cell: &'static str) -> DocDefault {
    let cell = cell.trim();
    if cell.is_empty() {
        return DocDefault::None;
    }
    match cell
        .strip_prefix('`')
        .and_then(|c| c.strip_suffix('`'))
        .filter(|c| !c.contains('`'))
    {
        Some(code) => match serde_json::from_str(code) {
            Ok(value) => DocDefault::Value(value),
            // Not JSON: a bare string such as `#EE6666`, unless it was meant
            // to be an object or an array.
            Err(_) if code.starts_with(['{', '[']) => DocDefault::Note(cell),
            Err(_) => DocDefault::Value(serde_json::Value::String(code.to_string())),
        },
        None if cell == "theme" => DocDefault::Note("from the theme"),
        None if cell == "auto" => DocDefault::Note("sized to the content"),
        None => DocDefault::Note(cell),
    }
}

/// Returns a Draft 2020-12 JSON Schema of every JSON option accepted by
/// `chart_type`; the same as [`chart_json_schema_with`] at
/// [`SchemaLevel::Full`].
///
/// Generated from the internal validation field tables and [`list_themes`],
/// so the schema stays in lockstep with `from_json`; the descriptions,
/// defaults and the example come from the JSON reference (`docs/json.md`).
/// Returns [`Error::Params`] listing all valid chart types when `chart_type`
/// is unknown.
pub fn chart_json_schema(chart_type: &str) -> Result<serde_json::Value> {
    chart_json_schema_with(chart_type, SchemaLevel::Full)
}

/// Returns a Draft 2020-12 JSON Schema of the JSON options of `chart_type`
/// at the given [`SchemaLevel`].
///
/// Every property carries the `description` (and, where there is one, the
/// `default`) of the JSON reference, and the root carries the chart's
/// example in `examples`. Use [`SchemaLevel::Essential`] for the
/// `inputSchema` of an LLM tool and [`SchemaLevel::Full`] when the model
/// asks for more.
///
/// ```
/// use charts_rs::{SchemaLevel, chart_json_schema_with};
///
/// let schema = chart_json_schema_with("bar", SchemaLevel::Essential).unwrap();
/// assert!(schema["properties"]["series_list"].is_object());
/// assert!(schema["properties"].get("grid_stroke_color").is_none());
/// ```
pub fn chart_json_schema_with(chart_type: &str, level: SchemaLevel) -> Result<serde_json::Value> {
    let meta = chart_schema_meta(chart_type)?;
    let reference = super::schema_doc::reference();
    let mut builder = SchemaBuilder {
        chart_type,
        level,
        essential: vec![],
        uses_tree_node: false,
    };
    let filter = match level {
        SchemaLevel::Full => Filter::All,
        SchemaLevel::Essential => {
            let (common, y_axis, own) = essential_paths(chart_type);
            if common {
                builder.essential.extend_from_slice(COMMON_ESSENTIAL);
            }
            builder.essential.extend_from_slice(y_axis);
            builder.essential.extend_from_slice(own);
            Filter::Essential
        }
    };
    let properties = builder.object(meta.tables(), "", filter);

    let mut description = reference
        .intro(chart_type)
        .map(super::schema_doc::plain)
        .unwrap_or_else(|| meta.description.to_string());
    if level == SchemaLevel::Essential {
        description.push_str(
            " Only the essential keys are listed; every other key of the full schema is accepted as well.",
        );
    }

    let mut root = serde_json::Map::new();
    root.insert(
        "$schema".to_string(),
        "https://json-schema.org/draft/2020-12/schema".into(),
    );
    root.insert("title".to_string(), meta.title.into());
    root.insert("description".to_string(), description.into());
    root.insert("type".to_string(), "object".into());
    root.insert(
        "properties".to_string(),
        serde_json::Value::Object(properties),
    );
    if !meta.required.is_empty() {
        root.insert("required".to_string(), serde_json::json!(meta.required));
    }
    root.insert(
        "additionalProperties".to_string(),
        serde_json::Value::Bool(level == SchemaLevel::Essential),
    );
    if let Some(example) = chart_example(chart_type)? {
        root.insert("examples".to_string(), serde_json::json!([example]));
    }
    if builder.uses_tree_node {
        let tree_props = builder.object(&[TREE_NODE_FIELDS], "series_data", Filter::All);
        root.insert(
            "$defs".to_string(),
            serde_json::json!({
                "tree_node": {
                    "type": "object",
                    "description": "Recursive hierarchical tree node.",
                    "properties": tree_props,
                    "additionalProperties": false
                }
            }),
        );
    }
    Ok(serde_json::Value::Object(root))
}

/// Returns the example options of `chart_type` from the JSON reference
/// (`docs/json.md`): a document that renders as is, handy as a few-shot
/// example for an LLM. `Ok(None)` when the reference has none.
///
/// Returns [`Error::Params`] listing all valid chart types when `chart_type`
/// is unknown.
pub fn chart_example(chart_type: &str) -> Result<Option<serde_json::Value>> {
    chart_schema_meta(chart_type)?;
    Ok(super::schema_doc::reference()
        .example(chart_type)
        .and_then(|json| serde_json::from_str(json).ok()))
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
fn max_source_bytes_for(chart_type: &str, limits: &RenderLimits) -> Option<usize> {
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

fn validate_chart_json_inner(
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
                && let Err(err) = super::mermaid::mermaid_validate(src)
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
                && let Err(err) = super::dot::dot_validate(src)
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
                && let Err(err) = super::wavedrom::wavedrom_validate(src)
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
                && let Err(err) = super::svgbob::svgbob_validate(src)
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
                && let Err(err) = super::c4::c4_validate(src)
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
                && let Err(err) = super::dbml::dbml_validate(src)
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
                && let Err(err) = super::plantuml::plantuml_validate(src)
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
                && let Err(err) = super::d2::d2_validate(src)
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
        && let Err(err) = super::mermaid::mermaid_validate(src)
    {
        push_diagram_validation_issue(&mut issues, "mermaid_syntax", "source".to_string(), err);
    }

    #[cfg(feature = "dot")]
    if chart_type == "dot"
        && issues.len() < MAX_VALIDATION_ISSUES
        && let Some(src) = options.get("source").and_then(|v| v.as_str())
        && limits.is_none_or(|lim| src.len() <= lim.max_dot_source)
        && let Err(err) = super::dot::dot_validate(src)
    {
        push_diagram_validation_issue(&mut issues, "dot_syntax", "source".to_string(), err);
    }

    #[cfg(feature = "wavedrom")]
    if chart_type == "wavedrom"
        && issues.len() < MAX_VALIDATION_ISSUES
        && let Some(src) = options.get("source").and_then(|v| v.as_str())
        && limits.is_none_or(|lim| src.len() <= lim.max_wavedrom_source)
        && let Err(err) = super::wavedrom::wavedrom_validate(src)
    {
        push_diagram_validation_issue(&mut issues, "wavedrom_syntax", "source".to_string(), err);
    }

    #[cfg(feature = "svgbob")]
    if chart_type == "svgbob"
        && issues.len() < MAX_VALIDATION_ISSUES
        && let Some(src) = options.get("source").and_then(|v| v.as_str())
        && limits.is_none_or(|lim| src.len() <= lim.max_svgbob_source)
        && let Err(err) = super::svgbob::svgbob_validate(src)
    {
        push_diagram_validation_issue(&mut issues, "svgbob_syntax", "source".to_string(), err);
    }

    #[cfg(feature = "c4")]
    if chart_type == "c4"
        && issues.len() < MAX_VALIDATION_ISSUES
        && let Some(src) = options.get("source").and_then(|v| v.as_str())
        && limits.is_none_or(|lim| src.len() <= lim.max_c4_source)
        && let Err(err) = super::c4::c4_validate(src)
    {
        push_diagram_validation_issue(&mut issues, "c4_syntax", "source".to_string(), err);
    }

    #[cfg(feature = "dbml")]
    if chart_type == "dbml"
        && issues.len() < MAX_VALIDATION_ISSUES
        && let Some(src) = options.get("source").and_then(|v| v.as_str())
        && limits.is_none_or(|lim| src.len() <= lim.max_dbml_source)
        && let Err(err) = super::dbml::dbml_validate(src)
    {
        push_diagram_validation_issue(&mut issues, "dbml_syntax", "source".to_string(), err);
    }

    #[cfg(feature = "plantuml")]
    if chart_type == "plantuml"
        && issues.len() < MAX_VALIDATION_ISSUES
        && let Some(src) = options.get("source").and_then(|v| v.as_str())
        && limits.is_none_or(|lim| src.len() <= lim.max_plantuml_source)
        && let Err(err) = super::plantuml::plantuml_validate(src)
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
        && let Err(err) = super::d2::d2_validate(src)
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
        && let Err((line, message)) = super::sunburst_chart::validate_folded_syntax(folded)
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
    let (_, _, venn_issues) = super::venn_chart::inspect_venn_json(data_val);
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
    let feature = super::error_codes::classify_diagram_feature(lang, inner_code, &message);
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

/// Parses a JSON options document for `chart_type` and renders it directly to
/// an SVG string.
///
/// Supports every chart type returned by [`list_chart_types`] (including
/// `"multi"`, `"mermaid"`, `"dot"`, `"dbml"`, `"wavedrom"`, `"svgbob"`,
/// `"plantuml"`, `"c4"`, and `"d2"` when their optional features are enabled).
/// Returns [`Error::Params`] listing all valid chart types when `chart_type` is
/// unknown.
pub fn render_chart_from_json(chart_type: &str, json: &str) -> Result<String> {
    match chart_type {
        "bar" => BarChart::from_json(json)?.svg(),
        "box_plot" => BoxPlotChart::from_json(json)?.svg(),
        "bullet" => BulletChart::from_json(json)?.svg(),
        #[cfg(feature = "c4")]
        "c4" => C4Chart::from_json(json)?.svg(),
        "calendar" => CalendarChart::from_json(json)?.svg(),
        "candlestick" => CandlestickChart::from_json(json)?.svg(),
        "chord" => ChordChart::from_json(json)?.svg(),
        #[cfg(feature = "d2")]
        "d2" => D2Chart::from_json(json)?.svg(),
        #[cfg(feature = "dbml")]
        "dbml" => DbmlChart::from_json(json)?.svg(),
        #[cfg(feature = "dot")]
        "dot" => DotChart::from_json(json)?.svg(),
        "funnel" => FunnelChart::from_json(json)?.svg(),
        "gantt" => GanttChart::from_json(json)?.svg(),
        "gauge" => GaugeChart::from_json(json)?.svg(),
        "graph" => GraphChart::from_json(json)?.svg(),
        "heatmap" => HeatmapChart::from_json(json)?.svg(),
        "histogram" => HistogramChart::from_json(json)?.svg(),
        "horizontal_bar" => HorizontalBarChart::from_json(json)?.svg(),
        "line" => LineChart::from_json(json)?.svg(),
        "lines" => LinesChart::from_json(json)?.svg(),
        "map" => MapChart::from_json(json)?.svg(),
        #[cfg(feature = "mermaid")]
        "mermaid" => MermaidChart::from_json(json)?.svg(),
        "multi" => MultiChart::from_json(json)?.svg(),
        "parallel" => ParallelChart::from_json(json)?.svg(),
        "pie" => PieChart::from_json(json)?.svg(),
        #[cfg(feature = "plantuml")]
        "plantuml" => PlantUmlChart::from_json(json)?.svg(),
        "polar_bar" => PolarBarChart::from_json(json)?.svg(),
        "radar" => RadarChart::from_json(json)?.svg(),
        "sankey" => SankeyChart::from_json(json)?.svg(),
        "scatter" => ScatterChart::from_json(json)?.svg(),
        "stat" => StatChart::from_json(json)?.svg(),
        "sunburst" => SunburstChart::from_json(json)?.svg(),
        #[cfg(feature = "svgbob")]
        "svgbob" => SvgbobChart::from_json(json)?.svg(),
        "table" => TableChart::from_json(json)?.svg(),
        "theme_river" => ThemeRiverChart::from_json(json)?.svg(),
        "timeline" => TimelineChart::from_json(json)?.svg(),
        "tree" => TreeChart::from_json(json)?.svg(),
        "treemap" => TreemapChart::from_json(json)?.svg(),
        "venn" => VennChart::from_json(json)?.svg(),
        "waterfall" => WaterfallChart::from_json(json)?.svg(),
        #[cfg(feature = "wavedrom")]
        "wavedrom" => WaveDromChart::from_json(json)?.svg(),
        "word_cloud" => WordCloudChart::from_json(json)?.svg(),
        _ => Err(unknown_chart_type(chart_type)),
    }
}

/// Renders a pre-parsed JSON options value for `chart_type` directly to SVG.
///
/// Equivalent to serializing `options` and passing it to
/// [`render_chart_from_json`]. Returns [`Error::Params`] listing all valid
/// chart types when `chart_type` is unknown.
pub fn render_chart_from_value(chart_type: &str, options: &serde_json::Value) -> Result<String> {
    chart_schema_meta(chart_type)?;
    let json = serde_json::to_string(options)?;
    render_chart_from_json(chart_type, &json)
}

/// Resource bounds enforced by [`render_chart_from_json_with_limits`],
/// [`render_chart_from_value_with_limits`],
/// [`validate_chart_json_with_limits`], [`render_diagram_with_limits`](crate::render_diagram_with_limits),
/// and [`validate_diagram_with_limits`](crate::validate_diagram_with_limits).
///
/// Designed for HTTP / MCP servers rendering untrusted JSON payloads and diagrams.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct RenderLimits {
    /// Maximum accepted JSON payload size in bytes (default: 1 MiB).
    pub max_json_bytes: usize,
    /// Maximum accepted canvas `width` or `height` in pixels (default: 8192).
    pub max_canvas_side: f32,
    /// Maximum total elements across all JSON arrays (default: 100,000).
    pub max_data_points: usize,
    /// Maximum Mermaid `source` string length in bytes (default: 64 KiB).
    pub max_mermaid_source: usize,
    /// Maximum Graphviz DOT `source` string length in bytes (default: 64 KiB).
    pub max_dot_source: usize,
    /// Maximum WaveDrom `source` string length in bytes (default: 64 KiB).
    pub max_wavedrom_source: usize,
    /// Maximum svgbob `source` string length in bytes (default: 64 KiB).
    pub max_svgbob_source: usize,
    /// Maximum C4 diagram `source` string length in bytes (default: 64 KiB).
    pub max_c4_source: usize,
    /// Maximum DBML `source` string length in bytes (default: 64 KiB).
    pub max_dbml_source: usize,
    /// Maximum PlantUML `source` string length in bytes (default: 64 KiB).
    pub max_plantuml_source: usize,
    /// Maximum D2 `source` string length in bytes (default: 64 KiB).
    pub max_d2_source: usize,
    /// Maximum diagram `source` string length in bytes for
    /// [`render_diagram_with_limits`](crate::render_diagram_with_limits) and
    /// [`validate_diagram_with_limits`](crate::validate_diagram_with_limits)
    /// (default: 64 KiB).
    pub max_diagram_source: usize,
    /// Maximum total nodes/items across charts, source transpilers, and diagram
    /// languages (default: 2,000). Accumulated across `multi` children.
    pub max_nodes: usize,
    /// Maximum total edges/links across charts, source transpilers, and diagram
    /// languages (default: 8,000). Accumulated across `multi` children.
    pub max_edges: usize,
    /// Maximum hierarchical nesting depth across JSON trees, containers,
    /// subgraphs, states, and structured inputs (default: 64).
    pub max_nesting_depth: usize,
    /// Deterministic computational work budget (step units, never wall-clock)
    /// shared across layout optimization and density estimation (default: 2,000,000).
    pub max_layout_work: u64,
    /// Maximum rendered SVG string byte length allowed from `_with_limits`
    /// renderers (default: 16 MiB).
    pub max_svg_bytes: usize,
}

impl Default for RenderLimits {
    fn default() -> Self {
        Self {
            max_json_bytes: 1024 * 1024,
            max_canvas_side: 8192.0,
            max_data_points: 100_000,
            max_mermaid_source: 64 * 1024,
            max_dot_source: 64 * 1024,
            max_wavedrom_source: 64 * 1024,
            max_svgbob_source: 64 * 1024,
            max_c4_source: 64 * 1024,
            max_dbml_source: 64 * 1024,
            max_plantuml_source: 64 * 1024,
            max_d2_source: 64 * 1024,
            max_diagram_source: 64 * 1024,
            max_nodes: 2_000,
            max_edges: 8_000,
            max_nesting_depth: 64,
            max_layout_work: 2_000_000,
            max_svg_bytes: 16 * 1024 * 1024,
        }
    }
}

fn count_data_points(
    value: &serde_json::Value,
    max: usize,
    depth: usize,
    max_depth: usize,
    count: &mut usize,
    depth_exceeded: &mut bool,
) {
    if *count > max || *depth_exceeded {
        return;
    }
    if depth > max_depth {
        *depth_exceeded = true;
        return;
    }
    match value {
        serde_json::Value::Array(items) => {
            *count = count.saturating_add(items.len());
            if *count > max {
                return;
            }
            for item in items {
                count_data_points(item, max, depth + 1, max_depth, count, depth_exceeded);
                if *count > max || *depth_exceeded {
                    return;
                }
            }
        }
        serde_json::Value::Object(map) => {
            for v in map.values() {
                count_data_points(v, max, depth + 1, max_depth, count, depth_exceeded);
                if *count > max || *depth_exceeded {
                    return;
                }
            }
        }
        _ => {}
    }
}

fn format_child_field(child_index: Option<usize>, field: &str) -> String {
    match child_index {
        Some(i) => format!("child_charts[{i}].{field}"),
        None => field.to_string(),
    }
}

fn check_canvas_sides(
    obj: &serde_json::Map<String, serde_json::Value>,
    child_index: Option<usize>,
    limits: &RenderLimits,
    issues: &mut Vec<ValidationIssue>,
    limit: usize,
) {
    for side in ["width", "height"] {
        if issues.len() >= limit {
            break;
        }
        if let Some(n) = obj.get(side).and_then(|v| v.as_f64())
            && n > limits.max_canvas_side as f64
        {
            let path = format_child_field(child_index, side);
            issues.push(ValidationIssue {
                code: "limit_exceeded",
                path: path.clone(),
                message: format!(
                    "field `{path}` ({n}) exceeds max_canvas_side ({})",
                    limits.max_canvas_side
                ),
                expected: Some(format!("<= {}", limits.max_canvas_side)),
                suggestion: None,
                line: None,
                feature: Some("limit.max_canvas_side"),
            });
        }
    }
}

fn check_source_limit(
    obj: &serde_json::Map<String, serde_json::Value>,
    child_index: Option<usize>,
    chart_type: &str,
    limits: &RenderLimits,
    issues: &mut Vec<ValidationIssue>,
    limit: usize,
) {
    if issues.len() >= limit {
        return;
    }
    let (label, field_name, max_bytes) = match chart_type {
        "mermaid" => ("Mermaid", "max_mermaid_source", limits.max_mermaid_source),
        "dot" => ("DOT", "max_dot_source", limits.max_dot_source),
        "wavedrom" => (
            "WaveDrom",
            "max_wavedrom_source",
            limits.max_wavedrom_source,
        ),
        "svgbob" => ("svgbob", "max_svgbob_source", limits.max_svgbob_source),
        "c4" => ("C4", "max_c4_source", limits.max_c4_source),
        "dbml" => ("DBML", "max_dbml_source", limits.max_dbml_source),
        "plantuml" => (
            "PlantUML",
            "max_plantuml_source",
            limits.max_plantuml_source,
        ),
        "d2" => ("D2", "max_d2_source", limits.max_d2_source),
        _ => return,
    };
    if let Some(src) = obj.get("source").and_then(|v| v.as_str())
        && src.len() > max_bytes
    {
        issues.push(ValidationIssue {
            code: "limit_exceeded",
            path: format_child_field(child_index, "source"),
            message: format!(
                "{label} source ({} bytes) exceeds {field_name} ({max_bytes})",
                src.len()
            ),
            expected: Some(format!("<= {max_bytes} bytes")),
            suggestion: None,
            line: None,
            feature: Some("limit.max_source_bytes"),
        });
    }
}

struct StructuralUsage {
    nodes: usize,
    edges: usize,
    work: u64,
}

fn check_child_structural_limits(
    chart_type: &str,
    obj: &serde_json::Map<String, serde_json::Value>,
    child_index: Option<usize>,
    limits: &RenderLimits,
    usage: &mut StructuralUsage,
    issues: &mut Vec<ValidationIssue>,
    limit: usize,
) {
    use std::collections::HashSet;

    match chart_type {
        "graph" => {
            let mut names: HashSet<&str> = HashSet::new();
            if let Some(nodes) = obj.get("nodes").and_then(|v| v.as_array()) {
                for node in nodes {
                    if let Some(name) = node.get("name").and_then(|v| v.as_str())
                        && !name.is_empty()
                    {
                        names.insert(name);
                    }
                }
            }
            let mut edges = 0usize;
            if let Some(links) = obj.get("links").and_then(|v| v.as_array()) {
                for link in links {
                    if let (Some(src), Some(dst)) = (
                        link.get("source").and_then(|v| v.as_str()),
                        link.get("target").and_then(|v| v.as_str()),
                    ) && !src.is_empty()
                        && !dst.is_empty()
                    {
                        names.insert(src);
                        names.insert(dst);
                        if src != dst {
                            edges += 1;
                        }
                    }
                }
            }
            usage.nodes = usage.nodes.saturating_add(names.len());
            usage.edges = usage.edges.saturating_add(edges);
            if usage.nodes > limits.max_nodes && issues.len() < limit {
                let field = if obj.contains_key("nodes") {
                    "nodes"
                } else {
                    "links"
                };
                issues.push(ValidationIssue {
                    code: "limit_exceeded",
                    path: format_child_field(child_index, field),
                    message: format!(
                        "node count ({}) exceeds max_nodes ({})",
                        usage.nodes, limits.max_nodes
                    ),
                    expected: Some(format!("<= {}", limits.max_nodes)),
                    suggestion: None,
                    line: None,
                    feature: Some("limit.max_nodes"),
                });
            }
            if usage.edges > limits.max_edges && issues.len() < limit {
                issues.push(ValidationIssue {
                    code: "limit_exceeded",
                    path: format_child_field(child_index, "links"),
                    message: format!(
                        "edge count ({}) exceeds max_edges ({})",
                        usage.edges, limits.max_edges
                    ),
                    expected: Some(format!("<= {}", limits.max_edges)),
                    suggestion: None,
                    line: None,
                    feature: Some("limit.max_edges"),
                });
            }
        }
        "sankey" => {
            let mut names: HashSet<&str> = HashSet::new();
            if let Some(nodes) = obj.get("nodes").and_then(|v| v.as_array()) {
                for node in nodes {
                    if let Some(name) = node.get("name").and_then(|v| v.as_str())
                        && !name.is_empty()
                    {
                        names.insert(name);
                    }
                }
            }
            let mut edges = 0usize;
            if let Some(links) = obj.get("links").and_then(|v| v.as_array()) {
                for link in links {
                    if let (Some(src), Some(dst), Some(val)) = (
                        link.get("source").and_then(|v| v.as_str()),
                        link.get("target").and_then(|v| v.as_str()),
                        link.get("value").and_then(|v| v.as_f64()),
                    ) && !src.is_empty()
                        && !dst.is_empty()
                        && src != dst
                        && val.is_finite()
                        && val > 0.0
                    {
                        names.insert(src);
                        names.insert(dst);
                        edges += 1;
                    }
                }
            }
            usage.nodes = usage.nodes.saturating_add(names.len());
            usage.edges = usage.edges.saturating_add(edges);
            if usage.nodes > limits.max_nodes && issues.len() < limit {
                let field = if obj.contains_key("nodes") {
                    "nodes"
                } else {
                    "links"
                };
                issues.push(ValidationIssue {
                    code: "limit_exceeded",
                    path: format_child_field(child_index, field),
                    message: format!(
                        "node count ({}) exceeds max_nodes ({})",
                        usage.nodes, limits.max_nodes
                    ),
                    expected: Some(format!("<= {}", limits.max_nodes)),
                    suggestion: None,
                    line: None,
                    feature: Some("limit.max_nodes"),
                });
            }
            if usage.edges > limits.max_edges && issues.len() < limit {
                issues.push(ValidationIssue {
                    code: "limit_exceeded",
                    path: format_child_field(child_index, "links"),
                    message: format!(
                        "edge count ({}) exceeds max_edges ({})",
                        usage.edges, limits.max_edges
                    ),
                    expected: Some(format!("<= {}", limits.max_edges)),
                    suggestion: None,
                    line: None,
                    feature: Some("limit.max_edges"),
                });
            }
        }
        "chord" => {
            let mut names: HashSet<&str> = HashSet::new();
            if let Some(nodes) = obj.get("nodes").and_then(|v| v.as_array()) {
                for node in nodes {
                    if let Some(name) = node.get("name").and_then(|v| v.as_str())
                        && !name.is_empty()
                    {
                        names.insert(name);
                    }
                }
            }
            let mut edges = 0usize;
            if let Some(links) = obj.get("links").and_then(|v| v.as_array()) {
                for link in links {
                    if let (Some(src), Some(dst), Some(val)) = (
                        link.get("source").and_then(|v| v.as_str()),
                        link.get("target").and_then(|v| v.as_str()),
                        link.get("value").and_then(|v| v.as_f64()),
                    ) && !src.is_empty()
                        && !dst.is_empty()
                        && val.is_finite()
                        && val > 0.0
                    {
                        names.insert(src);
                        names.insert(dst);
                        edges += 1;
                    }
                }
            }
            let v = names.len();
            usage.nodes = usage.nodes.saturating_add(v);
            usage.edges = usage.edges.saturating_add(edges);
            let work = (v as u64)
                .saturating_mul(edges as u64)
                .saturating_add((v as u64).saturating_mul(v as u64))
                .saturating_add(edges as u64);
            usage.work = usage.work.saturating_add(work);
            if usage.nodes > limits.max_nodes && issues.len() < limit {
                issues.push(ValidationIssue {
                    code: "limit_exceeded",
                    path: format_child_field(child_index, "nodes"),
                    message: format!(
                        "node count ({}) exceeds max_nodes ({})",
                        usage.nodes, limits.max_nodes
                    ),
                    expected: Some(format!("<= {}", limits.max_nodes)),
                    suggestion: None,
                    line: None,
                    feature: Some("limit.max_nodes"),
                });
            }
            if usage.edges > limits.max_edges && issues.len() < limit {
                issues.push(ValidationIssue {
                    code: "limit_exceeded",
                    path: format_child_field(child_index, "links"),
                    message: format!(
                        "edge count ({}) exceeds max_edges ({})",
                        usage.edges, limits.max_edges
                    ),
                    expected: Some(format!("<= {}", limits.max_edges)),
                    suggestion: None,
                    line: None,
                    feature: Some("limit.max_edges"),
                });
            }
            if usage.work > limits.max_layout_work && issues.len() < limit {
                issues.push(ValidationIssue {
                    code: "limit_exceeded",
                    path: format_child_field(child_index, "links"),
                    message: format!(
                        "chord layout work ({}) exceeds max_layout_work ({})",
                        usage.work, limits.max_layout_work
                    ),
                    expected: Some(format!("<= {}", limits.max_layout_work)),
                    suggestion: None,
                    line: None,
                    feature: Some("limit.max_layout_work"),
                });
            }
        }
        "tree" | "treemap" | "sunburst" => {
            if let Some(roots) = obj.get("series_data").and_then(|v| v.as_array()) {
                let mut stack: Vec<(&serde_json::Value, usize)> =
                    roots.iter().rev().map(|r| (r, 0)).collect();
                let mut node_count = 0usize;
                let mut reported_nesting = issues
                    .iter()
                    .any(|i| i.feature == Some("limit.max_nesting_depth"));
                while let Some((node, depth)) = stack.pop() {
                    if depth > limits.max_nesting_depth {
                        if !reported_nesting && issues.len() < limit {
                            issues.push(ValidationIssue {
                                code: "limit_exceeded",
                                path: format_child_field(child_index, "series_data"),
                                message: format!(
                                    "nesting depth ({depth}) exceeds max_nesting_depth ({})",
                                    limits.max_nesting_depth
                                ),
                                expected: Some(format!("<= {}", limits.max_nesting_depth)),
                                suggestion: None,
                                line: None,
                                feature: Some("limit.max_nesting_depth"),
                            });
                            reported_nesting = true;
                        }
                        continue;
                    }
                    node_count = node_count.saturating_add(1);
                    if usage.nodes.saturating_add(node_count) > limits.max_nodes {
                        break;
                    }
                    if let Some(children) = node.get("children").and_then(|v| v.as_array()) {
                        for child in children.iter().rev() {
                            stack.push((child, depth + 1));
                        }
                    }
                }
                usage.nodes = usage.nodes.saturating_add(node_count);
                if usage.nodes > limits.max_nodes && issues.len() < limit {
                    issues.push(ValidationIssue {
                        code: "limit_exceeded",
                        path: format_child_field(child_index, "series_data"),
                        message: format!(
                            "node count ({}) exceeds max_nodes ({})",
                            usage.nodes, limits.max_nodes
                        ),
                        expected: Some(format!("<= {}", limits.max_nodes)),
                        suggestion: None,
                        line: None,
                        feature: Some("limit.max_nodes"),
                    });
                }
            } else if chart_type == "sunburst"
                && let Some(folded) = obj.get("folded").and_then(|v| v.as_str())
            {
                let stats = super::sunburst_chart::folded_structural_stats(folded);
                if stats.max_depth > limits.max_nesting_depth && issues.len() < limit {
                    issues.push(ValidationIssue {
                        code: "limit_exceeded",
                        path: format_child_field(child_index, "folded"),
                        message: format!(
                            "nesting depth ({}) exceeds max_nesting_depth ({})",
                            stats.max_depth, limits.max_nesting_depth
                        ),
                        expected: Some(format!("<= {}", limits.max_nesting_depth)),
                        suggestion: None,
                        line: None,
                        feature: Some("limit.max_nesting_depth"),
                    });
                }
                usage.nodes = usage
                    .nodes
                    .saturating_add(stats.line_count.max(stats.node_count));
                if usage.nodes > limits.max_nodes && issues.len() < limit {
                    issues.push(ValidationIssue {
                        code: "limit_exceeded",
                        path: format_child_field(child_index, "folded"),
                        message: format!(
                            "node count ({}) exceeds max_nodes ({})",
                            usage.nodes, limits.max_nodes
                        ),
                        expected: Some(format!("<= {}", limits.max_nodes)),
                        suggestion: None,
                        line: None,
                        feature: Some("limit.max_nodes"),
                    });
                }
            } else if chart_type == "treemap"
                && let Some(series) = obj.get("series_list").and_then(|v| v.as_array())
            {
                usage.nodes = usage.nodes.saturating_add(series.len());
                if usage.nodes > limits.max_nodes && issues.len() < limit {
                    issues.push(ValidationIssue {
                        code: "limit_exceeded",
                        path: format_child_field(child_index, "series_list"),
                        message: format!(
                            "node count ({}) exceeds max_nodes ({})",
                            usage.nodes, limits.max_nodes
                        ),
                        expected: Some(format!("<= {}", limits.max_nodes)),
                        suggestion: None,
                        line: None,
                        feature: Some("limit.max_nodes"),
                    });
                }
            }
        }
        "word_cloud" => {
            let count = obj
                .get("words")
                .and_then(|v| v.as_array())
                .map(|words| {
                    words
                        .iter()
                        .filter(|w| {
                            w.get("name")
                                .and_then(|n| n.as_str())
                                .is_some_and(|s| !s.trim().is_empty())
                                && w.get("value")
                                    .and_then(|v| v.as_f64())
                                    .is_some_and(|v| v.is_finite() && v > 0.0)
                        })
                        .count()
                })
                .unwrap_or(0);
            usage.nodes = usage.nodes.saturating_add(count);
            if usage.nodes > limits.max_nodes && issues.len() < limit {
                issues.push(ValidationIssue {
                    code: "limit_exceeded",
                    path: format_child_field(child_index, "words"),
                    message: format!(
                        "node count ({}) exceeds max_nodes ({})",
                        usage.nodes, limits.max_nodes
                    ),
                    expected: Some(format!("<= {}", limits.max_nodes)),
                    suggestion: None,
                    line: None,
                    feature: Some("limit.max_nodes"),
                });
            }
        }
        "histogram" => {
            if let Some(bins) = obj.get("bin_count").and_then(|v| v.as_u64()) {
                let capped = (bins as usize).min(1000);
                usage.nodes = usage.nodes.saturating_add(capped);
                if usage.nodes > limits.max_nodes && issues.len() < limit {
                    issues.push(ValidationIssue {
                        code: "limit_exceeded",
                        path: format_child_field(child_index, "bin_count"),
                        message: format!(
                            "node count ({}) exceeds max_nodes ({})",
                            usage.nodes, limits.max_nodes
                        ),
                        expected: Some(format!("<= {}", limits.max_nodes)),
                        suggestion: None,
                        line: None,
                        feature: Some("limit.max_nodes"),
                    });
                }
            }
        }
        "scatter" => {
            if let Some(contour) = obj.get("contour").and_then(|v| v.as_object()) {
                let raw_levels =
                    contour.get("levels").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                let raw_grid = contour
                    .get("grid_size")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0) as usize;
                let levels = if raw_levels == 0 {
                    4
                } else {
                    raw_levels.min(8)
                };
                let cells = if raw_grid == 0 {
                    64
                } else {
                    raw_grid.clamp(16, 128)
                };
                let stride = if obj.get("bubble").and_then(|v| v.as_bool()).unwrap_or(false) {
                    3usize
                } else {
                    2usize
                };
                if let Some(series_list) = obj.get("series_list").and_then(|v| v.as_array()) {
                    let mut scatter_work = 0u64;
                    let grid_pts = ((cells + 1) * (cells + 1)) as u64;
                    let trace_work = (levels * cells * cells) as u64;
                    for s in series_list {
                        if let Some(data) = s.get("data").and_then(|v| v.as_array()) {
                            let mut samples = 0u64;
                            for chunk in data.chunks_exact(stride) {
                                if chunk[0].as_f64().is_some_and(f64::is_finite)
                                    && chunk[1].as_f64().is_some_and(f64::is_finite)
                                {
                                    samples += 1;
                                }
                            }
                            if samples >= 8 {
                                scatter_work = scatter_work
                                    .saturating_add(samples.saturating_mul(grid_pts))
                                    .saturating_add(trace_work);
                            }
                        }
                    }
                    usage.work = usage.work.saturating_add(scatter_work);
                    if usage.work > limits.max_layout_work && issues.len() < limit {
                        issues.push(ValidationIssue {
                            code: "limit_exceeded",
                            path: format_child_field(child_index, "contour"),
                            message: format!(
                                "scatter 2D KDE work ({}) exceeds max_layout_work ({})",
                                usage.work, limits.max_layout_work
                            ),
                            expected: Some(format!("<= {}", limits.max_layout_work)),
                            suggestion: None,
                            line: None,
                            feature: Some("limit.max_layout_work"),
                        });
                    }
                }
            }
        }
        "box_plot" => {
            let uses_kde = obj
                .get("box_style")
                .and_then(|v| v.as_str())
                .is_some_and(|s| {
                    s.eq_ignore_ascii_case("violin") || s.eq_ignore_ascii_case("ridgeline")
                });
            let mut kde_work = 0u64;
            if let Some(vseries) = obj.get("violin_series").and_then(|v| v.as_array()) {
                for vs in vseries {
                    if let Some(rows) = vs.get("data").and_then(|v| v.as_array()) {
                        for row in rows {
                            if let Some(vals) = row.as_array() {
                                let count = vals
                                    .iter()
                                    .filter(|x| x.as_f64().is_some_and(f64::is_finite))
                                    .count() as u64;
                                if count >= 2 {
                                    kde_work = kde_work.saturating_add(count.saturating_mul(65));
                                }
                            }
                        }
                    }
                }
            }
            if uses_kde && let Some(bseries) = obj.get("box_series").and_then(|v| v.as_array()) {
                for bs in bseries {
                    if let Some(rows) = bs.get("data").and_then(|v| v.as_array()) {
                        kde_work =
                            kde_work.saturating_add((rows.len() as u64).saturating_mul(9 * 65));
                    }
                }
            }
            usage.work = usage.work.saturating_add(kde_work);
            if usage.work > limits.max_layout_work && issues.len() < limit {
                let field = if obj
                    .get("violin_series")
                    .and_then(|v| v.as_array())
                    .is_some_and(|a| !a.is_empty())
                {
                    "violin_series"
                } else {
                    "box_series"
                };
                issues.push(ValidationIssue {
                    code: "limit_exceeded",
                    path: format_child_field(child_index, field),
                    message: format!(
                        "violin 1D KDE work ({}) exceeds max_layout_work ({})",
                        usage.work, limits.max_layout_work
                    ),
                    expected: Some(format!("<= {}", limits.max_layout_work)),
                    suggestion: None,
                    line: None,
                    feature: Some("limit.max_layout_work"),
                });
            }
        }
        "venn" => {
            if let Some(data_val) = obj.get("data") {
                let (entries, sets, _) = super::venn_chart::inspect_venn_json(data_val);
                let count = entries.max(sets);
                usage.nodes = usage.nodes.saturating_add(count);
                if usage.nodes > limits.max_nodes && issues.len() < limit {
                    issues.push(ValidationIssue {
                        code: "limit_exceeded",
                        path: format_child_field(child_index, "data"),
                        message: format!(
                            "node count ({}) exceeds max_nodes ({})",
                            usage.nodes, limits.max_nodes
                        ),
                        expected: Some(format!("<= {}", limits.max_nodes)),
                        suggestion: None,
                        line: None,
                        feature: Some("limit.max_nodes"),
                    });
                }
            }
        }
        _ => {}
    }
}

fn check_limits(
    chart_type: &str,
    value: &serde_json::Value,
    limits: &RenderLimits,
    issues: &mut Vec<ValidationIssue>,
    limit: usize,
    validate_structural: bool,
) {
    if let Some(obj) = value.as_object() {
        check_canvas_sides(obj, None, limits, issues, limit);
        check_source_limit(obj, None, chart_type, limits, issues, limit);
        if chart_type == "multi"
            && let Some(children) = obj.get("child_charts").and_then(|v| v.as_array())
        {
            for (i, child) in children.iter().enumerate() {
                if issues.len() >= limit {
                    break;
                }
                if let Some(child_obj) = child.as_object() {
                    check_canvas_sides(child_obj, Some(i), limits, issues, limit);
                    if let Some(child_type) = child_obj.get("type").and_then(|v| v.as_str()) {
                        check_source_limit(child_obj, Some(i), child_type, limits, issues, limit);
                    }
                }
            }
        }
    }

    if issues.len() < limit {
        let mut points = 0usize;
        let mut depth_exceeded = false;
        let max_json_depth = limits.max_nesting_depth.saturating_mul(2).saturating_add(8);
        count_data_points(
            value,
            limits.max_data_points,
            0,
            max_json_depth,
            &mut points,
            &mut depth_exceeded,
        );
        if depth_exceeded
            && !issues
                .iter()
                .any(|i| i.feature == Some("limit.max_nesting_depth"))
        {
            issues.push(ValidationIssue {
                code: "limit_exceeded",
                path: String::new(),
                message: format!(
                    "nesting depth exceeds max_nesting_depth ({})",
                    limits.max_nesting_depth
                ),
                expected: Some(format!("<= {}", limits.max_nesting_depth)),
                suggestion: None,
                line: None,
                feature: Some("limit.max_nesting_depth"),
            });
        }
        if points > limits.max_data_points && issues.len() < limit {
            issues.push(ValidationIssue {
                code: "limit_exceeded",
                path: String::new(),
                message: format!(
                    "total array elements exceed max_data_points ({})",
                    limits.max_data_points
                ),
                expected: Some(format!("<= {}", limits.max_data_points)),
                suggestion: None,
                line: None,
                feature: Some("limit.max_data_points"),
            });
        }
    }

    if validate_structural
        && issues.len() < limit
        && let Some(obj) = value.as_object()
    {
        let (nodes, edges, work) = super::limits::current_usage();
        let mut usage = StructuralUsage { nodes, edges, work };
        if chart_type == "multi" {
            if let Some(children) = obj.get("child_charts").and_then(|v| v.as_array()) {
                for (i, child) in children.iter().enumerate() {
                    if issues.len() >= limit {
                        break;
                    }
                    if let Some(child_obj) = child.as_object() {
                        let child_type = match child_obj.get("type").and_then(|v| v.as_str()) {
                            None | Some("") => "bar",
                            Some(s) => s,
                        };
                        check_child_structural_limits(
                            child_type,
                            child_obj,
                            Some(i),
                            limits,
                            &mut usage,
                            issues,
                            limit,
                        );
                    }
                }
            }
        } else {
            check_child_structural_limits(chart_type, obj, None, limits, &mut usage, issues, limit);
        }
    }
}

/// Like [`validate_chart_json`], plus [`RenderLimits`] enforcement
/// (`max_canvas_side`, `max_data_points`, `max_nodes`, `max_edges`,
/// `max_nesting_depth`, constructive `max_layout_work`, and `max_*_source`),
/// reporting violations with `code: "limit_exceeded"`.
pub fn validate_chart_json_with_limits(
    chart_type: &str,
    options: &serde_json::Value,
    limits: &RenderLimits,
) -> Result<Vec<ValidationIssue>> {
    let _guard = super::limits::LimitsGuard::enter(limits);
    let mut issues = validate_chart_json_inner(chart_type, options, Some(limits))?;
    if issues.len() < MAX_VALIDATION_ISSUES {
        check_limits(
            chart_type,
            options,
            limits,
            &mut issues,
            MAX_VALIDATION_ISSUES,
            true,
        );
        issues.truncate(MAX_VALIDATION_ISSUES);
    }
    Ok(issues)
}

/// Like [`render_chart_from_json`], enforcing [`RenderLimits`] before,
/// during, and after rendering (including `max_svg_bytes`).
pub fn render_chart_from_json_with_limits(
    chart_type: &str,
    json: &str,
    limits: &RenderLimits,
) -> Result<String> {
    chart_schema_meta(chart_type)?;
    if json.len() > limits.max_json_bytes {
        return Err(params(format!(
            "JSON payload ({} bytes) exceeds max_json_bytes ({})",
            json.len(),
            limits.max_json_bytes
        )));
    }
    let value: serde_json::Value = serde_json::from_str(json)?;
    let mut limit_issues = Vec::new();
    check_limits(chart_type, &value, limits, &mut limit_issues, 1, false);
    if let Some(issue) = limit_issues.into_iter().next() {
        if issue.feature == Some("limit.max_nesting_depth") {
            return Err(Error::LimitExceeded {
                limit: "max_nesting_depth",
                message: issue.message,
            });
        }
        return Err(params(issue.message));
    }
    let _guard = super::limits::LimitsGuard::enter(limits);
    let svg = render_chart_from_json(chart_type, json)?;
    super::limits::check_svg_bytes(&svg)?;
    Ok(svg)
}

/// Like [`render_chart_from_value`], enforcing [`RenderLimits`] before,
/// during, and after rendering (including `max_svg_bytes`).
pub fn render_chart_from_value_with_limits(
    chart_type: &str,
    options: &serde_json::Value,
    limits: &RenderLimits,
) -> Result<String> {
    chart_schema_meta(chart_type)?;
    let mut limit_issues = Vec::new();
    check_limits(chart_type, options, limits, &mut limit_issues, 1, false);
    if let Some(issue) = limit_issues.into_iter().next() {
        if issue.feature == Some("limit.max_nesting_depth") {
            return Err(Error::LimitExceeded {
                limit: "max_nesting_depth",
                message: issue.message,
            });
        }
        return Err(params(issue.message));
    }
    let json = serde_json::to_string(options)?;
    if json.len() > limits.max_json_bytes {
        return Err(params(format!(
            "JSON payload ({} bytes) exceeds max_json_bytes ({})",
            json.len(),
            limits.max_json_bytes
        )));
    }
    let _guard = super::limits::LimitsGuard::enter(limits);
    let svg = render_chart_from_json(chart_type, &json)?;
    super::limits::check_svg_bytes(&svg)?;
    Ok(svg)
}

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
        || super::theme::list_theme_name().iter().any(|t| t == s)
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
            if super::params::get_x_value(value).is_none() {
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
/// Default render entrypoints such as [`render_chart_from_value`] never invoke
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
/// explicit [`RepairOptions`] and optional [`RenderLimits`].
pub fn repair_chart_json_with_options(
    chart_type: &str,
    options: &serde_json::Value,
    repair_options: &RepairOptions,
    limits: Option<&RenderLimits>,
) -> Result<RepairOutcome> {
    let meta = chart_schema_meta(chart_type)?;
    let _guard = limits.map(super::limits::LimitsGuard::enter);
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

/// Catalog entry describing a chart type for discovery tools such as MCP
/// `list_chart_types`.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[non_exhaustive]
pub struct ChartInfo {
    /// Identifier passed to [`chart_json_schema_with`] and [`render_chart_from_json`].
    pub name: &'static str,
    /// Short human-readable title.
    pub title: &'static str,
    /// Concise description of the chart type.
    pub description: String,
    /// High-level group (`"core"` or `"diagram"`).
    pub category: &'static str,
    /// Workloads and data shapes this chart fits best.
    pub best_for: String,
    /// Situations where another chart or diagram type should be chosen instead.
    pub avoid_when: String,
    /// Enabled sibling chart types to consider instead (`list_chart_types` names).
    pub alternatives: Vec<&'static str>,
    /// Primary JSON keys carrying this chart's input data.
    pub primary_keys: Vec<&'static str>,
    /// Important JSON configuration keys (with dot notation for nested object/array fields).
    pub key_options: Vec<&'static str>,
    /// Concise usage hint or caveat.
    pub note: String,
    /// Minimal renderable JSON example from `docs/json.md`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub example: Option<serde_json::Value>,
}

/// Returns metadata and an example for every supported chart type in the same
/// alphabetical order as [`list_chart_types`].
pub fn chart_catalog() -> Vec<ChartInfo> {
    let reference = super::schema_doc::reference();
    let enabled = list_chart_types();
    enabled
        .iter()
        .map(|&name| {
            let meta = chart_schema_meta(name).expect("listed chart type has metadata");
            let description = reference
                .intro(name)
                .map(super::schema_doc::plain)
                .unwrap_or_else(|| meta.description.to_string());
            let example = chart_example(name).ok().flatten();
            let guide = reference.guide(name);
            ChartInfo {
                name,
                title: meta.title,
                description,
                category: guide.map_or("core", |g| g.category),
                best_for: guide
                    .map(|g| super::schema_doc::plain(g.best_for))
                    .unwrap_or_default(),
                avoid_when: guide
                    .map(|g| super::schema_doc::plain(g.avoid_when))
                    .unwrap_or_default(),
                alternatives: guide
                    .map(|g| {
                        g.alternatives
                            .iter()
                            .copied()
                            .filter(|alt| enabled.contains(alt))
                            .collect()
                    })
                    .unwrap_or_default(),
                primary_keys: guide.map_or_else(Vec::new, |g| g.primary_keys.clone()),
                key_options: guide.map_or_else(Vec::new, |g| g.key_options.clone()),
                note: guide
                    .map(|g| super::schema_doc::plain(g.note))
                    .unwrap_or_default(),
                example,
            }
        })
        .collect()
}

/// Disambiguation guidance across closely related chart or diagram types.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[non_exhaustive]
pub struct DisambiguationRule {
    /// Short topic heading grouping the candidate chart types.
    pub topic: &'static str,
    /// Enabled candidate chart types compared by this rule.
    pub chart_types: Vec<&'static str>,
    /// Concise rule explaining when to pick each candidate.
    pub rule: String,
}

/// Returns chart selection disambiguation rules parsed from `docs/json.md`,
/// filtered to chart types enabled in the current build.
pub fn chart_disambiguation_rules() -> Vec<DisambiguationRule> {
    let enabled = list_chart_types();
    super::schema_doc::reference()
        .disambiguations()
        .iter()
        .filter_map(|doc| {
            let chart_types: Vec<&'static str> = doc
                .chart_types
                .iter()
                .copied()
                .filter(|ct| enabled.contains(ct))
                .collect();
            if chart_types.len() < 2 {
                return None;
            }
            Some(DisambiguationRule {
                topic: doc.topic,
                chart_types,
                rule: super::schema_doc::plain(doc.rule),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(json: &str, tables: &[&[Field]]) -> std::result::Result<(), String> {
        let value: serde_json::Value = serde_json::from_str(json).unwrap();
        validate(&value, tables).map_err(|e| e.to_string())
    }

    #[test]
    fn unknown_key_with_suggestion() {
        let err = check(r#"{"tittle_text": "x"}"#, &[BASE_FIELDS]).unwrap_err();
        assert!(err.contains("unknown field `tittle_text`"), "{err}");
        assert!(err.contains("did you mean `title_text`"), "{err}");

        let err = check(
            r#"{"series_list": [{"name": "a", "lable_show": true}]}"#,
            &[BASE_FIELDS],
        )
        .unwrap_err();
        assert!(err.contains("`series_list[0].lable_show`"), "{err}");
        assert!(err.contains("`series_list[0].label_show`"), "{err}");

        let err = check(r#"{"zzz": 1}"#, &[BASE_FIELDS]).unwrap_err();
        assert!(!err.contains("did you mean"), "{err}");
    }

    #[test]
    fn value_kinds() {
        assert!(
            check(r#"{"width": "600"}"#, &[BASE_FIELDS])
                .unwrap_err()
                .contains("positive number")
        );
        assert!(check(r#"{"width": 0}"#, &[BASE_FIELDS]).is_err());
        assert!(check(r#"{"width": -1}"#, &[BASE_FIELDS]).is_err());
        assert!(check(r#"{"width": null}"#, &[BASE_FIELDS]).is_ok());
        assert!(
            check(r#"{"title_align": "lefft"}"#, &[BASE_FIELDS])
                .unwrap_err()
                .contains("left, center, right")
        );
        assert!(check(r#"{"title_align": "LEFT"}"#, &[BASE_FIELDS]).is_ok());
        assert!(
            check(r#"{"title_font_color": "red"}"#, &[BASE_FIELDS])
                .unwrap_err()
                .contains("color")
        );
        assert!(check(r##"{"series_colors": ["#f00", 5]}"##, &[BASE_FIELDS]).is_err());
        assert!(check(r##"{"series_colors": ["#f00", null]}"##, &[BASE_FIELDS]).is_ok());
        assert!(
            check(
                r#"{"y_axis_configs": [{"axis_split_number": 2000000}]}"#,
                &[BASE_FIELDS]
            )
            .is_err()
        );
        assert!(check(r#"{"y_axis_configs": [{"axis_scale": "log2"}, {"axis_scale": {"type": "log", "base": 3}}]}"#, &[BASE_FIELDS]).is_ok());
        assert!(
            check(
                r#"{"y_axis_configs": [{"axis_scale": "sqrt"}]}"#,
                &[BASE_FIELDS]
            )
            .is_err()
        );
        assert!(
            check(
                r#"{"margin": 10, "title_margin": {"top": 5}}"#,
                &[BASE_FIELDS]
            )
            .is_ok()
        );
        assert!(check(r#"{"margin": "10"}"#, &[BASE_FIELDS]).is_err());
        assert!(
            check(
                r#"{"series_list": [{"name": "a", "data": [1, null, "x"]}]}"#,
                &[BASE_FIELDS]
            )
            .is_err()
        );
        assert!(
            check(
                r#"{"series_list": [{"name": "a", "start_index": 4000000000000000000}]}"#,
                &[BASE_FIELDS]
            )
            .is_err()
        );
        assert!(
            check(r#"[1]"#, &[BASE_FIELDS])
                .unwrap_err()
                .contains("JSON object")
        );
        // Chart specific fields extend the base ones.
        assert!(check(r#"{"radius": 3}"#, &[BASE_FIELDS]).is_err());
        assert!(check(r#"{"radius": 3}"#, &[BASE_FIELDS, BAR_FIELDS]).is_ok());
        // Recursive trees.
        assert!(check(
            r#"{"series_data": [{"name": "r", "children": [{"name": "c", "children": [{"name": "g", "valeu": 1}]}]}]}"#,
            &[BASE_FIELDS, TREE_FIELDS]
        )
        .unwrap_err()
        .contains("series_data[0].children[0].children[0].valeu"));
    }

    #[test]
    fn distance() {
        assert_eq!(0, edit_distance("abc", "abc"));
        assert_eq!(1, edit_distance("title_text", "tittle_text"));
        assert_eq!(3, edit_distance("kitten", "sitting"));
    }

    // ── Every key does something ────────────────────────────────────────────

    use serde_json::{Value, json};

    type Parse = fn(&str) -> Option<String>;

    fn parsed<C: std::fmt::Debug>(chart: std::result::Result<C, Error>) -> Option<String> {
        chart.ok().map(|c| format!("{c:?}"))
    }

    /// Every chart with the tables of its options and its `from_json`; the
    /// multi chart, whose options are its children, is not one of them.
    fn charts() -> Vec<(&'static str, Vec<&'static [Field]>, Parse)> {
        use crate::*;
        macro_rules! chart {
            ($name:literal, $chart:ty, $($fields:expr),+) => {
                ($name, vec![$($fields),+], |json| parsed(<$chart>::from_json(json)))
            };
        }
        vec![
            chart!("bar", BarChart, BASE_FIELDS, BAR_FIELDS),
            chart!("box_plot", BoxPlotChart, BASE_FIELDS, BOX_PLOT_FIELDS),
            chart!("calendar", CalendarChart, BASE_FIELDS, CALENDAR_FIELDS),
            chart!(
                "candlestick",
                CandlestickChart,
                BASE_FIELDS,
                CANDLESTICK_FIELDS
            ),
            chart!("chord", ChordChart, BASE_FIELDS, CHORD_FIELDS),
            chart!("funnel", FunnelChart, BASE_FIELDS, FUNNEL_FIELDS),
            chart!("gantt", GanttChart, BASE_FIELDS, GANTT_FIELDS),
            chart!("gauge", GaugeChart, BASE_FIELDS, GAUGE_FIELDS),
            chart!("graph", GraphChart, BASE_FIELDS, GRAPH_FIELDS),
            chart!("heatmap", HeatmapChart, BASE_FIELDS, HEATMAP_FIELDS),
            chart!("histogram", HistogramChart, BASE_FIELDS, HISTOGRAM_FIELDS),
            chart!(
                "horizontal_bar",
                HorizontalBarChart,
                BASE_FIELDS,
                HORIZONTAL_BAR_FIELDS
            ),
            chart!("bullet", BulletChart, BASE_FIELDS, BULLET_FIELDS),
            chart!("line", LineChart, BASE_FIELDS, LINE_FIELDS),
            chart!("lines", LinesChart, BASE_FIELDS, LINES_FIELDS),
            chart!("map", MapChart, BASE_FIELDS, MAP_FIELDS),
            chart!("parallel", ParallelChart, BASE_FIELDS),
            chart!("pie", PieChart, BASE_FIELDS, PIE_FIELDS),
            chart!("polar_bar", PolarBarChart, BASE_FIELDS, POLAR_BAR_FIELDS),
            chart!("radar", RadarChart, BASE_FIELDS, RADAR_FIELDS),
            chart!("sankey", SankeyChart, BASE_FIELDS, SANKEY_FIELDS),
            chart!("scatter", ScatterChart, BASE_FIELDS, SCATTER_FIELDS),
            chart!("stat", StatChart, BASE_FIELDS, STAT_FIELDS),
            chart!("sunburst", SunburstChart, BASE_FIELDS, SUNBURST_FIELDS),
            chart!("table", TableChart, TABLE_FIELDS),
            chart!(
                "theme_river",
                ThemeRiverChart,
                BASE_FIELDS,
                THEME_RIVER_FIELDS
            ),
            chart!("timeline", TimelineChart, BASE_FIELDS, TIMELINE_FIELDS),
            chart!("tree", TreeChart, BASE_FIELDS, TREE_FIELDS),
            chart!("treemap", TreemapChart, BASE_FIELDS, TREEMAP_FIELDS),
            chart!("venn", VennChart, BASE_FIELDS, VENN_FIELDS),
            chart!("waterfall", WaterfallChart, BASE_FIELDS, WATERFALL_FIELDS),
            chart!("word_cloud", WordCloudChart, BASE_FIELDS, WORD_CLOUD_FIELDS),
            #[cfg(feature = "mermaid")]
            chart!("mermaid", MermaidChart, MERMAID_FIELDS),
            #[cfg(feature = "dot")]
            chart!("dot", DotChart, DOT_FIELDS),
            #[cfg(feature = "wavedrom")]
            chart!("wavedrom", WaveDromChart, WAVEDROM_FIELDS),
            #[cfg(feature = "svgbob")]
            chart!("svgbob", SvgbobChart, SVGBOB_FIELDS),
            #[cfg(feature = "c4")]
            chart!("c4", C4Chart, C4_FIELDS),
            #[cfg(feature = "dbml")]
            chart!("dbml", DbmlChart, DBML_FIELDS),
            #[cfg(feature = "plantuml")]
            chart!("plantuml", PlantUmlChart, PLANTUML_FIELDS),
            #[cfg(feature = "d2")]
            chart!("d2", D2Chart, D2_FIELDS),
        ]
    }

    /// Values to try for a key: at least one of them is not its default.
    fn samples(chart: &str, path: &str, kind: Kind) -> Vec<Value> {
        // Keys whose values have a shape of their own.
        let special = match (chart, path) {
            (_, "theme") => json!(["dark"]),
            (_, "sketch") => json!([true, false]),
            (_, "animation") => json!([true, false]),
            ("calendar", "start_date") => json!(["2024-02-01"]),
            ("calendar", "end_date") => json!(["2024-03-01"]),
            ("calendar", "data") => json!([[["2024-02-05", 3]]]),
            ("calendar", "show_dow_labels") => json!([[0, 6]]),
            ("table", "data") => json!([[["a", "b"], ["c", "d"]]]),
            ("table", "text_aligns") => json!([["right", "center"]]),
            ("table", "cell_styles.indexes") => json!([[1, 2]]),
            ("waterfall", "data") => json!([[[5, false], [8, true]]]),
            ("sunburst", "folded") => json!(["main;work 10"]),
            ("box_plot", "box_series.data") => json!([[[2, 3, 4, 5, 6]]]),
            ("heatmap", "series.data") => json!([[[0, 1], [1, 5]]]),
            ("scatter", "series_symbols") => json!([["triangle", "diamond"]]),
            ("lines", "lines") => json!([[{"from": [0, 0], "to": [1, 1], "value": 2}]]),
            ("lines", "lines.from") => json!([[2, 3]]),
            ("lines", "lines.to") => json!([[4, 5]]),
            ("lines", "lines.coords") => json!([[[2, 3], [4, 5]]]),
            ("lines", "geo_json") => json!([{"type": "Feature", "properties": {"name": "a"},
                "geometry": {"type": "Polygon", "coordinates": [[[0, 0], [1, 0], [1, 1]]]}}]),
            ("map", "data") => json!([[["a", 3]]]),
            ("map", "geo_json") => json!([{"type": "Feature", "properties": {"name": "a"},
                "geometry": {"type": "Polygon", "coordinates": [[[0, 0], [1, 0], [1, 1]]]}}]),
            _ => Value::Null,
        };
        if let Value::Array(values) = special {
            return values;
        }
        match kind {
            Kind::Number => vec![json!(7.25), json!(0.75)],
            Kind::Size => vec![json!(123.5), json!(77.5)],
            Kind::NonNegative => vec![json!(0.0), json!(2.5)],
            Kind::Uint | Kind::Count | Kind::Index => vec![json!(3), json!(7)],
            Kind::IntRange(min, max) => vec![json!(min), json!(max)],
            Kind::NumberRange(min, max) => vec![json!(min), json!(max)],
            Kind::Bool => vec![json!(true), json!(false)],
            Kind::Null => vec![Value::Null],
            Kind::String => vec![json!("zz"), json!("bold")],
            Kind::Theme | Kind::DarkTheme | Kind::ThemeName => {
                vec![json!("dark"), json!("grafana")]
            }
            Kind::Date => vec![json!("2024-01-15"), json!("2024-02-20")],
            Kind::Color => vec![json!("#123456"), json!("#654321")],
            Kind::Enum(values) => values.iter().map(|v| json!(v)).collect(),
            Kind::Margin => vec![json!(9), json!(4)],
            Kind::Scale => vec![json!("log"), json!("linear")],
            Kind::MarkValue => vec![json!(3.5), json!("max")],
            Kind::XValue => vec![json!(12.5), json!(2.5)],
            Kind::XValues | Kind::NumberArray => vec![json!([1.5, 2.5])],
            Kind::StringArray => vec![json!(["p", "q"])],
            Kind::ColorArray => vec![json!(["#123456"])],
            Kind::Items(item) => samples(chart, path, *item)
                .into_iter()
                .map(|v| json!([v]))
                .collect(),
            Kind::Tuple(items) => vec![Value::Array(
                items
                    .iter()
                    .map(|k| samples(chart, path, *k).into_iter().next().unwrap())
                    .collect(),
            )],
            Kind::AnyOf(variants) => variants
                .iter()
                .flat_map(|k| samples(chart, path, *k))
                .collect(),
            Kind::ScalarMap => vec![json!({"primaryColor": "#4f46e5"})],
            Kind::GeoJson | Kind::Array | Kind::Object(_) | Kind::ArrayOf(_) | Kind::SelfArray => {
                panic!("{chart}: no sample for {path}")
            }
        }
    }

    /// The items a nested key is tried in: enough of an item for it to be
    /// kept, and for its other keys to count.
    fn items(path: &str) -> Vec<Value> {
        if path == "data" {
            return vec![json!({"sets": ["A"], "value": 10})];
        }
        match path.rsplit('.').next().unwrap_or_default() {
            "series_list" => vec![json!({"name": "s", "data": [1, 2]})],
            "symbol" | "series_symbol" => {
                vec![json!({"type": "circle"}), json!({"type": "rect"})]
            }
            "mark_lines" => vec![json!({"category": "average"}), json!({"category": "value"})],
            "mark_points" => vec![json!({"category": "max"}), json!({"category": "index"})],
            "texts" => vec![json!({"text": "t"})],
            "bullets" => vec![json!({"name": "b", "value": 1})],
            "items" => vec![json!({"label": "a", "value": 1})],
            "periods" => vec![json!({"label": "2024", "events": ["a"]})],
            "mark_areas" => vec![json!({"from": 1, "to": 2})],
            "band" => vec![json!({"lower": [1, 2], "upper": [3, 4]})],
            "nodes" => vec![json!({"name": "a"})],
            "links" => vec![json!({"source": "a", "target": "b", "value": 1})],
            "box_series" => vec![json!({"name": "b", "data": [[1, 2, 3, 4, 5]]})],
            "violin_series" => vec![json!({"name": "v", "data": [[1, 2, 3, 4, 5]]})],
            "tasks" => vec![json!({"name": "t", "start": 1, "end": 5})],
            "indicators" => vec![json!({"name": "i", "max": 10})],
            "series_data" => vec![json!({"name": "n", "value": 1})],
            "points" => vec![json!({"coord": [0, 0]})],
            "words" => vec![json!({"name": "rust", "value": 10})],
            "lines" => vec![
                json!({"from": [0, 0], "to": [1, 1], "value": 1}),
                json!({"coords": [[0, 0], [1, 1]], "value": 1}),
            ],
            _ => vec![json!({})],
        }
    }

    fn nested_object(kind: Kind) -> Option<&'static [Field]> {
        match kind {
            Kind::Object(nested) | Kind::ArrayOf(nested) => Some(nested),
            Kind::AnyOf(variants) => variants.iter().find_map(|k| match k {
                Kind::Object(nested) | Kind::ArrayOf(nested) => Some(*nested),
                _ => None,
            }),
            _ => None,
        }
    }

    /// Collects the keys of `tables` that make no difference to the parsed
    /// chart. Each key is tried inside every one of `inside`; `wrap` puts
    /// such an item in its place in the options of the chart.
    fn inert(
        (chart, parse): (&str, Parse),
        tables: &[&[Field]],
        path: &str,
        inside: &[Value],
        wrap: &dyn Fn(Value) -> Value,
        out: &mut Vec<String>,
    ) {
        for field in tables.iter().flat_map(|t| t.iter()) {
            let name = join(path, field.name);
            let (nested, values) = match field.kind {
                Kind::Object(nested) => (Some(nested), items(&name)),
                Kind::ArrayOf(nested) => (
                    Some(nested),
                    items(&name).into_iter().map(|i| json!([i])).collect(),
                ),
                Kind::SelfArray => (None, items(path).into_iter().map(|i| json!([i])).collect()),
                kind => (nested_object(kind), samples(chart, &name, kind)),
            };
            let changes = inside.iter().any(|item| {
                let plain = parse(&wrap(item.clone()).to_string());
                values.iter().any(|value| {
                    let mut with = item.clone();
                    with[field.name] = value.clone();
                    let parsed = parse(&wrap(with).to_string());
                    assert!(parsed.is_some(), "{chart}: {name} = {value} is rejected");
                    parsed != plain
                })
            });
            // An empty object may well be the default; what counts for a
            // nested key is that the keys inside it are read.
            if !changes && nested.is_none() {
                out.push(format!("{chart}: {name}"));
            }
            if let Some(nested) = nested {
                let inner = |nested_item: Value| {
                    let mut with = inside[0].clone();
                    with[field.name] = match field.kind {
                        Kind::ArrayOf(_) => json!([nested_item]),
                        _ => nested_item,
                    };
                    wrap(with)
                };
                inert((chart, parse), &[nested], &name, &items(&name), &inner, out);
            }
        }
    }

    #[test]
    fn every_key_changes_the_chart() {
        // A key that is accepted has to be read as well: setting it to
        // something other than its default must show in the parsed chart.
        let mut out = vec![];
        for (chart, tables, parse) in charts() {
            inert((chart, parse), &tables, "", &[json!({})], &|v| v, &mut out);
        }
        // The exceptions, each of them said so in the JSON reference: a
        // calendar is as large as its cells, a scatter chart always puts
        // its points on the ticks, and the name property of a map only
        // tells how its GeoJSON is read.
        out.retain(|key| {
            ![
                "calendar: width",
                "calendar: height",
                "scatter: x_boundary_gap",
                "map: name_property",
                "lines: name_property",
            ]
            .contains(&key.as_str())
        });
        assert!(
            out.is_empty(),
            "keys without any effect:\n{}",
            out.join("\n")
        );
    }

    // ── The JSON reference ──────────────────────────────────────────────────

    /// What a page of the JSON reference documents: the keys in the tables
    /// below each `<!-- keys: path -->` marker, and the paths that share the
    /// tables of another one (`<!-- keys: path = other -->`).
    #[derive(Default)]
    struct Reference {
        keys: Vec<(String, Vec<String>)>,
        aliases: Vec<(String, String)>,
    }

    fn reference(page: &str) -> Reference {
        let mut reference = Reference::default();
        for line in page.lines() {
            if let Some(marker) = line
                .strip_prefix("<!-- keys: ")
                .and_then(|l| l.strip_suffix(" -->"))
            {
                match marker.split_once(" = ") {
                    Some((path, other)) => reference
                        .aliases
                        .push((path.to_string(), other.to_string())),
                    None => reference.keys.push((marker.to_string(), vec![])),
                }
            } else if let Some(row) = line.strip_prefix("| `")
                && let Some((key, _)) = row.split_once('`')
                && let Some((_, keys)) = reference.keys.last_mut()
            {
                keys.push(key.to_string());
            }
        }
        reference
    }

    /// Checks the table of `path` against `fields`, and goes on with the
    /// tables of the nested keys.
    fn check_reference(
        reference: &Reference,
        path: &str,
        fields: &[Field],
        seen: &mut Vec<String>,
        errors: &mut Vec<String>,
    ) {
        seen.push(path.to_string());
        let alias = reference.aliases.iter().find(|(p, _)| p == path);
        let section = alias.map(|(_, other)| other.as_str()).unwrap_or(path);
        let Some((_, keys)) = reference.keys.iter().find(|(p, _)| p == section) else {
            errors.push(format!("no `<!-- keys: {section} -->` section for {path}"));
            return;
        };
        for field in fields {
            if !keys.iter().any(|k| k == field.name) {
                errors.push(format!("{path}: `{}` is not documented", field.name));
            }
        }
        for key in keys {
            if !fields.iter().any(|f| f.name == key) {
                errors.push(format!("{path}: `{key}` is documented, but not a key"));
            }
        }
        // The nested keys of a shared table are checked where it is written.
        if alias.is_some() {
            return;
        }
        for field in fields {
            if let Some(nested) = nested_object(field.kind) {
                let path = format!("{path}.{}", field.name);
                check_reference(reference, &path, nested, seen, errors);
            }
        }
    }

    #[test]
    fn reference_documents_every_key() {
        // docs/json.md and docs/json-zh.md list every key of every chart:
        // a new key needs a row in both, a removed one loses its row.
        for (name, page) in [
            ("docs/json.md", include_str!("../../docs/json.md")),
            ("docs/json-zh.md", include_str!("../../docs/json-zh.md")),
        ] {
            let reference = reference(page);
            let (mut seen, mut errors) = (vec![], vec![]);
            check_reference(&reference, "base", BASE_FIELDS, &mut seen, &mut errors);
            for (chart, tables, _) in charts() {
                // The keys of the chart itself; the common ones are `base`.
                let own: Vec<Field> = tables
                    .iter()
                    .filter(|t| !std::ptr::eq(**t, BASE_FIELDS))
                    .flat_map(|t| t.iter().copied())
                    .collect();
                if !own.is_empty() {
                    check_reference(&reference, chart, &own, &mut seen, &mut errors);
                }
            }
            #[cfg(not(feature = "mermaid"))]
            check_reference(
                &reference,
                "mermaid",
                MERMAID_FIELDS,
                &mut seen,
                &mut errors,
            );
            #[cfg(not(feature = "dot"))]
            check_reference(&reference, "dot", DOT_FIELDS, &mut seen, &mut errors);
            #[cfg(not(feature = "wavedrom"))]
            check_reference(
                &reference,
                "wavedrom",
                WAVEDROM_FIELDS,
                &mut seen,
                &mut errors,
            );
            #[cfg(not(feature = "svgbob"))]
            check_reference(&reference, "svgbob", SVGBOB_FIELDS, &mut seen, &mut errors);
            #[cfg(not(feature = "c4"))]
            check_reference(&reference, "c4", C4_FIELDS, &mut seen, &mut errors);
            #[cfg(not(feature = "dbml"))]
            check_reference(&reference, "dbml", DBML_FIELDS, &mut seen, &mut errors);
            #[cfg(not(feature = "plantuml"))]
            check_reference(
                &reference,
                "plantuml",
                PLANTUML_FIELDS,
                &mut seen,
                &mut errors,
            );
            #[cfg(not(feature = "d2"))]
            check_reference(&reference, "d2", D2_FIELDS, &mut seen, &mut errors);
            check_reference(&reference, "multi", MULTI_FIELDS, &mut seen, &mut errors);
            check_reference(
                &reference,
                "multi.child_charts",
                CHILD_CHART_FIELDS,
                &mut seen,
                &mut errors,
            );
            check_reference(
                &reference,
                "base.theme",
                THEME_OBJECT_FIELDS,
                &mut seen,
                &mut errors,
            );
            check_reference(
                &reference,
                "base.dark_theme",
                DARK_THEME_OBJECT_FIELDS,
                &mut seen,
                &mut errors,
            );
            check_reference(
                &reference,
                "envelope",
                ENVELOPE_FIELDS,
                &mut seen,
                &mut errors,
            );
            // A section nothing led to documents keys that do not exist.
            for (path, _) in reference.keys.iter() {
                if !seen.contains(path) {
                    errors.push(format!("`<!-- keys: {path} -->` is not a set of keys"));
                }
            }
            for (path, _) in reference.aliases.iter() {
                if !seen.contains(path) {
                    errors.push(format!("`<!-- keys: {path} = … -->` is not a set of keys"));
                }
            }
            assert!(errors.is_empty(), "{name}:\n{}", errors.join("\n"));
        }
    }

    #[test]
    fn every_table_is_checked() {
        // The tests above start from the charts listed in `charts()`: a
        // table of a new chart has to be named there (or be nested in one
        // that is) for its keys to be checked at all.
        let source = include_str!("schema.rs");
        let (tables, tests) = source.split_once("#[cfg(test)]").unwrap();
        // Nested in the common options, or the sides of a margin.
        let nested = ["SERIES_FIELDS", "Y_AXIS_FIELDS", "MARGIN_FIELDS"];
        for line in tables.lines() {
            if let Some(rest) = line.strip_prefix("pub(crate) static ")
                && let Some((name, _)) = rest.split_once(':')
                && name.ends_with("_FIELDS")
            {
                assert!(
                    nested.contains(&name) || tests.contains(name),
                    "{name} is not part of `charts()`"
                );
            }
        }
    }

    #[test]
    fn every_essential_path_is_a_key() {
        fn resolves(tables: &[&[Field]], path: &str) -> bool {
            let (head, rest) = match path.split_once('.') {
                Some((h, r)) => (h, Some(r)),
                None => (path, None),
            };
            let Some(field) = lookup(tables, head) else {
                return false;
            };
            match (rest, field.kind) {
                (None, _) => true,
                (Some(rest), kind) => match nested_object(kind) {
                    Some(nested) => resolves(&[nested], rest),
                    None => false,
                },
            }
        }
        let mut charts: Vec<&str> = CHART_TYPES.to_vec();
        charts.push("mermaid");
        charts.push("dot");
        charts.push("wavedrom");
        charts.push("svgbob");
        charts.push("c4");
        charts.push("dbml");
        charts.push("plantuml");
        charts.push("d2");
        for chart in charts {
            let Ok(meta) = chart_schema_meta(chart) else {
                continue;
            };
            let (common, y_axis, own) = essential_paths(chart);
            let common: &[&str] = if common { COMMON_ESSENTIAL } else { &[] };
            assert!(!own.is_empty(), "{chart}: no essential keys");
            for path in common.iter().chain(y_axis).chain(own) {
                assert!(
                    resolves(meta.tables(), path),
                    "{chart}: `{path}` is not a key"
                );
            }
        }
    }

    #[test]
    fn typed_arrays_reject_invalid_elements_with_path() {
        let cases: &[(&[&[Field]], &str, &str)] = &[
            (
                &[BASE_FIELDS, CALENDAR_FIELDS],
                r#"{"data": [["x", "y"]]}"#,
                "data[0][0]",
            ),
            (
                &[BASE_FIELDS, CALENDAR_FIELDS],
                r#"{"data": [["2024-13-01", 1]]}"#,
                "data[0][0]",
            ),
            (
                &[BASE_FIELDS, CALENDAR_FIELDS],
                r#"{"show_dow_labels": [7]}"#,
                "show_dow_labels[0]",
            ),
            (
                &[BASE_FIELDS, WATERFALL_FIELDS],
                r#"{"data": [[10, "yes"]]}"#,
                "data[0][1]",
            ),
            (
                &[BASE_FIELDS, MAP_FIELDS],
                r#"{"data": [[7, 1]]}"#,
                "data[0][0]",
            ),
            (
                &[BASE_FIELDS, MAP_FIELDS],
                r#"{"points": [{"coord": [1]}]}"#,
                "points[0].coord",
            ),
            (
                &[BASE_FIELDS, WORD_CLOUD_FIELDS],
                r#"{"words": [{"name": "a", "value": "bad"}]}"#,
                "words[0].value",
            ),
            (
                &[BASE_FIELDS, HEATMAP_FIELDS],
                r#"{"series": {"data": [[-1, 5]]}}"#,
                "series.data[0][0]",
            ),
            (
                &[BASE_FIELDS, BOX_PLOT_FIELDS],
                r#"{"box_series": [{"name": "a", "data": [[1, 2, 3]]}]}"#,
                "box_series[0].data[0]",
            ),
            (
                &[BASE_FIELDS, BOX_PLOT_FIELDS],
                r#"{"violin_series": [{"name": "a", "data": [["bad"]]}]}"#,
                "violin_series[0].data[0]",
            ),
            (
                &[BASE_FIELDS, LINES_FIELDS],
                r#"{"lines": [{"from": [1], "to": [0, 0]}]}"#,
                "lines[0].from",
            ),
            (&[TABLE_FIELDS], r#"{"data": [[{"bad": 1}]]}"#, "data[0][0]"),
            (
                &[TABLE_FIELDS],
                r#"{"cell_styles": [{"indexes": [1]}]}"#,
                "cell_styles[0].indexes",
            ),
            (
                &[BASE_FIELDS, SCATTER_FIELDS],
                r#"{"series_symbols": ["star"]}"#,
                "series_symbols[0]",
            ),
            (
                &[BASE_FIELDS, SCATTER_FIELDS],
                r#"{"series_symbols": [{"tpye": "circle"}]}"#,
                "series_symbols[0].tpye",
            ),
        ];
        for (tables, json, expected_path) in cases {
            let err =
                check(json, tables).expect_err(&format!("expected validation failure for {json}"));
            assert!(
                err.contains(expected_path),
                "for {json}: expected `{expected_path}` in `{err}`"
            );
        }
    }

    #[test]
    fn any_of_scalar_map_and_multi_error_paths() {
        // Valid AnyOf variants (object after bool, tuple after number, mixed table cells).
        assert!(
            check(
                r#"{"sketch": {"roughness": 1.2, "seed": 7}}"#,
                &[BASE_FIELDS]
            )
            .is_ok()
        );
        assert!(
            check(
                r#"{"series_symbols": ["circle", {"type": "diamond", "size": 4}]}"#,
                &[BASE_FIELDS, SCATTER_FIELDS]
            )
            .is_ok()
        );
        assert!(check(r#"{"data": [["name", 42, true, null]]}"#, &[TABLE_FIELDS]).is_ok());
        assert!(
            check(
                r#"{"data": [10, [20, true]]}"#,
                &[BASE_FIELDS, WATERFALL_FIELDS]
            )
            .is_ok()
        );

        // ScalarMap error path materialization.
        let err = check(
            r#"{"theme_variables": {"primaryColor": {"nested": 1}}}"#,
            &[MERMAID_FIELDS],
        )
        .unwrap_err();
        assert!(
            err.contains("theme_variables.primaryColor must be a string, number, or boolean"),
            "{err}"
        );

        // Multi non-object child path.
        let issues = validate_chart_json("multi", &json!({"child_charts": [42]})).unwrap();
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].path, "child_charts[0]");
        assert_eq!(issues[0].message, "child_charts[0] must be a JSON object");
    }

    #[test]
    fn every_theme_key_changes_resolved_theme() {
        let base_theme = super::super::theme::resolve_theme_value(&json!({})).unwrap();
        for field in THEME_OBJECT_FIELDS {
            let candidates = match field.kind {
                Kind::Object(_) if field.name == "series_symbol" => {
                    vec![json!({"type": "diamond", "size": 5})]
                }
                Kind::ArrayOf(_) if field.name == "texts" => {
                    vec![json!([{"text": "Copyright", "left": 10}])]
                }
                other => samples("bar", field.name, other),
            };
            let mut changed = false;
            for sample in candidates {
                let mut obj = serde_json::Map::new();
                obj.insert(field.name.to_string(), sample.clone());
                let val = Value::Object(obj);
                validate(&val, &[THEME_OBJECT_FIELDS]).unwrap_or_else(|e| {
                    panic!("theme field `{}` rejected sample {sample}: {e}", field.name)
                });
                let resolved = super::super::theme::resolve_theme_value(&val).unwrap();
                if resolved != base_theme {
                    changed = true;
                    break;
                }
            }
            assert!(
                changed,
                "theme field `{}` had no effect in resolve_theme_value",
                field.name
            );
        }
    }

    #[test]
    fn every_dark_theme_key_changes_resolved_dark_theme() {
        let base_theme = super::super::theme::resolve_dark_theme_value(&json!({})).unwrap();
        for field in DARK_THEME_OBJECT_FIELDS {
            let candidates = samples("bar", field.name, field.kind);
            let mut changed = false;
            for sample in candidates {
                let mut obj = serde_json::Map::new();
                obj.insert(field.name.to_string(), sample.clone());
                let val = Value::Object(obj);
                validate(&val, &[DARK_THEME_OBJECT_FIELDS]).unwrap_or_else(|e| {
                    panic!(
                        "dark_theme field `{}` rejected sample {sample}: {e}",
                        field.name
                    )
                });
                let resolved = super::super::theme::resolve_dark_theme_value(&val).unwrap();
                if resolved != base_theme {
                    changed = true;
                    break;
                }
            }
            assert!(
                changed,
                "dark_theme field `{}` had no effect in resolve_dark_theme_value",
                field.name
            );
        }
    }

    fn key_path_exists(tables: &[&[Field]], path: &str) -> bool {
        let mut parts = path.split('.');
        let Some(head) = parts.next() else {
            return false;
        };
        let rest: Vec<&str> = parts.collect();
        tables.iter().any(|table| {
            table.iter().any(|field| {
                if field.name != head {
                    return false;
                }
                if rest.is_empty() {
                    return true;
                }
                let sub = rest.join(".");
                match field.kind {
                    Kind::Object(sub_fields) | Kind::ArrayOf(sub_fields) => {
                        key_path_exists(&[sub_fields], &sub)
                    }
                    _ => false,
                }
            })
        })
    }

    #[test]
    fn guides_and_disambiguation_cover_all_41_charts_and_valid_keys() {
        const ALL_CHART_TABLES: &[(&str, &[&[Field]])] = &[
            ("bar", &[BASE_FIELDS, BAR_FIELDS]),
            ("box_plot", &[BASE_FIELDS, BOX_PLOT_FIELDS]),
            ("bullet", &[BASE_FIELDS, BULLET_FIELDS]),
            ("c4", &[C4_FIELDS]),
            ("calendar", &[BASE_FIELDS, CALENDAR_FIELDS]),
            ("candlestick", &[BASE_FIELDS, CANDLESTICK_FIELDS]),
            ("chord", &[BASE_FIELDS, CHORD_FIELDS]),
            ("d2", &[D2_FIELDS]),
            ("dbml", &[DBML_FIELDS]),
            ("dot", &[DOT_FIELDS]),
            ("funnel", &[BASE_FIELDS, FUNNEL_FIELDS]),
            ("gantt", &[BASE_FIELDS, GANTT_FIELDS]),
            ("gauge", &[BASE_FIELDS, GAUGE_FIELDS]),
            ("graph", &[BASE_FIELDS, GRAPH_FIELDS]),
            ("heatmap", &[BASE_FIELDS, HEATMAP_FIELDS]),
            ("histogram", &[BASE_FIELDS, HISTOGRAM_FIELDS]),
            ("horizontal_bar", &[BASE_FIELDS, HORIZONTAL_BAR_FIELDS]),
            ("line", &[BASE_FIELDS, LINE_FIELDS]),
            ("lines", &[BASE_FIELDS, LINES_FIELDS]),
            ("map", &[BASE_FIELDS, MAP_FIELDS]),
            ("mermaid", &[MERMAID_FIELDS]),
            ("multi", &[MULTI_FIELDS]),
            ("parallel", &[BASE_FIELDS]),
            ("pie", &[BASE_FIELDS, PIE_FIELDS]),
            ("plantuml", &[PLANTUML_FIELDS]),
            ("polar_bar", &[BASE_FIELDS, POLAR_BAR_FIELDS]),
            ("radar", &[BASE_FIELDS, RADAR_FIELDS]),
            ("sankey", &[BASE_FIELDS, SANKEY_FIELDS]),
            ("scatter", &[BASE_FIELDS, SCATTER_FIELDS]),
            ("stat", &[BASE_FIELDS, STAT_FIELDS]),
            ("sunburst", &[BASE_FIELDS, SUNBURST_FIELDS]),
            ("svgbob", &[SVGBOB_FIELDS]),
            ("table", &[TABLE_FIELDS]),
            ("theme_river", &[BASE_FIELDS, THEME_RIVER_FIELDS]),
            ("timeline", &[BASE_FIELDS, TIMELINE_FIELDS]),
            ("tree", &[BASE_FIELDS, TREE_FIELDS]),
            ("treemap", &[BASE_FIELDS, TREEMAP_FIELDS]),
            ("venn", &[BASE_FIELDS, VENN_FIELDS]),
            ("waterfall", &[BASE_FIELDS, WATERFALL_FIELDS]),
            ("wavedrom", &[WAVEDROM_FIELDS]),
            ("word_cloud", &[BASE_FIELDS, WORD_CLOUD_FIELDS]),
        ];
        assert_eq!(ALL_CHART_TABLES.len(), 41);

        let reference = super::super::schema_doc::reference();
        assert_eq!(
            reference.guides().len(),
            ALL_CHART_TABLES.len(),
            "docs/json.md must define one <!-- guide: chart --> per chart type"
        );

        let all_names: Vec<&str> = ALL_CHART_TABLES.iter().map(|(name, _)| *name).collect();
        for &(chart, tables) in ALL_CHART_TABLES {
            assert!(
                reference.intro(chart).is_some(),
                "missing intro in docs/json.md for `{chart}`"
            );
            let guide = reference
                .guide(chart)
                .unwrap_or_else(|| panic!("missing <!-- guide: {chart} --> in docs/json.md"));
            assert!(
                matches!(guide.category, "core" | "diagram"),
                "`{chart}` guide category `{}` must be core or diagram",
                guide.category
            );
            assert!(
                !guide.best_for.is_empty(),
                "`{chart}` guide best_for must not be empty"
            );
            assert!(
                !guide.avoid_when.is_empty(),
                "`{chart}` guide avoid_when must not be empty"
            );
            assert!(
                !guide.note.is_empty(),
                "`{chart}` guide note must not be empty"
            );
            assert!(
                !guide.primary_keys.is_empty(),
                "`{chart}` guide primary_keys must not be empty"
            );
            for alt in &guide.alternatives {
                assert!(
                    all_names.contains(alt),
                    "`{chart}` guide references unknown alternative `{alt}`"
                );
                assert_ne!(
                    *alt, chart,
                    "`{chart}` guide lists itself as an alternative"
                );
            }
            for key in guide.primary_keys.iter().chain(guide.key_options.iter()) {
                assert!(
                    key_path_exists(tables, key),
                    "`{chart}` guide references unknown field path `{key}`"
                );
            }
        }

        let disambiguations = reference.disambiguations();
        assert_eq!(disambiguations.len(), 7);
        for doc in disambiguations {
            assert!(!doc.topic.is_empty());
            assert!(!doc.rule.is_empty());
            assert!(
                doc.chart_types.len() >= 2,
                "disambiguation `{}` must list at least two chart types",
                doc.topic
            );
            for ct in &doc.chart_types {
                assert!(
                    all_names.contains(ct),
                    "disambiguation `{}` references unknown chart type `{ct}`",
                    doc.topic
                );
            }
        }
    }
}
