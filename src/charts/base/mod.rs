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
use std::sync::Arc;

use super::canvas;
use super::canvas::Canvas;
use super::color::*;
use super::common::*;
use super::component::Line;
use super::measure_text_width_family;
use super::theme::{Theme, list_theme_name};
use super::util::*;
use super::x_axis::ContinuousX;

mod bar;
mod cartesian;
mod line;
mod options;

pub(crate) use line::LineAnimState;
#[allow(unused_imports)]
pub(crate) use options::{
    DiagramState, apply_grid_json, apply_legend_json, apply_series_json, apply_title_json,
    apply_x_axis_theme_json, compute_diagram_header_height, create_scaled_diagram_canvas,
    draw_diagram_header, is_safe_link_url,
};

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
    pub(super) outer: Canvas,
    pub(super) bottom: f32,
    pub(super) left: f32,
    pub(super) right: f32,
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
    pub(super) series: usize,
    pub(super) slot: usize,
    pub(super) x: f32,
    pub(super) top: f32,
    pub(super) bottom: f32,
    pub(super) lower: f32,
    pub(super) upper: f32,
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
