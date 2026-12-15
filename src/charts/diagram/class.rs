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

//! UML class diagram intermediate representation and pure-SVG renderer.

use std::collections::HashMap;

use super::super::canvas::Canvas;
use super::super::color::Color;
use super::super::component::{Line, RawPath, Rect};
use super::super::error::{Error, Result};
use super::super::font::{measure_text_advance_family, measure_text_width_family};
use super::super::limits;
use super::super::util::{Box as MarginBox, Point};
use super::draw::{
    EdgeEnd, EdgeMarker, NodeShape, attach_edge_ends, build_routed_path, clip_point_to_rect,
    draw_cardinality_label, draw_edge_label, draw_edge_marker, draw_note_box,
};
use super::layout::{
    EdgeRouting, LayeredEdgeInput, LayeredGraph, LayeredNodeInput, LayeredSubgraphInput,
    LayoutDirection as Direction, NoteSide, sugiyama,
};
use super::style::{
    EDGE_STROKE_WIDTH, NODE_STROKE_WIDTH, SUBGRAPH_RADIUS, SUBGRAPH_STROKE_WIDTH, StyleProps,
    ensure_readable_text, mix_color, resolve_style,
};
use super::text::{
    FormattedText, draw_multiline_text, draw_multiline_text_styled, format_and_measure,
};
use super::{ClickLink, DiagramRenderContext, compute_subgraph_steps, plain_formatted_text};

#[derive(Clone, Debug)]
pub(crate) struct ClassMember {
    pub(crate) text: String,
    pub(crate) is_method: bool,
    pub(crate) is_abstract: bool,
    pub(crate) is_static: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct ClassNode {
    pub(crate) id: String,
    pub(crate) display_name: Option<String>,
    pub(crate) annotation: Option<String>,
    pub(crate) fields: Vec<ClassMember>,
    pub(crate) methods: Vec<ClassMember>,
    pub(crate) is_note: bool,
    pub(crate) note_text: Option<String>,
    pub(crate) subgraph: Option<usize>,
    pub(crate) attach_to: Option<(usize, NoteSide)>,
    pub(crate) classes: Vec<String>,
    pub(crate) inline_style: StyleProps,
}

#[derive(Clone, Debug)]
pub(crate) struct ClassRelation {
    pub(crate) from: usize,
    pub(crate) to: usize,
    pub(crate) start_marker: EdgeMarker,
    pub(crate) end_marker: EdgeMarker,
    pub(crate) dashed: bool,
    pub(crate) card_left: Option<String>,
    pub(crate) card_right: Option<String>,
    pub(crate) label: Option<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct ClassNamespace {
    pub(crate) title: String,
    pub(crate) parent: Option<usize>,
    pub(crate) inline_style: StyleProps,
}

#[derive(Debug)]
pub(crate) struct ParsedClassDiagram {
    pub(crate) title: Option<String>,
    pub(crate) direction: Direction,
    pub(crate) nodes: Vec<ClassNode>,
    pub(crate) node_map: HashMap<String, usize>,
    pub(crate) relations: Vec<ClassRelation>,
    pub(crate) namespaces: Vec<ClassNamespace>,
    pub(crate) namespace_map: HashMap<String, usize>,
    pub(crate) class_defs: HashMap<String, StyleProps>,
    pub(crate) links: HashMap<String, ClickLink>,
}

pub(crate) fn render(
    ctx: &DiagramRenderContext<'_>,
    cd: &mut ParsedClassDiagram,
) -> Result<(String, f32, f32)> {
    if cd.nodes.is_empty() && cd.namespaces.is_empty() {
        return Err(Error::Params {
            message: "classDiagram has no classes".to_string(),
        });
    }

    for ns_idx in 0..cd.namespaces.len() {
        let has_member = cd.nodes.iter().any(|n| n.subgraph == Some(ns_idx))
            || cd.namespaces.iter().any(|s| s.parent == Some(ns_idx));
        if !has_member {
            cd.nodes.push(ClassNode {
                id: format!("__ns_anchor_{ns_idx}"),
                display_name: None,
                annotation: None,
                fields: Vec::new(),
                methods: Vec::new(),
                is_note: false,
                note_text: None,
                subgraph: Some(ns_idx),
                attach_to: None,
                classes: Vec::new(),
                inline_style: StyleProps::default(),
            });
        }
    }

    let palette = ctx.palette;
    let font_family = ctx.font_family;
    let header_font_size = 13.5_f32;
    let ann_font_size = 11.5_f32;
    let member_font_size = 12.0_f32;
    let edge_font_size = 12.0_f32;
    let card_font_size = 11.0_f32;
    let note_font_size = 12.0_f32;
    let ns_font_size = 13.0_f32;
    let row_h = 20.0_f32;
    let pad_x = 14.0_f32;

    struct MeasuredClass {
        is_anchor: bool,
        w: f32,
        h: f32,
        header_h: f32,
        fields_h: f32,
        ann_ft: Option<FormattedText>,
        name_ft: FormattedText,
        note_ft: Option<FormattedText>,
    }

    let mut measured = Vec::with_capacity(cd.nodes.len());
    let mut layout_nodes = Vec::with_capacity(cd.nodes.len());

    for n in &cd.nodes {
        let is_anchor = n.id.starts_with("__ns_anchor_");
        if is_anchor {
            layout_nodes.push(LayeredNodeInput {
                width: 40.0,
                height: 20.0,
                subgraph: n.subgraph,
                attach_to: None,
                center_port: true,
                diamond_ports: false,
            });
            measured.push(MeasuredClass {
                is_anchor: true,
                w: 40.0,
                h: 20.0,
                header_h: 20.0,
                fields_h: 0.0,
                ann_ft: None,
                name_ft: format_and_measure("", font_family, header_font_size),
                note_ft: None,
            });
            continue;
        }
        if n.is_note {
            let nft = format_and_measure(
                n.note_text.as_deref().unwrap_or(""),
                font_family,
                note_font_size,
            );
            let w = (nft.width + 26.0).max(68.0);
            let h = (nft.height + 16.0).max(34.0);
            layout_nodes.push(LayeredNodeInput {
                width: w,
                height: h,
                subgraph: n.subgraph,
                attach_to: n.attach_to,
                center_port: false,
                diamond_ports: false,
            });
            measured.push(MeasuredClass {
                is_anchor: false,
                w,
                h,
                header_h: 0.0,
                fields_h: 0.0,
                ann_ft: None,
                name_ft: format_and_measure("", font_family, header_font_size),
                note_ft: Some(nft),
            });
            continue;
        }

        let display = n.display_name.as_deref().unwrap_or(&n.id);
        let name_ft = format_and_measure(display, font_family, header_font_size);
        let ann_ft = n
            .annotation
            .as_deref()
            .map(|a| format_and_measure(a, font_family, ann_font_size));

        let mut max_w = name_ft.width + pad_x * 2.0;
        if let Some(ref aft) = ann_ft {
            max_w = max_w.max(aft.width + pad_x * 2.0);
        }
        for m in n.fields.iter().chain(n.methods.iter()) {
            let mw = measure_text_width_family(font_family, member_font_size, &m.text)
                .map(|b| b.width())
                .unwrap_or_else(|_| m.text.chars().count() as f32 * member_font_size * 0.6);
            max_w = max_w.max(mw + pad_x * 2.0);
        }
        let w = max_w.max(108.0);

        let header_h = if let Some(ref aft) = ann_ft {
            aft.height + name_ft.height + 16.0
        } else {
            name_ft.height + 16.0
        };
        let fields_h = if n.fields.is_empty() {
            0.0
        } else {
            n.fields.len() as f32 * row_h + 10.0
        };
        let methods_h = if n.methods.is_empty() {
            0.0
        } else {
            n.methods.len() as f32 * row_h + 10.0
        };
        let h = header_h + fields_h + methods_h;

        layout_nodes.push(LayeredNodeInput {
            width: w,
            height: h,
            subgraph: n.subgraph,
            attach_to: None,
            center_port: false,
            diamond_ports: false,
        });
        measured.push(MeasuredClass {
            is_anchor: false,
            w,
            h,
            header_h,
            fields_h,
            ann_ft,
            name_ft,
            note_ft: None,
        });
    }

    let mut ns_labels = Vec::with_capacity(cd.namespaces.len());
    let mut layout_subgraphs = Vec::with_capacity(cd.namespaces.len());
    for ns in &cd.namespaces {
        let ft = format_and_measure(&ns.title, font_family, ns_font_size);
        layout_subgraphs.push(LayeredSubgraphInput {
            parent: ns.parent,
            title_width: ft.width,
            title_height: ft.height,
            concurrent_region: false,
            direction: None,
        });
        ns_labels.push(ft);
    }

    let layout_edges: Vec<LayeredEdgeInput> = cd
        .relations
        .iter()
        .map(|r| {
            let label_size = if r.from == r.to {
                r.label.as_deref().map(|lbl| {
                    let ft = format_and_measure(lbl, font_family, edge_font_size);
                    (ft.width + 14.0, ft.height + 5.0)
                })
            } else {
                None
            };
            LayeredEdgeInput {
                from: r.from,
                to: r.to,
                has_label: r.label.is_some() || r.card_left.is_some() || r.card_right.is_some(),
                label_size,
                min_len: 1,
                hidden: false,
            }
        })
        .collect();

    let is_horizontal = matches!(cd.direction, Direction::LeftRight | Direction::RightLeft);
    let mut loops_per_node = vec![0usize; cd.nodes.len()];
    for r in &cd.relations {
        if r.from == r.to {
            loops_per_node[r.from] += 1;
        }
    }
    let max_loops_per_node = loops_per_node.iter().copied().max().unwrap_or(0);

    let mut layout = sugiyama::layout(&LayeredGraph {
        direction: cd.direction,
        routing: EdgeRouting::Orthogonal,
        rank_sep_extra: 32.0,
        node_sep_extra: if is_horizontal && max_loops_per_node > 0 {
            28.0 + (max_loops_per_node.saturating_sub(1) as f32) * 30.0
        } else {
            0.0
        },
        nodes: layout_nodes,
        edges: layout_edges,
        subgraphs: layout_subgraphs,
        same_rank_groups: vec![],
    });

    // Prepare UML relations, routing LR/RL self-loops out of the TOP edge of the
    // class box (keeping them clear of outgoing LR parallel edges and any notes/nodes
    // above) and staggering stacked TB/BT self-loops.
    struct PreparedRelation<'a> {
        pts: Vec<Point>,
        start_marker: EdgeMarker,
        end_marker: EdgeMarker,
        dashed: bool,
        is_self_loop: bool,
        has_cards: bool,
        card_left: Option<&'a str>,
        card_right: Option<&'a str>,
        label_ft: Option<FormattedText>,
        step: usize,
        label_tip: Option<String>,
    }

    let mut prepared_rels: Vec<PreparedRelation<'_>> = Vec::with_capacity(cd.relations.len());
    let mut self_loop_seen = vec![0usize; cd.nodes.len()];
    let mut prev_top_loop_y: Vec<Option<f32>> = vec![None; cd.nodes.len()];
    let mut prev_right_loop_x: Vec<Option<f32>> = vec![None; cd.nodes.len()];
    let mut ns_top_required: Vec<Option<f32>> = vec![None; cd.namespaces.len()];

    for (rel_idx, r) in cd.relations.iter().enumerate() {
        let routed = &layout.edges[rel_idx];
        if routed.waypoints.len() < 2 {
            continue;
        }
        let label_ft = r
            .label
            .as_deref()
            .map(|lbl| format_and_measure(lbl, font_family, edge_font_size));

        let mut pts = routed.waypoints.clone();
        if routed.self_loop {
            let k = self_loop_seen[r.from];
            self_loop_seen[r.from] += 1;
            let p = layout.nodes[r.from];
            let m = &measured[r.from];
            let pill_w = label_ft.as_ref().map_or(0.0, |ft| ft.width + 14.0);
            let pill_h = label_ft.as_ref().map_or(0.0, |ft| ft.height + 5.0);

            if is_horizontal {
                let y0 = p.cy - m.h * 0.5;
                let max_dx = (m.w * 0.42).max(12.0);
                let dx = ((m.w * 0.22).clamp(16.0, 28.0) + k as f32 * 6.0).min(max_dx);
                let base_depth = if r.card_left.is_some() || r.card_right.is_some() {
                    38.0
                } else {
                    32.0
                };
                let mut y1 = y0 - base_depth;
                if let Some(prev_top) = prev_top_loop_y[r.from] {
                    y1 = y1.min(prev_top - pill_h * 0.5 - 16.0);
                }

                // Clear any sibling class or note sitting above the target box.
                for _ in 0..4 {
                    let loop_x0 = (p.cx - dx - 16.0).min(p.cx - pill_w * 0.5 - 4.0);
                    let loop_x1 = (p.cx + dx + 16.0).max(p.cx + pill_w * 0.5 + 4.0);
                    let loop_y0 = y1 - pill_h * 0.5 - 4.0;
                    let loop_y1 = y0 - 2.0;
                    let mut raise_to = y1;
                    for (u, om) in measured.iter().enumerate() {
                        if u == r.from || om.is_anchor {
                            continue;
                        }
                        let op = layout.nodes[u];
                        let ox0 = op.cx - om.w * 0.5 - 6.0;
                        let ox1 = op.cx + om.w * 0.5 + 6.0;
                        let oy0 = op.cy - om.h * 0.5 - 6.0;
                        let oy1 = op.cy + om.h * 0.5 + 6.0;
                        if loop_x1 > ox0 && loop_x0 < ox1 && loop_y1 > oy0 && loop_y0 < oy1 {
                            raise_to = raise_to.min(oy0 - pill_h * 0.5 - 10.0);
                        }
                    }
                    if raise_to >= y1 - 0.5 {
                        break;
                    }
                    y1 = raise_to;
                }

                let top_with_pill = y1 - pill_h * 0.5 - 4.0;
                prev_top_loop_y[r.from] = Some(y1 - pill_h * 0.5);
                if let Some(mut ns_cur) = cd.nodes[r.from].subgraph {
                    let mut guard = 0;
                    while guard <= cd.namespaces.len() {
                        let req = ns_top_required[ns_cur]
                            .map_or(top_with_pill, |prev| prev.min(top_with_pill));
                        ns_top_required[ns_cur] = Some(req);
                        if let Some(parent) = cd.namespaces[ns_cur].parent {
                            ns_cur = parent;
                            guard += 1;
                        } else {
                            break;
                        }
                    }
                }

                pts = vec![
                    Point::from((p.cx - dx, y0)),
                    Point::from((p.cx - dx, y1)),
                    Point::from((p.cx + dx, y1)),
                    Point::from((p.cx + dx, y0)),
                ];
            } else {
                if k > 0 {
                    let x0 = p.cx + m.w * 0.5;
                    let dy = (m.h * 0.25 + k as f32 * 6.0).min((m.h * 0.42).max(8.0));
                    let x1 = prev_right_loop_x[r.from].unwrap_or(x0 + 28.0) + 34.0;
                    pts = vec![
                        Point::from((x0, p.cy - dy)),
                        Point::from((x1, p.cy - dy)),
                        Point::from((x1, p.cy + dy)),
                        Point::from((x0, p.cy + dy)),
                    ];
                }
                prev_right_loop_x[r.from] = Some(pts[1].x + pill_w * 0.5);
            }
        } else {
            let end_of = |u: usize| -> EdgeEnd {
                let p = layout.nodes[u];
                EdgeEnd::Shape {
                    shape: NodeShape::Rect,
                    cx: p.cx,
                    cy: p.cy,
                    w: measured[u].w,
                    h: measured[u].h,
                }
            };
            attach_edge_ends(
                &mut pts,
                EdgeRouting::Orthogonal,
                end_of(r.from),
                end_of(r.to),
                is_horizontal,
            );
        }

        let step = layout
            .ranks
            .get(r.from)
            .copied()
            .unwrap_or(0)
            .max(layout.ranks.get(r.to).copied().unwrap_or(0));
        let label_tip = label_ft
            .as_ref()
            .map(plain_formatted_text)
            .filter(|s| !s.is_empty());

        prepared_rels.push(PreparedRelation {
            pts,
            start_marker: r.start_marker,
            end_marker: r.end_marker,
            dashed: r.dashed,
            is_self_loop: routed.self_loop,
            has_cards: r.card_left.is_some() || r.card_right.is_some(),
            card_left: r.card_left.as_deref(),
            card_right: r.card_right.as_deref(),
            label_ft,
            step,
            label_tip,
        });
    }

    // Expand enclosing namespace borders upward if a top self-loop intrudes on the
    // namespace header or top border.
    for ns_idx in 0..cd.namespaces.len() {
        if let Some(req_top) = ns_top_required[ns_idx]
            && layout.subgraphs[ns_idx].visible
        {
            let b = &mut layout.subgraphs[ns_idx];
            let title_pad = 10.0 + ns_labels[ns_idx].height + 8.0;
            let new_top = (req_top - title_pad).min(b.y);
            if new_top < b.y {
                b.height += b.y - new_top;
                b.y = new_top;
            }
        }
    }

    // Collect cardinality positions (for obstacle avoidance) and initial label mids.
    let mut deferred_cards: Vec<(Point, (f32, f32), &str, usize)> = Vec::new();
    let mut card_rects: Vec<(f32, f32, f32, f32)> = Vec::new();
    let mut deferred_labels: Vec<(usize, Point, FormattedText)> = Vec::new();

    for (prep_idx, pr) in prepared_rels.iter().enumerate() {
        let (_, mid, start_dir, end_dir) = build_routed_path(&pr.pts, EdgeRouting::Orthogonal);
        for (pt, dir, card_opt) in [
            (pr.pts[0], (-start_dir.0, -start_dir.1), pr.card_left),
            (*pr.pts.last().unwrap(), end_dir, pr.card_right),
        ] {
            if let Some(card) = card_opt {
                deferred_cards.push((pt, dir, card, pr.step));
                let len = dir.0.hypot(dir.1);
                if len >= 1e-4 {
                    let (ux, uy) = (dir.0 / len, dir.1 / len);
                    let (px, py) = (-uy, ux);
                    let pos =
                        Point::from((pt.x - ux * 24.0 + px * 13.0, pt.y - uy * 24.0 + py * 13.0));
                    let ft = format_and_measure(card, font_family, card_font_size);
                    card_rects.push((
                        pos.x - ft.width * 0.5 - 4.0,
                        pos.y - ft.height * 0.5 - 2.0,
                        pos.x + ft.width * 0.5 + 4.0,
                        pos.y + ft.height * 0.5 + 2.0,
                    ));
                }
            }
        }
        if let Some(ref ft) = pr.label_ft {
            deferred_labels.push((prep_idx, mid, ft.clone()));
        }
    }

    // De-collide overlapping edge label pills (e.g. parallel edges in TB or LR).
    let mut node_obstacles: Vec<(f32, f32, f32, f32)> = cd
        .nodes
        .iter()
        .enumerate()
        .filter(|(u, _)| !measured[*u].is_anchor)
        .map(|(u, _)| {
            let p = layout.nodes[u];
            let m = &measured[u];
            (
                p.cx - m.w * 0.5,
                p.cy - m.h * 0.5,
                p.cx + m.w * 0.5,
                p.cy + m.h * 0.5,
            )
        })
        .collect();
    node_obstacles.extend(card_rects);

    let mut resolved_labels = resolve_class_label_positions(
        &deferred_labels,
        &prepared_rels
            .iter()
            .map(|pr| (&pr.pts[..], pr.has_cards))
            .collect::<Vec<_>>(),
        &node_obstacles,
    );

    // Track true outer bounds across nodes, namespaces, self-loops, and final pills
    // so top self-loops or nudged pills never clip outside the canvas.
    let mut min_x = f32::MAX;
    let mut min_y = f32::MAX;
    let mut max_x = f32::MIN;
    let mut max_y = f32::MIN;
    for (u, m) in measured.iter().enumerate() {
        if m.is_anchor {
            continue;
        }
        let p = layout.nodes[u];
        min_x = min_x.min(p.cx - m.w * 0.5);
        min_y = min_y.min(p.cy - m.h * 0.5);
        max_x = max_x.max(p.cx + m.w * 0.5);
        max_y = max_y.max(p.cy + m.h * 0.5);
    }
    for b in &layout.subgraphs {
        if b.visible {
            min_x = min_x.min(b.x);
            min_y = min_y.min(b.y);
            max_x = max_x.max(b.x + b.width);
            max_y = max_y.max(b.y + b.height);
        }
    }
    for pr in &prepared_rels {
        if pr.is_self_loop {
            let pad_x = if is_horizontal { 24.0 } else { 12.0 };
            for pt in &pr.pts {
                min_x = min_x.min(pt.x - pad_x);
                min_y = min_y.min(pt.y - 12.0);
                max_x = max_x.max(pt.x + pad_x);
                max_y = max_y.max(pt.y + 12.0);
            }
        }
    }
    for (mid, ft) in &resolved_labels {
        let hw = ft.width * 0.5 + 7.0 + 8.0;
        let hh = ft.height * 0.5 + 2.5 + 8.0;
        min_x = min_x.min(mid.x - hw);
        min_y = min_y.min(mid.y - hh);
        max_x = max_x.max(mid.x + hw);
        max_y = max_y.max(mid.y + hh);
    }

    let shift_x = if min_x < 24.0 { 24.0 - min_x } else { 0.0 };
    let shift_y = if min_y < 24.0 { 24.0 - min_y } else { 0.0 };
    if shift_x > 0.0 || shift_y > 0.0 {
        for p in &mut layout.nodes {
            p.cx += shift_x;
            p.cy += shift_y;
        }
        for b in &mut layout.subgraphs {
            if b.visible {
                b.x += shift_x;
                b.y += shift_y;
            }
        }
        for pr in &mut prepared_rels {
            for pt in &mut pr.pts {
                pt.x += shift_x;
                pt.y += shift_y;
            }
        }
        for (pt, _, _, _) in &mut deferred_cards {
            pt.x += shift_x;
            pt.y += shift_y;
        }
        for (mid, _) in &mut resolved_labels {
            mid.x += shift_x;
            mid.y += shift_y;
        }
    }

    let layout_w = layout.width.max(max_x + shift_x + 24.0);
    let layout_h = layout.height.max(max_y + shift_y + 24.0);

    let title_text = ctx.resolve_title(cd.title.as_deref());
    let header_h = ctx.compute_header_height(title_text.as_deref());
    let (content_w, center_shift) = ctx.compute_canvas_width(title_text.as_deref(), layout_w);
    let content_h = (layout_h + header_h + ctx.base.margin.top + ctx.base.margin.bottom).max(1.0);

    let (mut canvas, out_w, out_h) = ctx.create_scaled_canvas(content_w, content_h);
    ctx.paint_background(&mut canvas, content_w, content_h);
    ctx.draw_header(&mut canvas, title_text.as_deref(), content_w);

    let mut cc = canvas.child(MarginBox {
        left: ctx.base.margin.left + center_shift,
        top: ctx.base.margin.top + header_h,
        right: ctx.base.margin.right,
        bottom: ctx.base.margin.bottom,
    });

    // 1. Namespaces.
    let ns_parents: Vec<Option<usize>> = cd.namespaces.iter().map(|s| s.parent).collect();
    let ns_steps = compute_subgraph_steps(
        cd.namespaces.len(),
        &layout.ranks,
        cd.nodes.iter().map(|n| n.subgraph),
        &ns_parents,
    );
    for (ns_idx, ns) in cd.namespaces.iter().enumerate() {
        let b = layout.subgraphs[ns_idx];
        if !b.visible {
            continue;
        }
        let title_ft = &ns_labels[ns_idx];
        let ns_tip = (!title_ft.lines.is_empty()).then(|| plain_formatted_text(title_ft));
        let ns_group = ctx.open_group(&mut cc, Some(ns_steps[ns_idx]), ns_tip.as_deref());
        let fill = ns
            .inline_style
            .fill
            .unwrap_or_else(|| palette.subgraph_fill(0));
        let stroke = ns.inline_style.stroke.unwrap_or(palette.subgraph_stroke);
        let stroke_w = ns
            .inline_style
            .stroke_width
            .unwrap_or(SUBGRAPH_STROKE_WIDTH);
        let text_color = ns.inline_style.color.unwrap_or_else(|| {
            if ns.inline_style.fill.is_some() || palette.subgraph_fill_override.is_some() {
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
            stroke_dash_array: ns.inline_style.stroke_dasharray.clone(),
            ..Default::default()
        });
        let title_ft = &ns_labels[ns_idx];
        draw_multiline_text(
            &mut cc,
            b.x + 10.0,
            b.y + 10.0 + title_ft.height * 0.5,
            title_ft,
            font_family,
            ns_font_size,
            text_color,
            "start",
            true,
        );
        ctx.close_group(&mut cc, ns_group);
    }

    // 2. Dashed note attachment connectors.
    for (u, n) in cd.nodes.iter().enumerate() {
        if n.is_note
            && let Some((target, _)) = n.attach_to
        {
            let np = layout.nodes[u];
            let tp = layout.nodes[target];
            let p0 = clip_point_to_rect(
                np.cx,
                np.cy,
                measured[u].w,
                measured[u].h,
                Point::from((tp.cx, tp.cy)),
            );
            let p1 = clip_point_to_rect(
                tp.cx,
                tp.cy,
                measured[target].w,
                measured[target].h,
                Point::from((np.cx, np.cy)),
            );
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

    // 3. UML relationships (pass 1: paths & markers; pass 2: cardinality & edge labels).
    for pr in &prepared_rels {
        let (d, _, start_dir, end_dir) = build_routed_path(&pr.pts, EdgeRouting::Orthogonal);
        let rel_group = ctx.open_group(&mut cc, Some(pr.step), pr.label_tip.as_deref());
        cc.raw_path(RawPath {
            d,
            fill: None,
            stroke: Some(palette.edge_stroke),
            stroke_width: EDGE_STROKE_WIDTH,
            stroke_dash_array: pr.dashed.then(|| "5,4".to_string()),
            stroke_linecap: Some("round"),
            stroke_linejoin: Some("round"),
            ..Default::default()
        });
        draw_edge_marker(
            &mut cc,
            pr.start_marker,
            pr.pts[0],
            (-start_dir.0, -start_dir.1),
            palette.edge_stroke,
            palette.opaque_bg,
            EDGE_STROKE_WIDTH,
        );
        draw_edge_marker(
            &mut cc,
            pr.end_marker,
            *pr.pts.last().unwrap(),
            end_dir,
            palette.edge_stroke,
            palette.opaque_bg,
            EDGE_STROKE_WIDTH,
        );
        ctx.close_group(&mut cc, rel_group);
    }
    for (pt, dir, card, step) in deferred_cards {
        let card_group = ctx.open_group(&mut cc, Some(step), None);
        draw_cardinality_label(
            &mut cc,
            pt,
            dir,
            card,
            palette,
            palette.text_color,
            font_family,
            card_font_size,
        );
        ctx.close_group(&mut cc, card_group);
    }
    for ((prep_idx, _, _), (mid, ft)) in deferred_labels.iter().zip(resolved_labels) {
        let pr = &prepared_rels[*prep_idx];
        let lbl_group = ctx.open_group(&mut cc, Some(pr.step), pr.label_tip.as_deref());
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

    // 4. Class boxes and Note cards.
    for (u, n) in cd.nodes.iter().enumerate() {
        let m = &measured[u];
        if m.is_anchor {
            continue;
        }
        let pos = layout.nodes[u];
        let step = layout.ranks.get(u).copied().unwrap_or(0);
        if let Some(ref nft) = m.note_ft {
            let note_tip = plain_formatted_text(nft);
            let note_group = ctx.open_group(&mut cc, Some(step), Some(&note_tip));
            draw_note_box(
                &mut cc,
                pos.cx,
                pos.cy,
                m.w,
                m.h,
                nft,
                palette,
                font_family,
                note_font_size,
            );
            ctx.close_group(&mut cc, note_group);
            continue;
        }

        let eff_style = resolve_style(&n.classes, &n.inline_style, &cd.class_defs);
        let fill = eff_style.fill.unwrap_or(palette.node_fill);
        let stroke = eff_style.stroke.unwrap_or(palette.node_stroke);
        let stroke_w = eff_style.stroke_width.unwrap_or(NODE_STROKE_WIDTH);
        let text_color = eff_style.color.unwrap_or(if eff_style.fill.is_some() {
            palette.text_color
        } else {
            palette.node_text_color
        });
        let header_fill = mix_color(fill, stroke, 0.14);

        let x = pos.cx - m.w * 0.5;
        let y = pos.cy - m.h * 0.5;
        let class_name = plain_formatted_text(&m.name_ft);
        let class_name = if class_name.is_empty() {
            n.id.clone()
        } else {
            class_name
        };
        let class_tip = if let Some(ref aft) = m.ann_ft {
            let ann = plain_formatted_text(aft);
            if ann.is_empty() {
                class_name
            } else {
                format!("{ann} {class_name}")
            }
        } else {
            class_name
        };
        let item =
            ctx.begin_linked_item(&mut cc, cd.links.get(&n.id), Some(step), Some(&class_tip));

        // Card body fill.
        cc.rect(Rect {
            left: x,
            top: y,
            width: m.w,
            height: m.h,
            rx: Some(4.0),
            ry: Some(4.0),
            fill: Some(fill.into()),
            color: None,
            ..Default::default()
        });

        // Header compartment shading.
        cc.rect(Rect {
            left: x,
            top: y,
            width: m.w,
            height: m.header_h,
            rx: Some(4.0),
            ry: Some(4.0),
            fill: Some(header_fill.into()),
            color: None,
            ..Default::default()
        });
        if !n.fields.is_empty() || !n.methods.is_empty() {
            cc.rect(Rect {
                left: x,
                top: y + m.header_h - 4.0,
                width: m.w,
                height: 4.0,
                fill: Some(header_fill.into()),
                color: None,
                ..Default::default()
            });
        }

        // Annotation + Class name.
        if let Some(ref aft) = m.ann_ft {
            let ann_color = mix_color(text_color, palette.accent, 0.35);
            draw_multiline_text(
                &mut cc,
                pos.cx,
                y + 7.0 + aft.height * 0.5,
                aft,
                font_family,
                ann_font_size,
                ann_color,
                "middle",
                false,
            );
            draw_multiline_text(
                &mut cc,
                pos.cx,
                y + 9.0 + aft.height + m.name_ft.height * 0.5,
                &m.name_ft,
                font_family,
                header_font_size,
                text_color,
                "middle",
                true,
            );
        } else {
            draw_multiline_text(
                &mut cc,
                pos.cx,
                y + m.header_h * 0.5,
                &m.name_ft,
                font_family,
                header_font_size,
                text_color,
                "middle",
                true,
            );
        }

        let draw_members = |cc: &mut Canvas, members: &[ClassMember], top_y: f32| {
            for (i, member) in members.iter().enumerate() {
                let cy = top_y + 5.0 + (i as f32 + 0.5) * row_h;
                let ft = format_and_measure(&member.text, font_family, member_font_size);
                draw_multiline_text_styled(
                    cc,
                    x + pad_x,
                    cy,
                    &ft,
                    font_family,
                    member_font_size,
                    text_color,
                    "start",
                    false,
                    member.is_abstract,
                );
                if member.is_static {
                    let measured_w = ft
                        .lines
                        .first()
                        .and_then(|l| {
                            measure_text_advance_family(font_family, member_font_size, &l.text).ok()
                        })
                        .unwrap_or(ft.width);
                    if measured_w > 0.0 {
                        let uy = cy + member_font_size * 0.48;
                        cc.line(Line {
                            color: Some(text_color),
                            stroke_width: 1.0,
                            left: x + pad_x,
                            top: uy,
                            right: x + pad_x + measured_w,
                            bottom: uy,
                            ..Default::default()
                        });
                    }
                }
            }
        };

        let mut cursor_y = y + m.header_h;
        if !n.fields.is_empty() {
            cc.line(Line {
                color: Some(stroke),
                stroke_width: 1.0,
                left: x,
                top: cursor_y,
                right: x + m.w,
                bottom: cursor_y,
                ..Default::default()
            });
            draw_members(&mut cc, &n.fields, cursor_y);
            cursor_y += m.fields_h;
        }
        if !n.methods.is_empty() {
            cc.line(Line {
                color: Some(stroke),
                stroke_width: 1.0,
                left: x,
                top: cursor_y,
                right: x + m.w,
                bottom: cursor_y,
                ..Default::default()
            });
            draw_members(&mut cc, &n.methods, cursor_y);
        }

        // Crisp outer card border drawn last (transparent fill avoids black SVG default).
        cc.rect(Rect {
            left: x,
            top: y,
            width: m.w,
            height: m.h,
            rx: Some(4.0),
            ry: Some(4.0),
            fill: Some(Color::transparent().into()),
            color: Some(stroke),
            stroke_width: Some(stroke_w),
            stroke_dash_array: eff_style.stroke_dasharray,
            ..Default::default()
        });
        ctx.end_linked_item(&mut cc, item);
    }

    let svg = ctx.finish_svg(&canvas)?;
    Ok((svg, out_w, out_h))
}

fn pill_aabb(cx: f32, cy: f32, ft: &FormattedText) -> (f32, f32, f32, f32) {
    let hw = ft.width * 0.5 + 7.0;
    let hh = ft.height * 0.5 + 2.5;
    (cx - hw, cy - hh, cx + hw, cy + hh)
}

fn aabb_overlap_padded(a: (f32, f32, f32, f32), b: (f32, f32, f32, f32), pad: f32) -> bool {
    a.2 + pad > b.0 && b.2 + pad > a.0 && a.3 + pad > b.1 && b.3 + pad > a.1
}

fn polyline_total_len(pts: &[Point]) -> f32 {
    pts.windows(2)
        .map(|w| (w[1].x - w[0].x).hypot(w[1].y - w[0].y))
        .sum()
}

fn point_and_tangent_at_arc(pts: &[Point], s: f32) -> (Point, (f32, f32)) {
    let total = polyline_total_len(pts);
    if pts.len() < 2 || total < 1e-4 {
        return (pts.first().copied().unwrap_or_default(), (1.0, 0.0));
    }
    let target = s.clamp(0.0, total);
    let mut acc = 0.0_f32;
    for w in pts.windows(2) {
        let dx = w[1].x - w[0].x;
        let dy = w[1].y - w[0].y;
        let seg = dx.hypot(dy);
        if seg < 1e-4 {
            continue;
        }
        if acc + seg >= target - 1e-4 {
            let t = ((target - acc) / seg).clamp(0.0, 1.0);
            return (
                Point::from((w[0].x + dx * t, w[0].y + dy * t)),
                (dx / seg, dy / seg),
            );
        }
        acc += seg;
    }
    let n = pts.len();
    let dx = pts[n - 1].x - pts[n - 2].x;
    let dy = pts[n - 1].y - pts[n - 2].y;
    let seg = dx.hypot(dy).max(1.0);
    (pts[n - 1], (dx / seg, dy / seg))
}

fn find_clear_pill_pos(
    orig_mid: Point,
    ft: &FormattedText,
    pts: &[Point],
    has_cards: bool,
    placed: &[(f32, f32, f32, f32)],
    obstacles: &[(f32, f32, f32, f32)],
    work_exhausted: &mut bool,
) -> Point {
    let total = polyline_total_len(pts);
    let (_, (tx0, ty0)) = point_and_tangent_at_arc(pts, total * 0.5);
    let vertical = ty0.abs() > tx0.abs();
    let pill_w = ft.width + 14.0;
    let pill_h = ft.height + 5.0;
    let along = tx0.abs() * pill_w + ty0.abs() * pill_h;
    let end_pad = (if has_cards { 26.0 } else { 13.0 }) + along * 0.5;
    let (perp_x, perp_y) = if vertical { (1.0, 0.0) } else { (0.0, 1.0) };

    let ds_opts: [f32; 11] = [
        0.0, -14.0, 14.0, -24.0, 24.0, -34.0, 34.0, -46.0, 46.0, -58.0, 58.0,
    ];
    let dp_opts: Vec<f32> = if !vertical {
        vec![0.0, -26.0, 26.0, -52.0, 52.0, -78.0, 78.0, -104.0, 104.0]
    } else {
        let half_step = pill_w * 0.5 + 18.0;
        let full_step = pill_w + 24.0;
        vec![
            0.0, -28.0, 28.0, -half_step, half_step, -full_step, full_step,
        ]
    };

    let mut candidates: Vec<(f32, Point)> = Vec::new();
    for &dp in &dp_opts {
        for &ds in &ds_opts {
            let base = if ds.abs() < 1e-3 {
                orig_mid
            } else {
                let s = if total > 2.0 * end_pad {
                    let s_cand = total * 0.5 + ds;
                    if s_cand < end_pad || s_cand > total - end_pad {
                        continue;
                    }
                    s_cand
                } else {
                    (total * 0.5 + ds).clamp(total * 0.15, total * 0.85)
                };
                point_and_tangent_at_arc(pts, s).0
            };
            let cand = Point::from((base.x + perp_x * dp, base.y + perp_y * dp));
            let score = dp.abs() * 1.4 + ds.abs() * 0.45;
            candidates.push((score, cand));
        }
    }
    candidates.sort_by(|a, b| a.0.total_cmp(&b.0));

    let mut best_pt = orig_mid;
    let mut best_cost = (usize::MAX, usize::MAX, f32::MAX);
    for (dist, cand) in candidates {
        if !limits::charge_work((placed.len() + obstacles.len()).max(1) as u64) {
            *work_exhausted = true;
            break;
        }
        let rect = pill_aabb(cand.x, cand.y, ft);
        let pill_hits = placed
            .iter()
            .filter(|&&r| aabb_overlap_padded(rect, r, 4.0))
            .count();
        let obs_hits = obstacles
            .iter()
            .filter(|&&r| aabb_overlap_padded(rect, r, 2.0))
            .count();
        if pill_hits == 0 && obs_hits == 0 {
            return cand;
        }
        let cost = (pill_hits, obs_hits, dist);
        if cost < best_cost {
            best_cost = cost;
            best_pt = cand;
        }
    }
    best_pt
}

fn resolve_class_label_positions(
    labels: &[(usize, Point, FormattedText)],
    rels: &[(&[Point], bool)],
    obstacles: &[(f32, f32, f32, f32)],
) -> Vec<(Point, FormattedText)> {
    if labels.is_empty() {
        return Vec::new();
    }

    let init_rects: Vec<(f32, f32, f32, f32)> = labels
        .iter()
        .map(|(_, mid, ft)| pill_aabb(mid.x, mid.y, ft))
        .collect();

    // Cluster labels whose initial pill rects collide (within 4px padding).
    let n = labels.len();
    let mut visited = vec![false; n];
    let mut clusters: Vec<Vec<usize>> = Vec::new();
    let mut work_exhausted = false;
    for start in 0..n {
        if work_exhausted {
            break;
        }
        if visited[start] {
            continue;
        }
        visited[start] = true;
        let mut stack = vec![start];
        let mut comp = Vec::new();
        while let Some(u) = stack.pop() {
            if !limits::charge_work(n.max(1) as u64) {
                work_exhausted = true;
                break;
            }
            comp.push(u);
            for v in 0..n {
                if !visited[v] && aabb_overlap_padded(init_rects[u], init_rects[v], 4.0) {
                    visited[v] = true;
                    stack.push(v);
                }
            }
        }
        if work_exhausted {
            break;
        }
        comp.sort_unstable();
        clusters.push(comp);
    }

    let mut placed: Vec<(f32, f32, f32, f32)> = Vec::with_capacity(n);
    let mut out_pts: Vec<Point> = labels.iter().map(|(_, mid, _)| *mid).collect();

    let all_clear = |cands: &[Point],
                     indices: &[usize],
                     placed: &[(f32, f32, f32, f32)],
                     exhausted: &mut bool|
     -> bool {
        let rects: Vec<(f32, f32, f32, f32)> = indices
            .iter()
            .zip(cands)
            .map(|(&idx, p)| pill_aabb(p.x, p.y, &labels[idx].2))
            .collect();
        for (a_i, &ra) in rects.iter().enumerate() {
            if !limits::charge_work((placed.len() + obstacles.len()).max(1) as u64) {
                *exhausted = true;
                return false;
            }
            if placed.iter().any(|&rb| aabb_overlap_padded(ra, rb, 4.0))
                || obstacles.iter().any(|&ob| aabb_overlap_padded(ra, ob, 2.0))
            {
                return false;
            }
            for &rb in &rects[a_i + 1..] {
                if aabb_overlap_padded(ra, rb, 4.0) {
                    return false;
                }
            }
        }
        true
    };

    'clusters: for mut comp in clusters {
        if work_exhausted {
            break 'clusters;
        }
        if comp.len() == 1 {
            if !limits::charge_work((placed.len() + obstacles.len()).max(1) as u64) {
                break 'clusters;
            }
            let i = comp[0];
            let r0 = init_rects[i];
            let pos = if !placed.iter().any(|&p| aabb_overlap_padded(r0, p, 4.0)) {
                labels[i].1
            } else {
                let (rel_idx, orig_mid, ref ft) = labels[i];
                let (pts, has_cards) = rels[rel_idx];
                find_clear_pill_pos(
                    orig_mid,
                    ft,
                    pts,
                    has_cards,
                    &placed,
                    obstacles,
                    &mut work_exhausted,
                )
            };
            out_pts[i] = pos;
            placed.push(pill_aabb(pos.x, pos.y, &labels[i].2));
            if work_exhausted {
                break 'clusters;
            }
            continue;
        }

        let (rel0, _, _) = labels[comp[0]];
        let pts0 = rels[rel0].0;
        let (_, (tx0, ty0)) = point_and_tangent_at_arc(pts0, polyline_total_len(pts0) * 0.5);
        let vertical = ty0.abs() > tx0.abs();

        comp.sort_by(|&a, &b| {
            let ma = labels[a].1;
            let mb = labels[b].1;
            if vertical {
                ma.x.total_cmp(&mb.x)
                    .then_with(|| ma.y.total_cmp(&mb.y))
                    .then(a.cmp(&b))
            } else {
                ma.y.total_cmp(&mb.y)
                    .then_with(|| ma.x.total_cmp(&mb.x))
                    .then(a.cmp(&b))
            }
        });

        let m = comp.len();
        let max_along = comp
            .iter()
            .map(|&idx| {
                let ft = &labels[idx].2;
                if vertical {
                    ft.height + 5.0
                } else {
                    ft.width + 14.0
                }
            })
            .fold(0.0_f32, f32::max);
        let max_perp = comp
            .iter()
            .map(|&idx| {
                let ft = &labels[idx].2;
                if vertical {
                    ft.width + 14.0
                } else {
                    ft.height + 5.0
                }
            })
            .fold(0.0_f32, f32::max);

        let mut committed = false;

        // Strategy 1: Symmetric stagger along each edge's tangent in screen order.
        let avg_along = comp
            .iter()
            .map(|&idx| {
                let mid = labels[idx].1;
                if vertical { mid.y } else { mid.x }
            })
            .sum::<f32>()
            / m as f32;
        for step in [max_along + 5.0, max_along + 3.5] {
            let mut cands = Vec::with_capacity(m);
            let mut fits_all = true;
            for (k, &idx) in comp.iter().enumerate() {
                let (rel_idx, orig_mid, ref ft) = labels[idx];
                let (pts, has_cards) = rels[rel_idx];
                let total = polyline_total_len(pts);
                let (_, (tx, ty)) = point_and_tangent_at_arc(pts, total * 0.5);
                let along_dir = if vertical { ty } else { tx };
                let end_pad = (if has_cards { 26.0 } else { 13.0 })
                    + (if vertical {
                        ft.height + 5.0
                    } else {
                        ft.width + 14.0
                    }) * 0.5;
                if along_dir.abs() < 0.7 || total <= 2.0 * end_pad {
                    fits_all = false;
                    break;
                }
                let target_coord = avg_along + (k as f32 - (m as f32 - 1.0) * 0.5) * step;
                let orig_coord = if vertical { orig_mid.y } else { orig_mid.x };
                let s = total * 0.5 + (target_coord - orig_coord) * along_dir.signum();
                if s < end_pad || s > total - end_pad {
                    fits_all = false;
                    break;
                }
                cands.push(point_and_tangent_at_arc(pts, s).0);
            }
            if fits_all && all_clear(&cands, &comp, &placed, &mut work_exhausted) {
                for (&idx, pos) in comp.iter().zip(cands) {
                    out_pts[idx] = pos;
                    placed.push(pill_aabb(pos.x, pos.y, &labels[idx].2));
                }
                committed = true;
                break;
            }
            if work_exhausted {
                break 'clusters;
            }
        }
        if committed {
            continue;
        }

        // Strategy 2: Symmetric perpendicular stagger for compact horizontal edges.
        if !vertical {
            let avg_y = comp.iter().map(|&idx| labels[idx].1.y).sum::<f32>() / m as f32;
            for step in [max_perp + 4.5, max_perp + 3.0] {
                let cands: Vec<Point> = comp
                    .iter()
                    .enumerate()
                    .map(|(k, &idx)| {
                        let y = avg_y + (k as f32 - (m as f32 - 1.0) * 0.5) * step;
                        Point::from((labels[idx].1.x, y))
                    })
                    .collect();
                if all_clear(&cands, &comp, &placed, &mut work_exhausted) {
                    for (&idx, pos) in comp.iter().zip(cands) {
                        out_pts[idx] = pos;
                        placed.push(pill_aabb(pos.x, pos.y, &labels[idx].2));
                    }
                    committed = true;
                    break;
                }
                if work_exhausted {
                    break 'clusters;
                }
            }
        }
        if committed {
            continue;
        }

        // Strategy 3: Greedy fallback with tangent + perpendicular search.
        for idx in comp {
            if work_exhausted {
                break 'clusters;
            }
            let (rel_idx, orig_mid, ref ft) = labels[idx];
            let (pts, has_cards) = rels[rel_idx];
            let pos = find_clear_pill_pos(
                orig_mid,
                ft,
                pts,
                has_cards,
                &placed,
                obstacles,
                &mut work_exhausted,
            );
            out_pts[idx] = pos;
            placed.push(pill_aabb(pos.x, pos.y, ft));
            if work_exhausted {
                break 'clusters;
            }
        }
    }

    labels
        .iter()
        .enumerate()
        .map(|(i, (_, _, ft))| (out_pts[i], ft.clone()))
        .collect()
}
