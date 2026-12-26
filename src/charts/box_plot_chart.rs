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

use super::base::{ChartBase, axis_value_params, get_y_axis_config};
use super::canvas;
use super::codec::{self, ChartId, DefaultMeta, EssentialMask, ObjectSpec, ValueShape, scalars};
use super::color::*;
use super::common::*;
use super::component::*;
use super::diag::DiagResult;
use super::kde;
use super::limits::LimitAccountant;
use super::theme::{DEFAULT_Y_AXIS_WIDTH, get_default_theme_name, get_theme};
use super::util::*;
use crate::charts::measure_text_width_family;

/// Number of evaluation steps along a violin density profile.
const VIOLIN_STEPS: usize = 64;

/// One data series for a box plot.
///
/// Each entry in `data` encodes one box as `[min, q1, median, q3, max]`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BoxPlotSeries {
    /// Name of the series, shown in the legend.
    pub name: String,
    /// `[min, q1, median, q3, max]` per x-axis category.
    pub data: Vec<[f32; 5]>,
    /// Explicit palette index; `None` follows the series position.
    pub index: Option<usize>,
}

/// One sample series for a violin plot.
///
/// Each entry in `data` holds the raw sample observations for one x-axis category.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ViolinSeries {
    /// Name of the series, shown in the legend.
    pub name: String,
    /// Raw sample values per x-axis category.
    pub data: Vec<Vec<f32>>,
    /// Explicit palette index; `None` follows the series position.
    pub index: Option<usize>,
}

impl ViolinSeries {
    /// Creates a violin series from per-category sample vectors.
    pub fn new(name: impl Into<String>, data: Vec<Vec<f32>>) -> Self {
        Self {
            name: name.into(),
            data,
            index: None,
        }
    }
}

/// A box plot chart drawing `[min, q1, median, q3, max]` boxes or mirrored
/// kernel-density violin contours per category.
#[derive(Clone, Debug, PartialEq)]
pub struct BoxPlotChart {
    /// The shared chart options (size, series, title/legend, axes); exposed
    /// directly on the chart through `Deref`, e.g. `chart.title.text`.
    pub base: ChartBase,
    // x axis

    // y axis
    /// Y axis configurations; one per axis, up to two.
    pub y_axis_configs: Vec<YAxisConfig>,

    // grid

    // box plot specific
    /// The box plot series (`[min, q1, median, q3, max]` per category).
    pub box_series: Vec<BoxPlotSeries>,
    /// Raw sample observation series rendered as mirrored KDE violin contours.
    pub violin_series: Vec<ViolinSeries>,
    /// Rendering mode for `box_series` (`Box` default, `Violin`, or `Ridgeline`).
    pub box_style: BoxPlotStyle,
    /// Draws the inner whisker spine, IQR bar, and median dot inside each
    /// violin contour, or the vertical median line in ridgeline mode (default: `true`).
    pub inner_box_show: bool,
    /// Optional fixed 1D KDE bandwidth in axis units (log-axis exponent units
    /// when scaled logarithmically); `None` uses Silverman's rule of thumb.
    pub bandwidth: Option<f32>,
    /// Vertical peak overlap ratio in `[0.0, 1.0]` for [`BoxPlotStyle::Ridgeline`]
    /// (`0.0` = separated rows, `0.5` = half-row overlap, `1.0` = tall peaks).
    pub ridgeline_overlap: f32,
}

impl Default for BoxPlotChart {
    fn default() -> Self {
        Self {
            base: ChartBase::default(),
            y_axis_configs: Vec::new(),
            box_series: Vec::new(),
            violin_series: Vec::new(),
            box_style: BoxPlotStyle::default(),
            inner_box_show: true,
            bandwidth: None,
            ridgeline_overlap: 0.5,
        }
    }
}

const BOX_FIVE_ELEMS: &[ValueShape] = &[ValueShape::Number; 5];
const BOX_FIVE_SHAPE: ValueShape = ValueShape::Tuple(BOX_FIVE_ELEMS);

codec::define_object_spec! {
    static BOX_SERIES_SPEC: ObjectSpec<BoxPlotSeries> {
        doc_section: "box_series",
        fields: [
            "name" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(s) = scalars::parse_string(v) { t.name = s; } },
            "index" => ValueShape::Index, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.index = scalars::parse_usize(v); },
            "data" => ValueShape::Items(&BOX_FIVE_SHAPE), default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| {
                    if let Some(rows) = v.as_array() {
                        for row in rows {
                            if let Some(vals) = row.as_array()
                                && vals.len() >= 5
                            {
                                let f = |idx: usize| vals[idx].as_f64().unwrap_or(0.0) as f32;
                                t.data.push([f(0), f(1), f(2), f(3), f(4)]);
                            }
                        }
                    }
                },
        ]
    }
}

codec::define_object_spec! {
    static VIOLIN_SERIES_SPEC: ObjectSpec<ViolinSeries> {
        doc_section: "violin_series",
        fields: [
            "name" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(s) = scalars::parse_string(v) { t.name = s; } },
            "index" => ValueShape::Index, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.index = scalars::parse_usize(v); },
            "data" => ValueShape::Items(&ValueShape::NumberArray), default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| {
                    if let Some(rows) = v.as_array() {
                        for row in rows {
                            if let Some(vals) = row.as_array() {
                                let sample: Vec<f32> = vals
                                    .iter()
                                    .filter_map(|val| val.as_f64().map(|x| x as f32))
                                    .filter(|x| x.is_finite())
                                    .collect();
                                t.data.push(sample);
                            }
                        }
                    }
                },
        ]
    }
}

codec::define_object_spec! {
    pub(crate) static SPEC: ObjectSpec<BoxPlotChart> {
        doc_section: "",
        finish: |t, _, _| {
            let box_len = t.box_series.len();
            for (i, bs) in t.box_series.iter_mut().enumerate() {
                bs.index.get_or_insert(i);
            }
            for (vi, vs) in t.violin_series.iter_mut().enumerate() {
                vs.index.get_or_insert(box_len + vi);
            }
            t.fill_default();
        },
        fields: [
            "box_series" => ValueShape::ArrayOf(&BOX_SERIES_SPEC.meta), default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::BoxPlot)
                => |t, v, ctx| {
                    if let Some(items) = codec::evaluate_array_of(&BOX_SERIES_SPEC, BoxPlotSeries::default, v, ctx) {
                        t.box_series = items;
                    }
                },
            "violin_series" => ValueShape::ArrayOf(&VIOLIN_SERIES_SPEC.meta), default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::BoxPlot)
                => |t, v, ctx| {
                    if let Some(items) = codec::evaluate_array_of(&VIOLIN_SERIES_SPEC, ViolinSeries::default, v, ctx) {
                        t.violin_series = items;
                    }
                },
            "box_style" => ValueShape::Enum(&["box", "violin", "ridgeline"]), default = DefaultMeta::Str("box"), essential = EssentialMask::bit(ChartId::BoxPlot)
                => |t, v, _| {
                    if let Some(style) = v.as_str() {
                        if style.eq_ignore_ascii_case("violin") {
                            t.box_style = BoxPlotStyle::Violin;
                        } else if style.eq_ignore_ascii_case("ridgeline") {
                            t.box_style = BoxPlotStyle::Ridgeline;
                        } else if style.eq_ignore_ascii_case("box") {
                            t.box_style = BoxPlotStyle::Box;
                        }
                    }
                },
            "inner_box_show" => ValueShape::Bool, default = DefaultMeta::Bool(true), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(b) = scalars::parse_bool(v) { t.inner_box_show = b; } },
            "bandwidth" => ValueShape::Size, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.bandwidth = scalars::parse_f32(v); },
            "ridgeline_overlap" => ValueShape::NumberRange(0.0, 1.0), default = DefaultMeta::Float(0.5), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.ridgeline_overlap = n; } },
        ]
    }
}

impl codec::CoreChartCodec for BoxPlotChart {
    const SPEC: &'static ObjectSpec<Self> = &SPEC;
    fn base_and_y_axis_mut(&mut self) -> (&mut ChartBase, &mut Vec<YAxisConfig>) {
        (&mut self.base, &mut self.y_axis_configs)
    }
}

impl super::adaptive::CoreChartHost for BoxPlotChart {
    fn render_canvas(&self) -> canvas::Result<canvas::Canvas> {
        self.canvas()
    }
    fn extra_data_points(&self, _cap: usize) -> usize {
        let boxes = self.box_series.iter().fold(0usize, |acc, s| {
            acc.saturating_add(s.data.len().saturating_mul(5))
        });
        let violins = self.violin_series.iter().fold(0usize, |acc, v| {
            acc.saturating_add(
                v.data
                    .iter()
                    .fold(0usize, |b, cat| b.saturating_add(cat.len())),
            )
        });
        boxes.saturating_add(violins)
    }
    fn apply_extra_dark_delta(
        &mut self,
        light: &super::theme::Theme,
        dark: &std::sync::Arc<super::theme::Theme>,
    ) {
        if light.y_axis.stroke_color.is_zero()
            && let Some(y0) = self.y_axis_configs.first_mut()
            && y0.stroke_color == light.x_axis.stroke_color
        {
            y0.stroke_color = if dark.y_axis.stroke_color.is_zero() {
                dark.x_axis.stroke_color
            } else {
                dark.y_axis.stroke_color
            };
        }
    }
}

impl std::ops::Deref for BoxPlotChart {
    type Target = ChartBase;
    fn deref(&self) -> &ChartBase {
        &self.base
    }
}
impl std::ops::DerefMut for BoxPlotChart {
    fn deref_mut(&mut self) -> &mut ChartBase {
        &mut self.base
    }
}

enum PreparedCell {
    Box([f32; 5]),
    Violin {
        summary: [f32; 5],
        scaled_sorted: Vec<f64>,
    },
}

struct PreparedSeries {
    name: String,
    color_index: usize,
    cells: Vec<Option<PreparedCell>>,
}

struct RidgeFrame<'a> {
    peak_height: f32,
    plot_w: f32,
    stroke_w: f32,
    x_axis_values: &'a AxisValues,
}

struct RidgeRow<'a> {
    label: String,
    color: Color,
    summary: Option<[f32; 5]>,
    scaled_sorted: Option<&'a [f64]>,
}

fn violin_kde_steps_and_iqr(scaled_sorted: &[f64]) -> (usize, f64, bool, f64, f64) {
    let s_min = scaled_sorted[0];
    let s_max = *scaled_sorted.last().unwrap();
    let span = s_max - s_min;
    let q1 = kde::quantile_sorted(scaled_sorted, 0.25);
    let q3 = kde::quantile_sorted(scaled_sorted, 0.75);
    let iqr = q3 - q1;
    let robust_iqr = if iqr > 1e-9 {
        iqr
    } else if scaled_sorted.len() >= 4 {
        span * 0.04
    } else {
        span
    };
    let stretched = robust_iqr > 1e-9 && span > robust_iqr * 5.0;
    let steps = if stretched {
        ((span / robust_iqr * 12.0).ceil() as usize).clamp(VIOLIN_STEPS, 256)
    } else {
        VIOLIN_STEPS
    };
    (steps, robust_iqr, stretched, q1, q3)
}

fn violin_kde_steps(scaled_sorted: &[f64]) -> usize {
    violin_kde_steps_and_iqr(scaled_sorted).0
}

fn compute_tapered_density(
    scaled_sorted: &[f64],
    (eval_lo, eval_hi): (f64, f64),
    bw_override: Option<f64>,
) -> Vec<(f64, f64)> {
    let s_min = scaled_sorted[0];
    let s_max = *scaled_sorted.last().unwrap();
    let span = s_max - s_min;
    let (steps, robust_iqr, stretched, q1, q3) = violin_kde_steps_and_iqr(scaled_sorted);
    let densities = kde::density_1d(scaled_sorted, (eval_lo, eval_hi), steps, bw_override);
    let h_eff = bw_override
        .filter(|b| b.is_finite() && *b > 0.0)
        .unwrap_or_else(|| kde::bandwidth_1d(scaled_sorted, span, steps))
        .max(span / steps as f64);
    let lo_fence = q1 - 1.5 * robust_iqr;
    let hi_fence = q3 + 1.5 * robust_iqr;
    let upper_outlier_tip = stretched && s_max > q3 + 3.0 * robust_iqr;
    let lower_outlier_tip = stretched && s_min < q1 - 3.0 * robust_iqr;
    let upper_tip_w = (2.5 * h_eff)
        .min((s_max - hi_fence).max(0.0))
        .max(span / steps as f64);
    let lower_tip_w = (2.5 * h_eff)
        .min((lo_fence - s_min).max(0.0))
        .max(span / steps as f64);

    let peak = densities.iter().copied().fold(0.0_f64, f64::max).max(1e-12);
    let eval_span = eval_hi - eval_lo;
    let mut profile = Vec::with_capacity(steps + 1);
    for (j, &density) in densities.iter().enumerate() {
        let s = eval_lo + eval_span * (j as f64 / steps as f64);
        let mut rel = density / peak;
        if stretched {
            if s > hi_fence {
                let z = (s - hi_fence) / robust_iqr;
                rel /= 1.0 + z.sqrt() * 0.9;
                if upper_outlier_tip {
                    rel *= ((s_max - s) / upper_tip_w).clamp(0.0, 1.0);
                }
            } else if s < lo_fence {
                let z = (lo_fence - s) / robust_iqr;
                rel /= 1.0 + z.sqrt() * 0.9;
                if lower_outlier_tip {
                    rel *= ((s - s_min) / lower_tip_w).clamp(0.0, 1.0);
                }
            }
        }
        profile.push((s, rel));
    }
    profile
}

fn interpolate_profile_rel(profile: &[(f64, f64)], s: f64) -> f64 {
    if profile.is_empty() {
        return 0.0;
    }
    if s <= profile[0].0 {
        return profile[0].1;
    }
    for win in profile.windows(2) {
        let (s0, r0) = win[0];
        let (s1, r1) = win[1];
        if s <= s1 {
            let span = (s1 - s0).max(1e-12);
            let t = ((s - s0) / span).clamp(0.0, 1.0);
            return r0 + (r1 - r0) * t;
        }
    }
    profile.last().map_or(0.0, |p| p.1)
}

struct CellDraw<'a> {
    name: &'a str,
    ci: usize,
    cx: f32,
    width: f32,
    color: Color,
    stroke_w: f32,
    y_axis_values: &'a AxisValues,
    axis_height: f32,
}

fn join_trigger_class(anim_class: Option<&str>, is_trigger: bool) -> Option<String> {
    match (anim_class, is_trigger) {
        (Some(a), true) => Some(format!("{a} ct-trigger")),
        (Some(a), false) => Some(a.to_string()),
        (None, true) => Some("ct-trigger".to_string()),
        (None, false) => None,
    }
}

fn merge_inline_style(base: Option<String>, extra: Option<&str>) -> Option<String> {
    match (base, extra) {
        (Some(s), Some(e)) => Some(format!("{s};{e}")),
        (Some(s), None) => Some(s),
        (None, Some(e)) => Some(e.to_string()),
        (None, None) => None,
    }
}

fn to_scale_val(scale: &AxisScale, v: f32) -> Option<f64> {
    if !v.is_finite() || v == NIL_VALUE {
        return None;
    }
    match scale {
        AxisScale::Linear => Some(f64::from(v)),
        AxisScale::Log(base) => (v > 0.0).then(|| f64::from(v).log(f64::from(*base))),
    }
}

fn from_scale_val(scale: &AxisScale, s: f64) -> f32 {
    match scale {
        AxisScale::Linear => s as f32,
        AxisScale::Log(base) => f64::from(*base).powf(s) as f32,
    }
}

fn box_cell_dataset(
    name: &str,
    category: Option<&String>,
    [v_min, v_q1, v_med, v_q3, v_max]: [f32; 5],
) -> Vec<(String, String)> {
    vec![
        ("series".to_string(), name.to_string()),
        (
            "category".to_string(),
            category.cloned().unwrap_or_default(),
        ),
        ("min".to_string(), format_float(v_min)),
        ("q1".to_string(), format_float(v_q1)),
        ("median".to_string(), format_float(v_med)),
        ("q3".to_string(), format_float(v_q3)),
        ("max".to_string(), format_float(v_max)),
    ]
}

impl BoxPlotChart {
    fn fill_default(&mut self) {
        // Sync series_list from box_series and violin_series so legend and color-cycling work.
        if self.series_list.is_empty() {
            let mut series_list = vec![];
            for (i, bs) in self.box_series.iter().enumerate() {
                let mut s = Series::new(bs.name.clone(), vec![]);
                s.index = Some(bs.index.unwrap_or(i));
                series_list.push(s);
            }
            for (vi, vs) in self.violin_series.iter().enumerate() {
                let mut s = Series::new(vs.name.clone(), vec![]);
                s.index = Some(vs.index.unwrap_or(self.box_series.len() + vi));
                series_list.push(s);
            }
            self.series_list = series_list;
        }
        let x_stroke = self.x_axis.stroke_color;
        if let Some(y0) = self.y_axis_configs.first_mut()
            && y0.stroke_color.is_zero()
        {
            y0.stroke_color = x_stroke;
        }
    }

    /// Creates a box plot chart with the given theme.
    pub fn new_with_theme(
        box_series: Vec<BoxPlotSeries>,
        x_axis_data: Vec<String>,
        theme: &str,
    ) -> BoxPlotChart {
        let mut c = BoxPlotChart {
            box_series,
            ..Default::default()
        };
        c.x_axis.data = x_axis_data;
        c.base.fill_theme(get_theme(theme), &mut c.y_axis_configs);
        c.fill_default();
        c
    }

    /// Creates a box plot chart with the default theme.
    pub fn new(box_series: Vec<BoxPlotSeries>, x_axis_data: Vec<String>) -> BoxPlotChart {
        BoxPlotChart::new_with_theme(box_series, x_axis_data, &get_default_theme_name())
    }

    /// Creates a violin plot chart from raw sample series with the given theme.
    pub fn new_violin_with_theme(
        violin_series: Vec<ViolinSeries>,
        x_axis_data: Vec<String>,
        theme: &str,
    ) -> BoxPlotChart {
        let mut c = BoxPlotChart {
            violin_series,
            box_style: BoxPlotStyle::Violin,
            ..Default::default()
        };
        c.x_axis.data = x_axis_data;
        c.base.fill_theme(get_theme(theme), &mut c.y_axis_configs);
        c.fill_default();
        c
    }

    /// Creates a violin plot chart from raw sample series with the default theme.
    pub fn new_violin(violin_series: Vec<ViolinSeries>, x_axis_data: Vec<String>) -> BoxPlotChart {
        BoxPlotChart::new_violin_with_theme(violin_series, x_axis_data, &get_default_theme_name())
    }

    /// Creates a box plot chart from JSON options.
    pub fn from_json(json: &str) -> canvas::Result<BoxPlotChart> {
        let value: serde_json::Value = serde_json::from_str(json)?;
        Self::from_value_checked(&value, false)
    }
    #[allow(dead_code)]
    pub(crate) fn from_value(value: &serde_json::Value) -> canvas::Result<BoxPlotChart> {
        Self::from_value_checked(value, false)
    }
    pub(crate) fn from_value_checked(
        value: &serde_json::Value,
        _prevalidated: bool,
    ) -> canvas::Result<BoxPlotChart> {
        codec::decode_core(value, &[&codec::shared::ENVELOPE_META])
    }

    pub(crate) fn account_limits(&self, acc: &mut LimitAccountant<'_>) -> DiagResult<()> {
        let y_scale = get_y_axis_config(&self.y_axis_configs, 0).scale;
        let (prepared, _) = self.prepare_series(&y_scale);
        let mut kde_work = 0u64;
        for ps in &prepared {
            for cell in ps.cells.iter().flatten() {
                if let PreparedCell::Violin { scaled_sorted, .. } = cell {
                    let s_min = scaled_sorted[0];
                    let s_max = *scaled_sorted.last().unwrap();
                    if (s_max - s_min).abs() >= 1e-9 {
                        let steps = violin_kde_steps(scaled_sorted) as u64;
                        kde_work = kde_work.saturating_add(
                            (scaled_sorted.len() as u64).saturating_mul(steps.saturating_add(1)),
                        );
                    }
                }
            }
        }
        if kde_work > 0 {
            let field = if !self.violin_series.is_empty() {
                "violin_series"
            } else {
                "box_series"
            };
            acc.charge_constructive_work(field, "violin 1D KDE", kde_work)?;
        }
        Ok(())
    }

    fn anim_attrs(&self, step: usize) -> (Option<String>, Option<String>) {
        match self.animation {
            Some(ref anim) => (Some("box-anim".to_string()), Some(anim.delay_style(step))),
            None => (None, None),
        }
    }

    fn finish_canvas(&self, c: canvas::Canvas) -> canvas::Result<canvas::Canvas> {
        let mut css = String::new();
        if let Some(ref anim) = self.animation {
            css.push_str(&format!(
                "@keyframes box-in{{from{{opacity:0}}to{{opacity:1}}}} \
                 .box-anim{{animation:box-in {}ms {} both}} {REDUCED_MOTION_STYLE}",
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

    fn draw_box_cell(&self, data_c: &mut canvas::Canvas, cell: CellDraw<'_>, summary: [f32; 5]) {
        let [v_min, v_q1, v_med, v_q3, v_max] = summary;
        let fill_color = cell.color.with_alpha(80);
        let cap_half = cell.width * 0.3;

        let y_min = cell
            .y_axis_values
            .get_offset_height(v_min, cell.axis_height);
        let y_q1 = cell.y_axis_values.get_offset_height(v_q1, cell.axis_height);
        let y_med = cell
            .y_axis_values
            .get_offset_height(v_med, cell.axis_height);
        let y_q3 = cell.y_axis_values.get_offset_height(v_q3, cell.axis_height);
        let y_max = cell
            .y_axis_values
            .get_offset_height(v_max, cell.axis_height);

        let box_left = cell.cx - cell.width / 2.0;
        let box_top = y_q3; // Q3 is higher value → lower y pixel
        let box_height = (y_q1 - y_q3).abs();

        let (anim_class, anim_style) = self.anim_attrs(cell.ci);
        let tooltip_text = self.summary_tooltip(cell.name, summary);
        let rect_class = join_trigger_class(anim_class.as_deref(), tooltip_text.is_some());
        data_c.rect(Rect {
            fill: Some(Fill::Solid(fill_color)),
            color: Some(cell.color),
            left: box_left,
            top: box_top,
            width: cell.width,
            height: box_height,
            title: tooltip_text.clone(),
            class: rect_class,
            style: anim_style.clone(),
            dataset: box_cell_dataset(cell.name, self.x_axis.data.get(cell.ci), summary),
            ..Default::default()
        });
        if let Some(text) = tooltip_text {
            data_c.text(Text {
                text,
                class: Some("ct-tip".to_string()),
                font_weight: self.tooltip.font.weight.clone(),
                font_family: Some(self.font_family.clone()),
                font_color: Some(self.tooltip_font_color(self.series.label.font.color)),
                font_size: Some(self.tooltip_font_size(self.series.label.font.size)),
                x: Some(cell.cx),
                y: Some(y_max),
                dy: Some(-6.0),
                text_anchor: Some("middle".to_string()),
                ..Default::default()
            });
        }

        // Median line
        data_c.line(Line {
            color: Some(cell.color),
            stroke_width: cell.stroke_w + 1.0,
            left: box_left,
            right: box_left + cell.width,
            top: y_med,
            bottom: y_med,
            class: anim_class.clone(),
            style: anim_style.clone(),
            ..Default::default()
        });

        // Upper whisker Q3 → max
        data_c.line(Line {
            color: Some(cell.color),
            stroke_width: cell.stroke_w,
            left: cell.cx,
            right: cell.cx,
            top: y_max,
            bottom: y_q3,
            class: anim_class.clone(),
            style: anim_style.clone(),
            ..Default::default()
        });

        // Lower whisker min → Q1
        data_c.line(Line {
            color: Some(cell.color),
            stroke_width: cell.stroke_w,
            left: cell.cx,
            right: cell.cx,
            top: y_q1,
            bottom: y_min,
            class: anim_class.clone(),
            style: anim_style.clone(),
            ..Default::default()
        });

        // Upper cap at max
        data_c.line(Line {
            color: Some(cell.color),
            stroke_width: cell.stroke_w,
            left: cell.cx - cap_half,
            right: cell.cx + cap_half,
            top: y_max,
            bottom: y_max,
            class: anim_class.clone(),
            style: anim_style.clone(),
            ..Default::default()
        });

        // Lower cap at min
        data_c.line(Line {
            color: Some(cell.color),
            stroke_width: cell.stroke_w,
            left: cell.cx - cap_half,
            right: cell.cx + cap_half,
            top: y_min,
            bottom: y_min,
            class: anim_class,
            style: anim_style,
            ..Default::default()
        });
    }

    fn summary_tooltip(
        &self,
        name: &str,
        [v_min, v_q1, v_med, v_q3, v_max]: [f32; 5],
    ) -> Option<String> {
        self.tooltip.show.then(|| {
            format!(
                "{}: {} / {} / {} / {} / {}",
                name,
                format_float(v_min),
                format_float(v_q1),
                format_float(v_med),
                format_float(v_q3),
                format_float(v_max)
            )
        })
    }

    fn draw_violin_cell(
        &self,
        data_c: &mut canvas::Canvas,
        cell: CellDraw<'_>,
        summary: [f32; 5],
        scaled_sorted: &[f64],
    ) -> canvas::Result<()> {
        let [v_min, v_q1, v_med, v_q3, v_max] = summary;
        let fill_color = cell.color.with_alpha(self.fill_alpha(88));
        let max_half_w = cell.width * 0.5;

        let y_min = cell
            .y_axis_values
            .get_offset_height(v_min, cell.axis_height);
        let y_q1 = cell.y_axis_values.get_offset_height(v_q1, cell.axis_height);
        let y_med = cell
            .y_axis_values
            .get_offset_height(v_med, cell.axis_height);
        let y_q3 = cell.y_axis_values.get_offset_height(v_q3, cell.axis_height);
        let y_max = cell
            .y_axis_values
            .get_offset_height(v_max, cell.axis_height);

        let (anim_class, anim_style) = self.anim_attrs(cell.ci);
        let tooltip_text = self.summary_tooltip(cell.name, summary);
        let dataset = box_cell_dataset(cell.name, self.x_axis.data.get(cell.ci), summary);

        let s_min = scaled_sorted[0];
        let s_max = *scaled_sorted.last().unwrap();
        if (s_max - s_min).abs() < 1e-9 {
            data_c.line(Line {
                color: Some(cell.color),
                stroke_width: cell.stroke_w + 1.0,
                left: cell.cx - max_half_w * 0.6,
                right: cell.cx + max_half_w * 0.6,
                top: y_med,
                bottom: y_med,
                class: anim_class.clone(),
                style: anim_style.clone(),
                ..Default::default()
            });
            if let Some(ref tip) = tooltip_text {
                data_c.rect(Rect {
                    fill: Some(Color::transparent().into()),
                    left: cell.cx - max_half_w * 0.6,
                    top: y_med - 6.0,
                    width: (max_half_w * 1.2).max(1.0),
                    height: 12.0,
                    class: Some("ct-trigger".to_string()),
                    style: Some("pointer-events:all".to_string()),
                    title: Some(tip.clone()),
                    dataset,
                    ..Default::default()
                });
            }
        } else {
            let profile = compute_tapered_density(
                scaled_sorted,
                (s_min, s_max),
                self.bandwidth.map(f64::from),
            );
            let steps = profile.len() - 1;
            let mut points = Vec::with_capacity(2 * (steps + 1));
            let mut y_coords = Vec::with_capacity(steps + 1);
            let mut half_widths = Vec::with_capacity(steps + 1);
            for (s, rel) in profile {
                let val = from_scale_val(&cell.y_axis_values.scale, s);
                let y = cell.y_axis_values.get_offset_height(val, cell.axis_height);
                let hw = max_half_w * rel as f32;
                y_coords.push(y);
                half_widths.push(hw);
                points.push(Point::from((cell.cx + hw, y)));
            }
            for j in (0..=steps).rev() {
                points.push(Point::from((cell.cx - half_widths[j], y_coords[j])));
            }
            let base_style = (cell.stroke_w > 1.0)
                .then(|| format!("stroke-width:{}", format_float(cell.stroke_w)));
            data_c.polygon(Polygon {
                color: Some(cell.color),
                fill: Some(fill_color),
                points,
                class: join_trigger_class(anim_class.as_deref(), tooltip_text.is_some()),
                style: merge_inline_style(base_style, anim_style.as_deref()),
                title: tooltip_text.clone(),
                dataset,
                ..Default::default()
            });
        }

        if let Some(text) = tooltip_text {
            data_c.text(Text {
                text,
                class: Some("ct-tip".to_string()),
                font_weight: self.tooltip.font.weight.clone(),
                font_family: Some(self.font_family.clone()),
                font_color: Some(self.tooltip_font_color(self.series.label.font.color)),
                font_size: Some(self.tooltip_font_size(self.series.label.font.size)),
                x: Some(cell.cx),
                y: Some(y_max.min(y_min)),
                dy: Some(-6.0),
                text_anchor: Some("middle".to_string()),
                ..Default::default()
            });
        }

        if self.inner_box_show {
            let spine_top = y_max.min(y_min);
            let spine_bottom = y_max.max(y_min);
            if (spine_bottom - spine_top).abs() > 0.5 {
                data_c.line(Line {
                    color: Some(cell.color),
                    stroke_width: cell.stroke_w,
                    left: cell.cx,
                    right: cell.cx,
                    top: spine_top,
                    bottom: spine_bottom,
                    class: anim_class.clone(),
                    style: anim_style.clone(),
                    ..Default::default()
                });
            }
            let inner_w = (cell.width * 0.16).clamp(3.0, 8.0);
            let box_top = y_q1.min(y_q3);
            let box_bottom = y_q1.max(y_q3);
            if (box_bottom - box_top).abs() > 0.5 {
                data_c.rect(Rect {
                    fill: Some(Fill::Solid(cell.color)),
                    color: Some(cell.color),
                    left: cell.cx - inner_w * 0.5,
                    top: box_top,
                    width: inner_w,
                    height: box_bottom - box_top,
                    class: anim_class.clone(),
                    style: anim_style.clone(),
                    ..Default::default()
                });
            }
            let median_fill = if self.background_color.is_transparent() {
                (255, 255, 255).into()
            } else {
                self.background_color
            };
            data_c.circle(Circle {
                cx: cell.cx,
                cy: y_med,
                r: (inner_w * 0.42).clamp(1.8, 3.2),
                stroke_color: Some(cell.color),
                stroke_width: 1.2,
                fill: Some(median_fill),
                class: anim_class,
                style: anim_style,
                ..Default::default()
            });
        }
        Ok(())
    }

    fn draw_ridgeline_row(
        &self,
        data_c: &mut canvas::Canvas,
        row: &RidgeRow<'_>,
        cat_label: Option<&String>,
        base_y: f32,
        frame: &RidgeFrame<'_>,
        ri: usize,
    ) -> canvas::Result<()> {
        let &RidgeFrame {
            peak_height,
            plot_w,
            stroke_w,
            x_axis_values,
        } = frame;
        let (anim_class, anim_style) = self.anim_attrs(ri);
        let baseline_color = row.color.with_alpha(self.fill_alpha(120));
        data_c.line(Line {
            color: Some(baseline_color),
            stroke_width: (stroke_w * 0.7).max(0.75),
            left: 0.0,
            right: plot_w,
            top: base_y,
            bottom: base_y,
            class: anim_class.clone(),
            style: anim_style.clone(),
            ..Default::default()
        });

        let (Some(summary), Some(scaled_sorted)) = (row.summary, row.scaled_sorted) else {
            return Ok(());
        };
        if scaled_sorted.is_empty() {
            return Ok(());
        }

        let Some(ax_s0) = to_scale_val(&x_axis_values.scale, x_axis_values.min) else {
            return Ok(());
        };
        let Some(ax_s1) = to_scale_val(&x_axis_values.scale, x_axis_values.max) else {
            return Ok(());
        };
        let (ax_s_lo, ax_s_hi) = if ax_s0 <= ax_s1 {
            (ax_s0, ax_s1)
        } else {
            (ax_s1, ax_s0)
        };
        let axis_span_s = (ax_s_hi - ax_s_lo).max(1e-9);

        let s_min = scaled_sorted[0];
        let s_max = *scaled_sorted.last().unwrap();
        let bw_override = self.bandwidth.map(f64::from);

        let profile: Vec<(f64, f64)> = if (s_max - s_min).abs() < 1e-9 {
            let delta = bw_override
                .filter(|b| b.is_finite() && *b > 0.0)
                .unwrap_or(axis_span_s * 0.025)
                .clamp(axis_span_s * 0.008, axis_span_s * 0.15);
            let lo = (s_min - 3.0 * delta).clamp(ax_s_lo, ax_s_hi);
            let hi = (s_min + 3.0 * delta).clamp(ax_s_lo, ax_s_hi);
            if hi <= lo + 1e-12 {
                return Ok(());
            }
            let steps = 48usize;
            (0..=steps)
                .map(|j| {
                    let s = lo + (hi - lo) * (j as f64 / steps as f64);
                    let rel = if j == 0 || j == steps {
                        0.0
                    } else {
                        (-0.5 * ((s - s_min) / delta).powi(2)).exp()
                    };
                    (s, rel)
                })
                .collect()
        } else {
            let data_span = s_max - s_min;
            let bw_est = bw_override
                .filter(|b| b.is_finite() && *b > 0.0)
                .unwrap_or_else(|| kde::bandwidth_1d(scaled_sorted, data_span, VIOLIN_STEPS))
                .max(data_span / VIOLIN_STEPS as f64);
            let pad = (2.2 * bw_est).min(data_span * 0.45);
            let eval_lo = (s_min - pad).clamp(ax_s_lo, ax_s_hi);
            let eval_hi = (s_max + pad).clamp(ax_s_lo, ax_s_hi);
            let (domain_lo, domain_hi) = if eval_hi > eval_lo + 1e-12 {
                (eval_lo, eval_hi)
            } else {
                (s_min, s_max)
            };
            let mut raw_profile =
                compute_tapered_density(scaled_sorted, (domain_lo, domain_hi), bw_override);
            let last_idx = raw_profile.len().saturating_sub(1);
            let lo_pad = (s_min - domain_lo).max(0.0);
            let hi_pad = (domain_hi - s_max).max(0.0);
            for (j, (s, rel)) in raw_profile.iter_mut().enumerate() {
                if j == 0 || j == last_idx {
                    *rel = 0.0;
                } else {
                    if lo_pad > 1e-12 && *s < s_min {
                        let t = ((*s - domain_lo) / lo_pad).clamp(0.0, 1.0);
                        *rel *= t * t * (3.0 - 2.0 * t);
                    }
                    if hi_pad > 1e-12 && *s > s_max {
                        let t = ((domain_hi - *s) / hi_pad).clamp(0.0, 1.0);
                        *rel *= t * t * (3.0 - 2.0 * t);
                    }
                }
            }
            raw_profile
        };

        let x_of = |s: f64| -> f32 {
            let val = from_scale_val(&x_axis_values.scale, s);
            (plot_w - x_axis_values.get_offset_height(val, plot_w)).clamp(0.0, plot_w)
        };
        let usable_h = peak_height * 0.92;
        let mut points = Vec::with_capacity(profile.len() + 2);
        let mut peak_pt = Point::from((x_of(s_min), base_y));
        let mut best_y = base_y;
        if let Some(&(s0, _)) = profile.first() {
            points.push(Point::from((x_of(s0), base_y)));
        }
        for &(s, rel) in &profile {
            let x = x_of(s);
            let y = (base_y - usable_h * rel.clamp(0.0, 1.0) as f32).max(2.0);
            if y < best_y {
                best_y = y;
                peak_pt = Point::from((x, y));
            }
            points.push(Point::from((x, y)));
        }
        if let Some(&(s_last, _)) = profile.last() {
            points.push(Point::from((x_of(s_last), base_y)));
        }

        let fill_color = row.color.with_alpha(self.fill_alpha(205));
        let tooltip_text = self.summary_tooltip(&row.label, summary);
        let dataset = box_cell_dataset(&row.label, cat_label, summary);
        let base_style =
            (stroke_w > 1.0).then(|| format!("stroke-width:{}", format_float(stroke_w)));
        data_c.polygon(Polygon {
            color: Some(row.color),
            fill: Some(fill_color),
            points,
            class: join_trigger_class(anim_class.as_deref(), tooltip_text.is_some()),
            style: merge_inline_style(base_style, anim_style.as_deref()),
            title: tooltip_text.clone(),
            dataset,
            ..Default::default()
        });
        if let Some(tip) = tooltip_text {
            data_c.text_unmeasured(Text {
                text: tip,
                class: Some("ct-tip".to_string()),
                font_weight: self.tooltip.font.weight.clone(),
                font_family: Some(self.font_family.clone()),
                font_color: Some(self.tooltip_font_color(self.series.label.font.color)),
                font_size: Some(self.tooltip_font_size(self.series.label.font.size)),
                x: Some(peak_pt.x),
                y: Some(peak_pt.y),
                dy: Some(-6.0),
                text_anchor: Some("middle".to_string()),
                ..Default::default()
            });
        }

        if self.inner_box_show
            && let Some(s_med) = to_scale_val(&x_axis_values.scale, summary[2])
        {
            let x_med = x_of(s_med);
            let rel_med = interpolate_profile_rel(&profile, s_med).clamp(0.0, 1.0);
            let y_med = (base_y - usable_h * rel_med as f32).max(2.0);
            if base_y - y_med > 2.0 {
                let tick_color = if row.color.is_light() {
                    Color::from((24, 24, 28))
                } else {
                    Color::from((255, 255, 255))
                };
                data_c.line(Line {
                    color: Some(tick_color.with_alpha(220)),
                    stroke_width: (stroke_w * 0.9).max(1.2),
                    left: x_med,
                    right: x_med,
                    top: y_med + 1.0,
                    bottom: base_y,
                    class: anim_class,
                    style: anim_style,
                    ..Default::default()
                });
            }
        }
        Ok(())
    }

    fn render_ridgeline(&self) -> canvas::Result<canvas::Canvas> {
        let y_axis_config = get_y_axis_config(&self.y_axis_configs, 0);
        let (prepared, all_values) = self.prepare_series(&y_axis_config.scale);
        let num_cats = self
            .x_axis
            .data
            .len()
            .max(prepared.iter().map(|ps| ps.cells.len()).max().unwrap_or(0));

        let mut rows: Vec<RidgeRow<'_>> = Vec::new();
        let mut row_categories: Vec<Option<&String>> = Vec::new();
        if !prepared.is_empty() {
            if num_cats <= 1 {
                for ps in &prepared {
                    let cat0 = self.x_axis.data.first().filter(|s| !s.is_empty());
                    let label = if !ps.name.is_empty() {
                        ps.name.clone()
                    } else {
                        cat0.cloned().unwrap_or_default()
                    };
                    let (summary, scaled_sorted) = match ps.cells.first().and_then(|c| c.as_ref()) {
                        Some(PreparedCell::Violin {
                            summary,
                            scaled_sorted,
                        }) => (Some(*summary), Some(scaled_sorted.as_slice())),
                        _ => (None, None),
                    };
                    rows.push(RidgeRow {
                        label,
                        color: get_color(&self.series.colors, ps.color_index),
                        summary,
                        scaled_sorted,
                    });
                    row_categories.push(cat0);
                }
            } else if prepared.len() == 1 {
                let ps = &prepared[0];
                for ci in 0..num_cats {
                    let cat_opt = self.x_axis.data.get(ci);
                    let label = cat_opt
                        .filter(|s| !s.is_empty())
                        .cloned()
                        .unwrap_or_else(|| format!("Series {}", ci + 1));
                    let (summary, scaled_sorted) = match ps.cells.get(ci).and_then(|c| c.as_ref()) {
                        Some(PreparedCell::Violin {
                            summary,
                            scaled_sorted,
                        }) => (Some(*summary), Some(scaled_sorted.as_slice())),
                        _ => (None, None),
                    };
                    rows.push(RidgeRow {
                        label,
                        color: get_color(&self.series.colors, ci),
                        summary,
                        scaled_sorted,
                    });
                    row_categories.push(cat_opt);
                }
            } else {
                for ci in 0..num_cats {
                    let cat_opt = self.x_axis.data.get(ci);
                    let cat_name = cat_opt.map(|s| s.as_str()).unwrap_or("");
                    for ps in &prepared {
                        let label = if cat_name.is_empty() {
                            ps.name.clone()
                        } else if ps.name.is_empty() {
                            cat_name.to_string()
                        } else {
                            format!("{cat_name}: {}", ps.name)
                        };
                        let (summary, scaled_sorted) =
                            match ps.cells.get(ci).and_then(|c| c.as_ref()) {
                                Some(PreparedCell::Violin {
                                    summary,
                                    scaled_sorted,
                                }) => (Some(*summary), Some(scaled_sorted.as_slice())),
                                _ => (None, None),
                            };
                        rows.push(RidgeRow {
                            label,
                            color: get_color(&self.series.colors, ps.color_index),
                            summary,
                            scaled_sorted,
                        });
                        row_categories.push(cat_opt);
                    }
                }
            }
        }

        let mut c = self.new_canvas();
        let mut axis_top = self.render_header(&mut c);
        let show_legend = self
            .legend
            .show
            .unwrap_or(prepared.len() > 1 && num_cats > 1);
        if show_legend && !self.series_list.is_empty() {
            let entries: Vec<(&str, Color)> = self
                .series_list
                .iter()
                .enumerate()
                .map(|(index, series)| {
                    let color = get_color(&self.series.colors, series.index.unwrap_or(index));
                    (series.name.as_str(), color)
                })
                .collect();
            axis_top += self.render_legend_entries(
                c.child(Box {
                    top: axis_top,
                    ..Default::default()
                }),
                &entries,
            );
        }

        let valid_values: Vec<f32> = all_values
            .into_iter()
            .filter(|&v| to_scale_val(&y_axis_config.scale, v).is_some())
            .collect();
        if rows.is_empty() || valid_values.is_empty() {
            self.render_empty_text(c.child(Box {
                top: axis_top,
                ..Default::default()
            }));
            return Ok(c);
        }

        let mut domain_values = valid_values.clone();
        let d_min = valid_values.iter().copied().fold(f32::INFINITY, f32::min);
        let d_max = valid_values
            .iter()
            .copied()
            .fold(f32::NEG_INFINITY, f32::max);
        let mut domain_params = axis_value_params(&y_axis_config, domain_values.clone(), false);
        if matches!(y_axis_config.scale, AxisScale::Linear) && d_max > d_min {
            let span = d_max - d_min;
            let pad = (span * 0.1).max(1e-3);
            if y_axis_config.min.is_none() {
                if d_min > span * 0.25 {
                    let mag = 10_f32.powi((span / 5.0).log10().floor() as i32);
                    let snapped = ((d_min - pad) / mag).floor() * mag;
                    domain_params.min = Some(snapped.max(0.0));
                } else if d_min < 0.0 {
                    domain_values.push(d_min - pad);
                }
            }
            if y_axis_config.max.is_none() && (d_max + pad > 0.0 || y_axis_config.min.is_some()) {
                domain_values.push(d_max + pad);
            }
            domain_params.data_list = domain_values;
        }
        let x_axis_values = get_axis_values(domain_params);

        let left_axis_width = if self.y_axis_hidden {
            0.0
        } else {
            let mut max_w = 0.0_f32;
            for row in &rows {
                if row.label.is_empty() {
                    continue;
                }
                if let Ok(b) = measure_text_width_family(
                    &self.font_family,
                    y_axis_config.font.size,
                    &row.label,
                ) {
                    max_w = max_w.max(b.width());
                }
            }
            if max_w > 0.0 {
                (max_w + y_axis_config.name_gap + 10.0)
                    .max(DEFAULT_Y_AXIS_WIDTH)
                    .min(c.width() * 0.45)
            } else {
                DEFAULT_Y_AXIS_WIDTH
            }
        };

        let mut plot_root = c.child(Box {
            top: axis_top,
            ..Default::default()
        });
        let axis_titles = self.reserve_axis_titles(
            &mut plot_root,
            std::slice::from_ref(&y_axis_config),
            "",
            false,
        );
        let bottom_axis_height = if self.x_axis.hidden {
            0.0
        } else {
            self.x_axis
                .height
                .max(self.x_axis.font.size + self.x_axis.name_gap + 8.0)
        };
        let plot_w = (plot_root.width() - left_axis_width).max(0.0);
        let plot_h = (plot_root.height() - bottom_axis_height).max(0.0);
        if plot_w <= 0.0 || plot_h <= 0.0 {
            return Ok(c);
        }

        let x_split = x_axis_values.data.len().saturating_sub(1).max(1);
        plot_root
            .child(Box {
                left: left_axis_width,
                bottom: bottom_axis_height,
                ..Default::default()
            })
            .grid(Grid {
                left: 0.0,
                top: 0.0,
                right: plot_w,
                bottom: plot_h,
                color: Some(self.grid.stroke_color),
                stroke_width: self.grid.stroke_width,
                stroke_dash_array: self.grid.stroke_dash_array.clone(),
                verticals: x_split,
                hidden_verticals: vec![0],
                ..Default::default()
            });

        if !self.x_axis.hidden {
            let mut ax = plot_root.child(Box {
                left: left_axis_width,
                top: plot_h,
                ..Default::default()
            });
            if let Some(m) = self.x_axis.margin {
                ax = ax.child(m);
            }
            ax.axis(Axis {
                position: Position::Bottom,
                height: bottom_axis_height,
                width: plot_w,
                split_number: x_split,
                font_family: self.font_family.clone(),
                data: x_axis_values.data.clone(),
                font_color: Some(self.x_axis.font.color),
                font_weight: self.x_axis.font.weight.clone(),
                stroke_color: Some(self.x_axis.stroke_color),
                stroke_width: self.x_axis.stroke_width.unwrap_or(1.0),
                font_size: self.x_axis.font.size,
                name_gap: self.x_axis.name_gap,
                name_rotate: self.x_axis.name_rotate,
                name_align: Align::Left,
                label_overflow: self.x_axis.label_overflow.clone(),
                ..Default::default()
            });
        }

        let overlap = self.ridgeline_overlap.clamp(0.0, 1.0);
        let height_scale = 0.85 + overlap * 1.15;
        let avail_h = (plot_h - 4.0).max(1.0);
        let row_step = avail_h / (height_scale + (rows.len().saturating_sub(1)) as f32);
        let peak_height = (row_step * height_scale).max(4.0);
        let row_baselines: Vec<f32> = (0..rows.len())
            .map(|r| 2.0 + peak_height + r as f32 * row_step)
            .collect();

        if !self.y_axis_hidden {
            let row_labels: Vec<String> = rows.iter().map(|r| r.label.clone()).collect();
            plot_root
                .child(y_axis_config.margin.unwrap_or_default())
                .axis(Axis {
                    position: Position::Left,
                    height: plot_h,
                    width: left_axis_width,
                    split_number: rows.len().max(1),
                    font_family: self.font_family.clone(),
                    stroke_color: Some(y_axis_config.stroke_color),
                    stroke_width: y_axis_config.stroke_width.unwrap_or(1.0),
                    name_align: y_axis_config.name_align.clone().unwrap_or(Align::Center),
                    name_gap: y_axis_config.name_gap,
                    font_color: Some(y_axis_config.font.color),
                    font_size: y_axis_config.font.size,
                    font_weight: y_axis_config.font.weight.clone(),
                    data: row_labels,
                    tick_positions: Some(row_baselines.clone()),
                    tick_length: 4.0,
                    ..Default::default()
                });
        }

        self.render_axis_titles(
            &axis_titles,
            std::slice::from_ref(&y_axis_config),
            "",
            left_axis_width,
            0.0,
            plot_w,
            plot_h,
        );

        let stroke_w = self.series.stroke_width.max(1.0);
        let mut data_c = plot_root.child(Box {
            left: left_axis_width,
            bottom: bottom_axis_height,
            ..Default::default()
        });
        let ridge_frame = RidgeFrame {
            peak_height,
            plot_w,
            stroke_w,
            x_axis_values: &x_axis_values,
        };
        // Draw rows top-to-bottom so lower rows cleanly occlude upper rows behind them.
        for (ri, ((row, &base_y), &cat_opt)) in rows
            .iter()
            .zip(row_baselines.iter())
            .zip(row_categories.iter())
            .enumerate()
        {
            self.draw_ridgeline_row(&mut data_c, row, cat_opt, base_y, &ridge_frame, ri)?;
        }

        self.finish_canvas(c)
    }

    fn prepare_series(&self, scale: &AxisScale) -> (Vec<PreparedSeries>, Vec<f32>) {
        let mut prepared = Vec::with_capacity(self.box_series.len() + self.violin_series.len());
        let mut all_values = Vec::new();

        for (si, bs) in self.box_series.iter().enumerate() {
            let mut cells = Vec::with_capacity(bs.data.len());
            for entry in &bs.data {
                if self.box_style == BoxPlotStyle::Box {
                    if to_scale_val(scale, entry[0]).is_some()
                        && to_scale_val(scale, entry[4]).is_some()
                    {
                        all_values.push(entry[0]);
                        all_values.push(entry[4]);
                        cells.push(Some(PreparedCell::Box(*entry)));
                    } else {
                        cells.push(None);
                    }
                } else {
                    let mut raw = *entry;
                    raw.sort_by(f32::total_cmp);
                    let [v_min, v_q1, v_med, v_q3, v_max] = raw;
                    let weighted = [v_min, v_q1, v_q1, v_med, v_med, v_med, v_q3, v_q3, v_max];
                    let mut scaled_sorted: Vec<f64> = weighted
                        .iter()
                        .filter_map(|&v| to_scale_val(scale, v))
                        .collect();
                    if scaled_sorted.is_empty() {
                        cells.push(None);
                    } else {
                        scaled_sorted.sort_by(f64::total_cmp);
                        let valid_raw: Vec<f32> = raw
                            .iter()
                            .copied()
                            .filter(|&v| to_scale_val(scale, v).is_some())
                            .collect();
                        let s_summary = if valid_raw.len() == 5 {
                            raw
                        } else {
                            let r64: Vec<f64> = valid_raw.iter().copied().map(f64::from).collect();
                            [
                                kde::quantile_sorted(&r64, 0.0) as f32,
                                kde::quantile_sorted(&r64, 0.25) as f32,
                                kde::quantile_sorted(&r64, 0.50) as f32,
                                kde::quantile_sorted(&r64, 0.75) as f32,
                                kde::quantile_sorted(&r64, 1.0) as f32,
                            ]
                        };
                        all_values.push(s_summary[0]);
                        all_values.push(s_summary[4]);
                        cells.push(Some(PreparedCell::Violin {
                            summary: s_summary,
                            scaled_sorted,
                        }));
                    }
                }
            }
            prepared.push(PreparedSeries {
                name: bs.name.clone(),
                color_index: bs.index.unwrap_or(si),
                cells,
            });
        }

        for (vi, vs) in self.violin_series.iter().enumerate() {
            let mut cells = Vec::with_capacity(vs.data.len());
            for row in &vs.data {
                let mut paired: Vec<(f64, f64)> = row
                    .iter()
                    .filter_map(|&v| to_scale_val(scale, v).map(|s| (f64::from(v), s)))
                    .collect();
                if paired.is_empty() {
                    cells.push(None);
                    continue;
                }
                paired.sort_by(|a, b| a.0.total_cmp(&b.0));
                let raw_sorted: Vec<f64> = paired.iter().map(|&(r, _)| r).collect();
                let mut scaled_sorted: Vec<f64> = paired.iter().map(|&(_, s)| s).collect();
                scaled_sorted.sort_by(f64::total_cmp);
                let summary = [
                    kde::quantile_sorted(&raw_sorted, 0.0) as f32,
                    kde::quantile_sorted(&raw_sorted, 0.25) as f32,
                    kde::quantile_sorted(&raw_sorted, 0.50) as f32,
                    kde::quantile_sorted(&raw_sorted, 0.75) as f32,
                    kde::quantile_sorted(&raw_sorted, 1.0) as f32,
                ];
                all_values.push(summary[0]);
                all_values.push(summary[4]);
                cells.push(Some(PreparedCell::Violin {
                    summary,
                    scaled_sorted,
                }));
            }
            prepared.push(PreparedSeries {
                name: vs.name.clone(),
                color_index: vs.index.unwrap_or(self.box_series.len() + vi),
                cells,
            });
        }

        (prepared, all_values)
    }

    fn setup_axes_and_grid(
        &self,
        all_values: Vec<f32>,
    ) -> Result<(canvas::Canvas, AxisValues, f32, f32, f32), std::boxed::Box<canvas::Canvas>> {
        let mut c = self.new_canvas();
        let mut x_axis_height = self.x_axis.height;
        if self.x_axis.hidden {
            x_axis_height = 0.0;
        }
        let axis_top = self.render_header(&mut c);
        let titles =
            self.reserve_axis_titles(&mut c, &self.y_axis_configs, &self.x_axis.title, false);

        if all_values.is_empty() {
            return Err(std::boxed::Box::new(c));
        }

        let y_axis_config = get_y_axis_config(&self.y_axis_configs, 0);
        let y_axis_values = get_axis_values(axis_value_params(&y_axis_config, all_values, true));

        let y_axis_width = if self.y_axis_hidden {
            0.0
        } else if let Some(w) = y_axis_config.width {
            w
        } else {
            // A log axis of no values has no labels to be as wide as.
            let formatter = y_axis_config.formatter.clone().unwrap_or_default();
            y_axis_values
                .data
                .first()
                .and_then(|label| {
                    let label = format_string(label, &formatter);
                    measure_text_width_family(&self.font_family, y_axis_config.font.size, &label)
                        .ok()
                })
                .map(|b| b.width() + 5.0)
                .unwrap_or(DEFAULT_Y_AXIS_WIDTH)
        };

        // Further in, where the plot is to line up with others.
        let (y_axis_width, right) = self.fit_plot(&c, y_axis_width, 0.0);
        let axis_height = c.height() - x_axis_height - axis_top;
        let axis_width = c.width() - y_axis_width - right;
        self.render_axis_titles(
            &titles,
            &self.y_axis_configs,
            &self.x_axis.title,
            y_axis_width,
            axis_top,
            axis_width,
            axis_height,
        );

        if axis_top > 0.0 {
            c = c.child(Box {
                top: axis_top,
                ..Default::default()
            });
        }

        // Grid
        self.render_grid(
            c.child(Box {
                left: y_axis_width,
                ..Default::default()
            }),
            &self.y_axis_configs,
            &y_axis_values.data,
            axis_width,
            axis_height,
        );

        // Y axis
        if !self.y_axis_hidden {
            self.render_y_axis(
                c.child(Box::default()),
                &self.y_axis_configs,
                y_axis_values.data.clone(),
                axis_height,
                y_axis_width,
                0,
            );
        }

        // X axis
        if !self.x_axis.hidden {
            self.render_x_axis(
                c.child(Box {
                    top: c.height() - x_axis_height,
                    left: y_axis_width,
                    ..Default::default()
                }),
                self.x_axis.data.clone(),
                axis_width,
            );
        }

        Ok((c, y_axis_values, y_axis_width, axis_width, axis_height))
    }

    /// Renders the chart to an SVG string.
    pub fn svg(&self) -> canvas::Result<String> {
        super::adaptive::render_adaptive_svg(self)
    }
    /// Lays the chart out on a canvas, whose components [`svg`](Self::svg)
    /// serialises: a renderer other than SVG draws them from here.
    pub fn canvas(&self) -> canvas::Result<canvas::Canvas> {
        if self.series_list.is_empty()
            && (!self.box_series.is_empty() || !self.violin_series.is_empty())
        {
            let mut chart = self.clone();
            chart.fill_default();
            return chart.canvas();
        }

        // Classic box-only fast path preserves all existing box plot outputs identically.
        if self.violin_series.is_empty() && self.box_style == BoxPlotStyle::Box {
            let mut all_values: Vec<f32> = vec![];
            for bs in &self.box_series {
                for entry in &bs.data {
                    all_values.push(entry[0]); // min
                    all_values.push(entry[4]); // max
                }
            }
            let (c, y_axis_values, y_axis_width, axis_width, axis_height) =
                match self.setup_axes_and_grid(all_values) {
                    Ok(ok) => ok,
                    Err(canvas) => return Ok(*canvas),
                };

            let num_cats = self.x_axis.data.len().max(
                self.box_series
                    .iter()
                    .map(|bs| bs.data.len())
                    .max()
                    .unwrap_or(0),
            );
            if num_cats == 0 {
                return Ok(c);
            }

            let num_series = self.box_series.len();
            let col_w = axis_width / num_cats as f32;
            // step = spacing between adjacent box centres; box_w = rendered width (80% of step)
            let total_boxes_w = col_w * 0.6_f32;
            let box_step = if num_series > 0 {
                total_boxes_w / num_series as f32
            } else {
                total_boxes_w
            };
            let box_w = box_step * 0.8;
            let stroke_w = self.series.stroke_width.max(1.0);

            let mut data_c = c.child(Box {
                left: y_axis_width,
                ..Default::default()
            });

            for (si, bs) in self.box_series.iter().enumerate() {
                let color = get_color(&self.series.colors, bs.index.unwrap_or(si));
                for (ci, entry) in bs.data.iter().enumerate() {
                    if ci >= num_cats {
                        break;
                    }
                    let cat_cx = col_w * (ci as f32 + 0.5);
                    let series_offset = (si as f32 - (num_series as f32 - 1.0) / 2.0) * box_step;
                    let cx = cat_cx + series_offset;
                    self.draw_box_cell(
                        &mut data_c,
                        CellDraw {
                            name: &bs.name,
                            ci,
                            cx,
                            width: box_w,
                            color,
                            stroke_w,
                            y_axis_values: &y_axis_values,
                            axis_height,
                        },
                        *entry,
                    );
                }
            }

            return self.finish_canvas(c);
        }

        self.account_limits(&mut LimitAccountant::Runtime)
            .map_err(|d| (*d).into_error())?;
        if self.box_style == BoxPlotStyle::Ridgeline {
            return self.render_ridgeline();
        }

        let y_axis_config = get_y_axis_config(&self.y_axis_configs, 0);
        let (prepared, all_values) = self.prepare_series(&y_axis_config.scale);
        let (c, y_axis_values, y_axis_width, axis_width, axis_height) =
            match self.setup_axes_and_grid(all_values) {
                Ok(ok) => ok,
                Err(canvas) => return Ok(*canvas),
            };

        let num_cats = self
            .x_axis
            .data
            .len()
            .max(prepared.iter().map(|ps| ps.cells.len()).max().unwrap_or(0));
        if num_cats == 0 {
            return Ok(c);
        }

        let num_series = prepared.len();
        let col_w = axis_width / num_cats as f32;
        let total_w = col_w * 0.72_f32;
        let slot_step = if num_series > 0 {
            total_w / num_series as f32
        } else {
            total_w
        };
        let violin_w = slot_step * 0.88;
        let box_w = slot_step * 0.8;
        let stroke_w = self.series.stroke_width.max(1.0);

        let mut data_c = c.child(Box {
            left: y_axis_width,
            ..Default::default()
        });

        for (slot_idx, ps) in prepared.iter().enumerate() {
            let color = get_color(&self.series.colors, ps.color_index);
            for (ci, maybe_cell) in ps.cells.iter().enumerate() {
                if ci >= num_cats {
                    break;
                }
                let Some(cell) = maybe_cell else {
                    continue;
                };
                let cat_cx = col_w * (ci as f32 + 0.5);
                let series_offset = (slot_idx as f32 - (num_series as f32 - 1.0) / 2.0) * slot_step;
                let cx = cat_cx + series_offset;
                match cell {
                    PreparedCell::Box(summary) => self.draw_box_cell(
                        &mut data_c,
                        CellDraw {
                            name: &ps.name,
                            ci,
                            cx,
                            width: box_w,
                            color,
                            stroke_w,
                            y_axis_values: &y_axis_values,
                            axis_height,
                        },
                        *summary,
                    ),
                    PreparedCell::Violin {
                        summary,
                        scaled_sorted,
                    } => self.draw_violin_cell(
                        &mut data_c,
                        CellDraw {
                            name: &ps.name,
                            ci,
                            cx,
                            width: violin_w,
                            color,
                            stroke_w,
                            y_axis_values: &y_axis_values,
                            axis_height,
                        },
                        *summary,
                        scaled_sorted,
                    )?,
                }
            }
        }

        self.finish_canvas(c)
    }
}

#[cfg(test)]
mod tests {
    use super::{BoxPlotChart, BoxPlotSeries};

    fn make_box_plot() -> BoxPlotChart {
        BoxPlotChart::new(
            vec![
                BoxPlotSeries {
                    name: "Series A".to_string(),
                    data: vec![
                        [3.0, 10.0, 18.0, 28.0, 40.0],
                        [5.0, 14.0, 22.0, 32.0, 45.0],
                        [1.0, 8.0, 15.0, 24.0, 35.0],
                        [6.0, 12.0, 20.0, 30.0, 42.0],
                    ],
                    index: None,
                },
                BoxPlotSeries {
                    name: "Series B".to_string(),
                    data: vec![
                        [5.0, 13.0, 21.0, 31.0, 43.0],
                        [2.0, 9.0, 17.0, 26.0, 38.0],
                        [4.0, 11.0, 19.0, 29.0, 41.0],
                        [7.0, 15.0, 23.0, 33.0, 46.0],
                    ],
                    index: None,
                },
            ],
            vec![
                "Category A".to_string(),
                "Category B".to_string(),
                "Category C".to_string(),
                "Category D".to_string(),
            ],
        )
    }

    #[test]
    fn box_plot_chart_basic() {
        assert_snapshot!("box_plot_chart/basic.svg", make_box_plot().svg().unwrap());
    }

    #[test]
    fn box_plot_chart_basic_json() {
        let chart = BoxPlotChart::from_json(
            r##"{
                "title_text": "Box Plot",
                "x_axis_data": ["Cat A", "Cat B", "Cat C"],
                "box_series": [
                    {
                        "name": "Group 1",
                        "data": [
                            [3, 10, 18, 28, 40],
                            [5, 14, 22, 32, 45],
                            [1,  8, 15, 24, 35]
                        ]
                    },
                    {
                        "name": "Group 2",
                        "data": [
                            [5, 13, 21, 31, 43],
                            [2,  9, 17, 26, 38],
                            [4, 11, 19, 29, 41]
                        ]
                    }
                ]
            }"##,
        )
        .unwrap();
        assert_snapshot!("box_plot_chart/basic_json.svg", chart.svg().unwrap());
    }

    // `x_axis.hidden` / `y_axis_hidden` must be honored from JSON (previously
    // parsed nowhere, so `svg()` ignored them).
    #[test]
    fn box_plot_axis_hidden_from_json() {
        let hidden = BoxPlotChart::from_json(
            r##"{
                "x_axis_data": ["A"],
                "x_axis_hidden": true,
                "y_axis_hidden": true,
                "box_series": [{"name": "G", "data": [[1, 2, 3, 4, 5]]}]
            }"##,
        )
        .unwrap();
        assert!(hidden.x_axis.hidden, "x_axis_hidden must be parsed");
        assert!(hidden.y_axis_hidden, "y_axis_hidden must be parsed");

        let shown = BoxPlotChart::from_json(
            r##"{
                "x_axis_data": ["A"],
                "box_series": [{"name": "G", "data": [[1, 2, 3, 4, 5]]}]
            }"##,
        )
        .unwrap();
        // Hiding the axes must actually change the rendered output.
        assert_ne!(hidden.svg().unwrap(), shown.svg().unwrap());
    }
}
