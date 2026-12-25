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

use std::collections::BTreeMap;

use super::Canvas;
use super::base::ChartBase;
use super::canvas;
use super::color::*;
use super::common::*;
use super::component::*;
use super::font::text_ellipsis;
use super::params::*;
use super::theme::{get_default_theme_name, get_theme};
use super::util::*;
use crate::charts::measure_text_width_family;

// ── Hierarchical data ─────────────────────────────────────────────────────────

/// A node in the sunburst hierarchy. A node is a leaf when `children` is empty,
/// in which case `value` is used directly; otherwise its value is the sum of
/// its children's values.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SunburstData {
    /// Name of the node, shown as its label: along the arc of the node
    /// where that is long enough for it, along the radius where the arc is
    /// too short and the ring thick enough, and not at all where it fits
    /// neither way.
    pub name: String,
    /// Value of the node when it is a leaf.
    pub value: f32,
    /// Child nodes.
    pub children: Vec<SunburstData>,
    /// Optional explicit color; when `None` the color is derived from the
    /// top-level palette and lightened with depth.
    pub color: Option<Color>,
}

impl SunburstData {
    /// Total value of the node: its own value when a leaf, otherwise the sum
    /// of all descendant leaf values.
    pub(crate) fn total(&self) -> f32 {
        if self.children.is_empty() {
            self.value.max(0.0)
        } else {
            self.children.iter().map(|c| c.total()).sum()
        }
    }
}

fn max_depth(nodes: &[SunburstData]) -> usize {
    nodes
        .iter()
        .map(|n| {
            if n.children.is_empty() {
                1
            } else {
                1 + max_depth(&n.children)
            }
        })
        .max()
        .unwrap_or(0)
}

/// Mixes a color toward white by `factor` (0.0 = unchanged, 1.0 = white),
/// used to fade deeper rings while keeping the parent hue.
pub(crate) fn lighten(c: Color, factor: f32) -> Color {
    let f = factor.clamp(0.0, 0.85);
    let mix = |v: u8| (v as f32 + (255.0 - v as f32) * f) as u8;
    Color {
        r: mix(c.r),
        g: mix(c.g),
        b: mix(c.b),
        a: c.a,
    }
}

pub(crate) fn validate_tree_limits(roots: &[SunburstData]) -> canvas::Result<()> {
    let Some(limits) = super::limits::active_limits() else {
        return Ok(());
    };
    let mut stack: Vec<(&SunburstData, usize)> = roots.iter().rev().map(|n| (n, 0)).collect();
    let mut count = 0usize;
    while let Some((node, depth)) = stack.pop() {
        super::limits::check_nesting(depth)?;
        count = count.saturating_add(1);
        if count > limits.max_nodes {
            return super::limits::charge_nodes(count);
        }
        for child in node.children.iter().rev() {
            stack.push((child, depth + 1));
        }
    }
    super::limits::charge_nodes(count)
}

pub(crate) fn parse_node_with_depth(
    value: &serde_json::Value,
    depth: usize,
) -> canvas::Result<Option<SunburstData>> {
    super::limits::check_nesting(depth)?;
    let name = get_string_from_value(value, "name").unwrap_or_default();
    let val = get_f32_from_value(value, "value").unwrap_or_default();
    let color = get_color_from_value(value, "color");
    let mut children = vec![];
    if let Some(arr) = value.get("children").and_then(|v| v.as_array()) {
        for item in arr.iter() {
            if let Some(node) = parse_node_with_depth(item, depth + 1)? {
                children.push(node);
            }
        }
    }
    if name.is_empty() && children.is_empty() && val == 0.0 {
        return Ok(None);
    }
    Ok(Some(SunburstData {
        name,
        value: val,
        children,
        color,
    }))
}

pub(crate) fn parse_node(value: &serde_json::Value) -> canvas::Result<Option<SunburstData>> {
    parse_node_with_depth(value, 0)
}

/// Geometry and totals shared by every ring while drawing the hierarchy.
/// Parsed hierarchy node shared by [`SunburstChart`] across polar sunburst and
/// rectangular icicle / flame-graph layouts.
struct HierarchyNode {
    name: String,
    total: f32,
    color: Option<Color>,
    color_hash: Option<usize>,
    children: Vec<HierarchyNode>,
}

impl HierarchyNode {
    fn from_sunburst_data(nodes: &[SunburstData]) -> Vec<Self> {
        nodes
            .iter()
            .map(|n| HierarchyNode {
                name: n.name.clone(),
                total: n.total(),
                color: n.color,
                color_hash: None,
                children: Self::from_sunburst_data(&n.children),
            })
            .collect()
    }
}

fn hierarchy_max_depth(nodes: &[HierarchyNode]) -> usize {
    nodes
        .iter()
        .map(|n| 1 + hierarchy_max_depth(&n.children))
        .max()
        .unwrap_or(0)
}

#[derive(Default)]
struct FoldedTrieNode {
    children: BTreeMap<String, FoldedTrieNode>,
    self_value: f64,
}

pub(crate) struct FoldedStackStats {
    pub line_count: usize,
    pub node_count: usize,
    pub max_depth: usize,
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    const OFFSET_BASIS: u64 = 0xcbf29ce484222325;
    const PRIME: u64 = 0x100000001b3;
    let mut hash = OFFSET_BASIS;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(PRIME);
    }
    hash
}

enum FoldedParseError {
    Syntax { line: usize, message: String },
    Limit(canvas::Error),
}

fn build_hierarchy_from_trie(map: BTreeMap<String, FoldedTrieNode>) -> Vec<HierarchyNode> {
    let mut out = Vec::with_capacity(map.len());
    for (name, node) in map {
        let children = build_hierarchy_from_trie(node.children);
        let child_sum: f64 = children.iter().map(|c| f64::from(c.total)).sum();
        let total = (node.self_value + child_sum).max(0.0) as f32;
        let color_hash = Some(fnv1a64(name.as_bytes()) as usize);
        out.push(HierarchyNode {
            name,
            total,
            color: None,
            color_hash,
            children,
        });
    }
    out
}

fn parse_folded_stacks_inner(
    input: &str,
    enforce_limits: bool,
) -> Result<(Vec<HierarchyNode>, FoldedStackStats), FoldedParseError> {
    let limits = enforce_limits.then(super::limits::active_limits).flatten();
    let mut roots: BTreeMap<String, FoldedTrieNode> = BTreeMap::new();
    let mut line_count = 0usize;
    let mut node_count = 0usize;
    let mut max_depth = 0usize;

    for (idx, raw_line) in input.split('\n').enumerate() {
        let line_no = idx + 1;
        let trimmed = raw_line.trim_end_matches('\r').trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        line_count = line_count.saturating_add(1);
        if let Some(ref lim) = limits
            && super::limits::current_usage().0.saturating_add(line_count) > lim.max_nodes
            && let Err(e) = super::limits::charge_nodes(line_count)
        {
            return Err(FoldedParseError::Limit(e));
        }

        let Some((stack_part, count_str)) = trimmed.rsplit_once(char::is_whitespace) else {
            return Err(FoldedParseError::Syntax {
                line: line_no,
                message: "expected `<frame1;frame2> <positive_count>`".to_string(),
            });
        };
        let count: f64 = count_str.parse().map_err(|_| FoldedParseError::Syntax {
            line: line_no,
            message: format!("invalid folded stack count `{count_str}`"),
        })?;
        if !count.is_finite() || count <= 0.0 {
            return Err(FoldedParseError::Syntax {
                line: line_no,
                message: format!(
                    "folded stack count must be a positive finite number, got `{count_str}`"
                ),
            });
        }
        let frames: Vec<&str> = stack_part
            .trim()
            .split(';')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if frames.is_empty() {
            return Err(FoldedParseError::Syntax {
                line: line_no,
                message: "folded stack frame path cannot be empty".to_string(),
            });
        }
        let depth = frames.len().saturating_sub(1);
        max_depth = max_depth.max(depth);
        if enforce_limits && let Err(e) = super::limits::check_nesting(depth) {
            return Err(FoldedParseError::Limit(e));
        }

        let mut map = &mut roots;
        for (fi, frame) in frames.iter().enumerate() {
            if !map.contains_key(*frame) {
                node_count = node_count.saturating_add(1);
                if let Some(ref lim) = limits
                    && super::limits::current_usage().0.saturating_add(node_count) > lim.max_nodes
                    && let Err(e) = super::limits::charge_nodes(node_count)
                {
                    return Err(FoldedParseError::Limit(e));
                }
                map.insert((*frame).to_string(), FoldedTrieNode::default());
            }
            let entry = map.get_mut(*frame).expect("inserted frame must exist");
            if fi + 1 == frames.len() {
                entry.self_value += count;
            }
            map = &mut entry.children;
        }
    }

    let stats = FoldedStackStats {
        line_count,
        node_count,
        max_depth,
    };
    Ok((build_hierarchy_from_trie(roots), stats))
}

/// Parses and validates folded stack syntax (enforcing active `RenderLimits`
/// bounds without charging node budget yet).
fn parse_folded_stacks(input: &str) -> canvas::Result<(Vec<HierarchyNode>, FoldedStackStats)> {
    parse_folded_stacks_inner(input, true).map_err(|err| match err {
        FoldedParseError::Limit(e) => e,
        FoldedParseError::Syntax { line, message } => canvas::Error::Params {
            message: format!("invalid folded stack on line {line}: {message}"),
        },
    })
}

/// Validates folded stack syntax for JSON schema diagnostics (ignoring limits).
pub(crate) fn validate_folded_syntax(
    input: &str,
) -> Result<FoldedStackStats, (Option<usize>, String)> {
    parse_folded_stacks_inner(input, false)
        .map(|(_, stats)| stats)
        .map_err(|err| match err {
            FoldedParseError::Syntax { line, message } => (Some(line), message),
            FoldedParseError::Limit(e) => (None, e.to_string()),
        })
}

/// Collects structural `(line_count, unique_node_count, max_depth)` for `RenderLimits`
/// validation in `schema.rs`, skipping malformed lines cleanly so syntax
/// diagnostics remain separate from limit errors.
pub(crate) fn folded_structural_stats(input: &str) -> FoldedStackStats {
    let mut roots: BTreeMap<String, FoldedTrieNode> = BTreeMap::new();
    let mut line_count = 0usize;
    let mut node_count = 0usize;
    let mut max_depth = 0usize;

    for raw_line in input.split('\n') {
        let trimmed = raw_line.trim_end_matches('\r').trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        line_count = line_count.saturating_add(1);
        let Some((stack_part, count_str)) = trimmed.rsplit_once(char::is_whitespace) else {
            continue;
        };
        if !count_str
            .parse::<f64>()
            .is_ok_and(|c| c.is_finite() && c > 0.0)
        {
            continue;
        }
        let frames: Vec<&str> = stack_part
            .trim()
            .split(';')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if frames.is_empty() {
            continue;
        }
        max_depth = max_depth.max(frames.len().saturating_sub(1));
        let mut map = &mut roots;
        for frame in frames {
            if !map.contains_key(frame) {
                node_count = node_count.saturating_add(1);
                map.insert(frame.to_string(), FoldedTrieNode::default());
            }
            map = &mut map.get_mut(frame).expect("inserted").children;
        }
    }

    FoldedStackStats {
        line_count,
        node_count,
        max_depth,
    }
}

struct RingLayout<'a> {
    cx: f32,
    cy: f32,
    grand_total: f32,
    /// Pixel thickness of each ring level, indexed by depth.
    thicknesses: &'a [f32],
}

// ── SunburstChart ──────────────────────────────────────────────────────────────

/// A sunburst chart of hierarchical data as concentric rings.
#[derive(Clone, Debug, PartialEq)]
pub struct SunburstChart {
    /// The shared chart options (size, series, title/legend, axes); exposed
    /// directly on the chart through `Deref`, e.g. `chart.title.text`.
    pub base: ChartBase,
    y_axis_configs: Vec<YAxisConfig>,

    // sunburst-specific
    /// Hierarchy roots. Multiple roots form a forest sharing the full circle.
    pub series_data: Vec<SunburstData>,
    /// Outer radius in pixels. `0.0` (default) auto-fits the content area.
    pub radius: f32,
    /// Inner radius (center hole) in pixels. Default: 0.0.
    pub inner_radius: f32,
    /// Starting angle in degrees, clockwise from the top. Default: 0.0.
    pub start_angle: f32,
    /// Relative thickness weight of each ring level; unspecified levels
    /// default to `1.0`. E.g. `[2.0]` makes the innermost ring twice as thick
    /// as the others. Empty (default) splits all rings equally.
    pub level_thickness: Vec<f32>,
    /// Chart layout geometry: polar [`SunburstLayout::Sunburst`] (default) or
    /// rectangular [`SunburstLayout::Icicle`].
    pub layout: SunburstLayout,
    /// Vertical growth direction when `layout` is [`SunburstLayout::Icicle`]:
    /// [`IcicleOrient::TopDown`] (default) or [`IcicleOrient::BottomUp`] (flame graph).
    pub icicle_orient: IcicleOrient,
    /// Optional `perf` / `inferno` folded stacks input (`a;b;c 123` per line).
    /// Mutually exclusive with `series_data`.
    pub folded: Option<String>,
    /// Minimum rectangle width in pixels to render a frame in
    /// [`SunburstLayout::Icicle`] mode (default: `0.5`).
    pub min_frame_width: f32,
}

impl Default for SunburstChart {
    fn default() -> Self {
        Self {
            base: ChartBase::default(),
            y_axis_configs: Vec::new(),
            series_data: Vec::new(),
            radius: 0.0,
            inner_radius: 0.0,
            start_angle: 0.0,
            level_thickness: Vec::new(),
            layout: SunburstLayout::Sunburst,
            icicle_orient: IcicleOrient::TopDown,
            folded: None,
            min_frame_width: 0.5,
        }
    }
}

impl std::ops::Deref for SunburstChart {
    type Target = ChartBase;
    fn deref(&self) -> &ChartBase {
        &self.base
    }
}
impl std::ops::DerefMut for SunburstChart {
    fn deref_mut(&mut self) -> &mut ChartBase {
        &mut self.base
    }
}

impl SunburstChart {
    /// Creates a sunburst chart with the given theme.
    pub fn new_with_theme(series_data: Vec<SunburstData>, theme: &str) -> SunburstChart {
        let mut c = SunburstChart {
            series_data,
            ..Default::default()
        };
        c.base.fill_theme(get_theme(theme), &mut c.y_axis_configs);
        c
    }

    /// Creates a sunburst chart with the default theme.
    pub fn new(series_data: Vec<SunburstData>) -> SunburstChart {
        SunburstChart::new_with_theme(series_data, &get_default_theme_name())
    }

    /// Creates a sunburst chart from JSON options.
    pub fn from_json(json: &str) -> canvas::Result<SunburstChart> {
        let value: serde_json::Value = serde_json::from_str(json)?;
        Self::from_value_checked(&value, false)
    }
    #[allow(dead_code)]
    pub(crate) fn from_value(value: &serde_json::Value) -> canvas::Result<SunburstChart> {
        Self::from_value_checked(value, false)
    }
    pub(crate) fn from_value_checked(
        value: &serde_json::Value,
        prevalidated: bool,
    ) -> canvas::Result<SunburstChart> {
        let mut c = SunburstChart::default();
        c.base.fill_option_value(
            value,
            &mut c.y_axis_configs,
            super::schema::SUNBURST_FIELDS,
            prevalidated,
        )?;
        let has_folded = value.get("folded").is_some_and(|v| !v.is_null());
        let has_series_data = value.get("series_data").is_some_and(|v| !v.is_null());
        if has_folded && has_series_data {
            return Err(canvas::Error::Params {
                message: "sunburst chart cannot specify both `series_data` and `folded`"
                    .to_string(),
            });
        }
        if let Some(arr) = value.get("series_data").and_then(|v| v.as_array()) {
            let mut series_data = Vec::with_capacity(arr.len());
            for item in arr {
                if let Some(node) = parse_node(item)? {
                    series_data.push(node);
                }
            }
            c.series_data = series_data;
        }
        if let Some(folded) = get_string_from_value(value, "folded") {
            let _ = parse_folded_stacks(&folded)?;
            c.folded = Some(folded);
        }
        if let Some(v) = get_f32_from_value(value, "radius") {
            c.radius = v;
        }
        if let Some(v) = get_f32_from_value(value, "inner_radius") {
            c.inner_radius = v;
        }
        if let Some(v) = get_f32_from_value(value, "start_angle") {
            c.start_angle = v;
        }
        if let Some(v) = get_f32_slice_from_value(value, "level_thickness") {
            c.level_thickness = v;
        }
        if let Some(layout) = get_string_from_value(value, "layout") {
            if layout.eq_ignore_ascii_case("icicle") {
                c.layout = SunburstLayout::Icicle;
            } else if layout.eq_ignore_ascii_case("sunburst") {
                c.layout = SunburstLayout::Sunburst;
            }
        }
        if let Some(orient) = get_string_from_value(value, "icicle_orient") {
            if orient.eq_ignore_ascii_case("bottom_up") {
                c.icicle_orient = IcicleOrient::BottomUp;
            } else if orient.eq_ignore_ascii_case("top_down") {
                c.icicle_orient = IcicleOrient::TopDown;
            }
        }
        if let Some(min_w) = get_f32_from_value(value, "min_frame_width") {
            if !min_w.is_finite() || min_w < 0.0 {
                return Err(canvas::Error::Params {
                    message: format!("min_frame_width must be >= 0.0, got {min_w}"),
                });
            }
            c.min_frame_width = min_w;
        }
        Ok(c)
    }

    fn node_color(
        &self,
        node: &HierarchyNode,
        depth: usize,
        sibling_idx: usize,
        base: Color,
    ) -> Color {
        if let Some(c) = node.color {
            return c;
        }
        if let Some(hash_idx) = node.color_hash {
            return get_color(&self.series.colors, hash_idx);
        }
        if depth == 0 {
            get_color(&self.series.colors, sibling_idx)
        } else {
            lighten(base, depth as f32 * 0.16)
        }
    }

    fn format_node_label(&self, node: &HierarchyNode, grand_total: f32) -> String {
        if self.series.label.formatter.is_empty() {
            node.name.clone()
        } else {
            LabelOption {
                series_name: node.name.clone(),
                category_name: node.name.clone(),
                value: node.total,
                percentage: if grand_total > 0.0 {
                    node.total / grand_total
                } else {
                    0.0
                },
                formatter: self.series.label.formatter.clone(),
            }
            .format()
        }
    }

    fn format_node_tooltip(&self, node: &HierarchyNode, grand_total: f32) -> Option<String> {
        self.tooltip.show.then(|| {
            let percentage = if grand_total > 0.0 {
                node.total / grand_total
            } else {
                0.0
            };
            LabelOption {
                series_name: node.name.clone(),
                category_name: node.name.clone(),
                value: node.total,
                percentage,
                formatter: "{a}: {c} ({d})".to_string(),
            }
            .format()
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_hierarchy_polar(
        &self,
        c: &mut Canvas,
        nodes: &[HierarchyNode],
        start_angle: f32,
        total: f32,
        span: f32,
        depth: usize,
        inner_r: f32,
        base_color: Color,
        l: &RingLayout,
    ) {
        if total <= 0.0 {
            return;
        }
        let Some(thickness) = l.thicknesses.get(depth).copied() else {
            return;
        };
        let show_css_tip = self.tooltip.show && !self.tooltip.title_only;
        let mut angle = start_angle;
        for (i, node) in nodes.iter().enumerate() {
            let node_total = node.total;
            if node_total <= 0.0 {
                continue;
            }
            let delta = node_total / total * span;
            let color = self.node_color(node, depth, i, base_color);
            let outer_r = inner_r + thickness;

            if delta >= 1.0 {
                let (anim_class, anim_style) = if let Some(ref a) = self.animation {
                    (
                        Some("sunburst-anim".to_string()),
                        Some(a.delay_style(depth)),
                    )
                } else {
                    (None, None)
                };
                let percentage = node_total / l.grand_total;
                let tooltip_text = self.format_node_tooltip(node, l.grand_total);
                let mut class = anim_class;
                if show_css_tip && tooltip_text.is_some() {
                    class = Some(match class {
                        Some(c) => format!("{c} ct-trigger"),
                        None => "ct-trigger".to_string(),
                    });
                }
                c.pie(Pie {
                    fill: color.into(),
                    stroke_color: Some(self.background_color),
                    cx: l.cx,
                    cy: l.cy,
                    r: outer_r,
                    ir: inner_r,
                    start_angle: angle,
                    delta,
                    border_radius: 0.0,
                    class,
                    style: anim_style,
                    title: tooltip_text.clone(),
                    dataset: vec![
                        ("name".to_string(), node.name.clone()),
                        ("value".to_string(), format_float(node_total)),
                        ("percentage".to_string(), format_float(percentage * 100.0)),
                        ("depth".to_string(), depth.to_string()),
                    ],
                });
                if show_css_tip && let Some(text) = tooltip_text {
                    let p =
                        get_pie_point(l.cx, l.cy, (inner_r + outer_r) / 2.0, angle + delta / 2.0);
                    c.text(Text {
                        text,
                        class: Some("ct-tip".to_string()),
                        font_weight: self.tooltip.font.weight.clone(),
                        font_family: Some(self.font_family.clone()),
                        font_color: Some(self.tooltip_font_color(self.series.label.font.color)),
                        font_size: Some(self.tooltip_font_size(self.series.label.font.size)),
                        x: Some(p.x),
                        y: Some(p.y),
                        text_anchor: Some("middle".to_string()),
                        dominant_baseline: Some("central".to_string()),
                        ..Default::default()
                    });
                }
                let synthetic = SunburstData {
                    name: node.name.clone(),
                    value: node.total,
                    children: Vec::new(),
                    color: node.color,
                };
                self.draw_label(
                    c, &synthetic, angle, delta, inner_r, thickness, color, node_total, depth, l,
                );
            }

            if !node.children.is_empty() {
                let child_base = if depth == 0 { color } else { base_color };
                self.draw_hierarchy_polar(
                    c,
                    &node.children,
                    angle,
                    node_total,
                    delta,
                    depth + 1,
                    outer_r,
                    child_base,
                    l,
                );
            }
            angle += delta;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_icicle_nodes(
        &self,
        c: &mut Canvas,
        nodes: &[HierarchyNode],
        start_x: f32,
        span_w: f32,
        span_total: f32,
        grand_total: f32,
        depth: usize,
        base_color: Color,
        row_tops: &[f32],
        row_heights: &[f32],
        border_color: Color,
        min_frame_w: f32,
    ) {
        if span_total <= 0.0 || span_w <= 0.0 {
            return;
        }
        let (Some(&ry), Some(&rh)) = (row_tops.get(depth), row_heights.get(depth)) else {
            return;
        };
        if rh <= 0.0 {
            return;
        }

        let mut cur_x = start_x;
        let fade_class = self.animation.as_ref().map(|_| "sunburst-fade".to_string());
        let show_css_tip = self.tooltip.show && !self.tooltip.title_only;
        for (i, node) in nodes.iter().enumerate() {
            let node_total = node.total;
            if node_total <= 0.0 {
                continue;
            }
            let rw = (node_total / span_total * span_w).max(0.0);
            let color = self.node_color(node, depth, i, base_color);

            if rw >= min_frame_w {
                let tooltip_text = self.format_node_tooltip(node, grand_total);
                let mut class = fade_class.clone();
                if show_css_tip && tooltip_text.is_some() {
                    class = Some(match class {
                        Some(cls) => format!("{cls} ct-trigger"),
                        None => "ct-trigger".to_string(),
                    });
                }
                let anim_style = self.animation.as_ref().map(|a| a.delay_style(depth));
                let percentage = node_total / grand_total;
                c.rect(Rect {
                    color: Some(border_color),
                    fill: Some(color.into()),
                    left: cur_x,
                    top: ry,
                    width: rw,
                    height: rh,
                    rx: Some(1.5),
                    ry: Some(1.5),
                    class,
                    style: anim_style.clone(),
                    title: tooltip_text.clone(),
                    dataset: vec![
                        ("name".to_string(), node.name.clone()),
                        ("value".to_string(), format_float(node_total)),
                        ("percentage".to_string(), format_float(percentage * 100.0)),
                        ("depth".to_string(), depth.to_string()),
                    ],
                    ..Default::default()
                });
                if show_css_tip && let Some(text) = tooltip_text {
                    c.text_unmeasured(Text {
                        text,
                        class: Some("ct-tip".to_string()),
                        font_weight: self.tooltip.font.weight.clone(),
                        font_family: Some(self.font_family.clone()),
                        font_color: Some(self.tooltip_font_color(self.series.label.font.color)),
                        font_size: Some(self.tooltip_font_size(self.series.label.font.size)),
                        x: Some(cur_x + rw / 2.0),
                        y: Some(ry),
                        dy: Some(-4.0),
                        text_anchor: Some("middle".to_string()),
                        ..Default::default()
                    });
                }

                let raw_label = self.format_node_label(node, grand_total);
                let base_font = if self.series.label.font.size > 0.0 {
                    self.series.label.font.size
                } else {
                    12.0
                };
                let font_size = base_font.clamp(9.0, (rh - 4.0).max(9.0));
                if !raw_label.is_empty() && rw >= font_size + 8.0 && rh >= font_size + 2.0 {
                    let shown = text_ellipsis(&self.font_family, font_size, &raw_label, rw - 6.0);
                    let visible_chars = shown.chars().filter(|&ch| ch != '…').count();
                    if !shown.is_empty()
                        && shown != "…"
                        && (!shown.ends_with('…') || visible_chars >= 2)
                    {
                        let dark = Color::from((30, 30, 30));
                        let light = Color::from((255, 255, 255));
                        let text_color = if contrast_ratio(color.with_alpha(255), light)
                            >= contrast_ratio(color.with_alpha(255), dark)
                        {
                            Color {
                                r: 255,
                                g: 255,
                                b: 255,
                                a: 235,
                            }
                        } else {
                            dark
                        };
                        c.text(Text {
                            text: shown,
                            font_family: Some(self.font_family.clone()),
                            font_color: Some(text_color),
                            font_size: Some(font_size),
                            x: Some(cur_x + rw / 2.0),
                            y: Some(ry + rh / 2.0),
                            text_anchor: Some("middle".to_string()),
                            dominant_baseline: Some("central".to_string()),
                            class: fade_class.clone(),
                            style: anim_style,
                            ..Default::default()
                        });
                    }
                }

                if !node.children.is_empty() {
                    let child_base = if depth == 0 { color } else { base_color };
                    self.draw_icicle_nodes(
                        c,
                        &node.children,
                        cur_x,
                        rw,
                        node_total,
                        grand_total,
                        depth + 1,
                        child_base,
                        row_tops,
                        row_heights,
                        border_color,
                        min_frame_w,
                    );
                }
            }
            cur_x += rw;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_nodes(
        &self,
        c: &mut Canvas,
        nodes: &[SunburstData],
        start_angle: f32,
        total: f32,
        // Angular extent (degrees) available to this set of siblings. The top
        // level spans the full 360; children only span their parent's slice.
        span: f32,
        depth: usize,
        inner_r: f32,
        base_color: Color,
        l: &RingLayout,
    ) {
        if total <= 0.0 {
            return;
        }
        let Some(thickness) = l.thicknesses.get(depth).copied() else {
            return;
        };
        let show_css_tip = self.tooltip.show && !self.tooltip.title_only;
        let mut angle = start_angle;
        for (i, node) in nodes.iter().enumerate() {
            let node_total = node.total();
            if node_total <= 0.0 {
                continue;
            }
            let delta = node_total / total * span;
            let color = node.color.unwrap_or_else(|| {
                if depth == 0 {
                    get_color(&self.series.colors, i)
                } else {
                    lighten(base_color, depth as f32 * 0.16)
                }
            });
            let outer_r = inner_r + thickness;

            // Tiny slices would render as degenerate arcs; skip drawing but
            // still consume their angle so the layout stays consistent.
            if delta >= 1.0 {
                let (anim_class, anim_style) = if let Some(ref a) = self.animation {
                    (
                        Some("sunburst-anim".to_string()),
                        Some(a.delay_style(depth)),
                    )
                } else {
                    (None, None)
                };
                let percentage = node_total / l.grand_total;
                let tooltip_text = self.tooltip.show.then(|| {
                    LabelOption {
                        series_name: node.name.clone(),
                        category_name: node.name.clone(),
                        value: node_total,
                        percentage,
                        formatter: "{a}: {c} ({d})".to_string(),
                    }
                    .format()
                });
                let mut class = anim_class;
                if show_css_tip && tooltip_text.is_some() {
                    class = Some(match class {
                        Some(c) => format!("{c} ct-trigger"),
                        None => "ct-trigger".to_string(),
                    });
                }
                c.pie(Pie {
                    fill: color.into(),
                    stroke_color: Some(self.background_color),
                    cx: l.cx,
                    cy: l.cy,
                    r: outer_r,
                    ir: inner_r,
                    start_angle: angle,
                    delta,
                    border_radius: 0.0,
                    class,
                    style: anim_style,
                    title: tooltip_text.clone(),
                    dataset: vec![
                        ("name".to_string(), node.name.clone()),
                        ("value".to_string(), format_float(node_total)),
                        ("percentage".to_string(), format_float(percentage * 100.0)),
                        ("depth".to_string(), depth.to_string()),
                    ],
                });
                // Hidden hover label right after the arc (adjacent-sibling
                // reveal), at the middle of the ring segment.
                if show_css_tip && let Some(text) = tooltip_text {
                    let p =
                        get_pie_point(l.cx, l.cy, (inner_r + outer_r) / 2.0, angle + delta / 2.0);
                    c.text(Text {
                        text,
                        class: Some("ct-tip".to_string()),
                        font_weight: self.tooltip.font.weight.clone(),
                        font_family: Some(self.font_family.clone()),
                        font_color: Some(self.tooltip_font_color(self.series.label.font.color)),
                        font_size: Some(self.tooltip_font_size(self.series.label.font.size)),
                        x: Some(p.x),
                        y: Some(p.y),
                        text_anchor: Some("middle".to_string()),
                        dominant_baseline: Some("central".to_string()),
                        ..Default::default()
                    });
                }
                self.draw_label(
                    c, node, angle, delta, inner_r, thickness, color, node_total, depth, l,
                );
            }

            if !node.children.is_empty() {
                let child_base = if depth == 0 { color } else { base_color };
                self.draw_nodes(
                    c,
                    &node.children,
                    angle,
                    node_total,
                    delta,
                    depth + 1,
                    outer_r,
                    child_base,
                    l,
                );
            }
            angle += delta;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_label(
        &self,
        c: &mut Canvas,
        node: &SunburstData,
        start_angle: f32,
        delta: f32,
        inner_r: f32,
        thickness: f32,
        fill: Color,
        value: f32,
        depth: usize,
        l: &RingLayout,
    ) {
        // {a}/{b}: node name, {c}: value, {d}: percentage of the grand total.
        let text = if self.series.label.formatter.is_empty() {
            node.name.clone()
        } else {
            LabelOption {
                series_name: node.name.clone(),
                category_name: node.name.clone(),
                value,
                percentage: if l.grand_total > 0.0 {
                    value / l.grand_total
                } else {
                    0.0
                },
                formatter: self.series.label.formatter.clone(),
            }
            .format()
        };
        if text.is_empty() || thickness < 12.0 {
            return;
        }
        let font_size = self.series.label.font.size.max(10.0);
        let mid_angle = start_angle + delta / 2.0;
        let mid_r = inner_r + thickness / 2.0;
        let point = get_pie_point(l.cx, l.cy, mid_r, mid_angle);

        let name_w = measure_text_width_family(&self.font_family, font_size, &text)
            .map(|b| b.width())
            .unwrap_or(text.len() as f32 * font_size * 0.6);
        // Labels are drawn tangentially (along the arc) where the arc of the
        // slice is long enough to hold the text. A slice too narrow for that
        // has its label along the radius instead, where the ring is thick
        // enough for it and the slice, at the end of the text nearer to the
        // middle, as wide as a line of text is high. A label that fits
        // neither way is skipped: it stays inside its own slice instead of
        // overflowing onto its neighbours.
        let arc_len = delta.to_radians() * mid_r;
        let along_arc = name_w + 6.0 <= arc_len;
        let along_radius =
            name_w + 6.0 <= thickness && delta.to_radians() * (mid_r - name_w / 2.0) >= font_size;
        if !along_arc && !along_radius {
            return;
        }

        // Chart angle 0 points up and increases clockwise, which matches the
        // SVG `rotate` convention, so the tangent at `mid_angle` is
        // `rotate(mid_angle)` and the radius a quarter turn from it. Either
        // way the text is flipped on the half of the chart where it would be
        // upside-down: the bottom half along the arc, the left half along
        // the radius.
        let mut deg = mid_angle % 360.0;
        if deg < 0.0 {
            deg += 360.0;
        }
        if along_arc {
            if deg > 90.0 && deg < 270.0 {
                deg -= 180.0;
            }
        } else if deg < 180.0 {
            deg -= 90.0;
        } else {
            deg += 90.0;
        }
        // The transform is emitted verbatim, so bake in the canvas offset that
        // `Canvas::text` adds to x / y.
        let abs_x = point.x + c.margin.left;
        let abs_y = point.y + c.margin.top;
        let transform = format!(
            "rotate({} {} {})",
            format_float(deg),
            format_float(abs_x),
            format_float(abs_y)
        );

        let text_color = if fill.is_light() {
            Color {
                r: 30,
                g: 30,
                b: 30,
                a: 255,
            }
        } else {
            Color {
                r: 255,
                g: 255,
                b: 255,
                a: 230,
            }
        };
        c.text(Text {
            text,
            font_family: Some(self.font_family.clone()),
            font_color: Some(text_color),
            font_size: Some(font_size),
            x: Some(point.x),
            y: Some(point.y),
            transform: Some(transform),
            text_anchor: Some("middle".to_string()),
            dominant_baseline: Some("central".to_string()),
            class: self.animation.as_ref().map(|_| "sunburst-fade".to_string()),
            style: self.animation.as_ref().map(|a| a.delay_style(depth)),
            ..Default::default()
        });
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
            |c| c.canvas()?.svg(),
        )
    }
    /// Lays the chart out on a canvas, whose components [`svg`](Self::svg)
    /// serialises: a renderer other than SVG draws them from here.
    pub fn canvas(&self) -> canvas::Result<canvas::Canvas> {
        if self.folded.is_some() && !self.series_data.is_empty() {
            return Err(canvas::Error::Params {
                message: "sunburst chart cannot specify both `series_data` and `folded`"
                    .to_string(),
            });
        }

        let push_polar_css =
            |css: &mut String, origin_x: f32, origin_y: f32, anim: &AnimationConfig| {
                css.push_str(&format!(
                "@keyframes sunburst-grow{{from{{transform:scale(0)}}to{{transform:scale(1)}}}} \
                 @keyframes sunburst-fade{{from{{opacity:0}}to{{opacity:1}}}} \
                 .sunburst-anim{{transform-origin:{}px {}px;animation:sunburst-grow {}ms {} both}} \
                 .sunburst-fade{{animation:sunburst-fade {}ms {} both}} {}",
                format_float(origin_x),
                format_float(origin_y),
                anim.duration,
                anim.safe_easing(),
                anim.duration,
                anim.safe_easing(),
                REDUCED_MOTION_STYLE,
            ));
            };
        let show_css_tip = self.tooltip.show && !self.tooltip.title_only;

        if self.layout == SunburstLayout::Sunburst && self.folded.is_none() {
            validate_tree_limits(&self.series_data)?;
            let mut c = self.new_canvas();

            let axis_top = self.render_header(&mut c);

            let mut content = c.child(Box {
                top: axis_top,
                ..Default::default()
            });

            let cw = content.width();
            let ch = content.height();
            if cw <= 0.0 || ch <= 0.0 {
                return Ok(c);
            }
            if self.series_data.is_empty() {
                self.render_empty_text(content);
                return Ok(c);
            }

            let total: f32 = self.series_data.iter().map(|n| n.total()).sum();
            if total <= 0.0 {
                self.render_empty_text(content);
                return Ok(c);
            }

            let depth = max_depth(&self.series_data).max(1);
            let cx = cw / 2.0;
            let cy = ch / 2.0;
            let mut max_r = cw.min(ch) / 2.0 * 0.95;
            if self.radius > 0.0 {
                max_r = max_r.min(self.radius);
            }
            let inner = self.inner_radius.max(0.0);
            let available = max_r - inner;
            if available <= 0.0 {
                return Ok(c);
            }
            let mut weights: Vec<f32> = (0..depth)
                .map(|i| self.level_thickness.get(i).copied().unwrap_or(1.0).max(0.0))
                .collect();
            let weight_sum: f32 = weights.iter().sum();
            if weight_sum <= 0.0 {
                weights = vec![1.0; depth];
            }
            let weight_sum: f32 = weights.iter().sum();
            let thicknesses: Vec<f32> =
                weights.iter().map(|w| available * w / weight_sum).collect();

            self.draw_nodes(
                &mut content,
                &self.series_data,
                self.start_angle,
                total,
                360.0,
                0,
                inner,
                Color::black(),
                &RingLayout {
                    cx,
                    cy,
                    grand_total: total,
                    thicknesses: &thicknesses,
                },
            );

            let mut css = String::new();
            if let Some(ref anim) = self.animation {
                push_polar_css(
                    &mut css,
                    cx + content.margin.left,
                    cy + content.margin.top,
                    anim,
                );
            }
            if show_css_tip {
                if !css.is_empty() {
                    css.push(' ');
                }
                css.push_str(TOOLTIP_STYLE);
            }
            return if css.is_empty() {
                Ok(c)
            } else {
                Ok(c.with_style(&css))
            };
        }

        let nodes = if let Some(ref raw) = self.folded {
            let (folded_roots, stats) = parse_folded_stacks(raw)?;
            super::limits::charge_nodes(stats.line_count.max(stats.node_count))?;
            folded_roots
        } else {
            validate_tree_limits(&self.series_data)?;
            HierarchyNode::from_sunburst_data(&self.series_data)
        };

        let mut c = self.new_canvas();
        let axis_top = self.render_header(&mut c);
        let mut content = c.child(Box {
            top: axis_top,
            ..Default::default()
        });
        let cw = content.width();
        let ch = content.height();
        if cw <= 0.0 || ch <= 0.0 {
            return Ok(c);
        }
        let total: f32 = nodes.iter().map(|n| n.total).sum();
        if nodes.is_empty() || total <= 0.0 {
            self.render_empty_text(content);
            return Ok(c);
        }

        let depth = hierarchy_max_depth(&nodes).max(1);
        let mut weights: Vec<f32> = (0..depth)
            .map(|i| self.level_thickness.get(i).copied().unwrap_or(1.0).max(0.0))
            .collect();
        let weight_sum: f32 = weights.iter().sum();
        if weight_sum <= 0.0 {
            weights = vec![1.0; depth];
        }
        let weight_sum: f32 = weights.iter().sum();

        let mut css = String::new();
        match self.layout {
            SunburstLayout::Sunburst => {
                let cx = cw / 2.0;
                let cy = ch / 2.0;
                let mut max_r = cw.min(ch) / 2.0 * 0.95;
                if self.radius > 0.0 {
                    max_r = max_r.min(self.radius);
                }
                let inner = self.inner_radius.max(0.0);
                let available = max_r - inner;
                if available <= 0.0 {
                    return Ok(c);
                }
                let thicknesses: Vec<f32> =
                    weights.iter().map(|w| available * w / weight_sum).collect();
                self.draw_hierarchy_polar(
                    &mut content,
                    &nodes,
                    self.start_angle,
                    total,
                    360.0,
                    0,
                    inner,
                    Color::black(),
                    &RingLayout {
                        cx,
                        cy,
                        grand_total: total,
                        thicknesses: &thicknesses,
                    },
                );
                if let Some(ref anim) = self.animation {
                    push_polar_css(
                        &mut css,
                        cx + content.margin.left,
                        cy + content.margin.top,
                        anim,
                    );
                }
            }
            SunburstLayout::Icicle => {
                let row_heights: Vec<f32> = weights.iter().map(|w| ch * w / weight_sum).collect();
                let mut row_tops = Vec::with_capacity(depth);
                match self.icicle_orient {
                    IcicleOrient::TopDown => {
                        let mut cur_y = 0.0_f32;
                        for &h in &row_heights {
                            row_tops.push(cur_y);
                            cur_y += h;
                        }
                    }
                    IcicleOrient::BottomUp => {
                        let mut cur_bottom = ch;
                        for &h in &row_heights {
                            let top = cur_bottom - h;
                            row_tops.push(top);
                            cur_bottom = top;
                        }
                    }
                }
                let border_color = if self.background_color.is_transparent() {
                    if self.is_light {
                        Color::from((255, 255, 255))
                    } else {
                        Color::from((30, 30, 35))
                    }
                } else {
                    self.background_color
                };
                self.draw_icicle_nodes(
                    &mut content,
                    &nodes,
                    0.0,
                    cw,
                    total,
                    total,
                    0,
                    Color::black(),
                    &row_tops,
                    &row_heights,
                    border_color,
                    self.min_frame_width.max(0.0),
                );
                if let Some(ref anim) = self.animation {
                    css.push_str(&format!(
                        "@keyframes sunburst-fade{{from{{opacity:0}}to{{opacity:1}}}} \
                         .sunburst-fade{{animation:sunburst-fade {}ms {} both}} {}",
                        anim.duration,
                        anim.safe_easing(),
                        REDUCED_MOTION_STYLE,
                    ));
                }
            }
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

#[cfg(test)]
mod tests {
    use super::{SunburstChart, SunburstData};

    fn leaf(name: &str, value: f32) -> SunburstData {
        SunburstData {
            name: name.to_string(),
            value,
            ..Default::default()
        }
    }

    fn make_sunburst() -> SunburstChart {
        SunburstChart::new(vec![
            SunburstData {
                name: "Grandpa".to_string(),
                children: vec![
                    SunburstData {
                        name: "Uncle Leo".to_string(),
                        children: vec![leaf("Cousin Jack", 18.0), leaf("Cousin Mary", 12.0)],
                        ..Default::default()
                    },
                    SunburstData {
                        name: "Father".to_string(),
                        children: vec![leaf("Me", 40.0), leaf("Brother Peter", 20.0)],
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            SunburstData {
                name: "Nancy".to_string(),
                children: vec![SunburstData {
                    name: "Uncle Nike".to_string(),
                    children: vec![leaf("Cousin Betty", 10.0), leaf("Cousin Jenny", 30.0)],
                    ..Default::default()
                }],
                ..Default::default()
            },
        ])
    }

    #[test]
    fn sunburst_chart_basic() {
        assert_snapshot!("sunburst_chart/basic.svg", make_sunburst().svg().unwrap());
    }

    #[test]
    fn sunburst_chart_label_formatter() {
        let mut chart = make_sunburst();
        chart.series.label.formatter = "{b}: {c} ({d})".to_string();
        let svg = chart.svg().unwrap();
        // "Me" leaf: value 40 of grand total 130 -> 30.8%
        assert!(
            svg.contains("Me: 40 (30.8%)"),
            "missing formatted leaf label"
        );
        // "Father" branch: 40 + 20 = 60 -> 46.2%
        assert!(
            svg.contains("Father: 60 (46.2%)"),
            "missing formatted branch label"
        );
    }

    #[test]
    fn sunburst_chart_level_thickness() {
        let mut chart = make_sunburst();
        // Three levels with weights 2:1:1 over 160px (radius 180, inner 20):
        // ring outer radii become 100, 140 and 180.
        chart.radius = 180.0;
        chart.inner_radius = 20.0;
        chart.level_thickness = vec![2.0, 1.0, 1.0];
        let svg = chart.svg().unwrap();
        assert!(
            svg.contains("A100 100") || svg.contains("a100 100"),
            "inner ring should end at r=100"
        );
        assert!(
            svg.contains("A140 140") || svg.contains("a140 140"),
            "middle ring should end at r=140"
        );
        assert!(
            svg.contains("A180 180") || svg.contains("a180 180"),
            "outer ring should end at r=180"
        );
    }

    #[test]
    fn sunburst_chart_animation() {
        let mut chart = make_sunburst();
        chart.animation = Some(super::AnimationConfig {
            duration: 600,
            easing: "linear".to_string(),
            delay: 100,
        });
        let svg = chart.svg().unwrap();
        assert!(
            svg.contains("sunburst-grow"),
            "missing @keyframes sunburst-grow"
        );
        assert!(
            svg.contains(r#"class="sunburst-anim""#),
            "missing class attr on arc"
        );
        assert!(svg.contains("600ms linear"), "missing duration/easing");
        assert!(
            svg.contains("animation-delay:0ms"),
            "missing delay for depth 0"
        );
        assert!(
            svg.contains("animation-delay:100ms"),
            "missing delay for depth 1"
        );
        assert!(
            svg.contains("animation-delay:200ms"),
            "missing delay for depth 2"
        );
        assert!(
            svg.contains(r#"class="sunburst-fade""#),
            "missing fade class on labels"
        );
    }

    #[test]
    fn sunburst_chart_basic_json() {
        let chart = SunburstChart::from_json(
            r##"{
                "title_text": "Sunburst",
                "inner_radius": 20,
                "series_data": [
                    {
                        "name": "Grandpa",
                        "children": [
                            {"name": "Uncle Leo", "children": [
                                {"name": "Cousin Jack", "value": 18},
                                {"name": "Cousin Mary", "value": 12}
                            ]},
                            {"name": "Father", "children": [
                                {"name": "Me", "value": 40},
                                {"name": "Brother Peter", "value": 20}
                            ]}
                        ]
                    },
                    {
                        "name": "Nancy",
                        "children": [
                            {"name": "Uncle Nike", "children": [
                                {"name": "Cousin Betty", "value": 10},
                                {"name": "Cousin Jenny", "value": 30}
                            ]}
                        ]
                    }
                ]
            }"##,
        )
        .unwrap();
        assert_snapshot!("sunburst_chart/basic_json.svg", chart.svg().unwrap());
    }
}
