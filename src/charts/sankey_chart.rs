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
use std::collections::HashSet;

// ── Public data model ──────────────────────────────────────────────────────────

/// A node in the flow diagram, identified by `name`. Links reference nodes by
/// this name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SankeyNode {
    /// Name of the node, shown as its label.
    pub name: String,
    /// Optional explicit color; when `None` the color is taken from the theme
    /// palette by the node's position.
    pub color: Option<Color>,
}

impl From<&str> for SankeyNode {
    fn from(name: &str) -> Self {
        SankeyNode {
            name: name.to_string(),
            color: None,
        }
    }
}

/// A directed flow of `value` units from the `source` node to the `target`
/// node (both referenced by name).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SankeyLink {
    /// Name of the source node.
    pub source: String,
    /// Name of the target node.
    pub target: String,
    /// Flow volume from source to target.
    pub value: f32,
}

impl From<(&str, &str, f32)> for SankeyLink {
    fn from(v: (&str, &str, f32)) -> Self {
        SankeyLink {
            source: v.0.to_string(),
            target: v.1.to_string(),
            value: v.2,
        }
    }
}

// ── Internal layout structures ───────────────────────────────────────────────

struct LayoutNode {
    name: String,
    color: Color,
    /// Throughput of the node: `max(sum of incoming, sum of outgoing)`.
    value: f32,
    layer: usize,
    x: f32,
    y: f32,
    dy: f32,
    in_links: Vec<usize>,
    out_links: Vec<usize>,
}

struct LayoutLink {
    source: usize,
    target: usize,
    value: f32,
    width: f32,
    /// Vertical offset of the band within the source node.
    sy: f32,
    /// Vertical offset of the band within the target node.
    ty: f32,
}

/// Samples a cubic Bézier with horizontal tangents from `(x0, y0)` to
/// `(x1, y1)`; the control points share the midpoint x, producing the classic
/// S-shaped Sankey link edge.
fn sample_link_edge(x0: f32, y0: f32, x1: f32, y1: f32, segments: usize, out: &mut Vec<Point>) {
    let xm = (x0 + x1) / 2.0;
    for i in 0..=segments {
        let t = i as f32 / segments as f32;
        let mt = 1.0 - t;
        let b0 = mt * mt * mt;
        let b1 = 3.0 * mt * mt * t;
        let b2 = 3.0 * mt * t * t;
        let b3 = t * t * t;
        let x = b0 * x0 + b1 * xm + b2 * xm + b3 * x1;
        let y = b0 * y0 + b1 * y0 + b2 * y1 + b3 * y1;
        out.push((x, y).into());
    }
}

// ── SankeyChart ────────────────────────────────────────────────────────────────

/// A sankey diagram of directed flows between nodes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SankeyChart {
    /// The shared chart options (size, series, title/legend, axes); exposed
    /// directly on the chart through `Deref`, e.g. `chart.title.text`.
    pub base: ChartBase,
    y_axis_configs: Vec<YAxisConfig>,

    // sankey-specific
    /// Diagram nodes. May be left empty, in which case nodes are derived from
    /// the names referenced by `links`, in first-seen order.
    pub nodes: Vec<SankeyNode>,
    /// Directed flows between nodes.
    pub links: Vec<SankeyLink>,
    /// Width of each node rectangle in pixels. Default: 16.0.
    pub node_width: f32,
    /// Vertical gap between nodes in the same column, in pixels. Default: 8.0.
    pub node_gap: f32,
    /// Opacity of the flow ribbons in `0.0..=1.0`. Default: 0.45.
    pub link_opacity: f32,
    /// Horizontal node alignment: `"left"` (default — column = longest path
    /// from a source), `"right"` (column = longest path to a sink), or
    /// `"justify"` (sink nodes pushed to the last column).
    pub node_align: Option<String>,
    /// When `true`, each link is filled with a source→target color gradient
    /// instead of a translucent source color. Default: false.
    pub link_gradient: bool,
    /// Direction of the flows: `"horizontal"` (the default, from left to
    /// right) or `"vertical"` (from top to bottom).
    pub orient: Option<String>,
    /// When `true`, reorders nodes within each column by weighted neighbor
    /// barycenter before vertical relaxation to reduce link crossings.
    /// Default: false.
    pub sort_by_barycenter: bool,
}

impl std::ops::Deref for SankeyChart {
    type Target = ChartBase;
    fn deref(&self) -> &ChartBase {
        &self.base
    }
}
impl std::ops::DerefMut for SankeyChart {
    fn deref_mut(&mut self) -> &mut ChartBase {
        &mut self.base
    }
}

/// Number of iterations of the relaxation pass that reduces link crossings.
/// Fixed so the layout (and therefore the SVG) is deterministic.
const RELAX_ITERATIONS: usize = 32;
/// Number of straight segments used to approximate each Bézier link edge.
const LINK_SEGMENTS: usize = 24;

codec::define_object_spec! {
    static SANKEY_NODE_SPEC: ObjectSpec<SankeyNode> {
        doc_section: "nodes",
        fields: [
            "name" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(s) = scalars::parse_string(v) { t.name = s; } },
            "color" => ValueShape::Color, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.color = scalars::parse_color(v); },
        ]
    }
}

codec::define_object_spec! {
    static SANKEY_LINK_SPEC: ObjectSpec<SankeyLink> {
        doc_section: "links",
        fields: [
            "source" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(s) = scalars::parse_string(v) { t.source = s; } },
            "target" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(s) = scalars::parse_string(v) { t.target = s; } },
            "value" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.value = n; } },
        ]
    }
}

codec::define_object_spec! {
    pub(crate) static SPEC: ObjectSpec<SankeyChart> {
        doc_section: "",
        finish: |t, _, _| t.fill_default(),
        fields: [
            "nodes" => ValueShape::ArrayOf(&SANKEY_NODE_SPEC.meta), default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Sankey)
                => |t, v, ctx| {
                    if let Some(items) = codec::evaluate_array_of(&SANKEY_NODE_SPEC, SankeyNode::default, v, ctx) {
                        t.nodes = items.into_iter().filter(|n| !n.name.is_empty()).collect();
                    }
                },
            "links" => ValueShape::ArrayOf(&SANKEY_LINK_SPEC.meta), default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Sankey)
                => |t, v, ctx| {
                    if let Some(items) = codec::evaluate_array_of(&SANKEY_LINK_SPEC, SankeyLink::default, v, ctx) {
                        t.links = items
                            .into_iter()
                            .filter(|l| !l.source.is_empty() && !l.target.is_empty())
                            .collect();
                    }
                },
            "node_width" => ValueShape::Number, default = DefaultMeta::Int(16), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.node_width = n; } },
            "node_gap" => ValueShape::Number, default = DefaultMeta::Int(8), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.node_gap = n; } },
            "link_opacity" => ValueShape::Number, default = DefaultMeta::Float(0.45), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.link_opacity = n; } },
            "node_align" => ValueShape::Enum(&["left", "right", "justify"]), default = DefaultMeta::Str("left"), essential = EssentialMask::NONE
                => |t, v, _| { t.node_align = scalars::parse_enum_string(&["left", "right", "justify"], v); },
            "link_gradient" => ValueShape::Bool, default = DefaultMeta::Bool(false), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(b) = scalars::parse_bool(v) { t.link_gradient = b; } },
            "orient" => ValueShape::Enum(&["horizontal", "vertical"]), default = DefaultMeta::Str("horizontal"), essential = EssentialMask::bit(ChartId::Sankey)
                => |t, v, _| { t.orient = scalars::parse_enum_string(&["horizontal", "vertical"], v); },
        ]
    }
}

impl codec::CoreChartCodec for SankeyChart {
    const SPEC: &'static ObjectSpec<Self> = &SPEC;
    fn base_and_y_axis_mut(&mut self) -> (&mut ChartBase, &mut Vec<YAxisConfig>) {
        (&mut self.base, &mut self.y_axis_configs)
    }
}

impl SankeyChart {
    fn fill_default(&mut self) {
        if !self.node_width.is_finite() || self.node_width <= 0.0 {
            self.node_width = 16.0;
        }
        if !self.node_gap.is_finite() || self.node_gap <= 0.0 {
            self.node_gap = 8.0;
        }
        if !self.link_opacity.is_finite() || self.link_opacity <= 0.0 {
            self.link_opacity = 0.45;
        }
        self.link_opacity = self.link_opacity.min(1.0);
    }

    /// Creates a sankey chart with the default theme.
    pub fn new(nodes: Vec<SankeyNode>, links: Vec<SankeyLink>) -> SankeyChart {
        SankeyChart::new_with_theme(nodes, links, &get_default_theme_name())
    }

    #[cfg_attr(not(feature = "mermaid"), allow(dead_code))]
    pub(crate) fn new_with_resolved_theme(
        nodes: Vec<SankeyNode>,
        links: Vec<SankeyLink>,
        theme: std::sync::Arc<super::theme::Theme>,
    ) -> SankeyChart {
        let mut c = SankeyChart {
            nodes,
            links,
            ..Default::default()
        };
        c.base.fill_theme(theme, &mut c.y_axis_configs);
        c.fill_default();
        c
    }

    /// Creates a sankey chart with a custom theme.
    pub fn new_with_theme(
        nodes: Vec<SankeyNode>,
        links: Vec<SankeyLink>,
        theme: &str,
    ) -> SankeyChart {
        Self::new_with_resolved_theme(nodes, links, get_theme(theme))
    }

    /// Creates a sankey chart from a JSON string.
    pub fn from_json(json: &str) -> canvas::Result<SankeyChart> {
        let value: serde_json::Value = serde_json::from_str(json)?;
        Self::from_value_checked(&value, false)
    }
    #[allow(dead_code)]
    pub(crate) fn from_value(value: &serde_json::Value) -> canvas::Result<SankeyChart> {
        Self::from_value_checked(value, false)
    }
    pub(crate) fn from_value_checked(
        value: &serde_json::Value,
        _prevalidated: bool,
    ) -> canvas::Result<SankeyChart> {
        codec::decode_core(value, &[&codec::shared::ENVELOPE_META])
    }

    pub(crate) fn account_limits(&self, acc: &mut LimitAccountant<'_>) -> DiagResult<()> {
        let mut names: HashSet<&str> = HashSet::new();
        for node in &self.nodes {
            if !node.name.is_empty() {
                names.insert(node.name.as_str());
            }
        }
        let mut edges = 0usize;
        for link in &self.links {
            if !link.source.is_empty()
                && !link.target.is_empty()
                && link.source != link.target
                && link.value.is_finite()
                && link.value > 0.0
            {
                names.insert(link.source.as_str());
                names.insert(link.target.as_str());
                edges += 1;
            }
        }
        let node_field = if !self.nodes.is_empty() {
            "nodes"
        } else {
            "links"
        };
        acc.charge_nodes(node_field, names.len())?;
        acc.charge_edges("links", edges)?;
        Ok(())
    }

    /// Builds the laid-out nodes and links, or `None` when there is nothing to
    /// draw. `cw`/`ch` are the plotting area dimensions.
    fn layout(
        &self,
        cw: f32,
        ch: f32,
    ) -> canvas::Result<Option<(Vec<LayoutNode>, Vec<LayoutLink>)>> {
        // Collect node names, preserving explicit order then link order.
        let mut names: Vec<String> = vec![];
        let mut explicit_color: Vec<Option<Color>> = vec![];
        for n in &self.nodes {
            if !names.contains(&n.name) {
                names.push(n.name.clone());
                explicit_color.push(n.color);
            }
        }
        let index_of = |names: &[String], name: &str| names.iter().position(|n| n == name);

        let mut links: Vec<LayoutLink> = vec![];
        for link in &self.links {
            if !link.value.is_finite() || link.value <= 0.0 {
                continue;
            }
            for name in [&link.source, &link.target] {
                if index_of(&names, name).is_none() {
                    names.push(name.clone());
                    explicit_color.push(None);
                }
            }
            let Some(source) = index_of(&names, &link.source) else {
                return Ok(None);
            };
            let Some(target) = index_of(&names, &link.target) else {
                return Ok(None);
            };
            if source == target {
                continue;
            }
            links.push(LayoutLink {
                source,
                target,
                value: link.value,
                width: 0.0,
                sy: 0.0,
                ty: 0.0,
            });
        }
        if links.is_empty() || names.is_empty() {
            return Ok(None);
        }

        let node_count = names.len();
        let mut nodes: Vec<LayoutNode> = names
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let color = explicit_color[i].unwrap_or_else(|| get_color(&self.series.colors, i));
                LayoutNode {
                    name: name.clone(),
                    color,
                    value: 0.0,
                    layer: 0,
                    x: 0.0,
                    y: 0.0,
                    dy: 0.0,
                    in_links: vec![],
                    out_links: vec![],
                }
            })
            .collect();

        // Wire links to nodes and accumulate per-node in/out totals.
        let mut in_sum = vec![0.0_f32; node_count];
        let mut out_sum = vec![0.0_f32; node_count];
        for (li, link) in links.iter().enumerate() {
            nodes[link.source].out_links.push(li);
            nodes[link.target].in_links.push(li);
            out_sum[link.source] += link.value;
            in_sum[link.target] += link.value;
        }
        for (i, node) in nodes.iter_mut().enumerate() {
            node.value = in_sum[i].max(out_sum[i]);
        }

        // Longest-path layering: every link pushes its target at least one
        // column to the right of its source (Bellman-Ford style relaxation).
        // In a DAG the longest path has at most `node_count - 1` edges; if
        // relaxation still makes progress on the `node_count`-th pass, the
        // graph contains a cycle and cannot be laid out as a Sankey DAG.
        for pass in 0..node_count {
            if pass > 0 && !super::limits::charge_work(links.len().max(1) as u64) {
                break;
            }
            let mut changed = false;
            for link in &links {
                let want = nodes[link.source].layer + 1;
                if nodes[link.target].layer < want {
                    if pass + 1 == node_count {
                        return Ok(None);
                    }
                    nodes[link.target].layer = want;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        let layer_count = nodes.iter().map(|n| n.layer).max().unwrap_or(0) + 1;

        // Node alignment. "left" (default) keeps the longest-path-from-source
        // columns computed above; "justify" pushes sinks to the last column;
        // "right" re-columns every node by its longest path to a sink.
        match self.node_align.as_deref() {
            Some("justify") => {
                for node in nodes.iter_mut() {
                    if node.out_links.is_empty() {
                        node.layer = layer_count - 1;
                    }
                }
            }
            Some("right") => {
                let mut backward = vec![0usize; node_count];
                for _ in 0..node_count {
                    if !super::limits::charge_work(links.len().max(1) as u64) {
                        break;
                    }
                    let mut changed = false;
                    for link in &links {
                        let want = backward[link.target] + 1;
                        if backward[link.source] < want {
                            backward[link.source] = want;
                            changed = true;
                        }
                    }
                    if !changed {
                        break;
                    }
                }
                for (i, node) in nodes.iter_mut().enumerate() {
                    node.layer = (layer_count - 1).saturating_sub(backward[i]);
                }
            }
            _ => {}
        }

        // Column x positions.
        let horiz_span = (cw - self.node_width).max(0.0);
        for node in nodes.iter_mut() {
            node.x = if layer_count <= 1 {
                0.0
            } else {
                node.layer as f32 / (layer_count - 1) as f32 * horiz_span
            };
        }

        // Group node indices by layer (input order within a layer).
        let mut layers_nodes: Vec<Vec<usize>> = vec![vec![]; layer_count];
        for (i, node) in nodes.iter().enumerate() {
            layers_nodes[node.layer].push(i);
        }

        // Vertical scale: pick the factor so the busiest column just fits.
        let mut ky = f32::MAX;
        for layer in &layers_nodes {
            let sum: f32 = layer.iter().map(|&i| nodes[i].value).sum();
            if sum <= 0.0 {
                continue;
            }
            let avail = ch - (layer.len() as f32 - 1.0) * self.node_gap;
            if avail <= 0.0 {
                return Ok(None);
            }
            ky = ky.min(avail / sum);
        }
        if !ky.is_finite() || ky <= 0.0 {
            return Ok(None);
        }

        for node in nodes.iter_mut() {
            node.dy = node.value * ky;
        }
        for link in links.iter_mut() {
            link.width = link.value * ky;
        }

        // Optional weighted-barycenter column ordering to minimize link crossings
        // before vertical relaxation.
        if self.sort_by_barycenter {
            order_layers_by_barycenter(&nodes, &links, &mut layers_nodes);
        }

        // Initial stacking: index within column, then resolve overlaps.
        for layer in &layers_nodes {
            for (i, &ni) in layer.iter().enumerate() {
                nodes[ni].y = i as f32;
            }
        }
        resolve_collisions(&mut nodes, &layers_nodes, ch, self.node_gap, false);

        // Relaxation to reduce crossings (deterministic, fixed iterations).
        let mut alpha = 1.0_f32;
        for _ in 0..RELAX_ITERATIONS {
            if !super::limits::charge_work(((nodes.len() + links.len()) * 2).max(1) as u64) {
                break;
            }
            alpha *= 0.99;
            relax(&mut nodes, &links, &layers_nodes, alpha, true);
            resolve_collisions(
                &mut nodes,
                &layers_nodes,
                ch,
                self.node_gap,
                self.sort_by_barycenter,
            );
            relax(&mut nodes, &links, &layers_nodes, alpha, false);
            resolve_collisions(
                &mut nodes,
                &layers_nodes,
                ch,
                self.node_gap,
                self.sort_by_barycenter,
            );
        }

        // Stack link bands within each node, ordered by the opposite endpoint's
        // vertical center so ribbons fan out without crossing inside a node.
        for ni in 0..node_count {
            let mut outs = nodes[ni].out_links.clone();
            outs.sort_by(|&a, &b| {
                center(&nodes[links[a].target])
                    .partial_cmp(&center(&nodes[links[b].target]))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            let mut sy = 0.0;
            for li in outs {
                links[li].sy = sy;
                sy += links[li].width;
            }

            let mut ins = nodes[ni].in_links.clone();
            ins.sort_by(|&a, &b| {
                center(&nodes[links[a].source])
                    .partial_cmp(&center(&nodes[links[b].source]))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            let mut ty = 0.0;
            for li in ins {
                links[li].ty = ty;
                ty += links[li].width;
            }
        }

        Ok(Some((nodes, links)))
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
        self.account_limits(&mut LimitAccountant::Runtime)
            .map_err(|d| (*d).into_error())?;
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

        // A vertical diagram is the horizontal one, laid out for a plot on
        // its side and turned: what is x there is y here.
        let vertical = self
            .orient
            .as_deref()
            .is_some_and(|orient| orient.eq_ignore_ascii_case("vertical"));
        let layout = if vertical {
            self.layout(ch, cw)?
        } else {
            self.layout(cw, ch)?
        };
        let Some((nodes, links)) = layout else {
            return Ok(c);
        };

        let grand_total: f32 = {
            let inflow: f32 = nodes.iter().filter(|n| n.layer == 0).map(|n| n.value).sum();
            if inflow > 0.0 {
                inflow
            } else {
                nodes.iter().map(|n| n.value).sum()
            }
        };

        // ── Links (drawn first so node rectangles sit on top) ─────────────────
        let show_css_tip = self.tooltip.show && !self.tooltip.title_only;
        let alpha = (self.link_opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
        for link in &links {
            let source = &nodes[link.source];
            let target = &nodes[link.target];
            let x0 = source.x + self.node_width;
            let x1 = target.x;
            let top_s = source.y + link.sy;
            let top_t = target.y + link.ty;

            let mut points: Vec<Point> = vec![];
            // Top edge: source → target.
            sample_link_edge(x0, top_s, x1, top_t, LINK_SEGMENTS, &mut points);
            // Bottom edge: target → source (reversed) closes the ribbon.
            sample_link_edge(
                x1,
                top_t + link.width,
                x0,
                top_s + link.width,
                LINK_SEGMENTS,
                &mut points,
            );

            if vertical {
                for point in points.iter_mut() {
                    std::mem::swap(&mut point.x, &mut point.y);
                }
            }

            let (fill, gradient) = if self.link_gradient {
                (
                    None,
                    Some(Fill::LinearGradient {
                        start_color: source.color.with_alpha(alpha),
                        end_color: target.color.with_alpha(alpha),
                        // 90 degrees = left (source) to right (target);
                        // 0 = top to bottom.
                        angle: if vertical { 0.0 } else { 90.0 },
                    }),
                )
            } else {
                (Some(source.color.with_alpha(alpha)), None)
            };
            let tooltip_text = self.tooltip.show.then(|| {
                format!(
                    "{} → {}: {}",
                    source.name,
                    target.name,
                    format_float(link.value)
                )
            });
            let mut class = self.animation.as_ref().map(|_| "sankey-anim".to_string());
            if show_css_tip && tooltip_text.is_some() {
                class = Some(match class {
                    Some(c) => format!("{c} ct-trigger"),
                    None => "ct-trigger".to_string(),
                });
            }
            content.polygon(Polygon {
                color: None,
                fill,
                gradient,
                points,
                class,
                style: self.animation.as_ref().map(|a| a.delay_style(source.layer)),
                title: tooltip_text.clone(),
                dataset: vec![
                    ("source".to_string(), source.name.clone()),
                    ("target".to_string(), target.name.clone()),
                    ("value".to_string(), format_float(link.value)),
                ],
            });
            if show_css_tip && let Some(text) = tooltip_text {
                let (mut tip_x, mut tip_y) = ((x0 + x1) / 2.0, (top_s + top_t + link.width) / 2.0);
                if vertical {
                    std::mem::swap(&mut tip_x, &mut tip_y);
                }
                content.text(Text {
                    text,
                    class: Some("ct-tip".to_string()),
                    font_weight: self.tooltip.font.weight.clone(),
                    font_family: Some(self.font_family.clone()),
                    font_color: Some(self.tooltip_font_color(self.series.label.font.color)),
                    font_size: Some(self.tooltip_font_size(self.series.label.font.size)),
                    x: Some(tip_x),
                    y: Some(tip_y),
                    text_anchor: Some("middle".to_string()),
                    dominant_baseline: Some("central".to_string()),
                    ..Default::default()
                });
            }
        }

        // ── Node rectangles ───────────────────────────────────────────────────
        for node in &nodes {
            if node.dy <= 0.0 {
                continue;
            }
            let tooltip_text = self
                .tooltip
                .show
                .then(|| format!("{}: {}", node.name, format_float(node.value)));
            let mut class = self.animation.as_ref().map(|_| "sankey-anim".to_string());
            if show_css_tip && tooltip_text.is_some() {
                class = Some(match class {
                    Some(c) => format!("{c} ct-trigger"),
                    None => "ct-trigger".to_string(),
                });
            }
            // The rectangle of the node: across the flows.
            let (left, top, width, height) = if vertical {
                (node.y, node.x, node.dy, self.node_width)
            } else {
                (node.x, node.y, self.node_width, node.dy)
            };
            content.rect(Rect {
                fill: Some(node.color.into()),
                left,
                top,
                width,
                height,
                class,
                style: self.animation.as_ref().map(|a| a.delay_style(node.layer)),
                title: tooltip_text.clone(),
                dataset: vec![
                    ("name".to_string(), node.name.clone()),
                    ("value".to_string(), format_float(node.value)),
                    ("layer".to_string(), node.layer.to_string()),
                ],
                ..Default::default()
            });
            if show_css_tip && let Some(text) = tooltip_text {
                content.text(Text {
                    text,
                    class: Some("ct-tip".to_string()),
                    font_weight: self.tooltip.font.weight.clone(),
                    font_family: Some(self.font_family.clone()),
                    font_color: Some(self.tooltip_font_color(self.series.label.font.color)),
                    font_size: Some(self.tooltip_font_size(self.series.label.font.size)),
                    x: Some(left + width / 2.0),
                    y: Some(top),
                    dy: Some(-4.0),
                    text_anchor: Some("middle".to_string()),
                    ..Default::default()
                });
            }
        }

        // ── Node labels ───────────────────────────────────────────────────────
        let font_size = self.series.label.font.size.max(10.0);
        let font_color = self.series.label.font.color;
        for node in &nodes {
            if node.dy <= 0.0 {
                continue;
            }
            let text = if self.series.label.formatter.is_empty() {
                node.name.clone()
            } else {
                LabelOption {
                    series_name: node.name.clone(),
                    category_name: node.name.clone(),
                    value: node.value,
                    percentage: if grand_total > 0.0 {
                        node.value / grand_total
                    } else {
                        0.0
                    },
                    formatter: self.series.label.formatter.clone(),
                }
                .format()
            };
            if text.is_empty() {
                continue;
            }
            // Label outside the node: to the right for left-half nodes, to the
            // left otherwise, keeping text within the content area.
            // Beside the node, on the side the flows leave it; in a
            // vertical diagram below it, or above it in the lower half.
            let (x, mid_y, anchor) = if vertical {
                let x = node.y + node.dy / 2.0;
                if node.x + self.node_width / 2.0 < ch / 2.0 {
                    (
                        x,
                        node.x + self.node_width + 5.0 + font_size / 2.0,
                        "middle",
                    )
                } else {
                    (x, node.x - 5.0 - font_size / 2.0, "middle")
                }
            } else if node.x + self.node_width / 2.0 < cw / 2.0 {
                (
                    node.x + self.node_width + 5.0,
                    node.y + node.dy / 2.0,
                    "start",
                )
            } else {
                (node.x - 5.0, node.y + node.dy / 2.0, "end")
            };
            content.text(Text {
                text,
                font_family: Some(self.font_family.clone()),
                font_color: Some(font_color),
                font_size: Some(font_size),
                font_weight: self.series.label.font.weight.clone(),
                x: Some(x),
                y: Some(mid_y),
                text_anchor: Some(anchor.to_string()),
                dominant_baseline: Some("central".to_string()),
                class: self.animation.as_ref().map(|_| "sankey-fade".to_string()),
                style: self.animation.as_ref().map(|a| a.delay_style(node.layer)),
                ..Default::default()
            });
        }

        let mut css = String::new();
        if let Some(ref anim) = self.animation {
            // The flows grow the way they run.
            let (scale, origin) = if vertical {
                ("scaleY", "center top")
            } else {
                ("scaleX", "left center")
            };
            css.push_str(&format!(
                "@keyframes sankey-grow{{from{{transform:{scale}(0)}}to{{transform:{scale}(1)}}}} \
                 @keyframes sankey-fade{{from{{opacity:0}}to{{opacity:1}}}} \
                 .sankey-anim{{transform-box:fill-box;transform-origin:{origin};\
                 animation:sankey-grow {}ms {} both}} \
                 .sankey-fade{{animation:sankey-fade {}ms {} both}} {}",
                anim.duration,
                anim.safe_easing(),
                anim.duration,
                anim.safe_easing(),
                REDUCED_MOTION_STYLE,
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

/// Reorders nodes within each column by the flow-weighted average position of
/// their connected neighbors (4 forward/backward sweeps).
fn order_layers_by_barycenter(
    nodes: &[LayoutNode],
    links: &[LayoutLink],
    layers_nodes: &mut [Vec<usize>],
) {
    let n = nodes.len();
    let mut pos = vec![0.0_f32; n];
    let update_pos = |layers: &[Vec<usize>], pos: &mut [f32]| {
        for layer in layers {
            for (rank, &ni) in layer.iter().enumerate() {
                pos[ni] = rank as f32;
            }
        }
    };
    update_pos(layers_nodes, &mut pos);

    for sweep in 0..4 {
        if !super::limits::charge_work((nodes.len() + links.len()).max(1) as u64) {
            break;
        }
        let forward = sweep % 2 == 0;
        let indices: Vec<usize> = if forward {
            (1..layers_nodes.len()).collect()
        } else {
            (0..layers_nodes.len().saturating_sub(1)).rev().collect()
        };
        for layer_idx in indices {
            let mut scored: Vec<(usize, f32, usize)> = layers_nodes[layer_idx]
                .iter()
                .enumerate()
                .map(|(orig_ord, &ni)| {
                    let link_ids = if forward {
                        &nodes[ni].in_links
                    } else {
                        &nodes[ni].out_links
                    };
                    let mut sum_w = 0.0_f32;
                    let mut sum_pos = 0.0_f32;
                    for &li in link_ids {
                        let other = if forward {
                            links[li].source
                        } else {
                            links[li].target
                        };
                        sum_pos += pos[other] * links[li].value;
                        sum_w += links[li].value;
                    }
                    let bary = if sum_w > 0.0 {
                        sum_pos / sum_w
                    } else {
                        pos[ni]
                    };
                    (ni, bary, orig_ord)
                })
                .collect();
            scored.sort_by(|a, b| {
                a.1.partial_cmp(&b.1)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| a.2.cmp(&b.2))
            });
            layers_nodes[layer_idx] = scored.into_iter().map(|(ni, _, _)| ni).collect();
            update_pos(layers_nodes, &mut pos);
        }
    }
}

/// Vertical center of a node.
fn center(node: &LayoutNode) -> f32 {
    node.y + node.dy / 2.0
}

/// Pulls each node toward the weighted center of its connected neighbours.
/// `use_targets` selects the right-to-left pass (align to outgoing targets);
/// otherwise the left-to-right pass aligns to incoming sources.
fn relax(
    nodes: &mut [LayoutNode],
    links: &[LayoutLink],
    layers_nodes: &[Vec<usize>],
    alpha: f32,
    use_targets: bool,
) {
    // Right-to-left walks columns in descending order; left-to-right ascending.
    let order: Vec<usize> = if use_targets {
        (0..layers_nodes.len()).rev().collect()
    } else {
        (0..layers_nodes.len()).collect()
    };
    for layer_idx in order {
        for &ni in &layers_nodes[layer_idx] {
            let (cur_center, weighted, has) = {
                let node = &nodes[ni];
                let link_ids = if use_targets {
                    &node.out_links
                } else {
                    &node.in_links
                };
                if link_ids.is_empty() {
                    (0.0, 0.0, false)
                } else {
                    let mut sum_v = 0.0;
                    let mut acc = 0.0;
                    for &li in link_ids {
                        let other = if use_targets {
                            &nodes[links[li].target]
                        } else {
                            &nodes[links[li].source]
                        };
                        acc += center(other) * links[li].value;
                        sum_v += links[li].value;
                    }
                    if sum_v <= 0.0 {
                        (0.0, 0.0, false)
                    } else {
                        (center(node), acc / sum_v, true)
                    }
                }
            };
            if has {
                nodes[ni].y += (weighted - cur_center) * alpha;
            }
        }
    }
}

/// Within each column, push overlapping nodes apart (respecting `node_gap`) and
/// keep the column inside `[0, height]`.
fn resolve_collisions(
    nodes: &mut [LayoutNode],
    layers_nodes: &[Vec<usize>],
    height: f32,
    node_gap: f32,
    by_center: bool,
) {
    for layer in layers_nodes {
        if layer.is_empty() {
            continue;
        }
        let mut order = layer.clone();
        order.sort_by(|&a, &b| {
            let ka = if by_center {
                center(&nodes[a])
            } else {
                nodes[a].y
            };
            let kb = if by_center {
                center(&nodes[b])
            } else {
                nodes[b].y
            };
            ka.partial_cmp(&kb).unwrap_or(std::cmp::Ordering::Equal)
        });

        // Push down from the top.
        let mut y0 = 0.0_f32;
        for &ni in &order {
            let dy = y0 - nodes[ni].y;
            if dy > 0.0 {
                nodes[ni].y += dy;
            }
            y0 = nodes[ni].y + nodes[ni].dy + node_gap;
        }

        // If the column overflows the bottom, push back up.
        let last = *order.last().unwrap();
        let overflow = nodes[last].y + nodes[last].dy - height;
        if overflow > 0.0 {
            nodes[last].y -= overflow;
            let mut y_limit = nodes[last].y;
            for &ni in order.iter().rev().skip(1) {
                let dy = nodes[ni].y + nodes[ni].dy + node_gap - y_limit;
                if dy > 0.0 {
                    nodes[ni].y -= dy;
                }
                y_limit = nodes[ni].y;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{SankeyChart, SankeyLink, SankeyNode};

    fn make_links() -> Vec<SankeyLink> {
        // Fuels fan out through two carriers and back into three sectors, so the
        // layout exercises branching, crossings and varied ribbon widths.
        vec![
            ("Coal", "Electricity", 25.0).into(),
            ("Coal", "Heat", 10.0).into(),
            ("Gas", "Electricity", 15.0).into(),
            ("Gas", "Heat", 20.0).into(),
            ("Solar", "Electricity", 10.0).into(),
            ("Electricity", "Residential", 18.0).into(),
            ("Electricity", "Industrial", 22.0).into(),
            ("Electricity", "Commercial", 10.0).into(),
            ("Heat", "Residential", 12.0).into(),
            ("Heat", "Industrial", 18.0).into(),
        ]
    }

    #[test]
    fn sankey_chart_basic() {
        // Nodes auto-derived from the links.
        let chart = SankeyChart::new(vec![], make_links());
        assert_snapshot!("sankey_chart/basic.svg", chart.svg().unwrap());
    }

    #[test]
    fn sankey_chart_basic_json() {
        let chart = SankeyChart::from_json(
            r##"{
                "title_text": "Energy Flow",
                "nodes": [
                    {"name": "Coal"},
                    {"name": "Gas"},
                    {"name": "Solar"},
                    {"name": "Electricity"},
                    {"name": "Heat"},
                    {"name": "Residential"},
                    {"name": "Industrial"},
                    {"name": "Commercial"}
                ],
                "links": [
                    {"source": "Coal", "target": "Electricity", "value": 25},
                    {"source": "Coal", "target": "Heat", "value": 10},
                    {"source": "Gas", "target": "Electricity", "value": 15},
                    {"source": "Gas", "target": "Heat", "value": 20},
                    {"source": "Solar", "target": "Electricity", "value": 10},
                    {"source": "Electricity", "target": "Residential", "value": 18},
                    {"source": "Electricity", "target": "Industrial", "value": 22},
                    {"source": "Electricity", "target": "Commercial", "value": 10},
                    {"source": "Heat", "target": "Residential", "value": 12},
                    {"source": "Heat", "target": "Industrial", "value": 18}
                ]
            }"##,
        )
        .unwrap();
        assert_snapshot!("sankey_chart/basic_json.svg", chart.svg().unwrap());
    }

    #[test]
    fn sankey_chart_label_formatter() {
        let mut chart = SankeyChart::new(
            vec![SankeyNode::from("a"), SankeyNode::from("b")],
            vec![("a", "b", 10.0).into()],
        );
        chart.series.label.formatter = "{b}: {c}".to_string();
        let svg = chart.svg().unwrap();
        // Node "a" is the sole layer-0 node, so its value (10) is the grand total.
        assert!(svg.contains("a: 10"), "missing formatted source label");
        assert!(svg.contains("b: 10"), "missing formatted target label");
    }

    #[test]
    fn sankey_chart_animation() {
        let mut chart = SankeyChart::new(vec![], make_links());
        chart.animation = Some(super::AnimationConfig {
            duration: 700,
            easing: "linear".to_string(),
            delay: 100,
        });
        let svg = chart.svg().unwrap();
        assert!(
            svg.contains("sankey-grow"),
            "missing @keyframes sankey-grow"
        );
        assert!(
            svg.contains(r#"class="sankey-anim""#),
            "missing class on node/link"
        );
        assert!(
            svg.contains(r#"class="sankey-fade""#),
            "missing fade class on labels"
        );
        assert!(svg.contains("700ms linear"), "missing duration/easing");
        // Layer-0 nodes (Coal/Gas/Solar) have delay 0; layer-1 (Electricity/Heat) 100ms.
        assert!(svg.contains("animation-delay:0ms"), "missing layer-0 delay");
        assert!(
            svg.contains("animation-delay:100ms"),
            "missing layer-1 delay"
        );
    }

    #[test]
    fn sankey_chart_link_gradient() {
        let mut chart = SankeyChart::new(vec![], make_links());
        chart.link_gradient = true;
        let svg = chart.svg().unwrap();
        assert!(svg.contains("<linearGradient"), "missing gradient def");
        assert!(
            svg.contains("url(#grad_"),
            "links should reference a gradient"
        );
    }

    #[test]
    fn sankey_chart_node_align() {
        // a -> b -> c is the long path; x is a sink reachable directly from a.
        let links: Vec<SankeyLink> = vec![
            ("a", "b", 4.0).into(),
            ("b", "c", 4.0).into(),
            ("a", "x", 2.0).into(),
        ];
        let left = SankeyChart::new(vec![], links.clone()).svg().unwrap();
        let mut justify = SankeyChart::new(vec![], links);
        justify.node_align = Some("justify".to_string());
        // "justify" moves the sink "x" from the middle column to the last one,
        // so the layout (and therefore the SVG) must change.
        assert_ne!(left, justify.svg().unwrap());
    }

    #[test]
    fn sankey_chart_empty_links() {
        // No links → nothing to lay out, but the header still renders.
        let chart = SankeyChart::new(vec![SankeyNode::from("a")], vec![]);
        assert!(chart.svg().unwrap().starts_with("<svg"));
    }
}
