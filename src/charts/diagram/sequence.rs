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

//! Sequence diagram intermediate representation and pure-SVG renderer.

use std::collections::HashMap;

use super::super::canvas::Canvas;
use super::super::color::Color;
use super::super::component::{Circle, Line, Polygon, RawPath, Rect};
use super::super::error::{Error, Result};
use super::super::util::{Box as MarginBox, Point, format_float};
use super::style::{
    EDGE_STROKE_WIDTH, NODE_RADIUS, NODE_STROKE_WIDTH, ensure_readable_text, mix_color,
};
use super::text::{FormattedText, draw_multiline_text, format_and_measure};
use super::{DiagramRenderContext, plain_formatted_text};

const PARTICIPANT_PAD_X: f32 = 16.0;
const PARTICIPANT_MIN_W: f32 = 84.0;
const BASE_COL_GAP: f32 = 38.0;
const ACT_WIDTH: f32 = 10.0;
const ACT_OFFSET: f32 = 5.0;
const BLOCK_INSET_X: f32 = 14.0;
const BLOCK_HEADER_H: f32 = 24.0;
const SELF_LOOP_W: f32 = 38.0;
const SELF_LOOP_H: f32 = 24.0;
const CANVAS_PAD: f32 = 24.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ParticipantKind {
    Participant,
    Actor,
}

#[derive(Clone, Debug)]
pub(crate) struct SeqParticipant {
    pub(crate) label: String,
    pub(crate) kind: ParticipantKind,
    pub(crate) box_idx: Option<usize>,
    pub(crate) created: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct SeqBox {
    pub(crate) title: String,
    pub(crate) color: Option<Color>,
    pub(crate) members: Vec<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ArrowHead {
    Filled,
    Open,
    Cross,
    #[cfg_attr(not(feature = "mermaid"), allow(dead_code))]
    Async,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ArrowSpec {
    pub(crate) dashed: bool,
    pub(crate) bidirectional: bool,
    pub(crate) head: ArrowHead,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NotePos {
    LeftOf,
    RightOf,
    Over,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BlockKind {
    Alt,
    Opt,
    Loop,
    Par,
    Critical,
    Break,
    Rect,
}

impl BlockKind {
    pub(crate) fn keyword(&self) -> &'static str {
        match self {
            Self::Alt => "alt",
            Self::Opt => "opt",
            Self::Loop => "loop",
            Self::Par => "par",
            Self::Critical => "critical",
            Self::Break => "break",
            Self::Rect => "rect",
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) enum SeqEvent {
    Message {
        from: usize,
        to: usize,
        arrow: ArrowSpec,
        text: String,
        activate_to: bool,
        deactivate_from: bool,
    },
    Note {
        pos: NotePos,
        from: usize,
        to: usize,
        text: String,
    },
    Activate(usize),
    Deactivate(usize),
    Create(usize),
    Destroy(usize),
    BlockStart {
        kind: BlockKind,
        label: String,
        rect_color: Option<Color>,
    },
    BlockDivider {
        label: String,
    },
    BlockEnd,
}

pub(crate) struct ParsedSequence {
    pub(crate) title: Option<String>,
    pub(crate) autonumber: bool,
    pub(crate) participants: Vec<SeqParticipant>,
    pub(crate) participant_map: HashMap<String, usize>,
    pub(crate) boxes: Vec<SeqBox>,
    pub(crate) events: Vec<SeqEvent>,
}

#[derive(Clone, Debug)]
struct ActivationSpan {
    participant: usize,
    level: usize,
    start_y: f32,
    end_y: f32,
    start_step: usize,
}

#[derive(Clone, Debug)]
struct LaidOutBlock {
    kind: BlockKind,
    label: String,
    rect_color: Option<Color>,
    depth: usize,
    left: f32,
    right: f32,
    min_x: f32,
    max_x: f32,
    top: f32,
    bottom: f32,
    dividers: Vec<(f32, String)>,
    start_step: usize,
}

enum PositionedEvent {
    Message {
        from: usize,
        to: usize,
        arrow: ArrowSpec,
        y: f32,
        text: FormattedText,
        created_target: Option<usize>,
        step: usize,
    },
    Note {
        pos: NotePos,
        from: usize,
        to: usize,
        top_y: f32,
        height: f32,
        text: FormattedText,
        step: usize,
    },
    Destroy {
        participant: usize,
        y: f32,
        step: usize,
    },
}

fn draw_actor_icon(c: &mut Canvas, cx: f32, top_y: f32, fill: Color, stroke: Color) {
    let head_r = 9.0;
    let head_cy = top_y + head_r + 2.0;
    c.circle(Circle {
        cx,
        cy: head_cy,
        r: head_r,
        fill: Some(fill),
        stroke_color: Some(stroke),
        stroke_width: 1.2,
        ..Default::default()
    });
    let neck_y = head_cy + head_r;
    let hip_y = neck_y + 15.0;
    let arm_y = neck_y + 5.0;
    let foot_y = hip_y + 12.0;
    for (x1, y1, x2, y2) in [
        (cx, neck_y, cx, hip_y),
        (cx - 12.0, arm_y, cx + 12.0, arm_y),
        (cx, hip_y, cx - 10.0, foot_y),
        (cx, hip_y, cx + 10.0, foot_y),
    ] {
        c.line(Line {
            color: Some(stroke),
            stroke_width: 1.2,
            left: x1,
            top: y1,
            right: x2,
            bottom: y2,
            ..Default::default()
        });
    }
}

fn draw_participant_box(
    c: &mut Canvas,
    p: &SeqParticipant,
    ft: &FormattedText,
    pos: (f32, f32),
    size: (f32, f32),
    actor_colors: (Color, Color, Color, Color),
    font: (&str, f32),
) {
    let (cx, top_y) = pos;
    let (box_w, box_h) = size;
    let (actor_fill, actor_stroke, participant_text, actor_label_text) = actor_colors;
    let (font_family, font_size) = font;
    match p.kind {
        ParticipantKind::Participant => {
            c.rect(Rect {
                left: cx - box_w * 0.5,
                top: top_y,
                width: box_w,
                height: box_h,
                rx: Some(NODE_RADIUS),
                ry: Some(NODE_RADIUS),
                fill: Some(actor_fill.into()),
                color: Some(actor_stroke),
                stroke_width: Some(NODE_STROKE_WIDTH),
                ..Default::default()
            });
            draw_multiline_text(
                c,
                cx,
                top_y + box_h * 0.5,
                ft,
                font_family,
                font_size,
                participant_text,
                "middle",
                false,
            );
        }
        ParticipantKind::Actor => {
            draw_actor_icon(c, cx, top_y, actor_fill, actor_stroke);
            draw_multiline_text(
                c,
                cx,
                top_y + 48.0 + ft.height * 0.5,
                ft,
                font_family,
                font_size,
                actor_label_text,
                "middle",
                false,
            );
        }
    }
}

fn draw_seq_arrow_head(
    c: &mut Canvas,
    tip_x: f32,
    y: f32,
    dir_x: f32, // +1.0 pointing right, -1.0 pointing left
    head: ArrowHead,
    color: Color,
) {
    let len = 9.0;
    let half_h = 4.5;
    let bx = tip_x - dir_x * len;
    match head {
        ArrowHead::Filled => {
            c.polygon(Polygon {
                points: vec![
                    Point::from((tip_x, y)),
                    Point::from((bx, y - half_h)),
                    Point::from((bx, y + half_h)),
                ],
                fill: Some(color),
                color: None,
                ..Default::default()
            });
        }
        ArrowHead::Open => {
            for dy in [-half_h, half_h] {
                c.line(Line {
                    color: Some(color),
                    stroke_width: 1.6,
                    left: bx,
                    top: y + dy,
                    right: tip_x,
                    bottom: y,
                    ..Default::default()
                });
            }
        }
        ArrowHead::Cross => {
            let cx = tip_x - dir_x * 5.0;
            let r = 4.5;
            for (dy1, dy2) in [(-r, r), (r, -r)] {
                c.line(Line {
                    color: Some(color),
                    stroke_width: 1.8,
                    left: cx - r,
                    top: y + dy1,
                    right: cx + r,
                    bottom: y + dy2,
                    ..Default::default()
                });
            }
        }
        ArrowHead::Async => {
            c.line(Line {
                color: Some(color),
                stroke_width: 1.6,
                left: bx,
                top: y - half_h,
                right: tip_x,
                bottom: y,
                ..Default::default()
            });
        }
    }
}

/// Options controlling sequence diagram rendering.
#[derive(Clone, Debug)]
pub(crate) struct SequenceOptions {
    pub(crate) font_size: Option<f32>,
    pub(crate) mirror_actors: bool,
}

impl Default for SequenceOptions {
    fn default() -> Self {
        Self {
            font_size: None,
            mirror_actors: true,
        }
    }
}

pub(crate) fn render(
    ctx: &DiagramRenderContext<'_>,
    seq: &ParsedSequence,
    options: &SequenceOptions,
) -> Result<(Canvas, f32, f32)> {
    if seq.participants.is_empty() {
        return Err(Error::Params {
            message: "sequenceDiagram has no participants or messages".to_string(),
        });
    }

    let palette = ctx.palette;
    let font_family = ctx.font_family;
    let mirror_actors = options.mirror_actors;
    let font_size = options.font_size.unwrap_or(13.5_f32);
    let msg_font_size = options
        .font_size
        .map(|s| (s - 1.0).max(8.0))
        .unwrap_or(12.5_f32);
    let note_font_size = options
        .font_size
        .map(|s| (s - 1.5).max(8.0))
        .unwrap_or(12.0_f32);

    let n = seq.participants.len();
    let has_actor = seq
        .participants
        .iter()
        .any(|p| p.kind == ParticipantKind::Actor);

    let p_labels: Vec<FormattedText> = seq
        .participants
        .iter()
        .map(|p| format_and_measure(&p.label, font_family, font_size))
        .collect();
    let p_widths: Vec<f32> = p_labels
        .iter()
        .map(|ft| (ft.width + PARTICIPANT_PAD_X * 2.0).max(PARTICIPANT_MIN_W))
        .collect();
    let max_label_h = p_labels.iter().map(|ft| ft.height).fold(18.0_f32, f32::max);
    let box_h = (max_label_h + 18.0).max(38.0);
    let participant_slot_h = if has_actor {
        (48.0 + max_label_h + 6.0).max(box_h)
    } else {
        box_h
    };

    // Pre-measure event texts and compute column distances.
    let mut dists: Vec<f32> = (0..n.saturating_sub(1))
        .map(|i| (p_widths[i] + p_widths[i + 1]) * 0.5 + BASE_COL_GAP)
        .collect();

    let mut msg_counter = 0usize;
    let mut measured_events: Vec<Option<FormattedText>> = Vec::with_capacity(seq.events.len());
    let mut left_overhang = p_widths[0] * 0.5;
    let mut right_overhang = p_widths[n - 1] * 0.5;
    let mut max_depth = 0usize;
    let mut cur_depth = 0usize;

    for ev in &seq.events {
        match ev {
            SeqEvent::BlockStart { .. } => {
                cur_depth += 1;
                max_depth = max_depth.max(cur_depth);
                measured_events.push(None);
            }
            SeqEvent::BlockEnd => {
                cur_depth = cur_depth.saturating_sub(1);
                measured_events.push(None);
            }
            SeqEvent::Message { from, to, text, .. } => {
                let num = if seq.autonumber {
                    msg_counter += 1;
                    Some(msg_counter)
                } else {
                    None
                };
                let full_text = match num {
                    Some(k) if !text.is_empty() => format!("{k}. {text}"),
                    Some(k) => format!("{k}"),
                    None => text.clone(),
                };
                let ft = format_and_measure(&full_text, font_family, msg_font_size);
                if from != to {
                    let lo = (*from).min(*to);
                    let hi = (*from).max(*to);
                    let current: f32 = dists[lo..hi].iter().sum();
                    let create_extra = if seq.participants[*to].created {
                        p_widths[*to] * 0.5
                    } else {
                        0.0
                    };
                    let needed = ft.width + 44.0 + create_extra;
                    if needed > current {
                        let extra = (needed - current) / (hi - lo) as f32;
                        for d in &mut dists[lo..hi] {
                            *d += extra;
                        }
                    }
                } else if *from == n - 1 {
                    right_overhang = right_overhang.max(SELF_LOOP_W + ft.width + 20.0);
                } else {
                    let needed = SELF_LOOP_W + ft.width + 28.0;
                    if dists[*from] < needed {
                        dists[*from] = needed;
                    }
                }
                measured_events.push(Some(ft));
            }
            SeqEvent::Note {
                pos,
                from,
                to,
                text,
            } => {
                let ft = format_and_measure(text, font_family, note_font_size);
                let note_w = (ft.width + 24.0).max(60.0);
                match pos {
                    NotePos::LeftOf => {
                        if *from == 0 {
                            left_overhang = left_overhang.max(note_w + 24.0);
                        } else if dists[*from - 1] < note_w + 30.0 {
                            dists[*from - 1] = note_w + 30.0;
                        }
                    }
                    NotePos::RightOf => {
                        if *from == n - 1 {
                            right_overhang = right_overhang.max(note_w + 24.0);
                        } else if dists[*from] < note_w + 30.0 {
                            dists[*from] = note_w + 30.0;
                        }
                    }
                    NotePos::Over => {
                        let lo = (*from).min(*to);
                        let hi = (*from).max(*to);
                        if lo == hi {
                            if lo == 0 {
                                left_overhang = left_overhang.max(note_w * 0.5);
                            }
                            if lo == n - 1 {
                                right_overhang = right_overhang.max(note_w * 0.5);
                            }
                        } else {
                            let span: f32 = dists[lo..hi].iter().sum();
                            if span + 40.0 < note_w {
                                let extra = (note_w - span - 40.0) / (hi - lo) as f32;
                                for d in &mut dists[lo..hi] {
                                    *d += extra;
                                }
                            }
                        }
                    }
                }
                measured_events.push(Some(ft));
            }
            _ => measured_events.push(None),
        }
    }

    let box_header_pad = if seq.boxes.iter().any(|b| !b.title.is_empty()) {
        26.0
    } else if !seq.boxes.is_empty() {
        10.0
    } else {
        0.0
    };
    let block_pad = max_depth as f32 * BLOCK_INSET_X + if max_depth > 0 { 12.0 } else { 0.0 };
    left_overhang += block_pad;
    right_overhang += block_pad;

    let mut col_x = vec![0.0_f32; n];
    col_x[0] = CANVAS_PAD + left_overhang;
    for i in 0..dists.len() {
        col_x[i + 1] = col_x[i] + dists[i];
    }
    let content_w_inner = col_x[n - 1] + right_overhang + CANVAS_PAD;

    // Row Y layout.
    let top_participant_y = CANVAS_PAD + box_header_pad;
    let lifeline_top = top_participant_y + participant_slot_h;
    let mut y = lifeline_top + 22.0;

    let mut act_stacks: Vec<Vec<(f32, usize)>> = vec![Vec::new(); n];
    let mut act_spans: Vec<ActivationSpan> = Vec::new();
    // Horizontal spans of participant `box` groups (as drawn below), used to
    // keep combined-fragment frames from cutting through a box border.
    let box_spans: Vec<(f32, f32)> = seq
        .boxes
        .iter()
        .filter(|b| !b.members.is_empty())
        .map(|b| {
            let lo = b
                .members
                .iter()
                .map(|&m| col_x[m] - p_widths[m] * 0.5)
                .fold(f32::MAX, f32::min);
            let hi = b
                .members
                .iter()
                .map(|&m| col_x[m] + p_widths[m] * 0.5)
                .fold(f32::MIN, f32::max);
            (lo - 8.0, hi + 8.0)
        })
        .collect();
    let mut active_blocks: Vec<LaidOutBlock> = Vec::new();
    let mut finished_blocks: Vec<LaidOutBlock> = Vec::new();
    let mut positioned_events: Vec<PositionedEvent> = Vec::new();
    let mut created_box_top: Vec<Option<f32>> = vec![None; n];
    let mut created_step: Vec<Option<usize>> = vec![None; n];
    let mut lifeline_start: Vec<f32> = vec![lifeline_top; n];
    let mut destroyed_y: Vec<Option<f32>> = vec![None; n];
    let mut pending_create: Option<usize> = None;
    let mut pending_destroy: Option<usize> = None;
    let mut event_step = 1usize;

    let participant_h_of = |p_idx: usize| -> f32 {
        if seq.participants[p_idx].kind == ParticipantKind::Actor {
            participant_slot_h
        } else {
            box_h
        }
    };

    let start_act = |p: usize, start_y: f32, step: usize, stacks: &mut Vec<Vec<(f32, usize)>>| {
        stacks[p].push((start_y, step));
    };
    let end_act = |p: usize,
                   end_y: f32,
                   stacks: &mut Vec<Vec<(f32, usize)>>,
                   spans: &mut Vec<ActivationSpan>| {
        if let Some((start_y, start_step)) = stacks[p].pop() {
            spans.push(ActivationSpan {
                participant: p,
                level: stacks[p].len(),
                start_y,
                end_y: end_y.max(start_y + 10.0),
                start_step,
            });
        }
    };

    let expand_blocks = |blocks: &mut [LaidOutBlock], x_lo: f32, x_hi: f32| {
        for b in blocks.iter_mut() {
            b.min_x = b.min_x.min(x_lo);
            b.max_x = b.max_x.max(x_hi);
        }
    };

    for (ev, ft_opt) in seq.events.iter().zip(measured_events) {
        match ev {
            SeqEvent::BlockStart {
                kind,
                label,
                rect_color,
            } => {
                let depth = active_blocks.len();
                let inset = depth as f32 * BLOCK_INSET_X;
                let left = CANVAS_PAD + inset;
                let right = content_w_inner - CANVAS_PAD - inset;
                active_blocks.push(LaidOutBlock {
                    kind: *kind,
                    label: label.clone(),
                    rect_color: *rect_color,
                    depth,
                    left,
                    right,
                    min_x: f32::INFINITY,
                    max_x: f32::NEG_INFINITY,
                    top: y,
                    bottom: y,
                    dividers: Vec::new(),
                    start_step: event_step,
                });
                y += if *kind == BlockKind::Rect {
                    12.0
                } else {
                    BLOCK_HEADER_H + 10.0
                };
            }
            SeqEvent::BlockDivider { label } => {
                if let Some(b) = active_blocks.last_mut() {
                    b.dividers.push((y, label.clone()));
                }
                y += BLOCK_HEADER_H + 8.0;
            }
            SeqEvent::BlockEnd => {
                y += 10.0;
                if let Some(mut b) = active_blocks.pop() {
                    b.bottom = y;
                    if b.min_x.is_finite() && b.max_x.is_finite() {
                        let pad = 18.0;
                        let mut left = (b.min_x - pad).max(CANVAS_PAD);
                        let mut right = (b.max_x + pad).min(content_w_inner - CANVAS_PAD);
                        // Ensure header tab + condition label and divider labels fit inside the frame.
                        let mut min_label_w = 0.0_f32;
                        if b.kind != BlockKind::Rect {
                            let kw_ft = format_and_measure(b.kind.keyword(), font_family, 12.0);
                            let tab_w = (kw_ft.width + 20.0).max(46.0);
                            let hdr_w = if !b.label.is_empty() {
                                let lbl = format!("[{}]", b.label);
                                format_and_measure(&lbl, font_family, 12.0).width + 24.0
                            } else {
                                12.0
                            };
                            min_label_w = min_label_w.max(tab_w + hdr_w);
                            for (_, dlbl) in &b.dividers {
                                if !dlbl.is_empty() {
                                    let lbl = format!("[{dlbl}]");
                                    let dw =
                                        format_and_measure(&lbl, font_family, 12.0).width + 32.0;
                                    min_label_w = min_label_w.max(dw);
                                }
                            }
                        }
                        if right - left < min_label_w {
                            right = (left + min_label_w).min(content_w_inner - CANVAS_PAD);
                            if right - left < min_label_w {
                                left = (right - min_label_w).max(CANVAS_PAD);
                            }
                        }
                        // Keep fragment vertical borders clear of participant `box`
                        // borders without forcing the frame across unrelated boxes.
                        const BOX_CLEAR: f32 = 8.0;
                        for _ in 0..=box_spans.len() {
                            let mut changed = false;
                            for &(bl, br) in &box_spans {
                                if (left - bl).abs() < BOX_CLEAR {
                                    left = (bl - BOX_CLEAR).max(2.0);
                                    changed = true;
                                } else if (left - br).abs() < BOX_CLEAR {
                                    left = (br + BOX_CLEAR).min(b.min_x - pad).max(2.0);
                                    if (left - br).abs() < BOX_CLEAR {
                                        left = (bl - BOX_CLEAR).max(2.0);
                                    }
                                    changed = true;
                                }
                                if (right - br).abs() < BOX_CLEAR {
                                    right = br + BOX_CLEAR;
                                    changed = true;
                                } else if (right - bl).abs() < BOX_CLEAR {
                                    right = (bl - BOX_CLEAR).max(b.max_x + pad);
                                    if (right - bl).abs() < BOX_CLEAR {
                                        right = br + BOX_CLEAR;
                                    }
                                    changed = true;
                                }
                            }
                            if !changed {
                                break;
                            }
                        }
                        b.left = left;
                        b.right = right;
                        // Propagate outer margin to any enclosing parent fragment.
                        if let Some(parent) = active_blocks.last_mut() {
                            parent.min_x = parent.min_x.min(left - BLOCK_INSET_X);
                            parent.max_x = parent.max_x.max(right + BLOCK_INSET_X);
                        }
                    }
                    finished_blocks.push(b);
                }
                y += 12.0;
            }
            SeqEvent::Activate(p) => {
                expand_blocks(&mut active_blocks, col_x[*p] - 12.0, col_x[*p] + 12.0);
                start_act(*p, y, event_step, &mut act_stacks);
            }
            SeqEvent::Deactivate(p) => {
                expand_blocks(&mut active_blocks, col_x[*p] - 12.0, col_x[*p] + 12.0);
                end_act(*p, y, &mut act_stacks, &mut act_spans);
            }
            SeqEvent::Create(p) => {
                expand_blocks(
                    &mut active_blocks,
                    col_x[*p] - p_widths[*p] * 0.5,
                    col_x[*p] + p_widths[*p] * 0.5,
                );
                if let Some(prev) = pending_create.replace(*p) {
                    let ph = participant_h_of(prev);
                    created_box_top[prev] = Some(y);
                    created_step[prev] = Some(event_step);
                    lifeline_start[prev] = y + ph;
                    y += ph + 14.0;
                }
            }
            SeqEvent::Destroy(p) => {
                expand_blocks(&mut active_blocks, col_x[*p] - 12.0, col_x[*p] + 12.0);
                if let Some(prev) = pending_destroy.replace(*p) {
                    let dy = y + 6.0;
                    destroyed_y[prev] = Some(dy);
                    positioned_events.push(PositionedEvent::Destroy {
                        participant: prev,
                        y: dy,
                        step: event_step,
                    });
                    event_step += 1;
                    y += 14.0;
                }
            }
            SeqEvent::Message {
                from,
                to,
                arrow,
                activate_to,
                deactivate_from,
                ..
            } => {
                let ft =
                    ft_opt.unwrap_or_else(|| format_and_measure("", font_family, msg_font_size));
                let creating = pending_create.take();
                let created_target = creating.filter(|&cp| cp == *to && from != to);
                if from == to {
                    expand_blocks(
                        &mut active_blocks,
                        col_x[*from] - 12.0,
                        col_x[*from] + SELF_LOOP_W + ft.width + 12.0,
                    );
                } else {
                    let mut x_lo = col_x[*from].min(col_x[*to]) - 12.0;
                    let mut x_hi = col_x[*from].max(col_x[*to]) + 12.0;
                    if let Some(cp) = creating {
                        x_lo = x_lo.min(col_x[cp] - p_widths[cp] * 0.5);
                        x_hi = x_hi.max(col_x[cp] + p_widths[cp] * 0.5);
                    }
                    expand_blocks(&mut active_blocks, x_lo, x_hi);
                }
                let msg_step = event_step;
                event_step += 1;
                if from == to {
                    let msg_y = if let Some(cp) = creating {
                        let cp_h = participant_h_of(cp);
                        let my = (y + 8.0).max(y + cp_h * 0.5);
                        let btop = my - cp_h * 0.5;
                        created_box_top[cp] = Some(btop);
                        created_step[cp] = Some(msg_step);
                        lifeline_start[cp] = btop + cp_h;
                        my
                    } else {
                        y + 8.0
                    };
                    let loop_h = (ft.height + 10.0).max(SELF_LOOP_H);
                    if *activate_to {
                        start_act(*to, msg_y, msg_step, &mut act_stacks);
                    }
                    if *deactivate_from {
                        end_act(*from, msg_y + loop_h, &mut act_stacks, &mut act_spans);
                    }
                    positioned_events.push(PositionedEvent::Message {
                        from: *from,
                        to: *to,
                        arrow: *arrow,
                        y: msg_y,
                        text: ft,
                        created_target: None,
                        step: msg_step,
                    });
                    if let Some(dp) = pending_destroy.take() {
                        let dy = msg_y + loop_h;
                        destroyed_y[dp] = Some(dy);
                        positioned_events.push(PositionedEvent::Destroy {
                            participant: dp,
                            y: dy,
                            step: msg_step,
                        });
                    }
                    let mut next_y = msg_y + loop_h + 18.0;
                    if let Some(cp) = creating
                        && let Some(btop) = created_box_top[cp]
                    {
                        next_y = next_y.max(btop + participant_h_of(cp) + 14.0);
                    }
                    y = next_y;
                } else {
                    let text_h = if ft.lines.iter().all(|l| l.text.is_empty()) {
                        4.0
                    } else {
                        ft.height + 6.0
                    };
                    let msg_y = if let Some(cp) = creating {
                        let cp_h = participant_h_of(cp);
                        let my = (y + text_h + 6.0).max(y + cp_h * 0.5);
                        let btop = my - cp_h * 0.5;
                        created_box_top[cp] = Some(btop);
                        created_step[cp] = Some(msg_step);
                        lifeline_start[cp] = btop + cp_h;
                        my
                    } else {
                        y + text_h + 6.0
                    };
                    if *activate_to {
                        start_act(*to, msg_y, msg_step, &mut act_stacks);
                    }
                    if *deactivate_from {
                        end_act(*from, msg_y, &mut act_stacks, &mut act_spans);
                    }
                    positioned_events.push(PositionedEvent::Message {
                        from: *from,
                        to: *to,
                        arrow: *arrow,
                        y: msg_y,
                        text: ft,
                        created_target,
                        step: msg_step,
                    });
                    if let Some(dp) = pending_destroy.take() {
                        destroyed_y[dp] = Some(msg_y);
                        positioned_events.push(PositionedEvent::Destroy {
                            participant: dp,
                            y: msg_y,
                            step: msg_step,
                        });
                    }
                    let mut next_y = msg_y + 18.0;
                    if let Some(cp) = creating
                        && let Some(btop) = created_box_top[cp]
                    {
                        next_y = next_y.max(btop + participant_h_of(cp) + 14.0);
                    }
                    y = next_y;
                }
            }
            SeqEvent::Note { pos, from, to, .. } => {
                let ft =
                    ft_opt.unwrap_or_else(|| format_and_measure("", font_family, note_font_size));
                let note_w = (ft.width + 24.0).max(60.0);
                let (nx_lo, nx_hi) = match pos {
                    NotePos::LeftOf => (col_x[*from] - note_w - 14.0, col_x[*from] - 14.0),
                    NotePos::RightOf => (col_x[*from] + 14.0, col_x[*from] + 14.0 + note_w),
                    NotePos::Over => {
                        let lo = col_x[(*from).min(*to)];
                        let hi = col_x[(*from).max(*to)];
                        if from == to {
                            (lo - note_w * 0.5, lo + note_w * 0.5)
                        } else {
                            let w = note_w.max(hi - lo + 30.0);
                            let cx = (lo + hi) * 0.5;
                            (cx - w * 0.5, cx + w * 0.5)
                        }
                    }
                };
                expand_blocks(&mut active_blocks, nx_lo, nx_hi);
                let note_h = (ft.height + 14.0).max(30.0);
                let note_step = event_step;
                event_step += 1;
                positioned_events.push(PositionedEvent::Note {
                    pos: *pos,
                    from: *from,
                    to: *to,
                    top_y: y,
                    height: note_h,
                    text: ft,
                    step: note_step,
                });
                y += note_h + 16.0;
            }
        }
    }

    // Flush any trailing `create` or `destroy` not followed by a message.
    if let Some(cp) = pending_create.take() {
        let ph = participant_h_of(cp);
        created_box_top[cp] = Some(y);
        created_step[cp] = Some(event_step);
        lifeline_start[cp] = y + ph;
        y += ph + 14.0;
    }
    if let Some(dp) = pending_destroy.take() {
        let dy = y + 6.0;
        destroyed_y[dp] = Some(dy);
        positioned_events.push(PositionedEvent::Destroy {
            participant: dp,
            y: dy,
            step: event_step,
        });
        y += 14.0;
    }

    let lifeline_bottom = y + 10.0;
    for p in 0..n {
        while !act_stacks[p].is_empty() {
            end_act(p, lifeline_bottom - 6.0, &mut act_stacks, &mut act_spans);
        }
    }

    let footer_slot_h = if mirror_actors {
        participant_slot_h
    } else {
        0.0
    };
    let layout_h = lifeline_bottom + footer_slot_h + CANVAS_PAD;
    let layout_w = content_w_inner.max(120.0);

    let title_text = ctx.resolve_title(seq.title.as_deref());
    let header_h = ctx.compute_header_height(title_text.as_deref());
    let (content_w, center_shift) = ctx.compute_canvas_width(title_text.as_deref(), layout_w);
    let content_h = (layout_h + header_h + ctx.base.margin.top + ctx.base.margin.bottom).max(1.0);

    let (mut canvas, out_w, out_h) = ctx.create_scaled_canvas(content_w, content_h);
    ctx.paint_background(&mut canvas, content_w, content_h);
    ctx.draw_header(&mut canvas, title_text.as_deref(), content_w);

    let mut content_canvas = canvas.child(MarginBox {
        left: ctx.base.margin.left + center_shift,
        top: ctx.base.margin.top + header_h,
        right: ctx.base.margin.right,
        bottom: ctx.base.margin.bottom,
    });

    // 1. Participant `box` groups behind everything.
    for b in &seq.boxes {
        if b.members.is_empty() {
            continue;
        }
        let mut min_x = f32::MAX;
        let mut max_x = f32::MIN;
        for &m in &b.members {
            min_x = min_x.min(col_x[m] - p_widths[m] * 0.5);
            max_x = max_x.max(col_x[m] + p_widths[m] * 0.5);
        }
        let bx = min_x - 8.0;
        let bw = (max_x - min_x) + 16.0;
        let by = top_participant_y - box_header_pad;
        let bh = lifeline_bottom + footer_slot_h + 6.0 - by;
        let fill = b.color.unwrap_or_else(|| palette.box_fill());
        let box_tip = (!b.title.trim().is_empty()).then_some(b.title.as_str());
        let box_group = ctx.open_group(&mut content_canvas, Some(0), box_tip);
        content_canvas.rect(Rect {
            left: bx,
            top: by,
            width: bw,
            height: bh,
            rx: Some(8.0),
            ry: Some(8.0),
            fill: Some(fill.into()),
            color: Some(palette.subgraph_stroke),
            stroke_width: Some(1.0),
            ..Default::default()
        });
        if !b.title.is_empty() {
            let title_ft = format_and_measure(&b.title, font_family, 12.0);
            draw_multiline_text(
                &mut content_canvas,
                bx + 10.0,
                by + 13.0,
                &title_ft,
                font_family,
                12.0,
                palette.muted_text,
                "start",
                true,
            );
        }
        ctx.close_group(&mut content_canvas, box_group);
    }

    // 2. `rect` highlight blocks behind lifelines.
    for b in &finished_blocks {
        if b.kind != BlockKind::Rect {
            continue;
        }
        let fill = b
            .rect_color
            .unwrap_or_else(|| palette.subgraph_fill(b.depth));
        let rect_group = ctx.open_group(&mut content_canvas, Some(b.start_step), None);
        content_canvas.rect(Rect {
            left: b.left,
            top: b.top,
            width: (b.right - b.left).max(10.0),
            height: (b.bottom - b.top).max(10.0),
            fill: Some(fill.into()),
            color: None,
            ..Default::default()
        });
        ctx.close_group(&mut content_canvas, rect_group);
    }

    // 3. Dashed lifelines.
    let lifeline_color = palette.actor_line_color.unwrap_or(palette.edge_stroke);
    for i in 0..n {
        let start_y = lifeline_start[i];
        let end_y = destroyed_y[i].unwrap_or(lifeline_bottom);
        if end_y > start_y {
            let ll_step = created_step[i].unwrap_or(0);
            let ll_group = ctx.open_group(&mut content_canvas, Some(ll_step), None);
            content_canvas.line(Line {
                color: Some(lifeline_color),
                stroke_width: 1.0,
                left: col_x[i],
                top: start_y,
                right: col_x[i],
                bottom: end_y,
                stroke_dash_array: Some("5,4".to_string()),
                ..Default::default()
            });
            ctx.close_group(&mut content_canvas, ll_group);
        }
    }

    // 4. Activation bars.
    let act_fill = palette
        .activation_bkg_color
        .unwrap_or(palette.activation_fill);
    let act_stroke = palette
        .activation_border_color
        .unwrap_or(palette.node_stroke);
    for span in &act_spans {
        let cx = col_x[span.participant] + span.level as f32 * ACT_OFFSET;
        let act_group = ctx.open_group(&mut content_canvas, Some(span.start_step), None);
        content_canvas.rect(Rect {
            left: cx - ACT_WIDTH * 0.5,
            top: span.start_y,
            width: ACT_WIDTH,
            height: span.end_y - span.start_y,
            rx: Some(2.0),
            ry: Some(2.0),
            fill: Some(act_fill.into()),
            color: Some(act_stroke),
            stroke_width: Some(1.0),
            ..Default::default()
        });
        ctx.close_group(&mut content_canvas, act_group);
    }

    // 5. Control-flow frames (`alt`, `opt`, `loop`, `par`, `critical`, `break`).
    finished_blocks.sort_by_key(|b| b.depth);
    for b in &finished_blocks {
        if b.kind == BlockKind::Rect {
            continue;
        }
        let frame_group = ctx.open_group(&mut content_canvas, Some(b.start_step), None);
        let w = (b.right - b.left).max(20.0);
        let h = (b.bottom - b.top).max(20.0);
        content_canvas.rect(Rect {
            left: b.left,
            top: b.top,
            width: w,
            height: h,
            fill: Some(Color::transparent().into()),
            color: Some(palette.subgraph_stroke),
            stroke_width: Some(1.4),
            ..Default::default()
        });

        let kw = b.kind.keyword();
        let kw_ft = format_and_measure(kw, font_family, 12.0);
        let tab_w = (kw_ft.width + 20.0).max(46.0).min(w);
        let tab_h = 20.0;
        let fold = 7.0_f32.min(tab_w * 0.25);
        let tab_pts = vec![
            Point::from((b.left, b.top)),
            Point::from((b.left + tab_w, b.top)),
            Point::from((b.left + tab_w, b.top + tab_h - fold)),
            Point::from((b.left + tab_w - fold, b.top + tab_h)),
            Point::from((b.left, b.top + tab_h)),
        ];
        content_canvas.polygon(Polygon {
            points: tab_pts,
            fill: Some(mix_color(palette.node_fill, palette.opaque_bg, 0.25)),
            color: Some(palette.subgraph_stroke),
            ..Default::default()
        });
        draw_multiline_text(
            &mut content_canvas,
            b.left + tab_w * 0.5 - 2.0,
            b.top + tab_h * 0.5,
            &kw_ft,
            font_family,
            12.0,
            palette.text_color,
            "middle",
            true,
        );

        if !b.label.is_empty() {
            let cond = format!("[{}]", b.label);
            let cond_ft = format_and_measure(&cond, font_family, 12.0);
            let label_x = b.left + tab_w + 10.0;
            let label_y = b.top + tab_h * 0.5;
            let bg_top = (label_y - cond_ft.height * 0.5 - 1.5).max(b.top + 1.5);
            let bg_h = (cond_ft.height + 3.0).min((b.top + tab_h - bg_top).max(cond_ft.height));
            content_canvas.rect(Rect {
                left: label_x - 4.0,
                top: bg_top,
                width: cond_ft.width + 8.0,
                height: bg_h,
                rx: Some(3.0),
                ry: Some(3.0),
                fill: Some(palette.edge_label_bg.into()),
                color: None,
                ..Default::default()
            });
            draw_multiline_text(
                &mut content_canvas,
                label_x,
                label_y,
                &cond_ft,
                font_family,
                12.0,
                palette.text_color,
                "start",
                true,
            );
        }

        for (div_y, div_label) in &b.dividers {
            content_canvas.line(Line {
                color: Some(palette.subgraph_stroke),
                stroke_width: 1.2,
                left: b.left,
                top: *div_y,
                right: b.right,
                bottom: *div_y,
                stroke_dash_array: Some("5,4".to_string()),
                ..Default::default()
            });
            if !div_label.is_empty() {
                let cond = format!("[{div_label}]");
                let div_ft = format_and_measure(&cond, font_family, 12.0);
                let label_x = b.left + 12.0;
                let label_y = *div_y + 12.0;
                let bg_top = (label_y - div_ft.height * 0.5 - 1.5).max(*div_y + 1.5);
                content_canvas.rect(Rect {
                    left: label_x - 4.0,
                    top: bg_top,
                    width: div_ft.width + 8.0,
                    height: div_ft.height + 3.0,
                    rx: Some(3.0),
                    ry: Some(3.0),
                    fill: Some(palette.edge_label_bg.into()),
                    color: None,
                    ..Default::default()
                });
                draw_multiline_text(
                    &mut content_canvas,
                    label_x,
                    label_y,
                    &div_ft,
                    font_family,
                    12.0,
                    palette.text_color,
                    "start",
                    true,
                );
            }
        }
        ctx.close_group(&mut content_canvas, frame_group);
    }

    // 6. Messages and destroy markers.
    for pe in &positioned_events {
        match pe {
            PositionedEvent::Destroy {
                participant,
                y,
                step,
            } => {
                let cx = col_x[*participant];
                let r = 8.0;
                let dest_group = ctx.open_group(&mut content_canvas, Some(*step), None);
                for (dx, dy) in [(-r, -r), (-r, r)] {
                    content_canvas.line(Line {
                        color: Some(palette.node_stroke),
                        stroke_width: 2.2,
                        left: cx + dx,
                        top: *y + dy,
                        right: cx - dx,
                        bottom: *y - dy,
                        ..Default::default()
                    });
                }
                ctx.close_group(&mut content_canvas, dest_group);
            }
            PositionedEvent::Message {
                from,
                to,
                arrow,
                y,
                text,
                created_target,
                step,
            } => {
                let dash = arrow.dashed.then(|| "5,4".to_string());
                let msg_tip = plain_formatted_text(text);
                let msg_group = ctx.open_group(
                    &mut content_canvas,
                    Some(*step),
                    (!msg_tip.is_empty()).then_some(msg_tip.as_str()),
                );
                if from == to {
                    let x = col_x[*from];
                    let loop_h = (text.height + 10.0).max(SELF_LOOP_H);
                    let xs = format_float(x);
                    let x2s = format_float(x + SELF_LOOP_W);
                    let y1s = format_float(*y);
                    let y2s = format_float(*y + loop_h);
                    let d = format!("M{xs} {y1s} L{x2s} {y1s} L{x2s} {y2s} L{xs} {y2s}");
                    content_canvas.raw_path(RawPath {
                        d,
                        fill: None,
                        stroke: Some(palette.edge_stroke),
                        stroke_width: EDGE_STROKE_WIDTH,
                        stroke_dash_array: dash,
                        stroke_linejoin: Some("round"),
                        ..Default::default()
                    });
                    draw_seq_arrow_head(
                        &mut content_canvas,
                        x,
                        *y + loop_h,
                        -1.0,
                        arrow.head,
                        palette.edge_stroke,
                    );
                    draw_multiline_text(
                        &mut content_canvas,
                        x + SELF_LOOP_W + 8.0,
                        *y + loop_h * 0.5,
                        text,
                        font_family,
                        msg_font_size,
                        palette.text_color,
                        "start",
                        false,
                    );
                } else {
                    let x1 = col_x[*from];
                    let mut x2 = col_x[*to];
                    let dir = if x2 >= x1 { 1.0 } else { -1.0 };
                    if *created_target == Some(*to) {
                        x2 -= dir * (p_widths[*to] * 0.5);
                    }
                    content_canvas.line(Line {
                        color: Some(palette.edge_stroke),
                        stroke_width: EDGE_STROKE_WIDTH,
                        left: x1,
                        top: *y,
                        right: x2,
                        bottom: *y,
                        stroke_dash_array: dash,
                        ..Default::default()
                    });
                    draw_seq_arrow_head(
                        &mut content_canvas,
                        x2,
                        *y,
                        dir,
                        arrow.head,
                        palette.edge_stroke,
                    );
                    if arrow.bidirectional {
                        draw_seq_arrow_head(
                            &mut content_canvas,
                            x1,
                            *y,
                            -dir,
                            arrow.head,
                            palette.edge_stroke,
                        );
                    }
                    let label_cy = *y - text.height * 0.5 - 5.0;
                    draw_multiline_text(
                        &mut content_canvas,
                        (x1 + x2) * 0.5,
                        label_cy,
                        text,
                        font_family,
                        msg_font_size,
                        palette.text_color,
                        "middle",
                        false,
                    );
                }
                ctx.close_group(&mut content_canvas, msg_group);
            }
            PositionedEvent::Note { .. } => {}
        }
    }

    // 7. Top, inline-created & bottom participant boxes / actors.
    let explicit_actor_fill = palette.actor_bkg_color;
    let actor_fill = explicit_actor_fill.unwrap_or(palette.node_fill);
    let actor_stroke = palette.actor_border_color.unwrap_or(palette.node_stroke);
    let explicit_actor_text = palette.actor_text_color;
    let participant_text = explicit_actor_text.unwrap_or_else(|| {
        if explicit_actor_fill.is_some() {
            ensure_readable_text(actor_fill, palette.node_text_color)
        } else {
            palette.node_text_color
        }
    });
    let actor_label_text = explicit_actor_text.unwrap_or(palette.text_color);
    let actor_colors = (actor_fill, actor_stroke, participant_text, actor_label_text);
    for (i, p) in seq.participants.iter().enumerate() {
        let header_y = created_box_top[i].unwrap_or(top_participant_y);
        let p_step = created_step[i].unwrap_or(0);
        let p_tip_str = plain_formatted_text(&p_labels[i]);
        let p_tip = if p_tip_str.is_empty() {
            p.label.as_str()
        } else {
            p_tip_str.as_str()
        };
        let top_group = ctx.open_group(&mut content_canvas, Some(p_step), Some(p_tip));
        draw_participant_box(
            &mut content_canvas,
            p,
            &p_labels[i],
            (col_x[i], header_y),
            (p_widths[i], box_h),
            actor_colors,
            (font_family, font_size),
        );
        ctx.close_group(&mut content_canvas, top_group);
        if mirror_actors && destroyed_y[i].is_none() {
            let bot_group = ctx.open_group(&mut content_canvas, Some(p_step), Some(p_tip));
            draw_participant_box(
                &mut content_canvas,
                p,
                &p_labels[i],
                (col_x[i], lifeline_bottom),
                (p_widths[i], box_h),
                actor_colors,
                (font_family, font_size),
            );
            ctx.close_group(&mut content_canvas, bot_group);
        }
    }

    // 8. Notes on top so they stay crisp over lifelines.
    for pe in &positioned_events {
        if let PositionedEvent::Note {
            pos,
            from,
            to,
            top_y,
            height,
            text,
            step,
        } = pe
        {
            let note_tip = plain_formatted_text(text);
            let note_group = ctx.open_group(
                &mut content_canvas,
                Some(*step),
                (!note_tip.is_empty()).then_some(note_tip.as_str()),
            );
            let natural_w = (text.width + 24.0).max(60.0);
            let (nx, nw) = match pos {
                NotePos::LeftOf => (col_x[*from] - 12.0 - natural_w, natural_w),
                NotePos::RightOf => (col_x[*from] + 12.0, natural_w),
                NotePos::Over => {
                    let lo = (*from).min(*to);
                    let hi = (*from).max(*to);
                    if lo == hi {
                        (col_x[lo] - natural_w * 0.5, natural_w)
                    } else {
                        let span_w = (col_x[hi] - col_x[lo] + 40.0).max(natural_w);
                        let mid = (col_x[lo] + col_x[hi]) * 0.5;
                        (mid - span_w * 0.5, span_w)
                    }
                }
            };
            let fold = 8.0_f32.min(nw * 0.25);
            let pts = vec![
                Point::from((nx, *top_y)),
                Point::from((nx + nw - fold, *top_y)),
                Point::from((nx + nw, *top_y + fold)),
                Point::from((nx + nw, *top_y + *height)),
                Point::from((nx, *top_y + *height)),
            ];
            content_canvas.polygon(Polygon {
                points: pts,
                fill: Some(palette.note_fill),
                color: Some(palette.note_stroke),
                ..Default::default()
            });
            // Folded corner crease lines.
            content_canvas.line(Line {
                color: Some(palette.note_stroke),
                stroke_width: 1.0,
                left: nx + nw - fold,
                top: *top_y,
                right: nx + nw - fold,
                bottom: *top_y + fold,
                ..Default::default()
            });
            content_canvas.line(Line {
                color: Some(palette.note_stroke),
                stroke_width: 1.0,
                left: nx + nw - fold,
                top: *top_y + fold,
                right: nx + nw,
                bottom: *top_y + fold,
                ..Default::default()
            });
            draw_multiline_text(
                &mut content_canvas,
                nx + nw * 0.5,
                *top_y + *height * 0.5,
                text,
                font_family,
                note_font_size,
                palette.note_text_color,
                "middle",
                false,
            );
            ctx.close_group(&mut content_canvas, note_group);
        }
    }

    Ok((ctx.finish_canvas(canvas), out_w, out_h))
}
