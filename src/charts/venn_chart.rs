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

use std::f64::consts::PI;

use super::base::ChartBase;
use super::canvas;
use super::color::*;
use super::common::*;
use super::component::*;
use super::params::*;
use super::theme::{get_default_theme_name, get_theme};
use super::util::*;
use crate::charts::measure_text_width_family;

const FOUR_PLUS_SUGGESTION: &str =
    "use `table` or `heatmap` to compare intersections across 4 or more sets";

/// A set or intersection entry in a [`VennChart`].
///
/// Follows the `venn.js` convention: 1-element `sets` entries declare total
/// individual set sizes, and 2- or 3-element `sets` entries declare intersection
/// sizes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VennData {
    /// Set names belonging to this region (1 to 3 distinct set names total per chart).
    pub sets: Vec<String>,
    /// Numeric value associated with this set or intersection (non-negative).
    pub value: f32,
    /// Optional explicit label; overrides the outer set title on 1-set entries
    /// or the region value text on 2- or 3-set intersection entries.
    pub label: Option<String>,
    /// Optional explicit fill/stroke color override (primarily for 1-set entries).
    pub color: Option<Color>,
}

impl VennData {
    /// Creates a Venn set or intersection entry from `sets` and `value`.
    pub fn new(sets: Vec<String>, value: f32) -> Self {
        Self {
            sets,
            value,
            label: None,
            color: None,
        }
    }
}

impl<S: Into<String>> From<(Vec<S>, f32)> for VennData {
    fn from((sets, value): (Vec<S>, f32)) -> Self {
        Self::new(sets.into_iter().map(Into::into).collect(), value)
    }
}

/// Type alias for a single structured JSON validation finding emitted by [`inspect_venn_json`].
pub(crate) type VennIssueTuple = (String, &'static str, String, Option<String>, Option<String>);

/// Inspects a raw `data` JSON value from a Venn chart for structural limits
/// and semantic constraints without aborting schema collection.
///
/// Returns `(entry_count, distinct_set_count, issues)`.
pub(crate) fn inspect_venn_json(
    data_val: &serde_json::Value,
) -> (usize, usize, Vec<VennIssueTuple>) {
    let mut issues = Vec::new();
    let Some(items) = data_val.as_array() else {
        return (0, 0, issues);
    };

    let mut distinct_sets: Vec<String> = Vec::new();
    let mut reported_too_many = false;

    for (idx, item) in items.iter().enumerate() {
        let Some(obj) = item.as_object() else {
            continue;
        };
        if let Some(sets) = obj.get("sets").and_then(|v| v.as_array()) {
            if sets.is_empty() {
                issues.push((
                    format!("data[{idx}].sets"),
                    "params",
                    "each Venn data entry must name at least one set".to_string(),
                    Some("1 to 3 set names".to_string()),
                    None,
                ));
            } else {
                for (si, s) in sets.iter().enumerate() {
                    let Some(raw) = s.as_str() else {
                        continue;
                    };
                    let name = raw.trim();
                    if name.is_empty() {
                        issues.push((
                            format!("data[{idx}].sets[{si}]"),
                            "params",
                            "set name cannot be empty".to_string(),
                            None,
                            None,
                        ));
                        continue;
                    }
                    if !distinct_sets.iter().any(|existing| existing == name) {
                        distinct_sets.push(name.to_string());
                    }
                }
                if sets.len() > 3 && !reported_too_many {
                    reported_too_many = true;
                    issues.push((
                        format!("data[{idx}].sets"),
                        "out_of_range",
                        format!(
                            "Venn entry references {} sets; Venn diagrams support at most 3 sets",
                            sets.len()
                        ),
                        Some("1 to 3 distinct sets".to_string()),
                        Some(FOUR_PLUS_SUGGESTION.to_string()),
                    ));
                }
            }
        }
        if let Some(val) = obj.get("value").and_then(|v| v.as_f64())
            && (!val.is_finite() || val < 0.0)
        {
            issues.push((
                format!("data[{idx}].value"),
                "out_of_range",
                format!("Venn entry value must be non-negative, got {val}"),
                Some(">= 0".to_string()),
                None,
            ));
        }
    }

    if distinct_sets.len() > 3 && !reported_too_many {
        issues.push((
            "data".to_string(),
            "out_of_range",
            format!(
                "Venn chart has {} distinct sets ({}); maximum supported is 3",
                distinct_sets.len(),
                distinct_sets.join(", ")
            ),
            Some("1 to 3 distinct sets".to_string()),
            Some(FOUR_PLUS_SUGGESTION.to_string()),
        ));
    }

    (items.len(), distinct_sets.len(), issues)
}

fn validate_venn_entries(data: &[VennData]) -> canvas::Result<Vec<String>> {
    let mut distinct_sets: Vec<String> = Vec::new();
    for (idx, entry) in data.iter().enumerate() {
        if entry.sets.is_empty() {
            return Err(canvas::Error::Params {
                message: format!("Venn entry `{idx}` must specify at least one set name"),
            });
        }
        if !entry.value.is_finite() || entry.value < 0.0 {
            return Err(canvas::Error::Params {
                message: format!(
                    "Venn entry `{idx}` value must be finite and non-negative, got {}",
                    entry.value
                ),
            });
        }
        for raw in &entry.sets {
            let name = raw.trim();
            if name.is_empty() {
                return Err(canvas::Error::Params {
                    message: format!("Venn entry `{idx}` contains an empty set name"),
                });
            }
            if !distinct_sets.iter().any(|s| s == name) {
                distinct_sets.push(name.to_string());
            }
        }
    }
    if distinct_sets.len() > 3 {
        return Err(canvas::Error::Params {
            message: format!(
                "Venn chart supports 1 to 3 distinct sets, got {} ({}); {FOUR_PLUS_SUGGESTION}",
                distinct_sets.len(),
                distinct_sets.join(", ")
            ),
        });
    }
    Ok(distinct_sets)
}

/// Area of the circular lens overlap between two circles with radii `r0, r1`
/// separated by distance `d`.
fn circle_overlap_area(r0: f64, r1: f64, d: f64) -> f64 {
    if r0 <= 0.0 || r1 <= 0.0 {
        return 0.0;
    }
    if d >= r0 + r1 {
        return 0.0;
    }
    if d <= (r0 - r1).abs() {
        let min_r = r0.min(r1);
        return PI * min_r * min_r;
    }
    let alpha0 = ((d * d + r0 * r0 - r1 * r1) / (2.0 * d * r0))
        .clamp(-1.0, 1.0)
        .acos();
    let alpha1 = ((d * d + r1 * r1 - r0 * r0) / (2.0 * d * r1))
        .clamp(-1.0, 1.0)
        .acos();
    let under_root = ((-d + r0 + r1) * (d + r0 - r1) * (d - r0 + r1) * (d + r0 + r1)).max(0.0);
    r0 * r0 * alpha0 + r1 * r1 * alpha1 - 0.5 * under_root.sqrt()
}

/// Solves the center-to-center distance `d` whose two-circle overlap equals
/// `target_overlap` using 64-step bisection.
fn solve_pair_distance(r0: f64, r1: f64, target_overlap: f64) -> f64 {
    let min_area = PI * r0.min(r1).powi(2);
    if target_overlap <= 1e-12 || min_area <= 1e-12 {
        return (r0 + r1) * 1.08;
    }
    if target_overlap >= min_area * (1.0 - 1e-9) {
        return (r0 - r1).abs() * 0.55;
    }
    let mut lo = (r0 - r1).abs();
    let mut hi = r0 + r1;
    for _ in 0..64 {
        let mid = 0.5 * (lo + hi);
        if circle_overlap_area(r0, r1, mid) > target_overlap {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

#[derive(Clone, Copy)]
struct SolvedCircle {
    cx: f64,
    cy: f64,
    r: f64,
}

fn solve_layout(
    n: usize,
    eff_sizes: &[f64],
    pair_targets: &[[f64; 3]; 3],
    triple_target: Option<f64>,
    proportional: bool,
) -> Vec<SolvedCircle> {
    if n == 1 {
        let r = if proportional {
            (eff_sizes[0].max(1e-6) / PI).sqrt()
        } else {
            1.0
        };
        return vec![SolvedCircle {
            cx: 0.0,
            cy: 0.0,
            r,
        }];
    }

    if n == 2 {
        if !proportional {
            let r = 1.0;
            let d = if pair_targets[0][1] <= 0.0 { 2.2 } else { 1.15 };
            return vec![
                SolvedCircle {
                    cx: -0.5 * d,
                    cy: 0.0,
                    r,
                },
                SolvedCircle {
                    cx: 0.5 * d,
                    cy: 0.0,
                    r,
                },
            ];
        }
        let max_size = eff_sizes[0].max(eff_sizes[1]).max(1e-6);
        let floor = max_size * 0.0025;
        let r0 = (eff_sizes[0].max(floor) / PI).sqrt();
        let r1 = (eff_sizes[1].max(floor) / PI).sqrt();
        let d = solve_pair_distance(r0, r1, pair_targets[0][1]);
        return vec![
            SolvedCircle {
                cx: -0.5 * d,
                cy: 0.0,
                r: r0,
            },
            SolvedCircle {
                cx: 0.5 * d,
                cy: 0.0,
                r: r1,
            },
        ];
    }

    // 3 sets
    if !proportional {
        let r = 1.0;
        let has_any_overlap =
            pair_targets[0][1] > 0.0 || pair_targets[0][2] > 0.0 || pair_targets[1][2] > 0.0;
        let dist = if has_any_overlap { 1.15 } else { 2.25 };
        let rad = dist / 3.0_f64.sqrt();
        return vec![
            SolvedCircle {
                cx: 0.0,
                cy: -rad,
                r,
            },
            SolvedCircle {
                cx: -0.5 * dist,
                cy: 0.5 * rad,
                r,
            },
            SolvedCircle {
                cx: 0.5 * dist,
                cy: 0.5 * rad,
                r,
            },
        ];
    }

    let max_size = eff_sizes[0].max(eff_sizes[1]).max(eff_sizes[2]).max(1e-6);
    let floor = max_size * 0.0025;
    let r = [
        (eff_sizes[0].max(floor) / PI).sqrt(),
        (eff_sizes[1].max(floor) / PI).sqrt(),
        (eff_sizes[2].max(floor) / PI).sqrt(),
    ];
    let d01 = solve_pair_distance(r[0], r[1], pair_targets[0][1]);
    let d02 = solve_pair_distance(r[0], r[2], pair_targets[0][2]);
    let d12 = solve_pair_distance(r[1], r[2], pair_targets[1][2]);

    let mut pos = [(0.0_f64, 0.0_f64), (d01, 0.0_f64), (0.0_f64, 0.0_f64)];
    if d01 > 1e-6 {
        let x2 = (d01 * d01 + d02 * d02 - d12 * d12) / (2.0 * d01);
        let sq = d02 * d02 - x2 * x2;
        if sq >= 0.0 {
            pos[2] = (x2, -sq.sqrt().max(0.05 * r[2]));
        } else {
            let clamped_x = x2.clamp(-d02, d01 + d12);
            pos[2] = (clamped_x, -0.25 * (d02 + d12).max(r[2]));
        }
    } else {
        pos[2] = (0.0, -d02.max(0.25 * r[2]));
    }

    let area_ref = (eff_sizes[0] + eff_sizes[1] + eff_sizes[2]).max(1e-6) / 3.0;
    let loss = |p: &[(f64, f64); 3]| -> f64 {
        let mut total = 0.0;
        for (i, j) in [(0usize, 1usize), (0, 2), (1, 2)] {
            let dist = ((p[i].0 - p[j].0).powi(2) + (p[i].1 - p[j].1).powi(2)).sqrt();
            let area = circle_overlap_area(r[i], r[j], dist);
            let diff = (area - pair_targets[i][j]) / area_ref;
            total += diff * diff;
        }
        if let Some(triple) = triple_target {
            // Coarse 12x12 estimate over the global bounding box to reward matching triple overlap.
            let min_x = (p[0].0 - r[0]).min(p[1].0 - r[1]).min(p[2].0 - r[2]);
            let max_x = (p[0].0 + r[0]).max(p[1].0 + r[1]).max(p[2].0 + r[2]);
            let min_y = (p[0].1 - r[0]).min(p[1].1 - r[1]).min(p[2].1 - r[2]);
            let max_y = (p[0].1 + r[0]).max(p[1].1 + r[1]).max(p[2].1 + r[2]);
            let span_x = (max_x - min_x).max(1e-9);
            let span_y = (max_y - min_y).max(1e-9);
            let grid = 12usize;
            let mut inside = 0usize;
            for gy in 0..grid {
                let y = min_y + span_y * ((gy as f64 + 0.5) / grid as f64);
                for gx in 0..grid {
                    let x = min_x + span_x * ((gx as f64 + 0.5) / grid as f64);
                    if (0..3).all(|k| {
                        let dx = x - p[k].0;
                        let dy = y - p[k].1;
                        dx * dx + dy * dy <= r[k] * r[k]
                    }) {
                        inside += 1;
                    }
                }
            }
            let est_triple = (inside as f64 / (grid * grid) as f64) * span_x * span_y;
            let diff = (est_triple - triple) / area_ref;
            total += 0.35 * diff * diff;
        }
        total
    };

    // Deterministic coordinate pattern search guarded by RenderLimits.
    let scale_ref = (r[0] + r[1] + r[2]).max(1e-6);
    let mut step = scale_ref * 0.25;
    let mut best_loss = loss(&pos);
    let d = std::f64::consts::FRAC_1_SQRT_2;
    let dirs = [
        (1.0, 0.0),
        (-1.0, 0.0),
        (0.0, 1.0),
        (0.0, -1.0),
        (d, d),
        (-d, d),
        (d, -d),
        (-d, -d),
    ];
    for _iter in 0..80 {
        if !super::limits::charge_work(1) {
            break;
        }
        let mut improved = false;
        for idx in 1..3 {
            let orig = pos[idx];
            let mut best_candidate = orig;
            for &(dx, dy) in &dirs {
                pos[idx] = (orig.0 + dx * step, orig.1 + dy * step);
                let cand = loss(&pos);
                if cand + 1e-12 < best_loss {
                    best_loss = cand;
                    best_candidate = pos[idx];
                    improved = true;
                }
            }
            pos[idx] = best_candidate;
        }
        if !improved {
            step *= 0.55;
            if step < scale_ref * 1e-4 {
                break;
            }
        }
    }

    (0..3)
        .map(|i| SolvedCircle {
            cx: pos[i].0,
            cy: pos[i].1,
            r: r[i],
        })
        .collect()
}

/// A 1–3 set Venn diagram rendering area-proportional or classic symmetric
/// overlapping circles with labeled regions and hover tooltips.
#[derive(Clone, Debug, PartialEq)]
pub struct VennChart {
    /// The shared chart options (size, title, legend, series colors, tooltip);
    /// exposed directly on the chart through `Deref`, e.g. `chart.title.text`.
    pub base: ChartBase,
    y_axis_configs: Vec<YAxisConfig>,
    /// Set sizes and intersection regions in `venn.js` format (`1–3` distinct sets).
    pub data: Vec<VennData>,
    /// When `true` (default), circle areas and intersection overlaps are scaled
    /// proportionally to `data` values; when `false`, uses equal-radius circles.
    pub proportional: bool,
    /// Draws outer set titles and interior region value labels (default: `true`).
    pub label_show: bool,
    /// Circle fill opacity in `[0.0, 1.0]` (default: `0.35`).
    pub fill_opacity: f32,
    /// Stroke width of set circles in pixels (default: `2.0`).
    pub stroke_width: f32,
    /// Value formatter supporting `{c}` and `{t}` (thousands-grouped); empty
    /// formats values via `format_float`.
    pub value_formatter: String,
}

impl Default for VennChart {
    fn default() -> Self {
        Self {
            base: ChartBase::default(),
            y_axis_configs: Vec::new(),
            data: Vec::new(),
            proportional: true,
            label_show: true,
            fill_opacity: 0.35,
            stroke_width: 2.0,
            value_formatter: String::new(),
        }
    }
}

impl std::ops::Deref for VennChart {
    type Target = ChartBase;
    fn deref(&self) -> &ChartBase {
        &self.base
    }
}

impl std::ops::DerefMut for VennChart {
    fn deref_mut(&mut self) -> &mut ChartBase {
        &mut self.base
    }
}

impl VennChart {
    /// Creates a Venn diagram chart with the given theme.
    pub fn new_with_theme(data: Vec<VennData>, theme: &str) -> VennChart {
        let mut c = VennChart {
            data,
            ..Default::default()
        };
        c.base.fill_theme(get_theme(theme), &mut c.y_axis_configs);
        c
    }

    /// Creates a Venn diagram chart with the default theme.
    pub fn new(data: Vec<VennData>) -> VennChart {
        VennChart::new_with_theme(data, &get_default_theme_name())
    }

    /// Creates a Venn diagram chart from JSON options.
    pub fn from_json(json: &str) -> canvas::Result<VennChart> {
        let value: serde_json::Value = serde_json::from_str(json)?;
        Self::from_value_checked(&value, false)
    }
    #[allow(dead_code)]
    pub(crate) fn from_value(value: &serde_json::Value) -> canvas::Result<VennChart> {
        Self::from_value_checked(value, false)
    }
    pub(crate) fn from_value_checked(
        value: &serde_json::Value,
        prevalidated: bool,
    ) -> canvas::Result<VennChart> {
        let mut c = VennChart::default();
        c.base.fill_option_value(
            value,
            &mut c.y_axis_configs,
            super::schema::VENN_FIELDS,
            prevalidated,
        )?;

        if let Some(arr) = value.get("data").and_then(|v| v.as_array()) {
            let mut parsed = Vec::with_capacity(arr.len());
            for item in arr {
                let sets = get_string_slice_from_value(item, "sets").unwrap_or_default();
                let val = get_f32_from_value(item, "value").unwrap_or(0.0);
                let label = get_string_from_value(item, "label");
                let color = get_color_from_value(item, "color");
                parsed.push(VennData {
                    sets,
                    value: val,
                    label,
                    color,
                });
            }
            c.data = parsed;
        }
        if let Some(v) = get_bool_from_value(value, "proportional") {
            c.proportional = v;
        }
        if let Some(v) = get_bool_from_value(value, "label_show") {
            c.label_show = v;
        }
        if let Some(op) = get_f32_from_value(value, "fill_opacity") {
            if !op.is_finite() || !(0.0..=1.0).contains(&op) {
                return Err(canvas::Error::Params {
                    message: format!("fill_opacity must be within 0.0..=1.0, got {op}"),
                });
            }
            c.fill_opacity = op;
        }
        if let Some(sw) = get_f32_from_value(value, "stroke_width") {
            if !sw.is_finite() || sw < 0.0 {
                return Err(canvas::Error::Params {
                    message: format!("stroke_width must be >= 0.0, got {sw}"),
                });
            }
            c.stroke_width = sw;
        }
        if let Some(fmt) = get_string_from_value(value, "value_formatter") {
            c.value_formatter = fmt;
        }

        let _ = validate_venn_entries(&c.data)?;
        Ok(c)
    }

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
            |c| c.canvas()?.svg(),
        )
    }

    fn format_value(&self, value: f32) -> String {
        if self.value_formatter.is_empty() {
            format_float(value)
        } else {
            LabelOption {
                series_name: String::new(),
                category_name: String::new(),
                value,
                percentage: 0.0,
                formatter: self.value_formatter.clone(),
            }
            .format()
        }
    }

    /// Lays the chart out on a canvas whose components [`svg`](Self::svg)
    /// serialises.
    pub fn canvas(&self) -> canvas::Result<canvas::Canvas> {
        let distinct_sets = validate_venn_entries(&self.data)?;
        super::limits::charge_nodes(self.data.len().max(distinct_sets.len()))?;

        let n = distinct_sets.len();
        let mut c = self.new_canvas();
        let mut axis_top = self.render_header(&mut c);

        // Precompute colors and display names for each set before optional legend.
        let mut set_colors: Vec<Option<Color>> = vec![None; n];
        let mut set_titles = distinct_sets.clone();
        let mut region_values = [0.0_f64; 8];
        let mut region_present = [false; 8];
        let mut region_labels: [Option<String>; 8] = Default::default();
        let mut mask_order: Vec<usize> = Vec::with_capacity(self.data.len());

        for entry in &self.data {
            let mut mask = 0usize;
            for raw in &entry.sets {
                let trimmed = raw.trim();
                if let Some(pos) = distinct_sets.iter().position(|s| s == trimmed) {
                    mask |= 1 << pos;
                }
            }
            if mask == 0 {
                continue;
            }
            if !region_present[mask] {
                mask_order.push(mask);
            }
            region_present[mask] = true;
            region_values[mask] += f64::from(entry.value);
            if entry.sets.len() == 1 && mask.count_ones() == 1 {
                let idx = mask.trailing_zeros() as usize;
                if let Some(col) = entry.color {
                    set_colors[idx] = Some(col);
                }
                if let Some(ref lbl) = entry.label
                    && !lbl.is_empty()
                {
                    set_titles[idx] = lbl.clone();
                }
            } else if let Some(ref lbl) = entry.label
                && !lbl.is_empty()
            {
                region_labels[mask] = Some(lbl.clone());
            }
        }
        let set_colors: Vec<Color> = set_colors
            .into_iter()
            .enumerate()
            .map(|(i, opt)| opt.unwrap_or_else(|| get_color(&self.series.colors, i)))
            .collect();

        if n > 0 && self.legend.show.unwrap_or(false) {
            let entries: Vec<(&str, Color)> = set_titles
                .iter()
                .zip(set_colors.iter())
                .map(|(name, col)| (name.as_str(), *col))
                .collect();
            axis_top += self.render_legend_entries(
                c.child(Box {
                    top: axis_top,
                    ..Default::default()
                }),
                &entries,
            );
        }

        let mut content = c.child(Box {
            top: axis_top,
            ..Default::default()
        });
        let cw = content.width();
        let ch = content.height();
        if cw <= 0.0 || ch <= 0.0 {
            return Ok(c);
        }

        let any_positive = region_values.iter().any(|&v| v > 0.0);
        if n == 0 || !any_positive {
            self.render_empty_text(content);
            return Ok(c);
        }

        // Compute inclusive target size for each set and each unordered pair.
        let mut pair_targets = [[0.0_f64; 3]; 3];
        let mut triple_target = None;
        if n == 3 && region_present[0b111] {
            triple_target = Some(region_values[0b111]);
        }
        for i in 0..n {
            for j in (i + 1)..n {
                let m = (1 << i) | (1 << j);
                // If user supplied triple intersection alongside pairs, pairs are
                // already inclusive in venn.js, otherwise include explicit triple if pair absent.
                let val = if region_present[m] {
                    region_values[m].max(triple_target.unwrap_or(0.0))
                } else {
                    triple_target.unwrap_or(0.0)
                };
                pair_targets[i][j] = val;
                pair_targets[j][i] = val;
            }
        }

        let mut eff_sizes = vec![0.0_f64; n];
        for i in 0..n {
            let mut s = region_values[1 << i];
            for (j, &target) in pair_targets[i].iter().enumerate().take(n) {
                if i != j {
                    s = s.max(target);
                }
            }
            if n == 3 {
                let others: Vec<usize> = (0..3).filter(|&k| k != i).collect();
                let p_sum = pair_targets[i][others[0]] + pair_targets[i][others[1]]
                    - triple_target.unwrap_or(0.0);
                s = s.max(p_sum);
            }
            eff_sizes[i] = s.max(0.0);
        }
        if eff_sizes.iter().all(|&s| s <= 0.0) {
            self.render_empty_text(content);
            return Ok(c);
        }

        let raw_circles = solve_layout(
            n,
            &eff_sizes,
            &pair_targets,
            triple_target,
            self.proportional,
        );
        let mut min_x = f64::MAX;
        let mut max_x = f64::MIN;
        let mut min_y = f64::MAX;
        let mut max_y = f64::MIN;
        for sc in &raw_circles {
            min_x = min_x.min(sc.cx - sc.r);
            max_x = max_x.max(sc.cx + sc.r);
            min_y = min_y.min(sc.cy - sc.r);
            max_y = max_y.max(sc.cy + sc.r);
        }
        let world_w = (max_x - min_x).max(1e-6);
        let world_h = (max_y - min_y).max(1e-6);

        let label_font_size = self.series.label.font.size.max(11.0);
        let max_title_w = if self.label_show {
            set_titles
                .iter()
                .filter_map(|t| {
                    measure_text_width_family(&self.font_family, label_font_size, t)
                        .ok()
                        .map(|b| b.width())
                })
                .fold(0.0_f32, f32::max)
        } else {
            0.0
        };
        let pad_x = if self.label_show {
            (max_title_w * 0.55 + 14.0).min(cw * 0.24)
        } else {
            10.0
        };
        let pad_y = if self.label_show {
            (label_font_size * 1.8 + 10.0).min(ch * 0.22)
        } else {
            10.0
        };
        let usable_w = f64::from((cw - 2.0 * pad_x).max(12.0));
        let usable_h = f64::from((ch - 2.0 * pad_y).max(12.0));
        let scale = (usable_w / world_w).min(usable_h / world_h);
        let world_cx = 0.5 * (min_x + max_x);
        let world_cy = 0.5 * (min_y + max_y);
        let canvas_cx = f64::from(cw) * 0.5;
        let canvas_cy = f64::from(ch) * 0.5;

        let circles: Vec<SolvedCircle> = raw_circles
            .iter()
            .map(|sc| SolvedCircle {
                cx: canvas_cx + (sc.cx - world_cx) * scale,
                cy: canvas_cy + (sc.cy - world_cy) * scale,
                r: sc.r * scale,
            })
            .collect();

        let alpha_u8 = self.fill_alpha((self.fill_opacity.clamp(0.0, 1.0) * 255.0).round() as u8);
        let sw = self.stroke_width.max(0.0);
        let anim_class = self.animation.as_ref().map(|_| "venn-anim".to_string());
        for (i, sc) in circles.iter().enumerate() {
            let color = set_colors[i];
            content.circle(Circle {
                stroke_color: Some(color),
                fill: Some(color.with_alpha(alpha_u8)),
                stroke_width: sw,
                cx: sc.cx as f32,
                cy: sc.cy as f32,
                r: sc.r as f32,
                class: anim_class.clone(),
                style: self.animation.as_ref().map(|a| a.delay_style(i)),
                ..Default::default()
            });
        }

        // Compute outer set label positions avoiding all other circles.
        let text_color = if !self.series.label.font.color.is_zero() {
            self.series.label.font.color
        } else {
            self.title.font.color
        };
        let title_color = if !self.title.font.color.is_zero() {
            self.title.font.color
        } else {
            text_color
        };
        let mut set_title_coords = vec![Point::default(); n];
        let mut title_widths = vec![0.0_f32; n];
        for (i, title) in set_titles.iter().enumerate() {
            let tw = measure_text_width_family(&self.font_family, label_font_size, title)
                .map(|b| b.width())
                .unwrap_or(title.len() as f32 * label_font_size * 0.55);
            title_widths[i] = tw;
            let sc = circles[i];
            let gap = label_font_size * 0.75 + 8.0;
            let cand_r = sc.r + f64::from(gap);
            let mut best_score = f64::NEG_INFINITY;
            let mut best_pt = (sc.cx, (sc.cy - cand_r).max(f64::from(label_font_size)));
            for step in 0..24 {
                // Sample angles clockwise starting from top (-PI/2)
                let angle = -PI * 0.5 + (step as f64) * (2.0 * PI / 24.0);
                let tx = sc.cx + cand_r * angle.cos();
                let ty = sc.cy + cand_r * angle.sin();
                let half_w = f64::from(tw * 0.5 + 4.0);
                let half_h = f64::from(label_font_size * 0.65);
                if tx - half_w < 4.0
                    || tx + half_w > f64::from(cw) - 4.0
                    || ty - half_h < 4.0
                    || ty + half_h > f64::from(ch) - 4.0
                {
                    continue;
                }
                let mut min_other = f64::MAX;
                for (j, other) in circles.iter().enumerate() {
                    if i == j {
                        continue;
                    }
                    let dist = ((tx - other.cx).powi(2) + (ty - other.cy).powi(2)).sqrt() - other.r;
                    min_other = min_other.min(dist);
                }
                if n == 1 {
                    min_other = 100.0;
                }
                // Slight tie-breaker preferring top / upper positions.
                let score = min_other - angle.sin() * 0.5;
                if score > best_score {
                    best_score = score;
                    best_pt = (tx, ty);
                }
            }
            let clamped_x =
                (best_pt.0 as f32).clamp(tw * 0.5 + 4.0, (cw - tw * 0.5 - 4.0).max(tw * 0.5 + 4.0));
            let clamped_y = (best_pt.1 as f32).clamp(
                label_font_size * 0.65 + 2.0,
                (ch - label_font_size * 0.65 - 2.0).max(label_font_size * 0.65 + 2.0),
            );
            set_title_coords[i] = Point::from((clamped_x, clamped_y));
        }

        if self.label_show {
            for (i, title) in set_titles.iter().enumerate() {
                let p = set_title_coords[i];
                content.text(Text {
                    text: title.clone(),
                    font_family: Some(self.font_family.clone()),
                    font_color: Some(title_color),
                    font_size: Some(label_font_size),
                    font_weight: Some("bold".to_string()),
                    x: Some(p.x),
                    y: Some(p.y),
                    text_anchor: Some("middle".to_string()),
                    dominant_baseline: Some("central".to_string()),
                    class: anim_class.clone(),
                    style: self.animation.as_ref().map(|a| a.delay_style(i)),
                    ..Default::default()
                });
            }
        }

        // Deterministic 72x72 pole-of-inaccessibility sampling for every region bitmask.
        let mut p_min_x = f64::MAX;
        let mut p_max_x = f64::MIN;
        let mut p_min_y = f64::MAX;
        let mut p_max_y = f64::MIN;
        for sc in &circles {
            p_min_x = p_min_x.min(sc.cx - sc.r);
            p_max_x = p_max_x.max(sc.cx + sc.r);
            p_min_y = p_min_y.min(sc.cy - sc.r);
            p_max_y = p_max_y.max(sc.cy + sc.r);
        }
        let span_px = (p_max_x - p_min_x).max(1.0);
        let span_py = (p_max_y - p_min_y).max(1.0);
        let grid = 72usize;
        let max_masks = 1usize << n;
        let mut best_clear = vec![0.0_f64; max_masks];
        let mut best_pos: Vec<Option<(f32, f32)>> = vec![None; max_masks];
        let mut sum_pos = vec![(0.0_f64, 0.0_f64, 0usize); max_masks];

        for gy in 0..grid {
            let y = p_min_y + span_py * ((gy as f64 + 0.5) / grid as f64);
            for gx in 0..grid {
                let x = p_min_x + span_px * ((gx as f64 + 0.5) / grid as f64);
                let mut mask = 0usize;
                let mut clearance = f64::MAX;
                for (i, sc) in circles.iter().enumerate() {
                    let dist = ((x - sc.cx).powi(2) + (y - sc.cy).powi(2)).sqrt();
                    let signed = sc.r - dist;
                    if signed >= 0.0 {
                        mask |= 1 << i;
                    }
                    clearance = clearance.min(signed.abs());
                }
                if mask != 0 {
                    sum_pos[mask].0 += x;
                    sum_pos[mask].1 += y;
                    sum_pos[mask].2 += 1;
                    if clearance > best_clear[mask] {
                        best_clear[mask] = clearance;
                        best_pos[mask] = Some((x as f32, y as f32));
                    }
                }
            }
        }

        // Refine pole slightly toward region centroid if centroid preserves >= 75% clearance.
        let point_mask_and_clear = |x: f64, y: f64| -> (usize, f64) {
            let mut m = 0usize;
            let mut cl = f64::MAX;
            for (i, sc) in circles.iter().enumerate() {
                let dist = ((x - sc.cx).powi(2) + (y - sc.cy).powi(2)).sqrt();
                let s = sc.r - dist;
                if s >= 0.0 {
                    m |= 1 << i;
                }
                cl = cl.min(s.abs());
            }
            (m, cl)
        };
        for mask in 1..max_masks {
            let count = sum_pos[mask].2;
            if count > 0
                && let Some((bx, by)) = best_pos[mask]
            {
                let cx_m = sum_pos[mask].0 / count as f64;
                let cy_m = sum_pos[mask].1 / count as f64;
                let mx = 0.5 * f64::from(bx) + 0.5 * cx_m;
                let my = 0.5 * f64::from(by) + 0.5 * cy_m;
                let (m_mid, cl_mid) = point_mask_and_clear(mx, my);
                if m_mid == mask && cl_mid >= best_clear[mask] * 0.75 {
                    best_pos[mask] = Some((mx as f32, my as f32));
                    best_clear[mask] = cl_mid;
                }
            }
        }

        // Fall back for single-set chart: center label exactly in the circle.
        if n == 1 && !circles.is_empty() {
            best_pos[1] = Some((circles[0].cx as f32, circles[0].cy as f32));
            best_clear[1] = circles[0].r;
        }

        let tip_font_color = self.tooltip_font_color(title_color);
        let tip_font_size = self.tooltip_font_size(label_font_size);

        for mask in mask_order {
            let Some((rx, ry)) = best_pos[mask] else {
                continue;
            };
            let value = region_values[mask] as f32;
            let sets_joined: String = (0..n)
                .filter(|&i| (mask & (1 << i)) != 0)
                .map(|i| set_titles[i].as_str())
                .collect::<Vec<_>>()
                .join(" ∩ ");
            let formatted_val = self.format_value(value);
            let dataset = vec![
                ("sets".to_string(), sets_joined.clone()),
                ("value".to_string(), format_float(value)),
            ];

            if self.tooltip.show {
                let tip_text = format!("{sets_joined}: {formatted_val}");
                let hit_r = (best_clear[mask] as f32).clamp(10.0, 26.0);
                content.circle(Circle {
                    cx: rx,
                    cy: ry,
                    r: hit_r,
                    fill: Some(Color::transparent()),
                    stroke_width: 0.0,
                    title: Some(tip_text.clone()),
                    class: Some("ct-trigger".to_string()),
                    dataset,
                    ..Default::default()
                });
                content.text_unmeasured(Text {
                    text: tip_text,
                    class: Some("ct-tip".to_string()),
                    font_weight: self.tooltip.font.weight.clone(),
                    font_family: Some(self.font_family.clone()),
                    font_color: Some(tip_font_color),
                    font_size: Some(tip_font_size),
                    x: Some(rx),
                    y: Some(ry),
                    dy: Some(-(label_font_size * 0.9)),
                    text_anchor: Some("middle".to_string()),
                    ..Default::default()
                });
            }

            if self.label_show {
                let display = if mask.count_ones() > 1
                    && let Some(ref lbl) = region_labels[mask]
                {
                    lbl.clone()
                } else {
                    formatted_val
                };
                if !display.is_empty() {
                    let step = mask.count_ones() as usize;
                    content.text(Text {
                        text: display,
                        font_family: Some(self.font_family.clone()),
                        font_color: Some(title_color),
                        font_size: Some(label_font_size),
                        x: Some(rx),
                        y: Some(ry),
                        text_anchor: Some("middle".to_string()),
                        dominant_baseline: Some("central".to_string()),
                        class: anim_class.clone(),
                        style: self.animation.as_ref().map(|a| a.delay_style(step)),
                        ..Default::default()
                    });
                }
            }
        }

        let mut css = String::new();
        if let Some(ref anim) = self.animation {
            css.push_str(&format!(
                "@keyframes venn-in{{from{{opacity:0}}to{{opacity:1}}}} \
                 .venn-anim{{animation:venn-in {}ms {} both}} {REDUCED_MOTION_STYLE}",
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
