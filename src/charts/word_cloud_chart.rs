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
use super::diag::DiagResult;
use super::limits::LimitAccountant;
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

codec::define_object_spec! {
    static WORD_ITEM_SPEC: ObjectSpec<WordCloudItem> {
        doc_section: "words",
        fields: [
            "name" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(s) = scalars::parse_string(v) { t.name = s; } },
            "value" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.value = n; } },
            "color" => ValueShape::Color, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.color = scalars::parse_color(v); },
            "category" => ValueShape::String, default = DefaultMeta::Str(""), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(s) = scalars::parse_string(v) { t.category = s; } },
        ]
    }
}

codec::define_object_spec! {
    pub(crate) static SPEC: ObjectSpec<WordCloudChart> {
        doc_section: "",
        fields: [
            "words" => ValueShape::ArrayOf(&WORD_ITEM_SPEC.meta), default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::WordCloud)
                => |t, v, ctx| {
                    if let Some(items) = codec::evaluate_array_of(&WORD_ITEM_SPEC, WordCloudItem::default, v, ctx) {
                        t.words = items;
                    }
                },
            "min_font_size" => ValueShape::Number, default = DefaultMeta::Int(14), essential = EssentialMask::bit(ChartId::WordCloud)
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.min_font_size = n; } },
            "max_font_size" => ValueShape::Number, default = DefaultMeta::Int(52), essential = EssentialMask::bit(ChartId::WordCloud)
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.max_font_size = n; } },
            "word_gap" => ValueShape::Number, default = DefaultMeta::Int(4), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.word_gap = n; } },
            "rotation_angles" => ValueShape::NumberArray, default = DefaultMeta::Json("[0]"), essential = EssentialMask::bit(ChartId::WordCloud)
                => |t, v, _| { if let Some(a) = scalars::parse_f32_slice(v) { t.rotation_angles = a; } },
            "seed" => ValueShape::Uint, default = DefaultMeta::Int(42), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(s) = v.as_u64() { t.seed = s; } },
            "font_weight" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.font_weight = scalars::parse_string(v); },
        ]
    }
}

impl codec::CoreChartCodec for WordCloudChart {
    const SPEC: &'static ObjectSpec<Self> = &SPEC;
    fn base_and_y_axis_mut(&mut self) -> (&mut ChartBase, &mut Vec<YAxisConfig>) {
        (&mut self.base, &mut self.y_axis_configs)
    }
    fn on_theme_init(&mut self, _base: &codec::BaseDecodeTarget) {
        self.fill_default();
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
        let value: serde_json::Value = serde_json::from_str(data)?;
        Self::from_value_checked(&value, false)
    }
    #[allow(dead_code)]
    pub(crate) fn from_value(value: &serde_json::Value) -> canvas::Result<WordCloudChart> {
        Self::from_value_checked(value, false)
    }
    pub(crate) fn from_value_checked(
        value: &serde_json::Value,
        _prevalidated: bool,
    ) -> canvas::Result<WordCloudChart> {
        codec::decode_core(value, &[&codec::shared::ENVELOPE_META])
    }

    pub(crate) fn account_limits(&self, acc: &mut LimitAccountant<'_>) -> DiagResult<()> {
        let count = self
            .words
            .iter()
            .filter(|w| !w.name.trim().is_empty() && w.value.is_finite() && w.value > 0.0)
            .count();
        acc.charge_nodes("words", count)
    }

    /// Renders the word cloud chart to an SVG string.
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
        let mut axis_top = self.render_header(&mut c);

        let mut valid: Vec<(usize, &WordCloudItem)> = self
            .words
            .iter()
            .enumerate()
            .filter(|(_, w)| !w.name.trim().is_empty() && w.value.is_finite() && w.value > 0.0)
            .collect();
        self.account_limits(&mut LimitAccountant::Runtime)
            .map_err(|d| (*d).into_error())?;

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
            return Ok(c);
        }
        if valid.is_empty() {
            self.render_empty_text(content);
            return Ok(c);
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
        let mut grid = SpatialGrid::new(cw, ch, half_gap);
        let mut scratch = PlacementScratch {
            seen_stamp: vec![0; valid.len()],
            stamp: 0,
            spiral_pts: Vec::with_capacity(1800),
            narrow_buf: String::new(),
        };

        let floor_fs = min_fs_eff.min(8.0);
        let avail_w = ((cw - 2.0 * EDGE_PADDING) * 0.92).max(1.0);
        let avail_h = ((ch - 2.0 * EDGE_PADDING) * 0.92).max(1.0);
        let default_weight = self.font_weight.as_deref();
        let mut work_exhausted = false;

        for (rank, &(_, item)) in valid.iter().enumerate() {
            if work_exhausted {
                break;
            }
            let t = if hi > lo {
                ((item.value - lo) / (hi - lo)).clamp(0.0, 1.0)
            } else {
                0.5
            };
            let mut fs = ((min_fs_eff + (max_fs_eff - min_fs_eff) * t.sqrt()) * 2.0).round() * 0.5;
            let weight: Option<&str> = default_weight.or_else(|| (t >= 0.65).then_some("bold"));
            let is_bold = weight.is_some_and(|w| {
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

            let (w, h) = measure_word_box(
                &self.font_family,
                fs,
                &item.name,
                is_bold,
                &mut scratch.narrow_buf,
            );
            let rad = angle.to_radians();
            let (au_x, au_y) = (rad.cos().abs(), rad.sin().abs());
            let aabb_w = w * au_x + h * au_y;
            let aabb_h = w * au_y + h * au_x;
            let fit_scale = (avail_w / aabb_w.max(1.0)).min(avail_h / aabb_h.max(1.0));
            let initial_box = if fit_scale < 1.0 {
                fs = (((fs * fit_scale).max(floor_fs)) * 2.0).floor() * 0.5;
                None
            } else {
                Some((w, h))
            };

            let placed_word = try_place_word(
                &self.font_family,
                item,
                rank,
                fs,
                floor_fs,
                is_bold,
                weight,
                angle,
                theta0,
                half_gap,
                (cw, ch),
                initial_box,
                &placed,
                &grid,
                &mut scratch,
                &mut work_exhausted,
            );
            if let Some(word) = placed_word {
                let idx = placed.len();
                grid.insert(&word, idx);
                placed.push(word);
            }
            if work_exhausted {
                break;
            }
        }

        if placed.is_empty() {
            self.render_empty_text(content);
            return Ok(c);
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

        let anim_class = self.animation.as_ref().map(|_| "wc-anim".to_string());
        for (idx, p) in placed.iter().enumerate() {
            let color = if let Some(col) = p.item.color {
                col
            } else if !p.item.category.is_empty() {
                let cat_idx = categories
                    .iter()
                    .position(|c| *c == p.item.category)
                    .unwrap_or(0);
                get_color(&self.series.colors, cat_idx)
            } else {
                get_color(&self.series.colors, p.rank)
            };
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
                font_weight: p.weight.map(str::to_string),
                x: Some(p.cx),
                y: Some(p.cy),
                text_anchor: Some("middle".to_string()),
                dominant_baseline: Some("central".to_string()),
                transform,
                class: anim_class.clone(),
                style: self.animation.as_ref().map(|a| a.delay_style(idx)),
                ..Default::default()
            });
        }

        if self.tooltip.show {
            let tip_font_color = self.tooltip_font_color(self.series.label.font.color);
            let tip_font_size = self.tooltip_font_size(self.series.label.font.size);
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
                    font_color: Some(tip_font_color),
                    font_size: Some(tip_font_size),
                    x: Some(p.cx),
                    y: Some((p.cy - p.raw_aabb_hh - 6.0).max(10.0)),
                    text_anchor: Some("middle".to_string()),
                    dominant_baseline: Some("central".to_string()),
                    ..Default::default()
                });
            }
        }
        let mut css = String::new();
        if let Some(ref anim) = self.animation {
            css.push_str(&format!(
                "@keyframes wc-in{{from{{opacity:0}}to{{opacity:1}}}} \
                 .wc-anim{{animation:wc-in {}ms {} both}} {REDUCED_MOTION_STYLE}",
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
    axis_aligned: bool,
    angle: f32,
    font_size: f32,
    weight: Option<&'a str>,
}

struct SpatialGrid {
    min_col: i32,
    max_col: i32,
    min_row: i32,
    max_row: i32,
    cols: usize,
    flat: Vec<Vec<usize>>,
    extra: HashMap<(i32, i32), Vec<usize>>,
}

impl SpatialGrid {
    fn new(cw: f32, ch: f32, half_gap: f32) -> Self {
        let margin = (half_gap * 1.5).max(0.0);
        let min_col = ((EDGE_PADDING - margin) / CELL_SIZE).floor() as i32;
        let max_col = ((cw - EDGE_PADDING + margin) / CELL_SIZE).floor() as i32;
        let min_row = ((EDGE_PADDING - margin) / CELL_SIZE).floor() as i32;
        let max_row = ((ch - EDGE_PADDING + margin) / CELL_SIZE).floor() as i32;
        let cols = (max_col - min_col + 1).max(1) as usize;
        let rows = (max_row - min_row + 1).max(1) as usize;
        let flat = if cols.saturating_mul(rows) <= 32_768 {
            vec![Vec::new(); cols * rows]
        } else {
            Vec::new()
        };
        Self {
            min_col,
            max_col,
            min_row,
            max_row,
            cols,
            flat,
            extra: HashMap::new(),
        }
    }

    #[inline]
    fn flat_index(&self, col: i32, row: i32) -> Option<usize> {
        if !self.flat.is_empty()
            && col >= self.min_col
            && col <= self.max_col
            && row >= self.min_row
            && row <= self.max_row
        {
            Some((row - self.min_row) as usize * self.cols + (col - self.min_col) as usize)
        } else {
            None
        }
    }

    #[inline]
    fn get_bucket(&self, col: i32, row: i32) -> Option<&[usize]> {
        if let Some(idx) = self.flat_index(col, row) {
            let bucket = &self.flat[idx];
            (!bucket.is_empty()).then_some(bucket.as_slice())
        } else if self.extra.is_empty() {
            None
        } else {
            self.extra.get(&(col, row)).map(Vec::as_slice)
        }
    }

    fn insert(&mut self, word: &PlacedWord<'_>, idx: usize) {
        let (c0, c1, r0, r1) = cell_range(word);
        for col in c0..=c1 {
            for row in r0..=r1 {
                if let Some(cell) = self.flat_index(col, row) {
                    self.flat[cell].push(idx);
                } else {
                    self.extra.entry((col, row)).or_default().push(idx);
                }
            }
        }
    }
}

/// Reusable scratch buffers allocated once per word cloud render.
struct PlacementScratch {
    seen_stamp: Vec<u32>,
    stamp: u32,
    spiral_pts: Vec<(f32, f32)>,
    narrow_buf: String,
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

fn measure_word_box(
    font_family: &str,
    font_size: f32,
    text: &str,
    bold: bool,
    narrow_buf: &mut String,
) -> (f32, f32) {
    let measured = measure_text_width_family(font_family, font_size, text).unwrap_or_default();
    let wide_count = if text.is_ascii() {
        0
    } else {
        text.chars().filter(|&c| is_wide_char(c)).count()
    };
    let base_w = if wide_count > 0 {
        narrow_buf.clear();
        for c in text.chars() {
            if !is_wide_char(c) {
                narrow_buf.push(c);
            }
        }
        let narrow_w = if narrow_buf.is_empty() {
            0.0
        } else {
            measure_text_width_family(font_family, font_size, narrow_buf)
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
    weight: Option<&'a str>,
    angle: f32,
    theta0: f32,
    half_gap: f32,
    bounds: (f32, f32),
    initial_box: Option<(f32, f32)>,
    placed: &[PlacedWord<'_>],
    grid: &SpatialGrid,
    scratch: &mut PlacementScratch,
    work_exhausted: &mut bool,
) -> Option<PlacedWord<'a>> {
    scratch.spiral_pts.clear();
    if let Some(word) = spiral_search(
        font_family,
        item,
        rank,
        fs,
        is_bold,
        weight,
        angle,
        theta0,
        half_gap,
        bounds,
        initial_box,
        placed,
        grid,
        scratch,
        true,
        work_exhausted,
    ) {
        return Some(word);
    }
    if *work_exhausted {
        return None;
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
            weight,
            angle,
            theta0,
            half_gap,
            bounds,
            None,
            placed,
            grid,
            scratch,
            false,
            work_exhausted,
        ) {
            return Some(word);
        }
        if *work_exhausted {
            return None;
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
    weight: Option<&'a str>,
    angle: f32,
    theta0: f32,
    half_gap: f32,
    (cw, ch): (f32, f32),
    premeasured_box: Option<(f32, f32)>,
    placed: &[PlacedWord<'_>],
    grid: &SpatialGrid,
    scratch: &mut PlacementScratch,
    populate_spiral: bool,
    work_exhausted: &mut bool,
) -> Option<PlacedWord<'a>> {
    let (w, h) = premeasured_box.unwrap_or_else(|| {
        measure_word_box(
            font_family,
            fs,
            &item.name,
            is_bold,
            &mut scratch.narrow_buf,
        )
    });
    let raw_hw = w * 0.5;
    let raw_hh = h * 0.5;
    let hw = raw_hw + half_gap;
    let hh = raw_hh + half_gap;
    let rad = angle.to_radians();
    let (uy, ux) = rad.sin_cos();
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
        axis_aligned: ux == 1.0 && uy == 0.0,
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
    let min_x = EDGE_PADDING + raw_aabb_hw;
    let max_x = cw - EDGE_PADDING - raw_aabb_hw;
    let min_y = EDGE_PADDING + raw_aabb_hh;
    let max_y = ch - EDGE_PADDING - raw_aabb_hh;

    if rank == 0 {
        candidate.cx = center_x;
        candidate.cy = center_y;
        if candidate.cx >= min_x
            && candidate.cx <= max_x
            && candidate.cy >= min_y
            && candidate.cy <= max_y
            && !collides(
                &candidate,
                placed,
                grid,
                &mut scratch.seen_stamp,
                &mut scratch.stamp,
                work_exhausted,
            )
        {
            return Some(candidate);
        }
        if *work_exhausted {
            return None;
        }
    }

    if populate_spiral {
        let mut theta = theta0;
        for _ in 0..1800 {
            let r = B * (theta - theta0);
            if r > max_r {
                break;
            }
            let (sin_t, cos_t) = theta.sin_cos();
            let cx = center_x + aspect * r * cos_t;
            let cy = center_y + r * sin_t;
            scratch.spiral_pts.push((cx, cy));
            if cx >= min_x && cx <= max_x && cy >= min_y && cy <= max_y {
                candidate.cx = cx;
                candidate.cy = cy;
                if !collides(
                    &candidate,
                    placed,
                    grid,
                    &mut scratch.seen_stamp,
                    &mut scratch.stamp,
                    work_exhausted,
                ) {
                    return Some(candidate);
                }
                if *work_exhausted {
                    return None;
                }
            }
            let d_theta = (DS / r.max(3.5)).clamp(0.05, 0.55);
            theta += d_theta;
        }
    } else {
        for &(cx, cy) in scratch.spiral_pts.iter() {
            if cx >= min_x && cx <= max_x && cy >= min_y && cy <= max_y {
                candidate.cx = cx;
                candidate.cy = cy;
                if !collides(
                    &candidate,
                    placed,
                    grid,
                    &mut scratch.seen_stamp,
                    &mut scratch.stamp,
                    work_exhausted,
                ) {
                    return Some(candidate);
                }
                if *work_exhausted {
                    return None;
                }
            }
        }
    }
    None
}

#[inline]
fn cell_range(word: &PlacedWord<'_>) -> (i32, i32, i32, i32) {
    let c0 = ((word.cx - word.aabb_hw) / CELL_SIZE).floor() as i32;
    let c1 = ((word.cx + word.aabb_hw) / CELL_SIZE).floor() as i32;
    let r0 = ((word.cy - word.aabb_hh) / CELL_SIZE).floor() as i32;
    let r1 = ((word.cy + word.aabb_hh) / CELL_SIZE).floor() as i32;
    (c0, c1, r0, r1)
}

fn collides(
    cand: &PlacedWord<'_>,
    placed: &[PlacedWord<'_>],
    grid: &SpatialGrid,
    seen_stamp: &mut [u32],
    stamp: &mut u32,
    work_exhausted: &mut bool,
) -> bool {
    let (c0, c1, r0, r1) = cell_range(cand);
    let multi_cell = c0 != c1 || r0 != r1;
    let cur_stamp = if multi_cell {
        if *stamp == u32::MAX {
            seen_stamp.fill(0);
            *stamp = 0;
        }
        *stamp += 1;
        *stamp
    } else {
        0
    };
    if !super::limits::charge_work(1) {
        *work_exhausted = true;
        return true;
    }
    for col in c0..=c1 {
        for row in r0..=r1 {
            let Some(bucket) = grid.get_bucket(col, row) else {
                continue;
            };
            if !super::limits::charge_work(bucket.len() as u64) {
                *work_exhausted = true;
                return true;
            }
            for &idx in bucket {
                if multi_cell {
                    if seen_stamp[idx] == cur_stamp {
                        continue;
                    }
                    seen_stamp[idx] = cur_stamp;
                }
                let other = &placed[idx];
                if (cand.cx - other.cx).abs() < cand.aabb_hw + other.aabb_hw
                    && (cand.cy - other.cy).abs() < cand.aabb_hh + other.aabb_hh
                    && ((cand.axis_aligned && other.axis_aligned) || obb_overlaps(cand, other))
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
