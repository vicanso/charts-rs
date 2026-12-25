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

use crate::charts::util::MAX_AXIS_PRECISION;

/// Largest accepted split / tick count. Each tick costs a grid line and a
/// label, so a huge value would only produce a huge SVG.
pub(super) const MAX_COUNT: u64 = 1000;
/// Largest accepted data index (`start_index`, palette indexes, …).
pub(super) const MAX_INDEX: u64 = 1_000_000;
/// Maximum number of validation issues returned by [`validate_chart_json`](super::validate_chart_json).
pub(crate) const MAX_VALIDATION_ISSUES: usize = 50;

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
    /// A string accepted by [`Color::parse`](crate::Color::parse).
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

pub(super) const fn f(name: &'static str, kind: Kind) -> Field {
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

pub(super) static SYMBOL_FIELDS: &[Field] = &[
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

pub(super) static TREE_NODE_FIELDS: &[Field] = &[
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

/// Field table for [`DotChart::from_json`](crate::DotChart::from_json): shares the standard diagram header,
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
pub(super) static ENVELOPE_FIELDS: &[Field] =
    &[f("type", Kind::String), f("quality", Kind::Number)];
