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

//! Flowchart intermediate representation and pure-SVG renderer.

use std::collections::HashMap;

use super::super::canvas::Canvas;
use super::super::component::{RawPath, Rect};
use super::super::error::{Error, Result};
use super::super::util::{Box as MarginBox, Point};
use super::draw::{
    EdgeEnd, EdgeMarker, EdgeStroke, NodeShape, attach_edge_ends, build_routed_path,
    draw_edge_label, draw_edge_marker, draw_node,
};
use super::layout::{
    EdgeRouting, LayeredEdgeInput, LayeredGraph, LayeredNodeInput, LayeredSubgraphInput,
    LayoutDirection as Direction, sugiyama,
};
use super::style::{
    EDGE_STROKE_WIDTH, EDGE_THICK_STROKE_WIDTH, NODE_STROKE_WIDTH, SUBGRAPH_RADIUS,
    SUBGRAPH_STROKE_WIDTH, StyleProps, ensure_readable_text,
};
use super::text::{FormattedText, draw_multiline_text, format_and_measure};
use super::{ClickLink, DiagramRenderContext, compute_subgraph_steps, plain_formatted_text};

#[derive(Clone, Debug)]
pub(crate) struct FcNode {
    pub(crate) id: String,
    pub(crate) label: Option<String>,
    pub(crate) shape: Option<NodeShape>,
    pub(crate) subgraph: Option<usize>,
    pub(crate) classes: Vec<String>,
    pub(crate) inline_style: StyleProps,
}

#[derive(Clone, Debug)]
pub(crate) enum Endpoint {
    Node(usize),
    Subgraph(usize),
}

#[derive(Clone, Debug)]
pub(crate) struct FcEdge {
    pub(crate) from: Endpoint,
    pub(crate) to: Endpoint,
    pub(crate) stroke: EdgeStroke,
    pub(crate) start_marker: EdgeMarker,
    pub(crate) end_marker: EdgeMarker,
    pub(crate) label: Option<String>,
    pub(crate) min_len: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct FcSubgraph {
    #[cfg_attr(not(feature = "mermaid"), allow(dead_code))]
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) parent: Option<usize>,
    pub(crate) inline_style: StyleProps,
    pub(crate) direction: Option<Direction>,
}

pub(crate) struct ParsedFlowchart {
    pub(crate) title: Option<String>,
    pub(crate) direction: Direction,
    pub(crate) nodes: Vec<FcNode>,
    pub(crate) node_map: HashMap<String, usize>,
    pub(crate) edges: Vec<FcEdge>,
    pub(crate) subgraphs: Vec<FcSubgraph>,
    pub(crate) subgraph_map: HashMap<String, usize>,
    pub(crate) class_defs: HashMap<String, StyleProps>,
    pub(crate) link_styles: Vec<(Option<usize>, StyleProps)>, // None => default
    pub(crate) links: HashMap<String, ClickLink>,
}

fn node_box_size(shape: NodeShape, label: &FormattedText) -> (f32, f32) {
    let text_w = label.width.max(16.0);
    let text_h = label.height.max(18.0);
    match shape {
        NodeShape::Diamond => (
            (text_w * 1.55 + 32.0).max(56.0),
            (text_h * 1.55 + 28.0).max(52.0),
        ),
        NodeShape::Circle | NodeShape::DoubleCircle => {
            let side = text_w.max(text_h)
                + 26.0
                + if shape == NodeShape::DoubleCircle {
                    10.0
                } else {
                    0.0
                };
            let side = side.max(46.0);
            (side, side)
        }
        NodeShape::SmallCircle => (20.0, 20.0),
        NodeShape::FramedCircle => (24.0, 24.0),
        NodeShape::Triangle => (
            (text_w * 2.0 + 36.0).max(76.0),
            (text_h * 1.8 + 36.0).max(60.0),
        ),
        NodeShape::Doc => ((text_w + 30.0).max(62.0), (text_h + 28.0).max(46.0)),
        NodeShape::Docs => ((text_w + 38.0).max(70.0), (text_h + 34.0).max(52.0)),
        NodeShape::Delay => ((text_w + 36.0).max(66.0), (text_h + 20.0).max(38.0)),
        NodeShape::Flag => ((text_w + 42.0).max(74.0), (text_h + 20.0).max(38.0)),
        NodeShape::TextOnly => ((text_w + 12.0).max(24.0), (text_h + 10.0).max(24.0)),
        NodeShape::Hexagon => ((text_w + 42.0).max(72.0), (text_h + 22.0).max(40.0)),
        NodeShape::Cylinder => ((text_w + 30.0).max(60.0), (text_h + 32.0).max(48.0)),
        NodeShape::Subroutine => ((text_w + 38.0).max(68.0), (text_h + 20.0).max(38.0)),
        NodeShape::Parallelogram
        | NodeShape::ParallelogramAlt
        | NodeShape::Trapezoid
        | NodeShape::TrapezoidAlt => ((text_w + 40.0).max(70.0), (text_h + 20.0).max(38.0)),
        NodeShape::Asymmetric => ((text_w + 38.0).max(68.0), (text_h + 20.0).max(38.0)),
        NodeShape::Stadium => ((text_w + 34.0).max(64.0), (text_h + 20.0).max(38.0)),
        NodeShape::Rect | NodeShape::Rounded => {
            ((text_w + 28.0).max(56.0), (text_h + 20.0).max(38.0))
        }
    }
}

/// Returns `true` if the line segment `p0 -> p1` intersects the axis-aligned
/// rectangle `[rx0, rx1] x [ry0, ry1]`.
fn segment_intersects_rect(p0: Point, p1: Point, rx0: f32, ry0: f32, rx1: f32, ry1: f32) -> bool {
    let dx = p1.x - p0.x;
    let dy = p1.y - p0.y;
    let mut t0 = 0.0_f32;
    let mut t1 = 1.0_f32;
    for (p, q) in [
        (-dx, p0.x - rx0),
        (dx, rx1 - p0.x),
        (-dy, p0.y - ry0),
        (dy, ry1 - p0.y),
    ] {
        if p.abs() < 1e-6 {
            if q < 0.0 {
                return false;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                if r > t1 {
                    return false;
                }
                t0 = t0.max(r);
            } else {
                if r < t0 {
                    return false;
                }
                t1 = t1.min(r);
            }
        }
    }
    t0 <= t1
}

/// Options controlling flowchart layout & rendering.
#[derive(Clone, Debug)]
pub(crate) struct FlowchartOptions {
    pub(crate) font_size: Option<f32>,
    pub(crate) routing: EdgeRouting,
    pub(crate) node_spacing: Option<f32>,
    pub(crate) rank_spacing: Option<f32>,
}

impl Default for FlowchartOptions {
    fn default() -> Self {
        Self {
            font_size: None,
            routing: EdgeRouting::Orthogonal,
            node_spacing: None,
            rank_spacing: None,
        }
    }
}

pub(crate) fn render(
    ctx: &DiagramRenderContext<'_>,
    fc: &mut ParsedFlowchart,
    options: &FlowchartOptions,
) -> Result<(Canvas, f32, f32)> {
    if fc.nodes.is_empty() && fc.subgraphs.is_empty() {
        return Err(Error::Params {
            message: "flowchart has no nodes".to_string(),
        });
    }

    // Create invisible anchor nodes for empty subgraphs so they still lay out.
    let mut sg_anchor_nodes: HashMap<usize, usize> = HashMap::new();
    for sg_idx in 0..fc.subgraphs.len() {
        let has_member = fc.nodes.iter().any(|n| n.subgraph == Some(sg_idx))
            || fc.subgraphs.iter().any(|s| s.parent == Some(sg_idx));
        if !has_member {
            let anchor_idx = fc.nodes.len();
            fc.nodes.push(FcNode {
                id: format!("__sg_anchor_{sg_idx}"),
                label: Some(String::new()),
                shape: Some(NodeShape::Rect),
                subgraph: Some(sg_idx),
                classes: vec![],
                inline_style: StyleProps::default(),
            });
            sg_anchor_nodes.insert(sg_idx, anchor_idx);
        }
    }

    // Pick a representative layout node inside each subgraph for edges targeting a subgraph.
    let mut sg_rep_node: HashMap<usize, usize> = sg_anchor_nodes.clone();
    for sg_idx in (0..fc.subgraphs.len()).rev() {
        if let Some(u) = fc.nodes.iter().position(|n| n.subgraph == Some(sg_idx)) {
            sg_rep_node.entry(sg_idx).or_insert(u);
        } else {
            for (child_idx, child) in fc.subgraphs.iter().enumerate() {
                if child.parent == Some(sg_idx)
                    && let Some(&rep) = sg_rep_node.get(&child_idx)
                {
                    sg_rep_node.insert(sg_idx, rep);
                    break;
                }
            }
        }
    }

    let palette = ctx.palette;
    let font_family = ctx.font_family;
    let font_size = options.font_size.unwrap_or(14.0_f32);
    let edge_font_size = options
        .font_size
        .map(|s| (s - 2.0).max(8.0))
        .unwrap_or(12.0_f32);
    let sg_font_size = options
        .font_size
        .map(|s| (s - 2.0).max(9.0))
        .unwrap_or(12.0_f32);
    let routing = options.routing;

    let is_horizontal = matches!(fc.direction, Direction::LeftRight | Direction::RightLeft);

    // Measure node labels and subgraph titles.
    let mut node_labels = Vec::with_capacity(fc.nodes.len());
    let mut node_sizes = Vec::with_capacity(fc.nodes.len());
    let mut layout_nodes = Vec::with_capacity(fc.nodes.len());

    for n in &fc.nodes {
        let is_anchor = n.id.starts_with("__sg_anchor_");
        let shape = n.shape.unwrap_or(NodeShape::Rect);
        let text = n.label.as_deref().unwrap_or(&n.id);
        let ft = format_and_measure(text, font_family, font_size);
        let (w, h) = if is_anchor {
            (40.0, 20.0)
        } else {
            node_box_size(shape, &ft)
        };
        node_labels.push(ft);
        node_sizes.push((w, h));
        layout_nodes.push(LayeredNodeInput {
            width: w,
            height: h,
            subgraph: n.subgraph,
            attach_to: None,
            center_port: is_anchor || !shape.spreads_ports_in(is_horizontal),
            diamond_ports: !is_anchor && shape == NodeShape::Diamond,
        });
    }

    let mut sg_labels = Vec::with_capacity(fc.subgraphs.len());
    let mut layout_subgraphs = Vec::with_capacity(fc.subgraphs.len());
    // A subgraph's own `direction` only applies when no edge links one of its
    // inner nodes (or nested subgraphs) to the outside; edges attached to the
    // subgraph itself are allowed (Mermaid's documented limitation).
    let sg_within = |mut cur: Option<usize>, target: usize| -> bool {
        let mut guard = 0;
        while let Some(idx) = cur {
            if idx == target {
                return true;
            }
            cur = fc.subgraphs.get(idx).and_then(|s| s.parent);
            guard += 1;
            if guard > fc.subgraphs.len() {
                break;
            }
        }
        false
    };
    let isolated = |sg_idx: usize| -> bool {
        // `None` = the subgraph itself, `Some(true)` = inside, `Some(false)` = outside.
        let side = |ep: &Endpoint| -> Option<bool> {
            match *ep {
                Endpoint::Subgraph(t) if t == sg_idx => None,
                Endpoint::Subgraph(t) => Some(sg_within(Some(t), sg_idx)),
                Endpoint::Node(u) => Some(sg_within(fc.nodes[u].subgraph, sg_idx)),
            }
        };
        fc.edges.iter().all(|e| match (side(&e.from), side(&e.to)) {
            (Some(a), Some(b)) => a == b,
            (None, Some(inside)) | (Some(inside), None) => !inside,
            (None, None) => true,
        })
    };
    for (sg_idx, sg) in fc.subgraphs.iter().enumerate() {
        let ft = format_and_measure(&sg.title, font_family, sg_font_size);
        layout_subgraphs.push(LayeredSubgraphInput {
            parent: sg.parent,
            title_width: ft.width,
            title_height: ft.height,
            concurrent_region: false,
            direction: sg.direction.filter(|_| isolated(sg_idx)),
        });
        sg_labels.push(ft);
    }

    let mut layout_edges = Vec::with_capacity(fc.edges.len());
    for e in &fc.edges {
        let from = match e.from {
            Endpoint::Node(u) => u,
            Endpoint::Subgraph(sg) => *sg_rep_node.get(&sg).unwrap_or(&0),
        };
        let to = match e.to {
            Endpoint::Node(v) => v,
            Endpoint::Subgraph(sg) => *sg_rep_node.get(&sg).unwrap_or(&0),
        };
        layout_edges.push(LayeredEdgeInput {
            from,
            to,
            has_label: e.label.as_ref().is_some_and(|l| !l.is_empty()),
            label_size: None,
            min_len: e.min_len,
            hidden: e.stroke == EdgeStroke::Invisible,
        });
    }

    let rank_sep_extra = options
        .rank_spacing
        .map(|v| (v - 54.0).max(-40.0))
        .unwrap_or(0.0);
    let node_sep_extra = options
        .node_spacing
        .map(|v| (v - 34.0).max(-24.0))
        .unwrap_or(0.0);
    let layout = sugiyama::layout(&LayeredGraph {
        direction: fc.direction,
        routing,
        rank_sep_extra,
        node_sep_extra,
        nodes: layout_nodes,
        edges: layout_edges,
        subgraphs: layout_subgraphs,
        same_rank_groups: vec![],
    });

    // Reserve header room if a title or sub_title is present.
    let title_text = ctx.resolve_title(fc.title.as_deref());
    let header_h = ctx.compute_header_height(title_text.as_deref());
    let (content_w, center_shift) = ctx.compute_canvas_width(title_text.as_deref(), layout.width);
    let content_h =
        (layout.height + header_h + ctx.base.margin.top + ctx.base.margin.bottom).max(1.0);

    let (mut canvas, out_w, out_h) = ctx.create_scaled_canvas(content_w, content_h);
    ctx.paint_background(&mut canvas, content_w, content_h);
    ctx.draw_header(&mut canvas, title_text.as_deref(), content_w);

    let mut content_canvas = canvas.child(MarginBox {
        left: ctx.base.margin.left + center_shift,
        top: ctx.base.margin.top + header_h,
        right: ctx.base.margin.right,
        bottom: ctx.base.margin.bottom,
    });

    // 1. Subgraph containers (outer-to-inner).
    let mut sg_depths: Vec<(usize, usize)> = (0..fc.subgraphs.len())
        .map(|i| {
            let mut d = 0usize;
            let mut cur = fc.subgraphs[i].parent;
            while let Some(p) = cur {
                d += 1;
                cur = fc.subgraphs[p].parent;
            }
            (d, i)
        })
        .collect();
    sg_depths.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

    let sg_parents: Vec<Option<usize>> = fc.subgraphs.iter().map(|s| s.parent).collect();
    let sg_steps = compute_subgraph_steps(
        fc.subgraphs.len(),
        &layout.ranks,
        fc.nodes.iter().map(|n| n.subgraph),
        &sg_parents,
    );

    for &(depth, sg_idx) in &sg_depths {
        let b = layout.subgraphs[sg_idx];
        if !b.visible {
            continue;
        }
        let sg = &fc.subgraphs[sg_idx];
        let title_ft = &sg_labels[sg_idx];
        let sg_tip = (!title_ft.lines.is_empty()).then(|| plain_formatted_text(title_ft));
        let sg_group = ctx.open_group(
            &mut content_canvas,
            Some(sg_steps[sg_idx]),
            sg_tip.as_deref(),
        );
        let fill = sg
            .inline_style
            .fill
            .unwrap_or_else(|| palette.subgraph_fill(depth));
        let stroke = sg.inline_style.stroke.unwrap_or(palette.subgraph_stroke);
        let stroke_w = sg
            .inline_style
            .stroke_width
            .unwrap_or(SUBGRAPH_STROKE_WIDTH);
        let text_color = sg.inline_style.color.unwrap_or_else(|| {
            if sg.inline_style.fill.is_some() || palette.subgraph_fill_override.is_some() {
                ensure_readable_text(fill, palette.muted_text)
            } else {
                palette.muted_text
            }
        });

        content_canvas.rect(Rect {
            left: b.x,
            top: b.y,
            width: b.width,
            height: b.height,
            rx: Some(SUBGRAPH_RADIUS),
            ry: Some(SUBGRAPH_RADIUS),
            fill: Some(fill.into()),
            color: Some(stroke),
            stroke_width: Some(stroke_w),
            stroke_dash_array: sg.inline_style.stroke_dasharray.clone(),
            ..Default::default()
        });

        let title_ft = &sg_labels[sg_idx];
        if !title_ft.lines.is_empty() {
            let ty = b.y + 10.0 + title_ft.height * 0.5;
            let title_intersects_edges = |tx_left: f32, tx_right: f32| -> bool {
                let ry0 = ty - title_ft.height * 0.5 - 4.0;
                let ry1 = ty + title_ft.height * 0.5 + 4.0;
                layout.edges.iter().any(|re| {
                    re.waypoints
                        .windows(2)
                        .any(|w| segment_intersects_rect(w[0], w[1], tx_left, ry0, tx_right, ry1))
                })
            };
            let cx = b.x + b.width * 0.5;
            let half_tw = title_ft.width * 0.5 + 6.0;
            let (tx, anchor) =
                if !title_intersects_edges(b.x + 6.0, b.x + 10.0 + title_ft.width + 6.0) {
                    (b.x + 10.0, "start")
                } else if !title_intersects_edges(cx - half_tw, cx + half_tw) {
                    (cx, "middle")
                } else if !title_intersects_edges(
                    b.x + b.width - 12.0 - title_ft.width - 6.0,
                    b.x + b.width - 8.0,
                ) {
                    (b.x + b.width - 12.0, "end")
                } else {
                    (b.x + 12.0, "start")
                };
            draw_multiline_text(
                &mut content_canvas,
                tx,
                ty,
                title_ft,
                font_family,
                sg_font_size,
                text_color,
                anchor,
                true,
            );
        }
        ctx.close_group(&mut content_canvas, sg_group);
    }

    // Resolve linkStyle default + per-index overrides.
    let mut default_link_style = StyleProps::default();
    let mut per_link_style: HashMap<usize, StyleProps> = HashMap::new();
    for (idx_opt, props) in &fc.link_styles {
        match idx_opt {
            None => default_link_style.merge_from(props),
            Some(i) => per_link_style.entry(*i).or_default().merge_from(props),
        }
    }

    // 2. Edges (pass 1: paths & markers; pass 2: labels).
    let mut deferred_edge_labels = Vec::new();
    for (edge_idx, e) in fc.edges.iter().enumerate() {
        if e.stroke == EdgeStroke::Invisible {
            continue;
        }
        let routed = &layout.edges[edge_idx];
        if routed.waypoints.len() < 2 {
            continue;
        }

        let mut pts = routed.waypoints.clone();
        if !routed.self_loop {
            let end_of = |ep: &Endpoint| -> EdgeEnd {
                match *ep {
                    Endpoint::Node(u) => {
                        let pos = layout.nodes[u];
                        let (w, h) = node_sizes[u];
                        EdgeEnd::Shape {
                            shape: fc.nodes[u].shape.unwrap_or(NodeShape::Rect),
                            cx: pos.cx,
                            cy: pos.cy,
                            w,
                            h,
                        }
                    }
                    Endpoint::Subgraph(sg) => {
                        let b = layout.subgraphs[sg];
                        EdgeEnd::Box {
                            x: b.x,
                            y: b.y,
                            w: b.width,
                            h: b.height,
                        }
                    }
                }
            };
            attach_edge_ends(
                &mut pts,
                routing,
                end_of(&e.from),
                end_of(&e.to),
                is_horizontal,
            );
        }

        let mut style = default_link_style.clone();
        if let Some(specific) = per_link_style.get(&edge_idx) {
            style.merge_from(specific);
        }

        let base_width = match e.stroke {
            EdgeStroke::Thick => EDGE_THICK_STROKE_WIDTH,
            EdgeStroke::Solid | EdgeStroke::Dotted => EDGE_STROKE_WIDTH,
            EdgeStroke::Invisible => 0.0,
        };
        let stroke_color = style.stroke.unwrap_or(palette.edge_stroke);
        let stroke_width = style.stroke_width.unwrap_or(base_width);
        let dash = style
            .stroke_dasharray
            .clone()
            .or_else(|| (e.stroke == EdgeStroke::Dotted).then(|| "5,4".to_string()));

        let from_u = match e.from {
            Endpoint::Node(u) => u,
            Endpoint::Subgraph(sg) => *sg_rep_node.get(&sg).unwrap_or(&0),
        };
        let to_u = match e.to {
            Endpoint::Node(v) => v,
            Endpoint::Subgraph(sg) => *sg_rep_node.get(&sg).unwrap_or(&0),
        };
        let edge_step = layout
            .ranks
            .get(from_u)
            .copied()
            .unwrap_or(0)
            .max(layout.ranks.get(to_u).copied().unwrap_or(0));
        let edge_ft = e
            .label
            .as_deref()
            .filter(|lbl| !lbl.is_empty())
            .map(|lbl| format_and_measure(lbl, font_family, edge_font_size));
        let edge_tip = edge_ft
            .as_ref()
            .map(plain_formatted_text)
            .filter(|s| !s.is_empty());

        let (d, mid, start_dir, end_dir) = build_routed_path(&pts, routing);
        let edge_group = ctx.open_group(&mut content_canvas, Some(edge_step), edge_tip.as_deref());
        content_canvas.raw_path(RawPath {
            d,
            fill: None,
            stroke: Some(stroke_color),
            stroke_width,
            stroke_dash_array: dash,
            stroke_linecap: Some("round"),
            stroke_linejoin: Some("round"),
            ..Default::default()
        });

        draw_edge_marker(
            &mut content_canvas,
            e.start_marker,
            pts[0],
            (-start_dir.0, -start_dir.1),
            stroke_color,
            palette.opaque_bg,
            stroke_width,
        );
        draw_edge_marker(
            &mut content_canvas,
            e.end_marker,
            *pts.last().unwrap(),
            end_dir,
            stroke_color,
            palette.opaque_bg,
            stroke_width,
        );
        ctx.close_group(&mut content_canvas, edge_group);

        if let Some(ft) = edge_ft {
            let txt_color = style.color.unwrap_or(palette.text_color);
            deferred_edge_labels.push((mid, ft, txt_color, edge_step, edge_tip));
        }
    }
    for (mid, ft, txt_color, edge_step, edge_tip) in deferred_edge_labels {
        let lbl_group = ctx.open_group(&mut content_canvas, Some(edge_step), edge_tip.as_deref());
        draw_edge_label(
            &mut content_canvas,
            mid,
            &ft,
            palette,
            txt_color,
            font_family,
            edge_font_size,
        );
        ctx.close_group(&mut content_canvas, lbl_group);
    }

    // 3. Nodes.
    for (u, n) in fc.nodes.iter().enumerate() {
        if n.id.starts_with("__sg_anchor_") {
            continue;
        }
        let mut style = StyleProps::default();
        for cls in &n.classes {
            if let Some(cls_style) = fc.class_defs.get(cls) {
                style.merge_from(cls_style);
            }
        }
        style.merge_from(&n.inline_style);

        let pos = layout.nodes[u];
        let (w, h) = node_sizes[u];
        let shape = n.shape.unwrap_or(NodeShape::Rect);
        let fill = style.fill.unwrap_or(palette.node_fill);
        let stroke = style.stroke.unwrap_or(palette.node_stroke);
        let stroke_w = style.stroke_width.unwrap_or(NODE_STROKE_WIDTH);
        let txt_color = style.color.unwrap_or(if style.fill.is_some() {
            palette.text_color
        } else {
            palette.node_text_color
        });

        let step = layout.ranks.get(u).copied().unwrap_or(0);
        let label_tip = plain_formatted_text(&node_labels[u]);
        let node_tip = if label_tip.is_empty() {
            n.id.as_str()
        } else {
            label_tip.as_str()
        };
        let item = ctx.begin_linked_item(
            &mut content_canvas,
            fc.links.get(&n.id),
            Some(step),
            Some(node_tip),
        );
        draw_node(
            &mut content_canvas,
            shape,
            pos.cx,
            pos.cy,
            w,
            h,
            fill,
            stroke,
            stroke_w,
            style.stroke_dasharray.clone(),
            txt_color,
            &node_labels[u],
            font_family,
            font_size,
        );
        ctx.end_linked_item(&mut content_canvas, item);
    }

    Ok((ctx.finish_canvas(canvas), out_w, out_h))
}
