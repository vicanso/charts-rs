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

//! Bilateral mindmap intermediate representation and pure-SVG renderer.

use std::collections::HashMap;
use std::fmt::Write as _;

use super::super::canvas::Canvas;
use super::super::color::Color;
use super::super::component::{Circle, RawPath, Rect};
use super::super::error::{Error, Result};
use super::super::util::{Box as MarginBox, format_float, write_float};
use super::style::{StyleProps, mix_color, resolve_style};
use super::text::{FormattedText, draw_multiline_text, format_and_measure};
use super::{DiagramRenderContext, plain_formatted_text};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MindShape {
    Default,
    #[cfg_attr(not(feature = "mermaid"), allow(dead_code))]
    Square,
    Rounded,
    #[cfg_attr(not(feature = "mermaid"), allow(dead_code))]
    Circle,
    #[cfg_attr(not(feature = "mermaid"), allow(dead_code))]
    Hexagon,
    #[cfg_attr(not(feature = "mermaid"), allow(dead_code))]
    Cloud,
    #[cfg_attr(not(feature = "mermaid"), allow(dead_code))]
    Bang,
}

#[derive(Clone, Debug)]
pub(crate) struct MindNode {
    #[cfg_attr(not(feature = "mermaid"), allow(dead_code))]
    pub(crate) id: Option<String>,
    pub(crate) label: String,
    pub(crate) shape: MindShape,
    pub(crate) parent: Option<usize>,
    pub(crate) children: Vec<usize>,
    pub(crate) depth: usize,
    pub(crate) classes: Vec<String>,
    pub(crate) inline_style: StyleProps,
}

#[derive(Clone, Debug)]
pub(crate) struct ParsedMindmap {
    pub(crate) title: Option<String>,
    pub(crate) nodes: Vec<MindNode>,
    pub(crate) class_defs: HashMap<String, StyleProps>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Right,
    Left,
}

fn fallback_branch_palette() -> [Color; 7] {
    [
        Color::from("#3b82f6"),
        Color::from("#10b981"),
        Color::from("#f59e0b"),
        Color::from("#8b5cf6"),
        Color::from("#ec4899"),
        Color::from("#06b6d4"),
        Color::from("#ef4444"),
    ]
}

fn contrast_text(bg: Color) -> Color {
    let luminance = 0.2126 * (bg.r as f32) + 0.7152 * (bg.g as f32) + 0.0722 * (bg.b as f32);
    if luminance < 145.0 {
        Color::from("#f8fafc")
    } else {
        Color::from("#1e293b")
    }
}

fn build_cloud_path(cx: f32, cy: f32, w: f32, h: f32) -> String {
    let rx = w * 0.5;
    let ry = h * 0.5;
    let pts: &[(f32, f32)] = &[
        (-0.82, 0.08),
        (-0.76, -0.58),
        (-0.32, -0.82),
        (0.18, -0.86),
        (0.66, -0.64),
        (0.84, -0.10),
        (0.80, 0.46),
        (0.42, 0.80),
        (-0.08, 0.84),
        (-0.56, 0.68),
    ];
    let n = pts.len();
    let mut d = String::with_capacity(256);
    let p0 = (cx + pts[0].0 * rx, cy + pts[0].1 * ry);
    let _ = write!(d, "M {} {}", format_float(p0.0), format_float(p0.1));
    for i in 0..n {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        let mx = (a.0 + b.0) * 0.5;
        let my = (a.1 + b.1) * 0.5;
        let len = (mx * mx + my * my).sqrt().max(0.01);
        let bulge = 1.24;
        let kx = cx + mx / len * bulge * rx;
        let ky = cy + my / len * bulge * ry;
        let bx = cx + b.0 * rx;
        let by = cy + b.1 * ry;
        let _ = write!(
            d,
            " Q {} {} {} {}",
            format_float(kx),
            format_float(ky),
            format_float(bx),
            format_float(by)
        );
    }
    d.push('Z');
    d
}

fn build_bang_path(cx: f32, cy: f32, w: f32, h: f32) -> String {
    let rx = w * 0.5;
    let ry = h * 0.5;
    let spikes = 14usize;
    let mut d = String::with_capacity(320);
    for i in 0..spikes {
        let a0 = (i as f32) / (spikes as f32) * std::f32::consts::TAU;
        let a_mid = ((i as f32) + 0.5) / (spikes as f32) * std::f32::consts::TAU;
        let a1 = ((i + 1) as f32) / (spikes as f32) * std::f32::consts::TAU;
        let inner_r = 0.82;
        let ctrl_r = 1.16;
        let x0 = cx + rx * inner_r * a0.cos();
        let y0 = cy + ry * inner_r * a0.sin();
        let kx = cx + rx * ctrl_r * a_mid.cos();
        let ky = cy + ry * ctrl_r * a_mid.sin();
        let x1 = cx + rx * inner_r * a1.cos();
        let y1 = cy + ry * inner_r * a1.sin();
        if i == 0 {
            let _ = write!(d, "M {} {}", format_float(x0), format_float(y0));
        }
        let _ = write!(
            d,
            " Q {} {} {} {}",
            format_float(kx),
            format_float(ky),
            format_float(x1),
            format_float(y1)
        );
    }
    d.push('Z');
    d
}

pub(crate) fn render(
    ctx: &DiagramRenderContext<'_>,
    mm: &ParsedMindmap,
) -> Result<(Canvas, f32, f32)> {
    if mm.nodes.is_empty() {
        return Err(Error::Params {
            message: "mindmap has no nodes".to_string(),
        });
    }

    let theme = ctx.theme;
    let palette = ctx.palette;
    let font_family = ctx.font_family;

    let title_text = ctx.resolve_title(mm.title.as_deref());
    let header_h = ctx.compute_header_height(title_text.as_deref());

    struct MeasuredNode {
        ft: FormattedText,
        font_size: f32,
        w: f32,
        h: f32,
        extra_pad: f32,
    }

    let mut measured = Vec::with_capacity(mm.nodes.len());
    for n in &mm.nodes {
        let font_size = match n.depth {
            0 => 15.0,
            1 => 13.5,
            _ => 12.5,
        };
        let ft = format_and_measure(&n.label, font_family, font_size);
        let (pad_x, pad_y) = match n.depth {
            0 => (18.0, 12.0),
            1 => (14.0, 9.0),
            _ => (12.0, 7.0),
        };
        let (w, h, extra_pad) = match n.shape {
            MindShape::Default | MindShape::Square | MindShape::Rounded => (
                (ft.width + pad_x * 2.0).max(58.0),
                (ft.height + pad_y * 2.0).max(32.0),
                2.0,
            ),
            MindShape::Hexagon => (
                (ft.width + pad_x * 2.0 + 22.0).max(74.0),
                (ft.height + pad_y * 2.0 + 4.0).max(36.0),
                2.0,
            ),
            MindShape::Circle => {
                let d = (ft.width.max(ft.height) + 26.0).max(62.0);
                (d, d, 2.0)
            }
            MindShape::Cloud => (
                (ft.width + pad_x * 2.0 + 24.0).max(106.0),
                (ft.height + pad_y * 2.0 + 18.0).max(56.0),
                10.0,
            ),
            MindShape::Bang => (
                (ft.width + pad_x * 2.0 + 26.0).max(102.0),
                (ft.height + pad_y * 2.0 + 20.0).max(58.0),
                10.0,
            ),
        };
        measured.push(MeasuredNode {
            ft,
            font_size,
            w,
            h,
            extra_pad,
        });
    }

    let v_gap = 14.0_f32;
    let branch_gap = 22.0_f32;
    let root_h_gap = 46.0_f32;
    let child_h_gap = 36.0_f32;

    let mut subtree_h = vec![0.0_f32; mm.nodes.len()];
    for idx in (0..mm.nodes.len()).rev() {
        let ch = &mm.nodes[idx].children;
        if ch.is_empty() {
            subtree_h[idx] = measured[idx].h;
        } else {
            let sum_c: f32 = ch.iter().map(|&c| subtree_h[c]).sum();
            let gap = if idx == 0 { branch_gap } else { v_gap };
            let total_c = sum_c + gap * (ch.len().saturating_sub(1) as f32);
            subtree_h[idx] = measured[idx].h.max(total_c);
        }
    }

    struct PlaceCtx<'a> {
        nodes: &'a [MindNode],
        measured: &'a [MeasuredNode],
        subtree_h: &'a [f32],
        h_gap: f32,
        v_gap: f32,
        pos_cx: Vec<f32>,
        pos_cy: Vec<f32>,
        branch_idx: Vec<usize>,
    }

    fn place_subtree(
        ctx: &mut PlaceCtx<'_>,
        u: usize,
        parent_outer_x: f32,
        top_y: f32,
        side: Side,
        top_branch_idx: usize,
    ) {
        ctx.branch_idx[u] = top_branch_idx;
        let w = ctx.measured[u].w;
        let cx = match side {
            Side::Right => parent_outer_x + ctx.h_gap + w * 0.5,
            Side::Left => parent_outer_x - ctx.h_gap - w * 0.5,
        };
        ctx.pos_cx[u] = cx;
        let cy = top_y + ctx.subtree_h[u] * 0.5;
        ctx.pos_cy[u] = cy;

        let ch = &ctx.nodes[u].children;
        if ch.is_empty() {
            return;
        }
        let sum_c: f32 =
            ch.iter().map(|&c| ctx.subtree_h[c]).sum::<f32>() + ctx.v_gap * (ch.len() - 1) as f32;
        let mut cursor_y = cy - sum_c * 0.5;
        let next_outer_x = match side {
            Side::Right => cx + w * 0.5,
            Side::Left => cx - w * 0.5,
        };
        for &c in ch {
            place_subtree(ctx, c, next_outer_x, cursor_y, side, top_branch_idx);
            cursor_y += ctx.subtree_h[c] + ctx.v_gap;
        }
    }

    let mut pctx = PlaceCtx {
        nodes: &mm.nodes,
        measured: &measured,
        subtree_h: &subtree_h,
        h_gap: child_h_gap,
        v_gap,
        pos_cx: vec![0.0_f32; mm.nodes.len()],
        pos_cy: vec![0.0_f32; mm.nodes.len()],
        branch_idx: vec![0usize; mm.nodes.len()],
    };

    let root_children = &mm.nodes[0].children;
    let right_count = root_children.len().div_ceil(2);
    let right_branches = &root_children[..right_count];
    let left_branches = &root_children[right_count..];

    let stack_height = |branches: &[usize]| -> f32 {
        if branches.is_empty() {
            0.0
        } else {
            branches.iter().map(|&b| subtree_h[b]).sum::<f32>()
                + branch_gap * (branches.len() - 1) as f32
        }
    };

    let right_total_h = stack_height(right_branches);
    let mut cursor_y = -right_total_h * 0.5;
    for (bi, &b) in right_branches.iter().enumerate() {
        place_subtree(
            &mut pctx,
            b,
            measured[0].w * 0.5 + (root_h_gap - child_h_gap),
            cursor_y,
            Side::Right,
            bi,
        );
        cursor_y += subtree_h[b] + branch_gap;
    }

    let left_total_h = stack_height(left_branches);
    let mut cursor_y = -left_total_h * 0.5;
    for (bi, &b) in left_branches.iter().enumerate() {
        place_subtree(
            &mut pctx,
            b,
            -measured[0].w * 0.5 - (root_h_gap - child_h_gap),
            cursor_y,
            Side::Left,
            right_count + bi,
        );
        cursor_y += subtree_h[b] + branch_gap;
    }

    let PlaceCtx {
        pos_cx,
        pos_cy,
        branch_idx,
        ..
    } = pctx;

    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for (i, m) in measured.iter().enumerate() {
        let hw = m.w * 0.5 + m.extra_pad;
        let hh = m.h * 0.5 + m.extra_pad;
        min_x = min_x.min(pos_cx[i] - hw);
        max_x = max_x.max(pos_cx[i] + hw);
        min_y = min_y.min(pos_cy[i] - hh);
        max_y = max_y.max(pos_cy[i] + hh);
    }

    let pad = 24.0_f32;
    let graph_w = (max_x - min_x + pad * 2.0).max(200.0);
    let graph_h = (max_y - min_y + pad * 2.0).max(120.0);
    let shift_x = pad - min_x;
    let shift_y = pad - min_y;

    let (content_w, center_shift) = ctx.compute_canvas_width(title_text.as_deref(), graph_w);
    let content_h = (graph_h + header_h + ctx.base.margin.top + ctx.base.margin.bottom).max(1.0);
    let (mut canvas, out_w, out_h) = ctx.create_scaled_canvas(content_w, content_h);
    ctx.paint_background(&mut canvas, content_w, content_h);
    ctx.draw_header(&mut canvas, title_text.as_deref(), content_w);

    let mut cc = canvas.child(MarginBox {
        left: ctx.base.margin.left + center_shift,
        top: ctx.base.margin.top + header_h,
        right: ctx.base.margin.right,
        bottom: ctx.base.margin.bottom,
    });

    let branch_colors = if theme.series.colors.is_empty() {
        fallback_branch_palette().to_vec()
    } else {
        theme.series.colors.clone()
    };

    // 1. S-shaped cubic Bézier links (parent -> child).
    for (idx, node) in mm.nodes.iter().enumerate().skip(1) {
        let Some(p) = node.parent else { continue };
        let b_color = branch_colors[branch_idx[idx] % branch_colors.len()];
        let fade = ((node.depth.saturating_sub(1) as f32) * 0.14).min(0.45);
        let link_color = mix_color(b_color, palette.text_color, fade * 0.35);
        let stroke_w = match node.depth {
            1 => 2.6,
            2 => 2.0,
            _ => 1.5,
        };

        let px = pos_cx[p] + shift_x;
        let py = pos_cy[p] + shift_y;
        let cx = pos_cx[idx] + shift_x;
        let cy = pos_cy[idx] + shift_y;
        let going_right = cx >= px;

        let x1 = if going_right {
            px + measured[p].w * 0.38
        } else {
            px - measured[p].w * 0.38
        };
        let x2 = if going_right {
            cx - measured[idx].w * 0.44
        } else {
            cx + measured[idx].w * 0.44
        };
        let mx1 = x1 + (x2 - x1) * 0.55;
        let mx2 = x1 + (x2 - x1) * 0.45;

        let mut d = String::with_capacity(96);
        d.push('M');
        write_float(&mut d, x1);
        d.push(',');
        write_float(&mut d, py);
        d.push_str(" C");
        write_float(&mut d, mx1);
        d.push(',');
        write_float(&mut d, py);
        d.push(' ');
        write_float(&mut d, mx2);
        d.push(',');
        write_float(&mut d, cy);
        d.push(' ');
        write_float(&mut d, x2);
        d.push(',');
        write_float(&mut d, cy);

        let link_group = ctx.open_group(&mut cc, Some(node.depth), None);
        cc.raw_path(RawPath {
            d,
            fill: None,
            stroke: Some(link_color),
            stroke_width: stroke_w,
            stroke_linecap: Some("round"),
            stroke_linejoin: Some("round"),
            ..Default::default()
        });
        ctx.close_group(&mut cc, link_group);
    }

    // 2. Nodes (shapes + crisp labels).
    for (idx, node) in mm.nodes.iter().enumerate() {
        let m = &measured[idx];
        let cx = pos_cx[idx] + shift_x;
        let cy = pos_cy[idx] + shift_y;
        let eff_style = resolve_style(&node.classes, &node.inline_style, &mm.class_defs);
        let b_color = branch_colors[branch_idx[idx] % branch_colors.len()];

        let default_fill = if node.depth == 0 {
            palette.accent
        } else if node.depth == 1 {
            mix_color(
                b_color,
                palette.opaque_bg,
                if palette.is_light { 0.80 } else { 0.60 },
            )
        } else {
            mix_color(
                b_color,
                palette.opaque_bg,
                if palette.is_light { 0.90 } else { 0.72 },
            )
        };
        let default_stroke = if node.depth == 0 {
            mix_color(palette.accent, palette.text_color, 0.20)
        } else {
            mix_color(
                b_color,
                palette.opaque_bg,
                if palette.is_light { 0.25 } else { 0.15 },
            )
        };

        let fill = eff_style.fill.unwrap_or(default_fill);
        let stroke = eff_style.stroke.unwrap_or(default_stroke);
        let stroke_w = eff_style
            .stroke_width
            .unwrap_or(if node.depth <= 1 { 1.5 } else { 1.0 });
        let text_color = eff_style.color.unwrap_or_else(|| contrast_text(fill));
        let left = cx - m.w * 0.5;
        let top = cy - m.h * 0.5;

        let tip_str = plain_formatted_text(&m.ft);
        let node_tip = if tip_str.is_empty() {
            node.label.as_str()
        } else {
            tip_str.as_str()
        };
        let node_group = ctx.open_group(&mut cc, Some(node.depth), Some(node_tip));

        match node.shape {
            MindShape::Default => {
                cc.rect(Rect {
                    left,
                    top,
                    width: m.w,
                    height: m.h,
                    rx: Some(8.0),
                    ry: Some(8.0),
                    fill: Some(fill.into()),
                    color: Some(stroke),
                    stroke_width: Some(stroke_w),
                    stroke_dash_array: eff_style.stroke_dasharray,
                    ..Default::default()
                });
            }
            MindShape::Square => {
                cc.rect(Rect {
                    left,
                    top,
                    width: m.w,
                    height: m.h,
                    rx: Some(3.0),
                    ry: Some(3.0),
                    fill: Some(fill.into()),
                    color: Some(stroke),
                    stroke_width: Some(stroke_w),
                    stroke_dash_array: eff_style.stroke_dasharray,
                    ..Default::default()
                });
            }
            MindShape::Rounded => {
                let r = (m.h * 0.45).min(18.0);
                cc.rect(Rect {
                    left,
                    top,
                    width: m.w,
                    height: m.h,
                    rx: Some(r),
                    ry: Some(r),
                    fill: Some(fill.into()),
                    color: Some(stroke),
                    stroke_width: Some(stroke_w),
                    stroke_dash_array: eff_style.stroke_dasharray,
                    ..Default::default()
                });
            }
            MindShape::Circle => {
                cc.circle(Circle {
                    cx,
                    cy,
                    r: m.w * 0.5,
                    fill: Some(fill),
                    stroke_color: Some(stroke),
                    stroke_width: stroke_w,
                    ..Default::default()
                });
            }
            MindShape::Hexagon => {
                let dx = (m.h * 0.28).clamp(10.0, 18.0);
                let d = format!(
                    "M {} {} L {} {} L {} {} L {} {} L {} {} L {} {} Z",
                    format_float(left + dx),
                    format_float(top),
                    format_float(left + m.w - dx),
                    format_float(top),
                    format_float(left + m.w),
                    format_float(cy),
                    format_float(left + m.w - dx),
                    format_float(top + m.h),
                    format_float(left + dx),
                    format_float(top + m.h),
                    format_float(left),
                    format_float(cy),
                );
                cc.raw_path(RawPath {
                    d,
                    fill: Some(fill),
                    stroke: Some(stroke),
                    stroke_width: stroke_w,
                    stroke_dash_array: eff_style.stroke_dasharray,
                    stroke_linejoin: Some("round"),
                    ..Default::default()
                });
            }
            MindShape::Cloud => {
                cc.raw_path(RawPath {
                    d: build_cloud_path(cx, cy, m.w, m.h),
                    fill: Some(fill),
                    stroke: Some(stroke),
                    stroke_width: stroke_w,
                    stroke_dash_array: eff_style.stroke_dasharray,
                    stroke_linejoin: Some("round"),
                    ..Default::default()
                });
            }
            MindShape::Bang => {
                cc.raw_path(RawPath {
                    d: build_bang_path(cx, cy, m.w, m.h),
                    fill: Some(fill),
                    stroke: Some(stroke),
                    stroke_width: stroke_w,
                    stroke_dash_array: eff_style.stroke_dasharray,
                    stroke_linejoin: Some("round"),
                    ..Default::default()
                });
            }
        }

        draw_multiline_text(
            &mut cc,
            cx,
            cy,
            &m.ft,
            font_family,
            m.font_size,
            text_color,
            "middle",
            node.depth <= 1,
        );
        ctx.close_group(&mut cc, node_group);
    }

    Ok((ctx.finish_canvas(canvas), out_w, out_h))
}
