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

//! Pure-Rust SVG renderer for extracted svgbob geometry and column-aligned
//! text, inheriting styling from the active [`Theme`] and supporting `sketch`.

use super::super::base::{
    compute_diagram_header_height, create_scaled_diagram_canvas, draw_diagram_header,
};
use super::super::canvas::Canvas;
use super::super::color::{Color, ensure_readable_text, mix_color};
use super::super::common::{AnimationConfig, Fill};
use super::super::component::{Circle, Line, Polygon, RawPath, Rect, Text};
use super::super::error::{Error, Result};
use super::super::font::measure_text_width_family;
use super::super::theme::Theme;
use super::super::util::{Point, write_float};
use super::SvgbobChart;
use super::extract::{
    ArcElem, ArcShapeKind, ArrowElem, BoxShape, LineSegment, MarkerElem, PolygonShape, Scene,
    StrokePattern, TextAnchor, TextElem,
};
use super::grid::{ArrowDir, ArrowStyle, CornerKind, DiagramGrid, MarkerKind, SideArcKind};

const CELL_W: f32 = 9.0;
const CELL_H: f32 = 18.0;
const BASE_FONT_SIZE: f32 = 13.0;
const MIN_FONT_SIZE: f32 = 7.5;
const CANVAS_PAD: f32 = 20.0;
const STROKE_WIDTH_LIGHT: f32 = 1.5;
const STROKE_WIDTH_HEAVY: f32 = 2.6;
const STROKE_WIDTH_DOUBLE: f32 = 1.2;
const DOUBLE_OFFSET: f32 = 1.6;

#[derive(Clone, Debug)]
struct SvgbobPalette {
    opaque_bg: Color,
    box_fill: Color,
    container_fill: Color,
    stroke: Color,
    heavy_stroke: Color,
    text_color: Color,
    accent: Color,
}

impl SvgbobPalette {
    fn from_theme(theme: &Theme, bg_override: Option<Color>) -> Self {
        let bg = bg_override.unwrap_or(theme.background_color);
        let is_light = if bg.is_transparent() {
            theme.is_light
        } else {
            bg.is_light()
        };
        let opaque_bg = if bg.is_transparent() {
            if is_light {
                (255, 255, 255).into()
            } else {
                (24, 24, 28).into()
            }
        } else {
            bg.with_alpha(255)
        };

        let accent = theme
            .series
            .colors
            .first()
            .copied()
            .unwrap_or_else(|| (84, 112, 198).into())
            .with_alpha(255);

        let box_fill = if is_light {
            mix_color((255, 255, 255).into(), accent, 0.04)
        } else {
            mix_color(opaque_bg, (255, 255, 255).into(), 0.07)
        };
        let container_fill = if is_light {
            mix_color(opaque_bg, accent, 0.03)
        } else {
            mix_color(opaque_bg, (255, 255, 255).into(), 0.03)
        };

        let stroke = if !theme.x_axis.stroke_color.is_zero() {
            let candidate = theme.x_axis.stroke_color.with_alpha(255);
            if candidate == opaque_bg {
                if is_light {
                    (71, 85, 105).into()
                } else {
                    (148, 163, 184).into()
                }
            } else {
                mix_color(
                    candidate,
                    if is_light {
                        (51, 65, 85).into()
                    } else {
                        (203, 213, 225).into()
                    },
                    0.45,
                )
            }
        } else if is_light {
            (71, 85, 105).into()
        } else {
            (148, 163, 184).into()
        };

        let preferred_text = if !theme.title.font.color.is_zero() {
            theme.title.font.color.with_alpha(255)
        } else if is_light {
            (31, 35, 40).into()
        } else {
            (229, 231, 235).into()
        };

        let text_color = ensure_readable_text(box_fill, preferred_text);
        let stroke = ensure_readable_text(opaque_bg, stroke);
        let heavy_stroke = ensure_readable_text(opaque_bg, mix_color(text_color, stroke, 0.4));

        Self {
            opaque_bg,
            box_fill,
            container_fill,
            stroke,
            heavy_stroke,
            text_color,
            accent,
        }
    }
}

struct PreparedText {
    x: f32,
    y: f32,
    font_size: f32,
    anchor: &'static str,
    text: String,
    link_url: Option<String>,
    right_extent: f32,
}

pub(crate) fn render(
    chart: &SvgbobChart,
    grid: &DiagramGrid,
    scene: &Scene,
    theme: &Theme,
) -> Result<(String, f32, f32)> {
    if !chart.base.width.is_finite()
        || !chart.base.height.is_finite()
        || chart.base.width < 0.0
        || chart.base.height < 0.0
    {
        return Err(Error::Diagram {
            language: "svgbob",
            line: None,
            code: "invalid_dimensions",
            message: format!(
                "canvas width/height must be finite non-negative numbers (got {}x{})",
                chart.base.width, chart.base.height
            ),
            suggestion: Some(
                "Set width and height to 0.0 for auto-sizing or positive finite pixel sizes."
                    .to_string(),
            ),
        });
    }

    let palette = SvgbobPalette::from_theme(
        theme,
        chart
            .has_custom_background()
            .then_some(chart.base.background_color),
    );
    let font_family = chart.resolved_font_family(theme);

    let grid_w = (scene.cols as f32 * CELL_W).max(CELL_W);
    let grid_h = (scene.rows as f32 * CELL_H).max(CELL_H);

    // Measure text fragments with `font.rs` so tight boxes shrink cleanly and
    // overflowing right-edge labels expand the canvas cleanly.
    let mut prepared_texts = Vec::with_capacity(scene.texts.len());
    let mut max_text_right = grid_w;
    let mut min_text_left = 0.0_f32;
    for item in &scene.texts {
        let pt = prepare_text(item, &font_family);
        max_text_right = max_text_right.max(pt.right_extent);
        let left_est = match pt.anchor {
            "start" => pt.x,
            "middle" => pt.x - (pt.right_extent - pt.x),
            "end" => {
                pt.x - estimate_text_width(
                    &font_family,
                    pt.font_size,
                    &pt.text,
                    item.wide_char_count,
                )
            }
            _ => pt.x,
        };
        min_text_left = min_text_left.min(left_est);
        prepared_texts.push(pt);
    }

    let left_shift = (-min_text_left).max(0.0);
    let diagram_w = max_text_right + left_shift + CANVAS_PAD * 2.0;
    let diagram_h = grid_h + CANVAS_PAD * 2.0;

    let json_title = if chart.base.title.text.is_empty() {
        None
    } else {
        Some(chart.base.title.text.clone())
    };
    let header_h = compute_diagram_header_height(&chart.base, json_title.as_deref(), theme);

    let mut min_header_w = 0.0_f32;
    if let Some(t) = json_title.as_deref()
        && !t.is_empty()
    {
        let size = if chart.base.title.font.size > 0.0 {
            chart.base.title.font.size
        } else {
            theme.title.font.size
        };
        let m = chart.base.title.margin.unwrap_or_default();
        let tw = measure_text_width_family(&font_family, size, t)
            .map(|b| b.width())
            .unwrap_or_default();
        min_header_w = min_header_w.max(tw + m.left + m.right + 16.0);
    }
    if !chart.base.sub_title.text.is_empty() {
        let size = if chart.base.sub_title.font.size > 0.0 {
            chart.base.sub_title.font.size
        } else {
            theme.sub_title.font.size
        };
        let m = chart.base.sub_title.margin.unwrap_or_default();
        let tw = measure_text_width_family(&font_family, size, &chart.base.sub_title.text)
            .map(|b| b.width())
            .unwrap_or_default();
        min_header_w = min_header_w.max(tw + m.left + m.right + 16.0);
    }

    let inner_w = diagram_w.max(min_header_w);
    let content_w = (inner_w + chart.base.margin.left + chart.base.margin.right).max(80.0);
    let content_h =
        (header_h + diagram_h + chart.base.margin.top + chart.base.margin.bottom).max(60.0);

    let offset_x = chart.base.margin.left + (inner_w - diagram_w) * 0.5 + CANVAS_PAD + left_shift;
    let offset_y = chart.base.margin.top + header_h + CANVAS_PAD;

    let (mut canvas, out_w, out_h) =
        create_scaled_diagram_canvas(&chart.base, content_w, content_h);
    let anim: Option<&AnimationConfig> = chart.base.animation.as_ref();
    let tooltip_show = chart.base.tooltip.show;
    if let Some(a) = anim {
        canvas = canvas.with_style(&a.diagram_fade_css());
    }

    let canvas_bg = if chart.has_custom_background() {
        chart.base.background_color
    } else {
        theme.background_color
    };
    if !canvas_bg.is_transparent() || crate::charts::adaptive::in_dual_pass_mode() {
        canvas.rect(Rect {
            fill: Some(Fill::Solid(canvas_bg)),
            left: 0.0,
            top: 0.0,
            width: content_w,
            height: content_h,
            ..Default::default()
        });
    }

    if header_h > 0.0 {
        draw_diagram_header(
            &mut canvas,
            &chart.base,
            &font_family,
            json_title.as_deref(),
            theme,
            content_w,
        );
    }

    let plan = build_render_plan(scene, tooltip_show, chart.allow_links, anim.is_some());

    // 1. Draw closed box and polygon fills back-to-front (outer containers first).
    for (bi, b) in scene.boxes.iter().enumerate() {
        let tip = plan.box_titles[bi].clone();
        if let Some(a) = anim {
            canvas.push_group_open(
                Some("diag-anim".to_string()),
                Some(a.delay_style(plan.box_steps[bi])),
                tip,
            );
            draw_box_fill(&mut canvas, b, offset_x, offset_y, &palette, None);
            canvas.push_group_close();
        } else {
            draw_box_fill(&mut canvas, b, offset_x, offset_y, &palette, tip);
        }
    }
    for (pi, p) in scene.polygons.iter().enumerate() {
        let tip = plan.poly_titles[pi].clone();
        if let Some(a) = anim {
            canvas.push_group_open(
                Some("diag-anim".to_string()),
                Some(a.delay_style(plan.poly_steps[pi])),
                tip,
            );
            draw_polygon_fill(&mut canvas, p, offset_x, offset_y, &palette, None);
            canvas.push_group_close();
        } else {
            draw_polygon_fill(&mut canvas, p, offset_x, offset_y, &palette, tip);
        }
    }

    // 2. Draw merged line segments (solid, heavy, double, dashed, dotted, diagonal).
    for (li, seg) in scene.lines.iter().enumerate() {
        if let Some(a) = anim {
            canvas.push_group_open(
                Some("diag-anim".to_string()),
                Some(a.delay_style(plan.line_steps[li])),
                None,
            );
        }
        draw_line_segment(&mut canvas, seg, grid, offset_x, offset_y, &palette);
        if anim.is_some() {
            canvas.push_group_close();
        }
    }

    // 3. Draw rounded corners, side arcs, and bridge hops.
    for (ai, arc) in scene.arcs.iter().enumerate() {
        if let Some(a) = anim {
            canvas.push_group_open(
                Some("diag-anim".to_string()),
                Some(a.delay_style(plan.arc_steps[ai])),
                None,
            );
        }
        draw_arc(&mut canvas, arc, offset_x, offset_y, &palette);
        if anim.is_some() {
            canvas.push_group_close();
        }
    }

    // 4. Draw arrowheads.
    for (awi, arrow) in scene.arrows.iter().enumerate() {
        if let Some(a) = anim {
            canvas.push_group_open(
                Some("diag-anim".to_string()),
                Some(a.delay_style(plan.arrow_steps[awi])),
                None,
            );
        }
        draw_arrow(&mut canvas, arrow, offset_x, offset_y, &palette);
        if anim.is_some() {
            canvas.push_group_close();
        }
    }

    // 5. Draw circle/bullet/diamond markers on top of incoming line endpoints.
    for (mi, marker) in scene.markers.iter().enumerate() {
        if let Some(a) = anim {
            canvas.push_group_open(
                Some("diag-anim".to_string()),
                Some(a.delay_style(plan.marker_steps[mi])),
                None,
            );
        }
        draw_marker(&mut canvas, marker, offset_x, offset_y, &palette);
        if anim.is_some() {
            canvas.push_group_close();
        }
    }

    // 6. Draw text labels on top.
    for (ti, pt) in prepared_texts.into_iter().enumerate() {
        let text_color = if pt.link_url.is_some() && chart.allow_links {
            ensure_readable_text(palette.box_fill, palette.accent)
        } else {
            palette.text_color
        };
        let emit_link = chart.allow_links.then_some(()).and(pt.link_url);
        let link_tip = if emit_link.is_some() && tooltip_show {
            Some(pt.text.clone())
        } else {
            None
        };
        if let Some(a) = anim {
            canvas.push_group_open(
                Some("diag-anim".to_string()),
                Some(a.delay_style(plan.text_steps[ti])),
                None,
            );
        }
        if let Some(url) = &emit_link {
            canvas.push_link_open(url.clone(), None, link_tip);
        }
        canvas.text_unmeasured(Text {
            text: pt.text,
            font_family: Some(font_family.clone()),
            font_size: Some(pt.font_size),
            font_color: Some(text_color),
            x: Some(offset_x + pt.x),
            y: Some(offset_y + pt.y),
            text_anchor: Some(pt.anchor.to_string()),
            dominant_baseline: Some("central".to_string()),
            ..Default::default()
        });
        if emit_link.is_some() {
            canvas.push_link_close();
        }
        if anim.is_some() {
            canvas.push_group_close();
        }
    }

    Ok((canvas.svg()?, out_w, out_h))
}

#[derive(Clone, Copy)]
enum ShapeMatch {
    Box(usize),
    Polygon(usize),
}

struct SvgbobRenderPlan {
    box_titles: Vec<Option<String>>,
    poly_titles: Vec<Option<String>>,
    box_steps: Vec<usize>,
    poly_steps: Vec<usize>,
    line_steps: Vec<usize>,
    arc_steps: Vec<usize>,
    arrow_steps: Vec<usize>,
    marker_steps: Vec<usize>,
    text_steps: Vec<usize>,
}

fn point_in_polygon(px: f32, py: f32, pts: &[(f32, f32)]) -> bool {
    if pts.len() < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = pts.len() - 1;
    for i in 0..pts.len() {
        let (xi, yi) = pts[i];
        let (xj, yj) = pts[j];
        if ((yi > py) != (yj > py)) && (px < (xj - xi) * (py - yi) / (yj - yi) + xi) {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn box_contains_text(b: &BoxShape, t: &TextElem) -> bool {
    b.r0 < t.row && t.row < b.r1 && t.gx > b.c0 as f32 + 0.5 && t.gx < b.c1 as f32 + 0.5
}

fn match_text_to_shape(
    t: &TextElem,
    boxes: &[BoxShape],
    polygons: &[PolygonShape],
) -> Option<ShapeMatch> {
    if let Some(bi) = boxes
        .iter()
        .enumerate()
        .rev()
        .find_map(|(bi, b)| (!b.is_container && box_contains_text(b, t)).then_some(bi))
    {
        return Some(ShapeMatch::Box(bi));
    }
    if let Some(pi) = polygons
        .iter()
        .enumerate()
        .rev()
        .find_map(|(pi, p)| point_in_polygon(t.gx, t.gy, &p.points).then_some(pi))
    {
        return Some(ShapeMatch::Polygon(pi));
    }
    boxes.iter().enumerate().rev().find_map(|(bi, b)| {
        (b.is_container && box_contains_text(b, t)).then_some(ShapeMatch::Box(bi))
    })
}

fn line_on_box_border(seg: &LineSegment, b: &BoxShape) -> bool {
    const EPS: f32 = 0.02;
    let left = b.c0 as f32 + 0.5;
    let right = b.c1 as f32 + 0.5;
    let top = b.r0 as f32 + 0.5;
    let bot = b.r1 as f32 + 0.5;
    if seg.horizontal && (seg.y1 - seg.y2).abs() < EPS {
        let on_top_or_bot = (seg.y1 - top).abs() < EPS || (seg.y1 - bot).abs() < EPS;
        let min_x = seg.x1.min(seg.x2);
        let max_x = seg.x1.max(seg.x2);
        return on_top_or_bot && min_x >= left - EPS && max_x <= right + EPS;
    }
    if seg.vertical && (seg.x1 - seg.x2).abs() < EPS {
        let on_left_or_right = (seg.x1 - left).abs() < EPS || (seg.x1 - right).abs() < EPS;
        let min_y = seg.y1.min(seg.y2);
        let max_y = seg.y1.max(seg.y2);
        return on_left_or_right && min_y >= top - EPS && max_y <= bot + EPS;
    }
    false
}

fn point_on_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> bool {
    const TOL: f32 = 0.2;
    let vx = bx - ax;
    let vy = by - ay;
    let len_sq = vx * vx + vy * vy;
    if len_sq < 1e-6 {
        return (px - ax).hypot(py - ay) <= TOL;
    }
    let t = (((px - ax) * vx + (py - ay) * vy) / len_sq).clamp(0.0, 1.0);
    let proj_x = ax + t * vx;
    let proj_y = ay + t * vy;
    (px - proj_x).hypot(py - proj_y) <= TOL
}

fn line_on_polygon_border(seg: &LineSegment, poly: &PolygonShape) -> bool {
    let n = poly.points.len();
    if n < 2 {
        return false;
    }
    for i in 0..n {
        let (ax, ay) = poly.points[i];
        let (bx, by) = poly.points[(i + 1) % n];
        if point_on_segment(seg.x1, seg.y1, ax, ay, bx, by)
            && point_on_segment(seg.x2, seg.y2, ax, ay, bx, by)
        {
            return true;
        }
    }
    false
}

fn match_line_to_shape(
    seg: &LineSegment,
    boxes: &[BoxShape],
    polygons: &[PolygonShape],
) -> Option<ShapeMatch> {
    if let Some(bi) = boxes
        .iter()
        .enumerate()
        .rev()
        .find_map(|(bi, b)| (!b.is_container && line_on_box_border(seg, b)).then_some(bi))
    {
        return Some(ShapeMatch::Box(bi));
    }
    if let Some(pi) = polygons
        .iter()
        .enumerate()
        .rev()
        .find_map(|(pi, p)| line_on_polygon_border(seg, p).then_some(pi))
    {
        return Some(ShapeMatch::Polygon(pi));
    }
    boxes.iter().enumerate().rev().find_map(|(bi, b)| {
        (b.is_container && line_on_box_border(seg, b)).then_some(ShapeMatch::Box(bi))
    })
}

fn match_arc_to_box(arc: &ArcElem, boxes: &[BoxShape]) -> Option<usize> {
    let corner_matches = |b: &BoxShape| -> bool {
        (arc.r == b.r0 && arc.c == b.c0)
            || (arc.r == b.r0 && arc.c == b.c1)
            || (arc.r == b.r1 && arc.c == b.c0)
            || (arc.r == b.r1 && arc.c == b.c1)
    };
    boxes
        .iter()
        .enumerate()
        .rev()
        .find_map(|(bi, b)| (!b.is_container && corner_matches(b)).then_some(bi))
        .or_else(|| {
            boxes
                .iter()
                .enumerate()
                .rev()
                .find_map(|(bi, b)| (b.is_container && corner_matches(b)).then_some(bi))
        })
}

fn reading_bucket(gy: f32, gx: f32) -> (usize, usize) {
    (
        (gy.max(0.0) / 3.0).floor() as usize,
        (gx.max(0.0) / 8.0).floor() as usize,
    )
}

fn build_render_plan(
    scene: &Scene,
    tooltip_show: bool,
    allow_links: bool,
    with_anim: bool,
) -> SvgbobRenderPlan {
    let box_count = scene.boxes.len();
    let poly_count = scene.polygons.len();

    let mut box_titles = vec![None; box_count];
    let mut poly_titles = vec![None; poly_count];

    let text_matches: Vec<Option<ShapeMatch>> = if tooltip_show || with_anim {
        scene
            .texts
            .iter()
            .map(|t| match_text_to_shape(t, &scene.boxes, &scene.polygons))
            .collect()
    } else {
        Vec::new()
    };

    if tooltip_show {
        let mut box_text_indices: Vec<Vec<usize>> = vec![Vec::new(); box_count];
        let mut poly_text_indices: Vec<Vec<usize>> = vec![Vec::new(); poly_count];
        for (ti, m) in text_matches.iter().enumerate() {
            match *m {
                Some(ShapeMatch::Box(bi)) => box_text_indices[bi].push(ti),
                Some(ShapeMatch::Polygon(pi)) => poly_text_indices[pi].push(ti),
                None => {}
            }
        }
        let join_label = |indices: &[usize]| -> Option<String> {
            if indices.len() == 1 && allow_links && scene.texts[indices[0]].link_url.is_some() {
                return None;
            }
            let parts: Vec<&str> = indices
                .iter()
                .map(|&ti| scene.texts[ti].text.trim())
                .filter(|s| !s.is_empty())
                .collect();
            (!parts.is_empty()).then(|| parts.join(" "))
        };
        for (bi, idxs) in box_text_indices.iter().enumerate() {
            box_titles[bi] = join_label(idxs);
        }
        for (pi, idxs) in poly_text_indices.iter().enumerate() {
            poly_titles[pi] = join_label(idxs);
        }
    }

    if !with_anim {
        return SvgbobRenderPlan {
            box_titles,
            poly_titles,
            box_steps: Vec::new(),
            poly_steps: Vec::new(),
            line_steps: Vec::new(),
            arc_steps: Vec::new(),
            arrow_steps: Vec::new(),
            marker_steps: Vec::new(),
            text_steps: Vec::new(),
        };
    }

    let box_buckets: Vec<(usize, usize)> = scene
        .boxes
        .iter()
        .map(|b| {
            let gy = if b.is_container {
                b.r0 as f32 + 0.5
            } else {
                (b.r0 + b.r1) as f32 * 0.5 + 0.5
            };
            let gx = (b.c0 + b.c1) as f32 * 0.5 + 0.5;
            reading_bucket(gy, gx)
        })
        .collect();
    let poly_buckets: Vec<(usize, usize)> = scene
        .polygons
        .iter()
        .map(|p| {
            if p.points.is_empty() {
                (0, 0)
            } else {
                let n = p.points.len() as f32;
                let (sx, sy) = p
                    .points
                    .iter()
                    .fold((0.0_f32, 0.0_f32), |(ax, ay), &(x, y)| (ax + x, ay + y));
                reading_bucket(sy / n, sx / n)
            }
        })
        .collect();
    let line_buckets: Vec<(usize, usize)> = scene
        .lines
        .iter()
        .map(
            |seg| match match_line_to_shape(seg, &scene.boxes, &scene.polygons) {
                Some(ShapeMatch::Box(bi)) => box_buckets[bi],
                Some(ShapeMatch::Polygon(pi)) => poly_buckets[pi],
                None => reading_bucket((seg.y1 + seg.y2) * 0.5, (seg.x1 + seg.x2) * 0.5),
            },
        )
        .collect();
    let arc_buckets: Vec<(usize, usize)> = scene
        .arcs
        .iter()
        .map(|arc| match match_arc_to_box(arc, &scene.boxes) {
            Some(bi) => box_buckets[bi],
            None => reading_bucket(arc.r as f32 + 0.5, arc.c as f32 + 0.5),
        })
        .collect();
    let arrow_buckets: Vec<(usize, usize)> = scene
        .arrows
        .iter()
        .map(|arrow| reading_bucket(arrow.r as f32 + 0.5, arrow.gx))
        .collect();
    let marker_buckets: Vec<(usize, usize)> = scene
        .markers
        .iter()
        .map(|m| reading_bucket(m.r as f32 + 0.5, m.c as f32 + 0.5))
        .collect();
    let text_buckets: Vec<(usize, usize)> = scene
        .texts
        .iter()
        .enumerate()
        .map(|(ti, t)| match text_matches[ti] {
            Some(ShapeMatch::Box(bi)) => box_buckets[bi],
            Some(ShapeMatch::Polygon(pi)) => poly_buckets[pi],
            None => reading_bucket(t.gy, t.gx),
        })
        .collect();

    let mut all_buckets: Vec<(usize, usize)> = Vec::with_capacity(
        box_buckets.len()
            + poly_buckets.len()
            + line_buckets.len()
            + arc_buckets.len()
            + arrow_buckets.len()
            + marker_buckets.len()
            + text_buckets.len(),
    );
    all_buckets.extend_from_slice(&box_buckets);
    all_buckets.extend_from_slice(&poly_buckets);
    all_buckets.extend_from_slice(&line_buckets);
    all_buckets.extend_from_slice(&arc_buckets);
    all_buckets.extend_from_slice(&arrow_buckets);
    all_buckets.extend_from_slice(&marker_buckets);
    all_buckets.extend_from_slice(&text_buckets);
    all_buckets.sort_unstable();
    all_buckets.dedup();

    let bucket_step = |b: (usize, usize)| -> usize {
        let len = all_buckets.len();
        if len <= 1 {
            return 0;
        }
        let idx = all_buckets.binary_search(&b).unwrap_or(0);
        if len <= 17 {
            idx
        } else {
            (idx * 16) / (len - 1)
        }
    };

    SvgbobRenderPlan {
        box_titles,
        poly_titles,
        box_steps: box_buckets.into_iter().map(bucket_step).collect(),
        poly_steps: poly_buckets.into_iter().map(bucket_step).collect(),
        line_steps: line_buckets.into_iter().map(bucket_step).collect(),
        arc_steps: arc_buckets.into_iter().map(bucket_step).collect(),
        arrow_steps: arrow_buckets.into_iter().map(bucket_step).collect(),
        marker_steps: marker_buckets.into_iter().map(bucket_step).collect(),
        text_steps: text_buckets.into_iter().map(bucket_step).collect(),
    }
}

fn estimate_text_width(font_family: &str, font_size: f32, text: &str, wide_chars: usize) -> f32 {
    let measured = measure_text_width_family(font_family, font_size, text)
        .map(|b| b.width())
        .unwrap_or_else(|_| text.chars().count() as f32 * font_size * 0.55);
    // When the fallback font lacks CJK glyphs, ensure wide characters still
    // reserve at least `1em` per wide character so CJK labels stay bounded.
    let cjk_floor = wide_chars as f32 * font_size * 1.02;
    measured.max(cjk_floor)
}

fn prepare_text(item: &TextElem, font_family: &str) -> PreparedText {
    let mut font_size = BASE_FONT_SIZE;
    let w_at_base = estimate_text_width(font_family, font_size, &item.text, item.wide_char_count);
    let mut effective_w = w_at_base;

    if let Some(max_cells) = item.max_width_cells {
        let avail_px = (max_cells * CELL_W).max(8.0);
        if w_at_base > avail_px && w_at_base > 0.0 {
            font_size = (BASE_FONT_SIZE * (avail_px / w_at_base)).max(MIN_FONT_SIZE);
            effective_w =
                estimate_text_width(font_family, font_size, &item.text, item.wide_char_count);
        }
    }

    let x = item.gx * CELL_W;
    let y = item.gy * CELL_H;
    let (anchor, right_extent) = match item.anchor {
        TextAnchor::Start => ("start", x + effective_w),
        TextAnchor::Middle => ("middle", x + effective_w * 0.5),
        TextAnchor::End => ("end", x),
    };

    PreparedText {
        x,
        y,
        font_size,
        anchor,
        text: item.text.clone(),
        link_url: item.link_url.clone(),
        right_extent,
    }
}

fn draw_box_fill(
    canvas: &mut Canvas,
    b: &BoxShape,
    ox: f32,
    oy: f32,
    palette: &SvgbobPalette,
    title: Option<String>,
) {
    let left = ox + (b.c0 as f32 + 0.5) * CELL_W;
    let top = oy + (b.r0 as f32 + 0.5) * CELL_H;
    let width = (b.c1 - b.c0) as f32 * CELL_W;
    let height = (b.r1 - b.r0) as f32 * CELL_H;
    let fill_color = if b.is_container {
        palette.container_fill
    } else {
        palette.box_fill
    };
    let rx = (CELL_W * 0.5).min(width * 0.45);
    let ry = (CELL_H * 0.5).min(height * 0.45);

    if !b.tl_round && !b.tr_round && !b.br_round && !b.bl_round {
        canvas.rect(Rect {
            fill: Some(Fill::Solid(fill_color)),
            left,
            top,
            width,
            height,
            title,
            ..Default::default()
        });
    } else if b.tl_round && b.tr_round && b.br_round && b.bl_round {
        canvas.rect(Rect {
            fill: Some(Fill::Solid(fill_color)),
            left,
            top,
            width,
            height,
            rx: Some(rx),
            ry: Some(ry),
            title,
            ..Default::default()
        });
    } else {
        // Mixed sharp and rounded corners.
        let right = left + width;
        let bottom = top + height;
        let mut d = String::with_capacity(128);
        if b.tl_round {
            d.push_str("M ");
            write_float(&mut d, left + rx);
            d.push(' ');
            write_float(&mut d, top);
        } else {
            d.push_str("M ");
            write_float(&mut d, left);
            d.push(' ');
            write_float(&mut d, top);
        }
        if b.tr_round {
            d.push_str(" L ");
            write_float(&mut d, right - rx);
            d.push(' ');
            write_float(&mut d, top);
            d.push_str(" Q ");
            write_float(&mut d, right);
            d.push(' ');
            write_float(&mut d, top);
            d.push(' ');
            write_float(&mut d, right);
            d.push(' ');
            write_float(&mut d, top + ry);
        } else {
            d.push_str(" L ");
            write_float(&mut d, right);
            d.push(' ');
            write_float(&mut d, top);
        }
        if b.br_round {
            d.push_str(" L ");
            write_float(&mut d, right);
            d.push(' ');
            write_float(&mut d, bottom - ry);
            d.push_str(" Q ");
            write_float(&mut d, right);
            d.push(' ');
            write_float(&mut d, bottom);
            d.push(' ');
            write_float(&mut d, right - rx);
            d.push(' ');
            write_float(&mut d, bottom);
        } else {
            d.push_str(" L ");
            write_float(&mut d, right);
            d.push(' ');
            write_float(&mut d, bottom);
        }
        if b.bl_round {
            d.push_str(" L ");
            write_float(&mut d, left + rx);
            d.push(' ');
            write_float(&mut d, bottom);
            d.push_str(" Q ");
            write_float(&mut d, left);
            d.push(' ');
            write_float(&mut d, bottom);
            d.push(' ');
            write_float(&mut d, left);
            d.push(' ');
            write_float(&mut d, bottom - ry);
        } else {
            d.push_str(" L ");
            write_float(&mut d, left);
            d.push(' ');
            write_float(&mut d, bottom);
        }
        if b.tl_round {
            d.push_str(" L ");
            write_float(&mut d, left);
            d.push(' ');
            write_float(&mut d, top + ry);
            d.push_str(" Q ");
            write_float(&mut d, left);
            d.push(' ');
            write_float(&mut d, top);
            d.push(' ');
            write_float(&mut d, left + rx);
            d.push(' ');
            write_float(&mut d, top);
        }
        d.push_str(" Z");
        canvas.raw_path(RawPath {
            d,
            fill: Some(fill_color),
            title,
            ..Default::default()
        });
    }
}

fn draw_polygon_fill(
    canvas: &mut Canvas,
    poly: &PolygonShape,
    ox: f32,
    oy: f32,
    palette: &SvgbobPalette,
    title: Option<String>,
) {
    let points: Vec<Point> = poly
        .points
        .iter()
        .map(|&(gx, gy)| Point {
            x: ox + gx * CELL_W,
            y: oy + gy * CELL_H,
        })
        .collect();
    canvas.polygon(Polygon {
        fill: Some(palette.box_fill),
        points,
        title,
        ..Default::default()
    });
}

fn draw_line_segment(
    canvas: &mut Canvas,
    seg: &LineSegment,
    grid: &DiagramGrid,
    ox: f32,
    oy: f32,
    palette: &SvgbobPalette,
) {
    let x1 = ox + seg.x1 * CELL_W;
    let y1 = oy + seg.y1 * CELL_H;
    let x2 = ox + seg.x2 * CELL_W;
    let y2 = oy + seg.y2 * CELL_H;

    if seg.pattern == StrokePattern::Double {
        if seg.horizontal {
            let row = (seg.y1 - 0.5).round() as isize;
            let c0 = (seg.x1 - 0.5).round() as isize;
            let c1 = (seg.x2 - 0.5).round() as isize;
            let left_role = grid.role_at(row, c0);
            let right_role = grid.role_at(row, c1);
            let left_n = left_role.has_north();
            let left_s = left_role.has_south();
            let right_n = right_role.has_north();
            let right_s = right_role.has_south();

            let top_dx1 = if left_s && !left_n {
                -DOUBLE_OFFSET
            } else if left_n && !left_s {
                DOUBLE_OFFSET
            } else {
                0.0
            };
            let top_dx2 = if right_s && !right_n {
                DOUBLE_OFFSET
            } else if right_n && !right_s {
                -DOUBLE_OFFSET
            } else {
                0.0
            };
            let bot_dx1 = if left_n && !left_s {
                -DOUBLE_OFFSET
            } else if left_s && !left_n {
                DOUBLE_OFFSET
            } else {
                0.0
            };
            let bot_dx2 = if right_n && !right_s {
                DOUBLE_OFFSET
            } else if right_s && !right_n {
                -DOUBLE_OFFSET
            } else {
                0.0
            };

            canvas.line(Line {
                color: Some(palette.stroke),
                stroke_width: STROKE_WIDTH_DOUBLE,
                left: x1 + top_dx1,
                top: y1 - DOUBLE_OFFSET,
                right: x2 + top_dx2,
                bottom: y2 - DOUBLE_OFFSET,
                stroke_dash_array: None,
                ..Default::default()
            });
            canvas.line(Line {
                color: Some(palette.stroke),
                stroke_width: STROKE_WIDTH_DOUBLE,
                left: x1 + bot_dx1,
                top: y1 + DOUBLE_OFFSET,
                right: x2 + bot_dx2,
                bottom: y2 + DOUBLE_OFFSET,
                stroke_dash_array: None,
                ..Default::default()
            });
            return;
        }
        if seg.vertical {
            let col = (seg.x1 - 0.5).round() as isize;
            let r0 = (seg.y1 - 0.5).round() as isize;
            let r1 = (seg.y2 - 0.5).round() as isize;
            let top_role = grid.role_at(r0, col);
            let bot_role = grid.role_at(r1, col);
            let top_w = top_role.has_west();
            let top_e = top_role.has_east();
            let bot_w = bot_role.has_west();
            let bot_e = bot_role.has_east();

            let left_dy1 = if top_e && !top_w {
                -DOUBLE_OFFSET
            } else if top_w && !top_e {
                DOUBLE_OFFSET
            } else {
                0.0
            };
            let left_dy2 = if bot_e && !bot_w {
                DOUBLE_OFFSET
            } else if bot_w && !bot_e {
                -DOUBLE_OFFSET
            } else {
                0.0
            };
            let right_dy1 = if top_w && !top_e {
                -DOUBLE_OFFSET
            } else if top_e && !top_w {
                DOUBLE_OFFSET
            } else {
                0.0
            };
            let right_dy2 = if bot_w && !bot_e {
                DOUBLE_OFFSET
            } else if bot_e && !bot_w {
                -DOUBLE_OFFSET
            } else {
                0.0
            };

            canvas.line(Line {
                color: Some(palette.stroke),
                stroke_width: STROKE_WIDTH_DOUBLE,
                left: x1 - DOUBLE_OFFSET,
                top: y1 + left_dy1,
                right: x2 - DOUBLE_OFFSET,
                bottom: y2 + left_dy2,
                stroke_dash_array: None,
                ..Default::default()
            });
            canvas.line(Line {
                color: Some(palette.stroke),
                stroke_width: STROKE_WIDTH_DOUBLE,
                left: x1 + DOUBLE_OFFSET,
                top: y1 + right_dy1,
                right: x2 + DOUBLE_OFFSET,
                bottom: y2 + right_dy2,
                stroke_dash_array: None,
                ..Default::default()
            });
            return;
        }
    }

    let (color, stroke_width, dash) = match seg.pattern {
        StrokePattern::Heavy => (palette.heavy_stroke, STROKE_WIDTH_HEAVY, None),
        StrokePattern::Dashed => (palette.stroke, STROKE_WIDTH_LIGHT, Some("5,4".to_string())),
        StrokePattern::Dotted => (palette.stroke, STROKE_WIDTH_LIGHT, Some("2,3".to_string())),
        StrokePattern::Solid | StrokePattern::Double => (palette.stroke, STROKE_WIDTH_LIGHT, None),
    };

    // Emit crisp RawPath with round linecaps so diagonal & corner joins never notch.
    let mut d = String::with_capacity(40);
    d.push_str("M ");
    write_float(&mut d, x1);
    d.push(' ');
    write_float(&mut d, y1);
    d.push_str(" L ");
    write_float(&mut d, x2);
    d.push(' ');
    write_float(&mut d, y2);
    canvas.raw_path(RawPath {
        d,
        fill: None,
        stroke: Some(color),
        stroke_width,
        stroke_dash_array: dash,
        stroke_linecap: Some("round"),
        stroke_linejoin: Some("round"),
        offset: (0.0, 0.0),
        ..Default::default()
    });
}

fn draw_arc(canvas: &mut Canvas, arc: &ArcElem, ox: f32, oy: f32, palette: &SvgbobPalette) {
    let x0 = ox + arc.c as f32 * CELL_W;
    let xm = x0 + CELL_W * 0.5;
    let x1 = x0 + CELL_W;
    let y0 = oy + arc.r as f32 * CELL_H;
    let ym = y0 + CELL_H * 0.5;
    let y1 = y0 + CELL_H;

    let mut d = String::with_capacity(64);
    match arc.kind {
        ArcShapeKind::Corner(CornerKind::TopLeft) => {
            write_quad(&mut d, (x1, ym), (xm, ym), (xm, y1));
        }
        ArcShapeKind::Corner(CornerKind::TopRight) => {
            write_quad(&mut d, (x0, ym), (xm, ym), (xm, y1));
        }
        ArcShapeKind::Corner(CornerKind::BotLeft) => {
            write_quad(&mut d, (x1, ym), (xm, ym), (xm, y0));
        }
        ArcShapeKind::Corner(CornerKind::BotRight) => {
            write_quad(&mut d, (x0, ym), (xm, ym), (xm, y0));
        }
        ArcShapeKind::CornerDiagSlashTopLeft => {
            write_quad(&mut d, (x1, ym), (xm, ym), (x0, y1));
        }
        ArcShapeKind::CornerDiagBackslashTopRight => {
            write_quad(&mut d, (x0, ym), (xm, ym), (x1, y1));
        }
        ArcShapeKind::CornerDiagBackslashBotLeft => {
            write_quad(&mut d, (x1, ym), (xm, ym), (x0, y0));
        }
        ArcShapeKind::CornerDiagSlashBotRight => {
            write_quad(&mut d, (x0, ym), (xm, ym), (x1, y0));
        }
        ArcShapeKind::Side(SideArcKind::Left) => {
            write_quad(&mut d, (xm, y0), (x0, ym), (xm, y1));
        }
        ArcShapeKind::Side(SideArcKind::Right) => {
            write_quad(&mut d, (xm, y0), (x1, ym), (xm, y1));
        }
        ArcShapeKind::Bridge => {
            let rx = CELL_W * 0.5;
            let ry = CELL_H * 0.42;
            d.push_str("M ");
            write_float(&mut d, x0);
            d.push(' ');
            write_float(&mut d, ym);
            d.push_str(" A ");
            write_float(&mut d, rx);
            d.push(',');
            write_float(&mut d, ry);
            d.push_str(" 0 0,1 ");
            write_float(&mut d, x1);
            d.push(' ');
            write_float(&mut d, ym);

            // Subtle background halo breaks the vertical crossing cleanly under the hop.
            canvas.raw_path(RawPath {
                d: d.clone(),
                fill: None,
                stroke: Some(palette.opaque_bg),
                stroke_width: STROKE_WIDTH_LIGHT * 2.6,
                stroke_linecap: Some("round"),
                ..Default::default()
            });
        }
    }

    canvas.raw_path(RawPath {
        d,
        fill: None,
        stroke: Some(palette.stroke),
        stroke_width: STROKE_WIDTH_LIGHT,
        stroke_linecap: Some("round"),
        stroke_linejoin: Some("round"),
        ..Default::default()
    });
}

fn write_quad(out: &mut String, p0: (f32, f32), ctrl: (f32, f32), p1: (f32, f32)) {
    out.push_str("M ");
    write_float(out, p0.0);
    out.push(' ');
    write_float(out, p0.1);
    out.push_str(" Q ");
    write_float(out, ctrl.0);
    out.push(' ');
    write_float(out, ctrl.1);
    out.push(' ');
    write_float(out, p1.0);
    out.push(' ');
    write_float(out, p1.1);
}

fn draw_arrow(canvas: &mut Canvas, arrow: &ArrowElem, ox: f32, oy: f32, palette: &SvgbobPalette) {
    let cx = ox + arrow.gx * CELL_W;
    let x0 = cx - CELL_W * 0.5;
    let x1 = cx + CELL_W * 0.5;
    let y0 = oy + arrow.r as f32 * CELL_H;
    let ym = y0 + CELL_H * 0.5;
    let y1 = y0 + CELL_H;

    let half_w = if arrow.double_shaft { 4.8 } else { 4.0 };
    let pts = match arrow.dir {
        ArrowDir::Right => {
            let tip_x = if arrow.touches_wall {
                x1 + CELL_W * 0.5 - 1.0
            } else {
                x1 - 0.5
            };
            let base_x = (tip_x - 8.5).min(x0 + CELL_W * 0.12);
            vec![
                Point { x: tip_x, y: ym },
                Point {
                    x: base_x,
                    y: ym - half_w,
                },
                Point {
                    x: base_x,
                    y: ym + half_w,
                },
            ]
        }
        ArrowDir::Left => {
            let tip_x = if arrow.touches_wall {
                x0 - CELL_W * 0.5 + 1.0
            } else {
                x0 + 0.5
            };
            let base_x = (tip_x + 8.5).max(x1 - CELL_W * 0.12);
            vec![
                Point { x: tip_x, y: ym },
                Point {
                    x: base_x,
                    y: ym - half_w,
                },
                Point {
                    x: base_x,
                    y: ym + half_w,
                },
            ]
        }
        ArrowDir::Up => {
            let xm = ox + arrow.gx * CELL_W;
            let tip_y = if arrow.touches_bottom_line {
                y0 + 1.0
            } else if arrow.touches_wall {
                y0 - CELL_H * 0.5 + 1.0
            } else {
                y0 + 1.0
            };
            let base_y = (tip_y + 9.0).max(y0 + CELL_H * 0.58);
            vec![
                Point { x: xm, y: tip_y },
                Point {
                    x: xm - half_w,
                    y: base_y,
                },
                Point {
                    x: xm + half_w,
                    y: base_y,
                },
            ]
        }
        ArrowDir::Down => {
            let xm = ox + arrow.gx * CELL_W;
            let tip_y = if arrow.touches_wall {
                y1 + CELL_H * 0.5 - 1.0
            } else {
                y1 - 1.0
            };
            let base_y = (tip_y - 9.0).min(y0 + CELL_H * 0.42);
            vec![
                Point { x: xm, y: tip_y },
                Point {
                    x: xm - half_w,
                    y: base_y,
                },
                Point {
                    x: xm + half_w,
                    y: base_y,
                },
            ]
        }
    };

    let fill = match arrow.style {
        ArrowStyle::Filled => palette.stroke,
        ArrowStyle::Open => palette.opaque_bg,
    };
    canvas.polygon(Polygon {
        color: Some(palette.stroke),
        fill: Some(fill),
        points: pts,
        ..Default::default()
    });
}

fn draw_marker(
    canvas: &mut Canvas,
    marker: &MarkerElem,
    ox: f32,
    oy: f32,
    palette: &SvgbobPalette,
) {
    let cx = ox + (marker.c as f32 + 0.5) * CELL_W;
    let cy = oy + (marker.r as f32 + 0.5) * CELL_H;

    match marker.kind {
        MarkerKind::HollowCircle => {
            canvas.circle(Circle {
                cx,
                cy,
                r: 3.6,
                fill: Some(palette.opaque_bg),
                stroke_color: Some(palette.stroke),
                stroke_width: 1.6,
                ..Default::default()
            });
        }
        MarkerKind::SolidCircle => {
            canvas.circle(Circle {
                cx,
                cy,
                r: 3.6,
                fill: Some(palette.stroke),
                stroke_color: Some(palette.stroke),
                stroke_width: 1.0,
                ..Default::default()
            });
        }
        MarkerKind::SmallBullet => {
            canvas.circle(Circle {
                cx,
                cy,
                r: 2.4,
                fill: Some(palette.stroke),
                stroke_color: None,
                stroke_width: 0.0,
                ..Default::default()
            });
        }
        MarkerKind::HollowDiamond | MarkerKind::SolidDiamond => {
            let r = 4.6;
            let fill = if marker.kind == MarkerKind::SolidDiamond {
                palette.stroke
            } else {
                palette.opaque_bg
            };
            canvas.polygon(Polygon {
                color: Some(palette.stroke),
                fill: Some(fill),
                points: vec![
                    Point { x: cx, y: cy - r },
                    Point { x: cx + r, y: cy },
                    Point { x: cx, y: cy + r },
                    Point { x: cx - r, y: cy },
                ],
                ..Default::default()
            });
        }
    }
}
