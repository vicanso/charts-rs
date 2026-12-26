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
use std::collections::{HashMap, HashSet};

// ── Public data model ──────────────────────────────────────────────────────────

/// A node in the relationship graph, identified by `name`. Links reference nodes
/// by this name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GraphNode {
    /// Name of the node, shown as its label.
    pub name: String,
    /// Relative importance; scales the node's circle radius. Default 0 → all
    /// nodes share the base `symbol_size`.
    pub value: f32,
    /// Optional explicit color; when `None` the color comes from the palette by
    /// `category` (or the node's position).
    pub color: Option<Color>,
    /// Optional category index; nodes in the same category share a palette color.
    pub category: Option<usize>,
}

impl From<&str> for GraphNode {
    fn from(name: &str) -> Self {
        GraphNode {
            name: name.to_string(),
            ..Default::default()
        }
    }
}

/// An undirected relationship of optional `value` weight between the `source`
/// and `target` nodes (both referenced by name).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GraphLink {
    /// Name of the source node.
    pub source: String,
    /// Name of the target node.
    pub target: String,
    /// Link weight.
    pub value: f32,
}

impl From<(&str, &str)> for GraphLink {
    fn from(v: (&str, &str)) -> Self {
        GraphLink {
            source: v.0.to_string(),
            target: v.1.to_string(),
            value: 0.0,
        }
    }
}
impl From<(&str, &str, f32)> for GraphLink {
    fn from(v: (&str, &str, f32)) -> Self {
        GraphLink {
            source: v.0.to_string(),
            target: v.1.to_string(),
            value: v.2,
        }
    }
}

// ── GraphChart ───────────────────────────────────────────────────────────────

/// A relationship (network) graph: nodes connected by arbitrary edges, laid out
/// either by a deterministic force simulation (`"force"`, the default) or evenly
/// on a circle (`"circular"`). Unlike [`TreeChart`](super::TreeChart) (strictly
/// hierarchical) or [`SankeyChart`](super::SankeyChart) (directed flow), the
/// edges here may form any topology.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GraphChart {
    /// The shared chart options (size, series, title/legend, axes); exposed
    /// directly on the chart through `Deref`, e.g. `chart.title.text`.
    pub base: ChartBase,
    y_axis_configs: Vec<YAxisConfig>,

    // graph-specific
    /// Graph nodes. May be left empty, in which case nodes are derived from the
    /// names referenced by `links`, in first-seen order.
    pub nodes: Vec<GraphNode>,
    /// Edges between nodes.
    pub links: Vec<GraphLink>,
    /// Base node circle radius in pixels. Default: 10.0.
    pub symbol_size: f32,
    /// Layout: `"force"` (default, force-directed) or `"circular"`.
    pub layout: Option<String>,
    /// Names of the node categories (`GraphNode::category` indexes them);
    /// when set they are shown as the legend, colored like the nodes.
    pub categories: Vec<String>,
}

impl std::ops::Deref for GraphChart {
    type Target = ChartBase;
    fn deref(&self) -> &ChartBase {
        &self.base
    }
}
impl std::ops::DerefMut for GraphChart {
    fn deref_mut(&mut self) -> &mut ChartBase {
        &mut self.base
    }
}

/// Fixed number of force-simulation iterations; fixed so the layout — and thus
/// the SVG — is fully deterministic.
const FORCE_ITERATIONS: usize = 300;

codec::define_object_spec! {
    static GRAPH_NODE_SPEC: ObjectSpec<GraphNode> {
        doc_section: "nodes",
        fields: [
            "name" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(s) = scalars::parse_string(v) { t.name = s; } },
            "value" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.value = n; } },
            "color" => ValueShape::Color, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.color = scalars::parse_color(v); },
            "category" => ValueShape::Index, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.category = scalars::parse_usize(v); },
        ]
    }
}

codec::define_object_spec! {
    static GRAPH_LINK_SPEC: ObjectSpec<GraphLink> {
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
    pub(crate) static SPEC: ObjectSpec<GraphChart> {
        doc_section: "",
        finish: |t, _, _| t.fill_default(),
        fields: [
            "nodes" => ValueShape::ArrayOf(&GRAPH_NODE_SPEC.meta), default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Graph)
                => |t, v, ctx| {
                    if let Some(items) = codec::evaluate_array_of(&GRAPH_NODE_SPEC, GraphNode::default, v, ctx) {
                        t.nodes = items.into_iter().filter(|n| !n.name.is_empty()).collect();
                    }
                },
            "links" => ValueShape::ArrayOf(&GRAPH_LINK_SPEC.meta), default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Graph)
                => |t, v, ctx| {
                    if let Some(items) = codec::evaluate_array_of(&GRAPH_LINK_SPEC, GraphLink::default, v, ctx) {
                        t.links = items
                            .into_iter()
                            .filter(|l| !l.source.is_empty() && !l.target.is_empty())
                            .collect();
                    }
                },
            "symbol_size" => ValueShape::Number, default = DefaultMeta::Int(10), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.symbol_size = n; } },
            "layout" => ValueShape::Enum(&["force", "circular"]), default = DefaultMeta::Str("force"), essential = EssentialMask::bit(ChartId::Graph)
                => |t, v, _| { t.layout = scalars::parse_enum_string(&["force", "circular"], v); },
            "categories" => ValueShape::StringArray, default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Graph)
                => |t, v, _| { if let Some(cats) = scalars::parse_string_slice(v) { t.categories = cats; } },
        ]
    }
}

impl codec::CoreChartCodec for GraphChart {
    const SPEC: &'static ObjectSpec<Self> = &SPEC;
    fn base_and_y_axis_mut(&mut self) -> (&mut ChartBase, &mut Vec<YAxisConfig>) {
        (&mut self.base, &mut self.y_axis_configs)
    }
}

impl GraphChart {
    fn fill_default(&mut self) {
        if !self.symbol_size.is_finite() || self.symbol_size <= 0.0 {
            self.symbol_size = 10.0;
        }
    }

    /// Creates a graph chart with the default theme.
    pub fn new(nodes: Vec<GraphNode>, links: Vec<GraphLink>) -> GraphChart {
        GraphChart::new_with_theme(nodes, links, &get_default_theme_name())
    }

    /// Creates a graph chart with a custom theme.
    pub fn new_with_theme(nodes: Vec<GraphNode>, links: Vec<GraphLink>, theme: &str) -> GraphChart {
        let mut c = GraphChart {
            nodes,
            links,
            ..Default::default()
        };
        c.base.fill_theme(get_theme(theme), &mut c.y_axis_configs);
        c.fill_default();
        c
    }

    /// Creates a graph chart from a JSON string.
    pub fn from_json(json: &str) -> canvas::Result<GraphChart> {
        let value: serde_json::Value = serde_json::from_str(json)?;
        Self::from_value_checked(&value, false)
    }
    #[allow(dead_code)]
    pub(crate) fn from_value(value: &serde_json::Value) -> canvas::Result<GraphChart> {
        Self::from_value_checked(value, false)
    }
    pub(crate) fn from_value_checked(
        value: &serde_json::Value,
        _prevalidated: bool,
    ) -> canvas::Result<GraphChart> {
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
            if !link.source.is_empty() && !link.target.is_empty() {
                names.insert(link.source.as_str());
                names.insert(link.target.as_str());
                if link.source != link.target {
                    edges += 1;
                }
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

        let mut axis_top = self.render_header(&mut c);
        // The categories are the legend of a graph (its series list is empty).
        if !self.categories.is_empty() && self.legend.show.unwrap_or(true) {
            let entries: Vec<(&str, Color)> = self
                .categories
                .iter()
                .enumerate()
                .map(|(i, name)| (name.as_str(), get_color(&self.series.colors, i)))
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

        // Collect node names (explicit first, then link-referenced), with color
        // and value bookkeeping in parallel. The map preserves that first-seen
        // order: its value is the index in `names`.
        let mut names: Vec<String> = vec![];
        let mut name_index: HashMap<String, usize> = HashMap::new();
        let mut colors: Vec<Color> = vec![];
        let mut values: Vec<f32> = vec![];
        for (i, n) in self.nodes.iter().enumerate() {
            if name_index.contains_key(n.name.as_str()) {
                continue;
            }
            let color = n
                .color
                .unwrap_or_else(|| get_color(&self.series.colors, n.category.unwrap_or(i)));
            name_index.insert(n.name.clone(), names.len());
            names.push(n.name.clone());
            colors.push(color);
            values.push(if n.value.is_finite() && n.value > 0.0 {
                n.value
            } else {
                0.0
            });
        }

        let mut edges: Vec<(usize, usize)> = vec![];
        let mut edge_values: Vec<f32> = vec![];
        for link in &self.links {
            for name in [&link.source, &link.target] {
                if name_index.contains_key(name.as_str()) {
                    continue;
                }
                let color = get_color(&self.series.colors, names.len());
                name_index.insert(name.clone(), names.len());
                names.push(name.clone());
                colors.push(color);
                values.push(0.0);
            }
            let (Some(&a), Some(&b)) = (
                name_index.get(link.source.as_str()),
                name_index.get(link.target.as_str()),
            ) else {
                continue;
            };
            if a != b {
                edges.push((a, b));
                edge_values.push(if link.value.is_finite() && link.value > 0.0 {
                    link.value
                } else {
                    0.0
                });
            }
        }
        // Edge widths: the base stroke, scaled up to 4x by the link value
        // when values are provided.
        let max_edge_value = edge_values.iter().copied().fold(0.0_f32, f32::max);
        let base_edge_width = self.grid.stroke_width.max(1.0);
        let edge_widths: Vec<f32> = edge_values
            .iter()
            .map(|&v| {
                if max_edge_value > 0.0 && v > 0.0 {
                    base_edge_width * (1.0 + 3.0 * v / max_edge_value)
                } else {
                    base_edge_width
                }
            })
            .collect();

        let n = names.len();
        if n == 0 {
            return Ok(c);
        }

        // Node radii: base size, scaled by sqrt(value) when values are provided.
        let max_val = values.iter().cloned().fold(0.0_f32, f32::max);
        let radii: Vec<f32> = values
            .iter()
            .map(|&v| {
                if max_val > 0.0 && v > 0.0 {
                    self.symbol_size * (0.6 + 0.8 * (v / max_val).sqrt())
                } else {
                    self.symbol_size
                }
            })
            .collect();
        let max_r = radii.iter().cloned().fold(self.symbol_size, f32::max);

        // Compute node coordinates via the shared Fruchterman–Reingold / circular layout engine.
        let font_size = self.series.label.font.size.max(10.0);
        let circular = self.layout.as_deref() == Some("circular");
        let (xs, ys) = super::layout::force::layout_points(
            n,
            &edges,
            cw,
            ch,
            max_r,
            font_size,
            circular,
            FORCE_ITERATIONS,
        );

        let anim_class = self.animation.as_ref().map(|_| "graph-anim".to_string());
        let edge_style = self.animation.as_ref().map(|a| a.delay_style(0));

        // ── Edges (drawn first, under the nodes) ──────────────────────────────
        for (&(a, b), &stroke_width) in edges.iter().zip(edge_widths.iter()) {
            content.line(Line {
                color: Some(self.grid.stroke_color),
                stroke_width,
                left: xs[a],
                top: ys[a],
                right: xs[b],
                bottom: ys[b],
                class: anim_class.clone(),
                style: edge_style.clone(),
                ..Default::default()
            });
        }

        // ── Nodes ─────────────────────────────────────────────────────────────
        for i in 0..n {
            let tooltip_text = self.tooltip.show.then(|| names[i].clone());
            let node_class = match (self.animation.is_some(), tooltip_text.is_some()) {
                (true, true) => Some("graph-anim ct-trigger".to_string()),
                (true, false) => Some("graph-anim".to_string()),
                (false, true) => Some("ct-trigger".to_string()),
                (false, false) => None,
            };
            content.circle(Circle {
                fill: Some(colors[i]),
                stroke_color: Some(self.background_color),
                stroke_width: 1.0,
                stroke_dash_array: None,
                cx: xs[i],
                cy: ys[i],
                r: radii[i],
                title: tooltip_text.clone(),
                class: node_class,
                style: self.animation.as_ref().map(|a| a.delay_style(1 + i)),
                dataset: vec![("name".to_string(), names[i].clone())],
            });
            if let Some(text) = tooltip_text {
                content.text(Text {
                    text,
                    class: Some("ct-tip".to_string()),
                    font_weight: self.tooltip.font.weight.clone(),
                    font_family: Some(self.font_family.clone()),
                    font_color: Some(self.tooltip_font_color(self.series.label.font.color)),
                    font_size: Some(self.tooltip_font_size(font_size)),
                    x: Some(xs[i]),
                    y: Some(ys[i] - radii[i]),
                    dy: Some(-4.0),
                    text_anchor: Some("middle".to_string()),
                    ..Default::default()
                });
            }
        }

        // ── Labels ────────────────────────────────────────────────────────────
        for i in 0..n {
            if names[i].is_empty() {
                continue;
            }
            content.text(Text {
                text: names[i].clone(),
                font_family: Some(self.font_family.clone()),
                font_color: Some(self.series.label.font.color),
                font_size: Some(font_size),
                font_weight: self.series.label.font.weight.clone(),
                x: Some(xs[i]),
                y: Some(ys[i] + radii[i] + font_size * 0.7),
                text_anchor: Some("middle".to_string()),
                dominant_baseline: Some("central".to_string()),
                class: anim_class.clone(),
                style: self.animation.as_ref().map(|a| a.delay_style(1 + i)),
                ..Default::default()
            });
        }

        let mut css = String::new();
        if let Some(ref anim) = self.animation {
            css.push_str(&format!(
                "@keyframes graph-in{{from{{opacity:0}}to{{opacity:1}}}} \
                 .graph-anim{{animation:graph-in {}ms {} both}} {REDUCED_MOTION_STYLE}",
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

#[cfg(test)]
mod tests {
    use super::{GraphChart, GraphLink, GraphNode};
    use pretty_assertions::{assert_eq, assert_ne};

    fn make_links() -> Vec<GraphLink> {
        vec![
            ("A", "B").into(),
            ("A", "C").into(),
            ("B", "C").into(),
            ("C", "D").into(),
            ("D", "E").into(),
            ("E", "A").into(),
        ]
    }

    #[test]
    fn graph_basic() {
        // Nodes auto-derived from the links; deterministic force layout.
        assert_snapshot!(
            "graph_chart/basic.svg",
            GraphChart::new(vec![], make_links()).svg().unwrap()
        );
    }

    #[test]
    fn graph_deterministic() {
        // The force layout must be reproducible run to run.
        let a = GraphChart::new(vec![], make_links()).svg().unwrap();
        let b = GraphChart::new(vec![], make_links()).svg().unwrap();
        assert_eq!(a, b, "force layout must be deterministic");
    }

    #[test]
    fn graph_circular() {
        let mut chart = GraphChart::new(vec![], make_links());
        let force = chart.svg().unwrap();
        chart.layout = Some("circular".to_string());
        let circular = chart.svg().unwrap();
        assert_ne!(force, circular, "circular layout should differ from force");
        assert!(!circular.contains("NaN"));
    }

    #[test]
    fn graph_from_json() {
        let chart = GraphChart::from_json(
            r##"{
                "title_text": "Team Network",
                "nodes": [
                    {"name": "Alice", "value": 20, "category": 0},
                    {"name": "Bob", "value": 12, "category": 0},
                    {"name": "Carol", "value": 16, "category": 1},
                    {"name": "Dave", "value": 8, "category": 1},
                    {"name": "Erin", "value": 14, "category": 2},
                    {"name": "Frank", "value": 10, "category": 2},
                    {"name": "Grace", "value": 18, "category": 1}
                ],
                "links": [
                    {"source": "Alice", "target": "Bob"},
                    {"source": "Alice", "target": "Carol"},
                    {"source": "Alice", "target": "Grace"},
                    {"source": "Bob", "target": "Dave"},
                    {"source": "Carol", "target": "Dave"},
                    {"source": "Carol", "target": "Erin"},
                    {"source": "Erin", "target": "Frank"},
                    {"source": "Frank", "target": "Grace"},
                    {"source": "Grace", "target": "Carol"},
                    {"source": "Dave", "target": "Erin"}
                ]
            }"##,
        )
        .unwrap();
        assert_snapshot!("graph_chart/basic_json.svg", chart.svg().unwrap());
    }

    #[test]
    fn graph_single_node_no_panic() {
        let chart = GraphChart::new(vec![GraphNode::from("solo")], vec![]);
        let svg = chart.svg().unwrap();
        assert!(svg.starts_with("<svg"));
        assert!(!svg.contains("NaN") && !svg.contains("inf"));
    }

    #[test]
    fn graph_empty() {
        let chart = GraphChart::new(vec![], vec![]);
        assert!(chart.svg().unwrap().starts_with("<svg"));
    }
}
