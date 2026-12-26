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

//! Entity-Relationship diagram intermediate representation and pure-SVG renderer.

use std::collections::HashMap;

use super::super::canvas::Canvas;
use super::super::color::Color;
#[cfg(feature = "dbml")]
use super::super::color::contrast_ratio;
use super::super::component::{Line, RawPath, Rect};
use super::super::error::{Error, Result};
use super::super::font::measure_text_width_family;
use super::super::util::Point;
use super::chrome::ItemInteraction;
use super::draw::{
    EdgeMarker, build_routed_path, draw_card_header_band, draw_edge_label, draw_edge_marker,
};
use super::layout::{
    EdgeRouting, LayeredEdgeInput, LayeredGraph, LayeredNodeInput, LayoutDirection, sugiyama,
};
use super::style::{
    EDGE_STROKE_WIDTH, NODE_STROKE_WIDTH, StyleProps, ensure_readable_text, mix_color,
    resolve_style, split_inline_classes, unquote_text,
};
use super::text::{FormattedLine, FormattedText, draw_multiline_text, format_and_measure};
use super::{DiagramRenderContext, FrameSpec, plain_formatted_text};

#[derive(Clone, Debug)]
pub(crate) struct ErAttr {
    pub(crate) attr_type: String,
    pub(crate) name: String,
    pub(crate) keys: Option<String>,
    pub(crate) comment: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum ErCardTint {
    #[default]
    None,
    #[cfg(feature = "dbml")]
    HeaderColor(Color),
    #[cfg(feature = "dbml")]
    EnumCard,
    #[cfg(feature = "dbml")]
    StickyNote,
}

#[derive(Clone, Debug)]
pub(crate) struct ErEntity {
    pub(crate) id: String,
    pub(crate) display_name: Option<String>,
    pub(crate) attrs: Vec<ErAttr>,
    pub(crate) classes: Vec<String>,
    #[cfg(feature = "dbml")]
    pub(crate) group_tints: Vec<usize>,
    pub(crate) card_tint: ErCardTint,
    pub(crate) inline_style: StyleProps,
    pub(crate) explicit_tooltip: Option<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct ErRelation {
    pub(crate) from: usize,
    pub(crate) to: usize,
    pub(crate) left_marker: EdgeMarker,
    pub(crate) right_marker: EdgeMarker,
    pub(crate) dashed: bool,
    pub(crate) label: Option<String>,
    pub(crate) stroke: Option<Color>,
    pub(crate) explicit_tooltip: Option<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct ParsedErDiagram {
    pub(crate) title: Option<String>,
    pub(crate) direction: LayoutDirection,
    pub(crate) entities: Vec<ErEntity>,
    pub(crate) entity_map: HashMap<String, usize>,
    pub(crate) relations: Vec<ErRelation>,
    pub(crate) class_defs: HashMap<String, StyleProps>,
    #[cfg(feature = "dbml")]
    pub(crate) group_tints: Vec<Option<Color>>,
    pub(crate) literal_text: bool,
}

impl ParsedErDiagram {
    pub(crate) fn new() -> Self {
        Self {
            title: None,
            direction: LayoutDirection::TopBottom,
            entities: Vec::new(),
            entity_map: HashMap::new(),
            relations: Vec::new(),
            class_defs: HashMap::new(),
            #[cfg(feature = "dbml")]
            group_tints: Vec::new(),
            literal_text: false,
        }
    }

    pub(crate) fn ensure_entity(&mut self, raw_tok: &str, display_opt: Option<String>) -> usize {
        let (clean, classes) = split_inline_classes(raw_tok);
        let id = unquote_text(clean);
        let idx = if let Some(&existing) = self.entity_map.get(&id) {
            existing
        } else {
            let new_idx = self.entities.len();
            self.entity_map.insert(id.clone(), new_idx);
            self.entities.push(ErEntity {
                id,
                display_name: None,
                attrs: Vec::new(),
                classes: Vec::new(),
                #[cfg(feature = "dbml")]
                group_tints: Vec::new(),
                card_tint: ErCardTint::None,
                inline_style: StyleProps::default(),
                explicit_tooltip: None,
            });
            new_idx
        };

        let ent = &mut self.entities[idx];
        if let Some(d) = display_opt {
            ent.display_name = Some(d);
        }
        for cls in classes {
            if !ent.classes.contains(&cls) {
                ent.classes.push(cls);
            }
        }
        idx
    }
}

fn measure_str_w(font_family: &str, font_size: f32, s: &str) -> f32 {
    if s.is_empty() {
        return 0.0;
    }
    measure_text_width_family(font_family, font_size, s)
        .map(|b| b.width())
        .unwrap_or_else(|_| s.chars().count() as f32 * font_size * 0.6)
}

fn measure_er_text(raw: &str, font_family: &str, font_size: f32, literal: bool) -> FormattedText {
    if !literal {
        return format_and_measure(raw, font_family, font_size);
    }
    let line_height = (font_size * 1.35).ceil();
    if raw.is_empty() {
        return FormattedText {
            lines: Vec::new(),
            width: 0.0,
            height: 0.0,
            line_height,
        };
    }
    FormattedText {
        lines: vec![FormattedLine {
            text: raw.to_string(),
            bold: false,
            italic: false,
            spans: Vec::new(),
        }],
        width: measure_str_w(font_family, font_size, raw),
        height: line_height,
        line_height,
    }
}

pub(crate) fn render(
    ctx: &DiagramRenderContext<'_>,
    er: &ParsedErDiagram,
) -> Result<(Canvas, f32, f32)> {
    if er.entities.is_empty() {
        return Err(Error::Params {
            message: "erDiagram has no entities".to_string(),
        });
    }

    let palette = &ctx.palette;
    let font_family = ctx.font_family();
    let title_font_size = 13.5_f32;
    let attr_font_size = 11.5_f32;
    let key_font_size = 10.0_f32;
    let edge_font_size = 12.0_f32;
    let header_h = 30.0_f32;
    let row_h = 24.0_f32;
    let pad_x = 12.0_f32;
    let col_gap = 12.0_f32;

    struct MeasuredEntity {
        title_ft: FormattedText,
        w: f32,
        h: f32,
        type_col_w: f32,
        name_col_w: f32,
        key_col_w: f32,
    }

    let mut measured = Vec::with_capacity(er.entities.len());
    let mut layout_nodes = Vec::with_capacity(er.entities.len());

    for ent in &er.entities {
        let display = ent.display_name.as_deref().unwrap_or(&ent.id);
        let title_ft = measure_er_text(display, font_family, title_font_size, er.literal_text);

        if ent.attrs.is_empty() {
            let w = (title_ft.width + 32.0).max(98.0);
            let h = 40.0_f32;
            layout_nodes.push(LayeredNodeInput {
                width: w,
                height: h,
                subgraph: None,
                attach_to: None,
                center_port: false,
                diamond_ports: false,
            });
            measured.push(MeasuredEntity {
                title_ft,
                w,
                h,
                type_col_w: 0.0,
                name_col_w: 0.0,
                key_col_w: 0.0,
            });
            continue;
        }

        let mut max_type_w = 0.0_f32;
        let mut max_name_w = 0.0_f32;
        let mut max_key_w = 0.0_f32;
        let mut max_comment_w = 0.0_f32;

        for a in &ent.attrs {
            max_type_w = max_type_w.max(measure_str_w(font_family, attr_font_size, &a.attr_type));
            max_name_w = max_name_w.max(measure_str_w(font_family, attr_font_size, &a.name));
            if let Some(ref k) = a.keys {
                let kw = measure_str_w(font_family, key_font_size, k) + 12.0;
                max_key_w = max_key_w.max(kw);
            }
            if let Some(ref c) = a.comment {
                let cw = measure_str_w(font_family, attr_font_size, c);
                max_comment_w = max_comment_w.max(cw);
            }
        }

        let mut cols_w = max_type_w + col_gap + max_name_w;
        if max_key_w > 0.0 {
            cols_w += col_gap + max_key_w;
        }
        if max_comment_w > 0.0 {
            cols_w += col_gap + max_comment_w;
        }
        let w = (cols_w + pad_x * 2.0).max(title_ft.width + 28.0).max(120.0);
        let h = header_h + ent.attrs.len() as f32 * row_h;

        layout_nodes.push(LayeredNodeInput {
            width: w,
            height: h,
            subgraph: None,
            attach_to: None,
            center_port: false,
            diamond_ports: false,
        });
        measured.push(MeasuredEntity {
            title_ft,
            w,
            h,
            type_col_w: max_type_w,
            name_col_w: max_name_w,
            key_col_w: max_key_w,
        });
    }

    let layout_edges: Vec<LayeredEdgeInput> = er
        .relations
        .iter()
        .map(|r| LayeredEdgeInput {
            from: r.from,
            to: r.to,
            has_label: r.label.is_some(),
            label_size: None,
            min_len: 1,
            hidden: false,
        })
        .collect();

    let is_horizontal = matches!(
        er.direction,
        LayoutDirection::LeftRight | LayoutDirection::RightLeft
    );
    let has_self_loop = er.relations.iter().any(|r| r.from == r.to);
    // Account for self-loop clearance (loop depth + label pill): bottom-mounted
    // for LR/RL, right-mounted for TB/BT.
    let self_loop_depth = |lbl: Option<&str>, k: usize| -> f32 {
        let lbl_w = lbl
            .map(|l| measure_er_text(l, font_family, edge_font_size, er.literal_text).width)
            .unwrap_or(0.0);
        44.0_f32.max(lbl_w * 0.5 + 26.0) + k as f32 * 36.0
    };
    let mut tb_self_loop_sep = 0.0_f32;
    if !is_horizontal && has_self_loop {
        let mut tb_self_loop_counts = vec![0usize; er.entities.len()];
        for r in &er.relations {
            if r.from == r.to {
                let k = tb_self_loop_counts[r.from];
                tb_self_loop_counts[r.from] += 1;
                let lbl_w = r
                    .label
                    .as_deref()
                    .map(|l| measure_er_text(l, font_family, edge_font_size, er.literal_text).width)
                    .unwrap_or(0.0);
                let depth = self_loop_depth(r.label.as_deref(), k);
                tb_self_loop_sep = tb_self_loop_sep.max((depth + lbl_w * 0.5 + 20.0).max(64.0));
            }
        }
    }
    let layout = sugiyama::layout(&LayeredGraph {
        direction: er.direction,
        routing: EdgeRouting::Orthogonal,
        rank_sep_extra: if is_horizontal { 48.0 } else { 24.0 },
        node_sep_extra: if is_horizontal {
            24.0
        } else if has_self_loop {
            tb_self_loop_sep
        } else {
            0.0
        },
        nodes: layout_nodes,
        edges: layout_edges,
        subgraphs: vec![],
        same_rank_groups: vec![],
    });

    let mut layout_w = layout.width;
    let mut layout_h = layout.height;
    let mut self_loop_total = vec![0usize; er.entities.len()];
    for r in &er.relations {
        if r.from == r.to {
            let k = self_loop_total[r.from];
            self_loop_total[r.from] += 1;
            let p = layout.nodes[r.from];
            let m = &measured[r.from];
            if is_horizontal {
                let loop_bottom = p.cy + m.h * 0.5 + 44.0 + k as f32 * 36.0 + 28.0;
                layout_h = layout_h.max(loop_bottom);
            } else {
                let lbl_w = r
                    .label
                    .as_deref()
                    .map(|lbl| {
                        measure_er_text(lbl, font_family, edge_font_size, er.literal_text).width
                    })
                    .unwrap_or(0.0);
                let depth = self_loop_depth(r.label.as_deref(), k);
                let loop_right = p.cx + m.w * 0.5 + depth + lbl_w * 0.5 + 16.0;
                layout_w = layout_w.max(loop_right);
            }
        }
    }

    let framed = ctx.frame(FrameSpec::engine(layout_w, layout_h, er.title.as_deref()));
    let mut cc = framed.child(ctx.base(), 0.0, 0.0);

    // 1. Relationship lines and Crow's Foot markers (pass 1: paths & markers; pass 2: labels).
    let mut deferred_labels = Vec::new();
    let mut self_loop_seen = vec![0usize; er.entities.len()];
    for (idx, r) in er.relations.iter().enumerate() {
        let routed = &layout.edges[idx];
        if routed.waypoints.len() < 2 {
            continue;
        }
        let mut pts = routed.waypoints.clone();
        if routed.self_loop {
            let k = self_loop_seen[r.from];
            self_loop_seen[r.from] += 1;
            let p = layout.nodes[r.from];
            let m = &measured[r.from];
            if is_horizontal {
                // Route LR/RL self-loops perpendicularly out of the bottom edge so
                // both Crow's Foot cardinality markers sit fully outside the box.
                let dx = (m.w * 0.25).clamp(22.0, 34.0);
                let bottom = p.cy + m.h * 0.5;
                let loop_y = bottom + 44.0 + k as f32 * 36.0;
                pts = vec![
                    Point::from((p.cx - dx, bottom)),
                    Point::from((p.cx - dx, loop_y)),
                    Point::from((p.cx + dx, loop_y)),
                    Point::from((p.cx + dx, bottom)),
                ];
            } else {
                // In TB/BT, child edges exit from top/bottom; route self-loops out
                // of the right edge so the loop and label stay clear of child edges.
                let dy = (m.h * 0.25).clamp(10.0, 26.0);
                let right = p.cx + m.w * 0.5;
                let loop_x = right + self_loop_depth(r.label.as_deref(), k);
                pts = vec![
                    Point::from((right, p.cy - dy)),
                    Point::from((loop_x, p.cy - dy)),
                    Point::from((loop_x, p.cy + dy)),
                    Point::from((right, p.cy + dy)),
                ];
            }
        }

        let step = layout
            .ranks
            .get(r.from)
            .copied()
            .unwrap_or(0)
            .max(layout.ranks.get(r.to).copied().unwrap_or(0));
        let edge_ft = r
            .label
            .as_deref()
            .filter(|lbl| !lbl.is_empty())
            .map(|lbl| measure_er_text(lbl, font_family, edge_font_size, er.literal_text));
        let edge_tip = edge_ft
            .as_ref()
            .map(plain_formatted_text)
            .filter(|s| !s.is_empty());

        let rel_stroke = r.stroke.unwrap_or(palette.edge_stroke);
        let (d, mid, start_dir, end_dir) = build_routed_path(&pts, EdgeRouting::Orthogonal);
        ctx.chrome.with_item(
            &mut cc,
            ItemInteraction {
                step: Some(step),
                explicit_tooltip: r.explicit_tooltip.as_deref(),
                fallback_tooltip: r
                    .explicit_tooltip
                    .is_none()
                    .then_some(edge_tip.as_deref())
                    .flatten(),
                ..Default::default()
            },
            |cc, _| {
                cc.raw_path(RawPath {
                    d,
                    fill: None,
                    stroke: Some(rel_stroke),
                    stroke_width: EDGE_STROKE_WIDTH,
                    stroke_dash_array: r.dashed.then(|| "5,4".to_string()),
                    stroke_linecap: Some("round"),
                    stroke_linejoin: Some("round"),
                    ..Default::default()
                });
                draw_edge_marker(
                    cc,
                    r.left_marker,
                    pts[0],
                    (-start_dir.0, -start_dir.1),
                    rel_stroke,
                    palette.opaque_bg,
                    EDGE_STROKE_WIDTH,
                );
                draw_edge_marker(
                    cc,
                    r.right_marker,
                    *pts.last().unwrap(),
                    end_dir,
                    rel_stroke,
                    palette.opaque_bg,
                    EDGE_STROKE_WIDTH,
                );
            },
        );
        if let Some(ft) = edge_ft {
            deferred_labels.push((mid, ft, step, edge_tip));
        }
    }
    for (mid, ft, step, edge_tip) in deferred_labels {
        ctx.chrome.with_item(
            &mut cc,
            ItemInteraction {
                step: Some(step),
                fallback_tooltip: edge_tip.as_deref(),
                ..Default::default()
            },
            |cc, _| {
                draw_edge_label(
                    cc,
                    mid,
                    &ft,
                    palette,
                    palette.text_color,
                    font_family,
                    edge_font_size,
                );
            },
        );
    }

    // 2. Entity cards and multi-column aligned attribute tables.
    #[cfg(feature = "dbml")]
    let accent_series: Vec<Color> = ctx
        .theme()
        .series
        .colors
        .iter()
        .copied()
        .filter(|c| !c.is_transparent() && !c.is_zero())
        .collect();
    for (u, ent) in er.entities.iter().enumerate() {
        let m = &measured[u];
        let pos = layout.nodes[u];
        let mut eff_style = resolve_style(&ent.classes, &StyleProps::default(), &er.class_defs);
        #[cfg(feature = "dbml")]
        for &g_idx in &ent.group_tints {
            let explicit = er.group_tints.get(g_idx).copied().flatten();
            let group_color = explicit.or_else(|| {
                (!accent_series.is_empty()).then(|| accent_series[g_idx % accent_series.len()])
            });
            if let Some(c) = group_color {
                let stroke = mix_color(
                    palette.node_stroke,
                    c,
                    if explicit.is_some() { 0.85 } else { 0.50 },
                );
                let fill = mix_color(
                    palette.opaque_bg,
                    c,
                    if palette.is_light { 0.06 } else { 0.11 },
                );
                eff_style.merge_from(&StyleProps {
                    fill: Some(fill),
                    stroke: Some(stroke),
                    ..Default::default()
                });
            }
        }
        match ent.card_tint {
            ErCardTint::None => {}
            #[cfg(feature = "dbml")]
            ErCardTint::HeaderColor(hc) => {
                let stroke = if contrast_ratio(hc.with_alpha(255), palette.opaque_bg) >= 1.4 {
                    hc
                } else {
                    mix_color(hc, palette.node_stroke, 0.45)
                };
                let fill = mix_color(
                    palette.opaque_bg,
                    hc,
                    if palette.is_light { 0.11 } else { 0.18 },
                );
                eff_style.merge_from(&StyleProps {
                    fill: Some(fill),
                    stroke: Some(stroke),
                    ..Default::default()
                });
            }
            #[cfg(feature = "dbml")]
            ErCardTint::EnumCard => {
                eff_style.merge_from(&StyleProps {
                    fill: Some(mix_color(
                        palette.opaque_bg,
                        palette.header_fill,
                        if palette.is_light { 0.35 } else { 0.30 },
                    )),
                    stroke: Some(mix_color(palette.node_stroke, palette.muted_text, 0.35)),
                    stroke_dasharray: Some("4,2".to_string()),
                    ..Default::default()
                });
            }
            #[cfg(feature = "dbml")]
            ErCardTint::StickyNote => {
                eff_style.merge_from(&StyleProps {
                    fill: Some(palette.note_fill),
                    stroke: Some(palette.note_stroke),
                    color: Some(palette.note_text_color),
                    ..Default::default()
                });
            }
        }
        eff_style.merge_from(&ent.inline_style);
        let base_fill = eff_style.fill.unwrap_or(palette.opaque_bg);
        let stroke = eff_style.stroke.unwrap_or(palette.node_stroke);
        let stroke_w = eff_style.stroke_width.unwrap_or(NODE_STROKE_WIDTH);
        let text_color = eff_style.color.unwrap_or(palette.text_color);

        let x = pos.cx - m.w * 0.5;
        let y = pos.cy - m.h * 0.5;
        let step = layout.ranks.get(u).copied().unwrap_or(0);
        let title_plain = plain_formatted_text(&m.title_ft);
        let ent_tip = if title_plain.is_empty() {
            ent.id.as_str()
        } else {
            title_plain.as_str()
        };
        ctx.chrome.with_item(
            &mut cc,
            ItemInteraction {
                step: Some(step),
                explicit_tooltip: ent.explicit_tooltip.as_deref(),
                fallback_tooltip: Some(ent_tip),
                ..Default::default()
            },
            |cc, _| {
                if ent.attrs.is_empty() {
                    let card_fill = eff_style.fill.unwrap_or(palette.node_fill);
                    let card_text_color = eff_style.color.unwrap_or_else(|| {
                        if eff_style.fill.is_some() {
                            ensure_readable_text(card_fill, text_color)
                        } else {
                            palette.node_text_color
                        }
                    });
                    cc.rect(Rect {
                        left: x,
                        top: y,
                        width: m.w,
                        height: m.h,
                        rx: Some(5.0),
                        ry: Some(5.0),
                        fill: Some(card_fill.into()),
                        color: Some(stroke),
                        stroke_width: Some(stroke_w),
                        stroke_dash_array: eff_style.stroke_dasharray,
                        ..Default::default()
                    });
                    draw_multiline_text(
                        cc,
                        pos.cx,
                        pos.cy,
                        &m.title_ft,
                        font_family,
                        title_font_size,
                        card_text_color,
                        "middle",
                        true,
                    );
                    return;
                }

                let header_fill = eff_style
                    .fill
                    .map_or(palette.header_fill, |f| mix_color(f, stroke, 0.16));
                let header_text_color = if eff_style.color.is_none() {
                    ensure_readable_text(header_fill, text_color)
                } else {
                    text_color
                };
                let zebra_fill = mix_color(
                    base_fill,
                    stroke,
                    if palette.is_light { 0.05 } else { 0.09 },
                );
                let sep_color = mix_color(stroke, base_fill, 0.55);
                let muted_color = eff_style
                    .color
                    .map_or(palette.muted_text, |c| mix_color(c, base_fill, 0.32));
                let badge_fill = mix_color(
                    base_fill,
                    palette.accent,
                    if palette.is_light { 0.16 } else { 0.28 },
                );

                // Card base background.
                cc.rect(Rect {
                    left: x,
                    top: y,
                    width: m.w,
                    height: m.h,
                    rx: Some(5.0),
                    ry: Some(5.0),
                    fill: Some(base_fill.into()),
                    color: None,
                    ..Default::default()
                });

                // Header fill band with square bottom edges.
                draw_card_header_band(cc, x, y, m.w, header_h, 5.0, header_fill, true);
                draw_multiline_text(
                    cc,
                    pos.cx,
                    y + header_h * 0.5,
                    &m.title_ft,
                    font_family,
                    title_font_size,
                    header_text_color,
                    "middle",
                    true,
                );

                let x_type = x + pad_x;
                let x_name = x_type + m.type_col_w + col_gap;
                let x_key = x_name + m.name_col_w + col_gap;
                let x_comment = x_key
                    + if m.key_col_w > 0.0 {
                        m.key_col_w + col_gap
                    } else {
                        0.0
                    };

                for (i, attr) in ent.attrs.iter().enumerate() {
                    let row_y = y + header_h + i as f32 * row_h;
                    let cy = row_y + row_h * 0.5;
                    if i % 2 == 1 {
                        cc.rect(Rect {
                            left: x,
                            top: row_y,
                            width: m.w,
                            height: row_h,
                            fill: Some(zebra_fill.into()),
                            color: None,
                            ..Default::default()
                        });
                    }
                    cc.line(Line {
                        color: Some(if i == 0 { stroke } else { sep_color }),
                        stroke_width: if i == 0 { 1.1 } else { 0.7 },
                        left: x,
                        top: row_y,
                        right: x + m.w,
                        bottom: row_y,
                        ..Default::default()
                    });

                    let t_ft = measure_er_text(
                        &attr.attr_type,
                        font_family,
                        attr_font_size,
                        er.literal_text,
                    );
                    draw_multiline_text(
                        cc,
                        x_type,
                        cy,
                        &t_ft,
                        font_family,
                        attr_font_size,
                        muted_color,
                        "start",
                        false,
                    );
                    let n_ft =
                        measure_er_text(&attr.name, font_family, attr_font_size, er.literal_text);
                    draw_multiline_text(
                        cc,
                        x_name,
                        cy,
                        &n_ft,
                        font_family,
                        attr_font_size,
                        text_color,
                        "start",
                        false,
                    );
                    if let Some(ref k) = attr.keys {
                        let k_ft = measure_er_text(k, font_family, key_font_size, er.literal_text);
                        let bw = k_ft.width + 10.0;
                        let bh = 16.0;
                        cc.rect(Rect {
                            left: x_key,
                            top: cy - bh * 0.5,
                            width: bw,
                            height: bh,
                            rx: Some(3.0),
                            ry: Some(3.0),
                            fill: Some(badge_fill.into()),
                            color: None,
                            ..Default::default()
                        });
                        draw_multiline_text(
                            cc,
                            x_key + bw * 0.5,
                            cy,
                            &k_ft,
                            font_family,
                            key_font_size,
                            text_color,
                            "middle",
                            true,
                        );
                    }
                    if let Some(ref comment) = attr.comment {
                        let c_ft =
                            measure_er_text(comment, font_family, attr_font_size, er.literal_text);
                        draw_multiline_text(
                            cc,
                            x_comment,
                            cy,
                            &c_ft,
                            font_family,
                            attr_font_size,
                            muted_color,
                            "start",
                            false,
                        );
                    }
                }

                // Crisp outer card border drawn last (transparent fill avoids black SVG default).
                cc.rect(Rect {
                    left: x,
                    top: y,
                    width: m.w,
                    height: m.h,
                    rx: Some(5.0),
                    ry: Some(5.0),
                    fill: Some(Color::transparent().into()),
                    color: Some(stroke),
                    stroke_width: Some(stroke_w),
                    stroke_dash_array: eff_style.stroke_dasharray,
                    ..Default::default()
                });
            },
        );
    }

    Ok((framed.canvas, framed.out_w, framed.out_h))
}
