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

//! Mermaid `journey` user journey parser and pure-SVG renderer.

use std::collections::HashMap;

use super::super::canvas::Canvas;
use super::super::color::{Color, get_color};
use super::super::component::{Circle, Line, Polygon, RawPath, Rect, Text};
use super::super::diagram::{DiagramRenderContext, FrameSpec};
use super::super::error::{Error, Result};
use super::super::font::{measure_text_width_family, text_ellipsis};
use super::super::limits::{charge_edges_diagram, charge_nodes_diagram};
use super::super::timeline_chart::wrap_text;
use super::super::util::{Point, format_float};
use super::MermaidChart;
use super::preprocess::SourceLine;
use super::style::{ensure_readable_text, mix_color, unquote_text};

const OUTER_PAD: f32 = 12.0;
const LEFT_SCALE_W: f32 = 18.0;
const TASK_W: f32 = 148.0;
const TASK_GAP: f32 = 10.0;
const SECTION_GAP: f32 = 16.0;
const SECTION_HDR_MIN_H: f32 = 34.0;
const SECTION_HDR_PAD_X: f32 = 10.0;
const SECTION_HDR_PAD_Y: f32 = 7.0;
const SECTION_HDR_GAP: f32 = 10.0;
const SEC_FONT: f32 = 13.0;
const SEC_LINE_H: f32 = 17.5;
const SEC_MAX_LINES: usize = 2;

const TASK_MIN_H: f32 = 54.0;
const TASK_PAD_X: f32 = 10.0;
const TASK_PAD_Y: f32 = 8.0;
const TASK_FONT: f32 = 12.5;
const TASK_LINE_H: f32 = 17.0;
const TASK_MAX_LINES: usize = 4;

const LEGEND_FONT: f32 = 11.5;
const LEGEND_DOT_R: f32 = 5.0;
const LEGEND_CHIP_H: f32 = 22.0;
const LEGEND_GAP_X: f32 = 14.0;
const LEGEND_GAP_Y: f32 = 6.0;
const LEGEND_BOTTOM_GAP: f32 = 14.0;

const ACTOR_DOT_R: f32 = 5.5;
const SCORE_BAND_TOP_GAP: f32 = 22.0;
const SCORE_TRACK_H: f32 = 128.0;
const FACE_R: f32 = 13.0;
const AXIS_BOTTOM_GAP: f32 = 16.0;
const SCALE_FONT: f32 = 10.5;

#[derive(Clone, Debug)]
struct JourneyTask {
    title: String,
    score: f32,
    actor_indices: Vec<usize>,
}

#[derive(Clone, Debug)]
struct JourneySection {
    title: Option<String>,
    tasks: Vec<JourneyTask>,
}

#[derive(Clone, Debug)]
struct ParsedJourney {
    title: Option<String>,
    sections: Vec<JourneySection>,
    actors: Vec<String>,
}

fn strip_keyword<'a>(text: &'a str, kw: &str) -> Option<&'a str> {
    if text
        .get(..kw.len())
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(kw))
    {
        let rest = &text[kw.len()..];
        if rest.is_empty() || rest.starts_with(char::is_whitespace) {
            return Some(rest);
        }
    }
    None
}

fn parse_journey(lines: &[SourceLine]) -> Result<ParsedJourney> {
    let mut title: Option<String> = None;
    let mut sections: Vec<JourneySection> = Vec::new();
    let mut actors: Vec<String> = Vec::new();
    let mut actor_map: HashMap<String, usize> = HashMap::new();
    let mut in_acc_descr_block = false;
    let mut total_tasks = 0usize;

    for sl in lines {
        let trimmed = sl.text.trim();
        if trimmed.is_empty() {
            continue;
        }
        if in_acc_descr_block {
            if trimmed.contains('}') {
                in_acc_descr_block = false;
            }
            continue;
        }
        if trimmed.starts_with("accTitle") {
            continue;
        }
        if trimmed.starts_with("accDescr") {
            if trimmed.contains('{') && !trimmed.contains('}') {
                in_acc_descr_block = true;
            }
            continue;
        }
        if let Some(rest) = strip_keyword(trimmed, "title") {
            let t = unquote_text(rest.trim());
            if !t.is_empty() {
                title = Some(t);
            }
            continue;
        }
        if let Some(rest) = strip_keyword(trimmed, "section") {
            let name = unquote_text(rest.trim());
            if name.is_empty() {
                return Err(Error::Mermaid {
                    line: Some(sl.line_no),
                    message: "journey section needs a name".to_string(),
                });
            }
            charge_nodes_diagram("mermaid", Some(sl.line_no), 1, "Mermaid journey section")?;
            sections.push(JourneySection {
                title: Some(name),
                tasks: Vec::new(),
            });
            continue;
        }

        // Task line: `<task>: <score>` or `<task>: <score>: <actor1>, <actor2>`
        let mut parts = trimmed.splitn(3, ':');
        let task_raw = parts.next().unwrap_or("").trim();
        let Some(score_raw) = parts.next() else {
            return Err(Error::Mermaid {
                line: Some(sl.line_no),
                message: format!(
                    "invalid journey task `{trimmed}` (expected `<task>: <score>[: <actors>]`)"
                ),
            });
        };
        let task_title = unquote_text(task_raw);
        if task_title.is_empty() {
            return Err(Error::Mermaid {
                line: Some(sl.line_no),
                message: "journey task needs a title before `:`".to_string(),
            });
        }
        let score_trimmed = score_raw.trim();
        let score = score_trimmed
            .parse::<f32>()
            .ok()
            .filter(|v| v.is_finite() && (0.0..=5.0).contains(v))
            .ok_or_else(|| Error::Mermaid {
                line: Some(sl.line_no),
                message: format!(
                    "invalid journey score `{score_trimmed}` (expected a number between 1 and 5)"
                ),
            })?;

        charge_nodes_diagram("mermaid", Some(sl.line_no), 1, "Mermaid journey task")?;

        let mut actor_indices = Vec::new();
        if let Some(actors_raw) = parts.next() {
            for actor_piece in actors_raw.split(',') {
                let actor = unquote_text(actor_piece.trim());
                if actor.is_empty() {
                    continue;
                }
                let idx = if let Some(&existing) = actor_map.get(&actor) {
                    existing
                } else {
                    charge_nodes_diagram("mermaid", Some(sl.line_no), 1, "Mermaid journey actor")?;
                    let idx = actors.len();
                    actors.push(actor.clone());
                    actor_map.insert(actor, idx);
                    idx
                };
                if !actor_indices.contains(&idx) {
                    charge_edges_diagram(
                        "mermaid",
                        Some(sl.line_no),
                        1,
                        "Mermaid journey actor link",
                    )?;
                    actor_indices.push(idx);
                }
            }
        }

        if sections.is_empty() {
            sections.push(JourneySection {
                title: None,
                tasks: Vec::new(),
            });
        }
        sections.last_mut().unwrap().tasks.push(JourneyTask {
            title: task_title,
            score: score.clamp(1.0, 5.0),
            actor_indices,
        });
        total_tasks += 1;
    }

    if total_tasks == 0 {
        return Err(Error::Mermaid {
            line: lines.first().map(|l| l.line_no),
            message: "journey diagram has no tasks".to_string(),
        });
    }

    Ok(ParsedJourney {
        title,
        sections,
        actors,
    })
}

fn actor_color(ctx: &DiagramRenderContext<'_>, idx: usize) -> Color {
    let colors = &ctx.theme().series.colors;
    if colors.is_empty() {
        const FALLBACK: [&str; 6] = [
            "#5470C6", "#91CC75", "#FAC858", "#EE6666", "#73C0DE", "#3BA272",
        ];
        Color::from(FALLBACK[idx % FALLBACK.len()])
    } else {
        get_color(colors, idx)
    }
}

fn section_accent(ctx: &DiagramRenderContext<'_>, idx: usize) -> Color {
    actor_color(ctx, idx)
}

fn score_face_fill(ctx: &DiagramRenderContext<'_>, score: f32) -> Color {
    let bucket = (score.round() as i32).clamp(1, 5);
    let raw = match bucket {
        1 => Color::from("#EF4444"),
        2 => Color::from("#F97316"),
        3 => Color::from("#EAB308"),
        4 => Color::from("#84CC16"),
        _ => Color::from("#10B981"),
    };
    let ratio = if ctx.palette.is_light { 0.88 } else { 0.80 };
    mix_color(ctx.palette.opaque_bg, raw, ratio)
}

/// Draws a pure-vector 1..=5 mood face so raster outputs do not rely on emoji
/// glyphs absent from the embedded font.
fn draw_score_face(
    canvas: &mut Canvas,
    ctx: &DiagramRenderContext<'_>,
    cx: f32,
    cy: f32,
    score: f32,
) {
    let fill = score_face_fill(ctx, score);
    let features = Color::from("#111827");
    let stroke = mix_color(fill, features, 0.30);

    canvas.circle(Circle {
        cx,
        cy,
        r: FACE_R,
        fill: Some(fill),
        stroke_color: Some(stroke),
        stroke_width: 1.25,
        ..Default::default()
    });

    // Eyes
    let eye_y = cy - 3.2;
    let eye_dx = 4.2;
    for ex in [cx - eye_dx, cx + eye_dx] {
        canvas.circle(Circle {
            cx: ex,
            cy: eye_y,
            r: 1.45,
            fill: Some(features),
            stroke_width: 0.0,
            ..Default::default()
        });
    }

    // Mouth curvature by bucketed score 1..=5
    let bucket = (score.round() as i32).clamp(1, 5);
    let d = match bucket {
        1 => format!(
            "M{} {} Q{} {} {} {}",
            format_float(cx - 5.2),
            format_float(cy + 6.2),
            format_float(cx),
            format_float(cy + 0.4),
            format_float(cx + 5.2),
            format_float(cy + 6.2),
        ),
        2 => format!(
            "M{} {} Q{} {} {} {}",
            format_float(cx - 4.6),
            format_float(cy + 5.0),
            format_float(cx),
            format_float(cy + 2.2),
            format_float(cx + 4.6),
            format_float(cy + 5.0),
        ),
        3 => format!(
            "M{} {} L{} {}",
            format_float(cx - 4.5),
            format_float(cy + 4.0),
            format_float(cx + 4.5),
            format_float(cy + 4.0),
        ),
        4 => format!(
            "M{} {} Q{} {} {} {}",
            format_float(cx - 4.8),
            format_float(cy + 2.8),
            format_float(cx),
            format_float(cy + 6.0),
            format_float(cx + 4.8),
            format_float(cy + 2.8),
        ),
        _ => format!(
            "M{} {} Q{} {} {} {}",
            format_float(cx - 5.2),
            format_float(cy + 2.2),
            format_float(cx),
            format_float(cy + 7.6),
            format_float(cx + 5.2),
            format_float(cy + 2.2),
        ),
    };
    canvas.raw_path(RawPath {
        d,
        stroke: Some(features),
        stroke_width: 1.6,
        stroke_linecap: Some("round"),
        ..Default::default()
    });
}

struct LegendItemLayout {
    actor_idx: usize,
    label: String,
    x: f32,
    y: f32,
}

fn layout_actor_legend(
    ctx: &DiagramRenderContext<'_>,
    actors: &[String],
    avail_w: f32,
) -> (f32, Vec<LegendItemLayout>) {
    if actors.is_empty() {
        return (0.0, Vec::new());
    }
    let mut items = Vec::with_capacity(actors.len());
    let max_label_w = (avail_w - LEGEND_DOT_R * 2.0 - 12.0).max(48.0);
    let mut cur_x = 0.0_f32;
    let mut cur_y = 0.0_f32;

    for (idx, actor) in actors.iter().enumerate() {
        let font_family = ctx.font_family();
        let label = text_ellipsis(font_family, LEGEND_FONT, actor, max_label_w);
        let text_w = measure_text_width_family(font_family, LEGEND_FONT, &label)
            .map(|m| m.width())
            .unwrap_or_else(|_| label.len() as f32 * 6.5);
        let chip_w = LEGEND_DOT_R * 2.0 + 6.0 + text_w;
        if cur_x > 0.0 && cur_x + chip_w > avail_w {
            cur_x = 0.0;
            cur_y += LEGEND_CHIP_H + LEGEND_GAP_Y;
        }
        items.push(LegendItemLayout {
            actor_idx: idx,
            label,
            x: cur_x,
            y: cur_y,
        });
        cur_x += chip_w + LEGEND_GAP_X;
    }

    let total_h = cur_y + LEGEND_CHIP_H + LEGEND_BOTTOM_GAP;
    (total_h, items)
}

fn render_journey(
    ctx: &DiagramRenderContext<'_>,
    ir: &ParsedJourney,
) -> Result<(Canvas, f32, f32)> {
    let font_family = ctx.font_family();
    let title_text = ctx.chrome.resolve_title(ir.title.as_deref());

    let mut sec_widths = Vec::with_capacity(ir.sections.len());
    let mut sec_wrapped = Vec::with_capacity(ir.sections.len());
    let mut has_any_section_title = false;
    let mut max_sec_lines = 1usize;

    let mut task_wrapped_per_sec = Vec::with_capacity(ir.sections.len());
    let mut max_task_lines = 1usize;

    for sec in &ir.sections {
        let col_count = sec.tasks.len().max(1);
        let sec_w = col_count as f32 * TASK_W + (col_count.saturating_sub(1)) as f32 * TASK_GAP;
        sec_widths.push(sec_w);

        if let Some(ref st) = sec.title {
            has_any_section_title = true;
            let lines = wrap_text(
                font_family,
                SEC_FONT,
                st,
                (sec_w - 2.0 * SECTION_HDR_PAD_X).max(40.0),
                SEC_MAX_LINES,
            );
            max_sec_lines = max_sec_lines.max(lines.len());
            sec_wrapped.push(lines);
        } else {
            sec_wrapped.push(Vec::new());
        }

        let mut tws = Vec::with_capacity(sec.tasks.len());
        for task in &sec.tasks {
            let lines = wrap_text(
                font_family,
                TASK_FONT,
                &task.title,
                TASK_W - 2.0 * TASK_PAD_X,
                TASK_MAX_LINES,
            );
            max_task_lines = max_task_lines.max(lines.len());
            tws.push(lines);
        }
        task_wrapped_per_sec.push(tws);
    }

    let sections_w: f32 =
        sec_widths.iter().sum::<f32>() + (ir.sections.len().saturating_sub(1)) as f32 * SECTION_GAP;
    let diagram_body_w = (LEFT_SCALE_W + sections_w + 2.0 * OUTER_PAD).max(280.0);
    let (content_w, _) =
        ctx.chrome
            .compute_canvas_width(title_text.as_deref(), diagram_body_w, 0.0, true);

    let base = ctx.base();
    let legend_avail_w =
        (content_w - base.margin.left - base.margin.right - 2.0 * OUTER_PAD).max(160.0);
    let (legend_h, legend_items) = layout_actor_legend(ctx, &ir.actors, legend_avail_w);

    let section_hdr_h = if has_any_section_title {
        (2.0 * SECTION_HDR_PAD_Y + max_sec_lines as f32 * SEC_LINE_H).max(SECTION_HDR_MIN_H)
    } else {
        0.0
    };
    let section_gap_y = if has_any_section_title {
        SECTION_HDR_GAP
    } else {
        0.0
    };
    let task_card_h =
        (2.0 * TASK_PAD_Y + max_task_lines as f32 * TASK_LINE_H + 6.0).max(TASK_MIN_H);

    let diagram_h = OUTER_PAD
        + legend_h
        + section_hdr_h
        + section_gap_y
        + task_card_h
        + SCORE_BAND_TOP_GAP
        + SCORE_TRACK_H
        + AXIS_BOTTOM_GAP
        + OUTER_PAD;

    let framed = ctx.frame(FrameSpec::engine(
        diagram_body_w,
        diagram_h,
        ir.title.as_deref(),
    ));
    let mut body = framed.canvas.child_left_top(super::super::util::Box {
        left: base.margin.left + framed.center_shift,
        top: base.margin.top + framed.header_h,
        ..Default::default()
    });

    let origin_x = OUTER_PAD;
    let mut cur_y = OUTER_PAD;

    // 1. Actor legend strip
    if !legend_items.is_empty() {
        for item in &legend_items {
            let cx = origin_x + item.x + LEGEND_DOT_R;
            let cy = cur_y + item.y + LEGEND_CHIP_H * 0.5;
            let fill = actor_color(ctx, item.actor_idx);
            body.circle(Circle {
                cx,
                cy,
                r: LEGEND_DOT_R,
                fill: Some(fill),
                stroke_color: Some(ctx.palette.opaque_bg),
                stroke_width: 1.0,
                ..Default::default()
            });
            body.text(Text {
                text: item.label.clone(),
                font_family: Some(font_family.to_string()),
                font_size: Some(LEGEND_FONT),
                font_color: Some(ctx.palette.text_color),
                x: Some(origin_x + item.x + LEGEND_DOT_R * 2.0 + 6.0),
                y: Some(cy),
                dominant_baseline: Some("central".to_string()),
                ..Default::default()
            });
        }
        cur_y += legend_h;
    }

    let track_origin_x = origin_x + LEFT_SCALE_W;
    let sec_y = cur_y;
    let task_y = sec_y + section_hdr_h + section_gap_y;
    let track_top = task_y + task_card_h + SCORE_BAND_TOP_GAP;
    let score_top_y = track_top + FACE_R + 4.0;
    let score_bot_y = track_top + SCORE_TRACK_H - FACE_R - 4.0;
    let axis_y = track_top + SCORE_TRACK_H + 4.0;

    let y_for_score = |score: f32| -> f32 {
        let clamped = score.clamp(1.0, 5.0);
        let t = (clamped - 1.0) / 4.0;
        score_bot_y - t * (score_bot_y - score_top_y)
    };

    // 2. Horizontal track grid lines & axis arrow
    let track_end_x = track_origin_x + sections_w + 8.0;
    let guide_color = mix_color(ctx.palette.opaque_bg, ctx.palette.muted_text, 0.35);
    for (score_val, label, dashed) in [
        (5.0_f32, "5", Some("2,4")),
        (3.0_f32, "3", Some("5,4")),
        (1.0_f32, "1", Some("2,4")),
    ] {
        let gy = y_for_score(score_val);
        body.line(Line {
            color: Some(guide_color),
            stroke_width: if (score_val - 3.0).abs() < 0.1 {
                1.1
            } else {
                0.8
            },
            left: track_origin_x,
            top: gy,
            right: track_end_x,
            bottom: gy,
            stroke_dash_array: dashed.map(str::to_string),
            ..Default::default()
        });
        body.text(Text {
            text: label.to_string(),
            font_family: Some(font_family.to_string()),
            font_size: Some(SCALE_FONT),
            font_color: Some(ctx.palette.muted_text),
            x: Some(origin_x + LEFT_SCALE_W - 6.0),
            y: Some(gy),
            text_anchor: Some("end".to_string()),
            dominant_baseline: Some("central".to_string()),
            ..Default::default()
        });
    }

    // Bottom horizontal journey arrow
    let axis_right = track_end_x;
    body.line(Line {
        color: Some(ctx.palette.edge_stroke),
        stroke_width: 1.4,
        left: track_origin_x,
        top: axis_y,
        right: axis_right - 6.0,
        bottom: axis_y,
        stroke_dash_array: None,
        ..Default::default()
    });
    body.polygon(Polygon {
        fill: Some(ctx.palette.edge_stroke),
        points: vec![
            Point::from((axis_right, axis_y)),
            Point::from((axis_right - 8.0, axis_y - 4.0)),
            Point::from((axis_right - 8.0, axis_y + 4.0)),
        ],
        ..Default::default()
    });

    // 3. Sections, tasks, drop-lines, actor badges, and score faces
    let mut sec_x = track_origin_x;
    let mut global_task_idx = 0usize;
    for (s_idx, sec) in ir.sections.iter().enumerate() {
        let sec_w = sec_widths[s_idx];
        let accent = section_accent(ctx, s_idx);
        let sec_fill = mix_color(
            ctx.palette.opaque_bg,
            accent,
            if ctx.palette.is_light { 0.22 } else { 0.34 },
        );
        let sec_stroke = mix_color(
            ctx.palette.opaque_bg,
            accent,
            if ctx.palette.is_light { 0.55 } else { 0.65 },
        );
        let task_fill = mix_color(
            ctx.palette.opaque_bg,
            accent,
            if ctx.palette.is_light { 0.08 } else { 0.16 },
        );
        let task_stroke = mix_color(
            ctx.palette.opaque_bg,
            accent,
            if ctx.palette.is_light { 0.45 } else { 0.55 },
        );

        if sec.title.is_some() {
            let sec_group = ctx.open_group(&mut body, Some(global_task_idx), sec.title.as_deref());
            body.rect(Rect {
                left: sec_x,
                top: sec_y,
                width: sec_w,
                height: section_hdr_h,
                rx: Some(6.0),
                ry: Some(6.0),
                fill: Some(sec_fill.into()),
                color: Some(sec_stroke),
                stroke_width: Some(1.0),
                ..Default::default()
            });
            let lines = &sec_wrapped[s_idx];
            let sec_fg = ensure_readable_text(sec_fill, ctx.palette.text_color);
            let total_text_h = lines.len() as f32 * SEC_LINE_H;
            let text_top = sec_y + (section_hdr_h - total_text_h) * 0.5;
            for (li, ltxt) in lines.iter().enumerate() {
                body.text(Text {
                    text: ltxt.clone(),
                    font_family: Some(font_family.to_string()),
                    font_size: Some(SEC_FONT),
                    font_weight: Some("bold".to_string()),
                    font_color: Some(sec_fg),
                    x: Some(sec_x + sec_w * 0.5),
                    y: Some(text_top + (li as f32 + 0.5) * SEC_LINE_H),
                    text_anchor: Some("middle".to_string()),
                    dominant_baseline: Some("central".to_string()),
                    ..Default::default()
                });
            }
            ctx.close_group(&mut body, sec_group);
        }

        let mut task_x = sec_x;
        let task_fg = ensure_readable_text(task_fill, ctx.palette.text_color);
        for (t_idx, task) in sec.tasks.iter().enumerate() {
            let task_step = global_task_idx;
            global_task_idx += 1;
            let task_cx = task_x + TASK_W * 0.5;
            let face_cy = y_for_score(task.score);
            let score_str = format_float(task.score);
            let actors: Vec<&str> = task
                .actor_indices
                .iter()
                .filter_map(|&ai| ir.actors.get(ai).map(String::as_str))
                .collect();
            let task_tip = if actors.is_empty() {
                format!("{} (score: {})", task.title, score_str)
            } else {
                format!(
                    "{} (score: {}, actors: {})",
                    task.title,
                    score_str,
                    actors.join(", ")
                )
            };
            let task_group = ctx.open_group(&mut body, Some(task_step), Some(&task_tip));

            // Vertical dashed connector from task card down to score face
            body.line(Line {
                color: Some(mix_color(
                    ctx.palette.opaque_bg,
                    ctx.palette.edge_stroke,
                    0.75,
                )),
                stroke_width: 1.1,
                left: task_cx,
                top: task_y + task_card_h + 6.0,
                right: task_cx,
                bottom: face_cy - FACE_R,
                stroke_dash_array: Some("4,3".to_string()),
                ..Default::default()
            });

            // Task box
            body.rect(Rect {
                left: task_x,
                top: task_y,
                width: TASK_W,
                height: task_card_h,
                rx: Some(6.0),
                ry: Some(6.0),
                fill: Some(task_fill.into()),
                color: Some(task_stroke),
                stroke_width: Some(1.0),
                ..Default::default()
            });

            let tlines = &task_wrapped_per_sec[s_idx][t_idx];
            let block_h = tlines.len() as f32 * TASK_LINE_H;
            let block_top = task_y + (task_card_h - block_h) * 0.5 - 2.0;
            for (li, ltxt) in tlines.iter().enumerate() {
                body.text(Text {
                    text: ltxt.clone(),
                    font_family: Some(font_family.to_string()),
                    font_size: Some(TASK_FONT),
                    font_color: Some(task_fg),
                    x: Some(task_cx),
                    y: Some(block_top + (li as f32 + 0.5) * TASK_LINE_H),
                    text_anchor: Some("middle".to_string()),
                    dominant_baseline: Some("central".to_string()),
                    ..Default::default()
                });
            }

            // Actor circles anchored along bottom border of task card
            if !task.actor_indices.is_empty() {
                let count = task.actor_indices.len();
                let step = if count > 1 {
                    ((TASK_W - 24.0) / (count as f32 - 1.0)).min(14.0)
                } else {
                    0.0
                };
                let start_cx = task_cx - 0.5 * step * (count.saturating_sub(1) as f32);
                for (ai, &actor_idx) in task.actor_indices.iter().enumerate() {
                    body.circle(Circle {
                        cx: start_cx + ai as f32 * step,
                        cy: task_y + task_card_h,
                        r: ACTOR_DOT_R,
                        fill: Some(actor_color(ctx, actor_idx)),
                        stroke_color: Some(ctx.palette.opaque_bg),
                        stroke_width: 1.5,
                        ..Default::default()
                    });
                }
            }

            // Vector face indicator for task satisfaction score
            draw_score_face(&mut body, ctx, task_cx, face_cy, task.score);
            ctx.close_group(&mut body, task_group);

            task_x += TASK_W + TASK_GAP;
        }

        sec_x += sec_w + SECTION_GAP;
    }

    Ok((framed.canvas, framed.out_w, framed.out_h))
}

pub(crate) fn render(
    chart: &MermaidChart,
    theme_name: &str,
    fm_title: Option<&str>,
    lines: &[SourceLine],
) -> Result<(Canvas, f32, f32)> {
    let mut ir = parse_journey(lines)?;
    if ir.title.is_none() {
        ir.title = fm_title.map(str::to_string);
    }
    let ctx = chart.prepare_context(theme_name);
    render_journey(&ctx, &ir)
}

#[cfg(test)]
mod tests {
    use super::super::preprocess::preprocess;
    use super::*;

    #[test]
    fn renders_journey_sections_actors_and_vector_faces() {
        let src = r#"
journey
    title My working day
    section Go to work
      Make tea: 5: Me
      Go upstairs: 3: Me
      Do work: 1: Me, Cat
    section Go home
      Go downstairs: 5: Me
      Sit down: 5: Me, Dog
"#;
        let prep = preprocess(src).unwrap();
        let chart = MermaidChart::new(src);
        let (canvas, w, h) = render(&chart, "light", prep.title.as_deref(), &prep.lines).unwrap();
        let svg = canvas.svg().unwrap();
        assert!(svg.starts_with("<svg") && w > 400.0 && h > 200.0);
        assert!(svg.contains("My working day"));
        assert!(svg.contains("Go to work"));
        assert!(svg.contains("Make tea"));
        assert!(svg.contains("Cat"));
        assert!(svg.contains("<path"));
        // Verify no emoji glyphs sneak into the SVG output.
        assert!(!svg.contains('😀') && !svg.contains('😐') && !svg.contains('😞'));
    }

    #[test]
    fn renders_journey_without_section_or_actors() {
        let src = "journey\n  Start: 4\n  Finish: 2\n";
        let prep = preprocess(src).unwrap();
        let chart = MermaidChart::new(src);
        let (canvas, _, _) = render(&chart, "dark", prep.title.as_deref(), &prep.lines).unwrap();
        let svg = canvas.svg().unwrap();
        assert!(svg.contains("Start"));
        assert!(svg.contains("Finish"));
    }

    #[test]
    fn rejects_invalid_journey_score_with_line_number() {
        let src = "journey\n  section S\n    Bad task: high: Me";
        let prep = preprocess(src).unwrap();
        let err = parse_journey(&prep.lines).unwrap_err().to_string();
        assert!(err.contains("line 3"), "{err}");
    }
}
