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
use super::codec::{self, ObjectSpec};
use super::color::*;
use super::common::*;
use super::component::*;
use super::theme::{get_default_theme_name, get_theme};
use super::util::*;

// ── ParallelChart ────────────────────────────────────────────────────────────

/// A parallel-coordinates chart: one vertical axis per dimension, and one
/// polyline per record connecting its value on each axis. It is the standard
/// view for comparing many records across many numeric dimensions at once.
///
/// Data reuses the shared model: `series_list` holds one [`Series`] per record
/// (its `data` are the values, one per dimension) and `x_axis.data` holds the
/// dimension names. Each axis is scaled independently to its own min..max.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParallelChart {
    /// The shared chart options (size, series, title/legend, axes); exposed
    /// directly on the chart through `Deref`, e.g. `chart.title.text`.
    pub base: ChartBase,
    /// One config per dimension (`0..n`): `min` / `max` pin the range of that
    /// axis and `formatter` formats its min/max labels; unspecified
    /// dimensions auto-scale from their data.
    pub y_axis_configs: Vec<YAxisConfig>,
}

impl std::ops::Deref for ParallelChart {
    type Target = ChartBase;
    fn deref(&self) -> &ChartBase {
        &self.base
    }
}
impl std::ops::DerefMut for ParallelChart {
    fn deref_mut(&mut self) -> &mut ChartBase {
        &mut self.base
    }
}

codec::define_object_spec! {
    pub(crate) static SPEC: ObjectSpec<ParallelChart> {
        doc_section: "",
        fields: []
    }
}

impl codec::CoreChartCodec for ParallelChart {
    const SPEC: &'static ObjectSpec<Self> = &SPEC;
    fn base_and_y_axis_mut(&mut self) -> (&mut ChartBase, &mut Vec<YAxisConfig>) {
        (&mut self.base, &mut self.y_axis_configs)
    }
}

impl ParallelChart {
    /// Creates a parallel-coordinates chart with the default theme.
    pub fn new(series_list: Vec<Series>, x_axis_data: Vec<String>) -> ParallelChart {
        ParallelChart::new_with_theme(series_list, x_axis_data, &get_default_theme_name())
    }

    /// Creates a parallel-coordinates chart with a custom theme.
    pub fn new_with_theme(
        series_list: Vec<Series>,
        x_axis_data: Vec<String>,
        theme: &str,
    ) -> ParallelChart {
        let mut c = ParallelChart {
            ..Default::default()
        };
        c.series_list = series_list;
        c.x_axis.data = x_axis_data;
        c.base.fill_theme(get_theme(theme), &mut c.y_axis_configs);
        c
    }

    /// Creates a parallel-coordinates chart from a JSON string.
    pub fn from_json(json: &str) -> canvas::Result<ParallelChart> {
        let value: serde_json::Value = serde_json::from_str(json)?;
        Self::from_value_checked(&value, false)
    }
    #[allow(dead_code)]
    pub(crate) fn from_value(value: &serde_json::Value) -> canvas::Result<ParallelChart> {
        Self::from_value_checked(value, false)
    }
    pub(crate) fn from_value_checked(
        value: &serde_json::Value,
        _prevalidated: bool,
    ) -> canvas::Result<ParallelChart> {
        super::codec::decode_core(value, &[&super::codec::shared::ENVELOPE_META])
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

        // Number of axes: the dimension names if given, else the longest record.
        let n = if !self.x_axis.data.is_empty() {
            self.x_axis.data.len()
        } else {
            self.series_list
                .iter()
                .map(|s| s.data.len())
                .max()
                .unwrap_or(0)
        };
        if n < 2 {
            return Ok(c);
        }

        let font_size = self.series.label.font.size.max(10.0);
        // Reserve room for the dimension name (top) and min/max value labels.
        let top_pad = font_size + 6.0;
        let bottom_pad = font_size + 6.0;
        let plot_top = top_pad;
        let plot_bottom = (ch - bottom_pad).max(plot_top + 1.0);
        let plot_h = plot_bottom - plot_top;
        // Inset horizontally so the first/last axis names and value labels are
        // not clipped at the edges.
        let side = (cw * 0.06).clamp(font_size, 48.0);
        let inner_w = (cw - 2.0 * side).max(1.0);

        let x_at = |j: usize| -> f32 {
            if n == 1 {
                cw / 2.0
            } else {
                side + j as f32 / (n - 1) as f32 * inner_w
            }
        };

        // Value of a record on a dimension; `None` marks a missing point.
        let val = |s: &Series, j: usize| -> Option<f32> {
            s.data
                .get(j)
                .copied()
                .flatten()
                .filter(|v| v.is_finite() && *v != NIL_VALUE)
        };

        // Independent min/max per dimension.
        let mut mins = vec![f32::MAX; n];
        let mut maxs = vec![f32::MIN; n];
        for s in &self.series_list {
            for j in 0..n {
                if let Some(v) = val(s, j) {
                    mins[j] = mins[j].min(v);
                    maxs[j] = maxs[j].max(v);
                }
            }
        }
        for j in 0..n {
            if let Some(config) = self.y_axis_configs.get(j) {
                if let Some(min) = config.min.filter(|v| v.is_finite()) {
                    mins[j] = min;
                }
                if let Some(max) = config.max.filter(|v| v.is_finite()) {
                    maxs[j] = max;
                }
            }
            // Empty or flat dimension: fall back to a unit range so the mapping
            // stays finite.
            if !mins[j].is_finite() || !maxs[j].is_finite() {
                mins[j] = 0.0;
                maxs[j] = 1.0;
            } else if (maxs[j] - mins[j]).abs() < f32::EPSILON {
                maxs[j] = mins[j] + 1.0;
            }
        }

        // Map a value on dimension `j` to a pixel y (top = max, bottom = min).
        let y_of = |j: usize, v: f32| -> f32 {
            plot_bottom - (v - mins[j]) / (maxs[j] - mins[j]) * plot_h
        };

        // ── Axes + labels ─────────────────────────────────────────────────────
        for j in 0..n {
            let x = x_at(j);
            content.line(Line {
                color: Some(self.grid.stroke_color),
                stroke_width: self.grid.stroke_width.max(1.0),
                stroke_dash_array: self.grid.stroke_dash_array.clone(),
                left: x,
                top: plot_top,
                right: x,
                bottom: plot_bottom,
                ..Default::default()
            });
            // Dimension name above the axis.
            if let Some(name) = self.x_axis.data.get(j) {
                content.text(Text {
                    text: name.clone(),
                    font_family: Some(self.font_family.clone()),
                    font_color: Some(self.x_axis.font.color),
                    font_size: Some(font_size),
                    font_weight: self.x_axis.font.weight.clone(),
                    x: Some(x),
                    y: Some(plot_top - font_size * 0.6),
                    text_anchor: Some("middle".to_string()),
                    dominant_baseline: Some("central".to_string()),
                    ..Default::default()
                });
            }
            // Max at the top, min at the bottom, drawn just inside each axis end.
            // The last axis anchors its value labels to the left so they do not
            // spill past the right edge.
            let (label_x, label_anchor) = if j == n - 1 {
                (x - 3.0, "end")
            } else {
                (x + 3.0, "start")
            };
            let axis_config = self.y_axis_configs.get(j);
            let formatter = axis_config
                .and_then(|c| c.formatter.as_deref())
                .unwrap_or("");
            let precision = axis_config.and_then(|c| c.precision);
            for (value, y) in [
                (maxs[j], plot_top + font_size * 0.6),
                (mins[j], plot_bottom - font_size * 0.6),
            ] {
                let raw = if formatter.contains(THOUSANDS_FORMAT_LABEL) {
                    thousands_format_float(value)
                } else {
                    format_float_with_precision(value, precision)
                };
                content.text(Text {
                    text: format_string(&raw, formatter),
                    font_family: Some(self.font_family.clone()),
                    font_color: Some(self.series.label.font.color),
                    font_size: Some(font_size * 0.85),
                    x: Some(label_x),
                    y: Some(y),
                    text_anchor: Some(label_anchor.to_string()),
                    dominant_baseline: Some("central".to_string()),
                    ..Default::default()
                });
            }
        }

        // ── Record polylines ──────────────────────────────────────────────────
        for (i, s) in self.series_list.iter().enumerate() {
            let color = get_color(&self.series.colors, s.index.unwrap_or(i));
            let mut points: Vec<Point> = Vec::with_capacity(n);
            let mut tip_parts: Vec<String> = Vec::new();
            for j in 0..n {
                if let Some(v) = val(s, j) {
                    points.push((x_at(j), y_of(j, v)).into());
                    if self.tooltip.show && v.is_finite() && v != NIL_VALUE {
                        let axis_name = self
                            .x_axis
                            .data
                            .get(j)
                            .map(String::as_str)
                            .filter(|name| !name.is_empty());
                        match axis_name {
                            Some(name) => tip_parts.push(format!("{name}={}", format_float(v))),
                            None => tip_parts.push(format!("Dim {j}={}", format_float(v))),
                        }
                    }
                }
            }
            if points.len() < 2 {
                continue;
            }
            let tooltip_text = (self.tooltip.show && !tip_parts.is_empty()).then(|| {
                let body = tip_parts.join(", ");
                if s.name.is_empty() {
                    body
                } else {
                    format!("{}: {body}", s.name)
                }
            });
            let class = match (self.animation.is_some(), tooltip_text.is_some()) {
                (true, true) => Some("par-anim ct-trigger".to_string()),
                (true, false) => Some("par-anim".to_string()),
                (false, true) => Some("ct-trigger".to_string()),
                (false, false) => None,
            };
            let style = self.animation.as_ref().map(|a| a.delay_style(i));
            let mid = points[points.len() / 2];
            content.polyline(Polyline {
                color: Some(color),
                stroke_width: self.series.stroke_width.max(1.0),
                points,
                class,
                style,
                title: tooltip_text.clone(),
                ..Default::default()
            });
            if let Some(tip) = tooltip_text {
                content.text_unmeasured(Text {
                    text: tip,
                    class: Some("ct-tip".to_string()),
                    x: Some(mid.x),
                    y: Some(mid.y),
                    dy: Some(-8.0),
                    text_anchor: Some("middle".to_string()),
                    font_family: Some(self.font_family.clone()),
                    font_color: Some(self.tooltip_font_color(self.series.label.font.color)),
                    font_size: Some(self.tooltip_font_size(self.series.label.font.size)),
                    font_weight: self.tooltip.font.weight.clone(),
                    ..Default::default()
                });
            }
        }

        let mut css = String::new();
        if let Some(ref anim) = self.animation {
            css.push_str(&format!(
                "@keyframes par-in{{from{{opacity:0}}to{{opacity:1}}}}\
                 .par-anim{{animation:par-in {}ms {} both}}{}",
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
    use super::ParallelChart;
    use crate::Series;

    fn make() -> ParallelChart {
        ParallelChart::new(
            vec![
                Series::new("Laptop A".to_string(), vec![1200.0, 1.4, 8.0, 512.0, 92.0]),
                Series::new("Laptop B".to_string(), vec![950.0, 1.8, 6.0, 256.0, 78.0]),
                Series::new(
                    "Laptop C".to_string(),
                    vec![1800.0, 1.2, 12.0, 1024.0, 96.0],
                ),
                Series::new("Laptop D".to_string(), vec![700.0, 2.1, 4.0, 256.0, 65.0]),
            ],
            vec![
                "Price".to_string(),
                "Weight".to_string(),
                "Cores".to_string(),
                "Storage".to_string(),
                "Score".to_string(),
            ],
        )
    }

    #[test]
    fn parallel_basic() {
        assert_snapshot!("parallel_chart/basic.svg", make().svg().unwrap());
    }

    #[test]
    fn parallel_from_json() {
        let chart = ParallelChart::from_json(
            r##"{
                "title_text": "Car Specs",
                "legend_show": false,
                "x_axis_data": ["MPG", "Cylinders", "Horsepower", "Weight", "Price"],
                "series_list": [
                    {"name": "Sedan", "data": [32, 4, 180, 3200, 28]},
                    {"name": "SUV", "data": [24, 6, 280, 4500, 42]},
                    {"name": "Sports", "data": [21, 8, 450, 3400, 75]},
                    {"name": "Hatchback", "data": [38, 4, 150, 2800, 22]}
                ]
            }"##,
        )
        .unwrap();
        assert_snapshot!("parallel_chart/basic_json.svg", chart.svg().unwrap());
    }

    #[test]
    fn parallel_flat_dimension_no_panic() {
        // A dimension where every record has the same value must not divide by 0.
        let chart = ParallelChart::new(
            vec![
                Series::new("a".to_string(), vec![5.0, 5.0]),
                Series::new("b".to_string(), vec![5.0, 9.0]),
            ],
            vec!["d0".to_string(), "d1".to_string()],
        );
        let svg = chart.svg().unwrap();
        assert!(!svg.contains("NaN") && !svg.contains("inf"));
    }

    #[test]
    fn parallel_axis_config_does_not_leak() {
        let chart = ParallelChart::from_json(
            r##"{
                "x_axis_data": ["Price", "Weight"],
                "y_axis_configs": [{"axis_min": 0, "axis_max": 2000, "axis_formatter": "${c}"}],
                "series_list": [
                    {"name": "A", "data": [1200, 1.4]},
                    {"name": "B", "data": [700, 2.1]}
                ]
            }"##,
        )
        .unwrap();
        let svg = chart.svg().unwrap();
        assert!(svg.contains("$2000") && svg.contains("$0"), "{svg}");
        assert!(
            svg.contains(">2.1</text>") && svg.contains(">1.4</text>"),
            "{svg}"
        );
        assert!(!svg.contains("$2.1") && !svg.contains("$1.4"), "{svg}");
    }

    #[test]
    fn parallel_empty() {
        let chart = ParallelChart::new(vec![], vec![]);
        assert!(chart.svg().unwrap().starts_with("<svg"));
    }

    #[test]
    fn parallel_tooltip_and_animation() {
        let mut chart = make();
        let plain = chart.svg().unwrap();
        assert!(!plain.contains("<title>"));
        assert!(!plain.contains("ct-tip"));
        assert!(!plain.contains("par-anim"));
        assert!(!plain.contains("<style>"));

        chart.tooltip.show = true;
        chart.animation = Some(Default::default());
        let svg = chart.svg().unwrap();
        assert!(
            svg.contains(
                "<title>Laptop A: Price=1200, Weight=1.4, Cores=8, Storage=512, Score=92</title>"
            ),
            "{svg}"
        );
        assert!(svg.contains(r#"class="par-anim ct-trigger""#), "{svg}");
        assert!(svg.contains(r#"class="ct-tip""#), "{svg}");
        assert!(svg.contains(".ct-trigger:hover+.ct-tip"), "{svg}");
        assert!(svg.contains("@keyframes par-in"), "{svg}");
        assert!(
            svg.contains("@media (prefers-reduced-motion:reduce)"),
            "{svg}"
        );
        assert!(svg.contains("animation-delay:90ms"), "{svg}");
    }
}
