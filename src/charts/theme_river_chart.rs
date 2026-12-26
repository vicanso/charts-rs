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
use super::codec::{self, DefaultMeta, EssentialMask, ObjectSpec, ValueShape, scalars};
use super::color::*;
use super::common::*;
use super::component::*;
use super::theme::{get_default_theme_name, get_theme};
use super::util::*;

// ── ThemeRiverChart ──────────────────────────────────────────────────────────

/// A "theme river" (streamgraph): each series is a stream whose thickness at
/// each time step encodes its value, stacked around a centered baseline so the
/// composition and its evolution over time are both easy to read.
///
/// Data reuses the shared model: `series_list` holds one [`Series`] per stream
/// and `x_axis.data` holds the time-axis labels.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ThemeRiverChart {
    /// The shared chart options (size, series, title/legend, axes); exposed
    /// directly on the chart through `Deref`, e.g. `chart.title.text`.
    pub base: ChartBase,
    y_axis_configs: Vec<YAxisConfig>,

    // theme-river-specific
    /// Opacity of the stream bands in `0.0..=1.0`. Default: 0.85.
    pub stream_opacity: f32,
}

impl std::ops::Deref for ThemeRiverChart {
    type Target = ChartBase;
    fn deref(&self) -> &ChartBase {
        &self.base
    }
}
impl std::ops::DerefMut for ThemeRiverChart {
    fn deref_mut(&mut self) -> &mut ChartBase {
        &mut self.base
    }
}

codec::define_object_spec! {
    pub(crate) static SPEC: ObjectSpec<ThemeRiverChart> {
        doc_section: "",
        finish: |t, _, _| t.fill_default(),
        fields: [
            "stream_opacity" => ValueShape::Number, default = DefaultMeta::Float(0.85), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.stream_opacity = n; } },
        ]
    }
}

impl codec::CoreChartCodec for ThemeRiverChart {
    const SPEC: &'static ObjectSpec<Self> = &SPEC;
    fn base_and_y_axis_mut(&mut self) -> (&mut ChartBase, &mut Vec<YAxisConfig>) {
        (&mut self.base, &mut self.y_axis_configs)
    }
}

impl ThemeRiverChart {
    fn fill_default(&mut self) {
        if !self.stream_opacity.is_finite() || self.stream_opacity <= 0.0 {
            self.stream_opacity = 0.85;
        }
        self.stream_opacity = self.stream_opacity.min(1.0);
    }

    /// Creates a theme river chart with the default theme.
    pub fn new(series_list: Vec<Series>, x_axis_data: Vec<String>) -> ThemeRiverChart {
        ThemeRiverChart::new_with_theme(series_list, x_axis_data, &get_default_theme_name())
    }

    /// Creates a theme river chart with a custom theme.
    pub fn new_with_theme(
        series_list: Vec<Series>,
        x_axis_data: Vec<String>,
        theme: &str,
    ) -> ThemeRiverChart {
        let mut c = ThemeRiverChart {
            ..Default::default()
        };
        c.series_list = series_list;
        c.x_axis.data = x_axis_data;
        c.base.fill_theme(get_theme(theme), &mut c.y_axis_configs);
        c.fill_default();
        c
    }

    /// Creates a theme river chart from a JSON string.
    pub fn from_json(json: &str) -> canvas::Result<ThemeRiverChart> {
        let value: serde_json::Value = serde_json::from_str(json)?;
        Self::from_value_checked(&value, false)
    }
    #[allow(dead_code)]
    pub(crate) fn from_value(value: &serde_json::Value) -> canvas::Result<ThemeRiverChart> {
        Self::from_value_checked(value, false)
    }
    pub(crate) fn from_value_checked(
        value: &serde_json::Value,
        _prevalidated: bool,
    ) -> canvas::Result<ThemeRiverChart> {
        codec::decode_core(value, &[&codec::shared::ENVELOPE_META])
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

        let mut content = c.child(Box {
            top: axis_top,
            ..Default::default()
        });

        let cw = content.width();
        let ch = content.height();
        if cw <= 0.0 || ch <= 0.0 || self.series_list.is_empty() {
            return Ok(c);
        }

        let t_count = self
            .series_list
            .iter()
            .map(|s| s.data.len())
            .max()
            .unwrap_or(0);
        if t_count == 0 {
            return Ok(c);
        }

        let font_size = self.series.label.font.size.max(10.0);
        // Reserve space at the bottom for the time-axis labels.
        let x_label_h = if self.x_axis.data.is_empty() {
            0.0
        } else {
            font_size + 6.0
        };
        let plot_h = (ch - x_label_h).max(1.0);

        // Value of a stream at a time step; missing points count as 0.
        let val = |s: &Series, t: usize| -> f32 {
            s.data
                .get(t)
                .and_then(|v| *v)
                .filter(|v| v.is_finite() && *v != NIL_VALUE)
                .unwrap_or(0.0)
                .max(0.0)
        };

        // Per-step totals and stacked prefix sums (`belows[i][t]` = sum of
        // series `0..i` at step `t`), computed once up front — re-summing per
        // band would be O(series² × steps).
        let mut totals = vec![0.0_f32; t_count];
        for (t, total) in totals.iter_mut().enumerate() {
            let sum: f64 = self.series_list.iter().map(|s| f64::from(val(s, t))).sum();
            *total = sum.min(f64::from(f32::MAX)) as f32;
        }
        let mut belows: Vec<Vec<f32>> = Vec::with_capacity(self.series_list.len());
        let mut acc = vec![0.0_f32; t_count];
        for s in self.series_list.iter() {
            belows.push(acc.clone());
            for (t, a) in acc.iter_mut().enumerate() {
                let next = f64::from(*a) + f64::from(val(s, t));
                *a = next.min(f64::from(f32::MAX)) as f32;
            }
        }

        // Peak total across time drives the vertical scale.
        let mut max_total = 0.0_f32;
        for &total in totals.iter() {
            max_total = max_total.max(total);
        }
        if !max_total.is_finite() || max_total <= 0.0 {
            return Ok(c);
        }
        // Leave a small vertical margin so the widest point does not touch edges.
        let ky = (plot_h * 0.9) / max_total;
        let center_y = plot_h / 2.0;

        let x_at = |t: usize| -> f32 {
            if t_count == 1 {
                cw / 2.0
            } else {
                t as f32 / (t_count - 1) as f32 * cw
            }
        };

        let alpha = (self.stream_opacity.clamp(0.0, 1.0) * 255.0).round() as u8;

        // ── Stream bands (stacked, centered baseline) ─────────────────────────
        for (i, s) in self.series_list.iter().enumerate() {
            let color = get_color(&self.series.colors, s.index.unwrap_or(i)).with_alpha(alpha);
            let mut top_pts: Vec<Point> = Vec::with_capacity(t_count);
            let mut bottom_pts: Vec<Point> = Vec::with_capacity(t_count);
            for t in 0..t_count {
                let v = val(s, t);
                let base = center_y - totals[t] * ky / 2.0;
                let y_top = base + belows[i][t] * ky;
                let y_bottom = y_top + v * ky;
                let x = x_at(t);
                top_pts.push((x, y_top).into());
                bottom_pts.push((x, y_bottom).into());
            }
            let anim_class = self.animation.as_ref().map(|_| "river-anim".to_string());
            let anim_style = self.animation.as_ref().map(|a| a.delay_style(i));
            if self.series.smooth {
                content.monotone_smooth_band(SmoothBand {
                    top: top_pts,
                    bottom: bottom_pts,
                    fill: Some(color),
                    class: anim_class,
                    style: anim_style,
                    dataset: vec![("series".to_string(), s.name.clone())],
                    ..Default::default()
                });
            } else {
                // Close the band: top edge left→right, bottom edge right→left.
                bottom_pts.reverse();
                top_pts.extend(bottom_pts);
                content.polygon(Polygon {
                    fill: Some(color),
                    points: top_pts,
                    class: anim_class,
                    style: anim_style,
                    dataset: vec![("series".to_string(), s.name.clone())],
                    ..Default::default()
                });
            }
        }

        // ── Stream labels (name at each stream's widest time step) ─────────────
        for (i, s) in self.series_list.iter().enumerate() {
            if s.name.is_empty() {
                continue;
            }
            let mut best_t = 0usize;
            let mut best_v = 0.0_f32;
            for t in 0..t_count {
                let v = val(s, t);
                if v > best_v {
                    best_v = v;
                    best_t = t;
                }
            }
            // Only label bands thick enough to hold the text.
            if best_v * ky < font_size {
                continue;
            }
            let base = center_y - totals[best_t] * ky / 2.0;
            let y = base + (belows[i][best_t] + best_v / 2.0) * ky;
            // Keep the label inside the plot: anchor the first step's label to
            // the start and the last step's to the end.
            let (lx, la) = if best_t == 0 {
                (x_at(best_t) + 6.0, "start")
            } else if best_t + 1 == t_count {
                (x_at(best_t) - 6.0, "end")
            } else {
                (x_at(best_t), "middle")
            };
            let base_color = get_color(&self.series.colors, s.index.unwrap_or(i));
            let bg = self.background_color;
            let a = self.stream_opacity.clamp(0.0, 1.0);
            let blend = |fg: u8, bg_ch: u8| -> u8 {
                (fg as f32 * a + bg_ch as f32 * (1.0 - a))
                    .round()
                    .clamp(0.0, 255.0) as u8
            };
            let effective = Color {
                r: blend(base_color.r, bg.r),
                g: blend(base_color.g, bg.g),
                b: blend(base_color.b, bg.b),
                a: 255,
            };
            let label_color = if effective.is_light() {
                Color {
                    r: 30,
                    g: 30,
                    b: 30,
                    a: 255,
                }
            } else {
                Color::white()
            };
            content.text(Text {
                text: s.name.clone(),
                font_family: Some(self.font_family.clone()),
                font_color: Some(label_color),
                font_size: Some(font_size),
                font_weight: self.series.label.font.weight.clone(),
                x: Some(lx),
                y: Some(y),
                text_anchor: Some(la.to_string()),
                dominant_baseline: Some("central".to_string()),
                class: self.animation.as_ref().map(|_| "river-anim".to_string()),
                style: self.animation.as_ref().map(|a| a.delay_style(i)),
                ..Default::default()
            });
        }

        // ── Time-axis labels ──────────────────────────────────────────────────
        if !self.x_axis.data.is_empty() {
            // Subsample so labels do not overlap (~one every ~60px).
            let max_labels = (cw / 60.0).floor().max(1.0) as usize;
            let step = t_count.div_ceil(max_labels).max(1);
            let y = plot_h + font_size * 0.8;
            for (t, label) in self.x_axis.data.iter().enumerate().take(t_count) {
                if t % step != 0 && t != t_count - 1 {
                    continue;
                }
                if label.is_empty() {
                    continue;
                }
                let anchor = if t == 0 {
                    "start"
                } else if t + 1 == t_count {
                    "end"
                } else {
                    "middle"
                };
                content.text(Text {
                    text: label.clone(),
                    font_family: Some(self.font_family.clone()),
                    font_color: Some(self.x_axis.font.color),
                    font_size: Some(font_size),
                    x: Some(x_at(t)),
                    y: Some(y),
                    text_anchor: Some(anchor.to_string()),
                    dominant_baseline: Some("central".to_string()),
                    ..Default::default()
                });
            }
        }

        if self.tooltip.show {
            for (i, s) in self.series_list.iter().enumerate() {
                for t in 0..t_count {
                    let Some(v) = s.data.get(t).copied().flatten() else {
                        continue;
                    };
                    if !v.is_finite() || v <= 0.0 {
                        continue;
                    }
                    let base = center_y - totals[t] * ky / 2.0;
                    let y_top = base + belows[i][t] * ky;
                    let y_bot = y_top + v * ky;
                    let cx = x_at(t);
                    let cy = (y_top + y_bot) * 0.5;
                    let r = ((y_bot - y_top) * 0.4).clamp(4.0, 12.0);
                    let date = self
                        .x_axis
                        .data
                        .get(t)
                        .map(String::as_str)
                        .filter(|d| !d.is_empty());
                    let tip = match (s.name.is_empty(), date) {
                        (false, Some(d)) => format!("{} ({d}): {}", s.name, format_float(v)),
                        (false, None) => format!("{}: {}", s.name, format_float(v)),
                        (true, Some(d)) => format!("{d}: {}", format_float(v)),
                        (true, None) => format_float(v),
                    };
                    let mut dataset = vec![
                        ("series".to_string(), s.name.clone()),
                        ("value".to_string(), format_float(v)),
                    ];
                    if let Some(d) = date {
                        dataset.push(("date".to_string(), d.to_string()));
                    }
                    content.circle(Circle {
                        cx,
                        cy,
                        r,
                        fill: Some(Color::transparent()),
                        stroke_width: 0.0,
                        class: Some("ct-trigger".to_string()),
                        title: Some(tip.clone()),
                        dataset,
                        ..Default::default()
                    });
                    let anchor = if t_count == 1 {
                        "middle"
                    } else if t == 0 {
                        "start"
                    } else if t + 1 == t_count {
                        "end"
                    } else {
                        "middle"
                    };
                    content.text_unmeasured(Text {
                        text: tip,
                        class: Some("ct-tip".to_string()),
                        x: Some(cx),
                        y: Some(y_top),
                        dy: Some(-6.0),
                        text_anchor: Some(anchor.to_string()),
                        font_family: Some(self.font_family.clone()),
                        font_color: Some(self.tooltip_font_color(self.series.label.font.color)),
                        font_size: Some(self.tooltip_font_size(self.series.label.font.size)),
                        font_weight: self.tooltip.font.weight.clone(),
                        ..Default::default()
                    });
                }
            }
        }

        let mut css = String::new();
        if let Some(ref anim) = self.animation {
            css.push_str(&format!(
                "@keyframes river-in{{from{{opacity:0}}to{{opacity:1}}}}\
                 .river-anim{{animation:river-in {}ms {} both}}{}",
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
}

#[cfg(test)]
mod tests {
    use super::ThemeRiverChart;
    use crate::Series;

    fn make() -> ThemeRiverChart {
        // Streams are labeled inline, so the legend is turned off.
        let mut c = ThemeRiverChart::new(
            vec![
                Series::new("Rust".to_string(), vec![10.0, 14.0, 20.0, 28.0, 35.0, 40.0]),
                Series::new("Go".to_string(), vec![18.0, 22.0, 24.0, 26.0, 27.0, 30.0]),
                Series::new("Zig".to_string(), vec![2.0, 4.0, 7.0, 12.0, 20.0, 26.0]),
                Series::new("C++".to_string(), vec![30.0, 28.0, 26.0, 25.0, 24.0, 22.0]),
            ],
            vec![
                "2020".to_string(),
                "2021".to_string(),
                "2022".to_string(),
                "2023".to_string(),
                "2024".to_string(),
                "2025".to_string(),
            ],
        );
        c.legend.show = Some(false);
        c
    }

    #[test]
    fn theme_river_basic() {
        assert_snapshot!("theme_river_chart/basic.svg", make().svg().unwrap());
    }

    #[test]
    fn theme_river_from_json() {
        let chart = ThemeRiverChart::from_json(
            r##"{
                "title_text": "Traffic Sources",
                "legend_show": false,
                "x_axis_data": ["Jan", "Feb", "Mar", "Apr", "May", "Jun"],
                "series_list": [
                    {"name": "Search", "data": [40, 44, 50, 58, 62, 70]},
                    {"name": "Social", "data": [20, 26, 30, 28, 35, 40]},
                    {"name": "Direct", "data": [30, 30, 28, 32, 30, 34]},
                    {"name": "Referral", "data": [10, 12, 14, 16, 18, 20]}
                ]
            }"##,
        )
        .unwrap();
        assert_snapshot!("theme_river_chart/basic_json.svg", chart.svg().unwrap());
    }

    #[test]
    fn theme_river_all_zero_no_panic() {
        let chart = ThemeRiverChart::new(
            vec![Series::new("Z".to_string(), vec![0.0, 0.0])],
            vec!["a".to_string(), "b".to_string()],
        );
        assert!(chart.svg().unwrap().starts_with("<svg"));
    }

    #[test]
    fn theme_river_empty() {
        let chart = ThemeRiverChart::new(vec![], vec![]);
        assert!(chart.svg().unwrap().starts_with("<svg"));
    }

    #[test]
    fn theme_river_tooltip_and_animation() {
        let mut chart = ThemeRiverChart::new(
            vec![
                Series::new("Rust".to_string(), vec![10.0, 0.0, 20.0]),
                Series::new("Go".to_string(), vec![18.0, 22.0, 24.0]),
            ],
            vec!["2020".to_string(), "2021".to_string(), "2022".to_string()],
        );
        chart.series.smooth = true;
        let plain = chart.svg().unwrap();
        assert!(!plain.contains("<title>"));
        assert!(!plain.contains("ct-tip"));
        assert!(!plain.contains("river-anim"));

        chart.tooltip.show = true;
        chart.animation = Some(Default::default());
        let svg = chart.svg().unwrap();
        assert!(svg.contains("<title>Rust (2020): 10</title>"), "{svg}");
        assert!(!svg.contains("Rust (2021):"), "zero point skipped: {svg}");
        assert!(svg.contains("<title>Go (2021): 22</title>"), "{svg}");
        assert!(svg.contains(r#"class="river-anim""#), "{svg}");
        assert!(svg.contains(r#"class="ct-trigger""#), "{svg}");
        assert!(svg.contains(r#"class="ct-tip""#), "{svg}");
        assert!(svg.contains(".ct-trigger:hover+.ct-tip"), "{svg}");
        assert!(svg.contains("@keyframes river-in"), "{svg}");
        assert!(
            svg.contains("@media (prefers-reduced-motion:reduce)"),
            "{svg}"
        );
        assert!(svg.contains("animation-delay:30ms"), "{svg}");
    }
}
