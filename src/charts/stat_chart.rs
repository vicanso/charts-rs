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

use super::base::ChartBase;
use super::canvas;
use super::codec::{self, ChartId, DefaultMeta, EssentialMask, ObjectSpec, ValueShape, scalars};
use super::color::*;
use super::common::*;
use super::component::*;
use super::font::text_ellipsis;
use super::table_chart::{SparklineType, draw_sparkline};
use super::theme::{get_default_theme_name, get_theme};
use super::util::*;
use crate::charts::measure_text_width_family;

/// Padding inside each stat card.
const CARD_PADDING: f32 = 16.0;
/// Vertical gap between label, value, and delta rows.
const ROW_GAP: f32 = 8.0;

/// One card of a stat chart: a label, a big figure, its change, and a trend.
#[derive(Clone, Debug, PartialEq)]
pub struct StatItem {
    /// Card title shown at the top-left of the card.
    pub label: String,
    /// Numeric value of the KPI; `NIL_VALUE` renders as `"-"`.
    pub value: f32,
    /// Explicit text shown instead of formatting `value`.
    pub value_text: Option<String>,
    /// Optional unit appended to the formatted `value` (e.g. `"ms"`, `"%"`).
    pub unit: Option<String>,
    /// Period-over-period change (`> 0` up, `< 0` down, `0` flat).
    pub delta: Option<f32>,
    /// Context text following the delta (e.g. `"vs last week"`).
    pub delta_label: Option<String>,
    /// Optional inline trend values drawn as a sparkline in the lower-right.
    pub sparkline: Vec<f32>,
    /// Color override for the value text and sparkline.
    pub color: Option<Color>,
}

impl Default for StatItem {
    fn default() -> Self {
        StatItem {
            label: String::new(),
            value: NIL_VALUE,
            value_text: None,
            unit: None,
            delta: None,
            delta_label: None,
            sparkline: vec![],
            color: None,
        }
    }
}

impl From<(&str, f32)> for StatItem {
    fn from((label, value): (&str, f32)) -> Self {
        StatItem {
            label: label.to_string(),
            value,
            ..Default::default()
        }
    }
}

codec::define_object_spec! {
    static STAT_ITEM_SPEC: ObjectSpec<StatItem> {
        doc_section: "items",
        fields: [
            "label" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Stat)
                => |t, v, _| { if let Some(s) = scalars::parse_string(v) { t.label = s; } },
            "value" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Stat)
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.value = n; } },
            "value_text" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.value_text = scalars::parse_string(v); },
            "unit" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Stat)
                => |t, v, _| { t.unit = scalars::parse_string(v); },
            "delta" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Stat)
                => |t, v, _| { t.delta = scalars::parse_f32(v); },
            "delta_label" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.delta_label = scalars::parse_string(v); },
            "sparkline" => ValueShape::NumberArray, default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Stat)
                => |t, v, _| {
                    if let Some(vals) = scalars::parse_f32_slice_nil(v) {
                        t.sparkline = vals.into_iter().map(|x| x.unwrap_or(NIL_VALUE)).collect();
                    }
                },
            "color" => ValueShape::Color, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.color = scalars::parse_color(v); },
        ]
    }
}

codec::define_object_spec! {
    pub(crate) static SPEC: ObjectSpec<StatChart> {
        doc_section: "",
        finish: |t, obj, _| {
            if obj.get("height").and_then(scalars::parse_f32).is_none() {
                t.height = t.natural_height();
            }
        },
        fields: [
            "items" => ValueShape::ArrayOf(&STAT_ITEM_SPEC.meta), default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Stat)
                => |t, v, ctx| {
                    if let Some(items) = codec::evaluate_array_of(&STAT_ITEM_SPEC, StatItem::default, v, ctx) {
                        t.items = items;
                    }
                },
            "columns" => ValueShape::Count, default = DefaultMeta::Int(0), essential = EssentialMask::bit(ChartId::Stat)
                => |t, v, _| { if let Some(n) = scalars::parse_usize(v) { t.columns = n; } },
            "gap" => ValueShape::Number, default = DefaultMeta::Int(12), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.gap = n; } },
            "card_height" => ValueShape::Number, default = DefaultMeta::Int(104), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.card_height = n; } },
            "value_formatter" => ValueShape::String, default = DefaultMeta::Str("{t}"), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(s) = scalars::parse_string(v) { t.value_formatter = s; } },
            "delta_formatter" => ValueShape::String, default = DefaultMeta::Str("{c}%"), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(s) = scalars::parse_string(v) { t.delta_formatter = s; } },
            "up_color" => ValueShape::Color, default = DefaultMeta::Str("#3BA272"), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.up_color = c; } },
            "down_color" => ValueShape::Color, default = DefaultMeta::Str("#EE6666"), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.down_color = c; } },
            "card_background_color" => ValueShape::Color, default = DefaultMeta::Theme, essential = EssentialMask::NONE
                => |t, v, _| { t.card_background_color = scalars::parse_color(v); },
            "card_border_color" => ValueShape::Color, default = DefaultMeta::Theme, essential = EssentialMask::NONE
                => |t, v, _| { t.card_border_color = scalars::parse_color(v); },
            "card_radius" => ValueShape::Number, default = DefaultMeta::Int(6), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.card_radius = n; } },
            "value_font_size" => ValueShape::Number, default = DefaultMeta::Int(28), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.value_font_size = n; } },
            "label_font_size" => ValueShape::Number, default = DefaultMeta::Int(14), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.label_font_size = n; } },
            "sparkline_type" => ValueShape::Enum(&["line", "bar"]), default = DefaultMeta::Str("line"), essential = EssentialMask::NONE
                => |t, v, _| {
                    if let Some(kind) = v.as_str() {
                        t.sparkline_type = if kind.eq_ignore_ascii_case("bar") {
                            SparklineType::Bar
                        } else {
                            SparklineType::Line
                        };
                    }
                },
        ]
    }
}

impl codec::CoreChartCodec for StatChart {
    const SPEC: &'static ObjectSpec<Self> = &SPEC;
    fn base_and_y_axis_mut(&mut self) -> (&mut ChartBase, &mut Vec<YAxisConfig>) {
        (&mut self.base, &mut self.y_axis_configs)
    }
    fn on_theme_init(&mut self, base: &codec::BaseDecodeTarget) {
        self.default_border_color = base
            .theme_arc
            .as_ref()
            .map(|t| t.table_border_color)
            .unwrap_or_default();
    }
}

impl super::adaptive::CoreChartHost for StatChart {
    fn render_canvas(&self) -> canvas::Result<canvas::Canvas> {
        self.canvas()
    }
    fn extra_data_points(&self, _cap: usize) -> usize {
        self.items.iter().fold(0usize, |acc, item| {
            acc.saturating_add(1).saturating_add(item.sparkline.len())
        })
    }
    fn apply_extra_dark_delta(
        &mut self,
        light: &super::theme::Theme,
        dark: &std::sync::Arc<super::theme::Theme>,
    ) {
        if self.default_border_color == light.table_border_color
            || self.default_border_color.is_zero()
        {
            self.default_border_color = dark.table_border_color;
        }
    }
}

/// A grid of KPI / stat cards showing big values, period-over-period changes,
/// and optional sparklines.
///
/// When `height` is not set in JSON, `from_json` sets it to
/// [`StatChart::natural_height`]. If `items` or layout options are modified
/// after construction, update `chart.height = chart.natural_height()` to resize
/// the canvas accordingly.
#[derive(Clone, Debug, PartialEq)]
pub struct StatChart {
    /// The shared chart options (size, title, margin, background); exposed
    /// directly on the chart through `Deref`, e.g. `chart.title.text`.
    pub base: ChartBase,
    /// The KPI cards, laid out left-to-right, top-to-bottom.
    pub items: Vec<StatItem>,
    /// Number of columns; `0` (default) places all cards in a single row.
    pub columns: usize,
    /// Gap between cards in pixels (default: `12.0`).
    pub gap: f32,
    /// Target height of one card used when computing [`StatChart::natural_height`]
    /// (default: `104.0`).
    pub card_height: f32,
    /// Formatter for `value` using `{c}` / `{t}` placeholders (default: `"{t}"`).
    pub value_formatter: String,
    /// Formatter for `|delta|` (default: `"{c}%"`).
    pub delta_formatter: String,
    /// Color for positive deltas (default: green `(59, 162, 114)`).
    pub up_color: Color,
    /// Color for negative deltas (default: red `(238, 102, 102)`). Swap with
    /// `up_color` for red-up / green-down conventions.
    pub down_color: Color,
    /// Card fill color; defaults to the chart/theme `background_color`.
    pub card_background_color: Option<Color>,
    /// Card border color; defaults to the theme's `table_border_color`.
    pub card_border_color: Option<Color>,
    /// Corner radius of each card in pixels (default: `6.0`).
    pub card_radius: f32,
    /// Font size of the primary value text (default: `28.0`).
    pub value_font_size: f32,
    /// Font size of the card label and delta row (default: `14.0`).
    pub label_font_size: f32,
    /// Sparkline style: line (default) or bar.
    pub sparkline_type: SparklineType,
    y_axis_configs: Vec<YAxisConfig>,
    default_border_color: Color,
}

impl Default for StatChart {
    fn default() -> Self {
        StatChart {
            base: ChartBase::default(),
            items: vec![],
            columns: 0,
            gap: 12.0,
            card_height: 104.0,
            value_formatter: "{t}".to_string(),
            delta_formatter: "{c}%".to_string(),
            up_color: (59, 162, 114).into(),
            down_color: (238, 102, 102).into(),
            card_background_color: None,
            card_border_color: None,
            card_radius: 6.0,
            value_font_size: 28.0,
            label_font_size: 14.0,
            sparkline_type: SparklineType::Line,
            y_axis_configs: vec![],
            default_border_color: Color::default(),
        }
    }
}

impl std::ops::Deref for StatChart {
    type Target = ChartBase;
    fn deref(&self) -> &ChartBase {
        &self.base
    }
}

impl std::ops::DerefMut for StatChart {
    fn deref_mut(&mut self) -> &mut ChartBase {
        &mut self.base
    }
}

impl StatChart {
    fn grid_dims(&self) -> (usize, usize) {
        let n = self.items.len();
        let cols = if self.columns == 0 {
            n.max(1)
        } else {
            self.columns.min(n.max(1))
        };
        let rows = if n == 0 { 0 } else { n.div_ceil(cols) };
        (cols, rows)
    }

    /// Computes the natural total chart height for the current `items`,
    /// `columns`, `card_height`, `gap`, margins, and titles.
    pub fn natural_height(&self) -> f32 {
        let (_, rows) = self.grid_dims();
        let title_height = self.base.header_title_height();
        let min_card_h =
            2.0 * CARD_PADDING + 2.0 * self.label_font_size + self.value_font_size + 2.0 * ROW_GAP;
        let eff_card_h = self.card_height.max(min_card_h);
        let cards_height = if rows == 0 {
            0.0
        } else {
            rows as f32 * eff_card_h + self.gap * rows.saturating_sub(1) as f32
        };
        let vertical_margin = if title_height > 0.0 {
            (self.margin.top + self.margin.bottom).max(self.margin.top * 2.0)
        } else {
            self.margin.top + self.margin.bottom
        };
        vertical_margin + title_height + cards_height
    }

    /// Creates a stat chart with the default theme.
    pub fn new(items: Vec<StatItem>) -> StatChart {
        StatChart::new_with_theme(items, &get_default_theme_name())
    }

    /// Creates a stat chart with a custom theme.
    pub fn new_with_theme(items: Vec<StatItem>, theme: &str) -> StatChart {
        let mut c = StatChart {
            items,
            ..Default::default()
        };
        let theme = get_theme(theme);
        c.default_border_color = theme.table_border_color;
        c.base.fill_theme(theme, &mut c.y_axis_configs);
        c.height = c.natural_height();
        c
    }

    /// Creates a stat chart from JSON.
    pub fn from_json(data: &str) -> canvas::Result<StatChart> {
        let value: serde_json::Value = serde_json::from_str(data)?;
        Self::from_value_checked(&value, false)
    }
    #[allow(dead_code)]
    pub(crate) fn from_value(value: &serde_json::Value) -> canvas::Result<StatChart> {
        Self::from_value_checked(value, false)
    }
    pub(crate) fn from_value_checked(
        data: &serde_json::Value,
        _prevalidated: bool,
    ) -> canvas::Result<StatChart> {
        codec::decode_core(data, &[&codec::shared::ENVELOPE_META])
    }

    fn format_value(&self, item: &StatItem) -> String {
        if let Some(ref text) = item.value_text {
            return text.clone();
        }
        if !item.value.is_finite() || item.value == NIL_VALUE {
            return "-".to_string();
        }
        let mut s = format_series_label(&self.value_formatter, item.value, "", "");
        if let Some(ref unit) = item.unit {
            s.push_str(unit);
        }
        s
    }

    /// Renders the chart to an SVG string.
    pub fn svg(&self) -> canvas::Result<String> {
        super::adaptive::render_adaptive_svg(self)
    }
    /// Lays the chart out on a canvas, whose components [`svg`](Self::svg)
    /// serialises: a renderer other than SVG draws them from here.
    pub fn canvas(&self) -> canvas::Result<canvas::Canvas> {
        let mut c = self.new_canvas();
        let axis_top = self.render_header(&mut c);
        let content = c.child(Box {
            top: axis_top,
            ..Default::default()
        });
        if self.items.is_empty() {
            self.render_empty_text(content);
            return Ok(c);
        }

        let (width, height) = (content.width(), content.height());
        if width <= 0.0 || height <= 0.0 {
            return Ok(c);
        }

        let (cols, rows) = self.grid_dims();
        let card_w = ((width - self.gap * (cols - 1) as f32) / cols as f32).max(1.0);
        let card_h = ((height - self.gap * (rows - 1) as f32) / rows as f32).max(1.0);
        let p = CARD_PADDING;
        let bg_color = self.card_background_color.unwrap_or(self.background_color);
        let border_color = self.card_border_color.unwrap_or_else(|| {
            let base = if self.default_border_color.is_zero() {
                get_theme(&get_default_theme_name()).table_border_color
            } else {
                self.default_border_color
            };
            if !bg_color.is_transparent() && !bg_color.is_light() && base.is_light() {
                Color::from((52, 55, 65))
            } else {
                base
            }
        });
        let label_color = self.x_axis.font.color;

        let single_card = self.items.len() == 1;
        let anim_class = self.animation.as_ref().map(|_| "stat-anim".to_string());
        for (i, item) in self.items.iter().enumerate() {
            let row = i / cols;
            let col = i % cols;
            let cx = col as f32 * (card_w + self.gap);
            let cy = row as f32 * (card_h + self.gap);
            let mut card = content.child(Box {
                left: cx,
                top: cy,
                ..Default::default()
            });
            let (base_step, trend_step, spark_step) =
                if single_card { (0, 1, 2) } else { (i, i, i) };
            let base_style = self.animation.as_ref().map(|a| a.delay_style(base_step));
            let trend_style = self.animation.as_ref().map(|a| a.delay_style(trend_step));
            let spark_style = self.animation.as_ref().map(|a| a.delay_style(spark_step));

            let value_display = self.format_value(item);
            card.rect(Rect {
                fill: Some(bg_color.into()),
                color: Some(border_color),
                stroke_width: Some(1.0),
                left: 0.0,
                top: 0.0,
                width: card_w,
                height: card_h,
                rx: Some(self.card_radius),
                ry: Some(self.card_radius),
                title: self
                    .tooltip
                    .show
                    .then(|| format!("{}: {}", item.label, value_display)),
                class: anim_class.clone(),
                style: base_style.clone(),
                ..Default::default()
            });

            let inner_w = (card_w - 2.0 * p).max(0.0);
            if !item.label.is_empty() && inner_w > 0.0 {
                let clipped = text_ellipsis(
                    &self.font_family,
                    self.label_font_size,
                    &item.label,
                    inner_w,
                );
                card.text(Text {
                    text: clipped,
                    font_family: Some(self.font_family.clone()),
                    font_size: Some(self.label_font_size),
                    font_color: Some(label_color),
                    font_weight: self.x_axis.font.weight.clone(),
                    x: Some(p),
                    y: Some(p + self.label_font_size / 2.0),
                    dominant_baseline: Some("central".to_string()),
                    class: anim_class.clone(),
                    style: base_style.clone(),
                    ..Default::default()
                });
            }

            let value_top = p + self.label_font_size + ROW_GAP;
            let value_color = item.color.unwrap_or(self.title.font.color);
            let spark_reserve = if item.sparkline.is_empty() {
                0.0
            } else {
                (card_w * 0.18).clamp(16.0, 32.0) + 10.0
            };
            let avail_value_w = if spark_reserve > 0.0 && inner_w >= spark_reserve + 32.0 {
                inner_w - spark_reserve
            } else {
                inner_w
            };
            let measure_bold = |size: f32, text: &str| -> f32 {
                measure_text_width_family(&self.font_family, size, text)
                    .map(|b| b.width() * 1.06)
                    .unwrap_or_default()
            };
            let mut rendered_value = value_display;
            let mut rendered_value_font_size = self.value_font_size;
            let mut value_w = measure_bold(rendered_value_font_size, &rendered_value);
            if avail_value_w > 0.0 && value_w > avail_value_w {
                let min_font = 12.0_f32.min(self.value_font_size);
                rendered_value_font_size = (self.value_font_size * (avail_value_w / value_w))
                    .clamp(min_font, self.value_font_size);
                value_w = measure_bold(rendered_value_font_size, &rendered_value);
                while value_w > avail_value_w && rendered_value_font_size > min_font {
                    rendered_value_font_size =
                        (rendered_value_font_size * (avail_value_w / value_w) * 0.98)
                            .min(rendered_value_font_size - 0.5)
                            .max(min_font);
                    value_w = measure_bold(rendered_value_font_size, &rendered_value);
                }
                if value_w > avail_value_w {
                    rendered_value = text_ellipsis(
                        &self.font_family,
                        rendered_value_font_size,
                        &rendered_value,
                        avail_value_w / 1.06,
                    );
                    value_w = measure_bold(rendered_value_font_size, &rendered_value);
                }
            }
            if inner_w > 0.0 {
                card.text(Text {
                    text: rendered_value,
                    font_family: Some(self.font_family.clone()),
                    font_size: Some(rendered_value_font_size),
                    font_color: Some(value_color),
                    font_weight: Some("bold".to_string()),
                    x: Some(p),
                    y: Some(value_top + self.value_font_size / 2.0),
                    dominant_baseline: Some("central".to_string()),
                    class: anim_class.clone(),
                    style: base_style,
                    ..Default::default()
                });
            }

            let delta_top = value_top + self.value_font_size + ROW_GAP;
            let delta_cy = delta_top + self.label_font_size / 2.0;
            let mut cursor_x = p;
            let mut text_right = p + value_w + 10.0;

            if let Some(delta) = item.delta.filter(|d| d.is_finite()) {
                let (tri_dir, delta_color) = if delta > 0.0 {
                    (Some(true), self.up_color)
                } else if delta < 0.0 {
                    (Some(false), self.down_color)
                } else {
                    (None, label_color)
                };
                if let Some(up) = tri_dir {
                    let half = 3.5;
                    let w = 8.0;
                    let points = if up {
                        vec![
                            Point {
                                x: cursor_x,
                                y: delta_cy + half,
                            },
                            Point {
                                x: cursor_x + w,
                                y: delta_cy + half,
                            },
                            Point {
                                x: cursor_x + w / 2.0,
                                y: delta_cy - half,
                            },
                        ]
                    } else {
                        vec![
                            Point {
                                x: cursor_x,
                                y: delta_cy - half,
                            },
                            Point {
                                x: cursor_x + w,
                                y: delta_cy - half,
                            },
                            Point {
                                x: cursor_x + w / 2.0,
                                y: delta_cy + half,
                            },
                        ]
                    };
                    card.polygon(Polygon {
                        fill: Some(delta_color),
                        points,
                        class: anim_class.clone(),
                        style: trend_style.clone(),
                        ..Default::default()
                    });
                    cursor_x += w + 4.0;
                }
                let delta_str = format_series_label(&self.delta_formatter, delta.abs(), "", "");
                card.text(Text {
                    text: delta_str.clone(),
                    font_family: Some(self.font_family.clone()),
                    font_size: Some(self.label_font_size),
                    font_color: Some(delta_color),
                    x: Some(cursor_x),
                    y: Some(delta_cy),
                    dominant_baseline: Some("central".to_string()),
                    class: anim_class.clone(),
                    style: trend_style.clone(),
                    ..Default::default()
                });
                let delta_w =
                    measure_text_width_family(&self.font_family, self.label_font_size, &delta_str)
                        .map(|b| b.width())
                        .unwrap_or_default();
                cursor_x += delta_w + 6.0;
                text_right = text_right.max(cursor_x + 4.0);
            }

            if let Some(ref delta_label) = item.delta_label
                && !delta_label.is_empty()
            {
                let avail = (card_w - p - cursor_x).max(0.0);
                if avail > 0.0 {
                    let shown =
                        text_ellipsis(&self.font_family, self.label_font_size, delta_label, avail);
                    let delta_label_w =
                        measure_text_width_family(&self.font_family, self.label_font_size, &shown)
                            .map(|b| b.width())
                            .unwrap_or_default();
                    card.text(Text {
                        text: shown,
                        font_family: Some(self.font_family.clone()),
                        font_size: Some(self.label_font_size),
                        font_color: Some(label_color),
                        x: Some(cursor_x),
                        y: Some(delta_cy),
                        dominant_baseline: Some("central".to_string()),
                        class: anim_class.clone(),
                        style: trend_style,
                        ..Default::default()
                    });
                    text_right = text_right.max(cursor_x + delta_label_w + 10.0);
                }
            }

            if !item.sparkline.is_empty() {
                let spark_bottom = card_h - p;
                let spark_top = spark_bottom - 36.0_f32.min(card_h * 0.35);
                let spark_left = (card_w * 0.55).max(text_right);
                let spark_right = card_w - p;
                if spark_right - spark_left >= 16.0 {
                    let spark_color = item
                        .color
                        .unwrap_or_else(|| get_color(&self.series.colors, i));
                    draw_sparkline(
                        &mut card,
                        &item.sparkline,
                        self.sparkline_type,
                        spark_color,
                        Box {
                            left: spark_left,
                            top: spark_top,
                            right: spark_right,
                            bottom: spark_bottom,
                        },
                        anim_class.as_deref().zip(spark_style.as_deref()),
                    );
                }
            }
        }

        if let Some(ref anim) = self.animation {
            let css = format!(
                "@keyframes stat-in{{from{{opacity:0}}to{{opacity:1}}}} \
                 .stat-anim{{animation:stat-in {}ms {} both}} {REDUCED_MOTION_STYLE}",
                anim.duration,
                anim.safe_easing(),
            );
            Ok(c.with_style(&css))
        } else {
            Ok(c)
        }
    }
}
