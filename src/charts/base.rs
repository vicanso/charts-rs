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

//! The shared chart state and rendering helpers. Every chart struct embeds a
//! [`ChartBase`] (exposed through `Deref`/`DerefMut`, so `chart.title.text`
//! reads and writes it) instead of repeating these fields, and the theme filling,
//! JSON option parsing and common render passes live here as ordinary
//! methods — compiled once, lint-covered and debuggable, replacing the old
//! `#[derive(Chart)]` proc-macro expansion.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::sync::Arc;

use super::canvas;
use super::canvas::Canvas;
use super::color::*;
use super::common::*;
use super::component::*;
use super::font::text_ellipsis;
use super::measure_text_width_family;
use super::params::*;
use super::path::{smooth_path_length, straight_path_length};
use super::schema;
use super::theme::{DEFAULT_Y_AXIS_WIDTH, Theme, list_theme_name};
use super::util::*;
use super::x_axis::ContinuousX;

/// The options shared by every chart type: canvas size and position, the data
/// series, font/background, the title, sub-title and legend blocks, the x/y
/// axis and grid configuration, and the series styling defaults. Charts expose
/// these fields directly through `Deref`, e.g. `chart.title.text = ...`.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct ChartBase {
    /// Canvas width.
    pub width: f32,
    /// Canvas height.
    pub height: f32,
    /// Canvas x offset (used when composed inside a `MultiChart`).
    pub x: f32,
    /// Canvas y offset (used when composed inside a `MultiChart`).
    pub y: f32,
    /// Margin around the whole chart.
    pub margin: Box,
    /// Background color of the chart.
    pub background_color: Color,
    /// Whether the current theme is a light theme.
    pub is_light: bool,
    /// Font family used for every text; must be registered with `add_fonts`
    /// (or be the embedded default) to be measured correctly. An unknown
    /// family is still written to the SVG for the viewer to resolve, but the
    /// layout measures text with the default font.
    pub font_family: String,
    /// Emit compact SVG: no whitespace, relative path data, merged grid
    /// lines, shared attributes hoisted, defaults dropped. Renders the same
    /// and is typically 20–30% smaller; see [`compact_svg`](crate::compact_svg).
    pub compact: bool,
    /// Convert every `<text>` element into self-contained glyph outline
    /// `<path>` elements (wrapped in `<g aria-label="...">`) using loaded fonts.
    pub text_as_paths: bool,
    /// Optional dark-mode theme for adaptive SVGs emitted with
    /// `@media (prefers-color-scheme: dark)` CSS overrides.
    pub dark_theme: Option<Arc<Theme>>,
    pub(crate) applied_theme: Option<Arc<Theme>>,
    /// Text shown in the middle of the plot when there is no data to draw
    /// (every series is empty); nothing is shown when unset.
    pub empty_text: Option<String>,
    /// Shows the series of a stack as their shares of it: every stack adds
    /// up to 100% (bar, horizontal bar, line and polar bar charts).
    pub stack_percent: bool,
    /// Hides the y axis entirely (charts without a y axis ignore this).
    pub y_axis_hidden: bool,
    /// SVG animation (duration/easing/stagger delay) across chart types
    /// and diagram languages.
    pub animation: Option<AnimationConfig>,
    pub(crate) explicit_animation: bool,

    /// Optional hand-drawn / Excalidraw-style sketch rendering configuration.
    pub sketch: Option<SketchConfig>,
    pub(crate) explicit_sketch: bool,

    /// The data series of the chart.
    pub series_list: Vec<Series>,

    /// The title.
    pub title: TitleConfig,
    /// The sub-title, below the title.
    pub sub_title: TitleConfig,
    /// The legend.
    pub legend: LegendConfig,
    /// The x axis. The y axes are the `y_axis_configs` of a chart.
    pub x_axis: XAxisConfig,
    /// The grid lines.
    pub grid: GridConfig,
    /// How the series are drawn.
    pub series: SeriesConfig,
    /// The hover tooltips.
    pub tooltip: TooltipConfig,
    /// Texts written over the chart: a copyright line, a watermark. One
    /// that is to have room of its own asks for it with `reserve`.
    pub texts: Vec<TextConfig>,
}

/// Gets y axis config by index.
/// Resolves a mark line / area edge to a value of the series: fixed values
/// as given, statistics from `values` (`None` when there are no points).
pub(crate) fn mark_statistics(values: &[f32]) -> impl Fn(&MarkLineCategory) -> Option<f32> + '_ {
    let (mut sum, mut min, mut max) = (0.0_f32, f32::MAX, f32::MIN);
    for &v in values.iter() {
        sum += v;
        max = max.max(v);
        min = min.min(v);
    }
    move |category| match category {
        MarkLineCategory::Value(v) => Some(*v),
        _ if values.is_empty() => None,
        MarkLineCategory::Average => Some(sum / values.len() as f32),
        MarkLineCategory::Max => Some(max),
        MarkLineCategory::Min => Some(min),
    }
}

/// Rejects a theme name that is not registered: a typo would otherwise
/// silently render with the light theme.
pub(crate) fn check_theme_name(theme: &str) -> canvas::Result<()> {
    if theme.is_empty() || list_theme_name().iter().any(|t| t == theme) {
        return Ok(());
    }
    Err(canvas::Error::Params {
        message: format!(
            "unknown theme `{theme}`; registered themes: {}",
            list_theme_name().join(", ")
        ),
    })
}

/// Builds the axis parameters from an axis config, so every chart applies
/// `min` / `max`, the split count, the scale, the label precision and
/// thousands formatting the same way.
pub(crate) fn axis_value_params(
    config: &YAxisConfig,
    data_list: Vec<f32>,
    reverse: bool,
) -> AxisValueParams {
    let thousands_format = config
        .formatter
        .as_deref()
        .is_some_and(|f| f.contains(THOUSANDS_FORMAT_LABEL));
    AxisValueParams {
        data_list,
        split_number: config.split_number,
        reverse: Some(reverse),
        min: config.min,
        max: config.max,
        thousands_format,
        precision: config.precision,
        scale: config.scale.clone(),
        inverse: config.inverse,
    }
}

pub(crate) fn get_y_axis_config(y_axis_configs: &[YAxisConfig], index: usize) -> YAxisConfig {
    let size = y_axis_configs.len();
    if size == 0 {
        YAxisConfig::default()
    } else if index < size {
        y_axis_configs[index].clone()
    } else {
        y_axis_configs[0].clone()
    }
}

/// Number of intervals between the labels of a value axis, for its ticks and
/// the grid. A log axis has one label per (stepped) power of its base, however
/// many `split_number` asks for, so its ticks follow the labels.
pub(crate) fn y_axis_split_number(config: &YAxisConfig, data: &[String]) -> usize {
    if matches!(config.scale, AxisScale::Log(_)) && data.len() > 1 {
        data.len() - 1
    } else {
        config.split_number
    }
}

/// The frame of a cartesian chart after the header, axes and grid have been
/// drawn: what the series renderers need to place their marks.
pub(crate) struct CartesianLayout {
    /// The canvas below the header; series canvases are children of it.
    pub canvas: Canvas,
    /// Value range of the left y axis.
    pub left: AxisValues,
    /// Value range of the right y axis (default when no series uses it).
    pub right: AxisValues,
    /// Width taken by the left y axis (0 when hidden or absent).
    pub left_width: f32,
    /// Width taken by the right y axis (0 when hidden or absent).
    pub right_width: f32,
    /// Height of the plot area (the y axis).
    pub axis_height: f32,
    /// Width of the plot area between the y axes.
    pub axis_width: f32,
    /// Height available to the series: the canvas minus the x axis.
    pub max_height: f32,
    /// The scale of a continuous x axis; `None` on a category axis.
    pub x: Option<ContinuousX>,
    /// Number of slots along the x axis (categories, or x values).
    pub x_count: usize,
}

/// How a chart's series sit on the x axis.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum XAxisMode {
    /// Always evenly spaced categories.
    Category,
    /// Points: a continuous axis (when x values are given) spans exactly
    /// the values.
    Points,
    /// Bars: a continuous axis leaves half a band at both ends.
    Bands,
    /// A continuous number axis over exactly `min..max` with ticks every
    /// `tick` from `min` (a histogram's bin edges), whatever x values the
    /// chart carries.
    Range {
        /// Value at the left edge of the plot.
        min: f64,
        /// Value at the right edge of the plot.
        max: f64,
        /// Distance between two possible ticks.
        tick: f64,
    },
}

/// Space taken along the edges of a chart by its axis titles.
pub(crate) struct AxisTitles {
    /// The canvas before the space was taken; the titles are drawn on it.
    outer: Canvas,
    bottom: f32,
    left: f32,
    right: f32,
}

/// The boxes of the data labels drawn so far, to drop a label that would
/// overlap one of them (`series.label.hide_overlap`). When disabled every
/// label is accepted and nothing is recorded.
pub(crate) struct LabelBoxes {
    enabled: bool,
    boxes: Vec<(f32, f32, f32, f32)>,
}

impl LabelBoxes {
    pub fn new(enabled: bool) -> Self {
        LabelBoxes {
            enabled,
            boxes: vec![],
        }
    }
    /// Returns true if the box does not overlap any already recorded box.
    pub fn fits(&self, left: f32, top: f32, width: f32, height: f32) -> bool {
        if !self.enabled {
            return true;
        }
        let (right, bottom) = (left + width, top + height);
        // Labels that merely touch read as one number; keep a small gap.
        const GAP: f32 = 2.0;
        !self
            .boxes
            .iter()
            .any(|&(l, t, r, b)| left - GAP < r && l < right + GAP && top < b && t < bottom)
    }
    /// Records the box and returns true, unless it overlaps a recorded one.
    pub fn try_place(&mut self, left: f32, top: f32, width: f32, height: f32) -> bool {
        if !self.fits(left, top, width, height) {
            return false;
        }
        if self.enabled {
            self.boxes.push((left, top, left + width, top + height));
        }
        true
    }
}

/// Alpha of the band around a line (`Series::band`): light enough for the
/// line, the grid and other bands to show through.
const BAND_ALPHA: u8 = 60;

/// Hover target of a band point that has no line point of its own.
struct BandTip {
    series: usize,
    slot: usize,
    x: f32,
    top: f32,
    bottom: f32,
    lower: f32,
    upper: f32,
}

/// The texts over a chart as its canvas writes them: in the font family of
/// the chart, and where they do not say otherwise 12 pixels high and in
/// `color` (that of the sub-title, or black where a chart has none).
pub(crate) fn overlay_texts(
    texts: &[TextConfig],
    font_family: &str,
    color: Color,
) -> Vec<canvas::OverlayText> {
    texts
        .iter()
        .filter(|text| !text.text.is_empty())
        .map(|text| {
            let mut config = text.clone();
            config.font.size = overlay_font_size(text);
            if config.font.color.is_zero() {
                config.font.color = if color.is_zero() {
                    Color::black()
                } else {
                    color
                };
            }
            canvas::OverlayText {
                config,
                font_family: font_family.to_string(),
            }
        })
        .collect()
}

thread_local! {
    /// Where the plot of a chart is, while a multi chart finds that out to
    /// line its children up: `None` when nobody asks, `Some(None)` before a
    /// chart with a plot that lines up has been laid out.
    static PLOT_EDGES: Cell<Option<Option<(f32, f32)>>> = const { Cell::new(None) };
}

/// Runs `draw`, and gives back what it gives with where the plot of the
/// chart it lays out is, as the plot is without `grid.left` and
/// `grid.right`: how far its left edge is from that of the chart, and its
/// right edge from that of the chart. `None` for a chart whose plot does not
/// line up.
pub(crate) fn with_plot_edges<T>(draw: impl FnOnce() -> T) -> (T, Option<(f32, f32)>) {
    PLOT_EDGES.with(|edges| edges.set(Some(None)));
    let drawn = draw();
    let edges = PLOT_EDGES.with(|edges| edges.replace(None)).flatten();
    (drawn, edges)
}

/// How far the tip of the marker of a point is above the point.
const MARK_POINT_GAP: f32 = 7.5;

/// The font size a text over a chart is written in: 12 where it has none.
fn overlay_font_size(text: &TextConfig) -> f32 {
    if text.font.size.is_nan() || text.font.size <= 0.0 {
        12.0
    } else {
        text.font.size
    }
}

/// The room the texts that `reserve` it take at the edges of a chart, which
/// is drawn in what they leave. A text placed from the top or the bottom
/// takes a band across there, as far in as it reaches; one placed from the
/// left or the right only, a band down that side. Turned, it reaches as far
/// as its turned box does. Two at an edge take the room of the one that
/// reaches further, and a text in the middle takes none.
pub(crate) fn reserved_margin(texts: &[TextConfig], font_family: &str) -> Box {
    let mut reserved = Box::default();
    for text in texts.iter().filter(|text| text.reserve) {
        let size = overlay_font_size(text);
        // Neither of these is written.
        if text.text.is_empty() || !size.is_finite() {
            continue;
        }
        let width = measure_text_width_family(font_family, size, &text.text)
            .map(|b| b.width())
            .unwrap_or_default();
        // The box of the text about the point it is placed by: as high as
        // its font size, and from that point, up to it or about it.
        let (start, end) = match (text.left, text.right) {
            (Some(_), _) => (0.0, width),
            (None, Some(_)) => (-width, 0.0),
            (None, None) => (-width / 2.0, width / 2.0),
        };
        let half = size / 2.0;
        let (sin, cos) = if text.rotate.is_finite() {
            text.rotate.to_radians().sin_cos()
        } else {
            (0.0, 1.0)
        };
        let corners = [(start, -half), (end, -half), (start, half), (end, half)];
        let xs = corners.map(|(x, y)| x * cos - y * sin);
        let ys = corners.map(|(x, y)| x * sin + y * cos);
        let least = |values: [f32; 4]| values.into_iter().fold(f32::MAX, f32::min);
        let most = |values: [f32; 4]| values.into_iter().fold(f32::MIN, f32::max);
        let (edge, room) = match (text.top, text.bottom, text.left, text.right) {
            (Some(top), ..) => (&mut reserved.top, top + half + most(ys)),
            (None, Some(bottom), ..) => (&mut reserved.bottom, bottom + half - least(ys)),
            (None, None, Some(left), _) => (&mut reserved.left, left + most(xs)),
            (None, None, None, Some(right)) => (&mut reserved.right, right - least(xs)),
            (None, None, None, None) => continue,
        };
        if room.is_finite() && room > *edge {
            *edge = room;
        }
    }
    reserved
}

/// Draws an error bar on `c`: a line at `x` between the two ends, with a
/// cap `cap` wide to both sides at each of them. `stroke` is its color and
/// its width.
pub(crate) fn render_error_bar(
    c: &mut Canvas,
    x: f32,
    ends: (f32, f32),
    cap: f32,
    stroke: (Color, f32),
) {
    let mut line = |from: (f32, f32), to: (f32, f32)| {
        c.line(Line {
            color: Some(stroke.0),
            stroke_width: stroke.1,
            left: from.0,
            top: from.1,
            right: to.0,
            bottom: to.1,
            ..Default::default()
        });
    };
    line((x, ends.0), (x, ends.1));
    line((x - cap, ends.0), (x + cap, ends.0));
    line((x - cap, ends.1), (x + cap, ends.1));
}

/// Gap between an axis title and the axis labels.
const AXIS_TITLE_GAP: f32 = 6.0;

/// Longest stack whose shares are worked out for `stack_percent`: a series
/// placed further along than this (by a huge `start_index`) is off any
/// chart anyway.
const MAX_STACK_LENGTH: usize = 1_000_000;

impl CartesianLayout {
    /// Canvas of the plot area between the y axes.
    pub fn plot(&self) -> Canvas {
        self.canvas.child(Box {
            left: self.left_width,
            right: self.right_width,
            ..Default::default()
        })
    }
    /// The value ranges indexed by `Series::y_axis_index`.
    pub fn y_axis_values(&self) -> [&AxisValues; 2] {
        [&self.left, &self.right]
    }
}

impl ChartBase {
    /// Fills the default options of current theme.
    ///
    /// `y_axis_configs` stays a per-chart field (see the module doc), so it is
    /// threaded in by reference; callers pass disjoint fields of the same
    /// chart, e.g. `c.base.fill_theme(theme, &mut c.y_axis_configs)`.
    pub(crate) fn fill_theme(&mut self, t: Arc<Theme>, y_axis_configs: &mut Vec<YAxisConfig>) {
        self.applied_theme = Some(Arc::clone(&t));
        self.font_family = t.font_family.clone();
        self.margin = t.margin;
        self.width = t.width;
        self.height = t.height;
        self.background_color = t.background_color;
        self.is_light = t.is_light;

        self.title = t.title.clone();
        self.sub_title = t.sub_title.clone();
        self.legend = t.legend.clone();
        // The labels of the x axis are those the chart was created with.
        let x_axis_data = std::mem::take(&mut self.x_axis.data);
        self.x_axis = XAxisConfig {
            data: x_axis_data,
            ..t.x_axis.clone()
        };
        *y_axis_configs = vec![t.y_axis.clone()];
        self.grid = t.grid.clone();
        self.series = t.series.clone();
        self.texts = t.texts.clone();
        if self.series.symbol.is_none() {
            self.series.symbol = Some(Symbol::Circle(
                self.series.stroke_width,
                Some(self.background_color),
            ));
        }
    }
    /// Returns the chart's light theme (its `applied_theme`, or the current
    /// default theme).
    pub(crate) fn resolved_light_theme(&self) -> Arc<Theme> {
        self.applied_theme
            .clone()
            .unwrap_or_else(|| super::theme::get_theme(&super::theme::get_default_theme_name()))
    }
    /// Applies color/polarity differences between `light` and `dark` to fields
    /// that have not been customized away from `light` defaults.
    pub(crate) fn apply_dark_theme_delta(
        &mut self,
        y_axis_configs: &mut [YAxisConfig],
        light: &Theme,
        dark: &Arc<Theme>,
    ) {
        self.applied_theme = Some(Arc::clone(dark));
        self.is_light = dark.is_light;
        if self.background_color == light.background_color {
            self.background_color = dark.background_color;
        }
        if self.title.font.color == light.title.font.color {
            self.title.font.color = dark.title.font.color;
        }
        if self.sub_title.font.color == light.sub_title.font.color {
            self.sub_title.font.color = dark.sub_title.font.color;
        }
        if self.legend.font.color == light.legend.font.color {
            self.legend.font.color = dark.legend.font.color;
        }
        if self.x_axis.font.color == light.x_axis.font.color {
            self.x_axis.font.color = dark.x_axis.font.color;
        }
        if self.x_axis.stroke_color == light.x_axis.stroke_color {
            self.x_axis.stroke_color = dark.x_axis.stroke_color;
        }
        for ax in y_axis_configs.iter_mut() {
            if ax.font.color == light.y_axis.font.color {
                ax.font.color = dark.y_axis.font.color;
            }
            if ax.stroke_color == light.y_axis.stroke_color {
                ax.stroke_color = dark.y_axis.stroke_color;
            }
        }
        if self.grid.stroke_color == light.grid.stroke_color {
            self.grid.stroke_color = dark.grid.stroke_color;
        }
        if self.series.colors == light.series.colors {
            self.series.colors = dark.series.colors.clone();
        }
        if self.series.label.font.color == light.series.label.font.color {
            self.series.label.font.color = dark.series.label.font.color;
        }
        let light_sym_fill = match &light.series.symbol {
            Some(
                Symbol::Circle(_, f)
                | Symbol::Rect(_, f)
                | Symbol::Triangle(_, f)
                | Symbol::Diamond(_, f),
            ) => *f,
            None => Some(light.background_color),
            Some(Symbol::None) => None,
        };
        let dark_sym_fill = match &dark.series.symbol {
            Some(
                Symbol::Circle(_, f)
                | Symbol::Rect(_, f)
                | Symbol::Triangle(_, f)
                | Symbol::Diamond(_, f),
            ) => *f,
            None => Some(dark.background_color),
            Some(Symbol::None) => None,
        };
        if let Some(
            Symbol::Circle(_, fill)
            | Symbol::Rect(_, fill)
            | Symbol::Triangle(_, fill)
            | Symbol::Diamond(_, fill),
        ) = self.series.symbol.as_mut()
            && *fill == light_sym_fill
        {
            *fill = dark_sym_fill;
        }
        if self.texts.len() == light.texts.len() {
            for (dst, (lt, dt)) in self
                .texts
                .iter_mut()
                .zip(light.texts.iter().zip(dark.texts.iter()))
            {
                if dst.font.color == lt.font.color {
                    dst.font.color = dt.font.color;
                }
            }
        }
    }
    /// The alpha of the fill of an area: that of `series.fill_opacity`, or
    /// the one the chart fills with when there is none.
    pub(crate) fn fill_alpha(&self, default: u8) -> u8 {
        self.series.fill_opacity.map_or(default, opacity_alpha)
    }
    /// The room on `c` to the left of the plot and to the right of it, made
    /// more where `grid.left` or `grid.right` want the plot further in.
    /// `left` and `right` are what the axes take: from the left edge of `c`
    /// to the plot, and from the plot to the right edge of `c`.
    pub(crate) fn fit_plot(&self, c: &Canvas, left: f32, right: f32) -> (f32, f32) {
        let edges = (
            c.margin.left + left,
            self.width - (c.margin.left + c.width() - right),
        );
        PLOT_EDGES.with(|found| {
            if found.get().is_some() {
                found.set(Some(Some(edges)));
            }
        });
        let more = |wanted: Option<f32>, edge: f32| {
            wanted
                .filter(|wanted| wanted.is_finite())
                .map_or(0.0, |wanted| (wanted - edge).max(0.0))
        };
        (
            left + more(self.grid.left, edges.0),
            right + more(self.grid.right, edges.1),
        )
    }
    /// The radius of the marker of a point with `text` in it: as large as
    /// the text needs, its corners 3 pixels inside of the rim, and 15 at
    /// the least.
    pub(crate) fn mark_point_radius(&self, text: &str) -> f32 {
        let font_size = self.series.label.font.size;
        let width = measure_text_width_family(&self.font_family, font_size, text)
            .map(|b| b.width())
            .unwrap_or_default();
        ((width / 2.0).hypot(font_size * 0.36) + 3.0).max(15.0)
    }
    /// How much lower a plot `height` high has to start for the markers of
    /// `lines` to be on it: a marker reaches `MARK_POINT_GAP` and two and a
    /// half of its radius above its point. `axes` are the left axis and the
    /// right one, where there is one.
    pub(crate) fn mark_point_room(
        &self,
        lines: &[&Series],
        axes: (&AxisValues, Option<&AxisValues>),
        height: f32,
    ) -> f32 {
        let mut room = 0.0_f32;
        for series in lines.iter().filter(|s| !s.mark_points.is_empty()) {
            let values = match axes.1 {
                Some(right) if series.y_axis_index != 0 => right,
                _ => axes.0,
            };
            // The points that are marked: the first of the smallest and of
            // the largest values, and those with the indexes asked for.
            let present = || {
                series
                    .iter_values()
                    .enumerate()
                    .filter(|(_, value)| *value != NIL_VALUE)
            };
            let largest = present().fold(
                None,
                |found: Option<(usize, f32)>, (i, value)| match found {
                    Some((_, most)) if most >= value => found,
                    _ => Some((i, value)),
                },
            );
            let smallest =
                present().fold(
                    None,
                    |found: Option<(usize, f32)>, (i, value)| match found {
                        Some((_, least)) if least <= value => found,
                        _ => Some((i, value)),
                    },
                );
            for mark_point in series.mark_points.iter() {
                let point = match mark_point.category {
                    MarkPointCategory::Max => largest,
                    MarkPointCategory::Min => smallest,
                    MarkPointCategory::Index(index) => present().find(|(i, _)| *i == index),
                };
                let Some((i, value)) = point else {
                    continue;
                };
                let text =
                    self.format_series_label(series, i.saturating_add(series.start_index), value);
                let reach = self.mark_point_radius(&text) * 2.5 + MARK_POINT_GAP;
                // How far down the plot the point is, as a share of it. A
                // stacked one is on top of the series below it, wherever
                // that is: at the very top, for all that is known here.
                let down = if series.stack.is_some() || height <= 0.0 {
                    0.0
                } else {
                    (values.get_offset_height(value, height) / height).clamp(0.0, 1.0)
                };
                if down < 1.0 {
                    room = room.max((reach - down * height) / (1.0 - down));
                }
            }
        }
        // Not more than half of the plot, however small that is.
        room.clamp(0.0, (height / 2.0).max(0.0))
    }
    /// The size the tooltips are written in: their own, or that of the
    /// labels they stand in for.
    pub(crate) fn tooltip_font_size(&self, label: f32) -> f32 {
        if self.tooltip.font.size > 0.0 {
            self.tooltip.font.size
        } else {
            label
        }
    }
    /// The color the tooltips are written in: their own, or that of the
    /// labels they stand in for.
    pub(crate) fn tooltip_font_color(&self, label: Color) -> Color {
        if self.tooltip.font.color.is_zero() {
            label
        } else {
            self.tooltip.font.color
        }
    }
    /// Fills the options from json config; `y_axis_configs` is threaded in the
    /// same way as for [`ChartBase::fill_theme`].
    pub(crate) fn fill_option(
        &mut self,
        data: &str,
        y_axis_configs: &mut Vec<YAxisConfig>,
        chart_fields: &[schema::Field],
    ) -> canvas::Result<serde_json::Value> {
        let data: serde_json::Value = serde_json::from_str(data)?;
        // Reject typos, wrong types and out-of-range values up front; the
        // getters below can then stay lenient.
        schema::validate(&data, &[schema::BASE_FIELDS, chart_fields])?;
        let series_list = get_series_list_from_value(&data).unwrap_or_default();
        let theme = super::theme::resolve_option_theme(&data)?;
        self.fill_theme(theme.clone(), y_axis_configs);
        self.series_list = series_list;

        if let Some(width) = get_f32_from_value(&data, "width") {
            self.width = width;
        }
        if let Some(height) = get_f32_from_value(&data, "height") {
            self.height = height;
        }
        if let Some(x) = get_f32_from_value(&data, "x") {
            self.x = x;
        }
        if let Some(y) = get_f32_from_value(&data, "y") {
            self.y = y;
        }
        if let Some(margin) = get_margin_from_value(&data, "margin") {
            self.margin = margin;
        }
        if let Some(font_family) = get_string_from_value(&data, "font_family") {
            self.font_family = font_family;
        }
        if let Some(background_color) = get_color_from_value(&data, "background_color") {
            // The default marker is filled with the background; keep it so.
            if let Some(Symbol::Circle(_, Some(fill))) = self.series.symbol.as_mut()
                && *fill == self.background_color
            {
                *fill = background_color;
            }
            self.background_color = background_color;
        }
        if let Some(title_text) = get_string_from_value(&data, "title_text") {
            self.title.text = title_text;
        }
        if let Some(title_font_size) = get_f32_from_value(&data, "title_font_size") {
            self.title.font.size = title_font_size;
        }
        if let Some(title_font_color) = get_color_from_value(&data, "title_font_color") {
            self.title.font.color = title_font_color;
        }
        if let Some(title_font_weight) = get_string_from_value(&data, "title_font_weight") {
            self.title.font.weight = Some(title_font_weight);
        }
        if let Some(title_margin) = get_margin_from_value(&data, "title_margin") {
            self.title.margin = Some(title_margin);
        }
        if let Some(title_align) = get_align_from_value(&data, "title_align") {
            self.title.align = title_align;
        }
        if let Some(title_height) = get_f32_from_value(&data, "title_height") {
            self.title.height = title_height;
        }

        if let Some(sub_title_text) = get_string_from_value(&data, "sub_title_text") {
            self.sub_title.text = sub_title_text;
        }
        if let Some(sub_title_font_size) = get_f32_from_value(&data, "sub_title_font_size") {
            self.sub_title.font.size = sub_title_font_size;
        }
        if let Some(sub_title_font_color) = get_color_from_value(&data, "sub_title_font_color") {
            self.sub_title.font.color = sub_title_font_color;
        }
        if let Some(sub_title_font_weight) = get_string_from_value(&data, "sub_title_font_weight") {
            self.sub_title.font.weight = Some(sub_title_font_weight);
        }
        if let Some(sub_title_margin) = get_margin_from_value(&data, "sub_title_margin") {
            self.sub_title.margin = Some(sub_title_margin);
        }
        if let Some(sub_title_align) = get_align_from_value(&data, "sub_title_align") {
            self.sub_title.align = sub_title_align;
        }
        if let Some(sub_title_height) = get_f32_from_value(&data, "sub_title_height") {
            self.sub_title.height = sub_title_height;
        }

        apply_legend_json(&data, &mut self.legend);
        if let Some(empty_text) = get_string_from_value(&data, "empty_text") {
            self.empty_text = Some(empty_text);
        }
        if let Some(compact) = get_bool_from_value(&data, "compact") {
            self.compact = compact;
        }
        if let Some(text_as_paths) = get_bool_from_value(&data, "text_as_paths") {
            self.text_as_paths = text_as_paths;
        }
        self.dark_theme = super::theme::resolve_option_dark_theme(&data, &theme)?;

        if let Some(x_axis_data) = get_string_slice_from_value(&data, "x_axis_data") {
            self.x_axis.data = x_axis_data;
        }
        // Date strings make the axis a time axis unless it says otherwise.
        let mut has_time_strings = apply_x_axis_theme_json(&data, &mut self.x_axis);
        if let Some((values, has_time)) = get_x_values_from_value(&data, "x_axis_values") {
            self.x_axis.values = values;
            has_time_strings |= has_time;
        }
        if let Some(list) = data.get("series_list").and_then(|v| v.as_array()) {
            has_time_strings |= list.iter().any(|item| {
                get_x_values_from_value(item, "x_values").is_some_and(|(_, has_time)| has_time)
            });
        }
        if has_time_strings && self.x_axis.kind == AxisType::Category {
            self.x_axis.kind = AxisType::Time;
        }
        if let Some(y_axis_hidden) = get_bool_from_value(&data, "y_axis_hidden") {
            self.y_axis_hidden = y_axis_hidden;
        }

        if let Some(value) = get_y_axis_configs_from_value(theme.clone(), &data, "y_axis_configs") {
            *y_axis_configs = value;
        }

        apply_grid_json(&data, &mut self.grid);
        apply_series_json(&data, &mut self.series);
        if let Some(stack_percent) = get_bool_from_value(&data, "stack_percent") {
            self.stack_percent = stack_percent;
        }

        if let Some(anim) = get_animation_from_value(&data, "animation") {
            self.animation = anim;
            self.explicit_animation = true;
        }
        if let Some(sketch) = get_sketch_from_value(&data, "sketch") {
            self.sketch = sketch;
            self.explicit_sketch = true;
        }
        if let Some(v) = get_bool_from_value(&data, "tooltip_show") {
            self.tooltip.show = v;
        }
        // The texts of the options stand in for those of the theme.
        if let Some(texts) = get_texts_from_value(&data, "texts") {
            self.texts = texts;
        }
        if let Some(size) = get_f32_from_value(&data, "tooltip_font_size") {
            self.tooltip.font.size = size;
        }
        if let Some(color) = get_color_from_value(&data, "tooltip_font_color") {
            self.tooltip.font.color = color;
        }
        if let Some(weight) = get_string_from_value(&data, "tooltip_font_weight") {
            self.tooltip.font.weight = Some(weight);
        }

        Ok(data)
    }

    /// Parses `"tooltip_show"` and `"animation"` for diagram charts (`MermaidChart`,
    /// `DotChart`, `DbmlChart`, `WaveDromChart`, `SvgbobChart`, `PlantUmlChart`,
    /// `C4Chart`, `D2Chart`) whose `from_json` does not invoke `fill_option`.
    #[cfg_attr(
        not(any(
            feature = "mermaid",
            feature = "dot",
            feature = "dbml",
            feature = "wavedrom",
            feature = "svgbob",
            feature = "plantuml",
            feature = "c4",
            feature = "d2"
        )),
        allow(dead_code)
    )]
    pub(crate) fn apply_diagram_interaction_json(&mut self, value: &serde_json::Value) {
        if let Some(v) = get_bool_from_value(value, "tooltip_show") {
            self.tooltip.show = v;
        }
        if let Some(anim) = get_animation_from_value(value, "animation") {
            self.animation = anim;
            self.explicit_animation = true;
        }
    }
    /// Gets y axis values by index.
    pub(crate) fn get_y_axis_values(
        &self,
        y_axis_configs: &[YAxisConfig],
        y_axis_index: usize,
    ) -> (AxisValues, f32) {
        let y_axis_config = get_y_axis_config(y_axis_configs, y_axis_index);
        let mut data_list = vec![];
        // Non-stacked series: include individual values directly.
        for series in self.series_list.iter() {
            if series.y_axis_index == y_axis_index && series.stack.is_none() {
                data_list.extend(series.iter_values());
            }
        }
        // The bounds of a band, and of error bars, have to fit on the axis
        // as well as the values.
        for series in self.series_list.iter() {
            if series.y_axis_index != y_axis_index {
                continue;
            }
            for bounds in [&series.band, &series.error_bar].into_iter().flatten() {
                data_list.extend(bounds.values());
            }
        }
        // Stacked series: the effective max at each x-position is the sum of all
        // series in the same stack group, so collect per-x sums per stack key.
        let mut stack_keys: Vec<String> = vec![];
        for series in self.series_list.iter() {
            if series.y_axis_index == y_axis_index
                && let Some(ref s) = series.stack
                && !stack_keys.contains(s)
            {
                stack_keys.push(s.clone());
            }
        }
        for stack_key in &stack_keys {
            // Keyed by x position rather than a dense Vec: a huge `start_index`
            // from JSON must not allocate a vector that long. Positive and
            // negative values stack separately (each side grows away from 0),
            // so the axis has to cover both partial sums.
            let mut sums: BTreeMap<usize, (f64, f64)> = BTreeMap::new();
            for series in self.series_list.iter() {
                if series.y_axis_index == y_axis_index
                    && series.stack.as_deref() == Some(stack_key.as_str())
                {
                    for (i, v) in series.iter_values().enumerate() {
                        if v == NIL_VALUE {
                            continue;
                        }
                        let actual_i = i.saturating_add(series.start_index);
                        let entry = sums.entry(actual_i).or_insert((0.0, 0.0));
                        if v >= 0.0 {
                            entry.0 += f64::from(v);
                        } else {
                            entry.1 += f64::from(v);
                        }
                    }
                }
            }
            for (pos, neg) in sums.into_values() {
                data_list.push(pos.min(f64::from(f32::MAX)) as f32);
                if neg < 0.0 {
                    data_list.push(neg.max(f64::from(f32::MIN)) as f32);
                }
            }
        }
        if data_list.is_empty() {
            return (AxisValues::default(), 0.0);
        }
        let y_axis_values = get_axis_values(axis_value_params(&y_axis_config, data_list, true));
        let y_axis_width = self.y_axis_width_for(&y_axis_config, &y_axis_values);
        (y_axis_values, y_axis_width)
    }
    /// The width a y axis needs for its labels: the configured `width`,
    /// or the longest (formatted) label plus a small gap.
    pub(crate) fn y_axis_width_for(&self, config: &YAxisConfig, values: &AxisValues) -> f32 {
        if let Some(value) = config.width {
            return value;
        }
        let y_axis_formatter = &config.formatter.clone().unwrap_or_default();
        let mut longest_item: &str = "";
        for item in &values.data {
            if item.chars().count() > longest_item.chars().count() {
                longest_item = item
            }
        }
        let value = format_string(longest_item, y_axis_formatter);
        if let Ok(b) = measure_text_width_family(&self.font_family, config.font.size, &value) {
            b.width() + 5.0
        } else {
            DEFAULT_Y_AXIS_WIDTH
        }
    }
    /// Renders background for canvas.
    pub(crate) fn render_background(&self, c: Canvas) {
        if self.background_color.is_transparent() && !super::adaptive::in_dual_pass_mode() {
            return;
        }
        let mut c1 = c;
        c1.rect(Rect {
            fill: Some(self.background_color.into()),
            left: 0.0,
            top: 0.0,
            width: self.width,
            height: self.height,
            ..Default::default()
        });
    }
    /// Renders background, title and legend, returning the top offset
    /// for the plotting area: the greater of the title and legend heights
    /// where they share a row, their sum where the legend is below the title.
    pub(crate) fn render_header(&self, c: &mut Canvas) -> f32 {
        self.render_background(c.child(Box::default()));
        let title_height = self.render_title_in_margin(c);

        match self.legend.position {
            Some(Position::Bottom) => {
                // Reserve the legend rows at the bottom; the plot sits above.
                let legend_height = self.legend_height(c.width());
                if legend_height > 0.0 {
                    self.render_legend(c.child(Box {
                        top: c.height() - legend_height,
                        ..Default::default()
                    }));
                    c.margin.bottom += legend_height;
                }
                title_height
            }
            Some(Position::Left) | Some(Position::Right) => {
                let right = self.legend.position == Some(Position::Right);
                let width = self.render_legend_vertical(
                    c.child(Box {
                        top: title_height,
                        ..Default::default()
                    }),
                    right,
                );
                if right {
                    c.margin.right += width;
                } else {
                    c.margin.left += width;
                }
                title_height
            }
            _ => {
                // Beside the title where there is room for both on a row;
                // below it where they would be written over each other.
                if self.legend_meets_title(c.width(), title_height) {
                    let legend_height = self.render_legend(c.child(Box {
                        top: title_height,
                        ..Default::default()
                    }));
                    return title_height + legend_height;
                }
                let legend_height = self.render_legend(c.child(Box::default()));
                // get the max height of title and legend
                legend_height.max(title_height)
            }
        }
    }
    /// Height the horizontal legend takes in a canvas `width` wide, without
    /// drawing it.
    fn legend_height(&self, width: f32) -> f32 {
        let entries = self.legend_entries();
        let legends: Vec<&str> = entries.iter().map(|(name, _)| *name).collect();
        if legends.is_empty() {
            return 0.0;
        }
        let legend_margin = self.legend.margin.unwrap_or_default();
        let rows = wrap_legends_to_rows(
            &self.font_family,
            self.legend.font.size,
            &legends,
            width - legend_margin.left - legend_margin.right,
        );
        (self.legend.font.size + LEGEND_MARGIN) * rows.len() as f32
            + legend_margin.top
            + legend_margin.bottom
    }
    /// Draws the legend entries stacked vertically along the left (or right)
    /// edge and returns the width they take, margins included.
    fn render_legend_vertical(&self, c: Canvas, right: bool) -> f32 {
        let entries = self.legend_entries();
        let legends: Vec<&str> = entries.iter().map(|(name, _)| *name).collect();
        if legends.is_empty() {
            return 0.0;
        }
        let widths = measure_legend_widths(&self.font_family, self.legend.font.size, &legends);
        let max_width = widths.iter().copied().fold(0.0_f32, f32::max);
        let legend_margin = self.legend.margin.unwrap_or_default();
        let margin_width = legend_margin.left + legend_margin.right;
        let mut legend_canvas = c.child(legend_margin);
        let left = if right {
            legend_canvas.width() - max_width
        } else {
            0.0
        };
        let unit_height = self.legend.font.size + LEGEND_MARGIN;
        let mut top = 0.0;
        for (name, color) in entries.iter() {
            if name.is_empty() {
                continue;
            }
            let color = *color;
            let fill = if self.is_light {
                Some(self.background_color)
            } else {
                Some(color)
            };
            legend_canvas.legend(Legend {
                text: name.to_string(),
                font_size: self.legend.font.size,
                font_family: self.font_family.clone(),
                font_color: Some(self.legend.font.color),
                font_weight: self.legend.font.weight.clone(),
                stroke_color: Some(color),
                fill,
                left,
                top,
                category: self.legend.category.clone(),
            });
            top += unit_height;
        }
        max_width + margin_width + LEGEND_MARGIN
    }
    /// Computes the height consumed by `title` and `sub_title` including margins
    /// for auto-sized charts (`StatChart`, `TimelineChart`).
    pub(crate) fn header_title_height(&self) -> f32 {
        let mut title_height = 0.0;
        if !self.title.text.is_empty() {
            title_height += self.title.height.max(self.title.font.size);
            if let Some(value) = self.title.margin {
                title_height += value.top + value.bottom;
            }
        }
        if !self.sub_title.text.is_empty() {
            if self.title.text.is_empty() {
                title_height += self.title.height.max(self.title.font.size);
            }
            title_height += self.sub_title.height.max(self.sub_title.font.size);
            if let Some(value) = self.sub_title.margin {
                title_height += value.top + value.bottom;
            }
        }
        title_height
    }
    /// Sets the margin of the canvas of a chart — its own, and around that
    /// the room its texts reserve — and renders the title within it. The
    /// height it returns is that of the title in a chart whose texts
    /// reserve nothing: what is below the title is as far below it then.
    pub(crate) fn render_title_in_margin(&self, c: &mut Canvas) -> f32 {
        let reserved = reserved_margin(&self.texts, &self.font_family);
        c.margin = Box {
            left: self.margin.left + reserved.left,
            top: self.margin.top + reserved.top,
            right: self.margin.right + reserved.right,
            bottom: self.margin.bottom + reserved.bottom,
        };
        let title_height = self.render_title(c.child(Box::default()));
        // A title counts its height from the top of the canvas, and the
        // room reserved up there is none of its own.
        if title_height > 0.0 {
            title_height - reserved.top
        } else {
            title_height
        }
    }
    /// Render title widget for canvas.
    pub(crate) fn render_title(&self, c: Canvas) -> f32 {
        let mut title_height = 0.0;

        if !self.title.text.is_empty() {
            let title_margin = self.title.margin.unwrap_or_default();
            let (title_text, x, _) = self.title_text(&self.title, c.width());
            let title_margin_bottom = title_margin.bottom;
            let b = c.child(title_margin).text(Text {
                text: title_text,
                font_family: Some(self.font_family.clone()),
                font_size: Some(self.title.font.size),
                font_weight: self.title.font.weight.clone(),
                font_color: Some(self.title.font.color),
                line_height: Some(self.title.height),
                x: Some(x),
                ..Default::default()
            });
            title_height = b.outer_height() + title_margin_bottom;
        }
        if !self.sub_title.text.is_empty() {
            let mut sub_title_margin = self.sub_title.margin.unwrap_or_default();
            let (sub_title_text, x, _) = self.title_text(&self.sub_title, c.width());
            let sub_title_margin_bottom = sub_title_margin.bottom;
            sub_title_margin.top += self.title.height;
            let b = c.child(sub_title_margin).text(Text {
                text: sub_title_text,
                font_family: Some(self.font_family.clone()),
                font_size: Some(self.sub_title.font.size),
                font_color: Some(self.sub_title.font.color),
                line_height: Some(self.sub_title.height),
                font_weight: self.sub_title.font.weight.clone(),
                x: Some(x),
                ..Default::default()
            });
            title_height = b.outer_height() + sub_title_margin_bottom;
        }
        title_height
    }
    /// Where a title or a sub-title is written on a canvas `width` wide: its
    /// text, cut to fit, the x it starts at and how wide it is.
    fn title_text(&self, title: &TitleConfig, width: f32) -> (String, f32, f32) {
        let margin = title.margin.unwrap_or_default();
        // A title wider than the canvas is cut with an ellipsis rather
        // than pushed to a negative x and clipped.
        let text = text_ellipsis(
            &self.font_family,
            title.font.size,
            &title.text,
            width - margin.left - margin.right,
        );
        let (mut x, mut text_width) = (0.0, 0.0);
        if let Ok(b) = measure_text_width_family(&self.font_family, title.font.size, &text) {
            text_width = b.width();
            x = match title.align {
                Align::Center => (width - b.width()) / 2.0,
                Align::Right => width - b.width(),
                _ => 0.0,
            }
        }
        (text, x, text_width)
    }
    /// Whether a legend across the top of a canvas `width` wide would be
    /// written over the title or the sub-title, which are `title_height`
    /// high together: both across and down they have to meet. A legend
    /// with a top margin has been put where it is wanted, and is left
    /// there.
    fn legend_meets_title(&self, width: f32, title_height: f32) -> bool {
        // Less than this between them is as good as meeting.
        const GAP: f32 = 10.0;
        let entries = self.legend_entries();
        let margin = self.legend.margin.unwrap_or_default();
        if entries.is_empty() || title_height <= 0.0 || margin.top != 0.0 {
            return false;
        }
        let legends: Vec<&str> = entries.iter().map(|(name, _)| *name).collect();
        let legend_width = width - margin.left - margin.right;
        let rows = wrap_legends_to_rows(
            &self.font_family,
            self.legend.font.size,
            &legends,
            legend_width,
        );
        let (mut left, mut right) = (f32::MAX, f32::MIN);
        for (row_width, _) in rows.iter() {
            let row_left = match self.legend.align {
                Align::Right => legend_width - row_width,
                Align::Left => 0.0,
                Align::Center => (legend_width - row_width) / 2.0,
            }
            .max(0.0)
                + margin.left;
            left = left.min(row_left);
            right = right.max(row_left + row_width);
        }
        let (top, bottom) = (
            margin.top,
            margin.top + (self.legend.font.size + LEGEND_MARGIN) * rows.len() as f32,
        );
        // The title on its row, the sub-title on the one below.
        [
            (&self.title, 0.0, self.title.height),
            (&self.sub_title, self.title.height, title_height),
        ]
        .into_iter()
        .filter(|(title, _, _)| !title.text.is_empty())
        .any(|(title, title_top, title_bottom)| {
            let (_, x, text_width) = self.title_text(title, width);
            let title_left = title.margin.unwrap_or_default().left + x;
            left < title_left + text_width + GAP
                && right > title_left - GAP
                && top < title_bottom
                && bottom > title_top
        })
    }
    /// Renders legend widget for canvas.
    pub(crate) fn render_legend(&self, c: Canvas) -> f32 {
        let entries = self.legend_entries();
        self.render_legend_entries(c, &entries)
    }
    /// The legend entries of the series: name and color, in series order.
    fn legend_entries(&self) -> Vec<(&str, Color)> {
        if !self.legend.show.unwrap_or(true) {
            return vec![];
        }
        self.series_list
            .iter()
            .enumerate()
            .map(|(index, series)| {
                let color = get_color(&self.series.colors, series.index.unwrap_or(index));
                (series.name.as_str(), color)
            })
            .collect()
    }
    /// Draws the given legend entries in rows across the top of `c` (the
    /// series legend, or e.g. a graph's categories) and returns the height
    /// they take, margins included.
    pub(crate) fn render_legend_entries(&self, c: Canvas, entries: &[(&str, Color)]) -> f32 {
        if entries.is_empty() {
            return 0.0;
        }
        let legends: Vec<&str> = entries.iter().map(|(name, _)| *name).collect();
        let legend_margin = self.legend.margin.unwrap_or_default();
        let legend_margin_value = legend_margin.top + legend_margin.bottom;
        let mut legend_canvas = c.child(legend_margin);
        let legend_canvas_width = legend_canvas.width();
        let rows = wrap_legends_to_rows(
            &self.font_family,
            self.legend.font.size,
            &legends,
            legend_canvas_width,
        );
        let mut current_legend_index = 0;
        let legend_unit_height = self.legend.font.size + LEGEND_MARGIN;
        let mut legend_top = 0.0;
        let row_count = rows.len();
        for (row_index, (legend_width, legend_texts)) in rows.iter().enumerate() {
            let mut legend_left = match self.legend.align {
                Align::Right => legend_canvas_width - legend_width,
                Align::Left => 0.0,
                Align::Center => (legend_canvas_width - legend_width) / 2.0,
            };
            if legend_left < 0.0 {
                legend_left = 0.0;
            }
            for _text in legend_texts.iter() {
                let index = current_legend_index;
                current_legend_index += 1;
                let Some((name, color)) = entries.get(index) else {
                    continue;
                };
                if name.is_empty() {
                    continue;
                }
                let color = *color;
                let fill = if self.is_light {
                    Some(self.background_color)
                } else {
                    Some(color)
                };
                let b = legend_canvas.legend(Legend {
                    text: name.to_string(),
                    font_size: self.legend.font.size,
                    font_family: self.font_family.clone(),
                    font_color: Some(self.legend.font.color),
                    font_weight: self.legend.font.weight.clone(),
                    stroke_color: Some(color),
                    fill,
                    left: legend_left,
                    top: legend_top,
                    category: self.legend.category.clone(),
                });
                legend_left += b.width() + LEGEND_MARGIN;
            }
            // if not the last row, add the legend unit height
            if row_index < row_count - 1 {
                legend_top += legend_unit_height;
            }
        }
        legend_unit_height + legend_top + legend_margin_value
    }
    /// Draws the header, grid, y axes and x axis of a cartesian chart whose
    /// value ranges come from `series_list`, and returns the plot frame.
    /// `lines` are the series that are drawn as lines, which may have
    /// markers above their points: the plot leaves room for those.
    pub(crate) fn layout_cartesian(
        &self,
        c: Canvas,
        y_axis_configs: &[YAxisConfig],
        x_mode: XAxisMode,
        lines: &[&Series],
    ) -> CartesianLayout {
        let mut c = c;
        let axis_top = self.render_header(&mut c);
        let left = self.get_y_axis_values(y_axis_configs, 0);
        let right = if self.series_list.iter().any(|s| s.y_axis_index != 0) {
            Some(self.get_y_axis_values(y_axis_configs, 1))
        } else {
            None
        };
        self.layout_cartesian_with(c, y_axis_configs, axis_top, left, right, x_mode, lines)
    }
    /// Takes the space the axis titles need off the edges of `c`: the x
    /// title below the x axis, the y titles beside the y axes. Call it once
    /// the header is drawn and before sizing the plot, then draw the titles
    /// with [`Self::render_axis_titles`] when the plot is known.
    pub(crate) fn reserve_axis_titles(
        &self,
        c: &mut Canvas,
        y_axis_configs: &[YAxisConfig],
        x_title: &str,
        right_axis: bool,
    ) -> AxisTitles {
        let outer = c.clone();
        let strip = |title: Option<&str>, font_size: f32| -> f32 {
            match title {
                Some(text) if !text.is_empty() => font_size + AXIS_TITLE_GAP,
                _ => 0.0,
            }
        };
        let bottom = if self.x_axis.hidden {
            0.0
        } else {
            strip(Some(x_title), self.x_axis.font.size)
        };
        let side = |index: usize| -> f32 {
            match y_axis_configs.get(index) {
                Some(config) if !self.y_axis_hidden => {
                    strip(config.title.as_deref(), config.font.size)
                }
                _ => 0.0,
            }
        };
        let left = side(0);
        let right = if right_axis { side(1) } else { 0.0 };
        c.margin.bottom += bottom;
        c.margin.left += left;
        c.margin.right += right;
        AxisTitles {
            outer,
            bottom,
            left,
            right,
        }
    }
    /// Draws the axis titles reserved by [`Self::reserve_axis_titles`],
    /// centred on the plot: `plot_left` / `plot_top` are its offset in the
    /// canvas the space was taken from, `plot_width` / `plot_height` its
    /// size.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render_axis_titles(
        &self,
        titles: &AxisTitles,
        y_axis_configs: &[YAxisConfig],
        x_title: &str,
        plot_left: f32,
        plot_top: f32,
        plot_width: f32,
        plot_height: f32,
    ) {
        let mut outer = titles.outer.clone();
        if titles.bottom > 0.0 {
            outer.text_unmeasured(Text {
                text: x_title.to_string(),
                font_family: Some(self.font_family.clone()),
                font_size: Some(self.x_axis.font.size),
                font_color: Some(self.x_axis.font.color),
                font_weight: self.x_axis.font.weight.clone(),
                x: Some(titles.left + plot_left + plot_width / 2.0),
                // The baseline sits a descender above the bottom edge.
                y: Some(outer.height() - self.x_axis.font.size * 0.25),
                text_anchor: Some("middle".to_string()),
                ..Default::default()
            });
        }
        // The y titles read bottom-to-top on the left and top-to-bottom on
        // the right, centred on the plot's height. A rotated text is placed
        // by its transform alone, in absolute coordinates.
        let center_y = outer.margin.top + plot_top + plot_height / 2.0;
        for (index, strip, angle) in [(0, titles.left, -90), (1, titles.right, 90)] {
            let Some(config) = y_axis_configs.get(index) else {
                continue;
            };
            let Some(title) = config.title.as_deref() else {
                continue;
            };
            if strip <= 0.0 {
                continue;
            }
            let inset = config.font.size * 0.85;
            let x = if index == 0 {
                outer.margin.left + inset
            } else {
                outer.margin.left + outer.width() - inset
            };
            outer.append(Component::Text(Text {
                text: title.to_string(),
                font_family: Some(self.font_family.clone()),
                font_size: Some(config.font.size),
                font_color: Some(config.font.color),
                font_weight: config.font.weight.clone(),
                transform: Some(format!(
                    "translate({},{}) rotate({angle})",
                    format_float(x),
                    format_float(center_y)
                )),
                text_anchor: Some("middle".to_string()),
                ..Default::default()
            }));
        }
    }
    /// [`Self::layout_cartesian`] with precomputed value ranges (and their
    /// axis widths), for charts whose data does not live in `series_list`.
    /// `axis_top` is the height the header took.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn layout_cartesian_with(
        &self,
        c: Canvas,
        y_axis_configs: &[YAxisConfig],
        axis_top: f32,
        left: (AxisValues, f32),
        right: Option<(AxisValues, f32)>,
        x_mode: XAxisMode,
        lines: &[&Series],
    ) -> CartesianLayout {
        let mut c = c;
        let titles =
            self.reserve_axis_titles(&mut c, y_axis_configs, &self.x_axis.title, right.is_some());
        let (left_values, mut left_width) = left;
        let has_right = right.is_some();
        let (right_values, mut right_width) = right.unwrap_or_default();
        // The value ranges are still needed to place the series when the
        // axes are hidden; only their space is dropped.
        if self.y_axis_hidden {
            left_width = 0.0;
            right_width = 0.0;
        }
        // Further in, where the plot is to line up with others.
        let (left_width, right_width) = self.fit_plot(&c, left_width, right_width);
        // A canvas too small for the header and the x axis has no plot
        // area left; clamp instead of emitting negative sizes.
        let axis_width = (c.width() - left_width - right_width).max(0.0);
        let x = match x_mode {
            XAxisMode::Category => None,
            XAxisMode::Points => self.continuous_x(axis_width, false),
            XAxisMode::Bands => self.continuous_x(axis_width, true),
            XAxisMode::Range { min, max, tick } => Some(ContinuousX {
                min,
                max,
                width: axis_width,
                band_width: 0.0,
                time: false,
                tick_step: Some(tick),
            }),
        };
        // The ticks of a continuous axis are chosen to fit, so its labels
        // never need the extra height rotated categories do.
        let x_axis_height = match x {
            Some(_) if self.x_axis.hidden => 0.0,
            Some(_) => self.x_axis.height,
            None => self.x_axis_height_for(c.width() - left_width - right_width),
        };
        let axis_height = (c.height() - x_axis_height - axis_top).max(0.0);
        // A marker is above its point, and above the plot where the point
        // is near the top of it: the plot starts that much lower, below
        // what is written above it.
        let room = self.mark_point_room(
            lines,
            (&left_values, has_right.then_some(&right_values)),
            axis_height,
        );
        let (axis_top, axis_height) = (axis_top + room, axis_height - room);
        self.render_axis_titles(
            &titles,
            y_axis_configs,
            &self.x_axis.title,
            left_width,
            axis_top,
            axis_width,
            axis_height,
        );
        // minus the height of top text area
        if axis_top > 0.0 {
            c = c.child(Box {
                top: axis_top,
                ..Default::default()
            });
        }
        self.render_empty_text(c.child(Box {
            left: left_width,
            right: right_width,
            bottom: x_axis_height,
            ..Default::default()
        }));
        self.render_grid(
            c.child(Box {
                left: left_width,
                ..Default::default()
            }),
            y_axis_configs,
            &left_values.data,
            axis_width,
            axis_height,
        );
        if !self.y_axis_hidden && left_width > 0.0 {
            self.render_y_axis(
                c.child(Box::default()),
                y_axis_configs,
                left_values.data.clone(),
                axis_height,
                left_width,
                0,
            );
        }
        if !self.y_axis_hidden && right_width > 0.0 {
            self.render_y_axis(
                c.child(Box {
                    left: c.width() - right_width,
                    ..Default::default()
                }),
                y_axis_configs,
                right_values.data.clone(),
                axis_height,
                right_width,
                1,
            );
        }
        if !self.x_axis.hidden {
            let axis_canvas = c.child(Box {
                top: c.height() - x_axis_height,
                left: left_width,
                right: right_width,
                ..Default::default()
            });
            match &x {
                Some(scale) => {
                    self.render_continuous_x_axis(axis_canvas, scale, axis_width, x_axis_height)
                }
                None => self.render_x_axis_with_height(
                    axis_canvas,
                    self.x_axis.data.clone(),
                    axis_width,
                    x_axis_height,
                ),
            }
        }
        // As `axis_height`: none where the canvas has no room for a plot.
        let max_height = (c.height() - x_axis_height).max(0.0);
        let x_count = if x.is_some() {
            self.x_count()
        } else {
            self.x_axis.data.len()
        };
        CartesianLayout {
            canvas: c,
            left: left_values,
            right: right_values,
            left_width,
            right_width,
            axis_height,
            axis_width,
            max_height,
            x,
            x_count,
        }
    }
    /// The canvas a chart draws on: its size and position, with the
    /// output options (`compact`) applied.
    pub(crate) fn new_canvas(&self) -> Canvas {
        let mut c = Canvas::new_width_xy(self.width, self.height, self.x, self.y);
        c.compact = self.compact;
        c.text_as_paths = self.text_as_paths;
        c.sketch = self.sketch.clone();
        if !self.font_family.is_empty() {
            c.default_font_family = Some(std::rc::Rc::from(self.font_family.as_str()));
        }
        c.set_texts(overlay_texts(
            &self.texts,
            &self.font_family,
            self.sub_title.font.color,
        ));
        c
    }
    /// Turns the values of the stacked series into their shares of the
    /// stack, in percent, and the value axes into percent axes. This is
    /// what `stack_percent` draws: the chart with these values instead.
    pub(crate) fn apply_stack_percent(&mut self, y_axis_configs: &mut [YAxisConfig]) {
        self.stack_percent = false;
        // The stacks, as the charts tell them apart: by name and axis.
        let key = |series: &Series| {
            series
                .stack
                .as_ref()
                .map(|stack| (stack.clone(), series.y_axis_index))
        };
        let mut stacks: Vec<(String, usize)> = vec![];
        for series in self.series_list.iter() {
            if let Some(key) = key(series)
                && !stacks.contains(&key)
            {
                stacks.push(key);
            }
        }
        let mut has_negative = false;
        let max_stack = super::limits::active_limits().map_or(MAX_STACK_LENGTH, |l| {
            l.max_data_points.min(MAX_STACK_LENGTH)
        });
        for stack in stacks.iter() {
            // What the values of the stack add up to at every category;
            // a negative value takes its share too, on the other side of 0.
            let mut totals: Vec<f64> = vec![];
            for series in self
                .series_list
                .iter()
                .filter(|s| key(s).as_ref() == Some(stack))
            {
                for (i, value) in series.iter_values().enumerate() {
                    let index = i.saturating_add(series.start_index);
                    if value == NIL_VALUE || index >= max_stack {
                        continue;
                    }
                    if totals.len() <= index {
                        totals.resize(index + 1, 0.0);
                    }
                    totals[index] += f64::from(value).abs();
                    has_negative |= value < 0.0;
                }
            }
            for series in self
                .series_list
                .iter_mut()
                .filter(|s| key(s).as_ref() == Some(stack))
            {
                let start_index = series.start_index;
                for (i, value) in series.data.iter_mut().enumerate() {
                    let total = totals.get(i.saturating_add(start_index)).copied();
                    let known = value.filter(|v| v.is_finite() && *v != NIL_VALUE);
                    if let (Some(v), Some(total)) = (known, total) {
                        *value = Some(if total > 0.0 && total.is_finite() {
                            (f64::from(v) / total * 100.0) as f32
                        } else {
                            0.0
                        });
                    }
                }
            }
        }
        if stacks.is_empty() {
            return;
        }
        // The axes of the stacks read in percent, up to 100, with ticks on
        // whole percents — unless they are set otherwise.
        for (index, config) in y_axis_configs.iter_mut().enumerate() {
            if !stacks.iter().any(|(_, axis)| *axis == index) {
                continue;
            }
            if config.formatter.is_none() {
                config.formatter = Some("{c}%".to_string());
            }
            if config.max.is_none() && config.min.is_none() && !has_negative {
                config.max = Some(100.0);
                let split = config.split_number;
                if split == 0 || 100 % split != 0 {
                    config.split_number = 5;
                }
            }
        }
        if self.series.label.formatter.is_empty() {
            self.series.label.formatter = "{c}%".to_string();
        }
    }
    /// True when there is nothing to draw: no series, or only empty ones.
    pub(crate) fn has_no_data(&self) -> bool {
        self.series_list.iter().all(|s| {
            s.data.iter().all(Option::is_none)
                && s.band
                    .as_ref()
                    .is_none_or(|band| band.values().next().is_none())
        })
    }
    /// Draws `empty_text` centered in `c` when the chart has no data.
    pub(crate) fn render_empty_text(&self, c: Canvas) {
        let Some(text) = self.empty_text.as_deref() else {
            return;
        };
        if text.is_empty() || !self.has_no_data() {
            return;
        }
        let mut c = c;
        c.text(Text {
            text: text.to_string(),
            font_family: Some(self.font_family.clone()),
            font_size: Some(self.series.label.font.size),
            font_color: Some(self.series.label.font.color),
            x: Some(c.width() / 2.0),
            y: Some(c.height() / 2.0),
            text_anchor: Some("middle".to_string()),
            dominant_baseline: Some("central".to_string()),
            ..Default::default()
        });
    }
    /// The `data-*` attributes of one data point: its series, x category and
    /// value, for callers that make the SVG interactive.
    pub(crate) fn point_dataset(
        &self,
        series: &Series,
        index: usize,
        value: f32,
    ) -> Vec<(String, String)> {
        let mut dataset = Vec::with_capacity(3);
        dataset.push(("series".to_string(), series.name.clone()));
        if let Some(category) = self.x_label(series, index) {
            dataset.push(("category".to_string(), category.into_owned()));
        }
        dataset.push(("value".to_string(), format_float(value)));
        dataset
    }
    /// Draws the mark lines (average / min / max / fixed value) of each
    /// series across the plot area, labelled above their right end.
    pub(crate) fn render_mark_line(
        &self,
        c: Canvas,
        series_list: &[&Series],
        y_axis_values_list: &[&AxisValues],
        max_height: f32,
    ) {
        let mut c = c;
        for (index, series) in series_list.iter().enumerate() {
            if series.mark_lines.is_empty() && series.mark_areas.is_empty() {
                continue;
            }
            let y_axis_values = if series.y_axis_index >= y_axis_values_list.len() {
                y_axis_values_list[0]
            } else {
                y_axis_values_list[series.y_axis_index]
            };
            let color = get_color(&self.series.colors, series.index.unwrap_or(index));
            let values: Vec<f32> = series.iter_values().filter(|v| *v != NIL_VALUE).collect();
            let stat = mark_statistics(&values);
            // Bands first, so the lines stay visible on top of them.
            for mark_area in series.mark_areas.iter() {
                let (Some(from), Some(to)) = (stat(&mark_area.from), stat(&mark_area.to)) else {
                    continue;
                };
                let y_from = y_axis_values.get_offset_height(from, max_height);
                let y_to = y_axis_values.get_offset_height(to, max_height);
                c.rect(Rect {
                    fill: Some(mark_area.fill(color).into()),
                    left: 0.0,
                    top: y_from.min(y_to),
                    width: c.width(),
                    height: (y_from - y_to).abs(),
                    ..Default::default()
                });
            }
            for mark_line in series.mark_lines.iter() {
                let Some(value) = stat(&mark_line.category) else {
                    continue;
                };
                let color = mark_line.color.unwrap_or(color);
                let y = y_axis_values.get_offset_height(value, max_height);
                let arrow_width = 10.0;
                c.circle(Circle {
                    stroke_color: Some(color),
                    fill: Some(color),
                    cx: 3.0,
                    cy: y,
                    r: 3.5,
                    ..Default::default()
                });
                c.line(Line {
                    color: Some(color),
                    left: 8.0,
                    top: y,
                    right: c.width() - arrow_width,
                    bottom: y,
                    stroke_width: mark_line.stroke_width.unwrap_or(1.0),
                    stroke_dash_array: mark_line.dash(),
                    ..Default::default()
                });
                c.arrow(Arrow {
                    x: c.width() - arrow_width,
                    y,
                    stroke_color: color,
                    ..Arrow::default()
                });
                // Inside the plot area, so it is never clipped by the canvas.
                c.text(Text {
                    text: format_float(value),
                    font_family: Some(self.font_family.clone()),
                    font_size: Some(self.series.label.font.size),
                    font_color: Some(self.series.label.font.color),
                    x: Some(c.width() - arrow_width - 4.0),
                    y: Some(y),
                    dy: Some(-6.0),
                    text_anchor: Some("end".to_string()),
                    ..Default::default()
                });
            }
        }
    }
    /// Formats the label of one data point with `series.label.formatter`;
    /// `{b}` is the x axis category at `index`.
    pub(crate) fn format_series_label(&self, series: &Series, index: usize, value: f32) -> String {
        let category = self.x_label(series, index);
        format_series_label(
            &self.series.label.formatter,
            value,
            &series.name,
            category.as_deref().unwrap_or(""),
        )
    }
    /// Renders grid for canvas, the axis width is the right padding of grid canvas,
    /// and the axis height is the bottom padding of grid canvas.
    pub(crate) fn render_grid(
        &self,
        c: Canvas,
        y_axis_configs: &[YAxisConfig],
        y_axis_data: &[String],
        axis_width: f32,
        axis_height: f32,
    ) {
        let mut c1 = c;
        let y_axis_config = get_y_axis_config(y_axis_configs, 0);
        let axis_split_number = y_axis_split_number(&y_axis_config, y_axis_data);
        c1.grid(Grid {
            right: axis_width,
            bottom: axis_height,
            color: Some(self.grid.stroke_color),
            stroke_width: self.grid.stroke_width,
            stroke_dash_array: self.grid.stroke_dash_array.clone(),
            horizontals: axis_split_number,
            hidden_horizontals: vec![axis_split_number],
            ..Default::default()
        });
    }
    /// Renders y axis for canvas, if the axis index greater than zero means the right y axis.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render_y_axis(
        &self,
        c: Canvas,
        y_axis_configs: &[YAxisConfig],
        data: Vec<String>,
        axis_height: f32,
        axis_width: f32,
        axis_index: usize,
    ) {
        let c1 = c;
        let y_axis_config = &get_y_axis_config(y_axis_configs, axis_index);
        let mut position = Position::Left;
        if axis_index > 0 {
            position = Position::Right;
        }
        let mut name_align = Align::Left;
        if let Some(value) = &y_axis_config.name_align {
            name_align = value.clone();
        }
        let margin = y_axis_config.margin.unwrap_or_default();
        c1.child(margin).axis(Axis {
            position,
            height: axis_height,
            width: axis_width,
            split_number: y_axis_split_number(y_axis_config, &data),
            font_family: self.font_family.clone(),
            stroke_color: Some(y_axis_config.stroke_color),
            stroke_width: y_axis_config.stroke_width.unwrap_or(1.0),
            name_align,
            name_gap: y_axis_config.name_gap,
            font_color: Some(y_axis_config.font.color),
            font_size: y_axis_config.font.size,
            font_weight: y_axis_config.font.weight.clone(),
            data,
            formatter: y_axis_config.formatter.clone(),
            ..Default::default()
        });
    }
    /// Renders x axis widget for canvas, the `x_axis.boundary_gap` parameter set to false,
    /// the align will be left.
    pub(crate) fn render_x_axis(&self, c: Canvas, data: Vec<String>, axis_width: f32) {
        self.render_x_axis_with_height(c, data, axis_width, self.x_axis.height)
    }
    /// The height the x axis needs for its labels: `x_axis.height`, or more
    /// when the labels are rotated to fit (`x_axis.label_overflow` or `x_axis.name_rotate`).
    pub(crate) fn x_axis_height_for(&self, axis_width: f32) -> f32 {
        if self.x_axis.hidden {
            return 0.0;
        }
        if self.x_axis.data.is_empty() {
            return self.x_axis.height;
        }
        let mut total = 0.0;
        let mut widest = 0.0_f32;
        for text in self.x_axis.data.iter() {
            if let Ok(b) = measure_text_width_family(&self.font_family, self.x_axis.font.size, text)
            {
                total += b.width();
                widest = widest.max(b.width());
            }
        }
        if self.x_axis.name_rotate != 0.0 {
            let angle = self.x_axis.name_rotate;
            let needed = self.x_axis.font.size
                + self.x_axis.name_gap
                + widest * angle.sin().abs()
                + self.x_axis.font.size * 0.3 * angle.cos().abs()
                + 4.0;
            return self.x_axis.height.max(needed);
        }
        if self.x_axis.label_overflow != AxisLabelOverflow::Rotate || total <= axis_width {
            return self.x_axis.height;
        }
        // Rotated 45°: the label's projection plus the tick and gap.
        let rotated = (widest + self.x_axis.font.size) * std::f32::consts::FRAC_1_SQRT_2;
        self.x_axis.height.max(rotated + self.x_axis.name_gap + 8.0)
    }
    /// [`Self::render_x_axis`] with an explicit axis height.
    pub(crate) fn render_x_axis_with_height(
        &self,
        c: Canvas,
        data: Vec<String>,
        axis_width: f32,
        x_axis_height: f32,
    ) {
        let c1 = c;

        let mut split_number = data.len();
        let name_align = if self.x_axis.boundary_gap.unwrap_or(true) {
            Align::Center
        } else {
            split_number = split_number.saturating_sub(1);
            Align::Left
        };
        let margin = self.x_axis.margin.unwrap_or_default();
        c1.child(margin).axis(Axis {
            height: x_axis_height,
            width: axis_width,
            split_number,
            font_family: self.font_family.clone(),
            data,
            font_color: Some(self.x_axis.font.color),
            font_weight: self.x_axis.font.weight.clone(),
            stroke_color: Some(self.x_axis.stroke_color),
            stroke_width: self.x_axis.stroke_width.unwrap_or(1.0),
            font_size: self.x_axis.font.size,
            name_gap: self.x_axis.name_gap,
            name_rotate: self.x_axis.name_rotate,
            name_align,
            label_overflow: self.x_axis.label_overflow.clone(),
            ..Default::default()
        });
    }
    /// Renders series label widget for canvas.
    pub(crate) fn render_series_label(&self, c: Canvas, series_labels_list: Vec<Vec<SeriesLabel>>) {
        if series_labels_list.is_empty() {
            return;
        }
        let mut c1 = c;
        // Boxes of the labels drawn so far, when overlapping ones are hidden.
        let mut placed = LabelBoxes::new(self.series.label.hide_overlap);
        for series_labels in series_labels_list.iter() {
            for series_label in series_labels.iter() {
                let mut dx = None;
                let mut width = 0.0;
                if let Ok(value) = measure_text_width_family(
                    &self.font_family,
                    self.series.label.font.size,
                    &series_label.text,
                ) {
                    width = value.width();
                    dx = Some(-value.width() / 2.0);
                }
                // The label sits centred above its point (see `dy`), unless
                // that would push it off the canvas: a point on the edge of
                // the plot keeps its whole label.
                let centred = series_label.point.x - width / 2.0;
                let left = centred
                    .min(c1.width() + c1.margin.right - width)
                    .max(-c1.margin.left);
                if left != centred {
                    dx = Some(left - series_label.point.x);
                }
                let bottom = series_label.point.y - 8.0;
                if !placed.try_place(
                    left,
                    bottom - self.series.label.font.size,
                    width,
                    self.series.label.font.size,
                ) {
                    continue;
                }
                c1.text_unmeasured(Text {
                    text: series_label.text.clone(),
                    dy: Some(-8.0),
                    dx,
                    font_family: Some(self.font_family.clone()),
                    font_color: Some(self.series.label.font.color),
                    font_size: Some(self.series.label.font.size),
                    font_weight: self.series.label.font.weight.clone(),
                    x: Some(series_label.point.x),
                    y: Some(series_label.point.y),
                    ..Default::default()
                });
            }
        }
    }
    /// Resolves the color of one bar/dot at `point_idx` in `series`.
    pub(crate) fn resolve_bar_point_color(
        &self,
        series: &Series,
        series_idx: usize,
        point_idx: usize,
    ) -> Color {
        if let Some(colors) = &series.colors
            && let Some(Some(color)) = colors.get(point_idx)
        {
            return *color;
        }
        get_color(&self.series.colors, series.index.unwrap_or(series_idx))
    }

    /// Draws a lollipop/dumbbell head circle and its optional hover tooltip.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render_bar_dot(
        &self,
        c: &mut Canvas,
        cx: f32,
        cy: f32,
        r: f32,
        color: Color,
        tooltip_text: Option<String>,
        dataset: Vec<(String, String)>,
        anim_style: Option<String>,
    ) {
        let show_css_tip = !self.tooltip.title_only;
        let mut classes: Vec<&str> = vec![];
        if anim_style.is_some() {
            classes.push("bar-fade");
        }
        if tooltip_text.is_some() && show_css_tip {
            classes.push("ct-trigger");
        }
        c.circle(Circle {
            stroke_color: Some(color),
            fill: Some(color),
            cx,
            cy,
            r,
            class: (!classes.is_empty()).then(|| classes.join(" ")),
            style: anim_style,
            title: tooltip_text.clone(),
            dataset,
            ..Default::default()
        });
        if show_css_tip && let Some(text) = tooltip_text {
            c.text_unmeasured(Text {
                text,
                class: Some("ct-tip".to_string()),
                font_weight: self.tooltip.font.weight.clone(),
                font_family: Some(self.font_family.clone()),
                font_color: Some(self.tooltip_font_color(self.series.label.font.color)),
                font_size: Some(self.tooltip_font_size(self.series.label.font.size)),
                x: Some(cx),
                y: Some(cy - r),
                dy: Some(-4.0),
                text_anchor: Some("middle".to_string()),
                ..Default::default()
            });
        }
    }

    fn format_end_label(
        &self,
        series: &Series,
        actual_i: usize,
        raw_value: f32,
        formatter: Option<&str>,
    ) -> String {
        if let Some(fmt) = formatter.filter(|s| !s.is_empty()) {
            let category = self.x_label(series, actual_i);
            return super::util::format_series_label(
                fmt,
                raw_value,
                &series.name,
                category.as_deref().unwrap_or(""),
            );
        }
        let val_str = self.format_series_label(series, actual_i, raw_value);
        if series.name.is_empty() {
            val_str
        } else {
            format!("{} {}", series.name, val_str)
        }
    }

    pub(crate) fn reserve_line_end_label_margins(
        &mut self,
        series_list: &[&Series],
        end_label: EndLabelPosition,
        formatter: Option<&str>,
    ) {
        if end_label == EndLabelPosition::None || series_list.is_empty() {
            return;
        }
        const END_LABEL_GAP: f32 = 8.0;
        let has_continuous = self.has_x_values();
        let x_count_limit = if has_continuous {
            self.x_count()
        } else {
            self.x_axis.data.len()
        };

        let mut max_left_w = 0.0_f32;
        let mut max_right_w = 0.0_f32;
        for series in series_list {
            let mut first: Option<(usize, f32)> = None;
            let mut last: Option<(usize, f32)> = None;
            for (i, value) in series.iter_values().enumerate() {
                let actual_i = if has_continuous {
                    self.x_slot(series, i)
                } else {
                    i.saturating_add(series.start_index)
                };
                if value == NIL_VALUE
                    || (has_continuous && self.x_value(series, actual_i).is_none())
                    || (x_count_limit > 0 && actual_i >= x_count_limit)
                {
                    continue;
                }
                if first.is_none() {
                    first = Some((actual_i, value));
                }
                last = Some((actual_i, value));
            }
            if let (Some((i0, v0)), Some((i1, v1))) = (first, last) {
                if matches!(end_label, EndLabelPosition::End | EndLabelPosition::Both) {
                    let label = self.format_end_label(series, i1, v1, formatter);
                    if let Ok(b) = measure_text_width_family(
                        &self.font_family,
                        self.series.label.font.size,
                        &label,
                    ) {
                        max_right_w = max_right_w.max(b.width());
                    }
                }
                if matches!(end_label, EndLabelPosition::Start | EndLabelPosition::Both)
                    && !(end_label == EndLabelPosition::Both && i0 == i1)
                {
                    let label = self.format_end_label(series, i0, v0, formatter);
                    if let Ok(b) = measure_text_width_family(
                        &self.font_family,
                        self.series.label.font.size,
                        &label,
                    ) {
                        max_left_w = max_left_w.max(b.width());
                    }
                }
            }
        }

        let x_boundary_gap = self.x_axis.boundary_gap.unwrap_or(true);
        let is_continuous = self.x_axis.kind != AxisType::Category || has_continuous;
        let n_cats = self
            .x_axis
            .data
            .len()
            .max(
                series_list
                    .iter()
                    .map(|s| s.data.len() + s.start_index)
                    .max()
                    .unwrap_or(1),
            )
            .max(1) as f32;
        let slack = if !is_continuous && x_boundary_gap {
            0.5 / n_cats * (self.width * 0.75)
        } else {
            0.0
        };
        let max_gutter = (self.width * 0.32).max(60.0);

        if matches!(end_label, EndLabelPosition::End | EndLabelPosition::Both)
            && self.grid.right.is_none()
            && !series_list.iter().any(|s| s.y_axis_index != 0)
            && max_right_w > 0.0
        {
            let extra_r = (END_LABEL_GAP + max_right_w + 6.0 - slack).max(0.0);
            if extra_r > 0.0 {
                self.grid.right = Some((self.margin.right + extra_r).min(max_gutter));
            }
        }
        if matches!(end_label, EndLabelPosition::Start | EndLabelPosition::Both)
            && self.grid.left.is_none()
            && self.y_axis_hidden
            && max_left_w > 0.0
        {
            let extra_l = (END_LABEL_GAP + max_left_w + 6.0 - slack).max(0.0);
            if extra_l > 0.0 {
                self.grid.left = Some((self.margin.left + extra_l).min(max_gutter));
            }
        }
    }

    pub(crate) fn render_line_end_labels(
        &self,
        layout: &CartesianLayout,
        series_list: &[&Series],
        end_label: EndLabelPosition,
        formatter: Option<&str>,
        avoid_overlap: bool,
    ) {
        if end_label == EndLabelPosition::None || series_list.is_empty() {
            return;
        }
        const END_LABEL_GAP: f32 = 8.0;

        let mut c = layout.plot();
        let y_axis_values_list = layout.y_axis_values();
        let max_height = layout.max_height;
        let axis_height = layout.axis_height;
        let series_data_count = layout.x_count;
        let x_scale = layout.x.as_ref();

        let x_boundary_gap = self.x_axis.boundary_gap.unwrap_or(true);
        let split_unit_offset = if !x_boundary_gap { 1.0_f32 } else { 0.0_f32 };
        let split_unit_count = (series_data_count as f32 - split_unit_offset).max(1.0);
        let unit_width = c.width() / split_unit_count;

        struct EndpointItem {
            pt: Point,
            next_pt: Option<Point>,
            text: String,
            color: Color,
        }

        let mut stack_acc: Vec<(&str, usize, Vec<f32>)> = vec![];
        let mut left_items: Vec<EndpointItem> = vec![];
        let mut right_items: Vec<EndpointItem> = vec![];
        let mut visible_segments: Vec<(Point, Point)> = vec![];

        for (index, series) in series_list.iter().enumerate() {
            let y_axis_values = if series.y_axis_index >= y_axis_values_list.len() {
                y_axis_values_list[0]
            } else {
                y_axis_values_list[series.y_axis_index]
            };
            let acc_idx = series.stack.as_deref().map(|key| {
                if let Some(pos) = stack_acc
                    .iter()
                    .position(|&(k, axis, _)| k == key && axis == series.y_axis_index)
                {
                    pos
                } else {
                    stack_acc.push((key, series.y_axis_index, vec![0.0_f32; series_data_count]));
                    stack_acc.len() - 1
                }
            });

            let mut first_pt: Option<(Point, usize, f32)> = None;
            let mut second_pt: Option<Point> = None;
            let mut prev_pt: Option<Point> = None;
            let mut last_pt: Option<(Point, usize, f32)> = None;

            for (i, value) in series.iter_values().enumerate() {
                let actual_i = match x_scale {
                    Some(_) => self.x_slot(series, i),
                    None => i.saturating_add(series.start_index),
                };
                let continuous_x = x_scale.map(|scale| {
                    self.x_value(series, actual_i)
                        .map(|x_value| scale.px(x_value))
                });
                if value == NIL_VALUE || continuous_x == Some(None) {
                    prev_pt = None;
                    continue;
                }
                if actual_i >= series_data_count {
                    continue;
                }
                let base_acc = match acc_idx {
                    Some(idx) => stack_acc[idx].2[actual_i],
                    None => 0.0,
                };
                let effective_value = base_acc + value;
                if let Some(idx) = acc_idx {
                    stack_acc[idx].2[actual_i] = effective_value;
                }
                let x = match continuous_x.flatten() {
                    Some(x) => x,
                    None => {
                        let mut x = unit_width * actual_i as f32;
                        if x_boundary_gap {
                            x += unit_width / 2.0;
                        }
                        x
                    }
                };
                let y = y_axis_values.get_offset_height(effective_value, max_height);
                let pt: Point = (x, y).into();
                if let Some(p0) = prev_pt {
                    visible_segments.push((p0, pt));
                }
                if first_pt.is_none() {
                    first_pt = Some((pt, actual_i, value));
                } else if second_pt.is_none() && prev_pt.is_some() {
                    second_pt = Some(pt);
                }
                prev_pt = Some(pt);
                last_pt = Some((pt, actual_i, value));
            }

            let color = get_color(&self.series.colors, series.index.unwrap_or(index));
            if let (Some((pt0, i0, v0)), Some((pt1, i1, v1))) = (first_pt, last_pt) {
                if matches!(end_label, EndLabelPosition::End | EndLabelPosition::Both) {
                    right_items.push(EndpointItem {
                        pt: pt1,
                        next_pt: None,
                        text: self.format_end_label(series, i1, v1, formatter),
                        color,
                    });
                }
                if matches!(end_label, EndLabelPosition::Start | EndLabelPosition::Both)
                    && !(end_label == EndLabelPosition::Both && i0 == i1)
                {
                    left_items.push(EndpointItem {
                        pt: pt0,
                        next_pt: second_pt,
                        text: self.format_end_label(series, i0, v0, formatter),
                        color,
                    });
                }
            }
        }

        let font_size = self.series.label.font.size;
        let min_step = font_size + 3.0;
        let top_bound = font_size * 0.5;
        let bottom_bound = (axis_height - font_size * 0.3).max(top_bound);

        let place_ys = |items: &[EndpointItem]| -> Vec<f32> {
            let mut ys: Vec<(usize, f32)> = items
                .iter()
                .enumerate()
                .map(|(i, item)| (i, item.pt.y))
                .collect();
            if avoid_overlap && ys.len() > 1 {
                relax_end_labels(&mut ys, min_step, top_bound, bottom_bound);
            }
            let mut out = vec![0.0_f32; items.len()];
            for (idx, y) in ys {
                out[idx] = y;
            }
            out
        };

        let right_ys = place_ys(&right_items);
        for (item, &placed_y) in right_items.iter().zip(&right_ys) {
            let avail_r =
                (c.width() + c.margin.right - (item.pt.x + END_LABEL_GAP) - 2.0).max(20.0);
            let text = text_ellipsis(&self.font_family, font_size, &item.text, avail_r);
            if (placed_y - item.pt.y).abs() > 2.5 {
                c.line(Line {
                    color: Some(item.color.with_alpha(160)),
                    stroke_width: 1.0,
                    left: item.pt.x + 3.0,
                    top: item.pt.y,
                    right: item.pt.x + END_LABEL_GAP - 2.0,
                    bottom: placed_y,
                    stroke_dash_array: None,
                    ..Default::default()
                });
            }
            c.text_unmeasured(Text {
                text,
                font_family: Some(self.font_family.clone()),
                font_size: Some(font_size),
                font_color: Some(self.series.label.font.color),
                font_weight: self.series.label.font.weight.clone(),
                x: Some(item.pt.x + END_LABEL_GAP),
                y: Some(placed_y + font_size * 0.35),
                text_anchor: Some("start".to_string()),
                ..Default::default()
            });
        }

        let mut outside_left: Vec<&EndpointItem> = vec![];
        let mut inside_left: Vec<&EndpointItem> = vec![];
        for item in &left_items {
            if self.y_axis_hidden || item.pt.x - END_LABEL_GAP >= 24.0 {
                outside_left.push(item);
            } else {
                inside_left.push(item);
            }
        }

        if !outside_left.is_empty() {
            let inside_plot_bottom = (axis_height - font_size * 0.45 - 4.0).max(top_bound);
            let out_bottom =
                if !self.y_axis_hidden && outside_left.iter().any(|item| item.pt.x > 4.0) {
                    inside_plot_bottom
                } else {
                    bottom_bound
                };
            let mut ys: Vec<(usize, f32)> = outside_left
                .iter()
                .enumerate()
                .map(|(i, item)| (i, item.pt.y))
                .collect();
            if avoid_overlap && ys.len() > 1 {
                relax_end_labels(&mut ys, min_step, top_bound, out_bottom);
            }
            let mut placed_ys = vec![0.0_f32; outside_left.len()];
            for (idx, y) in ys {
                placed_ys[idx] = y;
            }
            for (item, placed_y) in outside_left.iter().zip(&mut placed_ys) {
                if !self.y_axis_hidden && item.pt.x > 4.0 {
                    *placed_y = placed_y.min(inside_plot_bottom);
                }
            }
            for (item, &placed_y) in outside_left.iter().zip(&placed_ys) {
                let avail_l = if self.y_axis_hidden {
                    (item.pt.x - END_LABEL_GAP + c.margin.left - 2.0).max(20.0)
                } else {
                    (item.pt.x - END_LABEL_GAP - 2.0).max(20.0)
                };
                let text = text_ellipsis(&self.font_family, font_size, &item.text, avail_l);
                if (placed_y - item.pt.y).abs() > 2.5 {
                    c.line(Line {
                        color: Some(item.color.with_alpha(160)),
                        stroke_width: 1.0,
                        left: item.pt.x - 3.0,
                        top: item.pt.y,
                        right: item.pt.x - END_LABEL_GAP + 2.0,
                        bottom: placed_y,
                        stroke_dash_array: None,
                        ..Default::default()
                    });
                }
                c.text_unmeasured(Text {
                    text,
                    font_family: Some(self.font_family.clone()),
                    font_size: Some(font_size),
                    font_color: Some(self.series.label.font.color),
                    font_weight: self.series.label.font.weight.clone(),
                    x: Some(item.pt.x - END_LABEL_GAP),
                    y: Some(placed_y + font_size * 0.35),
                    text_anchor: Some("end".to_string()),
                    ..Default::default()
                });
            }
        }

        if !inside_left.is_empty() {
            let sym_r = match self.series.symbol {
                Some(Symbol::Circle(r, _))
                | Some(Symbol::Rect(r, _))
                | Some(Symbol::Triangle(r, _))
                | Some(Symbol::Diamond(r, _))
                    if r.is_finite() && r > 0.0 =>
                {
                    r
                }
                _ => self.series.stroke_width.max(2.0),
            };
            let clearance = sym_r + 6.0 + font_size * 0.5;
            let in_top = font_size * 0.5 + 1.0;
            let in_bottom = (axis_height - font_size * 0.5 - 3.0).max(in_top);
            let avoid_half_h = font_size * 0.5 + 2.0 + (self.series.stroke_width * 0.5).max(1.0);
            let tight_half_h = font_size * 0.5 + 2.0;

            struct InsidePrepared {
                text: String,
                target_y: f32,
                safe_intervals: Vec<(f32, f32)>,
            }

            let mut prepared: Vec<InsidePrepared> = Vec::with_capacity(inside_left.len());
            for item in &inside_left {
                let label_x = item.pt.x + END_LABEL_GAP;
                let avail_in = (c.width() - label_x - 2.0).max(20.0);
                let text = text_ellipsis(&self.font_family, font_size, &item.text, avail_in);
                let text_w = measure_text_width_family(&self.font_family, font_size, &text)
                    .map(|b| b.width())
                    .unwrap_or_default();
                let rx0 = label_x;
                let rx1 = label_x + text_w.max(4.0);
                let y_spans: Vec<(f32, f32)> = visible_segments
                    .iter()
                    .filter_map(|&(p0, p1)| segment_y_span_over_x(p0, p1, rx0, rx1))
                    .collect();
                let build_safe = |pad: f32| -> Vec<(f32, f32)> {
                    let blockers: Vec<(f32, f32)> = y_spans
                        .iter()
                        .map(|&(lo, hi)| (lo - pad, hi + pad))
                        .collect();
                    subtract_intervals(&[(in_top, in_bottom)], &blockers)
                };
                let mut safe_intervals = build_safe(avoid_half_h);
                if safe_intervals.is_empty() {
                    safe_intervals = build_safe(tight_half_h);
                }

                let pref_y = if let Some(next) = item.next_pt {
                    let dx = next.x - item.pt.x;
                    let line_y_at = |x: f32| -> f32 {
                        if dx.abs() <= 1e-3 {
                            item.pt.y
                        } else {
                            let t = ((x - item.pt.x) / dx).clamp(0.0, 1.0);
                            item.pt.y + (next.y - item.pt.y) * t
                        }
                    };
                    if next.y < item.pt.y - 1.0 {
                        // Line rises from the start point: place below if room, otherwise clear above the segment.
                        if item.pt.y + clearance <= in_bottom {
                            item.pt.y + clearance
                        } else {
                            let seg_y = line_y_at((label_x + text_w * 0.75).min(next.x));
                            (seg_y.min(item.pt.y) - sym_r - 5.0 - font_size * 0.5)
                                .clamp(in_top, in_bottom)
                        }
                    } else if item.pt.y - clearance >= in_top {
                        item.pt.y - clearance
                    } else if next.y > item.pt.y + 1.0 {
                        let seg_y = line_y_at((label_x + text_w * 0.75).min(next.x));
                        (seg_y.max(item.pt.y) + sym_r + 5.0 + font_size * 0.5)
                            .clamp(in_top, in_bottom)
                    } else {
                        (item.pt.y + clearance).clamp(in_top, in_bottom)
                    }
                } else if item.pt.y - clearance >= in_top {
                    item.pt.y - clearance
                } else {
                    (item.pt.y + clearance).clamp(in_top, in_bottom)
                };
                let target_y =
                    if safe_intervals.is_empty() || intervals_contain(&safe_intervals, pref_y) {
                        pref_y
                    } else {
                        nearest_in_intervals(&safe_intervals, pref_y).unwrap_or(pref_y)
                    };
                prepared.push(InsidePrepared {
                    text,
                    target_y,
                    safe_intervals,
                });
            }

            let mut ys: Vec<(usize, f32)> = prepared
                .iter()
                .enumerate()
                .map(|(i, p)| (i, p.target_y))
                .collect();
            if avoid_overlap && ys.len() > 1 {
                relax_end_labels(&mut ys, min_step, in_top, in_bottom);
                let safe_sets: Vec<&[(f32, f32)]> = prepared
                    .iter()
                    .map(|p| p.safe_intervals.as_slice())
                    .collect();
                let pt_ys: Vec<f32> = inside_left.iter().map(|it| it.pt.y).collect();
                let target_ys: Vec<f32> = prepared.iter().map(|p| p.target_y).collect();
                resolve_inside_left_slots(
                    &mut ys, &safe_sets, &pt_ys, &target_ys, min_step, in_top, in_bottom,
                );
            }
            let mut placed_ys = vec![0.0_f32; inside_left.len()];
            for (idx, y) in ys {
                placed_ys[idx] = y;
            }
            for ((item, prep), &placed_y) in inside_left.iter().zip(prepared).zip(&placed_ys) {
                if (placed_y - item.pt.y).abs() > clearance + font_size * 0.35 {
                    c.line(Line {
                        color: Some(item.color.with_alpha(160)),
                        stroke_width: 1.0,
                        left: item.pt.x + 2.0,
                        top: item.pt.y,
                        right: item.pt.x + END_LABEL_GAP - 2.0,
                        bottom: placed_y,
                        stroke_dash_array: None,
                        ..Default::default()
                    });
                }
                c.text_unmeasured(Text {
                    text: prep.text,
                    font_family: Some(self.font_family.clone()),
                    font_size: Some(font_size),
                    font_color: Some(self.series.label.font.color),
                    font_weight: self.series.label.font.weight.clone(),
                    x: Some(item.pt.x + END_LABEL_GAP),
                    y: Some(placed_y + font_size * 0.35),
                    text_anchor: Some("start".to_string()),
                    ..Default::default()
                });
            }
        }
    }

    fn render_bar_error_bars(&self, c: &mut Canvas, error_bars: &[(f32, f32, f32, f32)], cap: f32) {
        for &(x, low, high, width) in error_bars {
            let stroke = (self.series.label.font.color, width);
            render_error_bar(c, x, (low, high), cap, stroke);
        }
    }

    /// Renders dumbbell series: all categories share their band center,
    /// connector lines are drawn across min..max first, then dots on top.
    #[allow(clippy::too_many_arguments)]
    fn render_dumbbell_bars(
        &self,
        mut c1: Canvas,
        series_list: &[&Series],
        y_axis_values_list: &[&AxisValues],
        max_height: f32,
        series_data_count: usize,
        x_scale: Option<&ContinuousX>,
        unit_width: f32,
        animation: Option<&AnimationConfig>,
        tooltip: bool,
    ) -> Vec<Vec<SeriesLabel>> {
        struct DumbbellPoint<'a> {
            series_idx: usize,
            series: &'a Series,
            actual_i: usize,
            point_idx: usize,
            value: f32,
            cx: f32,
            y: f32,
            y_axis_values: &'a AxisValues,
        }

        let mut category_ys: Vec<Vec<(f32, f32, usize)>> = vec![vec![]; series_data_count];
        let mut dots: Vec<Vec<DumbbellPoint<'_>>> = Vec::with_capacity(series_list.len());

        for (series_idx, series) in series_list.iter().enumerate() {
            let y_axis_values = if series.y_axis_index >= y_axis_values_list.len() {
                y_axis_values_list[0]
            } else {
                y_axis_values_list[series.y_axis_index]
            };
            let mut series_dots = vec![];
            for (i, value) in series.iter_values().enumerate() {
                if value == NIL_VALUE {
                    continue;
                }
                let actual_i = match x_scale {
                    Some(_) => self.x_slot(series, i),
                    None => i.saturating_add(series.start_index),
                };
                if actual_i >= series_data_count {
                    continue;
                }
                let band_left = match x_scale {
                    Some(scale) => match self.x_value(series, actual_i) {
                        Some(x) => scale.px(x) - unit_width / 2.0,
                        None => continue,
                    },
                    None => unit_width * actual_i as f32,
                };
                let cx = band_left + unit_width / 2.0;
                let y = y_axis_values.get_offset_height(value, max_height);
                category_ys[actual_i].push((cx, y, series_idx));
                series_dots.push(DumbbellPoint {
                    series_idx,
                    series,
                    actual_i,
                    point_idx: i,
                    value,
                    cx,
                    y,
                    y_axis_values,
                });
            }
            dots.push(series_dots);
        }

        let mut bottom_series: Vec<Option<usize>> = vec![None; series_data_count];
        for (actual_i, pts) in category_ys.iter().enumerate() {
            if pts.len() < 2 {
                continue;
            }
            let cx = pts[0].0;
            let min_y = pts.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
            let max_y = pts.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max);
            bottom_series[actual_i] = pts.iter().max_by(|a, b| a.1.total_cmp(&b.1)).map(|p| p.2);
            c1.line(Line {
                color: Some(self.x_axis.stroke_color),
                left: cx,
                top: min_y,
                right: cx,
                bottom: max_y,
                stroke_width: 3.0,
                stroke_dash_array: None,
                class: animation.map(|_| "bar-fade".to_string()),
                style: animation.map(|a| a.delay_style(actual_i)),
                ..Default::default()
            });
        }

        let r = (unit_width * 0.15).clamp(3.0, 6.0);
        let font_size = self.series.label.font.size;
        let label_series_count = series_list.iter().filter(|s| s.label_show).count();
        let mut series_labels_list = Vec::with_capacity(label_series_count);
        let mut error_bars: Vec<(f32, f32, f32, f32)> = vec![];

        for series_dots in dots {
            let Some(first) = series_dots.first() else {
                continue;
            };
            let label_show = first.series.label_show;
            let mut series_labels = if label_show {
                Vec::with_capacity(series_dots.len())
            } else {
                Vec::new()
            };
            let error_bar_width = SeriesBand::error_bar_width(first.series.error_bar.as_ref());
            for dot in series_dots {
                let color = self.resolve_bar_point_color(dot.series, dot.series_idx, dot.point_idx);
                let label = if label_show || tooltip {
                    self.format_series_label(dot.series, dot.actual_i, dot.value)
                } else {
                    String::new()
                };
                let mut dataset = self.point_dataset(dot.series, dot.actual_i, dot.value);
                let mut range = String::new();
                if let Some((lower, upper)) = dot
                    .series
                    .error_bar
                    .as_ref()
                    .and_then(|e| e.bounds(dot.point_idx))
                {
                    error_bars.push((
                        dot.cx,
                        dot.y_axis_values.get_offset_height(lower, max_height),
                        dot.y_axis_values.get_offset_height(upper, max_height),
                        error_bar_width,
                    ));
                    let (lower, upper) = (format_float(lower), format_float(upper));
                    if tooltip {
                        range = format!(" ({lower} – {upper})");
                    }
                    dataset.push(("lower".to_string(), lower));
                    dataset.push(("upper".to_string(), upper));
                }
                let tooltip_text = if tooltip {
                    Some(format!("{}: {}{}", dot.series.name, label, range))
                } else {
                    None
                };
                self.render_bar_dot(
                    &mut c1,
                    dot.cx,
                    dot.y,
                    r,
                    color,
                    tooltip_text,
                    dataset,
                    animation.map(|a| a.delay_style(dot.actual_i)),
                );
                if dot.series.label_show {
                    let is_bottom = bottom_series[dot.actual_i] == Some(dot.series_idx);
                    if is_bottom && dot.y + r + font_size > max_height - 2.0 {
                        let width = measure_text_width_family(&self.font_family, font_size, &label)
                            .map(|b| b.width())
                            .unwrap_or_default();
                        let right_limit = c1.width() + c1.margin.right - 2.0;
                        let left_limit = -c1.margin.left + 2.0;
                        let label_left = if dot.cx + r + 5.0 + width <= right_limit {
                            dot.cx + r + 5.0
                        } else {
                            (dot.cx - r - 5.0 - width).max(left_limit)
                        };
                        series_labels.push(SeriesLabel {
                            point: (
                                label_left + width / 2.0,
                                // `render_series_label` applies `dy = -8.0`, so `+ 4.0` places the
                                // baseline 4px above the x-axis line at `max_height`.
                                (dot.y + font_size * 0.35 + 8.0).min(max_height + 4.0),
                            )
                                .into(),
                            text: label,
                        });
                    } else {
                        let label_y = if is_bottom {
                            dot.y + r + font_size + 8.0
                        } else {
                            dot.y - r
                        };
                        series_labels.push(SeriesLabel {
                            point: (dot.cx, label_y).into(),
                            text: label,
                        });
                    }
                }
            }
            if label_show {
                series_labels_list.push(series_labels);
            }
        }

        self.render_bar_error_bars(&mut c1, &error_bars, r.clamp(2.0, 6.0));
        series_labels_list
    }

    /// Renders the bar widget for canvas.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render_bar(
        &self,
        c: Canvas,
        series_list: &[&Series],
        y_axis_values_list: &[&AxisValues],
        max_height: f32,
        series_data_count: usize,
        x_scale: Option<&ContinuousX>,
        radius: Option<f32>,
        animation: Option<&AnimationConfig>,
        tooltip: bool,
        label_inside: bool,
        bar_style: BarStyle,
    ) -> Vec<Vec<SeriesLabel>> {
        if series_list.is_empty() {
            return vec![];
        }
        let mut c1 = c;

        // A band per category, or on a continuous axis as wide as the
        // smallest gap between two x values.
        // None where the canvas has no room for a plot: a bar is never of
        // a negative width.
        let unit_width = match x_scale {
            Some(scale) => scale.band_width,
            None => c1.width() / series_data_count as f32,
        }
        .max(0.0);

        if bar_style == BarStyle::Dumbbell {
            return self.render_dumbbell_bars(
                c1,
                series_list,
                y_axis_values_list,
                max_height,
                series_data_count,
                x_scale,
                unit_width,
                animation,
                tooltip,
            );
        }
        let bar_chart_margin = 5.0_f32;
        let bar_chart_gap = 3.0_f32;
        let bar_chart_min_width = 1.0_f32;
        let bar_chart_margin_width = bar_chart_margin * 2.0;

        // Assign each series a visual slot index.
        // Non-stacked series each occupy their own slot.
        // All series sharing the same stack key (name + y_axis_index) share one slot.
        let mut stack_slot_keys: Vec<(&str, usize)> = vec![];
        let mut slot_count = 0_usize;
        let mut series_slot_indices: Vec<usize> = Vec::with_capacity(series_list.len());
        let mut series_acc_indices: Vec<Option<usize>> = Vec::with_capacity(series_list.len());
        for series in series_list.iter() {
            if let Some(ref s) = series.stack {
                let key = (s.as_str(), series.y_axis_index);
                if let Some(pos) = stack_slot_keys.iter().position(|&k| k == key) {
                    series_slot_indices.push(pos);
                    series_acc_indices.push(Some(pos));
                } else {
                    let acc_idx = stack_slot_keys.len();
                    series_slot_indices.push(slot_count);
                    series_acc_indices.push(Some(acc_idx));
                    stack_slot_keys.push(key);
                    slot_count += 1;
                }
            } else {
                series_slot_indices.push(slot_count);
                series_acc_indices.push(None);
                slot_count += 1;
            }
        }
        if slot_count == 0 {
            return vec![];
        }

        let bar_chart_gap_width = bar_chart_gap * (slot_count - 1) as f32;
        // A narrow band (many categories in a small canvas) has less room than
        // the fixed margins and gaps need, which would give a negative bar
        // width. Shrink the margins and gaps together, just enough to keep each
        // bar `bar_chart_min_width` wide, so the group stays inside its band
        // and centred on its tick. With room to spare `scale` is 1 and the
        // layout is unchanged.
        let bar_chart_spacing = bar_chart_margin_width + bar_chart_gap_width;
        let scale = ((unit_width - bar_chart_min_width * slot_count as f32) / bar_chart_spacing)
            .clamp(0.0, 1.0);
        let bar_chart_margin = bar_chart_margin * scale;
        let bar_chart_gap = bar_chart_gap * scale;
        let bar_width = (unit_width - bar_chart_spacing * scale) / slot_count as f32;
        let half_bar_width = bar_width / 2.0;

        // Per-stack accumulator: maps stack slot → per-x cumulative data values,
        // kept as (positive sum, negative sum) so each sign stacks away from
        // the baseline on its own side.
        let mut stack_acc: Vec<Vec<(f32, f32)>> =
            vec![vec![(0.0_f32, 0.0_f32); series_data_count]; stack_slot_keys.len()];

        let label_series_count = series_list.iter().filter(|s| s.label_show).count();
        let mut series_labels_list = Vec::with_capacity(label_series_count);
        // `(x, low end, high end, stroke width)` of the error bars of the
        // values.
        let mut error_bars: Vec<(f32, f32, f32, f32)> = vec![];

        let tip_font_color = self.tooltip_font_color(self.series.label.font.color);
        let tip_font_size = self.tooltip_font_size(self.series.label.font.size);
        let show_css_tip = tooltip && !self.tooltip.title_only;
        // A bar may carry both the grow-animation class and the CSS hover-tooltip trigger class.
        let bar_class_str: Option<&'static str> = match (animation.is_some(), show_css_tip) {
            (true, true) => Some("bar-anim ct-trigger"),
            (true, false) => Some("bar-anim"),
            (false, true) => Some("ct-trigger"),
            (false, false) => None,
        };
        let label_font_size = self.series.label.font.size;
        let head_r = (bar_width / 2.0).clamp(3.0, 6.0);
        let format_any_label_or_tip = |label_show: bool| label_show || tooltip;

        for (series_idx, series) in series_list.iter().enumerate() {
            let slot_index = series_slot_indices[series_idx];
            let acc_idx = series_acc_indices[series_idx];
            let y_axis_values = if series.y_axis_index >= y_axis_values_list.len() {
                y_axis_values_list[0]
            } else {
                y_axis_values_list[series.y_axis_index]
            };
            // Bars grow from the 0 line, not from the axis bottom, so negative
            // values hang below it. With a minimum above 0 (a `min` of its own)
            // or a log scale there is no 0 on the axis; fall back to the axis
            // bottom as before.
            let zero_y = y_axis_values
                .get_offset_height(0.0, max_height)
                .clamp(0.0, max_height);
            let zero_y = if zero_y.is_finite() {
                zero_y
            } else {
                max_height
            };

            let mut series_labels = if series.label_show {
                Vec::with_capacity(series.data.len())
            } else {
                Vec::new()
            };
            let error_bar_width = SeriesBand::error_bar_width(series.error_bar.as_ref());
            let format_point = format_any_label_or_tip(series.label_show);
            for (i, value) in series.iter_values().enumerate() {
                if value == NIL_VALUE {
                    continue;
                }
                let actual_i = match x_scale {
                    Some(_) => self.x_slot(series, i),
                    None => i.saturating_add(series.start_index),
                };
                if actual_i >= series_data_count {
                    continue;
                }
                // The band starts at its category, or is centred on the x
                // value (a point without one cannot be placed).
                let band_left = match x_scale {
                    Some(scale) => match self.x_value(series, actual_i) {
                        Some(x) => scale.px(x) - unit_width / 2.0,
                        None => continue,
                    },
                    None => unit_width * actual_i as f32,
                };

                let mut left = band_left + bar_chart_margin;
                left += (bar_width + bar_chart_gap) * slot_index as f32;

                // `y_end` is the value end of the bar (where a label goes);
                // the rect spans from there to the stack base / zero line.
                let (y_top, bar_height, y_end, y_base) = if let Some(aidx) = acc_idx {
                    let (pos, neg) = stack_acc[aidx][actual_i];
                    let base = if value >= 0.0 { pos } else { neg };
                    let y_end = y_axis_values.get_offset_height(base + value, max_height);
                    let y_base = if base == 0.0 {
                        zero_y
                    } else {
                        y_axis_values.get_offset_height(base, max_height)
                    };
                    (y_end.min(y_base), (y_base - y_end).abs(), y_end, y_base)
                } else {
                    let y = y_axis_values.get_offset_height(value, max_height);
                    (y.min(zero_y), (zero_y - y).abs(), y, zero_y)
                };

                let point_color = self.resolve_bar_point_color(series, series_idx, i);
                let fill: Option<Fill> = Some(point_color.into());

                let anim_style = animation.map(|a| a.delay_style(actual_i));
                // Formatted once; only paid for when a label or tooltip
                // actually shows it.
                let label = if format_point {
                    self.format_series_label(series, actual_i, value)
                } else {
                    String::new()
                };
                // The error bar of the value, drawn once every bar is.
                let error = series.error_bar.as_ref().and_then(|e| e.bounds(i));
                let mut dataset = self.point_dataset(series, actual_i, value);
                let mut range = String::new();
                if let Some((lower, upper)) = error {
                    error_bars.push((
                        left + half_bar_width,
                        y_axis_values.get_offset_height(lower, max_height),
                        y_axis_values.get_offset_height(upper, max_height),
                        error_bar_width,
                    ));
                    let (lower, upper) = (format_float(lower), format_float(upper));
                    if tooltip {
                        range = format!(" ({lower} – {upper})");
                    }
                    dataset.push(("lower".to_string(), lower));
                    dataset.push(("upper".to_string(), upper));
                }
                let tooltip_text = if tooltip {
                    format!("{}: {}{}", series.name, label, range)
                } else {
                    String::new()
                };

                if bar_style == BarStyle::Lollipop {
                    let cx = left + half_bar_width;
                    c1.line(Line {
                        color: Some(point_color),
                        left: cx,
                        top: y_base,
                        right: cx,
                        bottom: y_end,
                        stroke_width: 2.0_f32.min(bar_width),
                        stroke_dash_array: None,
                        class: animation.map(|_| "bar-fade".to_string()),
                        style: anim_style.clone(),
                        ..Default::default()
                    });
                    self.render_bar_dot(
                        &mut c1,
                        cx,
                        y_end,
                        head_r,
                        point_color,
                        if tooltip { Some(tooltip_text) } else { None },
                        dataset,
                        anim_style,
                    );
                } else {
                    c1.rect(Rect {
                        fill,
                        left,
                        top: y_top,
                        width: bar_width,
                        height: bar_height,
                        rx: radius,
                        ry: radius,
                        class: bar_class_str.map(str::to_string),
                        style: anim_style,
                        // Native <title> for accessibility / screen readers.
                        title: if tooltip {
                            Some(tooltip_text.clone())
                        } else {
                            None
                        },
                        dataset,
                        color: None,
                        stroke_width: None,
                        ..Default::default()
                    });

                    // CSS hover tooltip: a hidden label drawn immediately
                    // after the bar, revealed via the adjacent-sibling rule
                    // `.ct-trigger:hover + .ct-tip`. Works in any browser.
                    if show_css_tip {
                        c1.text_unmeasured(Text {
                            text: tooltip_text,
                            class: Some("ct-tip".to_string()),
                            font_weight: self.tooltip.font.weight.clone(),
                            font_family: Some(self.font_family.clone()),
                            font_color: Some(tip_font_color),
                            font_size: Some(tip_font_size),
                            x: Some(left + half_bar_width),
                            y: Some(y_top),
                            dy: Some(-6.0),
                            text_anchor: Some("middle".to_string()),
                            ..Default::default()
                        });
                    }
                }

                // Update stack accumulator after rendering this bar segment.
                if let Some(aidx) = acc_idx {
                    let acc = &mut stack_acc[aidx][actual_i];
                    if value >= 0.0 {
                        acc.0 += value;
                    } else {
                        acc.1 += value;
                    }
                }

                if series.label_show {
                    // A label stands above the end of its bar, or in the
                    // middle of it (it is written 8 above its point). On an
                    // inverse axis the bar hangs down from its base, and the
                    // label goes below its end instead of into it.
                    let label_y = if bar_style == BarStyle::Lollipop {
                        if y_end > y_base {
                            y_end + label_font_size + 12.0 + head_r
                        } else {
                            y_end - head_r
                        }
                    } else if label_inside {
                        y_top + bar_height / 2.0 + label_font_size * 0.35 + 8.0
                    } else if y_axis_values.inverse && value >= 0.0 {
                        y_end + label_font_size + 12.0
                    } else {
                        y_end
                    };
                    series_labels.push(SeriesLabel {
                        point: (left + half_bar_width, label_y).into(),
                        text: label,
                    });
                }
            }
            if series.label_show {
                series_labels_list.push(series_labels);
            }
        }
        // The error bars, over every bar, in a color that shows on them.
        let cap = (bar_width / 4.0).clamp(2.0, 6.0);
        self.render_bar_error_bars(&mut c1, &error_bars, cap);
        series_labels_list
    }
    /// Renders the line widget for canvas, returning the collected series
    /// labels and any line entrance-animation CSS rules.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render_line(
        &self,
        c: Canvas,
        series_list: &[&Series],
        y_axis_values_list: &[&AxisValues],
        max_height: f32,
        axis_height: f32,
        series_data_count: usize,
        x_scale: Option<&ContinuousX>,
        animation: Option<&AnimationConfig>,
        tooltip: bool,
    ) -> (Vec<Vec<SeriesLabel>>, String) {
        if series_list.is_empty() {
            return (vec![], String::new());
        }
        let mut c1 = c;
        let mut line_anim = LineAnimState::default();
        let x_boundary_gap = self.x_axis.boundary_gap.unwrap_or(true);
        let split_unit_offset = if !x_boundary_gap { 1.0_f32 } else { 0.0_f32 };
        // A single point without boundary gap would give 0 units (inf width).
        let split_unit_count = (series_data_count as f32 - split_unit_offset).max(1.0);
        let unit_width = c1.width() / split_unit_count;
        let label_series_count = series_list.iter().filter(|s| s.label_show).count();
        let mut series_labels_list = Vec::with_capacity(label_series_count);
        let tip_font_color = self.tooltip_font_color(self.series.label.font.color);
        let tip_font_size = self.tooltip_font_size(self.series.label.font.size);

        // Bands first, so every line is drawn over every band. A point with
        // a missing bound (or no place on the x axis) ends a stretch of band.
        let mut band_tips: Vec<BandTip> = vec![];
        for (index, series) in series_list.iter().enumerate() {
            let Some(band) = &series.band else {
                continue;
            };
            let y_axis_values = if series.y_axis_index >= y_axis_values_list.len() {
                y_axis_values_list[0]
            } else {
                y_axis_values_list[series.y_axis_index]
            };
            let color = get_color(&self.series.colors, series.index.unwrap_or(index))
                .with_alpha(BAND_ALPHA);
            let smooth = series.step.is_none() && series.smooth.unwrap_or(self.series.smooth);
            let (mut top, mut bottom): (Vec<Point>, Vec<Point>) = (
                Vec::with_capacity(band.len()),
                Vec::with_capacity(band.len()),
            );
            for i in 0..=band.len() {
                let slot = match x_scale {
                    Some(_) => self.x_slot(series, i),
                    None => i.saturating_add(series.start_index),
                };
                let x = if slot >= series_data_count {
                    None
                } else {
                    match x_scale {
                        Some(scale) => self.x_value(series, slot).map(|v| scale.px(v)),
                        None if x_boundary_gap => Some(unit_width * slot as f32 + unit_width / 2.0),
                        None => Some(unit_width * slot as f32),
                    }
                };
                if let (Some((lower, upper)), Some(x)) = (band.bounds(i), x) {
                    let top_y = y_axis_values.get_offset_height(upper, max_height);
                    let bottom_y = y_axis_values.get_offset_height(lower, max_height);
                    top.push((x, top_y).into());
                    bottom.push((x, bottom_y).into());
                    // Where the line has a point its tooltip tells the bounds;
                    // elsewhere the band needs a hover target of its own.
                    let has_point = matches!(
                        series.data.get(i),
                        Some(Some(v)) if v.is_finite() && *v != NIL_VALUE
                    );
                    if tooltip && !has_point {
                        band_tips.push(BandTip {
                            series: index,
                            slot,
                            x,
                            top: top_y,
                            bottom: bottom_y,
                            lower,
                            upper,
                        });
                    }
                    continue;
                }
                // End of a stretch (the index past the last point always is).
                let (top, bottom) = (std::mem::take(&mut top), std::mem::take(&mut bottom));
                if top.len() < 2 {
                    continue;
                }
                let dataset = vec![("series".to_string(), series.name.clone())];
                if smooth {
                    c1.monotone_smooth_band(SmoothBand {
                        top,
                        bottom,
                        fill: Some(color),
                        class: Some("ct-band".to_string()),
                        dataset,
                        ..Default::default()
                    });
                } else {
                    // The band of a stepped line steps along with it.
                    let (mut points, bottom) = match series.step {
                        Some(step) => (step_points(&top, step), step_points(&bottom, step)),
                        None => (top, bottom),
                    };
                    points.extend(bottom.into_iter().rev());
                    c1.polygon(Polygon {
                        fill: Some(color),
                        points,
                        class: Some("ct-band".to_string()),
                        dataset,
                        ..Default::default()
                    });
                }
            }
        }

        // Stack accumulators for line series: (stack_name, y_axis_index) -> Vec<f32>
        // of cumulative data values per x-position (data space, not pixel space).
        let mut stack_acc: Vec<(&str, usize, Vec<f32>)> = vec![];

        for (index, series) in series_list.iter().enumerate() {
            let y_axis_values = if series.y_axis_index >= y_axis_values_list.len() {
                y_axis_values_list[0]
            } else {
                y_axis_values_list[series.y_axis_index]
            };

            // Previous stack totals, updated in place. A non-stacked series
            // reads a base of 0 and allocates nothing.
            let acc_idx = series.stack.as_deref().map(|key| {
                if let Some(pos) = stack_acc
                    .iter()
                    .position(|&(k, axis, _)| k == key && axis == series.y_axis_index)
                {
                    pos
                } else {
                    stack_acc.push((key, series.y_axis_index, vec![0.0_f32; series_data_count]));
                    stack_acc.len() - 1
                }
            });
            let is_stacked = acc_idx.is_some();

            let n_pts = series.data.len();
            let mut points: Vec<Point> = Vec::with_capacity(n_pts);
            // For stacked fills: the "floor" points of the previous stack level.
            let mut floor_points: Vec<Point> = if is_stacked {
                Vec::with_capacity(n_pts)
            } else {
                Vec::new()
            };
            let mut points_list: Vec<Vec<Point>> = Vec::with_capacity(1);
            let mut floor_points_list: Vec<Vec<Point>> = if is_stacked {
                Vec::with_capacity(1)
            } else {
                Vec::new()
            };
            // Labels and hit targets are only built when something displays them.
            let track_points = series.label_show || tooltip || !series.mark_points.is_empty();
            let format_every_label = series.label_show || tooltip;
            let mut series_labels = if track_points {
                Vec::with_capacity(n_pts)
            } else {
                Vec::new()
            };
            let mut point_datasets = if tooltip {
                Vec::with_capacity(n_pts)
            } else {
                Vec::new()
            };
            // `(x, low end, high end)` of the error bars of the points.
            let mut error_bars: Vec<(f32, f32, f32)> = if series.error_bar.is_some() {
                Vec::with_capacity(n_pts)
            } else {
                Vec::new()
            };
            let has_bounds = series.band.is_some() || series.error_bar.is_some();

            let mut max_value = f32::MIN;
            let mut min_value = f32::MAX;
            let mut max_index = 0;
            let mut min_index = 0;
            let mut max_actual_i = 0;
            let mut min_actual_i = 0;
            let mut max_raw = 0.0_f32;
            let mut min_raw = 0.0_f32;
            // The points that are marked by their index: for each its
            // index, where it is among the labels, and what its label is
            // made of.
            let marked: Vec<usize> = if series.mark_points.is_empty() {
                Vec::new()
            } else {
                series
                    .mark_points
                    .iter()
                    .filter_map(|mark_point| match mark_point.category {
                        MarkPointCategory::Index(index) => Some(index),
                        _ => None,
                    })
                    .collect()
            };
            let mut indexed: Vec<(usize, usize, usize, f32)> = vec![];

            for (i, value) in series.iter_values().enumerate() {
                let actual_i = match x_scale {
                    Some(_) => self.x_slot(series, i),
                    None => i.saturating_add(series.start_index),
                };
                // On a continuous axis the point sits at its x value; one
                // without an x value breaks the line like a missing point.
                let continuous_x = x_scale.map(|scale| {
                    self.x_value(series, actual_i)
                        .map(|x_value| scale.px(x_value))
                });
                if value == NIL_VALUE || continuous_x == Some(None) {
                    if !points.is_empty() {
                        points_list.push(std::mem::take(&mut points));
                        floor_points_list.push(std::mem::take(&mut floor_points));
                    }
                    continue;
                }
                if actual_i >= series_data_count {
                    continue;
                }

                let base_acc = match acc_idx {
                    Some(idx) => stack_acc[idx].2[actual_i],
                    None => 0.0,
                };
                let effective_value = base_acc + value;

                // Index into `series_labels` (which skips missing points), not
                // the raw data index, so a mark point lands on the right label.
                if track_points {
                    if effective_value > max_value {
                        max_value = effective_value;
                        max_index = series_labels.len();
                        max_actual_i = actual_i;
                        max_raw = value;
                    }
                    if effective_value < min_value {
                        min_value = effective_value;
                        min_index = series_labels.len();
                        min_actual_i = actual_i;
                        min_raw = value;
                    }
                    if !marked.is_empty() && marked.contains(&i) {
                        indexed.push((i, series_labels.len(), actual_i, value));
                    }
                }

                let x = match continuous_x.flatten() {
                    Some(x) => x,
                    None => {
                        let mut x = unit_width * actual_i as f32;
                        if x_boundary_gap {
                            x += unit_width / 2.0;
                        }
                        x
                    }
                };
                let y = y_axis_values.get_offset_height(effective_value, max_height);
                points.push((x, y).into());
                if let Some((lower, upper)) = series.error_bar.as_ref().and_then(|e| e.bounds(i)) {
                    error_bars.push((
                        x,
                        y_axis_values.get_offset_height(lower, max_height),
                        y_axis_values.get_offset_height(upper, max_height),
                    ));
                }

                // Floor points for stacked area fill (previous cumulative level).
                if is_stacked {
                    let floor_y = y_axis_values.get_offset_height(base_acc, max_height);
                    floor_points.push((x, floor_y).into());
                }

                if let Some(idx) = acc_idx {
                    stack_acc[idx].2[actual_i] = effective_value;
                }

                if track_points {
                    let text = if format_every_label {
                        self.format_series_label(series, actual_i, value)
                    } else {
                        String::new()
                    };
                    series_labels.push(SeriesLabel {
                        point: (x, y).into(),
                        text,
                    });
                    if tooltip {
                        let mut dataset = self.point_dataset(series, actual_i, value);
                        // A point inside a band, or with an error bar, also
                        // tells its bounds.
                        let range = if has_bounds {
                            [&series.band, &series.error_bar]
                                .into_iter()
                                .flatten()
                                .find_map(|b| b.bounds(i))
                                .map(|(lower, upper)| {
                                    let (lower, upper) = (format_float(lower), format_float(upper));
                                    dataset.push(("lower".to_string(), lower.clone()));
                                    dataset.push(("upper".to_string(), upper.clone()));
                                    format!(" ({lower} – {upper})")
                                })
                        } else {
                            None
                        };
                        point_datasets.push((dataset, range));
                    }
                }
            }

            if !points.is_empty() {
                points_list.push(points);
                floor_points_list.push(floor_points);
            }

            // Mark points only need the labels of the points they are on,
            // not one per point.
            if track_points && !format_every_label {
                if let Some(label) = series_labels.get_mut(max_index) {
                    label.text = self.format_series_label(series, max_actual_i, max_raw);
                }
                if min_index != max_index
                    && let Some(label) = series_labels.get_mut(min_index)
                {
                    label.text = self.format_series_label(series, min_actual_i, min_raw);
                }
                for (_, label_index, actual_i, raw) in indexed.iter() {
                    if let Some(label) = series_labels.get_mut(*label_index)
                        && label.text.is_empty()
                    {
                        label.text = self.format_series_label(series, *actual_i, *raw);
                    }
                }
            }

            if series.label_show {
                if tooltip || !series.mark_points.is_empty() {
                    series_labels_list.push(series_labels.clone());
                } else {
                    series_labels_list.push(std::mem::take(&mut series_labels));
                }
            }

            let color = get_color(&self.series.colors, series.index.unwrap_or(index));
            let fill_color = color.with_alpha(self.fill_alpha(100));
            let fill: Fill = fill_color.into();
            let series_fill = series.fill.unwrap_or(self.series.fill);
            // The area of a line reaches down to the start of its axis,
            // which is at the top when the axis is inverse.
            let fill_bottom = if y_axis_values.inverse {
                0.0
            } else {
                axis_height
            };
            // Steps have corners: a stepped line is never smooth.
            let step = series.step;
            let series_smooth = step.is_none() && series.smooth.unwrap_or(self.series.smooth);
            let mut symbol = series.symbol.clone().or_else(|| self.series.symbol.clone());

            let seg_count = points_list.len();
            for (seg_idx, (points, floor)) in
                points_list.into_iter().zip(floor_points_list).enumerate()
            {
                // Fill first, then stroke. The stacked-area polygon is
                // identical for smooth and straight lines, so it lives in
                // one place; only the non-stacked fill and the stroke
                // itself differ by `series.smooth`. The stroke takes ownership
                // of `points`; the fill clones only when it is also drawn.
                // The outline of the area: the line itself, or its steps.
                let outline = |points: &[Point]| match step {
                    Some(step) => step_points(points, step),
                    None => points.to_vec(),
                };
                if series_fill {
                    if is_stacked {
                        // Area between the current and previous stack
                        // level: top points forward + floor reversed.
                        let mut poly = outline(&points);
                        let mut rev_floor = outline(&floor);
                        rev_floor.reverse();
                        poly.extend(rev_floor);
                        if animation.is_some() {
                            line_anim.mark_fill();
                        }
                        c1.polygon(Polygon {
                            fill: Some(fill_color),
                            points: poly,
                            class: animation.map(|_| "line-fill-anim".to_string()),
                            style: animation.map(|a| a.delay_style(index)),
                            ..Default::default()
                        });
                    } else {
                        if let Some(anim) = animation {
                            line_anim.mark_fill();
                            c1.push_group_open(
                                Some("line-fill-anim".to_string()),
                                Some(anim.delay_style(index)),
                                None,
                            );
                        }
                        if series_smooth {
                            c1.monotone_smooth_line_fill(SmoothLineFill {
                                fill,
                                points: points.clone(),
                                bottom: fill_bottom,
                            });
                        } else {
                            c1.straight_line_fill(StraightLineFill {
                                fill,
                                points: outline(&points),
                                bottom: fill_bottom,
                                ..Default::default()
                            });
                        }
                        if animation.is_some() {
                            c1.push_group_close();
                        }
                    }
                }
                let (line_class, line_style) = if let Some(anim) = animation {
                    let dashed = series.stroke_dash_array.is_some();
                    if !series_smooth
                        && !dashed
                        && let Some(step) = step
                    {
                        let stepped = step_points(&points, step);
                        line_anim.next_segment(anim, index, &stepped, false, true, false)
                    } else {
                        line_anim.next_segment(anim, index, &points, series_smooth, true, dashed)
                    }
                } else {
                    (None, None)
                };
                let seg_symbol = if seg_idx + 1 == seg_count {
                    symbol.take()
                } else {
                    symbol.clone()
                };
                if series_smooth {
                    c1.monotone_smooth_line(SmoothLine {
                        points,
                        color: Some(color),
                        stroke_width: self.series.stroke_width,
                        symbol: seg_symbol,
                        stroke_dash_array: series.stroke_dash_array.clone(),
                        class: line_class,
                        style: line_style,
                        ..Default::default()
                    });
                } else {
                    c1.straight_line(StraightLine {
                        points,
                        color: Some(color),
                        stroke_width: self.series.stroke_width,
                        symbol: seg_symbol,
                        stroke_dash_array: series.stroke_dash_array.clone(),
                        class: line_class,
                        style: line_style,
                        step,
                        ..Default::default()
                    });
                }
            }

            // The error bars of the points, over the line, in its color.
            let error_bar_width = SeriesBand::error_bar_width(series.error_bar.as_ref());
            for (x, low, high) in error_bars {
                render_error_bar(&mut c1, x, (low, high), 4.0, (color, error_bar_width));
            }

            // Transparent hit-circles at each data point (the line's own
            // symbols are batch-drawn). Each carries a native <title>
            // (accessibility) and the `ct-trigger` class, immediately
            // followed by a hidden `.ct-tip` label revealed on hover.
            if tooltip {
                let show_css_tip = !self.tooltip.title_only;
                let hit_class = show_css_tip.then(|| "ct-trigger".to_string());
                let hit_r = self.series.stroke_width.max(2.0) + 2.0;
                for (label, (dataset, range)) in series_labels.iter().zip(point_datasets) {
                    let text = format!(
                        "{}: {}{}",
                        series.name,
                        label.text,
                        range.as_deref().unwrap_or("")
                    );
                    c1.circle(Circle {
                        cx: label.point.x,
                        cy: label.point.y,
                        r: hit_r,
                        fill: Some(Color::transparent()),
                        title: Some(text.clone()),
                        class: hit_class.clone(),
                        dataset,
                        ..Default::default()
                    });
                    if show_css_tip {
                        c1.text_unmeasured(Text {
                            text,
                            class: Some("ct-tip".to_string()),
                            font_weight: self.tooltip.font.weight.clone(),
                            font_family: Some(self.font_family.clone()),
                            font_color: Some(tip_font_color),
                            font_size: Some(tip_font_size),
                            x: Some(label.point.x),
                            y: Some(label.point.y),
                            dy: Some(-8.0),
                            text_anchor: Some("middle".to_string()),
                            ..Default::default()
                        });
                    }
                }
                // The band points without a line point: a transparent strip
                // across the band, as wide as the hit-circles above.
                for tip in band_tips.iter().filter(|tip| tip.series == index) {
                    let (lower, upper) = (format_float(tip.lower), format_float(tip.upper));
                    let text = format!("{}: {lower} – {upper}", series.name);
                    let mut dataset = Vec::with_capacity(4);
                    dataset.push(("series".to_string(), series.name.clone()));
                    if let Some(category) = self.x_label(series, tip.slot) {
                        dataset.push(("category".to_string(), category.into_owned()));
                    }
                    dataset.push(("lower".to_string(), lower));
                    dataset.push(("upper".to_string(), upper));
                    c1.rect(Rect {
                        fill: Some(Color::transparent().into()),
                        left: tip.x - hit_r,
                        top: tip.top,
                        width: hit_r * 2.0,
                        height: (tip.bottom - tip.top).max(1.0),
                        title: Some(text.clone()),
                        class: hit_class.clone(),
                        // Nothing is painted, so ask for the hover anyway.
                        style: Some("pointer-events:all".to_string()),
                        dataset,
                        ..Default::default()
                    });
                    if show_css_tip {
                        c1.text_unmeasured(Text {
                            text,
                            class: Some("ct-tip".to_string()),
                            font_weight: self.tooltip.font.weight.clone(),
                            font_family: Some(self.font_family.clone()),
                            font_color: Some(tip_font_color),
                            font_size: Some(tip_font_size),
                            x: Some(tip.x),
                            y: Some(tip.top),
                            dy: Some(-8.0),
                            text_anchor: Some("middle".to_string()),
                            ..Default::default()
                        });
                    }
                }
            }

            // One marker for a point, however often it is asked for.
            let mut marked_labels: Vec<usize> = vec![];
            for mark_point in series.mark_points.iter() {
                let mp_index = match mark_point.category {
                    MarkPointCategory::Max => Some(max_index),
                    MarkPointCategory::Min => Some(min_index),
                    MarkPointCategory::Index(index) => indexed
                        .iter()
                        .find(|(i, ..)| *i == index)
                        .map(|(_, label_index, ..)| *label_index),
                };
                let Some(mp_index) = mp_index.filter(|index| !marked_labels.contains(index)) else {
                    continue;
                };
                marked_labels.push(mp_index);
                if let Some(label) = series_labels.get(mp_index) {
                    // As large as the value in it needs, its tip above the
                    // point.
                    let r = self.mark_point_radius(&label.text);
                    let y = label.point.y - r * 1.5 - MARK_POINT_GAP;
                    c1.bubble(Bubble {
                        x: label.point.x,
                        y,
                        r,
                        fill: color,
                    });
                    // In the middle of it, in white on a dark marker and in
                    // a dark grey on a light one.
                    let font_color = if color.is_light() {
                        "#464646".into()
                    } else {
                        Color::white()
                    };
                    c1.text(Text {
                        text: label.text.clone(),
                        font_color: Some(font_color),
                        font_family: Some(self.font_family.clone()),
                        font_size: Some(self.series.label.font.size),
                        font_weight: self.series.label.font.weight.clone(),
                        x: Some(label.point.x),
                        y: Some(y),
                        text_anchor: Some("middle".to_string()),
                        dominant_baseline: Some("central".to_string()),
                        ..Default::default()
                    });
                }
            }
        }
        (series_labels_list, line_anim.finish(animation))
    }
}

/// Accumulates per-segment arc-length stroke-draw and area/dash fade CSS for
/// line series without emitting static `stroke-dasharray` / `opacity: 0`
/// declarations outside `@keyframes`.
#[derive(Default)]
pub(crate) struct LineAnimState {
    css: String,
    seg_k: usize,
    has_fade: bool,
    has_fill: bool,
}

impl LineAnimState {
    pub(crate) fn next_segment(
        &mut self,
        anim: &AnimationConfig,
        series_idx: usize,
        points: &[Point],
        smooth: bool,
        monotone_y: bool,
        dashed: bool,
    ) -> (Option<String>, Option<String>) {
        if dashed {
            self.has_fade = true;
            return (
                Some("line-fade".to_string()),
                Some(anim.delay_style(series_idx)),
            );
        }
        let arc_len = if smooth {
            smooth_path_length(points, false, monotone_y)
        } else {
            straight_path_length(points, false)
        };
        let len = (arc_len.ceil() as u32).max(1);
        let k = self.seg_k;
        self.seg_k += 1;
        let delay = anim.stagger_delay_ms(series_idx);
        if !self.css.is_empty() {
            self.css.push(' ');
        }
        self.css.push_str(&format!(
            "@keyframes line-draw-{k}{{from{{stroke-dasharray:{len};stroke-dashoffset:{len}}}to{{stroke-dasharray:{len};stroke-dashoffset:0}}}} \
             .line-anim-{k}{{animation:line-draw-{k} {}ms {} {}ms backwards}}",
            anim.duration,
            anim.safe_easing(),
            delay
        ));
        (Some(format!("line-anim-{k}")), None)
    }

    pub(crate) fn mark_fill(&mut self) {
        self.has_fill = true;
    }

    pub(crate) fn finish(mut self, anim: Option<&AnimationConfig>) -> String {
        if let Some(anim) = anim {
            let easing = anim.safe_easing();
            if self.has_fade || self.has_fill {
                if !self.css.is_empty() {
                    self.css.push(' ');
                }
                self.css
                    .push_str("@keyframes line-fade{from{opacity:0}to{opacity:1}}");
            }
            if self.has_fade {
                self.css.push_str(&format!(
                    " .line-fade{{animation:line-fade {}ms {} both}}",
                    anim.duration, easing
                ));
            }
            if self.has_fill {
                self.css.push_str(&format!(
                    " .line-fill-anim{{animation:line-fade {}ms {} both}}",
                    anim.duration, easing
                ));
            }
        }
        self.css
    }
}

fn segment_y_span_over_x(p0: Point, p1: Point, rx0: f32, rx1: f32) -> Option<(f32, f32)> {
    if p0.x.max(p1.x) < rx0 || p0.x.min(p1.x) > rx1 {
        return None;
    }
    let dx = p1.x - p0.x;
    if dx.abs() <= 1e-4 {
        return Some((p0.y.min(p1.y), p0.y.max(p1.y)));
    }
    let ta = ((rx0 - p0.x) / dx).clamp(0.0, 1.0);
    let tb = ((rx1 - p0.x) / dx).clamp(0.0, 1.0);
    let (t0, t1) = if ta <= tb { (ta, tb) } else { (tb, ta) };
    let y0 = p0.y + (p1.y - p0.y) * t0;
    let y1 = p0.y + (p1.y - p0.y) * t1;
    Some((y0.min(y1), y0.max(y1)))
}

fn subtract_intervals(base: &[(f32, f32)], blockers: &[(f32, f32)]) -> Vec<(f32, f32)> {
    let mut cur = base.to_vec();
    for &(blo, bhi) in blockers {
        if bhi <= blo {
            continue;
        }
        let mut next = Vec::with_capacity(cur.len() + 1);
        for (alo, ahi) in cur {
            if bhi <= alo || blo >= ahi {
                next.push((alo, ahi));
            } else {
                if blo > alo + 0.05 {
                    next.push((alo, blo));
                }
                if bhi < ahi - 0.05 {
                    next.push((bhi, ahi));
                }
            }
        }
        cur = next;
    }
    cur
}

fn intervals_contain(intervals: &[(f32, f32)], y: f32) -> bool {
    intervals
        .iter()
        .any(|&(lo, hi)| y >= lo - 0.05 && y <= hi + 0.05)
}

fn nearest_in_intervals(intervals: &[(f32, f32)], target: f32) -> Option<f32> {
    intervals
        .iter()
        .map(|&(lo, hi)| target.clamp(lo, hi))
        .min_by(|a, b| (a - target).abs().total_cmp(&(b - target).abs()))
}

fn resolve_inside_left_slots(
    ys: &mut [(usize, f32)],
    safe_sets: &[&[(f32, f32)]],
    pt_ys: &[f32],
    target_ys: &[f32],
    min_step: f32,
    in_top: f32,
    in_bottom: f32,
) {
    let n = ys.len();
    let count_violations = |cand: &[(usize, f32)]| -> (usize, f32) {
        let mut sorted = cand.to_vec();
        sorted.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
        let mut viol = 0usize;
        for (k, &(idx, y)) in sorted.iter().enumerate() {
            if !safe_sets[idx].is_empty() && !intervals_contain(safe_sets[idx], y) {
                viol += 1;
            }
            if k > 0 && sorted[k].1 - sorted[k - 1].1 < min_step - 0.5 {
                viol += 1;
            }
        }
        let dist: f32 = sorted.iter().map(|&(idx, y)| (y - pt_ys[idx]).abs()).sum();
        (viol, dist)
    };

    if count_violations(ys).0 == 0 {
        return;
    }

    // Tier 1: Preserve vertical ordering by packing collided clusters upward or downward out of
    // whichever segment band `relax_end_labels` pushed them into.
    let mut best = ys.to_vec();
    let mut best_score = count_violations(&best);

    for _ in 0..n * 2 {
        let mut cur = best.clone();
        cur.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
        let Some(bad_pos) = cur.iter().position(|&(idx, y)| {
            !safe_sets[idx].is_empty() && !intervals_contain(safe_sets[idx], y)
        }) else {
            break;
        };
        let bad_idx = cur[bad_pos].0;
        let bad_y = cur[bad_pos].1;
        let up_edge = safe_sets[bad_idx]
            .iter()
            .filter(|&&(_, hi)| hi < bad_y)
            .map(|&(_, hi)| hi)
            .next_back();
        let down_edge = safe_sets[bad_idx]
            .iter()
            .filter(|&&(lo, _)| lo > bad_y)
            .map(|&(lo, _)| lo)
            .next();

        let mut improved = false;
        if let Some(edge) = up_edge {
            let mut trial = cur.clone();
            trial[bad_pos].1 = edge.clamp(in_top, in_bottom);
            for m in (0..bad_pos).rev() {
                trial[m].1 = trial[m].1.min(trial[m + 1].1 - min_step).max(in_top);
            }
            for m in (bad_pos + 1)..n {
                trial[m].1 = trial[m].1.max(trial[m - 1].1 + min_step).min(in_bottom);
            }
            let sc = count_violations(&trial);
            if sc < best_score {
                best = trial;
                best_score = sc;
                improved = true;
            }
        }
        if let Some(edge) = down_edge {
            let mut trial = cur;
            trial[bad_pos].1 = edge.clamp(in_top, in_bottom);
            for m in (bad_pos + 1)..n {
                trial[m].1 = trial[m].1.max(trial[m - 1].1 + min_step).min(in_bottom);
            }
            for m in (0..bad_pos).rev() {
                trial[m].1 = trial[m].1.min(trial[m + 1].1 - min_step).max(in_top);
            }
            let sc = count_violations(&trial);
            if sc < best_score {
                best = trial;
                best_score = sc;
                improved = true;
            }
        }
        if !improved || best_score.0 == 0 {
            break;
        }
    }

    // Tier 2: If preserving order still hits another line or runs out of one side's space,
    // allow re-ordering into non-intersecting vertical slots (most constrained labels first).
    if best_score.0 > 0 {
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by(|&a, &b| {
            let span_a: f32 = safe_sets[a].iter().map(|&(l, h)| h - l).sum();
            let span_b: f32 = safe_sets[b].iter().map(|&(l, h)| h - l).sum();
            span_a
                .total_cmp(&span_b)
                .then_with(|| pt_ys[a].total_cmp(&pt_ys[b]))
                .then_with(|| a.cmp(&b))
        });
        let mut greedy: Vec<(usize, f32)> = Vec::with_capacity(n);
        for idx in order {
            let blockers: Vec<(f32, f32)> = greedy
                .iter()
                .map(|&(_, py)| (py - min_step, py + min_step))
                .collect();
            let base: Vec<(f32, f32)> = if safe_sets[idx].is_empty() {
                vec![(in_top, in_bottom)]
            } else {
                safe_sets[idx].to_vec()
            };
            let free = subtract_intervals(&base, &blockers);
            let chosen = nearest_in_intervals(&free, target_ys[idx])
                .or_else(|| {
                    let any_free = subtract_intervals(&[(in_top, in_bottom)], &blockers);
                    nearest_in_intervals(&any_free, target_ys[idx])
                })
                .unwrap_or_else(|| target_ys[idx].clamp(in_top, in_bottom));
            greedy.push((idx, chosen));
        }
        if count_violations(&greedy) < best_score {
            best = greedy;
        }
    }

    ys.copy_from_slice(&best);
}

fn relax_end_labels(ys: &mut [(usize, f32)], min_step: f32, top_bound: f32, bottom_bound: f32) {
    if ys.len() <= 1 {
        return;
    }
    let bottom = bottom_bound.max(top_bound);
    ys.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
    for item in ys.iter_mut() {
        item.1 = item.1.clamp(top_bound, bottom);
    }
    for _ in 0..16 {
        let mut moved = false;
        for m in 1..ys.len() {
            if ys[m].1 < ys[m - 1].1 + min_step {
                let mid = 0.5 * (ys[m - 1].1 + ys[m].1);
                ys[m - 1].1 = mid - 0.5 * min_step;
                ys[m].1 = mid + 0.5 * min_step;
                moved = true;
            }
        }
        if ys[0].1 < top_bound {
            ys[0].1 = top_bound;
            for m in 1..ys.len() {
                let floor = ys[m - 1].1 + min_step;
                if ys[m].1 < floor {
                    ys[m].1 = floor;
                }
            }
            moved = true;
        }
        let last = ys.len() - 1;
        if ys[last].1 > bottom {
            ys[last].1 = bottom;
            for m in (0..last).rev() {
                let ceil = ys[m + 1].1 - min_step;
                if ys[m].1 > ceil {
                    ys[m].1 = ceil;
                }
            }
            moved = true;
        }
        if !moved {
            break;
        }
    }
}

/// Returns `true` if `url` uses a safe scheme (`http:`, `https:`, `mailto:`) or
/// is a relative URL without an explicit scheme. Rejects `javascript:`, `data:`,
/// `vbscript:`, control characters, etc.
#[allow(dead_code)]
pub(crate) fn is_safe_link_url(url: &str) -> bool {
    let s = url.trim();
    if s.is_empty() || s.chars().any(char::is_control) {
        return false;
    }
    let lower = s.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:")
    {
        return true;
    }
    if s.starts_with('/') || s.starts_with("./") || s.starts_with("../") || s.starts_with('#') {
        return true;
    }
    // Any `:` before the first `/`, `?`, or `#` denotes a URL scheme.
    let prefix = s.split(['/', '?', '#']).next().unwrap_or(s);
    !prefix.contains(':')
}

/// Populates a [`TitleConfig`] from prefixed keys (`title_*` or `sub_title_*`)
/// in a parsed JSON chart payload.
#[allow(dead_code)]
pub(crate) fn apply_title_json(value: &serde_json::Value, prefix: &str, target: &mut TitleConfig) {
    if let Some(t) = get_string_from_value(value, &format!("{prefix}_text")) {
        target.text = t;
    }
    if let Some(v) = get_f32_from_value(value, &format!("{prefix}_font_size")) {
        target.font.size = v;
    }
    if let Some(v) = get_color_from_value(value, &format!("{prefix}_font_color")) {
        target.font.color = v;
    }
    if let Some(v) = get_string_from_value(value, &format!("{prefix}_font_weight")) {
        target.font.weight = Some(v);
    }
    if let Some(v) = get_margin_from_value(value, &format!("{prefix}_margin")) {
        target.margin = Some(v);
    }
    if let Some(v) = get_align_from_value(value, &format!("{prefix}_align")) {
        target.align = v;
    }
    if let Some(v) = get_f32_from_value(value, &format!("{prefix}_height")) {
        target.height = v;
    }
}

pub(crate) fn apply_legend_json(value: &serde_json::Value, target: &mut LegendConfig) {
    if let Some(v) = get_f32_from_value(value, "legend_font_size") {
        target.font.size = v;
    }
    if let Some(v) = get_color_from_value(value, "legend_font_color") {
        target.font.color = v;
    }
    if let Some(v) = get_string_from_value(value, "legend_font_weight") {
        target.font.weight = Some(v);
    }
    if let Some(v) = get_align_from_value(value, "legend_align") {
        target.align = v;
    }
    if let Some(v) = get_margin_from_value(value, "legend_margin") {
        target.margin = Some(v);
    }
    if let Some(v) = get_legend_category_from_value(value, "legend_category") {
        target.category = v;
    }
    if let Some(v) = get_bool_from_value(value, "legend_show") {
        target.show = Some(v);
    }
    if let Some(v) = get_position_from_value(value, "legend_position") {
        target.position = Some(v);
    }
}

pub(crate) fn apply_x_axis_theme_json(value: &serde_json::Value, target: &mut XAxisConfig) -> bool {
    if let Some(v) = get_f32_from_value(value, "x_axis_height") {
        target.height = v;
    }
    if let Some(v) = get_color_from_value(value, "x_axis_stroke_color") {
        target.stroke_color = v;
    }
    if let Some(v) = get_f32_from_value(value, "x_axis_stroke_width") {
        target.stroke_width = Some(v);
    }
    if let Some(v) = get_f32_from_value(value, "x_axis_font_size") {
        target.font.size = v;
    }
    if let Some(v) = get_color_from_value(value, "x_axis_font_color") {
        target.font.color = v;
    }
    if let Some(v) = get_string_from_value(value, "x_axis_font_weight") {
        target.font.weight = Some(v);
    }
    if let Some(v) = get_f32_from_value(value, "x_axis_name_gap") {
        target.name_gap = v;
    }
    if let Some(v) = get_f32_from_value(value, "x_axis_name_rotate") {
        target.name_rotate = v;
    }
    if let Some(v) = get_margin_from_value(value, "x_axis_margin") {
        target.margin = Some(v);
    }
    if let Some(v) = get_bool_from_value(value, "x_boundary_gap") {
        target.boundary_gap = Some(v);
    }
    if let Some(overflow) = get_string_from_value(value, "x_axis_label_overflow") {
        target.label_overflow = match overflow.to_lowercase().as_str() {
            "rotate" => AxisLabelOverflow::Rotate,
            "ellipsis" => AxisLabelOverflow::Ellipsis,
            _ => AxisLabelOverflow::Thin,
        };
    }
    if let Some(kind) = get_string_from_value(value, "x_axis_type") {
        target.kind = match kind.to_lowercase().as_str() {
            "value" => AxisType::Value,
            "time" => AxisType::Time,
            _ => AxisType::Category,
        };
    }
    let mut has_time_strings = false;
    if let Some((v, has_time)) = value.get("x_axis_min").and_then(get_x_value) {
        target.min = Some(v);
        has_time_strings |= has_time;
    }
    if let Some((v, has_time)) = value.get("x_axis_max").and_then(get_x_value) {
        target.max = Some(v);
        has_time_strings |= has_time;
    }
    if has_time_strings && target.kind == AxisType::Category {
        target.kind = AxisType::Time;
    }
    if let Some(formatter) = get_string_from_value(value, "x_axis_formatter") {
        target.formatter = Some(formatter);
    }
    if let Some(offset) = get_f32_from_value(value, "x_axis_time_offset") {
        target.time_offset = offset as i32;
    }
    if let Some(title) = get_string_from_value(value, "x_axis_title") {
        target.title = title;
    }
    if let Some(hidden) = get_bool_from_value(value, "x_axis_hidden") {
        target.hidden = hidden;
    }
    has_time_strings
}

pub(crate) fn apply_grid_json(value: &serde_json::Value, target: &mut GridConfig) {
    if let Some(v) = get_color_from_value(value, "grid_stroke_color") {
        target.stroke_color = v;
    }
    if let Some(v) = get_f32_from_value(value, "grid_stroke_width") {
        target.stroke_width = v;
    }
    if let Some(v) = get_f32_from_value(value, "grid_left") {
        target.left = Some(v);
    }
    if let Some(v) = get_f32_from_value(value, "grid_right") {
        target.right = Some(v);
    }
    if let Some(v) = get_string_from_value(value, "grid_stroke_dash_array") {
        target.stroke_dash_array = Some(v);
    }
}

pub(crate) fn apply_series_json(value: &serde_json::Value, target: &mut SeriesConfig) {
    if let Some(v) = get_f32_from_value(value, "series_stroke_width") {
        target.stroke_width = v;
    }
    if let Some(v) = get_color_from_value(value, "series_label_font_color") {
        target.label.font.color = v;
    }
    if let Some(v) = get_f32_from_value(value, "series_label_font_size") {
        target.label.font.size = v;
    }
    if let Some(v) = get_string_from_value(value, "series_label_font_weight") {
        target.label.font.weight = Some(v);
    }
    if let Some(v) = get_string_from_value(value, "series_label_formatter") {
        target.label.formatter = v;
    }
    if let Some(v) = get_bool_from_value(value, "series_label_hide_overlap") {
        target.label.hide_overlap = v;
    }
    if let Some(v) = get_color_slice_from_value(value, "series_colors") {
        target.colors = v;
    }
    if let Some(v) = get_series_symbol_from_value(value, "series_symbol") {
        target.symbol = Some(v);
    }
    if let Some(v) = get_bool_from_value(value, "series_smooth") {
        target.smooth = v;
    }
    if let Some(v) = get_bool_from_value(value, "series_fill") {
        target.fill = v;
    }
    if let Some(v) = get_f32_from_value(value, "series_fill_opacity") {
        target.fill_opacity = Some(v);
    }
}

#[allow(dead_code)]
fn diagram_title_row_height(cfg: &TitleConfig, theme_cfg: &TitleConfig, min_height: f32) -> f32 {
    if cfg.height > 0.0 {
        cfg.height
    } else {
        theme_cfg.height.max(min_height)
    }
}

#[allow(dead_code)]
#[allow(clippy::too_many_arguments)]
fn draw_diagram_title_row(
    canvas: &mut Canvas,
    text: &str,
    cfg: &TitleConfig,
    theme_cfg: &TitleConfig,
    min_height: f32,
    font_family: &str,
    margin_left: f32,
    inner_w: f32,
    cursor_y: f32,
) -> f32 {
    let m = cfg.margin.unwrap_or_default();
    let size = if cfg.font.size > 0.0 {
        cfg.font.size
    } else {
        theme_cfg.font.size
    };
    let color = if !cfg.font.color.is_zero() {
        cfg.font.color
    } else {
        theme_cfg.font.color
    };
    let weight = cfg
        .font
        .weight
        .clone()
        .or_else(|| theme_cfg.font.weight.clone());
    let row_h = diagram_title_row_height(cfg, theme_cfg, min_height);
    let clipped = text_ellipsis(
        font_family,
        size,
        text,
        (inner_w - m.left - m.right).max(20.0),
    );
    let text_w = measure_text_width_family(font_family, size, &clipped)
        .map(|b| b.width())
        .unwrap_or_default();
    let align_x = match cfg.align {
        Align::Center => (inner_w - text_w) * 0.5,
        Align::Right => (inner_w - text_w).max(0.0),
        Align::Left => 0.0,
    };
    canvas.text_unmeasured(Text {
        text: clipped,
        font_family: Some(font_family.to_string()),
        font_size: Some(size),
        font_color: Some(color),
        font_weight: weight,
        x: Some(margin_left + m.left + align_x),
        y: Some(cursor_y + m.top + row_h * 0.5),
        dominant_baseline: Some("central".to_string()),
        ..Default::default()
    });
    cursor_y + m.top + row_h + m.bottom
}

/// Computes the vertical space occupied by the diagram title and subtitle.
#[allow(dead_code)]
pub(crate) fn compute_diagram_header_height(
    base: &ChartBase,
    title_text: Option<&str>,
    theme: &Theme,
) -> f32 {
    let mut h = 0.0_f32;
    if let Some(t) = title_text
        && !t.is_empty()
    {
        let m = base.title.margin.unwrap_or_default();
        h += m.top + diagram_title_row_height(&base.title, &theme.title, 30.0) + m.bottom;
    }
    if !base.sub_title.text.is_empty() {
        let m = base.sub_title.margin.unwrap_or_default();
        h += m.top + diagram_title_row_height(&base.sub_title, &theme.sub_title, 20.0) + m.bottom;
    }
    h
}

/// Renders the diagram title and subtitle header onto `canvas`.
#[allow(dead_code)]
pub(crate) fn draw_diagram_header(
    canvas: &mut Canvas,
    base: &ChartBase,
    font_family: &str,
    title_text: Option<&str>,
    theme: &Theme,
    content_w: f32,
) {
    let inner_w = (content_w - base.margin.left - base.margin.right).max(40.0);
    let mut cursor_y = base.margin.top;

    if let Some(t) = title_text
        && !t.is_empty()
    {
        cursor_y = draw_diagram_title_row(
            canvas,
            t,
            &base.title,
            &theme.title,
            30.0,
            font_family,
            base.margin.left,
            inner_w,
            cursor_y,
        );
    }

    if !base.sub_title.text.is_empty() {
        draw_diagram_title_row(
            canvas,
            &base.sub_title.text,
            &base.sub_title,
            &theme.sub_title,
            20.0,
            font_family,
            base.margin.left,
            inner_w,
            cursor_y,
        );
    }
}

/// Creates a diagram canvas with optional uniform/stretch `viewBox` scaling
/// and overlay texts.
#[allow(dead_code)]
pub(crate) fn create_scaled_diagram_canvas(
    base: &ChartBase,
    content_w: f32,
    content_h: f32,
) -> (Canvas, f32, f32) {
    let cw = content_w.max(1.0);
    let ch = content_h.max(1.0);
    let req_w = base.width;
    let req_h = base.height;

    let (out_w, out_h, view_box) = match (req_w > 0.0, req_h > 0.0) {
        (false, false) => (cw, ch, None),
        (true, false) => (req_w, (ch * (req_w / cw)).max(1.0), Some((cw, ch))),
        (false, true) => ((cw * (req_h / ch)).max(1.0), req_h, Some((cw, ch))),
        (true, true) => (req_w, req_h, Some((cw, ch))),
    };

    let mut canvas = Canvas::new_width_xy(out_w, out_h, base.x, base.y);
    canvas.compact = base.compact;
    canvas.text_as_paths = base.text_as_paths;
    canvas.sketch = base.sketch.clone();
    canvas.view_box = view_box;
    if !base.font_family.is_empty() {
        canvas.default_font_family = Some(std::rc::Rc::from(base.font_family.as_str()));
    }
    let texts: &[TextConfig] = &base.texts;
    if !texts.is_empty() {
        canvas.set_texts(overlay_texts(
            texts,
            &base.font_family,
            base.sub_title.font.color,
        ));
    }
    (canvas, out_w, out_h)
}
