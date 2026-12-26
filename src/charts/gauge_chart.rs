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
use super::theme::{get_default_theme_name, get_theme};
use super::util::*;

/// Emits an exact SVG `<circle>` (for full revolutions) or `<path>` arc
/// (with `A`) instead of a 360-point polyline approximation.
#[allow(clippy::too_many_arguments)]
fn push_gauge_arc(
    body: &mut canvas::Canvas,
    (cx, cy): (f32, f32),
    arc_r: f32,
    start_deg: f32,
    end_deg: f32,
    color: Color,
    stroke_width: f32,
    class: Option<String>,
    style: Option<String>,
    title: Option<String>,
) -> bool {
    let sweep = end_deg - start_deg;
    if !arc_r.is_finite() || arc_r <= 0.5 || !stroke_width.is_finite() || stroke_width <= 0.0 {
        return false;
    }
    if sweep.abs() >= 359.95 {
        body.circle(Circle {
            cx,
            cy,
            r: arc_r,
            stroke_color: Some(color),
            fill: None,
            stroke_width,
            class,
            style,
            title,
            ..Default::default()
        });
        return true;
    }
    if sweep.abs() <= 0.01 {
        return false;
    }
    let abs_cx = cx + body.margin.left;
    let abs_cy = cy + body.margin.top;
    let p0 = get_pie_point(abs_cx, abs_cy, arc_r, start_deg);
    let p1 = get_pie_point(abs_cx, abs_cy, arc_r, end_deg);
    let mut d = String::with_capacity(48);
    let mut pb = super::path::PathBuilder::new(&mut d);
    pb.move_to(p0.x, p0.y);
    pb.arc_to(
        arc_r,
        arc_r,
        0.0,
        u8::from(sweep.abs() > 180.0),
        u8::from(sweep >= 0.0),
        p1.x,
        p1.y,
    );
    body.append(Component::RawPath(RawPath {
        d,
        fill: None,
        stroke: Some(color),
        stroke_width,
        class,
        style,
        title,
        ..Default::default()
    }));
    true
}

/// Formats a gauge number with at most one decimal (trailing `.0` dropped)
/// and normalizes `-0` to `0`.
fn format_gauge_float(value: f32) -> String {
    let s = format_float(value);
    if s == "-0" { "0".to_string() } else { s }
}

/// A gauge (dial) chart displaying values on a circular scale.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GaugeChart {
    /// The shared chart options (size, series, title/legend, axes); exposed
    /// directly on the chart through `Deref`, e.g. `chart.title.text`.
    pub base: ChartBase,
    y_axis_configs: Vec<YAxisConfig>,

    // ── Gauge-specific ──────────────────────────────────────────────────────
    /// Minimum value on the scale (default: 0).
    pub min: f32,
    /// Maximum value on the scale (default: 100).
    pub max: f32,

    /// Start angle in degrees, measured clockwise from 12 o'clock (default: 225).
    /// E.g. 225 = bottom-left (7:30 position).
    pub start_angle: f32,

    /// Total sweep in degrees clockwise (default: 270).
    pub sweep_angle: f32,

    /// Outer radius in pixels.  0 = auto-computed from available space (default: 0).
    pub radius: f32,

    /// Thickness of the gauge arc in pixels (default: 15).
    pub arc_width: f32,

    /// Color of the unfilled portion of the arc.  Defaults to a light gray.
    pub background_arc_color: Color,

    /// Whether to draw the needle pointer (default: true stored as None → true).
    pub show_pointer: Option<bool>,

    /// Color of the needle.  0 = use first series color.
    pub pointer_color: Color,

    /// Whether to draw min/max labels at the arc ends (default: true stored as None → true).
    pub show_axis_label: Option<bool>,

    /// Number of major tick divisions (default: 5).
    pub split_number: usize,

    /// Value label formatter.  `{c}` is replaced with the current value (default: "{c}").
    pub value_formatter: String,

    /// Decimal places of the series values written on the gauge (the value in
    /// the center, or the list of values), zeros kept: `Some(2)` writes
    /// `94.30`. `None`: at most one, without a trailing zero.
    pub value_precision: Option<usize>,

    /// The values where one segment of the scale ends and the next begins.
    /// With thresholds the arc shows the segments, each in a color of its
    /// own, instead of the progress, and a pointer takes the color of the
    /// segment it points at.
    pub thresholds: Vec<f32>,

    /// The colors of the segments, from the lowest to the highest. Default:
    /// the colors of the series.
    pub colors: Vec<Color>,

    /// Draws every series as a ring of progress of its own, one inside the
    /// other, instead of as pointers on one dial.
    pub multi_ring: bool,
}

/// Gap between the rings of a gauge of several rings.
const RING_GAP: f32 = 4.0;

impl std::ops::Deref for GaugeChart {
    type Target = ChartBase;
    fn deref(&self) -> &ChartBase {
        &self.base
    }
}
impl std::ops::DerefMut for GaugeChart {
    fn deref_mut(&mut self) -> &mut ChartBase {
        &mut self.base
    }
}

codec::define_object_spec! {
    pub(crate) static SPEC: ObjectSpec<GaugeChart> {
        doc_section: "",
        finish: |t, _, _| t.fill_default(),
        fields: [
            "min" => ValueShape::Number, default = DefaultMeta::Int(0), essential = EssentialMask::bit(ChartId::Gauge)
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.min = n; } },
            "max" => ValueShape::Number, default = DefaultMeta::Int(100), essential = EssentialMask::bit(ChartId::Gauge)
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.max = n; } },
            "start_angle" => ValueShape::Number, default = DefaultMeta::Int(225), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.start_angle = n; } },
            "sweep_angle" => ValueShape::Number, default = DefaultMeta::Int(270), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.sweep_angle = n; } },
            "radius" => ValueShape::Number, default = DefaultMeta::Int(0), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.radius = n; } },
            "arc_width" => ValueShape::Number, default = DefaultMeta::Int(15), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.arc_width = n; } },
            "background_arc_color" => ValueShape::Color, default = DefaultMeta::Str("#E6E6E6"), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.background_arc_color = c; } },
            "show_pointer" => ValueShape::Bool, default = DefaultMeta::Bool(true), essential = EssentialMask::NONE
                => |t, v, _| { t.show_pointer = scalars::parse_bool(v); },
            "pointer_color" => ValueShape::Color, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.pointer_color = c; } },
            "show_axis_label" => ValueShape::Bool, default = DefaultMeta::Bool(true), essential = EssentialMask::NONE
                => |t, v, _| { t.show_axis_label = scalars::parse_bool(v); },
            "split_number" => ValueShape::Count, default = DefaultMeta::Int(5), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_usize(v) { t.split_number = n; } },
            "value_formatter" => ValueShape::String, default = DefaultMeta::Str("{c}"), essential = EssentialMask::bit(ChartId::Gauge)
                => |t, v, _| { if let Some(s) = scalars::parse_string(v) { t.value_formatter = s; } },
            "value_precision" => ValueShape::IntRange(0, MAX_AXIS_PRECISION as u64), default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.value_precision = scalars::parse_usize(v); },
            "thresholds" => ValueShape::NumberArray, default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Gauge)
                => |t, v, _| { if let Some(ts) = scalars::parse_f32_slice(v) { t.thresholds = ts; } },
            "colors" => ValueShape::ColorArray, default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Gauge)
                => |t, v, _| { if let Some(cs) = scalars::parse_color_slice(v) { t.colors = cs; } },
            "multi_ring" => ValueShape::Bool, default = DefaultMeta::Bool(false), essential = EssentialMask::bit(ChartId::Gauge)
                => |t, v, _| { if let Some(b) = scalars::parse_bool(v) { t.multi_ring = b; } },
        ]
    }
}

impl codec::CoreChartCodec for GaugeChart {
    const SPEC: &'static ObjectSpec<Self> = &SPEC;
    fn base_and_y_axis_mut(&mut self) -> (&mut ChartBase, &mut Vec<YAxisConfig>) {
        (&mut self.base, &mut self.y_axis_configs)
    }
}

impl GaugeChart {
    fn geometry_params(&self) -> (f32, f32, f32) {
        let start = if self.start_angle.is_finite() {
            self.start_angle
        } else {
            225.0
        };
        let sweep = if self.sweep_angle.is_finite() && self.sweep_angle > 0.0 {
            self.sweep_angle
        } else {
            270.0
        };
        let arc_width = if self.arc_width.is_finite() && self.arc_width > 0.0 {
            self.arc_width
        } else {
            15.0
        };
        (start, sweep, arc_width)
    }

    fn fill_default(&mut self) {
        if !self.min.is_finite() {
            self.min = 0.0;
        }
        if !self.max.is_finite() || self.max <= self.min {
            self.max = self.min + 100.0;
        }
        if !self.start_angle.is_finite() || self.start_angle == 0.0 {
            self.start_angle = 225.0;
        }
        if !self.sweep_angle.is_finite() || self.sweep_angle <= 0.0 {
            self.sweep_angle = 270.0;
        }
        if !self.arc_width.is_finite() || self.arc_width <= 0.0 {
            self.arc_width = 15.0;
        }
        if !self.radius.is_finite() || self.radius < 0.0 {
            self.radius = 0.0;
        }
        if self.background_arc_color.is_zero() {
            self.background_arc_color = (230, 230, 230).into();
        }
        if self.split_number == 0 {
            self.split_number = 5;
        }
    }

    /// Creates a gauge chart with the default theme.
    pub fn new(series_list: Vec<Series>) -> GaugeChart {
        GaugeChart::new_with_theme(series_list, &get_default_theme_name())
    }

    /// Creates a gauge chart with the given theme.
    pub fn new_with_theme(series_list: Vec<Series>, theme: &str) -> GaugeChart {
        let mut c = GaugeChart {
            ..Default::default()
        };
        c.series_list = series_list;
        c.base.fill_theme(get_theme(theme), &mut c.y_axis_configs);
        c.fill_default();
        c
    }

    /// Creates a gauge chart from JSON options.
    pub fn from_json(json: &str) -> canvas::Result<GaugeChart> {
        let value: serde_json::Value = serde_json::from_str(json)?;
        Self::from_value_checked(&value, false)
    }
    #[allow(dead_code)]
    pub(crate) fn from_value(value: &serde_json::Value) -> canvas::Result<GaugeChart> {
        Self::from_value_checked(value, false)
    }
    pub(crate) fn from_value_checked(
        value: &serde_json::Value,
        _prevalidated: bool,
    ) -> canvas::Result<GaugeChart> {
        codec::decode_core(value, &[&codec::shared::ENVELOPE_META])
    }

    /// The ends of the segments of the scale that lie on it, in order.
    fn segment_limits(&self) -> Vec<f32> {
        let mut limits: Vec<f32> = self
            .thresholds
            .iter()
            .copied()
            .filter(|v| v.is_finite() && *v > self.min && *v < self.max)
            .collect();
        limits.sort_by(f32::total_cmp);
        limits.dedup();
        limits
    }
    /// The color of the `index`-th segment of the scale.
    fn segment_color(&self, index: usize) -> Color {
        if self.colors.is_empty() {
            get_color(&self.series.colors, index)
        } else {
            self.colors[index % self.colors.len()]
        }
    }
    /// The value of a series as it is written: by the formatter, at
    /// `value_precision` places (zeros kept), or with at most one decimal and
    /// no trailing zero when `None`.
    fn value_text(&self, value: f32) -> String {
        let formatter = if self.value_formatter.is_empty() {
            "{c}"
        } else {
            &self.value_formatter
        };
        let num = if self.value_precision.is_some() {
            format_float_with_precision(value, self.value_precision)
        } else {
            format_gauge_float(value)
        };
        formatter.replace("{c}", &num)
    }
    /// The series that have a value, with their position and that value.
    fn values(&self) -> Vec<(usize, &Series, f32)> {
        self.series_list
            .iter()
            .enumerate()
            .filter_map(|(index, series)| {
                let value = series.iter_values().next().filter(|v| *v != NIL_VALUE)?;
                Some((index, series, value))
            })
            .collect()
    }
    fn gauge_class(anim: bool, trigger: bool) -> Option<String> {
        match (anim, trigger) {
            (true, true) => Some("gauge-anim ct-trigger".to_string()),
            (true, false) => Some("gauge-anim".to_string()),
            (false, true) => Some("ct-trigger".to_string()),
            (false, false) => None,
        }
    }
    fn format_series_tooltip(&self, name: &str, value: f32) -> String {
        let val_str = self.value_text(value);
        if name.is_empty() {
            val_str
        } else {
            format!("{name}: {val_str}")
        }
    }
    fn push_tooltip(&self, body: &mut canvas::Canvas, tip: String, x: f32, y: f32, dy: f32) {
        body.text_unmeasured(Text {
            text: tip,
            class: Some("ct-tip".to_string()),
            font_family: Some(self.font_family.clone()),
            font_color: Some(self.tooltip_font_color(self.series.label.font.color)),
            font_size: Some(self.tooltip_font_size(self.series.label.font.size)),
            font_weight: self.tooltip.font.weight.clone(),
            x: Some(x),
            y: Some(y),
            dy: Some(dy),
            text_anchor: Some("middle".to_string()),
            ..Default::default()
        });
    }
    fn finish_canvas(&self, c: canvas::Canvas) -> canvas::Result<canvas::Canvas> {
        let mut css = String::new();
        if let Some(ref anim) = self.animation {
            css.push_str(&format!(
                "@keyframes gauge-in{{from{{opacity:0}}to{{opacity:1}}}}\
                 .gauge-anim{{animation:gauge-in {}ms {} both}}{}",
                anim.duration,
                anim.safe_easing(),
                REDUCED_MOTION_STYLE,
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
    /// Draws every series as a ring of its own: a track over the whole
    /// scale and the progress of the series on it, the outermost ring the
    /// first series; their values are listed in the middle.
    fn render_rings(&self, body: &mut canvas::Canvas, (cx, cy): (f32, f32), r: f32) {
        let values = self.values();
        let (start, sweep, base_arc_width) = self.geometry_params();
        // Thin the rings where they would not all fit around the list.
        let count = values.len().max(1) as f32;
        let arc_width = base_arc_width
            .min((r * 0.6 - RING_GAP * (count - 1.0)) / count)
            .max(1.0);
        for (ring, (index, series, value)) in values.iter().enumerate() {
            let arc_r = r - arc_width / 2.0 - ring as f32 * (arc_width + RING_GAP);
            let ratio = if self.max > self.min {
                ((value.clamp(self.min, self.max) - self.min) / (self.max - self.min))
                    .clamp(0.0, 1.0)
            } else {
                0.0
            };
            let has_fg = ratio > 0.0 && (ratio * sweep).abs() > 0.01;
            let tip = self
                .tooltip
                .show
                .then(|| self.format_series_tooltip(&series.name, *value));
            let trigger_on_bg = tip.is_some() && !has_fg;
            let bg_pushed = push_gauge_arc(
                body,
                (cx, cy),
                arc_r,
                start,
                start + sweep,
                self.background_arc_color,
                arc_width,
                Self::gauge_class(false, trigger_on_bg),
                None,
                if trigger_on_bg { tip.clone() } else { None },
            );
            if trigger_on_bg
                && bg_pushed
                && let Some(tip_text) = tip.clone()
            {
                let pt = get_pie_point(cx, cy, arc_r, start);
                self.push_tooltip(body, tip_text, pt.x, pt.y, -4.0);
            }
            if ratio > 0.0 {
                let trigger_on_fg = tip.is_some() && has_fg;
                let fg_pushed = push_gauge_arc(
                    body,
                    (cx, cy),
                    arc_r,
                    start,
                    start + ratio * sweep,
                    get_color(&self.series.colors, *index),
                    arc_width,
                    Self::gauge_class(self.animation.is_some(), trigger_on_fg),
                    self.animation.as_ref().map(|a| a.delay_style(ring)),
                    if trigger_on_fg { tip.clone() } else { None },
                );
                if trigger_on_fg
                    && fg_pushed
                    && let Some(tip_text) = tip
                {
                    let pt = get_pie_point(cx, cy, arc_r, start + ratio * sweep * 0.5);
                    self.push_tooltip(body, tip_text, pt.x, pt.y, -4.0);
                }
            }
        }
        // The values, one line each, centered on the middle of the rings.
        let font_size = self.series.label.font.size;
        let line_height = font_size + 6.0;
        let top = cy - line_height * (values.len() as f32 - 1.0) / 2.0;
        for (line, (index, series, value)) in values.iter().enumerate() {
            let text = if series.name.is_empty() {
                self.value_text(*value)
            } else {
                format!("{} {}", series.name, self.value_text(*value))
            };
            body.text(Text {
                text,
                font_family: Some(self.font_family.clone()),
                font_color: Some(get_color(&self.series.colors, *index)),
                font_size: Some(font_size),
                font_weight: Some("bold".to_string()),
                dominant_baseline: Some("middle".to_string()),
                text_anchor: Some("middle".to_string()),
                x: Some(cx),
                y: Some(top + line_height * line as f32),
                class: self.animation.as_ref().map(|_| "gauge-anim".to_string()),
                style: self.animation.as_ref().map(|a| a.delay_style(line)),
                ..Default::default()
            });
        }
    }

    /// Renders the chart to an SVG string.
    pub(crate) fn to_dark_pass(&self, dark: &std::sync::Arc<super::theme::Theme>) -> Self {
        let light = self.resolved_light_theme();
        let mut dc = self.clone();
        dc.base
            .apply_dark_theme_delta(&mut dc.y_axis_configs, &light, dark);
        dc
    }
    /// Renders the chart to an SVG string.
    pub fn svg(&self) -> canvas::Result<String> {
        super::adaptive::render_chart_svg(
            self,
            |c| &c.base,
            |c| &mut c.base,
            |c, _light, dark| Ok(c.to_dark_pass(dark)),
            Self::canvas,
        )
    }
    /// Lays the chart out on a canvas, whose components [`svg`](Self::svg)
    /// serialises: a renderer other than SVG draws them from here.
    pub fn canvas(&self) -> canvas::Result<canvas::Canvas> {
        let mut c = self.new_canvas();
        let axis_top = self.render_header(&mut c);

        let mut body = if axis_top > 0.0 {
            c.child(Box {
                top: axis_top,
                ..Default::default()
            })
        } else {
            c.child(Box::default())
        };

        let avail_w = body.width();
        let avail_h = body.height();

        let (start, sweep, arc_width) = self.geometry_params();

        // ── Gauge geometry ────────────────────────────────────────────────────
        let r = if self.radius.is_finite() && self.radius > 0.0 {
            self.radius
        } else {
            (avail_w.min(avail_h) * 0.5 - arc_width).max(10.0)
        };

        let cx = avail_w / 2.0;
        let cy = avail_h / 2.0;

        if self.multi_ring {
            self.render_rings(&mut body, (cx, cy), r);
            return self.finish_canvas(c);
        }

        let end = start + sweep;

        // ── Value extraction ──────────────────────────────────────────────────
        // The label shows the value as given; only the needle is clamped to
        // the dial so an out-of-range reading is still legible as such.
        let raw_value = self
            .series_list
            .first()
            .and_then(|s| s.iter_values().next())
            .filter(|v| *v != NIL_VALUE)
            .unwrap_or(self.min);
        let needle_value = raw_value.clamp(self.min, self.max);

        let ratio = if self.max > self.min {
            (needle_value - self.min) / (self.max - self.min)
        } else {
            0.0
        };
        let value_angle = start + ratio * sweep;

        // arc center radius (middle of the stroke)
        let arc_r = r - arc_width / 2.0;

        // ── Background arc ───────────────────────────────────────────────────
        // Where a value lies along the scale, from 0 to 1.
        let share = |value: f32| -> f32 {
            if self.max > self.min {
                ((value - self.min) / (self.max - self.min)).clamp(0.0, 1.0)
            } else {
                0.0
            }
        };
        let limits = self.segment_limits();
        // The color of the segment `value` lies in.
        let color_at = |value: f32| -> Color {
            self.segment_color(limits.iter().filter(|limit| value >= **limit).count())
        };
        // The other series of a dial with several pointers.
        let others: Vec<(usize, &Series, f32)> = self.values().into_iter().skip(1).collect();
        let show_ptr = self.show_pointer.unwrap_or(true);
        let primary_name = self.series_list.first().map_or("", |s| s.name.as_str());
        let primary_tip = self
            .tooltip
            .show
            .then(|| self.format_series_tooltip(primary_name, raw_value));
        let pointerless_single = !show_ptr && limits.is_empty() && others.is_empty();
        let has_progress =
            ratio > 0.0 && limits.is_empty() && others.is_empty() && (ratio * sweep).abs() > 0.01;
        if limits.is_empty() {
            let trigger_on_bg = pointerless_single && !has_progress && primary_tip.is_some();
            let bg_pushed = push_gauge_arc(
                &mut body,
                (cx, cy),
                arc_r,
                start,
                end,
                self.background_arc_color,
                arc_width,
                Self::gauge_class(false, trigger_on_bg),
                None,
                if trigger_on_bg {
                    primary_tip.clone()
                } else {
                    None
                },
            );
            if trigger_on_bg
                && bg_pushed
                && let Some(tip_text) = primary_tip.clone()
            {
                let pt = get_pie_point(cx, cy, arc_r, start);
                self.push_tooltip(&mut body, tip_text, pt.x, pt.y, -4.0);
            }
        } else {
            // The scale in its segments, each from one limit to the next.
            let mut from = self.min;
            for (index, to) in limits.iter().copied().chain([self.max]).enumerate() {
                let (a, b) = (start + share(from) * sweep, start + share(to) * sweep);
                push_gauge_arc(
                    &mut body,
                    (cx, cy),
                    arc_r,
                    a,
                    b,
                    self.segment_color(index),
                    arc_width,
                    None,
                    None,
                    None,
                );
                from = to;
            }
        }

        // ── Progress arc ──────────────────────────────────────────────────────
        let progress_color = if !self.pointer_color.is_zero() {
            self.pointer_color
        } else if !limits.is_empty() {
            // The pointer tells the segment it is in.
            color_at(needle_value)
        } else {
            get_color(&self.series.colors, 0)
        };

        // The progress of the one value of the dial: segments, and several
        // pointers, leave the arc to the scale.
        if ratio > 0.0 && limits.is_empty() && others.is_empty() {
            let trigger_on_fg = pointerless_single && has_progress && primary_tip.is_some();
            let fg_pushed = push_gauge_arc(
                &mut body,
                (cx, cy),
                arc_r,
                start,
                value_angle,
                progress_color,
                arc_width,
                Self::gauge_class(self.animation.is_some(), trigger_on_fg),
                self.animation.as_ref().map(|a| a.delay_style(0)),
                if trigger_on_fg {
                    primary_tip.clone()
                } else {
                    None
                },
            );
            if trigger_on_fg
                && fg_pushed
                && let Some(tip_text) = primary_tip.clone()
            {
                let pt = get_pie_point(cx, cy, arc_r, start + ratio * sweep * 0.5);
                self.push_tooltip(&mut body, tip_text, pt.x, pt.y, -4.0);
            }
        }

        // ── Tick marks ────────────────────────────────────────────────────────
        let tick_color = self.background_arc_color;
        for i in 0..=self.split_number {
            let tick_angle = start + i as f32 * sweep / self.split_number as f32;
            let outer = get_pie_point(cx, cy, r + 2.0, tick_angle);
            let inner = get_pie_point(cx, cy, (r - arc_width - 2.0).max(2.0), tick_angle);
            body.line(Line {
                color: Some(tick_color),
                stroke_width: 2.0,
                left: inner.x,
                top: inner.y,
                right: outer.x,
                bottom: outer.y,
                ..Default::default()
            });
        }

        // ── Axis labels (min / max) ───────────────────────────────────────────
        let show_label = self.show_axis_label.unwrap_or(true);
        if show_label {
            let label_font_size = self.series.label.font.size;
            let label_color = self.series.label.font.color;
            let label_r = r + arc_width + 6.0;

            let min_pt = get_pie_point(cx, cy, label_r, start);
            let max_pt = get_pie_point(cx, cy, label_r, end);

            let fmt = format_gauge_float;

            body.text(Text {
                text: fmt(self.min),
                font_family: Some(self.font_family.clone()),
                font_color: Some(label_color),
                font_size: Some(label_font_size),
                dominant_baseline: Some("middle".to_string()),
                text_anchor: Some("middle".to_string()),
                x: Some(min_pt.x),
                y: Some(min_pt.y),
                ..Default::default()
            });
            body.text(Text {
                text: fmt(self.max),
                font_family: Some(self.font_family.clone()),
                font_color: Some(label_color),
                font_size: Some(label_font_size),
                dominant_baseline: Some("middle".to_string()),
                text_anchor: Some("middle".to_string()),
                x: Some(max_pt.x),
                y: Some(max_pt.y),
                ..Default::default()
            });

            // Tick value labels
            if self.split_number > 0 {
                for i in 1..self.split_number {
                    let tick_angle = start + i as f32 * sweep / self.split_number as f32;
                    let tick_v =
                        self.min + i as f32 * (self.max - self.min) / self.split_number as f32;
                    let pt = get_pie_point(cx, cy, label_r, tick_angle);
                    body.text(Text {
                        text: fmt(tick_v),
                        font_family: Some(self.font_family.clone()),
                        font_color: Some(label_color),
                        font_size: Some(label_font_size),
                        dominant_baseline: Some("middle".to_string()),
                        text_anchor: Some("middle".to_string()),
                        x: Some(pt.x),
                        y: Some(pt.y),
                        ..Default::default()
                    });
                }
            }
        }

        // ── Pointer / needle ──────────────────────────────────────────────────
        if show_ptr {
            let needle_len = (r - arc_width - 8.0).max(4.0);
            let base_offset = 6.0;

            let tip = get_pie_point(cx, cy, needle_len, value_angle);
            let base_l = get_pie_point(cx, cy, base_offset, value_angle + 90.0);
            let base_r = get_pie_point(cx, cy, base_offset, value_angle - 90.0);

            body.polygon(Polygon {
                color: Some(progress_color),
                fill: Some(progress_color),
                points: vec![tip, base_l, base_r],
                class: Self::gauge_class(self.animation.is_some(), self.tooltip.show),
                style: self.animation.as_ref().map(|a| a.delay_style(0)),
                title: primary_tip.clone(),
                ..Default::default()
            });
            if let Some(tip_text) = primary_tip.clone() {
                self.push_tooltip(
                    &mut body,
                    tip_text,
                    (cx + tip.x) * 0.5,
                    (cy + tip.y) * 0.5,
                    -6.0,
                );
            }
            // A pointer for each of the other series, in its color (or
            // that of its segment).
            for (other_idx, (index, series, raw_other)) in others.iter().enumerate() {
                let value = raw_other.clamp(self.min, self.max);
                let angle = start + share(value) * sweep;
                let color = if limits.is_empty() {
                    get_color(&self.series.colors, *index)
                } else {
                    color_at(value)
                };
                let needle_tip = get_pie_point(cx, cy, needle_len, angle);
                let other_tip = self
                    .tooltip
                    .show
                    .then(|| self.format_series_tooltip(&series.name, *raw_other));
                body.polygon(Polygon {
                    color: Some(color),
                    fill: Some(color),
                    points: vec![
                        needle_tip,
                        get_pie_point(cx, cy, base_offset, angle + 90.0),
                        get_pie_point(cx, cy, base_offset, angle - 90.0),
                    ],
                    class: Self::gauge_class(self.animation.is_some(), self.tooltip.show),
                    style: self
                        .animation
                        .as_ref()
                        .map(|a| a.delay_style(other_idx + 1)),
                    title: other_tip.clone(),
                    ..Default::default()
                });
                if let Some(tip_text) = other_tip {
                    self.push_tooltip(
                        &mut body,
                        tip_text,
                        (cx + needle_tip.x) * 0.5,
                        (cy + needle_tip.y) * 0.5,
                        -6.0,
                    );
                }
            }

            // Center hub circle
            body.circle(Circle {
                cx,
                cy,
                r: base_offset + 2.0,
                stroke_color: Some(progress_color),
                fill: Some(progress_color),
                stroke_width: 1.0,
                class: self.animation.as_ref().map(|_| "gauge-anim".to_string()),
                style: self.animation.as_ref().map(|a| a.delay_style(0)),
                ..Default::default()
            });
        }

        // ── Value label ───────────────────────────────────────────────────────
        let value_font_size = (r * 0.25).clamp(14.0, 36.0);
        let value_text = self.value_text(raw_value);

        // Place the detail label at ~40% radius below center
        let detail_y = cy + r * 0.55;

        // Several pointers: their values in a list, each in the color of
        // its pointer, instead of the one large value.
        if !others.is_empty() {
            let font_size = self.series.label.font.size;
            let line_height = font_size + 4.0;
            let first = self
                .series_list
                .first()
                .map(|series| (0, series, raw_value))
                .into_iter();
            for (line, (index, series, value)) in first.chain(others.iter().copied()).enumerate() {
                let text = if series.name.is_empty() {
                    self.value_text(value)
                } else {
                    format!("{}: {}", series.name, self.value_text(value))
                };
                let color = if index == 0 {
                    progress_color
                } else if limits.is_empty() {
                    get_color(&self.series.colors, index)
                } else {
                    color_at(value.clamp(self.min, self.max))
                };
                let line_y = detail_y - line_height + line_height * line as f32;
                body.text(Text {
                    text,
                    font_family: Some(self.font_family.clone()),
                    font_color: Some(color),
                    font_size: Some(font_size),
                    font_weight: Some("bold".to_string()),
                    dominant_baseline: Some("middle".to_string()),
                    text_anchor: Some("middle".to_string()),
                    x: Some(cx),
                    y: Some(line_y),
                    class: self.animation.as_ref().map(|_| "gauge-anim".to_string()),
                    style: self.animation.as_ref().map(|a| a.delay_style(line)),
                    ..Default::default()
                });
                if !show_ptr && self.tooltip.show {
                    let tip_text = self.format_series_tooltip(&series.name, value);
                    body.circle(Circle {
                        cx,
                        cy: line_y,
                        r: (line_height * 0.5).max(8.0),
                        fill: Some(Color::transparent()),
                        stroke_width: 0.0,
                        class: Some("ct-trigger".to_string()),
                        title: Some(tip_text.clone()),
                        ..Default::default()
                    });
                    self.push_tooltip(&mut body, tip_text, cx, line_y, -10.0);
                }
            }
            return self.finish_canvas(c);
        }

        body.text(Text {
            text: value_text,
            font_family: Some(self.font_family.clone()),
            font_color: Some(self.title.font.color),
            font_size: Some(value_font_size),
            font_weight: Some("bold".to_string()),
            dominant_baseline: Some("middle".to_string()),
            text_anchor: Some("middle".to_string()),
            x: Some(cx),
            y: Some(detail_y),
            class: self.animation.as_ref().map(|_| "gauge-anim".to_string()),
            style: self.animation.as_ref().map(|a| a.delay_style(0)),
            ..Default::default()
        });

        // Series name label below the value
        if let Some(series) = self.series_list.first()
            && !series.name.is_empty()
        {
            body.text(Text {
                text: series.name.clone(),
                font_family: Some(self.font_family.clone()),
                font_color: Some(self.series.label.font.color),
                font_size: Some(self.series.label.font.size),
                dominant_baseline: Some("middle".to_string()),
                text_anchor: Some("middle".to_string()),
                x: Some(cx),
                y: Some(detail_y + value_font_size + 4.0),
                class: self.animation.as_ref().map(|_| "gauge-anim".to_string()),
                style: self.animation.as_ref().map(|a| a.delay_style(0)),
                ..Default::default()
            });
        }

        if !show_ptr
            && !limits.is_empty()
            && let Some(tip_text) = primary_tip
        {
            body.circle(Circle {
                cx,
                cy: detail_y,
                r: (value_font_size * 0.8).max(12.0),
                fill: Some(Color::transparent()),
                stroke_width: 0.0,
                class: Some("ct-trigger".to_string()),
                title: Some(tip_text.clone()),
                ..Default::default()
            });
            self.push_tooltip(
                &mut body,
                tip_text,
                cx,
                detail_y,
                -(value_font_size * 0.6).max(10.0),
            );
        }

        self.finish_canvas(c)
    }
}

#[cfg(test)]
mod tests {
    use super::GaugeChart;

    #[test]
    fn gauge_chart_basic() {
        let chart = GaugeChart::new(vec![("Speed", vec![75.0]).into()]);
        assert_snapshot!("gauge_chart/basic.svg", chart.svg().unwrap());
    }

    #[test]
    fn gauge_chart_basic_json() {
        let chart = GaugeChart::from_json(
            r##"{
                "title_text": "Gauge",
                "min": 0,
                "max": 200,
                "series_list": [{"name": "Speed", "data": [120]}]
            }"##,
        )
        .unwrap();
        assert_snapshot!("gauge_chart/basic_json.svg", chart.svg().unwrap());
    }

    #[test]
    fn gauge_tooltip_and_animation_across_modes() {
        // 1. Standard needle + others (raw value before clamping).
        let multi = GaugeChart::from_json(
            r##"{
                "tooltip_show": true,
                "animation": true,
                "value_formatter": "{c}%",
                "series_list": [
                    {"name": "CPU", "data": [72]},
                    {"name": "Disk", "data": [230]}
                ]
            }"##,
        )
        .unwrap();
        let svg = multi.svg().unwrap();
        assert!(svg.contains("<title>CPU: 72%</title>"), "{svg}");
        assert!(svg.contains("<title>Disk: 230%</title>"), "{svg}");
        assert!(svg.contains(r#"class="gauge-anim ct-trigger""#), "{svg}");
        assert!(svg.contains(r#"class="ct-tip""#), "{svg}");
        assert!(svg.contains("@keyframes gauge-in"), "{svg}");
        assert!(
            svg.contains("@media (prefers-reduced-motion:reduce)"),
            "{svg}"
        );

        // 2. Multi-ring (progress + zero-value track fallback).
        let rings = GaugeChart::from_json(
            r##"{
                "multi_ring": true,
                "tooltip_show": true,
                "animation": true,
                "series_list": [
                    {"name": "Move", "data": [82]},
                    {"name": "Idle", "data": [0]}
                ]
            }"##,
        )
        .unwrap();
        let rsvg = rings.svg().unwrap();
        assert!(rsvg.contains("<title>Move: 82</title>"), "{rsvg}");
        assert!(rsvg.contains("<title>Idle: 0</title>"), "{rsvg}");
        assert!(rsvg.contains("@keyframes gauge-in"), "{rsvg}");
        assert!(
            rsvg.contains("@media (prefers-reduced-motion:reduce)"),
            "{rsvg}"
        );
        assert!(rsvg.contains(".ct-trigger:hover+.ct-tip"), "{rsvg}");

        // 3. Pointerless modes: single progress arc, zero track, and segmented readout fallback.
        for json in [
            r#"{"show_pointer": false, "tooltip_show": true, "animation": true, "series_list": [{"name": "S", "data": [40]}]}"#,
            r#"{"show_pointer": false, "tooltip_show": true, "animation": true, "series_list": [{"name": "Z", "data": [0]}]}"#,
            r#"{"show_pointer": false, "thresholds": [50], "tooltip_show": true, "animation": true, "series_list": [{"name": "T", "data": [65]}]}"#,
        ] {
            let psvg = GaugeChart::from_json(json).unwrap().svg().unwrap();
            assert!(psvg.contains(r#"class="ct-tip""#), "{psvg}");
            assert!(psvg.contains(".ct-trigger:hover+.ct-tip"), "{psvg}");
            assert!(psvg.contains("@keyframes gauge-in"), "{psvg}");
        }

        // 4. Off by default.
        let off = GaugeChart::from_json(r#"{"series_list": [{"name": "CPU", "data": [72]}]}"#)
            .unwrap()
            .svg()
            .unwrap();
        assert!(!off.contains("<title>"));
        assert!(!off.contains("ct-tip"));
        assert!(!off.contains("gauge-anim"));
        assert!(!off.contains("<style>"));
    }
}
