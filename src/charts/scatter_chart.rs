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
use super::base::{
    ChartBase, LabelBoxes, axis_value_params, get_y_axis_config, render_error_bar,
    y_axis_split_number,
};
use super::canvas;
use super::codec::{self, ChartId, DefaultMeta, EssentialMask, ObjectSpec, ValueShape, scalars};
use super::color::*;
use super::common::*;
use super::component::*;
use super::diag::DiagResult;
use super::limits::LimitAccountant;
use super::scatter_solver::{
    ContourAxisScale, MIN_CONTOUR_POINTS, MarginalBins, REGRESSION_SEGMENTS, RegressionFit,
    box_intersects_polylines, contour_samples, estimate_contour_work, plotted_point_count,
    trace_density_contours,
};
pub use super::scatter_solver::{DensityContour, Regression};
use super::theme::{DEFAULT_Y_AXIS_WIDTH, get_default_theme_name, get_theme};
use super::util::*;
use crate::charts::measure_text_width_family;

/// Default height of the top histogram and width of the right one.
const DEFAULT_MARGINAL_SIZE: f32 = 64.0;
/// Pixels kept between a marginal bar and the plot, so the bar does not
/// cover the axis it grows from.
const MARGINAL_PLOT_GAP: f32 = 1.0;
/// Width of a contour line.
const CONTOUR_STROKE: f32 = 1.5;

/// Histograms of a scatter chart's own points: the distribution of `x`
/// above the plot and the distribution of `y` to its right. The bins span
/// the axes, so a bar sits over the points it counts.
#[derive(Clone, Debug, PartialEq)]
pub struct MarginalHistogram {
    /// Height of the top histogram and width of the right one, in pixels.
    /// Default: 64. The plot keeps at least 40 pixels; a chart too small
    /// for that draws neither histogram.
    pub size: f32,
    /// Number of bins along each axis. `0` (the default) derives it from
    /// the number of points. Never more than 40.
    pub bin_count: usize,
    /// Gap between adjacent bars, in pixels. Default: 1.
    pub bar_gap: f32,
}

impl Default for MarginalHistogram {
    fn default() -> Self {
        Self {
            size: DEFAULT_MARGINAL_SIZE,
            bin_count: 0,
            bar_gap: 1.0,
        }
    }
}

/// Which side of the plot a marginal histogram belongs to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum MarginalSide {
    /// The distribution of x, above the plot. Bars grow upwards.
    X,
    /// The distribution of y, to the right of the plot. Bars grow rightwards.
    Y,
}

/// The counts of one series, in the shared bins of each axis.
struct MarginalSeries {
    index: usize,
    name: String,
    x: Vec<u32>,
    y: Vec<u32>,
}

impl MarginalSeries {
    fn counts(&self, side: MarginalSide) -> &[u32] {
        match side {
            MarginalSide::X => &self.x,
            MarginalSide::Y => &self.y,
        }
    }
}

/// A scatter chart of (x, y) point pairs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScatterChart {
    /// The shared chart options (size, series, title/legend, axes); exposed
    /// directly on the chart through `Deref`, e.g. `chart.title.text`.
    pub base: ChartBase,
    // x axis
    /// Configuration of the value x axis.
    pub x_axis_config: YAxisConfig,

    // y axis
    /// Y axis configurations; one per axis, up to two.
    pub y_axis_configs: Vec<YAxisConfig>,

    // grid

    // series

    // symbol
    /// Marker radius per series.
    pub series_symbol_sizes: Vec<f32>,
    /// Per-series symbol shapes. When empty the chart cycles through
    /// Circle → Triangle → Rect → Diamond by series index.
    /// `series.symbol` (if Some) overrides all per-series symbols.
    pub series_symbols: Vec<Symbol>,

    // bubble
    /// Bubble chart: the series data are `[x, y, size]` triples instead of
    /// `[x, y]` pairs, and each symbol's radius follows its size (by area),
    /// between `bubble_min_size` and `bubble_max_size`.
    pub bubble: bool,
    /// Radius of the smallest bubble. Default: 4.
    pub bubble_min_size: f32,
    /// Radius of the largest bubble. Default: 30.
    pub bubble_max_size: f32,

    // regression
    /// Draws the curve of this kind that fits the points of each series
    /// best (by least squares), in the color of the series.
    pub regression: Option<Regression>,
    /// Order of a `Polynomial` regression, from 1 to 6. Default: 2.
    pub regression_order: usize,
    /// Writes the formula of each fitted curve at its end.
    pub regression_label_show: bool,

    /// Histograms of the points, above the plot and to its right. `None`
    /// (the default) draws the scatter chart alone.
    pub marginal: Option<MarginalHistogram>,
    /// Density contours of the points, drawn under them in the color of
    /// each series. `None` (the default) draws the points alone.
    pub contour: Option<DensityContour>,
}

const SCATTER_SYMBOL_SHAPE: ValueShape = ValueShape::AnyOf(&[
    ValueShape::Enum(scalars::SYMBOL_TYPE_VALUES),
    ValueShape::Object(&codec::shared::SYMBOL_SPEC.meta),
]);

codec::define_object_spec! {
    static MARGINAL_SPEC: ObjectSpec<MarginalHistogram> {
        doc_section: "marginal",
        fields: [
            "size" => ValueShape::Size, default = DefaultMeta::Int(64), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.size = n; } },
            "bin_count" => ValueShape::Count, default = DefaultMeta::Int(0), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_usize(v) { t.bin_count = n; } },
            "bar_gap" => ValueShape::Number, default = DefaultMeta::Int(1), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.bar_gap = n; } },
        ]
    }
}

codec::define_object_spec! {
    static CONTOUR_SPEC: ObjectSpec<DensityContour> {
        doc_section: "contour",
        fields: [
            "levels" => ValueShape::Count, default = DefaultMeta::Int(4), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_usize(v) { t.levels = n; } },
            "grid_size" => ValueShape::Count, default = DefaultMeta::Int(64), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_usize(v) { t.grid_size = n; } },
        ]
    }
}

codec::define_object_spec! {
    pub(crate) static SPEC: ObjectSpec<ScatterChart> {
        doc_section: "",
        finish: |t, obj, _| {
            let has_x_cfg = obj.get("x_axis_config").is_some_and(|v| v.is_object());
            t.fill_default_with_x_config(!has_x_cfg);
        },
        fields: [
            "series_symbol_sizes" => ValueShape::NumberArray, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(sizes) = scalars::parse_f32_slice(v) { t.series_symbol_sizes = sizes; } },
            "bubble" => ValueShape::Bool, default = DefaultMeta::Bool(false), essential = EssentialMask::bit(ChartId::Scatter)
                => |t, v, _| { if let Some(b) = scalars::parse_bool(v) { t.bubble = b; } },
            "bubble_min_size" => ValueShape::Number, default = DefaultMeta::Int(4), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.bubble_min_size = n; } },
            "bubble_max_size" => ValueShape::Number, default = DefaultMeta::Int(30), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.bubble_max_size = n; } },
            "series_symbols" => ValueShape::Items(&SCATTER_SYMBOL_SHAPE), default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| {
                    if let Some(arr) = v.as_array() {
                        t.series_symbols = arr
                            .iter()
                            .filter_map(|item| match item {
                                serde_json::Value::String(kind) => Some(if kind.eq_ignore_ascii_case("none") {
                                    Symbol::None
                                } else if kind.eq_ignore_ascii_case("rect") || kind.eq_ignore_ascii_case("square") {
                                    Symbol::Rect(3.0, None)
                                } else if kind.eq_ignore_ascii_case("triangle") {
                                    Symbol::Triangle(3.0, None)
                                } else if kind.eq_ignore_ascii_case("diamond") {
                                    Symbol::Diamond(3.0, None)
                                } else {
                                    Symbol::Circle(3.0, None)
                                }),
                                serde_json::Value::Object(_) => Some(scalars::parse_symbol_object(item)),
                                _ => None,
                            })
                            .collect();
                    }
                },
            "marginal" => ValueShape::Object(&MARGINAL_SPEC.meta), default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, ctx| {
                    let mut m = MarginalHistogram::default();
                    if codec::evaluate_object(&MARGINAL_SPEC, &mut m, v, ctx, 1) {
                        t.marginal = Some(m);
                    }
                },
            "contour" => ValueShape::Object(&CONTOUR_SPEC.meta), default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, ctx| {
                    let mut d = DensityContour::default();
                    if codec::evaluate_object(&CONTOUR_SPEC, &mut d, v, ctx, 1) {
                        t.contour = Some(d);
                    }
                },
            "x_axis_config" => ValueShape::Object(&codec::shared::Y_AXIS_SPEC.meta), default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, ctx| {
                    let mut xc = ctx.light_theme().y_axis.clone();
                    if codec::evaluate_object(&codec::shared::Y_AXIS_SPEC, &mut xc, v, ctx, 1) {
                        t.x_axis_config = xc;
                    }
                },
            "regression" => ValueShape::Enum(&["linear", "exponential", "logarithmic", "polynomial"]), default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Scatter)
                => |t, v, _| {
                    if let Some(kind) = v.as_str() {
                        t.regression = if kind.eq_ignore_ascii_case("linear") {
                            Some(Regression::Linear)
                        } else if kind.eq_ignore_ascii_case("exponential") {
                            Some(Regression::Exponential)
                        } else if kind.eq_ignore_ascii_case("logarithmic") {
                            Some(Regression::Logarithmic)
                        } else if kind.eq_ignore_ascii_case("polynomial") {
                            Some(Regression::Polynomial)
                        } else {
                            None
                        };
                    }
                },
            "regression_order" => ValueShape::Count, default = DefaultMeta::Int(2), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_usize(v) { t.regression_order = n; } },
            "regression_label_show" => ValueShape::Bool, default = DefaultMeta::Bool(false), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(b) = scalars::parse_bool(v) { t.regression_label_show = b; } },
        ]
    }
}

impl codec::CoreChartCodec for ScatterChart {
    const SPEC: &'static ObjectSpec<Self> = &SPEC;
    fn base_and_y_axis_mut(&mut self) -> (&mut ChartBase, &mut Vec<YAxisConfig>) {
        (&mut self.base, &mut self.y_axis_configs)
    }
}

impl super::adaptive::CoreChartHost for ScatterChart {
    fn render_canvas(&self) -> canvas::Result<canvas::Canvas> {
        self.canvas()
    }
    fn apply_extra_dark_delta(
        &mut self,
        light: &super::theme::Theme,
        dark: &std::sync::Arc<super::theme::Theme>,
    ) {
        let light_y_stroke = if light.y_axis.stroke_color.is_zero() {
            light.x_axis.stroke_color
        } else {
            light.y_axis.stroke_color
        };
        let dark_y_stroke = if dark.y_axis.stroke_color.is_zero() {
            dark.x_axis.stroke_color
        } else {
            dark.y_axis.stroke_color
        };
        if light.y_axis.stroke_color.is_zero()
            && let Some(y0) = self.y_axis_configs.first_mut()
            && y0.stroke_color == light.x_axis.stroke_color
        {
            y0.stroke_color = dark_y_stroke;
        }
        if self.x_axis_config.font.color == light.y_axis.font.color {
            self.x_axis_config.font.color = dark.y_axis.font.color;
        }
        if self.x_axis_config.stroke_color == light_y_stroke {
            self.x_axis_config.stroke_color = dark_y_stroke;
        }
    }
}

impl std::ops::Deref for ScatterChart {
    type Target = ChartBase;
    fn deref(&self) -> &ChartBase {
        &self.base
    }
}
impl std::ops::DerefMut for ScatterChart {
    fn deref_mut(&mut self) -> &mut ChartBase {
        &mut self.base
    }
}

#[allow(clippy::too_many_arguments)]
fn render_scatter_symbol(
    canvas: &mut Canvas,
    symbol: &Symbol,
    cx: f32,
    cy: f32,
    r: f32,
    color: Color,
    tip: Option<Text>,
    dataset: Vec<(String, String)>,
    anim: Option<(&str, String)>,
) {
    // When a tooltip is present the symbol is the hover trigger; a hidden
    // `.ct-tip` label is drawn right after it (adjacent-sibling reveal).
    let title = tip.as_ref().map(|tip| tip.text.clone());
    let class = match (anim.as_ref().map(|(c, _)| *c), title.is_some()) {
        (Some(a), true) => Some(format!("{a} ct-trigger")),
        (Some(a), false) => Some(a.to_string()),
        (None, true) => Some("ct-trigger".to_string()),
        (None, false) => None,
    };
    let style = anim.map(|(_, s)| s);
    match symbol {
        Symbol::Circle(_, fill_override) => {
            canvas.circle(Circle {
                fill: Some(fill_override.unwrap_or(color)),
                cx,
                cy,
                r,
                title: title.clone(),
                dataset: dataset.clone(),
                class,
                style,
                ..Default::default()
            });
        }
        Symbol::Rect(_, fill_override) => {
            canvas.rect(Rect {
                fill: Some(fill_override.unwrap_or(color).into()),
                left: cx - r,
                top: cy - r,
                width: r * 2.0,
                height: r * 2.0,
                title: title.clone(),
                dataset: dataset.clone(),
                class,
                style,
                ..Default::default()
            });
        }
        Symbol::Triangle(_, fill_override) => {
            canvas.polygon(Polygon {
                fill: Some(fill_override.unwrap_or(color)),
                points: vec![
                    (cx, cy - r).into(),
                    (cx + r * 0.866, cy + r * 0.5).into(),
                    (cx - r * 0.866, cy + r * 0.5).into(),
                ],
                title: title.clone(),
                dataset: dataset.clone(),
                class,
                style,
                ..Default::default()
            });
        }
        Symbol::Diamond(_, fill_override) => {
            canvas.polygon(Polygon {
                fill: Some(fill_override.unwrap_or(color)),
                points: vec![
                    (cx, cy - r).into(),
                    (cx + r, cy).into(),
                    (cx, cy + r).into(),
                    (cx - r, cy).into(),
                ],
                title: title.clone(),
                dataset: dataset.clone(),
                class,
                style,
                ..Default::default()
            });
        }
        Symbol::None => return,
    }
    if let Some(tip) = tip {
        canvas.text_unmeasured(Text {
            class: Some("ct-tip".to_string()),
            x: Some(cx),
            y: Some(cy),
            dy: Some(-8.0),
            text_anchor: Some("middle".to_string()),
            ..tip
        });
    }
}

impl ScatterChart {
    /// Creates a scatter chart from json.
    pub fn from_json(data: &str) -> canvas::Result<ScatterChart> {
        let value: serde_json::Value = serde_json::from_str(data)?;
        Self::from_value_checked(&value, false)
    }
    #[allow(dead_code)]
    pub(crate) fn from_value(value: &serde_json::Value) -> canvas::Result<ScatterChart> {
        Self::from_value_checked(value, false)
    }
    pub(crate) fn from_value_checked(
        value: &serde_json::Value,
        _prevalidated: bool,
    ) -> canvas::Result<ScatterChart> {
        codec::decode_core(value, &[&codec::shared::ENVELOPE_META])
    }
    /// Creates a scatter chart with  theme.
    pub fn new_with_theme(series_list: Vec<Series>, theme: &str) -> ScatterChart {
        let mut s = ScatterChart {
            ..Default::default()
        };
        s.series_list = series_list;
        let theme = get_theme(theme);
        s.base.fill_theme(theme, &mut s.y_axis_configs);
        s.fill_default();

        s
    }
    fn fill_default(&mut self) {
        self.fill_default_with_x_config(self.x_axis_config.split_number == 0);
    }
    fn fill_default_with_x_config(&mut self, inherit_x_axis_config: bool) {
        let x_stroke_color = self.x_axis.stroke_color;
        if let Some(y0) = self.y_axis_configs.first_mut() {
            if y0.stroke_color.is_zero() {
                y0.stroke_color = x_stroke_color;
            }
            if inherit_x_axis_config {
                self.x_axis_config = y0.clone();
                // The y axis' title is not the x axis' (that is `x_axis.title`).
                self.x_axis_config.title = None;
            }
        }
        self.x_axis.boundary_gap = Some(false);
        if !self.bubble_min_size.is_finite() || self.bubble_min_size <= 0.0 {
            self.bubble_min_size = 4.0;
        }
        if !self.bubble_max_size.is_finite() || self.bubble_max_size < self.bubble_min_size {
            self.bubble_max_size = self.bubble_min_size.max(30.0);
        }
        if self.regression_order == 0 {
            self.regression_order = 2;
        }
        if let Some(marginal) = &mut self.marginal {
            if marginal.size <= 0.0 {
                marginal.size = DEFAULT_MARGINAL_SIZE;
            }
            if marginal.bar_gap < 0.0 {
                marginal.bar_gap = 0.0;
            }
        }
        if let Some(contour) = &mut self.contour {
            let (levels, grid_size) = contour.resolved();
            contour.levels = levels;
            contour.grid_size = grid_size;
        }
    }

    pub(crate) fn account_limits(&self, acc: &mut LimitAccountant<'_>) -> DiagResult<()> {
        let Some(ref contour) = self.contour else {
            return Ok(());
        };
        let x_scale = &self.x_axis_config.scale;
        let y_scale = get_y_axis_config(&self.y_axis_configs, 0).scale;
        let scatter_work =
            estimate_contour_work(contour, x_scale, &y_scale, &self.series_list, self.bubble);
        if scatter_work > 0 {
            acc.charge_constructive_work("contour", "scatter 2D KDE", scatter_work)?;
        }
        Ok(())
    }
    /// The band the marginal histograms take off the plot, or 0 when they
    /// are off or the plot would have nothing left to be read in.
    fn marginal_band(&self, plot_width: f32, plot_height: f32) -> f32 {
        let Some(marginal) = &self.marginal else {
            return 0.0;
        };
        // The smaller side of the plot keeps 40 pixels; a band under 8
        // pixels is not a histogram.
        let room = plot_width.min(plot_height) - 40.0;
        if room < 8.0 {
            0.0
        } else {
            marginal.size.min(room)
        }
    }
    /// Draws one marginal histogram into `canvas`, whose origin is the
    /// corner of the band nearest the top-left of the chart. `place` maps a
    /// value to a pixel along the axis the bars are counted on, in that
    /// canvas.
    fn draw_marginal(
        &self,
        canvas: &mut Canvas,
        bins: MarginalBins,
        series: &[MarginalSeries],
        side: MarginalSide,
        panel: f32,
        place: impl Fn(f64) -> f32,
    ) {
        let max = series
            .iter()
            .flat_map(|s| s.counts(side))
            .copied()
            .max()
            .unwrap_or(0);
        if max == 0 {
            return;
        }
        let overlaid = series
            .iter()
            .filter(|s| s.counts(side).iter().any(|n| *n > 0))
            .count()
            > 1;
        let gap = self
            .marginal
            .as_ref()
            .map(|m| m.bar_gap)
            .unwrap_or(1.0)
            .max(0.0);
        // The bars fill the band up to a pixel short of the plot.
        let room = (panel - MARGINAL_PLOT_GAP).max(0.0);
        let horizontal = side == MarginalSide::Y;
        let axis_name = if horizontal { "y" } else { "x" };
        for series in series {
            if series.counts(side).iter().all(|n| *n == 0) {
                continue;
            }
            let mut color = get_color(&self.series.colors, series.index);
            color = color.with_alpha(if overlaid { 140 } else { 210 });
            for (i, &count) in series.counts(side).iter().enumerate() {
                if count == 0 {
                    continue;
                }
                let (from, to) = (bins.edge(i), bins.edge(i + 1));
                let (a, b) = (place(from), place(to));
                let start = a.min(b);
                let span = (a - b).abs();
                let bar_gap = gap.clamp(0.0, span / 4.0);
                let along = start + bar_gap / 2.0;
                let thickness = span - bar_gap;
                if thickness < 0.5 || room <= 0.0 {
                    continue;
                }
                let length = count as f32 / max as f32 * room;
                let (left, top, width, height) = if horizontal {
                    (MARGINAL_PLOT_GAP, along, length, thickness)
                } else {
                    (along, panel - MARGINAL_PLOT_GAP - length, thickness, length)
                };
                let from_text = format_float(from as f32);
                let to_text = format_float(to as f32);
                let tooltip_text = self
                    .tooltip
                    .show
                    .then(|| format!("{}: {from_text} – {to_text}: {count}", series.name));
                let mut classes = vec!["ct-marginal"];
                if self.animation.is_some() {
                    classes.push("scatter-anim");
                }
                if tooltip_text.is_some() {
                    classes.push("ct-trigger");
                }
                canvas.rect(Rect {
                    fill: Some(color.into()),
                    left,
                    top,
                    width,
                    height,
                    class: Some(classes.join(" ")),
                    style: self.animation.as_ref().map(|a| a.delay_style(i)),
                    title: tooltip_text.clone(),
                    dataset: vec![
                        ("series".to_string(), series.name.clone()),
                        ("axis".to_string(), axis_name.to_string()),
                        ("from".to_string(), from_text),
                        ("to".to_string(), to_text),
                        ("value".to_string(), count.to_string()),
                    ],
                    ..Default::default()
                });
                if let Some(text) = tooltip_text {
                    canvas.text_unmeasured(Text {
                        text,
                        class: Some("ct-tip".to_string()),
                        font_weight: self.tooltip.font.weight.clone(),
                        font_family: Some(self.font_family.clone()),
                        font_color: Some(self.tooltip_font_color(self.series.label.font.color)),
                        font_size: Some(self.tooltip_font_size(self.series.label.font.size)),
                        x: Some(left + width / 2.0),
                        y: Some(top),
                        dy: Some(-6.0),
                        text_anchor: Some("middle".to_string()),
                        ..Default::default()
                    });
                }
            }
        }
    }
    /// Draws the density contours of every series that has enough points on
    /// the axes. `canvas` is the plot, and the lines use the same placement
    /// as the points.
    fn draw_contours(
        &self,
        canvas: &mut Canvas,
        x_axis: &AxisValues,
        y_axis: &AxisValues,
        width: f32,
        height: f32,
    ) -> canvas::Result<()> {
        let Some(contour) = &self.contour else {
            return Ok(());
        };
        let x_contour = ContourAxisScale::new(x_axis.min, x_axis.max, x_axis.scale.clone());
        let y_contour = ContourAxisScale::new(y_axis.min, y_axis.max, y_axis.scale.clone());
        let (Some(x_span), Some(y_span)) = (x_contour.span(), y_contour.span()) else {
            return Ok(());
        };
        let (levels, cells) = contour.resolved();
        // (series position, series, points on the axes)
        type Prepared<'a> = (usize, &'a Series, Vec<(f64, f64)>);
        let prepared: Vec<Prepared> = self
            .series_list
            .iter()
            .enumerate()
            .filter_map(|(index, series)| {
                let samples = contour_samples(series, self.bubble, &x_contour, &y_contour);
                (samples.len() >= MIN_CONTOUR_POINTS).then_some((index, series, samples))
            })
            .collect();
        if prepared.is_empty() {
            return Ok(());
        }
        // Several series share the plot, so each is drawn lighter.
        let alpha = if prepared.len() > 1 { 140 } else { 210 };
        for (index, series, samples) in prepared {
            let series_idx = series.index.unwrap_or(index);
            let color = get_color(&self.series.colors, series_idx).with_alpha(alpha);
            for line in trace_density_contours(&samples, x_span, y_span, cells, levels) {
                let points = line
                    .points
                    .iter()
                    .map(|(x, y)| {
                        let px = width - x_axis.get_offset_height(x_contour.invert(*x), width);
                        let py = y_axis.get_offset_height(y_contour.invert(*y), height);
                        (px, py).into()
                    })
                    .collect();
                let contour_class = if self.animation.is_some() {
                    format!("ct-contour l{} scatter-anim", line.level)
                } else {
                    format!("ct-contour l{}", line.level)
                };
                canvas.straight_line(StraightLine {
                    color: Some(color),
                    points,
                    stroke_width: CONTOUR_STROKE,
                    symbol: None,
                    close: line.closed,
                    class: Some(contour_class),
                    style: self.animation.as_ref().map(|a| a.delay_style(index)),
                    ..Default::default()
                });
            }
        }
        Ok(())
    }

    /// Creates a scatter chart with default theme.
    pub fn new(series_list: Vec<Series>) -> ScatterChart {
        ScatterChart::new_with_theme(series_list, &get_default_theme_name())
    }
    /// Renders the chart to an SVG string.
    pub fn svg(&self) -> canvas::Result<String> {
        super::adaptive::render_adaptive_svg(self)
    }
    /// Lays the chart out on a canvas, whose components [`svg`](Self::svg)
    /// serialises: a renderer other than SVG draws them from here.
    pub fn canvas(&self) -> canvas::Result<canvas::Canvas> {
        self.account_limits(&mut LimitAccountant::Runtime)
            .map_err(|d| (*d).into_error())?;
        let mut c = self.new_canvas();

        let mut x_axis_height = self.x_axis.height;
        if self.x_axis.hidden {
            x_axis_height = 0.0;
        }
        let axis_top = self.render_header(&mut c);
        let titles =
            self.reserve_axis_titles(&mut c, &self.y_axis_configs, &self.x_axis.title, false);

        let y_axis_config = get_y_axis_config(&self.y_axis_configs, 0);

        // Points are `[x, y]` pairs, or `[x, y, size]` triples for bubbles.
        let dimension = if self.bubble { 3 } else { 2 };
        let mut y_axis_data_list = vec![];
        let mut x_axis_data_list = vec![];
        let (mut size_min, mut size_max) = (f32::MAX, f32::MIN);
        for series in self.series_list.iter() {
            // The error bars have to fit on the y axis as well.
            if let Some(error) = &series.error_bar {
                y_axis_data_list.extend(error.values());
            }
            for (index, data) in series.iter_values().enumerate() {
                match index % dimension {
                    0 => x_axis_data_list.push(data),
                    1 => y_axis_data_list.push(data),
                    _ if data != NIL_VALUE => {
                        size_min = size_min.min(data);
                        size_max = size_max.max(data);
                    }
                    _ => {}
                }
            }
        }
        // A bubble's area follows its size, so the radius follows the root.
        let bubble_radius = |size: f32| -> f32 {
            let span = f64::from(size_max) - f64::from(size_min);
            if span.is_finite() && span > 0.0 && size.is_finite() {
                let ratio = ((f64::from(size) - f64::from(size_min)) / span).clamp(0.0, 1.0) as f32;
                self.bubble_min_size + (self.bubble_max_size - self.bubble_min_size) * ratio.sqrt()
            } else {
                (self.bubble_min_size + self.bubble_max_size) / 2.0
            }
        };
        let y_axis_values =
            get_axis_values(axis_value_params(&y_axis_config, y_axis_data_list, true));
        let x_axis_values = get_axis_values(axis_value_params(
            &self.x_axis_config,
            x_axis_data_list,
            false,
        ));
        let y_axis_width = if self.y_axis_hidden {
            0.0
        } else if let Some(value) = y_axis_config.width {
            value
        } else {
            // A log axis of no values has no labels to be as wide as.
            let y_axis_formatter = &y_axis_config.formatter.clone().unwrap_or_default();
            let width = y_axis_values.data.first().and_then(|label| {
                let str = format_string(label, y_axis_formatter);
                measure_text_width_family(&self.font_family, y_axis_config.font.size, &str).ok()
            });
            match width {
                Some(b) => b.width() + 5.0,
                None => DEFAULT_Y_AXIS_WIDTH,
            }
        };

        // The histograms take a band above the plot and one to its right.
        // Without them the plot is the size it was.
        let marginal_size = self.marginal_band(
            c.width() - y_axis_width,
            c.height() - x_axis_height - axis_top,
        );
        // Further in, where the plot is to line up with others: the plot
        // without the histogram to the right of it, which stays against it.
        let (y_axis_width, right) = self.fit_plot(&c, y_axis_width, marginal_size);
        let axis_height = (c.height() - x_axis_height - axis_top - marginal_size).max(0.0);
        let axis_width = (c.width() - y_axis_width - right).max(0.0);
        if axis_width <= 0.0 || axis_height <= 0.0 {
            return Ok(c);
        }
        self.render_axis_titles(
            &titles,
            &self.y_axis_configs,
            &self.x_axis.title,
            y_axis_width,
            axis_top + marginal_size,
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

        // grid
        self.render_grid(
            c.child(Box {
                left: y_axis_width,
                top: marginal_size,
                ..Default::default()
            }),
            &self.y_axis_configs,
            &y_axis_values.data,
            axis_width,
            axis_height,
        );
        c.child(Box {
            left: y_axis_width,
            top: marginal_size,
            ..Default::default()
        })
        .grid(Grid {
            right: axis_width,
            bottom: axis_height,
            color: Some(self.grid.stroke_color),
            stroke_width: self.grid.stroke_width,
            stroke_dash_array: self.grid.stroke_dash_array.clone(),
            verticals: y_axis_split_number(&self.x_axis_config, &x_axis_values.data),
            hidden_verticals: vec![0],
            ..Default::default()
        });

        // y axis
        if !self.y_axis_hidden {
            self.render_y_axis(
                c.child(Box {
                    top: marginal_size,
                    ..Default::default()
                }),
                &self.y_axis_configs,
                y_axis_values.data.clone(),
                axis_height,
                y_axis_width,
                0,
            );
        }

        // x axis
        let x_axis_formatter = &self.x_axis_config.formatter.clone().unwrap_or_default();
        let content_width = axis_width;
        let content_height = axis_height;
        let bin_count = self.marginal.as_ref().map(|m| m.bin_count).unwrap_or(0);
        let (x_bins, y_bins) = if marginal_size > 0.0 {
            let largest = self
                .series_list
                .iter()
                .map(|series| plotted_point_count(series, self.bubble))
                .max()
                .unwrap_or(0);
            (
                MarginalBins::new(x_axis_values.min, x_axis_values.max, largest, bin_count),
                MarginalBins::new(y_axis_values.min, y_axis_values.max, largest, bin_count),
            )
        } else {
            (None, None)
        };
        let mut marginal_series = Vec::new();
        if !self.x_axis.hidden {
            self.render_x_axis(
                c.child(Box {
                    top: c.height() - x_axis_height,
                    left: y_axis_width,
                    ..Default::default()
                }),
                x_axis_values
                    .data
                    .iter()
                    .map(|item| format_string(item, x_axis_formatter))
                    .collect(),
                axis_width,
            );
        }

        // Default cycling order when no per-series symbol is configured.
        const DEFAULT_SYMBOLS: [Symbol; 4] = [
            Symbol::Circle(0.0, None),
            Symbol::Triangle(0.0, None),
            Symbol::Rect(0.0, None),
            Symbol::Diamond(0.0, None),
        ];

        // render dot
        let mut content_canvas = c.child(Box {
            left: y_axis_width,
            top: marginal_size,
            ..Default::default()
        });
        // The contours go down first, so the points are drawn over them.
        self.draw_contours(
            &mut content_canvas,
            &x_axis_values,
            &y_axis_values,
            content_width,
            content_height,
        )?;
        let default_symbol_size = 10.0_f32;
        // Where the formulas of the fitted curves are written.
        let mut formula_boxes = LabelBoxes::new(true);
        let mut all_curve_runs: Vec<Vec<Point>> = Vec::new();
        let mut pending_formulas: Vec<(usize, Point, String)> = Vec::new();
        for (index, series) in self.series_list.iter().enumerate() {
            let series_idx = series.index.unwrap_or(index);
            let mut color = get_color(&self.series.colors, series_idx);
            let size = self
                .series_symbol_sizes
                .get(series_idx)
                .copied()
                .filter(|v| v.is_finite() && *v >= 0.0)
                .unwrap_or(default_symbol_size);
            color = color.with_alpha(210);

            // Resolve which symbol to use for this series.
            // series_symbols takes precedence; otherwise cycle through defaults.
            // (`series.symbol` is intentionally ignored here — it's set by fill_theme
            //  for line-chart node colors and is not meaningful for scatter dots.)
            let symbol = if let Some(s) = self.series_symbols.get(series_idx) {
                s.clone()
            } else if self.bubble {
                // A bubble's size reads as the area of a circle.
                Symbol::Circle(0.0, None)
            } else {
                DEFAULT_SYMBOLS[index % DEFAULT_SYMBOLS.len()].clone()
            };

            // (x, y, bubble size, error bounds) of every complete point.
            type Bounds = Option<(f32, f32)>;
            let mut points: Vec<(f32, f32, Option<f32>, Bounds)> = vec![];
            let mut coords = series.iter_values();
            let mut point_index = 0;
            while let (Some(x_value), Some(y_value)) = (coords.next(), coords.next()) {
                let bubble_size = if self.bubble {
                    coords.next().filter(|v| *v != NIL_VALUE)
                } else {
                    None
                };
                let error = series
                    .error_bar
                    .as_ref()
                    .and_then(|e| e.bounds(point_index));
                point_index += 1;
                if x_value != NIL_VALUE && y_value != NIL_VALUE {
                    points.push((x_value, y_value, bubble_size, error));
                }
            }
            if marginal_size > 0.0 {
                marginal_series.push(MarginalSeries {
                    index: series_idx,
                    name: series.name.clone(),
                    x: x_bins
                        .map(|bins| bins.count_values(points.iter().map(|p| p.0)))
                        .unwrap_or_default(),
                    y: y_bins
                        .map(|bins| bins.count_values(points.iter().map(|p| p.1)))
                        .unwrap_or_default(),
                });
            }
            // Large bubbles first, so small ones are not buried under them.
            if self.bubble {
                points.sort_by(|a, b| b.2.unwrap_or(0.0).total_cmp(&a.2.unwrap_or(0.0)));
            }
            // The curve fitted to the points, kept for after they are drawn.
            let fit = self.regression.and_then(|kind| {
                let pairs: Vec<(f64, f64)> =
                    points.iter().map(|p| (p.0 as f64, p.1 as f64)).collect();
                // From the leftmost to the rightmost point; a logarithm
                // only knows the ones right of 0.
                let xs = pairs
                    .iter()
                    .map(|p| p.0)
                    .filter(|x| kind != Regression::Logarithmic || *x > 0.0);
                let (from, to) = xs.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
                    (lo.min(x), hi.max(x))
                });
                let fit = RegressionFit::new(kind, self.regression_order, &pairs)?;
                (from < to).then_some((fit, from, to))
            });
            for (pt_idx, (x_value, y_value, bubble_size, error)) in points.into_iter().enumerate() {
                let cx = content_width - x_axis_values.get_offset_height(x_value, content_width);
                let cy = y_axis_values.get_offset_height(y_value, content_height);
                let radius = bubble_size.map(bubble_radius).unwrap_or(size);
                let step = index + pt_idx;
                // The error bar of the point, under its symbol.
                if let Some((lower, upper)) = error {
                    let ends = (
                        y_axis_values.get_offset_height(lower, content_height),
                        y_axis_values.get_offset_height(upper, content_height),
                    );
                    let stroke = (
                        color,
                        SeriesBand::error_bar_width(series.error_bar.as_ref()),
                    );
                    if let Some(ref anim) = self.animation {
                        content_canvas.push_group_open(
                            Some("scatter-anim".to_string()),
                            Some(anim.delay_style(step)),
                            None,
                        );
                    }
                    render_error_bar(&mut content_canvas, cx, ends, 4.0, stroke);
                    if self.animation.is_some() {
                        content_canvas.push_group_close();
                    }
                }
                // Written as the tooltips of the other charts are: in the
                // font of the chart, as large as the labels and in their
                // color where the tooltips have neither of their own.
                let tip = self.tooltip.show.then(|| Text {
                    text: match bubble_size {
                        Some(v) => format!(
                            "{}: ({}, {}, {})",
                            series.name,
                            format_float(x_value),
                            format_float(y_value),
                            format_float(v)
                        ),
                        None => format!(
                            "{}: ({}, {})",
                            series.name,
                            format_float(x_value),
                            format_float(y_value)
                        ),
                    },
                    font_family: Some(self.font_family.clone()),
                    font_size: Some(self.tooltip_font_size(self.series.label.font.size)),
                    font_color: Some(self.tooltip_font_color(self.series.label.font.color)),
                    font_weight: self.tooltip.font.weight.clone(),
                    ..Default::default()
                });
                let mut dataset = vec![
                    ("series".to_string(), series.name.clone()),
                    ("x".to_string(), format_float(x_value)),
                    ("y".to_string(), format_float(y_value)),
                ];
                if let Some(v) = bubble_size {
                    dataset.push(("size".to_string(), format_float(v)));
                }
                if let Some((lower, upper)) = error {
                    dataset.push(("lower".to_string(), format_float(lower)));
                    dataset.push(("upper".to_string(), format_float(upper)));
                }
                render_scatter_symbol(
                    &mut content_canvas,
                    &symbol,
                    cx,
                    cy,
                    radius,
                    color,
                    tip,
                    dataset,
                    self.animation
                        .as_ref()
                        .map(|a| ("scatter-anim", a.delay_style(step))),
                );
            }

            let Some((fit, mut from, mut to)) = fit else {
                continue;
            };
            let (low, high) = (y_axis_values.min as f64, y_axis_values.max as f64);
            // A straight line is cut where it leaves the plot; a curve is
            // drawn in short pieces, those outside of the plot left out.
            let straight = fit.coefficients.len() == 2
                && fit.kind != Regression::Exponential
                && fit.kind != Regression::Logarithmic;
            if straight {
                let (a, b) = (fit.coefficients[0], fit.coefficients[1]);
                if b.abs() > 1e-12 {
                    let (x_low, x_high) = ((low - a) / b, (high - a) / b);
                    from = from.max(x_low.min(x_high));
                    to = to.min(x_low.max(x_high));
                } else if a < low || a > high {
                    continue;
                }
                if from >= to {
                    continue;
                }
            }
            let steps = if straight { 1 } else { REGRESSION_SEGMENTS };
            let mut runs: Vec<Vec<Point>> = vec![vec![]];
            for i in 0..=steps {
                let x = from + (to - from) * i as f64 / steps as f64;
                let y = fit.value(x);
                // A hair of slack for the ends of a line cut at the edge.
                let slack = (high - low) * 1e-6;
                if !y.is_finite() || y < low - slack || y > high + slack {
                    if runs.last().is_some_and(|run| !run.is_empty()) {
                        runs.push(vec![]);
                    }
                    continue;
                }
                let px = content_width - x_axis_values.get_offset_height(x as f32, content_width);
                let py = y_axis_values.get_offset_height(y as f32, content_height);
                if let Some(run) = runs.last_mut() {
                    run.push((px, py).into());
                }
            }
            let line_color = get_color(&self.series.colors, series_idx);
            let mut end = None;
            let reg_class = if self.animation.is_some() {
                "ct-regression scatter-anim"
            } else {
                "ct-regression"
            };
            let reg_style = self.animation.as_ref().map(|a| a.delay_style(index));
            for run in runs.into_iter().filter(|run| run.len() > 1) {
                end = run.last().copied();
                all_curve_runs.push(run.clone());
                content_canvas.straight_line(StraightLine {
                    color: Some(line_color),
                    points: run,
                    stroke_width: self.series.stroke_width,
                    symbol: None,
                    class: Some(reg_class.to_string()),
                    style: reg_style.clone(),
                    ..Default::default()
                });
            }
            if self.regression_label_show
                && let Some(end) = end
            {
                pending_formulas.push((index, end, fit.formula()));
            }
        }

        // Place regression formulas after all curves are collected so labels
        // avoid intersecting any curve in addition to each other.
        for (series_pos, end, text) in pending_formulas {
            let font_size = self.series.label.font.size;
            let width = measure_text_width_family(&self.font_family, font_size, &text)
                .map(|b| b.width())
                .unwrap_or_default();
            let base_left = (end.x - width).max(0.0);
            let max_left = (content_width - width).max(0.0);
            let y_candidates: Vec<f32> = [end.y - 8.0, end.y + font_size + 6.0]
                .into_iter()
                .filter(|y| *y - font_size >= 0.0 && *y <= content_height)
                .collect();
            let x_shifts = [
                0.0_f32, -24.0, 24.0, -48.0, 48.0, -72.0, 72.0, -96.0, -120.0, -144.0, -168.0,
            ];
            let mut placed: Option<(f32, f32)> = None;
            'search: for &y in &y_candidates {
                for &dx in &x_shifts {
                    let left = (base_left + dx).clamp(0.0, max_left);
                    if !box_intersects_polylines(
                        left,
                        y - font_size,
                        width,
                        font_size,
                        &all_curve_runs,
                    ) && formula_boxes.try_place(left, y - font_size, width, font_size)
                    {
                        placed = Some((left, y));
                        break 'search;
                    }
                }
            }
            if placed.is_none() {
                for &y in &y_candidates {
                    if formula_boxes.try_place(base_left, y - font_size, width, font_size) {
                        placed = Some((base_left, y));
                        break;
                    }
                }
            }
            if let Some((left, baseline)) = placed {
                content_canvas.text_unmeasured(Text {
                    text,
                    font_family: Some(self.font_family.clone()),
                    font_color: Some(self.series.label.font.color),
                    font_size: Some(font_size),
                    font_weight: self.series.label.font.weight.clone(),
                    x: Some(left),
                    y: Some(baseline),
                    class: self.animation.as_ref().map(|_| "scatter-anim".to_string()),
                    style: self.animation.as_ref().map(|a| a.delay_style(series_pos)),
                    ..Default::default()
                });
            }
        }

        if marginal_size > 0.0 {
            if let Some(bins) = x_bins {
                let mut panel = c.child(Box {
                    left: y_axis_width,
                    ..Default::default()
                });
                self.draw_marginal(
                    &mut panel,
                    bins,
                    &marginal_series,
                    MarginalSide::X,
                    marginal_size,
                    |value| {
                        content_width - x_axis_values.get_offset_height(value as f32, content_width)
                    },
                );
            }
            if let Some(bins) = y_bins {
                let mut panel = c.child(Box {
                    left: y_axis_width + content_width,
                    top: marginal_size,
                    ..Default::default()
                });
                self.draw_marginal(
                    &mut panel,
                    bins,
                    &marginal_series,
                    MarginalSide::Y,
                    marginal_size,
                    |value| y_axis_values.get_offset_height(value as f32, content_height),
                );
            }
        }

        let mut css = String::new();
        if let Some(ref anim) = self.animation {
            css.push_str(&format!(
                "@keyframes scatter-in{{from{{opacity:0}}to{{opacity:1}}}} \
                 .scatter-anim{{animation:scatter-in {}ms {} both}} {REDUCED_MOTION_STYLE}",
                anim.duration,
                anim.safe_easing(),
            ));
        }
        if self.tooltip.show {
            if !css.is_empty() {
                css.push(' ');
            }
            css.push_str(TOOLTIP_STYLE);
        }
        if css.is_empty() {
            Ok(c)
        } else {
            Ok(c.with_style(&css))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ScatterChart;
    use crate::Align;
    use crate::charts::scatter_solver::box_intersects_polylines;

    fn make_scatter() -> ScatterChart {
        let mut scatter_chart = ScatterChart::new(vec![
            (
                "Female",
                vec![
                    161.2, 51.6, 167.5, 59.0, 159.5, 49.2, 157.0, 63.0, 155.8, 53.6, 170.0, 59.0,
                    159.1, 47.6, 166.0, 69.8, 176.2, 66.8, 160.2, 75.2, 172.5, 55.2, 170.9, 54.2,
                    172.9, 62.5, 153.4, 42.0, 160.0, 50.0, 147.2, 49.8, 168.2, 49.2, 175.0, 73.2,
                    157.0, 47.8, 167.6, 68.8, 159.5, 50.6, 175.0, 82.5, 166.8, 57.2, 176.5, 87.8,
                    170.2, 72.8,
                ],
            )
                .into(),
            (
                "Male",
                vec![
                    174.0, 65.6, 175.3, 71.8, 193.5, 80.7, 186.5, 72.6, 187.2, 78.8, 181.5, 74.8,
                    184.0, 86.4, 184.5, 78.4, 175.0, 62.0, 184.0, 81.6, 180.0, 76.6, 177.8, 83.6,
                    192.0, 90.0, 176.0, 74.6, 174.0, 71.0, 184.0, 79.6, 192.7, 93.8, 171.5, 70.0,
                    173.0, 72.4, 176.0, 85.9, 176.0, 78.8, 180.5, 77.8, 172.7, 66.2, 176.0, 86.4,
                    173.5, 81.8,
                ],
            )
                .into(),
        ]);
        scatter_chart.title.text = "Male and female height and weight distribution".to_string();
        scatter_chart.margin.right = 20.0;
        scatter_chart.title.align = Align::Left;
        scatter_chart.sub_title.text = "Data from: Heinz 2003".to_string();
        scatter_chart.sub_title.align = Align::Left;
        scatter_chart.legend.align = Align::Right;
        scatter_chart.y_axis_configs[0].min = Some(40.0);
        scatter_chart.y_axis_configs[0].max = Some(130.0);
        scatter_chart.y_axis_configs[0].formatter = Some("{c} kg".to_string());
        scatter_chart.x_axis_config.min = Some(140.0);
        scatter_chart.x_axis_config.max = Some(230.0);
        scatter_chart.x_axis_config.formatter = Some("{c} cm".to_string());
        scatter_chart.series_symbol_sizes = vec![6.0, 6.0];
        scatter_chart
    }

    #[test]
    fn scatter_chart_basic() {
        assert_snapshot!("scatter_chart/basic.svg", make_scatter().svg().unwrap());
    }

    #[test]
    fn scatter_chart_no_axis() {
        let mut scatter_chart = make_scatter();
        scatter_chart.x_axis.hidden = true;
        scatter_chart.y_axis_hidden = true;
        assert_snapshot!("scatter_chart/no_axis.svg", scatter_chart.svg().unwrap());
    }

    #[test]
    fn scatter_chart_tooltip() {
        let chart = ScatterChart::from_json(
            r#"{"tooltip_show": true, "series_list": [{"name": "a", "data": [1, 2, 3, 4]}]}"#,
        )
        .unwrap();
        let svg = chart.svg().unwrap();
        assert!(svg.contains("<title>"), "missing scatter title");
        assert!(svg.contains(r#"class="ct-tip""#), "missing hover label");
        assert!(
            svg.contains(".ct-trigger:hover+.ct-tip"),
            "missing hover css"
        );
        let off =
            ScatterChart::from_json(r#"{"series_list": [{"name": "a", "data": [1, 2, 3, 4]}]}"#)
                .unwrap();
        let off_svg = off.svg().unwrap();
        assert!(!off_svg.contains("<title>"));
        assert!(!off_svg.contains("ct-tip"));
    }

    #[test]
    fn regression_formula_labels_avoid_curves() {
        let chart =
            ScatterChart::from_json(include_str!("../../asset/scatter_chart/regression.json"))
                .unwrap();
        let svg = chart.svg().unwrap();
        // Parse all ct-regression polyline paths into Vec<Point>.
        let mut runs: Vec<Vec<crate::Point>> = Vec::new();
        for chunk in svg.split("<path").skip(1) {
            let Some(end_tag) = chunk.find("/>") else {
                continue;
            };
            let attrs = &chunk[..end_tag];
            if !attrs.contains("ct-regression") {
                continue;
            }
            let d_start = attrs.find("d=\"").unwrap() + 3;
            let d_end = d_start + attrs[d_start..].find('"').unwrap();
            let d = &attrs[d_start..d_end];
            let mut pts = Vec::new();
            let bytes = d.as_bytes();
            let mut idx = 0;
            let mut cmd = b'M';
            let (mut cx, mut cy) = (0.0_f32, 0.0_f32);
            let next_num = |i: &mut usize| -> Option<f32> {
                while *i < bytes.len() && (bytes[*i] == b' ' || bytes[*i] == b',') {
                    *i += 1;
                }
                if *i >= bytes.len() || bytes[*i].is_ascii_alphabetic() {
                    return None;
                }
                let start = *i;
                if bytes[*i] == b'-' || bytes[*i] == b'+' {
                    *i += 1;
                }
                let mut saw_dot = false;
                while *i < bytes.len() {
                    if bytes[*i].is_ascii_digit() {
                        *i += 1;
                    } else if bytes[*i] == b'.' && !saw_dot {
                        saw_dot = true;
                        *i += 1;
                    } else {
                        break;
                    }
                }
                d[start..*i].parse::<f32>().ok()
            };
            while idx < bytes.len() {
                while idx < bytes.len() && (bytes[idx] == b' ' || bytes[idx] == b',') {
                    idx += 1;
                }
                if idx >= bytes.len() {
                    break;
                }
                if bytes[idx].is_ascii_alphabetic() {
                    cmd = bytes[idx];
                    idx += 1;
                    continue;
                }
                match cmd {
                    b'M' | b'L' => {
                        if let (Some(x), Some(y)) = (next_num(&mut idx), next_num(&mut idx)) {
                            cx = x;
                            cy = y;
                            pts.push(crate::Point { x: cx, y: cy });
                        }
                        if cmd == b'M' {
                            cmd = b'L';
                        }
                    }
                    b'm' | b'l' => {
                        if let (Some(dx), Some(dy)) = (next_num(&mut idx), next_num(&mut idx)) {
                            cx += dx;
                            cy += dy;
                            pts.push(crate::Point { x: cx, y: cy });
                        }
                        if cmd == b'm' {
                            cmd = b'l';
                        }
                    }
                    b'H' => {
                        if let Some(x) = next_num(&mut idx) {
                            cx = x;
                            pts.push(crate::Point { x: cx, y: cy });
                        }
                    }
                    b'h' => {
                        if let Some(dx) = next_num(&mut idx) {
                            cx += dx;
                            pts.push(crate::Point { x: cx, y: cy });
                        }
                    }
                    b'V' => {
                        if let Some(y) = next_num(&mut idx) {
                            cy = y;
                            pts.push(crate::Point { x: cx, y: cy });
                        }
                    }
                    b'v' => {
                        if let Some(dy) = next_num(&mut idx) {
                            cy += dy;
                            pts.push(crate::Point { x: cx, y: cy });
                        }
                    }
                    _ => break,
                }
            }
            if pts.len() > 1 {
                runs.push(pts);
            }
        }
        assert_eq!(runs.len(), 2, "expected 2 regression curves");

        // Extract both formula <text> labels (`y = ...`).
        let font_size = chart.series.label.font.size;
        let mut formulas = 0;
        for chunk in svg.split("<text ").skip(1) {
            let Some(close_open) = chunk.find('>') else {
                continue;
            };
            let attrs = &chunk[..close_open];
            let body_end = chunk[close_open + 1..].find("</text>").unwrap();
            let body = chunk[close_open + 1..close_open + 1 + body_end].trim();
            if !body.starts_with("y = ") {
                continue;
            }
            formulas += 1;
            let x_s = attrs.find("x=\"").unwrap() + 3;
            let x: f32 = attrs[x_s..x_s + attrs[x_s..].find('"').unwrap()]
                .parse()
                .unwrap();
            let y_s = attrs.find("y=\"").unwrap() + 3;
            let y: f32 = attrs[y_s..y_s + attrs[y_s..].find('"').unwrap()]
                .parse()
                .unwrap();
            let w = crate::charts::measure_text_width_family(&chart.font_family, font_size, body)
                .unwrap()
                .width();
            assert!(
                !box_intersects_polylines(x, y - font_size, w, font_size, &runs),
                "formula `{body}` box ({x}, {}, {w}, {font_size}) intersects a regression curve",
                y - font_size
            );
        }
        assert_eq!(formulas, 2, "expected both formula labels to be rendered");
    }
}
