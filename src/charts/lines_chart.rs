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
use super::map_chart::{MapProjection, MapRegion};
use super::theme::{get_default_theme_name, get_theme};
use super::util::*;

/// One flow, from one point to another. On a plane the points are `(x, y)`,
/// with y growing upwards. On a map they are `(longitude, latitude)` in
/// degrees. `value` is the flow: it sets the width of the line.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FlowLine {
    /// Where the flow starts.
    pub from: (f64, f64),
    /// Where the flow ends. The arrow, when drawn, points here.
    pub to: (f64, f64),
    /// The size of the flow. It is mapped from the smallest value to
    /// `min_width` and from the largest to `max_width`.
    pub value: f32,
    /// Name of the flow, written as an arrowhead `<title>` tooltip when arrows
    /// are drawn and in hover tooltips when `tooltip.show` is enabled.
    pub name: String,
}

impl From<((f64, f64), (f64, f64), f32)> for FlowLine {
    fn from((from, to, value): ((f64, f64), (f64, f64), f32)) -> Self {
        FlowLine {
            from,
            to,
            value,
            name: String::new(),
        }
    }
}

/// Flows drawn as lines from one point to another: straight, or bent into
/// an arc. The width of a line is its value.
///
/// Without regions the points are on a plane. With `regions` (usually read
/// from GeoJSON) the points are longitudes and latitudes, projected the same
/// way as a [`MapChart`](super::MapChart), and the regions are drawn under
/// the lines.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LinesChart {
    /// The shared chart options (size, series, title/legend, axes); exposed
    /// directly on the chart through `Deref`, e.g. `chart.title.text`.
    pub base: ChartBase,
    y_axis_configs: Vec<YAxisConfig>,

    /// The flows.
    pub lines: Vec<FlowLine>,
    /// How far a line bends, as a fraction of its length, to the left of
    /// the direction it travels. `0` is straight. The default.
    pub curveness: f32,
    /// Width of the smallest value. `0` means 1.
    pub min_width: f32,
    /// Width of the largest value. `0` means 6.
    pub max_width: f32,
    /// Draws an arrow at the end of each line. The default, set by
    /// [`new`](LinesChart::new) and [`from_json`](LinesChart::from_json).
    pub arrow: bool,
    /// The regions under the lines, when the points are on a map.
    pub regions: Vec<MapRegion>,
    /// How longitudes and latitudes are laid on the plane. Ignored when
    /// there are no regions: the points are already on a plane.
    pub projection: MapProjection,
}

const POINT_2D_TUPLE: &[ValueShape] = &[ValueShape::Number, ValueShape::Number];
const POINT_2D_SHAPE: ValueShape = ValueShape::Tuple(POINT_2D_TUPLE);
const COORDS_PAIR_TUPLE: &[ValueShape] = &[POINT_2D_SHAPE, POINT_2D_SHAPE];
const COORDS_PAIR_SHAPE: ValueShape = ValueShape::Tuple(COORDS_PAIR_TUPLE);

struct FlowLineDecode {
    from: Option<(f64, f64)>,
    to: Option<(f64, f64)>,
    coords: Option<((f64, f64), (f64, f64))>,
    value: f32,
    name: String,
}

impl Default for FlowLineDecode {
    fn default() -> Self {
        Self {
            from: None,
            to: None,
            coords: None,
            value: 1.0,
            name: String::new(),
        }
    }
}

fn parse_point_2d(v: &serde_json::Value) -> Option<(f64, f64)> {
    let arr = v.as_array()?;
    let x = arr.first()?.as_f64()?;
    let y = arr.get(1)?.as_f64()?;
    (x.is_finite() && y.is_finite()).then_some((x, y))
}

codec::define_object_spec! {
    static FLOW_LINE_SPEC: ObjectSpec<FlowLineDecode> {
        doc_section: "lines",
        fields: [
            "from" => POINT_2D_SHAPE, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.from = parse_point_2d(v); },
            "to" => POINT_2D_SHAPE, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.to = parse_point_2d(v); },
            "coords" => COORDS_PAIR_SHAPE, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| {
                    if let Some(arr) = v.as_array()
                        && let (Some(a), Some(b)) = (arr.first().and_then(parse_point_2d), arr.get(1).and_then(parse_point_2d))
                    {
                        t.coords = Some((a, b));
                    }
                },
            "value" => ValueShape::Number, default = DefaultMeta::Int(1), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.value = n; } },
            "name" => ValueShape::String, default = DefaultMeta::Str(""), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(s) = scalars::parse_string(v) { t.name = s; } },
        ]
    }
}

codec::define_object_spec! {
    pub(crate) static SPEC: ObjectSpec<LinesChart> {
        doc_section: "",
        finish: |t, obj, ctx| {
            if let Some(geo_json) = obj.get("geo_json") && !geo_json.is_null() {
                let name = obj
                    .get("name_property")
                    .and_then(|v| v.as_str())
                    .unwrap_or("name");
                t.regions = ctx.registry.resolve_geo_json_value(geo_json, name);
            }
        },
        fields: [
            "lines" => ValueShape::ArrayOf(&FLOW_LINE_SPEC.meta), default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Lines)
                => |t, v, ctx| {
                    if let Some(items) = codec::evaluate_array_of(&FLOW_LINE_SPEC, FlowLineDecode::default, v, ctx) {
                        t.lines = items
                            .into_iter()
                            .filter_map(|item| {
                                let (from, to) = match item.coords {
                                    Some((a, b)) => (a, b),
                                    None => (item.from?, item.to?),
                                };
                                Some(FlowLine {
                                    from,
                                    to,
                                    value: item.value,
                                    name: item.name,
                                })
                            })
                            .collect();
                    }
                },
            "curveness" => ValueShape::Number, default = DefaultMeta::Int(0), essential = EssentialMask::bit(ChartId::Lines)
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.curveness = n; } },
            "min_width" => ValueShape::Number, default = DefaultMeta::Int(1), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.min_width = n; } },
            "max_width" => ValueShape::Number, default = DefaultMeta::Int(6), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.max_width = n; } },
            "arrow" => ValueShape::Bool, default = DefaultMeta::Bool(true), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(b) = scalars::parse_bool(v) { t.arrow = b; } },
            "geo_json" => ValueShape::GeoJson, default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Lines)
                => |_, _, _| {},
            "name_property" => ValueShape::String, default = DefaultMeta::Str("name"), essential = EssentialMask::NONE
                => |_, _, _| {},
            "projection" => ValueShape::Enum(&["mercator", "equirectangular"]), default = DefaultMeta::Str("mercator"), essential = EssentialMask::NONE
                => |t, v, _| {
                    if v.as_str().is_some_and(|s| s.eq_ignore_ascii_case("equirectangular")) {
                        t.projection = MapProjection::Equirectangular;
                    }
                },
        ]
    }
}

impl codec::CoreChartCodec for LinesChart {
    const SPEC: &'static ObjectSpec<Self> = &SPEC;
    fn base_and_y_axis_mut(&mut self) -> (&mut ChartBase, &mut Vec<YAxisConfig>) {
        (&mut self.base, &mut self.y_axis_configs)
    }
    fn on_theme_init(&mut self, _base: &codec::BaseDecodeTarget) {
        self.arrow = true;
    }
}

impl LinesChart {
    /// Creates a lines chart on the plane.
    pub fn new(lines: Vec<FlowLine>) -> LinesChart {
        LinesChart::new_with_theme(lines, &get_default_theme_name())
    }
    /// Creates a lines chart with custom theme.
    pub fn new_with_theme(lines: Vec<FlowLine>, theme: &str) -> LinesChart {
        let mut c = LinesChart {
            lines,
            arrow: true,
            ..Default::default()
        };
        let theme = get_theme(theme);
        c.base.fill_theme(theme, &mut c.y_axis_configs);
        c
    }
    /// Creates a lines chart from JSON.
    pub fn from_json(data: &str) -> canvas::Result<LinesChart> {
        let value: serde_json::Value = serde_json::from_str(data)?;
        Self::from_value_checked(&value, false)
    }
    #[allow(dead_code)]
    pub(crate) fn from_value(value: &serde_json::Value) -> canvas::Result<LinesChart> {
        Self::from_value_checked(value, false)
    }
    pub(crate) fn from_value_checked(
        data: &serde_json::Value,
        _prevalidated: bool,
    ) -> canvas::Result<LinesChart> {
        codec::decode_core(data, &[&codec::shared::ENVELOPE_META])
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
        if content.width() <= 0.0 || content.height() <= 0.0 {
            return Ok(c);
        }
        let on_map = !self.regions.is_empty();
        let project = |point: (f64, f64)| -> (f64, f64) {
            if on_map {
                project_geo(self.projection, point)
            } else {
                (point.0, -point.1)
            }
        };
        let mut bounds: Vec<(f64, f64)> = self
            .lines
            .iter()
            .flat_map(|line| [line.from, line.to])
            .filter(|p| p.0.is_finite() && p.1.is_finite())
            .map(project)
            .collect();
        for region in &self.regions {
            for polygon in &region.polygons {
                for ring in polygon {
                    bounds.extend(ring.iter().copied().map(project));
                }
            }
        }
        if bounds.is_empty() {
            self.render_empty_text(content);
            return Ok(c);
        }
        let (mut left, mut top, mut right, mut bottom) = (
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        );
        for (x, y) in &bounds {
            left = left.min(*x);
            right = right.max(*x);
            top = top.min(*y);
            bottom = bottom.max(*y);
        }
        let pad_x = (right - left).max(1.0) * 0.08;
        let pad_y = (bottom - top).max(1.0) * 0.08;
        left -= pad_x;
        right += pad_x;
        top -= pad_y;
        bottom += pad_y;
        let (plot_w, plot_h) = (content.width() as f64, content.height() as f64);
        let scale = (plot_w / (right - left).max(1e-9)).min(plot_h / (bottom - top).max(1e-9));
        let offset_x = (plot_w - (right - left) * scale) / 2.0;
        let offset_y = (plot_h - (bottom - top) * scale) / 2.0;
        let place = |point: (f64, f64)| -> Point {
            let (x, y) = project(point);
            Point {
                x: (offset_x + (x - left) * scale) as f32,
                y: (offset_y + (y - top) * scale) as f32,
            }
        };

        let region_fill = self.grid.stroke_color.with_alpha(36);
        for region in &self.regions {
            for polygon in &region.polygons {
                let rings: Vec<Vec<Point>> = polygon
                    .iter()
                    .map(|ring| ring.iter().copied().map(place).collect())
                    .filter(|ring: &Vec<Point>| ring.len() >= 3)
                    .collect();
                if rings.is_empty() {
                    continue;
                }
                content.shape(Shape {
                    color: Some(self.grid.stroke_color),
                    stroke_width: 1.0,
                    fill: Some(region_fill),
                    rings,
                    ..Default::default()
                });
            }
        }

        let (min_w, max_w) = widths(self.min_width, self.max_width);
        let values: Vec<f32> = self
            .lines
            .iter()
            .map(|line| line.value)
            .filter(|v| v.is_finite())
            .collect();
        let (lo, hi) = values
            .iter()
            .fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
        let span = if lo <= hi { hi - lo } else { 0.0 };
        let width_of = |value: f32| -> f32 {
            // One value, or none that differ: there is no range to scale, so
            // the line takes the full width.
            if !value.is_finite() || span <= f32::EPSILON {
                return max_w;
            }
            let t = ((value - lo) / span).clamp(0.0, 1.0);
            min_w + (max_w - min_w) * t
        };
        let curveness = if self.curveness.is_finite() {
            self.curveness.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        let color = get_color(&self.series.colors, 0).with_alpha(176);
        let show_css_tip = self.tooltip.show && !self.tooltip.title_only;
        let anim_class = self.animation.as_ref().map(|_| "lines-anim".to_string());
        for (idx, line) in self.lines.iter().enumerate() {
            if !line.from.0.is_finite()
                || !line.from.1.is_finite()
                || !line.to.0.is_finite()
                || !line.to.1.is_finite()
            {
                continue;
            }
            let from = place(line.from);
            let to = place(line.to);
            let mut points = bend(from, to, curveness);
            if points.len() < 2 {
                continue;
            }
            let anim_style = self.animation.as_ref().map(|a| a.delay_style(idx));
            let width = width_of(line.value);
            let tip = *points.last().unwrap();
            let before = points[points.len() - 2];
            let direction = (tip.x - before.x, tip.y - before.y);
            let val_text = if line.value.is_finite() {
                format_float(line.value)
            } else {
                "0".to_string()
            };
            let arrow_title =
                (!line.name.is_empty()).then(|| format!("{}: {}", line.name, val_text));
            let tip_text = self
                .tooltip
                .show
                .then(|| arrow_title.clone().unwrap_or_else(|| val_text.clone()));
            if self.arrow {
                // Stop the stroke short of the tip, under the arrow.
                let size = (width * 2.4).max(7.0);
                shorten(&mut points, size * 0.55);
                content.polygon(Polygon {
                    fill: Some(color),
                    points: arrowhead(tip, direction, size),
                    title: arrow_title,
                    class: anim_class.clone(),
                    style: anim_style.clone(),
                    ..Default::default()
                });
            }
            let mid_pt = points[points.len() / 2];
            let line_class = match (anim_class.as_deref(), show_css_tip && tip_text.is_some()) {
                (Some(a), true) => Some(format!("{a} ct-trigger")),
                (Some(a), false) => Some(a.to_string()),
                (None, true) => Some("ct-trigger".to_string()),
                (None, false) => None,
            };
            content.polyline(Polyline {
                color: Some(color),
                stroke_width: width,
                points,
                class: line_class,
                style: anim_style,
                title: tip_text.clone(),
                ..Default::default()
            });
            if show_css_tip && let Some(text) = tip_text {
                content.text_unmeasured(Text {
                    text,
                    class: Some("ct-tip".to_string()),
                    font_weight: self.tooltip.font.weight.clone(),
                    font_family: Some(self.font_family.clone()),
                    font_color: Some(self.tooltip_font_color(self.series.label.font.color)),
                    font_size: Some(self.tooltip_font_size(self.series.label.font.size)),
                    x: Some(mid_pt.x),
                    y: Some(mid_pt.y),
                    dy: Some(-6.0),
                    text_anchor: Some("middle".to_string()),
                    ..Default::default()
                });
            }
        }
        let mut css = String::new();
        if let Some(ref anim) = self.animation {
            css.push_str(&format!(
                "@keyframes lines-in{{from{{opacity:0}}to{{opacity:1}}}} \
                 .lines-anim{{animation:lines-in {}ms {} both}} {REDUCED_MOTION_STYLE}",
                anim.duration,
                anim.safe_easing(),
            ));
        }
        if show_css_tip {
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

impl std::ops::Deref for LinesChart {
    type Target = ChartBase;
    fn deref(&self) -> &ChartBase {
        &self.base
    }
}
impl std::ops::DerefMut for LinesChart {
    fn deref_mut(&mut self) -> &mut ChartBase {
        &mut self.base
    }
}

fn widths(min_width: f32, max_width: f32) -> (f32, f32) {
    let mut min_w = if min_width > 0.0 { min_width } else { 1.0 };
    let mut max_w = if max_width > 0.0 { max_width } else { 6.0 };
    if max_w < min_w {
        std::mem::swap(&mut min_w, &mut max_w);
    }
    (min_w, max_w)
}

/// Longitude and latitude on the plane, y growing downwards. The same
/// projection as [`MapChart`](super::MapChart).
fn project_geo(projection: MapProjection, (lon, lat): (f64, f64)) -> (f64, f64) {
    match projection {
        MapProjection::Equirectangular => (lon, -lat),
        MapProjection::Mercator => {
            let lat = lat.clamp(-85.0, 85.0).to_radians();
            let y = (std::f64::consts::FRAC_PI_4 + lat / 2.0).tan().ln();
            (lon, -y.to_degrees())
        }
    }
}

/// The line from `from` to `to`, bent by `curveness`. Straight when that
/// is 0. Twenty-four steps are enough that the arc reads as a curve.
fn bend(from: Point, to: Point, curveness: f32) -> Vec<Point> {
    let dx = to.x - from.x;
    let dy = to.y - from.y;
    let len = (dx * dx + dy * dy).sqrt();
    if len < 0.5 {
        return vec![];
    }
    if curveness.abs() < 1e-3 {
        return vec![from, to];
    }
    let (nx, ny) = (-dy / len, dx / len);
    let (cx, cy) = (
        (from.x + to.x) / 2.0 + nx * curveness * len,
        (from.y + to.y) / 2.0 + ny * curveness * len,
    );
    const STEPS: usize = 24;
    (0..=STEPS)
        .map(|i| {
            let t = i as f32 / STEPS as f32;
            let u = 1.0 - t;
            Point {
                x: u * u * from.x + 2.0 * u * t * cx + t * t * to.x,
                y: u * u * from.y + 2.0 * u * t * cy + t * t * to.y,
            }
        })
        .collect()
}

/// Pulls the last point back along the line by `by` pixels, so the stroke
/// ends under the arrow instead of past its tip.
fn shorten(points: &mut [Point], by: f32) {
    let Some(tip) = points.last().copied() else {
        return;
    };
    let Some(prev) = points.iter().rev().nth(1).copied() else {
        return;
    };
    let (dx, dy) = (tip.x - prev.x, tip.y - prev.y);
    let len = (dx * dx + dy * dy).sqrt();
    if len < 0.5 {
        return;
    }
    let step = by.min(len * 0.8);
    if let Some(last) = points.last_mut() {
        last.x -= dx / len * step;
        last.y -= dy / len * step;
    }
}

fn arrowhead(tip: Point, direction: (f32, f32), size: f32) -> Vec<Point> {
    let len = (direction.0 * direction.0 + direction.1 * direction.1)
        .sqrt()
        .max(1e-3);
    let (dx, dy) = (direction.0 / len, direction.1 / len);
    let (px, py) = (-dy, dx);
    let wing = size * 0.42;
    vec![
        tip,
        Point {
            x: tip.x - dx * size + px * wing,
            y: tip.y - dy * size + py * wing,
        },
        Point {
            x: tip.x - dx * size - px * wing,
            y: tip.y - dy * size - py * wing,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::LinesChart;

    #[test]
    fn plane_width_follows_value_and_a_curve_bends() {
        let straight = LinesChart::from_json(
            r#"{
                "arrow": false,
                "lines": [
                    {"from": [0, 0], "to": [10, 0], "value": 1},
                    {"from": [0, 2], "to": [10, 2], "value": 5}
                ]
            }"#,
        )
        .unwrap();
        let svg = straight.svg().unwrap();
        let widths: Vec<f32> = svg
            .split("<polyline ")
            .skip(1)
            .map(|tag| {
                let attrs = &tag[..tag.find('>').unwrap()];
                let key = "stroke-width=\"";
                if let Some(pos) = attrs.find(key) {
                    let start = pos + key.len();
                    let end = start + attrs[start..].find('"').unwrap();
                    attrs[start..end].parse().unwrap()
                } else {
                    1.0
                }
            })
            .collect();
        assert_eq!(vec![1.0, 6.0], widths, "{svg}");
        assert_eq!(2, svg.matches("<polyline ").count());
        let points = |svg: &str| {
            svg.split("<polyline ")
                .nth(1)
                .unwrap()
                .split("points=\"")
                .nth(1)
                .unwrap()
                .split('"')
                .next()
                .unwrap()
                .to_string()
        };
        let first = points(&svg);
        assert_eq!(1, first.matches(' ').count(), "{first}");

        let curved = LinesChart::from_json(
            r#"{"curveness": 0.4, "lines": [{"from": [0, 0], "to": [10, 0], "value": 3}]}"#,
        )
        .unwrap();
        let curved = curved.svg().unwrap();
        let points = points(&curved);
        assert!(points.matches(' ').count() > 8, "{points}");
        assert!(curved.contains("<polygon "), "{curved}");
    }

    #[test]
    fn map_lines_sit_on_the_regions() {
        let chart = LinesChart::from_json(
            r#"{
                "projection": "equirectangular",
                "curveness": 0,
                "lines": [{"coords": [[0.2, 0.2], [0.8, 0.8]], "value": 4, "name": "across"}],
                "geo_json": {
                    "type": "Feature",
                    "properties": {"name": "square"},
                    "geometry": {"type": "Polygon", "coordinates": [[[0, 0], [1, 0], [1, 1], [0, 1], [0, 0]]]}
                }
            }"#,
        )
        .unwrap();
        assert_eq!(1, chart.regions.len());
        let svg = chart.svg().unwrap();
        assert!(svg.contains("<path "), "{svg}");
        assert!(svg.contains("<polyline "), "{svg}");
        assert!(svg.contains("across: 4"), "{svg}");
        assert_snapshot!("lines_chart/map.svg", svg);
    }

    #[test]
    fn migration_flows_over_the_sample_country() {
        let chart =
            LinesChart::from_json(include_str!("../../asset/lines_chart/flows.json")).unwrap();
        assert_eq!(11, chart.regions.len());
        assert_eq!(16, chart.lines.len());
        let svg = chart.svg().unwrap();
        assert_eq!(16, svg.matches("<polyline ").count(), "{svg}");
        assert!(svg.contains("Migration between regions"), "{svg}");
        assert!(svg.contains("Cedar → Glen: 220"), "{svg}");
        assert_snapshot!("lines_chart/flows.svg", svg);
        #[cfg(feature = "png")]
        super::super::save_test_asset("image/lines.png", &crate::svg_to_png(&svg).unwrap());
    }
}
