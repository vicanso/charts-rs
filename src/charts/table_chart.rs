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

use super::Canvas;
use super::base::{ChartBase, ExplicitMask, reserved_margin};
use super::canvas;
use super::codec::{self, ChartId, DefaultMeta, EssentialMask, ValueShape, scalars};
use super::color::*;
use super::common::*;
use super::component::*;
use super::font::text_wrap_fit;
use super::theme::{Theme, get_default_theme_name, get_theme};
use super::util::*;
use crate::charts::measure_text_width_family;
use std::sync::Arc;

/// What the sparklines of a table are drawn as.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum SparklineType {
    /// A line through the values, with a dot on the last of them.
    #[default]
    Line,
    /// A bar for each value, from 0.
    Bar,
}

/// A small chart in a cell of a table, in place of its text: the trend of
/// its values, as wide as the cell and as high as a line of its text, with
/// no axes. Its values run from the lowest point of the cell to the highest
/// (from 0, for bars).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TableSparkline {
    /// The cell, as `[row, column]`; the header is row 0.
    pub indexes: Vec<usize>,
    /// The values, from the first to the last. `NIL_VALUE`, or a value that
    /// is not a number, leaves a gap in the line and has no bar.
    pub values: Vec<f32>,
}

/// A style override for a single table cell, addressed by `indexes`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TableCellStyle {
    /// Font color override.
    pub font_color: Option<Color>,
    /// Font weight override.
    pub font_weight: Option<String>,
    /// Background color override.
    pub background_color: Option<Color>,
    /// The cell address as `[row, column]`.
    pub indexes: Vec<usize>,
}

/// The header row of a table.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TableHeaderConfig {
    /// Padding of the row.
    pub row_padding: Box,
    /// Minimum height of the row.
    pub row_height: f32,
    /// Font of the cells.
    pub font: FontConfig,
    /// Background color of the row.
    pub background_color: Color,
}

/// The body rows of a table.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TableBodyConfig {
    /// Padding of the rows.
    pub row_padding: Box,
    /// Minimum height of the rows.
    pub row_height: f32,
    /// Font of the cells.
    pub font: FontConfig,
    /// Background colors of the rows, cycled per row.
    pub background_colors: Vec<Color>,
}

/// Draws a sparkline (line or bar) inside `area` of `c`.
pub(crate) fn draw_sparkline(
    c: &mut Canvas,
    values: &[f32],
    kind: SparklineType,
    color: Color,
    area: Box,
    anim: Option<(&str, &str)>,
) {
    let anim_class = anim.map(|(cls, _)| cls.to_string());
    let anim_style = anim.map(|(_, sty)| sty.to_string());
    let (width, height) = (area.right - area.left, area.bottom - area.top);
    let present = |value: &f32| value.is_finite() && *value != NIL_VALUE;
    let (lowest, highest) = values
        .iter()
        .filter(|value| present(value))
        .fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
    if width <= 0.0 || height <= 0.0 || lowest > highest {
        return;
    }
    let count = values.len();
    match kind {
        SparklineType::Line => {
            // From the lowest point of the area to the highest; a line
            // of values that are all the same through the middle.
            let x_of = |index: usize| {
                if count > 1 {
                    area.left + width * index as f32 / (count - 1) as f32
                } else {
                    area.left + width / 2.0
                }
            };
            let y_of = |value: f32| {
                if highest > lowest {
                    area.bottom - (value - lowest) / (highest - lowest) * height
                } else {
                    area.top + height / 2.0
                }
            };
            let mut pieces: Vec<Vec<Point>> = vec![vec![]];
            for (index, value) in values.iter().enumerate() {
                if present(value) {
                    pieces
                        .last_mut()
                        .unwrap()
                        .push((x_of(index), y_of(*value)).into());
                } else if !pieces.last().unwrap().is_empty() {
                    pieces.push(vec![]);
                }
            }
            for points in pieces.iter().filter(|points| points.len() > 1) {
                c.polyline(Polyline {
                    color: Some(color),
                    stroke_width: 1.5,
                    points: points.clone(),
                    class: anim_class.clone(),
                    style: anim_style.clone(),
                    ..Default::default()
                });
            }
            // A dot on the last value, and on a value that stands alone
            // (the last one may be both).
            let last = pieces
                .iter()
                .rev()
                .find(|points| !points.is_empty())
                .filter(|points| points.len() > 1)
                .and_then(|points| points.last());
            for point in pieces
                .iter()
                .filter(|points| points.len() == 1)
                .flatten()
                .chain(last)
            {
                c.circle(Circle {
                    fill: Some(color),
                    cx: point.x,
                    cy: point.y,
                    r: 2.0,
                    class: anim_class.clone(),
                    style: anim_style.clone(),
                    ..Default::default()
                });
            }
        }
        SparklineType::Bar => {
            // From 0, up for a value above it and down for one below.
            let (lowest, highest) = (lowest.min(0.0), highest.max(0.0));
            let span = if highest > lowest {
                highest - lowest
            } else {
                1.0
            };
            let y_of = |value: f32| area.bottom - (value - lowest) / span * height;
            let slot = width / count as f32;
            let bar = (slot * 0.7).max(1.0).min(slot);
            for (index, value) in values.iter().enumerate() {
                if !present(value) {
                    continue;
                }
                let (zero, y) = (y_of(0.0), y_of(*value));
                c.rect(Rect {
                    fill: Some(color.into()),
                    left: area.left + slot * index as f32 + (slot - bar) / 2.0,
                    top: zero.min(y),
                    width: bar,
                    height: (zero - y).abs().max(0.5),
                    class: anim_class.clone(),
                    style: anim_style.clone(),
                    ..Default::default()
                });
            }
        }
    }
}

/// A table rendered as SVG, with optional per-cell style overrides.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TableChart {
    /// The shared chart options (size, title/sub-title, font); exposed
    /// directly on the chart through `Deref`, e.g. `chart.title.text`.
    pub base: ChartBase,

    /// The table content as rows of cells; the first row is the header.
    pub data: Vec<Vec<String>>,
    /// Column widths: values below 1.0 are fractions of the table width,
    /// larger values are absolute; unspecified columns split the rest equally.
    pub spans: Vec<f32>,
    /// Text alignment per column.
    pub text_aligns: Vec<Align>,
    /// Color of the row separator lines.
    pub border_color: Color,
    /// Stroke width of the row separator lines and of the outer border;
    /// `None` is 1.
    pub border_width: Option<f32>,
    /// Draws the outer border.
    pub outlined: bool,

    /// The header row.
    pub header: TableHeaderConfig,
    /// The body rows.
    pub body: TableBodyConfig,

    /// Per-cell style overrides.
    pub cell_styles: Vec<TableCellStyle>,
    /// Small charts in cells, in place of their text. From JSON, a cell of
    /// `data` that is an array of numbers is one.
    pub sparklines: Vec<TableSparkline>,
    /// What the sparklines are drawn as: a line (the default) or bars.
    pub sparkline_type: SparklineType,
    /// Color of the sparklines; without one, the first color of the palette.
    pub sparkline_color: Option<Color>,
}

impl std::ops::Deref for TableChart {
    type Target = ChartBase;
    fn deref(&self) -> &ChartBase {
        &self.base
    }
}
impl std::ops::DerefMut for TableChart {
    fn deref_mut(&mut self) -> &mut ChartBase {
        &mut self.base
    }
}

const TABLE_CELL_VARIANTS: &[ValueShape] = &[
    ValueShape::String,
    ValueShape::Number,
    ValueShape::Bool,
    ValueShape::Null,
    ValueShape::NumberArray,
];
const TABLE_CELL_SHAPE: ValueShape = ValueShape::AnyOf(TABLE_CELL_VARIANTS);
const TABLE_ROW_SHAPE: ValueShape = ValueShape::Items(&TABLE_CELL_SHAPE);
const CELL_INDEXES_ELEMS: &[ValueShape] = &[ValueShape::Index, ValueShape::Index];
const CELL_INDEXES_SHAPE: ValueShape = ValueShape::Tuple(CELL_INDEXES_ELEMS);

codec::define_object_spec! {
    static CELL_STYLE_SPEC: ObjectSpec<TableCellStyle> {
        doc_section: "cell_styles",
        fields: [
            "indexes" => CELL_INDEXES_SHAPE, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(idxs) = scalars::parse_usize_slice(v) { t.indexes = idxs; } },
            "font_color" => ValueShape::Color, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.font_color = scalars::parse_color(v); },
            "font_weight" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.font_weight = scalars::parse_string(v); },
            "background_color" => ValueShape::Color, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.background_color = scalars::parse_color(v); },
        ]
    }
}

codec::define_object_spec! {
    pub(crate) static SPEC: ObjectSpec<TableChart> {
        doc_section: "",
        fields: [
            "theme" => ValueShape::Theme, default = DefaultMeta::Str("light"), essential = EssentialMask::bit(ChartId::Table)
                => |_, _, _| {},
            "dark_theme" => ValueShape::DarkTheme, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |_, _, _| {},
            "width" => ValueShape::Size, default = DefaultMeta::Int(600), essential = EssentialMask::bit(ChartId::Table)
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.width = n; } },
            "height" => ValueShape::Size, default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Table)
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.height = n; } },
            "x" => ValueShape::Number, default = DefaultMeta::Int(0), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.x = n; } },
            "y" => ValueShape::Number, default = DefaultMeta::Int(0), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.y = n; } },
            "font_family" => ValueShape::String, default = DefaultMeta::Str("Roboto"), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(s) = scalars::parse_string(v) { t.base.set_explicit_font_family(s); } },
            "background_color" => ValueShape::Color, default = DefaultMeta::Theme, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.base.set_explicit_background(c); } },
            "title_text" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Table)
                => |t, v, _| { if let Some(s) = scalars::parse_string(v) { t.title.text = s; } },
            "title_font_size" => ValueShape::Number, default = DefaultMeta::Int(18), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.title.font.size = n; } },
            "title_font_color" => ValueShape::Color, default = DefaultMeta::Theme, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.title.font.color = c; } },
            "title_font_weight" => ValueShape::String, default = DefaultMeta::Str("bold"), essential = EssentialMask::NONE
                => |t, v, _| { t.title.font.weight = scalars::parse_string(v); },
            "title_margin" => ValueShape::Margin, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.title.margin = scalars::parse_margin(v); },
            "title_align" => ValueShape::Enum(scalars::ALIGN_VALUES), default = DefaultMeta::Str("center"), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(a) = scalars::parse_align(v) { t.title.align = a; } },
            "title_height" => ValueShape::Number, default = DefaultMeta::Int(45), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.title.height = n; } },
            "sub_title_text" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Table)
                => |t, v, _| { if let Some(s) = scalars::parse_string(v) { t.sub_title.text = s; } },
            "sub_title_font_size" => ValueShape::Number, default = DefaultMeta::Int(14), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.sub_title.font.size = n; } },
            "sub_title_font_color" => ValueShape::Color, default = DefaultMeta::Theme, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.sub_title.font.color = c; } },
            "sub_title_font_weight" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.sub_title.font.weight = scalars::parse_string(v); },
            "sub_title_margin" => ValueShape::Margin, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.sub_title.margin = scalars::parse_margin(v); },
            "sub_title_align" => ValueShape::Enum(scalars::ALIGN_VALUES), default = DefaultMeta::Str("center"), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(a) = scalars::parse_align(v) { t.sub_title.align = a; } },
            "sub_title_height" => ValueShape::Number, default = DefaultMeta::Int(20), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.sub_title.height = n; } },
            "data" => ValueShape::Items(&TABLE_ROW_SHAPE), default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Table)
                => |t, v, _| {
                    if let Some(arr) = v.as_array() {
                        let mut data_list = Vec::with_capacity(arr.len());
                        let mut sparklines = Vec::new();
                        for (row, items) in arr.iter().enumerate() {
                            let mut list = Vec::new();
                            if let Some(sub_arr) = items.as_array() {
                                for (column, item) in sub_arr.iter().enumerate() {
                                    let text = match item {
                                        serde_json::Value::String(text) => text.clone(),
                                        serde_json::Value::Number(number) => number.to_string(),
                                        serde_json::Value::Bool(value) => value.to_string(),
                                        serde_json::Value::Array(values) => {
                                            sparklines.push(TableSparkline {
                                                indexes: vec![row, column],
                                                values: values
                                                    .iter()
                                                    .map(|val| val.as_f64().map_or(NIL_VALUE, |x| x as f32))
                                                    .collect(),
                                            });
                                            String::new()
                                        }
                                        _ => String::new(),
                                    };
                                    list.push(text);
                                }
                            }
                            data_list.push(list);
                        }
                        t.data = data_list;
                        t.sparklines = sparklines;
                    }
                },
            "spans" => ValueShape::NumberArray, default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Table)
                => |t, v, _| { if let Some(s) = scalars::parse_f32_slice(v) { t.spans = s; } },
            "text_aligns" => ValueShape::StringArray, default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Table)
                => |t, v, _| { if let Some(a) = scalars::parse_align_slice(v) { t.text_aligns = a; } },
            "sparkline_type" => ValueShape::Enum(&["line", "bar"]), default = DefaultMeta::Str("line"), essential = EssentialMask::NONE
                => |t, v, _| {
                    if let Some(s) = v.as_str() {
                        t.sparkline_type = if s.eq_ignore_ascii_case("bar") {
                            SparklineType::Bar
                        } else {
                            SparklineType::Line
                        };
                    }
                },
            "sparkline_color" => ValueShape::Color, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.sparkline_color = scalars::parse_color(v); },
            "border_color" => ValueShape::Color, default = DefaultMeta::Theme, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.border_color = c; } },
            "border_width" => ValueShape::Number, default = DefaultMeta::Int(1), essential = EssentialMask::NONE
                => |t, v, _| { t.border_width = scalars::parse_f32(v); },
            "header_row_padding" => ValueShape::Margin, default = DefaultMeta::Json("{\"left\": 10, \"top\": 8, \"right\": 10, \"bottom\": 8}"), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(m) = scalars::parse_margin(v) { t.header.row_padding = m; } },
            "header_row_height" => ValueShape::Number, default = DefaultMeta::Int(30), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.header.row_height = n; } },
            "header_font_size" => ValueShape::Number, default = DefaultMeta::Int(14), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.header.font.size = n; } },
            "header_font_color" => ValueShape::Color, default = DefaultMeta::Theme, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.header.font.color = c; } },
            "header_font_weight" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.header.font.weight = scalars::parse_string(v); },
            "header_background_color" => ValueShape::Color, default = DefaultMeta::Theme, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.header.background_color = c; } },
            "body_row_padding" => ValueShape::Margin, default = DefaultMeta::Json("{\"left\": 10, \"top\": 5, \"right\": 10, \"bottom\": 5}"), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(m) = scalars::parse_margin(v) { t.body.row_padding = m; } },
            "body_row_height" => ValueShape::Number, default = DefaultMeta::Int(30), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.body.row_height = n; } },
            "body_font_size" => ValueShape::Number, default = DefaultMeta::Int(14), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.body.font.size = n; } },
            "body_font_color" => ValueShape::Color, default = DefaultMeta::Theme, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.body.font.color = c; } },
            "body_font_weight" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.body.font.weight = scalars::parse_string(v); },
            "body_background_colors" => ValueShape::ColorArray, default = DefaultMeta::Theme, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(cs) = scalars::parse_color_slice(v) { t.body.background_colors = cs; } },
            "outlined" => ValueShape::Bool, default = DefaultMeta::Bool(false), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(b) = scalars::parse_bool(v) { t.outlined = b; } },
            "cell_styles" => ValueShape::ArrayOf(&CELL_STYLE_SPEC.meta), default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, ctx| {
                    if let Some(items) = codec::evaluate_array_of(&CELL_STYLE_SPEC, TableCellStyle::default, v, ctx) {
                        t.cell_styles = items;
                    }
                },
            "texts" => ValueShape::ArrayOf(&codec::shared::TEXT_SPEC.meta), default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, ctx| { if let Some(texts) = codec::shared::decode_texts(v, ctx) { t.texts = texts; } },
            "compact" => ValueShape::Bool, default = DefaultMeta::Bool(false), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(b) = scalars::parse_bool(v) { t.compact = b; } },
            "text_as_paths" => ValueShape::Bool, default = DefaultMeta::Bool(false), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(b) = scalars::parse_bool(v) { t.text_as_paths = b; } },
            "animation" => ValueShape::AnyOf(codec::shared::ANIMATION_VARIANTS), default = DefaultMeta::Bool(false), essential = EssentialMask::NONE
                => |t, v, ctx| {
                    if let Some(anim) = codec::shared::decode_animation(v, ctx) {
                        t.base.set_explicit_animation(anim);
                    }
                },
            "sketch" => ValueShape::AnyOf(codec::shared::SKETCH_VARIANTS), default = DefaultMeta::Bool(false), essential = EssentialMask::NONE
                => |t, v, ctx| {
                    if let Some(sk) = codec::shared::decode_sketch(v, ctx) {
                        t.base.set_explicit_sketch(sk);
                    }
                },
        ]
    }
}

impl TableChart {
    pub(crate) fn init_theme_for_codec(&mut self, t: Arc<Theme>) {
        self.header.row_padding = (10.0, 8.0).into();
        self.header.row_height = 30.0;
        self.body.row_padding = (10.0, 5.0).into();
        self.body.row_height = 30.0;
        self.fill_theme(t);
    }
    pub(crate) fn from_value_checked(
        value: &serde_json::Value,
        _prevalidated: bool,
    ) -> canvas::Result<TableChart> {
        codec::decode_standalone_chart(
            &SPEC,
            Self::init_theme_for_codec,
            |t, dark| t.dark_theme = dark,
            value,
            &[],
            &[&codec::shared::ENVELOPE_META],
        )
    }
    #[allow(dead_code)]
    pub(crate) fn from_value(value: &serde_json::Value) -> canvas::Result<TableChart> {
        Self::from_value_checked(value, false)
    }
    /// Creates a table chart from json.
    pub fn from_json(data: &str) -> canvas::Result<TableChart> {
        let value: serde_json::Value = serde_json::from_str(data)?;
        Self::from_value_checked(&value, false)
    }
    /// Creates a table chart with custom theme.
    pub fn new_with_theme(data: Vec<Vec<String>>, theme: &str) -> TableChart {
        let mut table = TableChart {
            data,
            header: TableHeaderConfig {
                row_padding: (10.0, 8.0).into(),
                row_height: 30.0,
                ..Default::default()
            },
            body: TableBodyConfig {
                row_padding: (10.0, 5.0).into(),
                row_height: 30.0,
                ..Default::default()
            },
            ..Default::default()
        };
        table.fill_theme(get_theme(theme));
        table
    }
    fn fill_theme(&mut self, t: Arc<Theme>) {
        self.base.frame.bind_inline_theme(Arc::clone(&t));
        self.font_family.clone_from(&t.font_family);
        self.width = t.width;
        self.background_color = t.background_color;

        // The title and the sub-title of the theme, whatever it holds of
        // them; a table leaves its title half as much room again.
        self.title = TitleConfig {
            height: t.title.height * 1.5,
            ..t.title.clone()
        };
        self.sub_title = t.sub_title.clone();
        self.texts = t.texts.clone();
        // The palette, for the sparklines.
        self.series.colors.clone_from(&t.series.colors);

        self.header.font.size = t.sub_title.font.size;
        self.header.font.color = t.sub_title.font.color;
        self.header.background_color = t.table_header_color;

        self.body.font.size = t.sub_title.font.size;
        self.body.font.color = t.sub_title.font.color;
        self.body.background_colors.clone_from(&t.table_body_colors);
        self.border_color = t.table_border_color;
    }
    /// Creates a table chart with default theme.
    pub fn new(data: Vec<Vec<String>>) -> TableChart {
        TableChart::new_with_theme(data, &get_default_theme_name())
    }
    fn render_title(&self, c: Canvas) -> f32 {
        let mut title_height = 0.0;

        if !self.title.text.is_empty() {
            let title_margin = self.title.margin.unwrap_or_default();
            let mut x = 0.0;
            if let Ok(title_box) =
                measure_text_width_family(&self.font_family, self.title.font.size, &self.title.text)
            {
                x = match self.title.align {
                    Align::Center => (c.width() - title_box.width()) / 2.0,
                    Align::Right => c.width() - title_box.width(),
                    _ => 0.0,
                }
            }
            let title_margin_bottom = title_margin.bottom;
            let b = c.child(title_margin).text(Text {
                text: self.title.text.clone(),
                font_family: Some(self.font_family.clone()),
                font_size: Some(self.title.font.size),
                font_weight: self.title.font.weight.clone(),
                font_color: Some(self.title.font.color),
                line_height: Some(self.title.height),
                x: Some(x),
                ..Default::default()
            });
            title_height = b.height() + title_margin_bottom;
        }
        if !self.sub_title.text.is_empty() {
            let mut sub_title_margin = self.sub_title.margin.unwrap_or_default();
            let mut x = 0.0;
            if let Ok(sub_title_box) = measure_text_width_family(
                &self.font_family,
                self.sub_title.font.size,
                &self.sub_title.text,
            ) {
                x = match self.sub_title.align {
                    Align::Center => (c.width() - sub_title_box.width()) / 2.0,
                    Align::Right => c.width() - sub_title_box.width(),
                    _ => 0.0,
                }
            }
            let sub_title_margin_bottom = sub_title_margin.bottom;
            sub_title_margin.top += self.title.height;
            let b = c.child(sub_title_margin).text(Text {
                text: self.sub_title.text.clone(),
                font_family: Some(self.font_family.clone()),
                font_size: Some(self.sub_title.font.size),
                font_color: Some(self.sub_title.font.color),
                font_weight: self.sub_title.font.weight.clone(),
                line_height: Some(self.sub_title.height),
                x: Some(x),
                ..Default::default()
            });
            // Down to the bottom of the sub-title from the top of the
            // table, which is below the room its texts reserve.
            title_height = b.outer_height() - c.margin.top + sub_title_margin_bottom;
        }
        title_height
    }
    /// Draws a sparkline in `area` of `c`.
    fn render_sparkline(
        &self,
        c: &mut Canvas,
        sparkline: &TableSparkline,
        area: Box,
        anim: Option<(&str, &str)>,
    ) {
        let color = self
            .sparkline_color
            .unwrap_or_else(|| get_color(&self.series.colors, 0));
        draw_sparkline(c, &sparkline.values, self.sparkline_type, color, area, anim);
    }
    /// Converts table chart to svg. The table sizes itself to its content;
    /// the rendered height is the `height` attribute of the returned svg.
    pub fn svg(&self) -> canvas::Result<String> {
        Ok(self.render()?.0)
    }
    /// Lays the table out on a canvas, whose components [`svg`](Self::svg)
    /// serialises: a renderer other than SVG draws them from here.
    pub fn canvas(&self) -> canvas::Result<canvas::Canvas> {
        Ok(self.layout()?.0)
    }

    /// Renders the svg and returns it with the computed (auto-sized) height.
    pub(crate) fn render(&self) -> canvas::Result<(String, f32)> {
        super::adaptive::render_adaptive(self)
    }

    /// Lays the table out and returns its canvas with the computed
    /// (auto-sized) height.
    pub(crate) fn layout(&self) -> canvas::Result<(canvas::Canvas, f32)> {
        if self.data.is_empty() {
            return Err(canvas::Error::Params {
                message: "data is empty".to_string(),
            });
        }
        let column_count = self.data[0].len();
        if column_count == 0 {
            return Err(canvas::Error::Params {
                message: "table header column is empty".to_string(),
            });
        }
        for item in self.data.iter() {
            if item.len() != column_count {
                return Err(canvas::Error::Params {
                    message: "data len is invalid".to_string(),
                });
            }
        }

        let mut c = self.new_canvas();
        // A table has no margin of its own: the room its texts reserve is
        // all there is around it.
        let reserved = reserved_margin(&self.texts, &self.font_family);
        c.margin = reserved;

        if !self.title.text.is_empty() {
            let mut title_height = self.title.height;
            if let Some(value) = self.title.margin {
                title_height += value.top + value.bottom;
            }
            if !self.sub_title.text.is_empty() {
                title_height += self.sub_title.height;
            }
            c.chrome_rect(
                super::canvas::ChromeRole::CanvasBackground,
                Rect {
                    fill: Some(self.background_color.into()),
                    left: 0.0,
                    top: 0.0,
                    width: c.width(),
                    height: title_height,
                    ..Default::default()
                },
            );
        }

        let title_height = self.render_title(c.child(Box::default()));

        c = c.child(Box {
            top: title_height,
            ..Default::default()
        });
        let width = c.width();
        let mut spans = vec![];
        let mut rest_width = width;
        let mut rest_count = 0.0_f32;
        for index in 0..column_count {
            if let Some(value) = self.spans.get(index) {
                let mut v = value.to_owned();
                if v < 1.0 {
                    v *= width;
                }
                // 如果值少于1.0的则认为平分剩余宽度
                if v > 1.0 {
                    rest_width -= v;
                    spans.push(v);
                    continue;
                }
            }
            rest_count += 1.0;
            spans.push(0.0);
        }
        // reassign the width of the table to 0 and divide the remaining width equally
        if rest_count > 0.0 {
            let unit_width = rest_width / rest_count;
            for item in spans.iter_mut() {
                if *item == 0.0 {
                    *item = unit_width;
                }
            }
        }

        let find_cell_style = |row: usize, column: usize| -> Option<&TableCellStyle> {
            for cell_style in self.cell_styles.iter() {
                if cell_style.indexes.len() != 2 {
                    continue;
                }
                if cell_style.indexes[0] != row || cell_style.indexes[1] != column {
                    continue;
                }
                return Some(cell_style);
            }
            None
        };

        let mut table_content_list = vec![];
        for (i, items) in self.data.iter().enumerate() {
            let mut font_size = self.body.font.size;
            let mut padding = self.body.row_padding.left + self.body.row_padding.right;
            let is_header = i == 0;
            if is_header {
                font_size = self.header.font.size;
                padding = self.header.row_padding.left + self.header.row_padding.right;
            }

            let mut row_content_list = vec![];
            for (j, item) in items.iter().enumerate() {
                // spans[j] can not be nil
                // minus the padding value
                let span_width = spans[j] - padding;
                if let Ok(result) = text_wrap_fit(&self.font_family, font_size, item, span_width) {
                    row_content_list.push(result);
                } else {
                    row_content_list.push(vec![item.clone()]);
                }
            }
            table_content_list.push(row_content_list);
        }
        let mut top = 0.0;
        let body_background_color_count = self.body.background_colors.len();

        for (i, items) in table_content_list.iter().enumerate() {
            let mut left = 0.0;
            let mut right = 0.0;
            let mut line_height = self.body.row_height;
            let mut padding = self.body.row_padding.top + self.body.row_padding.bottom;
            let mut font_size = self.body.font.size;
            let mut font_color = self.body.font.color;

            let is_header = i == 0;
            let mut font_weight = self.body.font.weight.clone();
            let bg_color = if is_header {
                line_height = self.header.row_height;
                padding = self.header.row_padding.top + self.header.row_padding.bottom;
                font_size = self.header.font.size;
                font_color = self.header.font.color;
                font_weight.clone_from(&self.header.font.weight);
                self.header.background_color
            } else if body_background_color_count == 0 {
                // An empty palette (`"body_background_colors": []`) means no
                // row striping rather than a division by zero.
                Color::transparent()
            } else {
                self.body.background_colors[(i - 1) % body_background_color_count]
            };

            let row_padding = if is_header {
                self.header.row_padding
            } else {
                self.body.row_padding
            };
            let mut count = 0;
            for content_list in items.iter() {
                if count < content_list.len() {
                    count = content_list.len();
                }
            }
            let row_height = line_height * count as f32 + padding;
            let anim_class = self.animation.as_ref().map(|_| "table-anim".to_string());
            let anim_style = self.animation.as_ref().map(|a| a.delay_style(i));

            c.chrome_rect(
                super::canvas::ChromeRole::TableRowBand,
                Rect {
                    fill: Some(bg_color.into()),
                    top,
                    width: c.width(),
                    height: row_height,
                    class: anim_class.clone(),
                    style: anim_style.clone(),
                    ..Default::default()
                },
            );
            if !self.border_color.is_transparent() || c.retain_transparent {
                c.line(Line {
                    color: Some(self.border_color),
                    stroke_width: self.border_width.unwrap_or(1.0),
                    top,
                    right: c.width(),
                    bottom: top,
                    class: anim_class.clone(),
                    style: anim_style.clone(),
                    ..Default::default()
                });
            }
            for (j, content_list) in items.iter().enumerate() {
                // spans[j] can not be nil
                let span_width = spans[j];

                let mut cell_font_color = font_color;
                let mut cell_font_weight = font_weight.clone();

                // get the table cell's background color
                if let Some(cell_style) = find_cell_style(i, j) {
                    if let Some(value) = cell_style.font_color {
                        cell_font_color = value;
                    }
                    if let Some(ref value) = cell_style.font_weight {
                        cell_font_weight = Some(value.clone());
                    }
                    if let Some(value) = cell_style.background_color {
                        c.rect(Rect {
                            fill: Some(value.into()),
                            left,
                            top: top + 1.0,
                            width: span_width,
                            height: row_height - 1.0,
                            class: anim_class.clone(),
                            style: anim_style.clone(),
                            ..Default::default()
                        });
                    }
                }

                // A sparkline is in the first line of its cell, in place of
                // the text: a little inside it, as the text is.
                let sparkline = self
                    .sparklines
                    .iter()
                    .find(|s| s.indexes.len() == 2 && s.indexes[0] == i && s.indexes[1] == j);
                if let Some(sparkline) = sparkline {
                    let top = top + row_padding.top;
                    self.render_sparkline(
                        &mut c,
                        sparkline,
                        Box {
                            left: left + row_padding.left,
                            top: top + line_height * 0.15,
                            right: left + span_width - row_padding.right,
                            bottom: top + line_height * 0.85,
                        },
                        anim_class.as_deref().zip(anim_style.as_deref()),
                    );
                }
                for (index, item) in content_list.iter().enumerate() {
                    if sparkline.is_some() {
                        break;
                    }
                    let mut dx = None;
                    if let Ok(measurement) =
                        measure_text_width_family(&self.font_family, font_size, item)
                    {
                        let mut align = Align::Left;
                        if let Some(value) = self.text_aligns.get(j) {
                            value.clone_into(&mut align);
                        }
                        let text_width = measurement.width();
                        let text_max_width = span_width - row_padding.left - row_padding.right;
                        dx = match align {
                            Align::Center => Some((text_max_width - text_width) / 2.0),
                            Align::Right => Some(text_max_width - text_width),
                            Align::Left => None,
                        };
                    }
                    c.child(row_padding).text(Text {
                        text: item.to_string(),
                        font_weight: cell_font_weight.clone(),
                        font_family: Some(self.font_family.clone()),
                        font_size: Some(font_size),
                        font_color: Some(cell_font_color),
                        line_height: Some(line_height),
                        dx,
                        x: Some(left),
                        y: Some(top + line_height * index as f32),
                        class: anim_class.clone(),
                        style: anim_style.clone(),
                        ..Default::default()
                    });
                }

                right += span_width;
                left = right
            }
            top += row_height;
        }
        if self.outlined {
            c.rect(Rect {
                color: Some(self.border_color),
                // The default of SVG is the default here: nothing is written.
                stroke_width: self.border_width.filter(|width| *width != 1.0),
                fill: Some(Color::transparent().into()),
                left: 0.0,
                top: 0.0,
                width: c.width(),
                height: top,
                ..Default::default()
            });
        }
        c.height = c.margin.top + top + reserved.bottom;
        let height = c.height;
        super::limits::check_active_canvas_sides(c.width(), height)?;
        // The reserved room is in the background of the table, below
        // everything else: the rows have only filled what is theirs.
        if reserved != Box::default() {
            c.prepend_chrome_rect(
                super::canvas::ChromeRole::CanvasBackground,
                Rect {
                    fill: Some(self.background_color.into()),
                    left: 0.0,
                    top: 0.0,
                    width: self.width,
                    height,
                    ..Default::default()
                },
            );
        }

        if let Some(ref anim) = self.animation {
            let css = format!(
                "@keyframes table-in{{from{{opacity:0}}to{{opacity:1}}}} \
                 .table-anim{{animation:table-in {}ms {} both}} {REDUCED_MOTION_STYLE}",
                anim.duration,
                anim.safe_easing(),
            );
            Ok((c.with_style(&css), height))
        } else {
            Ok((c, height))
        }
    }
}

impl TableChart {
    pub(crate) fn typed_data_points(&self) -> usize {
        let mut count = self
            .base
            .base_data_points()
            .saturating_add(self.spans.len())
            .saturating_add(self.text_aligns.len())
            .saturating_add(self.cell_styles.len());
        for row in &self.data {
            count = count.saturating_add(row.len());
        }
        for spark in &self.sparklines {
            count = count
                .saturating_add(spark.values.len())
                .saturating_add(spark.indexes.len());
        }
        count
    }
}

impl super::adaptive::AdaptiveSceneHost for TableChart {
    type Meta = f32;

    fn resolved_light_theme(&self) -> Arc<Theme> {
        self.base.resolved_light_theme()
    }

    fn adaptive_dark_theme(&self) -> Option<&Arc<Theme>> {
        self.dark_theme.as_ref()
    }

    fn is_compact(&self) -> bool {
        self.compact
    }

    fn envelope_data_points(&self, _cap: usize) -> usize {
        self.typed_data_points()
    }

    fn check_typed_envelope(&self, limits: &super::schema::RenderLimits) -> canvas::Result<()> {
        self.base.check_typed_canvas_sides(limits)?;
        let pts = self.typed_data_points();
        if pts > limits.max_data_points {
            return Err(super::limits::fail_typed_limit(
                "max_data_points",
                format!(
                    "total data points ({pts}) exceed max_data_points ({})",
                    limits.max_data_points
                ),
            ));
        }
        Ok(())
    }

    fn prepare_light_pass(&self) -> Self {
        let mut lc = self.clone();
        lc.dark_theme = None;
        lc.compact = false;
        lc.base.frame.retain_transparent = true;
        lc
    }

    fn apply_dark_pass(&self, dark: Option<&Arc<Theme>>) -> Self {
        let Some(dark) = dark else {
            return self.prepare_light_pass();
        };
        let light = self.resolved_light_theme();
        let mut dc = self.clone();
        dc.base.frame.bind_inline_theme(Arc::clone(dark));
        dc.is_light = dark.is_light;
        dc.dark_theme = None;
        dc.compact = false;
        dc.base.frame.retain_transparent = true;
        if !self.base.frame.has_explicit(ExplicitMask::BACKGROUND)
            && dc.background_color == light.background_color
        {
            dc.background_color = dark.background_color;
        }
        if dc.title.font.color == light.title.font.color {
            dc.title.font.color = dark.title.font.color;
        }
        if dc.sub_title.font.color == light.sub_title.font.color {
            dc.sub_title.font.color = dark.sub_title.font.color;
        }
        if dc.series.colors == light.series.colors {
            dc.series.colors.clone_from(&dark.series.colors);
        }
        if dc.header.font.color == light.sub_title.font.color {
            dc.header.font.color = dark.sub_title.font.color;
        }
        if dc.header.background_color == light.table_header_color {
            dc.header.background_color = dark.table_header_color;
        }
        if dc.body.font.color == light.sub_title.font.color {
            dc.body.font.color = dark.sub_title.font.color;
        }
        if dc.body.background_colors == light.table_body_colors {
            dc.body
                .background_colors
                .clone_from(&dark.table_body_colors);
        }
        if dc.border_color == light.table_border_color {
            dc.border_color = dark.table_border_color;
        }
        ChartBase::apply_dark_texts_delta(&mut dc.texts, &light, dark);
        dc
    }

    fn render_scene(&self) -> canvas::Result<(canvas::Canvas, f32)> {
        self.layout()
    }
}

#[cfg(test)]
mod tests {
    use super::{TableCellStyle, TableChart};
    use crate::{Align, THEME_ANT, THEME_DARK, THEME_GRAFANA};

    #[test]
    fn table_basic() {
        let mut table_chart = TableChart::new(vec![
            vec![
                "Name".to_string(),
                "Price".to_string(),
                "Change".to_string(),
            ],
            vec![
                "Datadog Inc".to_string(),
                "97.32".to_string(),
                "-7.49%".to_string(),
            ],
            vec![
                "Hashicorp Inc".to_string(),
                "28.66".to_string(),
                "-9.25%".to_string(),
            ],
            vec![
                "Gitlab Inc".to_string(),
                "51.63".to_string(),
                "+4.32%".to_string(),
            ],
        ]);
        table_chart.title.text = "NASDAQ".to_string();
        table_chart.cell_styles = vec![TableCellStyle {
            indexes: vec![1, 2],
            font_weight: Some("bold".to_string()),
            background_color: Some("#3bb357".into()),
            font_color: Some(("#fff").into()),
        }];
        table_chart.outlined = true;
        assert_snapshot!("table_chart/basic.svg", table_chart.svg().unwrap());
    }

    #[test]
    fn table_multi_lines() {
        let mut table_chart = TableChart::new(vec![
            vec![
                "Name".to_string(),
                "Price".to_string(),
                "ChangeChangeChangeChangeChangeChange".to_string(),
            ],
            vec![
                "Datadog Inc".to_string(),
                "97.32".to_string(),
                "-7.49%".to_string(),
            ],
            vec![
                "Hashicorp Inc".to_string(),
                "28.66".to_string(),
                "Hashicorp Inc Hashicorp Inc -9.25%".to_string(),
            ],
            vec![
                "Gitlab Inc".to_string(),
                "51.63".to_string(),
                "+4.32%".to_string(),
            ],
        ]);
        table_chart.title.text = "NASDAQ".to_string();
        table_chart.text_aligns = vec![Align::Left, Align::Center];
        table_chart.cell_styles = vec![
            TableCellStyle {
                indexes: vec![1, 2],
                font_weight: Some("bold".to_string()),
                background_color: Some("#3bb357".into()),
                font_color: Some(("#fff").into()),
            },
            TableCellStyle {
                indexes: vec![2, 1],
                background_color: Some("#3bb357".into()),
                font_color: Some(("#fff").into()),
                ..Default::default()
            },
        ];
        assert_snapshot!("table_chart/multi_lines.svg", table_chart.svg().unwrap());
    }

    #[test]
    fn table_basic_dark() {
        let mut table_chart = TableChart::new_with_theme(
            vec![
                vec![
                    "Name".to_string(),
                    "Price".to_string(),
                    "Change".to_string(),
                ],
                vec![
                    "Datadog Inc".to_string(),
                    "97.32".to_string(),
                    "-7.49%".to_string(),
                ],
                vec![
                    "Hashicorp Inc".to_string(),
                    "28.66".to_string(),
                    "-9.25%".to_string(),
                ],
                vec![
                    "Gitlab Inc".to_string(),
                    "51.63".to_string(),
                    "+4.32%".to_string(),
                ],
            ],
            THEME_DARK,
        );
        table_chart.title.text = "NASDAQ".to_string();
        table_chart.text_aligns = vec![Align::Left, Align::Center, Align::Right];
        assert_snapshot!("table_chart/basic_dark.svg", table_chart.svg().unwrap());
    }

    #[test]
    fn table_basic_ant() {
        let mut table_chart = TableChart::new_with_theme(
            vec![
                vec![
                    "Name".to_string(),
                    "Price".to_string(),
                    "Change".to_string(),
                ],
                vec![
                    "Datadog Inc".to_string(),
                    "97.32".to_string(),
                    "-7.49%".to_string(),
                ],
                vec![
                    "Hashicorp Inc".to_string(),
                    "28.66".to_string(),
                    "-9.25%".to_string(),
                ],
                vec![
                    "Gitlab Inc".to_string(),
                    "51.63".to_string(),
                    "+4.32%".to_string(),
                ],
            ],
            THEME_ANT,
        );
        table_chart.title.text = "NASDAQ".to_string();
        table_chart.text_aligns = vec![Align::Left, Align::Center, Align::Right];
        assert_snapshot!("table_chart/basic_ant.svg", table_chart.svg().unwrap());
    }

    #[test]
    fn table_basic_grafana() {
        let mut table_chart = TableChart::new_with_theme(
            vec![
                vec![
                    "Name".to_string(),
                    "Price".to_string(),
                    "Change".to_string(),
                ],
                vec![
                    "Datadog Inc".to_string(),
                    "97.32".to_string(),
                    "-7.49%".to_string(),
                ],
                vec![
                    "Hashicorp Inc".to_string(),
                    "28.66".to_string(),
                    "-9.25%".to_string(),
                ],
                vec![
                    "Gitlab Inc".to_string(),
                    "51.63".to_string(),
                    "+4.32%".to_string(),
                ],
            ],
            THEME_GRAFANA,
        );
        table_chart.title.text = "NASDAQ".to_string();
        table_chart.sub_title.text = "stock".to_string();
        table_chart.spans = vec![0.5, 0.3, 0.2];
        let green = "#2d7c2b".into();
        let red = "#a93b01".into();
        table_chart.cell_styles = vec![
            TableCellStyle {
                indexes: vec![1, 2],
                font_weight: Some("bold".to_string()),
                background_color: Some(green),
                ..Default::default()
            },
            TableCellStyle {
                indexes: vec![2, 2],
                font_weight: Some("bold".to_string()),
                background_color: Some(green),
                ..Default::default()
            },
            TableCellStyle {
                indexes: vec![3, 2],
                font_weight: Some("bold".to_string()),
                background_color: Some(red),
                ..Default::default()
            },
        ];
        table_chart.spans = vec![150.0, 0.4];
        table_chart.text_aligns = vec![Align::Left, Align::Center, Align::Center];
        assert_snapshot!("table_chart/basic_grafana.svg", table_chart.svg().unwrap());
    }

    #[test]
    fn sketch_preserves_tall_row_bands_via_chrome_role() {
        let mut table = TableChart::new(vec![
            vec!["Item".to_string(), "Status".to_string()],
            vec!["Tall Row One".to_string(), "OK".to_string()],
            vec!["Tall Row Two".to_string(), "WARN".to_string()],
        ]);
        table.body.row_height = 64.0;
        table.sketch = Some(crate::SketchConfig::default());

        let (canvas, _height) = table.layout().unwrap();
        assert!(canvas.explicit_chrome);
        let row_band_rects = canvas
            .components
            .borrow()
            .iter()
            .enumerate()
            .filter(|(i, _)| canvas.role_of(*i) == Some(super::canvas::ChromeRole::TableRowBand))
            .count();
        // Header + 2 tall body bands (> 45px) each carry `ChromeRole::TableRowBand`.
        assert_eq!(3, row_band_rects);

        let svg = table.svg().unwrap();
        // Header + 2 tall body bands (> 45px) must stay crisp `<rect` chrome,
        // never perturbed into wobbly `<path>` elements.
        assert!(
            svg.matches("<rect").count() >= 3,
            "expected crisp chrome <rect> bands in sketch table SVG:\n{svg}"
        );
        assert!(
            !svg.contains(" Z\" fill=\"#FAF9F9\""),
            "tall row band was mistakenly sketched into a path:\n{svg}"
        );
    }
}
