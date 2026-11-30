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
use super::color::*;
use super::common::*;
use super::component::*;
use super::params::*;
use super::theme::{get_default_theme_name, get_theme};
use super::util::*;
use crate::charts::measure_text_width_family;
use std::collections::HashMap;

/// Default minimum font size in pixels.
const DEFAULT_MIN_FONT_SIZE: f32 = 14.0;
/// Default maximum font size in pixels.
const DEFAULT_MAX_FONT_SIZE: f32 = 52.0;
/// Default minimum gap in pixels around each placed word box.
const DEFAULT_WORD_GAP: f32 = 4.0;
/// Default deterministic PRNG seed for layout reproducibility.
const DEFAULT_SEED: u64 = 42;
/// Maximum number of words placed per chart.
const MAX_WORDS: usize = 300;
/// Spatial grid cell size in pixels.
const CELL_SIZE: f32 = 32.0;
/// Padding kept inside the word cloud plot edges.
const EDGE_PADDING: f32 = 2.0;

// ── Public data model ──────────────────────────────────────────────────────────

/// One word or phrase entry in a [`WordCloudChart`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WordCloudItem {
    /// The word or phrase to render.
    pub name: String,
    /// Relative weight / frequency controlling font size between
    /// `min_font_size` and `max_font_size`.
    pub value: f32,
    /// Optional explicit color override; when `None`, colored from the
    /// theme palette (by `category` when non-empty, or by word rank).
    pub color: Option<Color>,
    /// Optional category / group name; words in the same category share a
    /// theme palette color and appear in the top legend.
    pub category: String,
}

impl WordCloudItem {
    /// Creates a weighted word entry.
    pub fn new(name: impl Into<String>, value: f32) -> Self {
        Self {
            name: name.into(),
            value,
            color: None,
            category: String::new(),
        }
    }
}

impl<S: Into<String>> From<(S, f32)> for WordCloudItem {
    fn from((name, value): (S, f32)) -> Self {
        Self::new(name, value)
    }
}

fn word_cloud_item_from_value(v: &serde_json::Value) -> Option<WordCloudItem> {
    if !v.is_object() {
        return None;
    }
    Some(WordCloudItem {
        name: get_string_from_value(v, "name").unwrap_or_default(),
        value: get_f32_from_value(v, "value").unwrap_or(0.0),
        color: get_color_from_value(v, "color"),
        category: get_string_from_value(v, "category").unwrap_or_default(),
    })
}

// ── WordCloudChart ─────────────────────────────────────────────────────────────

/// A deterministic word cloud laying out weighted words along an Archimedean
/// spiral without collisions.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WordCloudChart {
    /// Shared chart options (size, title/sub_title, legend, margin, tooltip, texts);
    /// exposed directly through `Deref`, e.g. `chart.title.text`.
    pub base: ChartBase,
    y_axis_configs: Vec<YAxisConfig>,

    /// Words and weights to place in the cloud.
    pub words: Vec<WordCloudItem>,
    /// Font size in pixels for the smallest positive weight. Default: `14.0`.
    pub min_font_size: f32,
    /// Font size in pixels for the largest weight. Default: `52.0`.
    pub max_font_size: f32,
    /// Minimum gap in pixels around each placed word's bounding box. Default: `4.0`.
    pub word_gap: f32,
    /// Candidate rotation angles in degrees sampled deterministically per
    /// word (e.g. `[0.0]` horizontal only, `[0.0, -90.0]` horizontal + vertical).
    /// Default: `vec![0.0]`.
    pub rotation_angles: Vec<f32>,
    /// Deterministic PRNG seed controlling spiral phase and angle choice. Default: `42`.
    pub seed: u64,
    /// Optional CSS font-weight applied to every word; when `None`, words in
    /// the top weights render with `"bold"`.
    pub font_weight: Option<String>,
}

impl std::ops::Deref for WordCloudChart {
    type Target = ChartBase;
    fn deref(&self) -> &ChartBase {
        &self.base
    }
}
impl std::ops::DerefMut for WordCloudChart {
    fn deref_mut(&mut self) -> &mut ChartBase {
        &mut self.base
    }
}

impl WordCloudChart {
    fn fill_default(&mut self) {
        self.min_font_size = DEFAULT_MIN_FONT_SIZE;
        self.max_font_size = DEFAULT_MAX_FONT_SIZE;
        self.word_gap = DEFAULT_WORD_GAP;
        self.rotation_angles = vec![0.0];
        self.seed = DEFAULT_SEED;
    }

    /// Creates a word cloud chart with the default theme.
    pub fn new(words: Vec<WordCloudItem>) -> WordCloudChart {
        Self::new_with_theme(words, &get_default_theme_name())
    }

    /// Creates a word cloud chart with a custom theme.
    pub fn new_with_theme(words: Vec<WordCloudItem>, theme: &str) -> WordCloudChart {
        let mut c = WordCloudChart {
            words,
            ..Default::default()
        };
        c.base.fill_theme(get_theme(theme), &mut c.y_axis_configs);
        c.fill_default();
        c
    }

    /// Creates a word cloud chart from a JSON string.
    pub fn from_json(data: &str) -> canvas::Result<WordCloudChart> {
        let mut c = WordCloudChart::default();
        let value = c.base.fill_option(
            data,
            &mut c.y_axis_configs,
            super::schema::WORD_CLOUD_FIELDS,
        )?;
        c.fill_default();
        if let Some(arr) = value.get("words").and_then(|v| v.as_array()) {
            c.words = arr.iter().filter_map(word_cloud_item_from_value).collect();
        }
        if let Some(v) = get_f32_from_value(&value, "min_font_size") {
            c.min_font_size = v;
        }
        if let Some(v) = get_f32_from_value(&value, "max_font_size") {
            c.max_font_size = v;
        }
        if let Some(v) = get_f32_from_value(&value, "word_gap") {
            c.word_gap = v;
        }
        if let Some(v) = get_f32_slice_from_value(&value, "rotation_angles") {
            c.rotation_angles = v;
        }
        if let Some(v) = value.get("seed").and_then(|v| v.as_u64()) {
            c.seed = v;
        }
        if let Some(v) = get_string_from_value(&value, "font_weight") {
            c.font_weight = Some(v);
        }
        Ok(c)
    }

    /// Renders the word cloud chart to an SVG string.
    pub fn svg(&self) -> canvas::Result<String> {
        let mut c = self.new_canvas();
        let mut axis_top = self.render_header(&mut c);

        let mut valid: Vec<(usize, &WordCloudItem)> = self
            .words
            .iter()
            .enumerate()
            .filter(|(_, w)| !w.name.trim().is_empty() && w.value.is_finite() && w.value > 0.0)
            .collect();

        let mut categories: Vec<&str> = Vec::new();
        for &(_, item) in &valid {
            if !item.category.is_empty() && !categories.contains(&item.category.as_str()) {
                categories.push(item.category.as_str());
            }
        }
        if !categories.is_empty() && self.legend.show.unwrap_or(true) {
            let entries: Vec<(&str, Color)> = categories
                .iter()
                .enumerate()
                .map(|(i, name)| (*name, get_color(&self.series.colors, i)))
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
        let (cw, ch) = (content.width(), content.height());
        if cw <= 0.0 || ch <= 0.0 {
            return c.svg();
        }
        if valid.is_empty() {
            self.render_empty_text(content);
            return c.svg();
        }

        valid.sort_by(|a, b| b.1.value.total_cmp(&a.1.value));
        valid.truncate(MAX_WORDS);

        let mut min_fs = if self.min_font_size > 0.0 && self.min_font_size.is_finite() {
            self.min_font_size
        } else {
            DEFAULT_MIN_FONT_SIZE
        };
        let mut max_fs = if self.max_font_size > 0.0 && self.max_font_size.is_finite() {
            self.max_font_size
        } else {
            DEFAULT_MAX_FONT_SIZE
        };
        if max_fs < min_fs {
            std::mem::swap(&mut min_fs, &mut max_fs);
        }
        let max_fs_eff = max_fs.min((ch * 0.42).max(8.0));
        let min_fs_eff = min_fs.min(max_fs_eff);

        let (lo, hi) = valid.iter().fold((f32::MAX, f32::MIN), |(a, b), (_, w)| {
            (a.min(w.value), b.max(w.value))
        });

        let angles: Vec<f32> = self
            .rotation_angles
            .iter()
            .copied()
            .filter(|a| a.is_finite())
            .collect();
        let angles = if angles.is_empty() { vec![0.0] } else { angles };
        let half_gap = if self.word_gap.is_finite() && self.word_gap >= 0.0 {
            self.word_gap * 0.5
        } else {
            DEFAULT_WORD_GAP * 0.5
        };

        let mut placed: Vec<PlacedWord<'_>> = Vec::with_capacity(valid.len());
        let mut grid: HashMap<(i32, i32), Vec<usize>> = HashMap::new();

        let floor_fs = min_fs_eff.min(8.0);
        let avail_w = ((cw - 2.0 * EDGE_PADDING) * 0.92).max(1.0);
        let avail_h = ((ch - 2.0 * EDGE_PADDING) * 0.92).max(1.0);

        for (rank, &(_, item)) in valid.iter().enumerate() {
            let t = if hi > lo {
                ((item.value - lo) / (hi - lo)).clamp(0.0, 1.0)
            } else {
                0.5
            };
            let mut fs = ((min_fs_eff + (max_fs_eff - min_fs_eff) * t.sqrt()) * 2.0).round() * 0.5;
            let weight = self
                .font_weight
                .clone()
                .or_else(|| (t >= 0.65).then(|| "bold".to_string()));
            let is_bold = weight.as_deref().is_some_and(|w| {
                w.eq_ignore_ascii_case("bold") || w.parse::<u32>().is_ok_and(|n| n >= 600)
            });

            let mut rng = self.seed ^ (rank as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
            let angle = if rank == 0 && angles.iter().any(|a| a.abs() < 1e-3) {
                0.0
            } else {
                angles[(splitmix64(&mut rng) as usize) % angles.len()]
            };
            let theta0 = if rank == 0 {
                0.0
            } else {
                next_f32(&mut rng) * std::f32::consts::TAU
            };

            let (w, h) = measure_word_box(&self.font_family, fs, &item.name, is_bold);
            let rad = angle.to_radians();
            let (au_x, au_y) = (rad.cos().abs(), rad.sin().abs());
            let aabb_w = w * au_x + h * au_y;
            let aabb_h = w * au_y + h * au_x;
            let fit_scale = (avail_w / aabb_w.max(1.0)).min(avail_h / aabb_h.max(1.0));
            if fit_scale < 1.0 {
                fs = (((fs * fit_scale).max(floor_fs)) * 2.0).floor() * 0.5;
            }

            let placed_word = try_place_word(
                &self.font_family,
                item,
                rank,
                fs,
                floor_fs,
                is_bold,
                weight.clone(),
                angle,
                theta0,
                half_gap,
                (cw, ch),
                &placed,
                &grid,
            );
            if let Some(word) = placed_word {
                let idx = placed.len();
                insert_grid(&mut grid, &word, idx);
                placed.push(word);
            }
        }

        if placed.is_empty() {
            self.render_empty_text(content);
            return c.svg();
        }

        // Optically recenter the word cloud within the content box.
        let (mut min_x, mut max_x, mut min_y, mut max_y) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        for p in &placed {
            min_x = min_x.min(p.cx - p.raw_aabb_hw);
            max_x = max_x.max(p.cx + p.raw_aabb_hw);
            min_y = min_y.min(p.cy - p.raw_aabb_hh);
            max_y = max_y.max(p.cy + p.raw_aabb_hh);
        }
        let dx_lo = EDGE_PADDING - min_x;
        let dx_hi = (cw - EDGE_PADDING) - max_x;
        let dx = if dx_lo <= dx_hi {
            ((cw - (min_x + max_x)) * 0.5).clamp(dx_lo, dx_hi)
        } else {
            0.0
        };
        let dy_lo = EDGE_PADDING - min_y;
        let dy_hi = (ch - EDGE_PADDING) - max_y;
        let dy = if dy_lo <= dy_hi {
            ((ch - (min_y + max_y)) * 0.5).clamp(dy_lo, dy_hi)
        } else {
            0.0
        };
        for p in &mut placed {
            p.cx += dx;
            p.cy += dy;
        }

        let colors: Vec<Color> = placed
            .iter()
            .map(|p| {
                if let Some(col) = p.item.color {
                    col
                } else if !p.item.category.is_empty() {
                    let cat_idx = categories
                        .iter()
                        .position(|c| *c == p.item.category)
                        .unwrap_or(0);
                    get_color(&self.series.colors, cat_idx)
                } else {
                    get_color(&self.series.colors, p.rank)
                }
            })
            .collect();

        for (p, &color) in placed.iter().zip(colors.iter()) {
            let transform = (p.angle.abs() > 1e-3).then(|| {
                format!(
                    "rotate({} {} {})",
                    format_float(p.angle),
                    format_float(p.cx + content.margin.left),
                    format_float(p.cy + content.margin.top)
                )
            });
            content.text_unmeasured(Text {
                text: p.item.name.clone(),
                font_family: Some(self.font_family.clone()),
                font_size: Some(p.font_size),
                font_color: Some(color),
                font_weight: p.weight.clone(),
                x: Some(p.cx),
                y: Some(p.cy),
                text_anchor: Some("middle".to_string()),
                dominant_baseline: Some("central".to_string()),
                transform,
                ..Default::default()
            });
        }

        if self.tooltip.show {
            for p in &placed {
                let tip_text = format!("{}: {}", p.item.name, format_float(p.item.value));
                content.rect(Rect {
                    fill: Some(Color::transparent().into()),
                    left: p.cx - p.raw_aabb_hw,
                    top: p.cy - p.raw_aabb_hh,
                    width: p.raw_aabb_hw * 2.0,
                    height: p.raw_aabb_hh * 2.0,
                    class: Some("ct-trigger".to_string()),
                    title: Some(tip_text.clone()),
                    dataset: vec![
                        ("name".to_string(), p.item.name.clone()),
                        ("value".to_string(), format_float(p.item.value)),
                    ],
                    ..Default::default()
                });
                content.text_unmeasured(Text {
                    text: tip_text,
                    class: Some("ct-tip".to_string()),
                    font_weight: self.tooltip.font.weight.clone(),
                    font_family: Some(self.font_family.clone()),
                    font_color: Some(self.tooltip_font_color(self.series.label.font.color)),
                    font_size: Some(self.tooltip_font_size(self.series.label.font.size)),
                    x: Some(p.cx),
                    y: Some((p.cy - p.raw_aabb_hh - 6.0).max(10.0)),
                    text_anchor: Some("middle".to_string()),
                    dominant_baseline: Some("central".to_string()),
                    ..Default::default()
                });
            }
            c.svg_with_style(TOOLTIP_STYLE)
        } else {
            c.svg()
        }
    }
}

struct PlacedWord<'a> {
    item: &'a WordCloudItem,
    rank: usize,
    cx: f32,
    cy: f32,
    hw: f32,
    hh: f32,
    raw_aabb_hw: f32,
    raw_aabb_hh: f32,
    aabb_hw: f32,
    aabb_hh: f32,
    ux: f32,
    uy: f32,
    angle: f32,
    font_size: f32,
    weight: Option<String>,
}

fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn next_f32(state: &mut u64) -> f32 {
    (splitmix64(state) >> 40) as f32 / (1u32 << 24) as f32
}

fn is_wide_char(c: char) -> bool {
    matches!(
        c,
        '\u{2E80}'..='\u{9FFF}'
            | '\u{AC00}'..='\u{D7AF}'
            | '\u{F900}'..='\u{FAFF}'
            | '\u{FE30}'..='\u{FE4F}'
            | '\u{FF01}'..='\u{FF60}'
            | '\u{FFE0}'..='\u{FFE6}'
            | '\u{20000}'..='\u{2FA1F}'
    )
}

fn measure_word_box(font_family: &str, font_size: f32, text: &str, bold: bool) -> (f32, f32) {
    let measured = measure_text_width_family(font_family, font_size, text).unwrap_or_default();
    let wide_count = text.chars().filter(|&c| is_wide_char(c)).count();
    let base_w = if wide_count > 0 {
        let narrow: String = text.chars().filter(|&c| !is_wide_char(c)).collect();
        let narrow_w = if narrow.is_empty() {
            0.0
        } else {
            measure_text_width_family(font_family, font_size, &narrow)
                .map(|b| b.width())
                .unwrap_or_default()
        };
        measured
            .width()
            .max(wide_count as f32 * font_size * 1.02 + narrow_w)
    } else {
        measured.width().max(font_size * 0.4)
    };
    let w = if bold { base_w * 1.06 } else { base_w };
    let h = font_size * 1.08;
    (w, h)
}

#[allow(clippy::too_many_arguments)]
fn try_place_word<'a>(
    font_family: &str,
    item: &'a WordCloudItem,
    rank: usize,
    fs: f32,
    min_fs: f32,
    is_bold: bool,
    weight: Option<String>,
    angle: f32,
    theta0: f32,
    half_gap: f32,
    bounds: (f32, f32),
    placed: &[PlacedWord<'_>],
    grid: &HashMap<(i32, i32), Vec<usize>>,
) -> Option<PlacedWord<'a>> {
    if let Some(word) = spiral_search(
        font_family,
        item,
        rank,
        fs,
        is_bold,
        weight.clone(),
        angle,
        theta0,
        half_gap,
        bounds,
        placed,
        grid,
    ) {
        return Some(word);
    }
    let mut cur_fs = fs;
    for _ in 0..6 {
        if cur_fs <= min_fs + 0.01 {
            break;
        }
        let mut shrunk = (((cur_fs * 0.78).max(min_fs)) * 2.0).round() * 0.5;
        if (cur_fs - shrunk).abs() < 0.25 {
            shrunk = (cur_fs - 0.5).max(min_fs);
        }
        if shrunk >= cur_fs {
            break;
        }
        cur_fs = shrunk;
        if let Some(word) = spiral_search(
            font_family,
            item,
            rank,
            cur_fs,
            is_bold,
            weight.clone(),
            angle,
            theta0,
            half_gap,
            bounds,
            placed,
            grid,
        ) {
            return Some(word);
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn spiral_search<'a>(
    font_family: &str,
    item: &'a WordCloudItem,
    rank: usize,
    fs: f32,
    is_bold: bool,
    weight: Option<String>,
    angle: f32,
    theta0: f32,
    half_gap: f32,
    (cw, ch): (f32, f32),
    placed: &[PlacedWord<'_>],
    grid: &HashMap<(i32, i32), Vec<usize>>,
) -> Option<PlacedWord<'a>> {
    let (w, h) = measure_word_box(font_family, fs, &item.name, is_bold);
    let raw_hw = w * 0.5;
    let raw_hh = h * 0.5;
    let hw = raw_hw + half_gap;
    let hh = raw_hh + half_gap;
    let rad = angle.to_radians();
    let (ux, uy) = (rad.cos(), rad.sin());
    let (au_x, au_y) = (ux.abs(), uy.abs());
    let raw_aabb_hw = raw_hw * au_x + raw_hh * au_y;
    let raw_aabb_hh = raw_hw * au_y + raw_hh * au_x;
    let aabb_hw = hw * au_x + hh * au_y;
    let aabb_hh = hw * au_y + hh * au_x;

    let mut candidate = PlacedWord {
        item,
        rank,
        cx: 0.0,
        cy: 0.0,
        hw,
        hh,
        raw_aabb_hw,
        raw_aabb_hh,
        aabb_hw,
        aabb_hh,
        ux,
        uy,
        angle,
        font_size: fs,
        weight,
    };

    let center_x = cw * 0.5;
    let center_y = ch * 0.5;
    let aspect = (cw / ch.max(1.0)).clamp(0.5, 2.5);
    const B: f32 = 3.2;
    const DS: f32 = 4.0;
    let max_r = cw.hypot(ch) * 0.65;

    let fits_and_clear = |cand: &PlacedWord<'_>| -> bool {
        if cand.cx - cand.raw_aabb_hw < EDGE_PADDING
            || cand.cx + cand.raw_aabb_hw > cw - EDGE_PADDING
            || cand.cy - cand.raw_aabb_hh < EDGE_PADDING
            || cand.cy + cand.raw_aabb_hh > ch - EDGE_PADDING
        {
            return false;
        }
        !collides(cand, placed, grid)
    };

    if rank == 0 {
        candidate.cx = center_x;
        candidate.cy = center_y;
        if fits_and_clear(&candidate) {
            return Some(candidate);
        }
    }

    let mut theta = theta0;
    for _ in 0..1800 {
        let r = B * (theta - theta0);
        if r > max_r {
            break;
        }
        candidate.cx = center_x + aspect * r * theta.cos();
        candidate.cy = center_y + r * theta.sin();
        if fits_and_clear(&candidate) {
            return Some(candidate);
        }
        let d_theta = (DS / r.max(3.5)).clamp(0.05, 0.55);
        theta += d_theta;
    }
    None
}

fn cell_range(word: &PlacedWord<'_>) -> (i32, i32, i32, i32) {
    let c0 = ((word.cx - word.aabb_hw) / CELL_SIZE).floor() as i32;
    let c1 = ((word.cx + word.aabb_hw) / CELL_SIZE).floor() as i32;
    let r0 = ((word.cy - word.aabb_hh) / CELL_SIZE).floor() as i32;
    let r1 = ((word.cy + word.aabb_hh) / CELL_SIZE).floor() as i32;
    (c0, c1, r0, r1)
}

fn insert_grid(grid: &mut HashMap<(i32, i32), Vec<usize>>, word: &PlacedWord<'_>, idx: usize) {
    let (c0, c1, r0, r1) = cell_range(word);
    for col in c0..=c1 {
        for row in r0..=r1 {
            grid.entry((col, row)).or_default().push(idx);
        }
    }
}

fn collides(
    cand: &PlacedWord<'_>,
    placed: &[PlacedWord<'_>],
    grid: &HashMap<(i32, i32), Vec<usize>>,
) -> bool {
    let (c0, c1, r0, r1) = cell_range(cand);
    for col in c0..=c1 {
        for row in r0..=r1 {
            let Some(bucket) = grid.get(&(col, row)) else {
                continue;
            };
            for &idx in bucket {
                let other = &placed[idx];
                if (cand.cx - other.cx).abs() < cand.aabb_hw + other.aabb_hw
                    && (cand.cy - other.cy).abs() < cand.aabb_hh + other.aabb_hh
                    && obb_overlaps(cand, other)
                {
                    return true;
                }
            }
        }
    }
    false
}

fn obb_overlaps(a: &PlacedWord<'_>, b: &PlacedWord<'_>) -> bool {
    let tx = b.cx - a.cx;
    let ty = b.cy - a.cy;

    // Project onto A's local axes, then B's local axes (4 separating axes).
    let axes = [
        (a.ux, a.uy, a.hw, true),
        (-a.uy, a.ux, a.hh, true),
        (b.ux, b.uy, b.hw, false),
        (-b.uy, b.ux, b.hh, false),
    ];
    for (nx, ny, own_r, is_a) in axes {
        let dist = (tx * nx + ty * ny).abs();
        let other_r = if is_a {
            b.hw * (b.ux * nx + b.uy * ny).abs() + b.hh * (-b.uy * nx + b.ux * ny).abs()
        } else {
            a.hw * (a.ux * nx + a.uy * ny).abs() + a.hh * (-a.uy * nx + a.ux * ny).abs()
        };
        if dist >= own_r + other_r {
            return false;
        }
    }
    true
}
