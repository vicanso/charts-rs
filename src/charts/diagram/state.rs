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

//! State diagram intermediate representation and pure-SVG renderer.

use std::collections::{HashMap, HashSet};

use super::super::canvas::Canvas;
use super::super::color::Color;
use super::super::component::{Circle, Line, RawPath, Rect};
use super::super::error::{Error, Result};
use super::super::util::{Box as MarginBox, Point};
use super::draw::{
    EdgeEnd, EdgeMarker, NodeShape, attach_edge_ends, build_routed_path, clip_point_to_rect,
    clip_point_to_shape, draw_edge_label, draw_edge_marker, draw_node, draw_note_box,
};
use super::layout::{
    EdgeRouting, LayeredEdgeInput, LayeredGraph, LayeredNodeInput, LayeredSubgraphInput,
    LayoutDirection as Direction, NoteSide, SubgraphBox, sugiyama,
};
use super::style::{
    EDGE_STROKE_WIDTH, NODE_STROKE_WIDTH, SUBGRAPH_RADIUS, SUBGRAPH_STROKE_WIDTH, StyleProps,
    ensure_readable_text, resolve_style,
};
use super::text::{FormattedText, draw_multiline_text, format_and_measure};
use super::{ClickLink, DiagramRenderContext, compute_subgraph_steps, plain_formatted_text};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StateKind {
    Regular,
    Start,
    End,
    Choice,
    Fork,
    Join,
    Note,
}

#[derive(Clone, Debug)]
pub(crate) struct StateNode {
    pub(crate) id: String,
    pub(crate) label: Option<String>,
    pub(crate) descriptions: Vec<String>,
    pub(crate) kind: StateKind,
    pub(crate) subgraph: Option<usize>,
    pub(crate) attach_to: Option<(usize, NoteSide)>,
    pub(crate) attach_to_sg: Option<(usize, NoteSide)>,
    pub(crate) classes: Vec<String>,
    pub(crate) inline_style: StyleProps,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum StateEndpoint {
    Node(usize),
    Subgraph(usize),
}

#[derive(Clone, Debug)]
pub(crate) struct StateEdge {
    pub(crate) from: StateEndpoint,
    pub(crate) to: StateEndpoint,
    pub(crate) label: Option<String>,
    pub(crate) dashed: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct StateSubgraph {
    pub(crate) title: String,
    pub(crate) parent: Option<usize>,
    pub(crate) concurrent_region: bool,
    pub(crate) region_index: usize,
    pub(crate) inline_style: StyleProps,
}

#[derive(Debug)]
pub(crate) struct ParsedStateDiagram {
    pub(crate) title: Option<String>,
    pub(crate) direction: Direction,
    pub(crate) nodes: Vec<StateNode>,
    pub(crate) node_map: HashMap<String, usize>,
    pub(crate) edges: Vec<StateEdge>,
    pub(crate) subgraphs: Vec<StateSubgraph>,
    pub(crate) subgraph_map: HashMap<String, usize>,
    pub(crate) class_defs: HashMap<String, StyleProps>,
    pub(crate) region_starts: HashMap<Option<usize>, usize>,
    pub(crate) region_ends: HashMap<Option<usize>, usize>,
    pub(crate) links: HashMap<String, ClickLink>,
}

fn node_shape_for_state(kind: StateKind) -> NodeShape {
    match kind {
        StateKind::Start | StateKind::End => NodeShape::Circle,
        StateKind::Choice => NodeShape::Diamond,
        StateKind::Fork | StateKind::Join => NodeShape::Rect,
        StateKind::Note => NodeShape::Rect,
        StateKind::Regular => NodeShape::Rounded,
    }
}

fn in_subgraph_tree(
    subgraphs: &[StateSubgraph],
    mut node_sg: Option<usize>,
    target: usize,
) -> bool {
    let mut guard = 0;
    while let Some(idx) = node_sg {
        if idx == target {
            return true;
        }
        node_sg = subgraphs.get(idx).and_then(|s| s.parent);
        guard += 1;
        if guard > subgraphs.len() {
            break;
        }
    }
    false
}

fn pick_composite_note_anchor(
    st: &ParsedStateDiagram,
    sg_idx: usize,
    side: NoteSide,
) -> Option<usize> {
    let mut regions: Vec<(usize, usize)> = st
        .subgraphs
        .iter()
        .enumerate()
        .filter(|(_, s)| s.parent == Some(sg_idx) && s.concurrent_region)
        .map(|(i, s)| (s.region_index, i))
        .collect();
    regions.sort_by_key(|r| r.0);
    let preferred_scope = match side {
        NoteSide::Left => regions.first().map(|r| r.1).unwrap_or(sg_idx),
        NoteSide::Right => regions.last().map(|r| r.1).unwrap_or(sg_idx),
    };

    let collect = |scope: usize| -> Vec<usize> {
        st.nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| {
                n.kind != StateKind::Note && in_subgraph_tree(&st.subgraphs, n.subgraph, scope)
            })
            .map(|(u, _)| u)
            .collect()
    };
    let mut candidates = collect(preferred_scope);
    if candidates.is_empty() && preferred_scope != sg_idx {
        candidates = collect(sg_idx);
    }
    if candidates.is_empty() {
        return None;
    }
    let regular: Vec<usize> = candidates
        .iter()
        .copied()
        .filter(|&u| {
            let n = &st.nodes[u];
            !n.id.starts_with("__sg_anchor_")
                && !matches!(n.kind, StateKind::Start | StateKind::End)
        })
        .collect();
    let pool = if !regular.is_empty() {
        regular
    } else {
        let non_anchor: Vec<usize> = candidates
            .iter()
            .copied()
            .filter(|&u| !st.nodes[u].id.starts_with("__sg_anchor_"))
            .collect();
        if !non_anchor.is_empty() {
            non_anchor
        } else {
            candidates
        }
    };
    match side {
        NoteSide::Left => pool.first().copied(),
        NoteSide::Right => pool.last().copied(),
    }
}

fn pick_outer_member_on_side(
    st: &ParsedStateDiagram,
    layout: &super::layout::LayeredLayout,
    sg_idx: usize,
    side: NoteSide,
    is_horizontal: bool,
) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    let mut fallback: Option<(usize, f32)> = None;
    for (u, n) in st.nodes.iter().enumerate() {
        if n.kind == StateKind::Note || !in_subgraph_tree(&st.subgraphs, n.subgraph, sg_idx) {
            continue;
        }
        let p = layout.nodes[u];
        let coord = if is_horizontal { p.cy } else { p.cx };
        let better_than = |cur: f32, prev: f32| match side {
            NoteSide::Left => cur < prev,
            NoteSide::Right => cur > prev,
        };
        if fallback.is_none_or(|(_, prev)| better_than(coord, prev)) {
            fallback = Some((u, coord));
        }
        if !n.id.starts_with("__sg_anchor_")
            && best.is_none_or(|(_, prev)| better_than(coord, prev))
        {
            best = Some((u, coord));
        }
    }
    best.or(fallback).map(|(u, _)| u)
}

pub(crate) fn render(
    ctx: &DiagramRenderContext<'_>,
    st: &mut ParsedStateDiagram,
) -> Result<(Canvas, f32, f32)> {
    if st.nodes.is_empty() && st.subgraphs.is_empty() {
        return Err(Error::Params {
            message: "stateDiagram has no states".to_string(),
        });
    }

    // Add invisible anchors for any empty composite state so its container renders.
    for sg_idx in 0..st.subgraphs.len() {
        let has_member = st.nodes.iter().any(|n| n.subgraph == Some(sg_idx))
            || st.subgraphs.iter().any(|s| s.parent == Some(sg_idx));
        if !has_member {
            st.nodes.push(StateNode {
                id: format!("__sg_anchor_{sg_idx}"),
                label: Some(String::new()),
                descriptions: Vec::new(),
                kind: StateKind::Regular,
                subgraph: Some(sg_idx),
                attach_to: None,
                attach_to_sg: None,
                classes: Vec::new(),
                inline_style: StyleProps::default(),
            });
        }
    }

    // Anchor notes targeting composite states onto a representative member of that composite.
    let mut composite_note_anchors = Vec::new();
    for (u, n) in st.nodes.iter().enumerate() {
        if let Some((sg_idx, side)) = n.attach_to_sg
            && let Some(rep) = pick_composite_note_anchor(st, sg_idx, side)
        {
            composite_note_anchors.push((u, (rep, side)));
        }
    }
    for (u, anchor) in composite_note_anchors {
        st.nodes[u].attach_to = Some(anchor);
    }

    let palette = ctx.palette;
    let font_family = ctx.font_family;
    let font_size = 13.5_f32;
    let desc_font_size = 12.0_f32;
    let edge_font_size = 12.0_f32;
    let note_font_size = 12.0_f32;
    let sg_font_size = 12.0_f32;
    let is_horizontal = matches!(st.direction, Direction::LeftRight | Direction::RightLeft);

    struct MeasuredState {
        title: FormattedText,
        desc: Option<FormattedText>,
        header_h: f32,
        w: f32,
        h: f32,
        is_anchor: bool,
    }

    let mut measured = Vec::with_capacity(st.nodes.len());
    let mut layout_nodes = Vec::with_capacity(st.nodes.len());
    for n in &st.nodes {
        let is_anchor = n.id.starts_with("__sg_anchor_");
        let display = n.label.as_deref().unwrap_or(&n.id);
        let title_ft = format_and_measure(display, font_family, font_size);
        let desc_ft = (!n.descriptions.is_empty()).then(|| {
            let joined = n.descriptions.join("\n");
            format_and_measure(&joined, font_family, desc_font_size)
        });
        let (w, h, header_h) = if is_anchor {
            (40.0, 20.0, 20.0)
        } else {
            match n.kind {
                StateKind::Start => (18.0, 18.0, 18.0),
                StateKind::End => (24.0, 24.0, 24.0),
                StateKind::Choice => (28.0, 28.0, 28.0),
                StateKind::Fork | StateKind::Join => {
                    if is_horizontal {
                        (8.0, 66.0, 66.0)
                    } else {
                        (66.0, 8.0, 8.0)
                    }
                }
                StateKind::Note => {
                    let nft = format_and_measure(display, font_family, note_font_size);
                    (
                        (nft.width + 26.0).max(60.0),
                        (nft.height + 16.0).max(32.0),
                        0.0,
                    )
                }
                StateKind::Regular => {
                    if let Some(ref d) = desc_ft {
                        let hh = title_ft.height + 14.0;
                        let dh = d.height + 14.0;
                        let w = title_ft.width.max(d.width).max(52.0) + 28.0;
                        (w, hh + dh, hh)
                    } else {
                        let w = (title_ft.width + 28.0).max(68.0);
                        let h = (title_ft.height + 18.0).max(36.0);
                        (w, h, h)
                    }
                }
            }
        };
        let note_ft = if n.kind == StateKind::Note {
            format_and_measure(display, font_family, note_font_size)
        } else {
            title_ft
        };
        layout_nodes.push(LayeredNodeInput {
            width: w,
            height: h,
            subgraph: n.subgraph,
            attach_to: n.attach_to,
            center_port: is_anchor
                || matches!(
                    n.kind,
                    StateKind::Start | StateKind::End | StateKind::Choice
                ),
            diamond_ports: !is_anchor && n.kind == StateKind::Choice,
        });
        measured.push(MeasuredState {
            title: note_ft,
            desc: desc_ft,
            header_h,
            w,
            h,
            is_anchor,
        });
    }

    let mut sg_labels = Vec::with_capacity(st.subgraphs.len());
    let mut layout_subgraphs = Vec::with_capacity(st.subgraphs.len());
    for sg in &st.subgraphs {
        let ft = if sg.concurrent_region || sg.title.is_empty() {
            FormattedText {
                lines: vec![],
                width: 0.0,
                height: 0.0,
                line_height: 0.0,
            }
        } else {
            format_and_measure(&sg.title, font_family, sg_font_size)
        };
        layout_subgraphs.push(LayeredSubgraphInput {
            parent: sg.parent,
            title_width: ft.width,
            title_height: ft.height,
            concurrent_region: sg.concurrent_region,
            direction: None,
        });
        sg_labels.push(ft);
    }

    // Identify entry and exit layout representatives per composite subgraph so
    // transitions into/out of composite states preserve clean hierarchical ranking.
    let mut internal_in: HashSet<usize> = HashSet::new();
    let mut internal_out: HashSet<usize> = HashSet::new();
    for e in &st.edges {
        if let (StateEndpoint::Node(u), StateEndpoint::Node(v)) = (e.from, e.to) {
            for sg_idx in 0..st.subgraphs.len() {
                if in_subgraph_tree(&st.subgraphs, st.nodes[u].subgraph, sg_idx)
                    && in_subgraph_tree(&st.subgraphs, st.nodes[v].subgraph, sg_idx)
                {
                    internal_out.insert(u);
                    internal_in.insert(v);
                }
            }
        }
    }

    let mut sg_entries: Vec<Vec<usize>> = vec![Vec::new(); st.subgraphs.len()];
    let mut sg_exits: Vec<Vec<usize>> = vec![Vec::new(); st.subgraphs.len()];
    for sg_idx in 0..st.subgraphs.len() {
        let members: Vec<usize> = st
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| {
                n.kind != StateKind::Note && in_subgraph_tree(&st.subgraphs, n.subgraph, sg_idx)
            })
            .map(|(u, _)| u)
            .collect();
        let entries: Vec<usize> = members
            .iter()
            .copied()
            .filter(|u| !internal_in.contains(u))
            .collect();
        let exits: Vec<usize> = members
            .iter()
            .copied()
            .filter(|u| !internal_out.contains(u))
            .collect();
        sg_entries[sg_idx] = if entries.is_empty() {
            members.first().copied().into_iter().collect()
        } else {
            entries
        };
        sg_exits[sg_idx] = if exits.is_empty() {
            members.last().copied().into_iter().collect()
        } else {
            exits
        };
    }

    let mut layout_edges = Vec::with_capacity(st.edges.len() * 2);
    let mut edge_layout_slot = Vec::with_capacity(st.edges.len());
    for e in &st.edges {
        let from_list: Vec<usize> = match e.from {
            StateEndpoint::Node(u) => vec![u],
            StateEndpoint::Subgraph(sg) => sg_exits[sg].clone(),
        };
        let to_list: Vec<usize> = match e.to {
            StateEndpoint::Node(v) => vec![v],
            StateEndpoint::Subgraph(sg) => sg_entries[sg].clone(),
        };
        let primary_from = from_list.first().copied().unwrap_or(0);
        let primary_to = to_list.first().copied().unwrap_or(0);
        let slot = layout_edges.len();
        layout_edges.push(LayeredEdgeInput {
            from: primary_from,
            to: primary_to,
            has_label: e.label.as_ref().is_some_and(|l| !l.is_empty()),
            label_size: None,
            min_len: 1,
            hidden: false,
        });
        edge_layout_slot.push(slot);

        // Enforce topological ordering against every sibling region inside target/source composite.
        for &f in &from_list {
            for &t in &to_list {
                if f == primary_from && t == primary_to {
                    continue;
                }
                layout_edges.push(LayeredEdgeInput {
                    from: f,
                    to: t,
                    has_label: false,
                    label_size: None,
                    min_len: 1,
                    hidden: true,
                });
            }
        }
    }

    let mut graph = LayeredGraph {
        direction: st.direction,
        routing: EdgeRouting::Orthogonal,
        rank_sep_extra: 0.0,
        node_sep_extra: 0.0,
        nodes: layout_nodes,
        edges: layout_edges,
        subgraphs: layout_subgraphs,
        same_rank_groups: vec![],
    };
    let mut layout = sugiyama::layout(&graph);
    let mut relayout = false;
    for (u, n) in st.nodes.iter().enumerate() {
        let Some((sg_idx, side)) = n.attach_to_sg else {
            continue;
        };
        let Some(b) = layout.subgraphs.get(sg_idx).copied() else {
            continue;
        };
        if !b.visible {
            continue;
        }
        let np = layout.nodes[u];
        let inside_sg =
            np.cx >= b.x && np.cx <= b.x + b.width && np.cy >= b.y && np.cy <= b.y + b.height;
        if inside_sg
            && let Some(better) =
                pick_outer_member_on_side(st, &layout, sg_idx, side, is_horizontal)
            && graph.nodes[u].attach_to != Some((better, side))
        {
            graph.nodes[u].attach_to = Some((better, side));
            relayout = true;
        }
    }
    if relayout {
        layout = sugiyama::layout(&graph);
    }

    let title_text = ctx.resolve_title(st.title.as_deref());
    let header_h = ctx.compute_header_height(title_text.as_deref());
    let (content_w, center_shift) = ctx.compute_canvas_width(title_text.as_deref(), layout.width);
    let content_h =
        (layout.height + header_h + ctx.base.margin.top + ctx.base.margin.bottom).max(1.0);

    let (mut canvas, out_w, out_h) = ctx.create_scaled_canvas(content_w, content_h);
    ctx.paint_background(&mut canvas, content_w, content_h);
    ctx.draw_header(&mut canvas, title_text.as_deref(), content_w);

    let mut cc = canvas.child(MarginBox {
        left: ctx.base.margin.left + center_shift,
        top: ctx.base.margin.top + header_h,
        right: ctx.base.margin.right,
        bottom: ctx.base.margin.bottom,
    });

    // 1. Composite state containers (outer-to-inner; skip border rects on concurrent regions).
    let mut sg_depths: Vec<(usize, usize)> = (0..st.subgraphs.len())
        .map(|i| {
            let mut d = 0usize;
            let mut cur = st.subgraphs[i].parent;
            while let Some(p) = cur {
                d += 1;
                cur = st.subgraphs[p].parent;
            }
            (d, i)
        })
        .collect();
    sg_depths.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

    let sg_parents: Vec<Option<usize>> = st.subgraphs.iter().map(|s| s.parent).collect();
    let sg_steps = compute_subgraph_steps(
        st.subgraphs.len(),
        &layout.ranks,
        st.nodes.iter().map(|n| n.subgraph),
        &sg_parents,
    );

    for &(depth, sg_idx) in &sg_depths {
        let sg = &st.subgraphs[sg_idx];
        if sg.concurrent_region {
            continue;
        }
        let b = layout.subgraphs[sg_idx];
        if !b.visible {
            continue;
        }
        let title_ft = &sg_labels[sg_idx];
        let sg_tip = (!title_ft.lines.is_empty()).then(|| plain_formatted_text(title_ft));
        let sg_group = ctx.open_group(&mut cc, Some(sg_steps[sg_idx]), sg_tip.as_deref());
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

        cc.rect(Rect {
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
        let mut header_bottom = b.y;
        if !title_ft.lines.is_empty() {
            let hh = title_ft.height + 16.0;
            header_bottom = b.y + hh;
            draw_multiline_text(
                &mut cc,
                b.x + 10.0,
                b.y + hh * 0.5,
                title_ft,
                font_family,
                sg_font_size,
                text_color,
                "start",
                true,
            );
            cc.line(Line {
                color: Some(stroke),
                stroke_width: 1.0,
                left: b.x,
                top: header_bottom,
                right: b.x + b.width,
                bottom: header_bottom,
                ..Default::default()
            });
        }

        // Draw dashed dividers between adjacent concurrent regions inside this composite.
        let mut child_regions: Vec<(usize, SubgraphBox)> = st
            .subgraphs
            .iter()
            .enumerate()
            .filter(|(ci, cs)| {
                cs.parent == Some(sg_idx) && cs.concurrent_region && layout.subgraphs[*ci].visible
            })
            .map(|(ci, cs)| (cs.region_index, layout.subgraphs[ci]))
            .collect();
        child_regions.sort_by_key(|r| r.0);
        if child_regions.len() >= 2 {
            for pair in child_regions.windows(2) {
                let (_, rb1) = pair[0];
                let (_, rb2) = pair[1];
                if is_horizontal {
                    let div_y = (rb1.y + rb1.height + rb2.y) * 0.5;
                    cc.line(Line {
                        color: Some(stroke),
                        stroke_width: 1.2,
                        left: b.x + 2.0,
                        top: div_y,
                        right: b.x + b.width - 2.0,
                        bottom: div_y,
                        stroke_dash_array: Some("5,4".to_string()),
                        ..Default::default()
                    });
                } else {
                    let div_x = (rb1.x + rb1.width + rb2.x) * 0.5;
                    cc.line(Line {
                        color: Some(stroke),
                        stroke_width: 1.2,
                        left: div_x,
                        top: header_bottom + 2.0,
                        right: div_x,
                        bottom: b.y + b.height - 2.0,
                        stroke_dash_array: Some("5,4".to_string()),
                        ..Default::default()
                    });
                }
            }
        }
        ctx.close_group(&mut cc, sg_group);
    }

    // 2. Dashed connector lines from attached `note` boxes to their target states.
    for (u, n) in st.nodes.iter().enumerate() {
        if n.kind != StateKind::Note {
            continue;
        }
        let np = layout.nodes[u];
        let (nw, nh) = (measured[u].w, measured[u].h);
        let endpoints = if let Some((sg_idx, _)) = n.attach_to_sg
            && let Some(b) = layout.subgraphs.get(sg_idx)
            && b.visible
        {
            let b_cx = b.x + b.width * 0.5;
            let b_cy = b.y + b.height * 0.5;
            let clamp_y = np
                .cy
                .clamp(b.y + 8.0, (b.y + b.height - 8.0).max(b.y + 8.0));
            let clamp_x = np.cx.clamp(b.x + 8.0, (b.x + b.width - 8.0).max(b.x + 8.0));
            let p1 = if !is_horizontal && np.cx > b.x + b.width {
                Point::from((b.x + b.width, clamp_y))
            } else if !is_horizontal && np.cx < b.x {
                Point::from((b.x, clamp_y))
            } else if is_horizontal && np.cy > b.y + b.height {
                Point::from((clamp_x, b.y + b.height))
            } else if is_horizontal && np.cy < b.y {
                Point::from((clamp_x, b.y))
            } else {
                clip_point_to_rect(b_cx, b_cy, b.width, b.height, Point::from((np.cx, np.cy)))
            };
            let p0 = clip_point_to_rect(np.cx, np.cy, nw, nh, p1);
            Some((p0, p1))
        } else if let Some((target, _)) = n.attach_to {
            let tp = layout.nodes[target];
            let (tw, th) = (measured[target].w, measured[target].h);
            let p0 = clip_point_to_rect(np.cx, np.cy, nw, nh, Point::from((tp.cx, tp.cy)));
            let p1 = clip_point_to_shape(
                node_shape_for_state(st.nodes[target].kind),
                tp.cx,
                tp.cy,
                tw,
                th,
                Point::from((np.cx, np.cy)),
            );
            Some((p0, p1))
        } else {
            None
        };
        if let Some((p0, p1)) = endpoints {
            let note_step = layout.ranks.get(u).copied().unwrap_or(0);
            let conn_group = ctx.open_group(&mut cc, Some(note_step), None);
            cc.line(Line {
                color: Some(palette.note_stroke),
                stroke_width: 1.2,
                left: p0.x,
                top: p0.y,
                right: p1.x,
                bottom: p1.y,
                stroke_dash_array: Some("4,3".to_string()),
                ..Default::default()
            });
            ctx.close_group(&mut cc, conn_group);
        }
    }

    // 3. Transitions (pass 1: paths & markers; pass 2: labels).
    let mut deferred_edge_labels: Vec<(Point, FormattedText, usize, Option<String>)> = Vec::new();
    for (edge_idx, e) in st.edges.iter().enumerate() {
        let slot = edge_layout_slot[edge_idx];
        let routed = &layout.edges[slot];
        if routed.waypoints.len() < 2 {
            continue;
        }
        let le = &graph.edges[slot];
        let edge_step = layout
            .ranks
            .get(le.from)
            .copied()
            .unwrap_or(0)
            .max(layout.ranks.get(le.to).copied().unwrap_or(0));
        let edge_ft = e
            .label
            .as_deref()
            .filter(|lbl| !lbl.is_empty())
            .map(|lbl| format_and_measure(lbl, font_family, edge_font_size));
        let edge_tip = edge_ft
            .as_ref()
            .map(plain_formatted_text)
            .filter(|s| !s.is_empty());

        let mut pts = routed.waypoints.clone();
        if !routed.self_loop {
            let end_of = |ep: &StateEndpoint| -> EdgeEnd {
                match *ep {
                    StateEndpoint::Node(u) => {
                        let p = layout.nodes[u];
                        EdgeEnd::Shape {
                            shape: node_shape_for_state(st.nodes[u].kind),
                            cx: p.cx,
                            cy: p.cy,
                            w: measured[u].w,
                            h: measured[u].h,
                        }
                    }
                    StateEndpoint::Subgraph(sg) => {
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
                EdgeRouting::Orthogonal,
                end_of(&e.from),
                end_of(&e.to),
                is_horizontal,
            );
        }

        let (d, mid, _, end_dir) = build_routed_path(&pts, EdgeRouting::Orthogonal);
        let edge_group = ctx.open_group(&mut cc, Some(edge_step), edge_tip.as_deref());
        cc.raw_path(RawPath {
            d,
            fill: None,
            stroke: Some(palette.edge_stroke),
            stroke_width: EDGE_STROKE_WIDTH,
            stroke_dash_array: e.dashed.then(|| "5,4".to_string()),
            stroke_linecap: Some("round"),
            stroke_linejoin: Some("round"),
            ..Default::default()
        });
        draw_edge_marker(
            &mut cc,
            EdgeMarker::Arrow,
            *pts.last().unwrap(),
            end_dir,
            palette.edge_stroke,
            palette.opaque_bg,
            EDGE_STROKE_WIDTH,
        );
        ctx.close_group(&mut cc, edge_group);
        if let Some(ft) = edge_ft {
            deferred_edge_labels.push((mid, ft, edge_step, edge_tip));
        }
    }
    for (mid, ft, edge_step, edge_tip) in deferred_edge_labels {
        let lbl_group = ctx.open_group(&mut cc, Some(edge_step), edge_tip.as_deref());
        draw_edge_label(
            &mut cc,
            mid,
            &ft,
            palette,
            palette.text_color,
            font_family,
            edge_font_size,
        );
        ctx.close_group(&mut cc, lbl_group);
    }

    // 4. State nodes, pseudo-states, and note cards.
    for (u, n) in st.nodes.iter().enumerate() {
        let m = &measured[u];
        if m.is_anchor {
            continue;
        }
        let pos = layout.nodes[u];
        let eff_style = resolve_style(&n.classes, &n.inline_style, &st.class_defs);
        let fill = eff_style.fill.unwrap_or(palette.node_fill);
        let stroke = eff_style.stroke.unwrap_or(palette.node_stroke);
        let stroke_w = eff_style.stroke_width.unwrap_or(NODE_STROKE_WIDTH);
        let text_color = eff_style.color.unwrap_or(if eff_style.fill.is_some() {
            palette.text_color
        } else {
            palette.node_text_color
        });

        let step = layout.ranks.get(u).copied().unwrap_or(0);
        let node_tip = match n.kind {
            StateKind::Start | StateKind::End => "[*]".to_string(),
            StateKind::Choice | StateKind::Fork | StateKind::Join => n
                .label
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| n.id.clone()),
            StateKind::Note => plain_formatted_text(&m.title),
            StateKind::Regular => {
                let title_str = plain_formatted_text(&m.title);
                let base = if title_str.is_empty() {
                    n.id.clone()
                } else {
                    title_str
                };
                if let Some(ref desc) = m.desc {
                    let d = plain_formatted_text(desc);
                    if d.is_empty() {
                        base
                    } else {
                        format!("{base}: {d}")
                    }
                } else {
                    base
                }
            }
        };
        let item = ctx.begin_linked_item(&mut cc, st.links.get(&n.id), Some(step), Some(&node_tip));
        match n.kind {
            StateKind::Start => {
                cc.circle(Circle {
                    cx: pos.cx,
                    cy: pos.cy,
                    r: m.w * 0.5,
                    fill: Some(palette.text_color),
                    stroke_color: Some(palette.text_color),
                    stroke_width: 1.0,
                    ..Default::default()
                });
            }
            StateKind::End => {
                let outer_r = m.w * 0.5;
                cc.circle(Circle {
                    cx: pos.cx,
                    cy: pos.cy,
                    r: outer_r,
                    fill: Some(palette.opaque_bg),
                    stroke_color: Some(palette.text_color),
                    stroke_width: 1.8,
                    ..Default::default()
                });
                cc.circle(Circle {
                    cx: pos.cx,
                    cy: pos.cy,
                    r: (outer_r * 0.58).max(4.0),
                    fill: Some(palette.text_color),
                    stroke_color: None,
                    ..Default::default()
                });
            }
            StateKind::Choice => {
                let empty = FormattedText {
                    lines: vec![],
                    width: 0.0,
                    height: 0.0,
                    line_height: 0.0,
                };
                draw_node(
                    &mut cc,
                    NodeShape::Diamond,
                    pos.cx,
                    pos.cy,
                    m.w,
                    m.h,
                    fill,
                    stroke,
                    stroke_w,
                    eff_style.stroke_dasharray,
                    text_color,
                    &empty,
                    font_family,
                    font_size,
                );
            }
            StateKind::Fork | StateKind::Join => {
                cc.rect(Rect {
                    left: pos.cx - m.w * 0.5,
                    top: pos.cy - m.h * 0.5,
                    width: m.w,
                    height: m.h,
                    rx: Some(3.0),
                    ry: Some(3.0),
                    fill: Some(palette.text_color.into()),
                    color: None,
                    ..Default::default()
                });
            }
            StateKind::Note => {
                draw_note_box(
                    &mut cc,
                    pos.cx,
                    pos.cy,
                    m.w,
                    m.h,
                    &m.title,
                    palette,
                    font_family,
                    note_font_size,
                );
            }
            StateKind::Regular => {
                if let Some(ref desc) = m.desc {
                    let x = pos.cx - m.w * 0.5;
                    let y = pos.cy - m.h * 0.5;
                    cc.rect(Rect {
                        left: x,
                        top: y,
                        width: m.w,
                        height: m.h,
                        rx: Some(8.0),
                        ry: Some(8.0),
                        fill: Some(fill.into()),
                        color: None,
                        ..Default::default()
                    });
                    draw_multiline_text(
                        &mut cc,
                        pos.cx,
                        y + m.header_h * 0.5,
                        &m.title,
                        font_family,
                        font_size,
                        text_color,
                        "middle",
                        true,
                    );
                    cc.line(Line {
                        color: Some(stroke),
                        stroke_width: 1.0,
                        left: x,
                        top: y + m.header_h,
                        right: x + m.w,
                        bottom: y + m.header_h,
                        ..Default::default()
                    });
                    draw_multiline_text(
                        &mut cc,
                        pos.cx,
                        y + m.header_h + (m.h - m.header_h) * 0.5,
                        desc,
                        font_family,
                        desc_font_size,
                        text_color,
                        "middle",
                        false,
                    );
                    cc.rect(Rect {
                        left: x,
                        top: y,
                        width: m.w,
                        height: m.h,
                        rx: Some(8.0),
                        ry: Some(8.0),
                        fill: Some(Color::transparent().into()),
                        color: Some(stroke),
                        stroke_width: Some(stroke_w),
                        stroke_dash_array: eff_style.stroke_dasharray,
                        ..Default::default()
                    });
                } else {
                    draw_node(
                        &mut cc,
                        NodeShape::Rounded,
                        pos.cx,
                        pos.cy,
                        m.w,
                        m.h,
                        fill,
                        stroke,
                        stroke_w,
                        eff_style.stroke_dasharray,
                        text_color,
                        &m.title,
                        font_family,
                        font_size,
                    );
                }
            }
        }
        ctx.end_linked_item(&mut cc, item);
    }

    Ok((ctx.finish_canvas(canvas), out_w, out_h))
}
