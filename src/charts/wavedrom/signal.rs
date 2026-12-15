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

//! Renderer for WaveDrom digital timing waveform (`signal`) diagrams.

use std::collections::HashMap;
use std::fmt::Write as _;

use super::super::base::{
    compute_diagram_header_height, create_scaled_diagram_canvas, draw_diagram_header,
};
use super::super::canvas::Canvas;
use super::super::color::{Color, ensure_readable_text};
use super::super::common::{AnimationConfig, Fill};
use super::super::component::{Line, Polygon, RawPath, Rect, Text};
use super::super::error::Result;
use super::super::theme::Theme;
use super::super::util::{Point, format_float, write_float};
use super::palette::WaveDromPalette;
use super::parser::{
    EdgePathKind, EdgeSpec, HeaderFooter, SignalDiagram, SignalItem, SignalLane, WaveSkin,
    WaveToken,
};
use super::{
    WaveDromChart, compute_chart_header_min_width, draw_diagonal_hatch, fit_label_in_width,
    measure_text,
};

const LANE_H: f32 = 22.0;
const LANE_PITCH: f32 = 34.0;
const SPACER_PITCH: f32 = 20.0;
const NAME_FONT_SIZE: f32 = 12.5;
const GROUP_FONT_SIZE: f32 = 11.0;
const TICK_FONT_SIZE: f32 = 10.5;
const HF_TEXT_FONT_SIZE: f32 = 13.5;
const DATA_FONT_SIZE: f32 = 11.5;
const EDGE_FONT_SIZE: f32 = 10.5;
const BRACKET_DEPTH_PAD: f32 = 18.0;
const TOP_PAD: f32 = 10.0;
const BOTTOM_PAD: f32 = 12.0;
const RIGHT_PAD: f32 = 18.0;

struct FlatRow<'a> {
    y: f32,
    height: f32,
    lane: Option<&'a SignalLane>,
}

struct GroupBracket<'a> {
    name: &'a str,
    depth: usize,
    start_row: usize,
    end_row: usize,
    rotated: bool,
    col_width: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SegmentKind {
    Blank,
    Low { sharp: bool, arrow: bool },
    High { sharp: bool, arrow: bool },
    Unknown,
    HighZ,
    Data { color_idx: u8 },
    ClockPulse { rising: bool, arrow: bool },
    PullUp,
    PullDown,
}

impl SegmentKind {
    fn is_level_mergeable(self, other: Self) -> bool {
        matches!(
            (self, other),
            (SegmentKind::Blank, SegmentKind::Blank)
                | (
                    SegmentKind::Low { arrow: false, .. },
                    SegmentKind::Low {
                        sharp: false,
                        arrow: false,
                    },
                )
                | (
                    SegmentKind::High { arrow: false, .. },
                    SegmentKind::High {
                        sharp: false,
                        arrow: false,
                    },
                )
                | (SegmentKind::Unknown, SegmentKind::Unknown)
                | (SegmentKind::HighZ, SegmentKind::HighZ)
        )
    }

    fn is_box(self) -> bool {
        matches!(self, SegmentKind::Unknown | SegmentKind::Data { .. })
    }
}

struct WaveSegment {
    kind: SegmentKind,
    x0: f32,
    x1: f32,
    label: String,
}

pub(crate) fn render(
    chart: &WaveDromChart,
    diagram: &SignalDiagram,
    theme: &Theme,
) -> Result<(String, f32, f32)> {
    let bg_override = chart
        .has_custom_background()
        .then_some(chart.base.background_color);
    let palette = WaveDromPalette::from_theme(theme, bg_override, diagram.config.skin);
    let font_family = chart.resolved_font_family(theme);

    let mut rows: Vec<FlatRow<'_>> = Vec::new();
    let mut brackets: Vec<GroupBracket<'_>> = Vec::new();
    let mut cursor_y = 0.0_f32;
    let max_depth = flatten_items(&diagram.items, &mut rows, &mut brackets, &mut cursor_y);
    let lanes_total_h = cursor_y.max(LANE_PITCH);

    // Determine whether each group label fits rotated along its bracket or needs horizontal width.
    let mut depth_widths = vec![0.0_f32; max_depth];
    for b in &mut brackets {
        let row_top = rows[b.start_row].y;
        let row_bot = rows[b.end_row].y + rows[b.end_row].height;
        let span_h = (row_bot - row_top - 4.0).max(1.0);
        if b.name.is_empty() {
            b.rotated = true;
            b.col_width = 10.0;
        } else {
            let tw = measure_text(&font_family, GROUP_FONT_SIZE, b.name);
            if tw <= span_h + 4.0 {
                b.rotated = true;
                b.col_width = BRACKET_DEPTH_PAD;
            } else {
                b.rotated = false;
                b.col_width = tw + 16.0;
            }
        }
        if b.depth < depth_widths.len() {
            depth_widths[b.depth] = depth_widths[b.depth].max(b.col_width);
        }
    }
    let group_gutter_w: f32 = depth_widths.iter().sum();

    let mut max_name_w = 0.0_f32;
    for row in &rows {
        if let Some(lane) = row.lane
            && !lane.name.is_empty()
        {
            max_name_w = max_name_w.max(measure_text(&font_family, NAME_FONT_SIZE, &lane.name));
        }
    }
    let name_col_w = if max_name_w > 0.0 {
        max_name_w + 14.0
    } else {
        0.0
    };
    let gutter_w = (group_gutter_w + name_col_w + 8.0).max(14.0);

    let base_cycle_w = match diagram.config.skin {
        WaveSkin::Narrow => 28.0,
        _ => 40.0,
    } * diagram.config.hscale;

    let mut max_x = base_cycle_w;
    for row in &rows {
        if let Some(lane) = row.lane
            && !lane.wave.is_empty()
        {
            let lane_cw = base_cycle_w * lane.period * lane.hscale;
            let end_x = (lane.wave.len() as f32 - lane.phase) * lane_cw;
            max_x = max_x.max(end_x);
        }
    }
    let total_cols = (max_x / base_cycle_w).ceil().max(1.0) as usize;
    let wave_w = total_cols as f32 * base_cycle_w;

    let head_text_h = hf_text_height(diagram.head.as_ref());
    let head_ticks_h = hf_ticks_height(diagram.head.as_ref());
    let foot_ticks_h = hf_ticks_height(diagram.foot.as_ref());
    let foot_text_h = hf_text_height(diagram.foot.as_ref());

    let inner_diag_w = gutter_w + wave_w + RIGHT_PAD;
    let inner_diag_h = TOP_PAD
        + head_text_h
        + head_ticks_h
        + lanes_total_h
        + foot_ticks_h
        + foot_text_h
        + BOTTOM_PAD;

    let title_text = (!chart.base.title.text.is_empty()).then_some(chart.base.title.text.as_str());
    let chart_header_h = compute_diagram_header_height(&chart.base, title_text, theme);
    let header_min_w = compute_chart_header_min_width(chart, &font_family, theme);

    let inner_w = inner_diag_w.max(header_min_w);
    let content_w = (inner_w + chart.base.margin.left + chart.base.margin.right).max(120.0);
    let content_h =
        (chart.base.margin.top + chart_header_h + inner_diag_h + chart.base.margin.bottom)
            .max(80.0);
    let center_shift = (inner_w - inner_diag_w).max(0.0) * 0.5;

    let (mut canvas, out_w, out_h) =
        create_scaled_diagram_canvas(&chart.base, content_w, content_h);
    let anim: Option<&AnimationConfig> = chart.base.animation.as_ref();
    let tooltip_show = chart.base.tooltip.show;
    if let Some(a) = anim {
        canvas = canvas.with_style(&a.diagram_fade_css());
    }
    if !palette.bg.is_transparent() || crate::charts::adaptive::in_dual_pass_mode() {
        canvas.rect(Rect {
            fill: Some(Fill::Solid(palette.bg)),
            left: 0.0,
            top: 0.0,
            width: content_w,
            height: content_h,
            ..Default::default()
        });
    }
    if chart_header_h > 0.0 {
        draw_diagram_header(
            &mut canvas,
            &chart.base,
            &font_family,
            title_text,
            theme,
            content_w,
        );
    }

    let ox = chart.base.margin.left + center_shift;
    let oy = chart.base.margin.top + chart_header_h + TOP_PAD;
    let wave_x0 = ox + gutter_w;
    let lanes_y0 = oy + head_text_h + head_ticks_h;

    // 1. Head / Foot text and tick/tock labels.
    if let Some(head) = &diagram.head {
        draw_head_or_foot(
            &mut canvas,
            head,
            true,
            wave_x0,
            wave_w,
            total_cols,
            base_cycle_w,
            oy,
            lanes_y0,
            &font_family,
            &palette,
        );
    }
    if let Some(foot) = &diagram.foot {
        draw_head_or_foot(
            &mut canvas,
            foot,
            false,
            wave_x0,
            wave_w,
            total_cols,
            base_cycle_w,
            lanes_y0 + lanes_total_h,
            lanes_y0 + lanes_total_h + foot_ticks_h,
            &font_family,
            &palette,
        );
    }

    // 2. Vertical cycle dashed grid lines (drawn across contiguous non-spacer spans).
    draw_vertical_grid(
        &mut canvas,
        &rows,
        wave_x0,
        lanes_y0,
        total_cols,
        base_cycle_w,
        &palette,
    );

    // 3. Group brackets and labels on the left gutter.
    draw_group_brackets(
        &mut canvas,
        &rows,
        &brackets,
        &depth_widths,
        ox + group_gutter_w,
        lanes_y0,
        &font_family,
        &palette,
    );

    // 4. Signal names, waveforms, and node coordinate collection.
    let mut node_coords: HashMap<char, (f32, f32)> = HashMap::new();
    let mut row_idx = 0usize;
    for row in &rows {
        let Some(lane) = row.lane else {
            continue;
        };
        let row_y = lanes_y0 + row.y;
        let lane_y = row_y + (LANE_PITCH - LANE_H) * 0.5;
        let lane_cy = lane_y + LANE_H * 0.5;

        let row_tip = tooltip_show.then(|| lane_tooltip(lane)).flatten();
        let wrap_row = anim.is_some() || row_tip.is_some();
        if wrap_row {
            canvas.push_group_open(
                anim.map(|_| "diag-anim".to_string()),
                anim.map(|a| a.delay_style(row_idx)),
                row_tip,
            );
        }

        if !lane.name.is_empty() {
            canvas.text_unmeasured(Text {
                text: lane.name.clone(),
                font_family: Some(font_family.clone()),
                font_size: Some(NAME_FONT_SIZE),
                font_color: Some(palette.signal_name_color),
                x: Some(wave_x0 - 10.0),
                y: Some(lane_cy),
                text_anchor: Some("end".to_string()),
                dominant_baseline: Some("central".to_string()),
                ..Default::default()
            });
        }

        let lane_cw = base_cycle_w * lane.period * lane.hscale;
        if !lane.wave.is_empty() {
            draw_lane_waveform(
                &mut canvas,
                lane,
                wave_x0,
                lane_y,
                wave_w,
                lane_cw,
                &font_family,
                &palette,
                tooltip_show,
            );
        }

        if wrap_row {
            canvas.push_group_close();
        }
        row_idx += 1;

        for (idx, ch) in lane.node.chars().enumerate() {
            if ch != '.' && ch != ' ' {
                let nx = wave_x0 + ((idx as f32 - lane.phase) * lane_cw).clamp(0.0, wave_w);
                node_coords.insert(ch, (nx, lane_cy));
            }
        }
    }
    let row_count = row_idx;

    // 5. Edge connections & labels on top of waveforms.
    for edge in &diagram.edges {
        if let (Some(&p1), Some(&p2)) = (node_coords.get(&edge.from), node_coords.get(&edge.to)) {
            let edge_tip = (tooltip_show && !edge.label.is_empty()).then(|| edge.label.clone());
            let wrap_edge = anim.is_some() || edge_tip.is_some();
            if wrap_edge {
                canvas.push_group_open(
                    anim.map(|_| "diag-anim".to_string()),
                    anim.map(|a| a.delay_style(row_count)),
                    edge_tip,
                );
            }
            draw_edge(&mut canvas, edge, p1, p2, &font_family, &palette);
            if wrap_edge {
                canvas.push_group_close();
            }
        }
    }

    let svg = canvas.svg()?;
    Ok((svg, out_w, out_h))
}

fn wave_token_char(tok: WaveToken) -> char {
    match tok {
        WaveToken::Low => '0',
        WaveToken::High => '1',
        WaveToken::Unknown => 'x',
        WaveToken::HighZ => 'z',
        WaveToken::DataDefault => '=',
        WaveToken::DataColor(n) => (b'0' + n) as char,
        WaveToken::PosPulse => 'p',
        WaveToken::PosPulseArrow => 'P',
        WaveToken::NegPulse => 'n',
        WaveToken::NegPulseArrow => 'N',
        WaveToken::LowSharp => 'l',
        WaveToken::LowSharpArrow => 'L',
        WaveToken::HighSharp => 'h',
        WaveToken::HighSharpArrow => 'H',
        WaveToken::PullUp => 'u',
        WaveToken::PullDown => 'd',
        WaveToken::Repeat => '.',
        WaveToken::Gap => '|',
    }
}

fn lane_tooltip(lane: &SignalLane) -> Option<String> {
    let wave_str: String = lane.wave.iter().copied().map(wave_token_char).collect();
    let mut tip = match (lane.name.is_empty(), wave_str.is_empty()) {
        (false, false) => format!("{}: {wave_str}", lane.name),
        (false, true) => lane.name.clone(),
        (true, false) => wave_str,
        (true, true) => return None,
    };
    let data_items: Vec<&str> = lane
        .data
        .iter()
        .map(String::as_str)
        .filter(|s| !s.is_empty())
        .collect();
    if !data_items.is_empty() {
        tip.push_str(" [");
        tip.push_str(&data_items.join(", "));
        tip.push(']');
    }
    Some(tip)
}

fn hf_text_height(hf: Option<&HeaderFooter>) -> f32 {
    match hf {
        Some(h) if h.text.as_ref().is_some_and(|t| !t.is_empty()) => 24.0,
        _ => 0.0,
    }
}

fn hf_ticks_height(hf: Option<&HeaderFooter>) -> f32 {
    let Some(h) = hf else {
        return 0.0;
    };
    let count = usize::from(h.tick.is_some()) + usize::from(h.tock.is_some());
    count as f32 * 18.0
}

fn flatten_items<'a>(
    items: &'a [SignalItem],
    rows: &mut Vec<FlatRow<'a>>,
    brackets: &mut Vec<GroupBracket<'a>>,
    cursor_y: &mut f32,
) -> usize {
    let mut max_depth = 0usize;
    for item in items {
        match item {
            SignalItem::Spacer => {
                rows.push(FlatRow {
                    y: *cursor_y,
                    height: SPACER_PITCH,
                    lane: None,
                });
                *cursor_y += SPACER_PITCH;
            }
            SignalItem::Lane(lane) => {
                rows.push(FlatRow {
                    y: *cursor_y,
                    height: LANE_PITCH,
                    lane: Some(lane),
                });
                *cursor_y += LANE_PITCH;
            }
            SignalItem::Group { name, items: sub } => {
                let start_row = rows.len();
                let child_depth = flatten_items(sub, rows, brackets, cursor_y);
                let end_row = rows.len();
                if end_row > start_row {
                    brackets.push(GroupBracket {
                        name: name.as_str(),
                        depth: child_depth,
                        start_row,
                        end_row: end_row - 1,
                        rotated: true,
                        col_width: BRACKET_DEPTH_PAD,
                    });
                    max_depth = max_depth.max(child_depth + 1);
                }
            }
        }
    }
    max_depth
}

#[allow(clippy::too_many_arguments)]
fn draw_head_or_foot(
    canvas: &mut Canvas,
    hf: &HeaderFooter,
    is_head: bool,
    wave_x0: f32,
    wave_w: f32,
    total_cols: usize,
    base_cycle_w: f32,
    y_top: f32,
    y_tick_end: f32,
    font_family: &str,
    palette: &WaveDromPalette,
) {
    let mut ty = y_top;
    if is_head
        && let Some(text) = &hf.text
        && !text.is_empty()
    {
        canvas.text_unmeasured(Text {
            text: text.clone(),
            font_family: Some(font_family.to_string()),
            font_size: Some(HF_TEXT_FONT_SIZE),
            font_color: Some(palette.fg),
            font_weight: Some("bold".to_string()),
            x: Some(wave_x0 + wave_w * 0.5),
            y: Some(ty + 11.0),
            text_anchor: Some("middle".to_string()),
            dominant_baseline: Some("central".to_string()),
            ..Default::default()
        });
        ty += 24.0;
    }

    let every = hf.every.max(1);
    if let Some(tick_start) = hf.tick {
        let label_y = ty + 8.0;
        for c in (0..=total_cols).step_by(every) {
            let x = wave_x0 + c as f32 * base_cycle_w;
            canvas.text_unmeasured(Text {
                text: format_tick_num(tick_start + c as f32),
                font_family: Some(font_family.to_string()),
                font_size: Some(TICK_FONT_SIZE),
                font_color: Some(palette.muted_text),
                x: Some(x),
                y: Some(label_y),
                text_anchor: Some("middle".to_string()),
                dominant_baseline: Some("central".to_string()),
                ..Default::default()
            });
        }
        ty += 18.0;
    }

    if let Some(tock_start) = hf.tock {
        let label_y = ty + 8.0;
        for c in (0..total_cols).step_by(every) {
            let x = wave_x0 + (c as f32 + 0.5) * base_cycle_w;
            canvas.text_unmeasured(Text {
                text: format_tick_num(tock_start + c as f32),
                font_family: Some(font_family.to_string()),
                font_size: Some(TICK_FONT_SIZE),
                font_color: Some(palette.muted_text),
                x: Some(x),
                y: Some(label_y),
                text_anchor: Some("middle".to_string()),
                dominant_baseline: Some("central".to_string()),
                ..Default::default()
            });
        }
    }

    if !is_head
        && let Some(text) = &hf.text
        && !text.is_empty()
    {
        canvas.text_unmeasured(Text {
            text: text.clone(),
            font_family: Some(font_family.to_string()),
            font_size: Some(HF_TEXT_FONT_SIZE),
            font_color: Some(palette.fg),
            font_weight: Some("bold".to_string()),
            x: Some(wave_x0 + wave_w * 0.5),
            y: Some(y_tick_end + 12.0),
            text_anchor: Some("middle".to_string()),
            dominant_baseline: Some("central".to_string()),
            ..Default::default()
        });
    }
}

fn format_tick_num(v: f32) -> String {
    if (v - v.round()).abs() < 1e-4 {
        format!("{}", v.round() as i64)
    } else {
        format_float(v)
    }
}

fn draw_vertical_grid(
    canvas: &mut Canvas,
    rows: &[FlatRow<'_>],
    wave_x0: f32,
    lanes_y0: f32,
    total_cols: usize,
    base_cycle_w: f32,
    palette: &WaveDromPalette,
) {
    // Collect contiguous runs of non-spacer rows so grid lines break cleanly across `{}` spacers.
    let mut spans: Vec<(f32, f32)> = Vec::new();
    let mut cur_start: Option<f32> = None;
    let mut cur_end = 0.0_f32;
    for row in rows {
        if row.lane.is_some() {
            let r_top = lanes_y0 + row.y + 2.0;
            let r_bot = lanes_y0 + row.y + row.height - 2.0;
            if cur_start.is_none() {
                cur_start = Some(r_top);
            }
            cur_end = r_bot;
        } else if let Some(s) = cur_start.take() {
            spans.push((s, cur_end));
        }
    }
    if let Some(s) = cur_start {
        spans.push((s, cur_end));
    }

    for (y0, y1) in spans {
        for c in 0..=total_cols {
            let x = wave_x0 + c as f32 * base_cycle_w;
            canvas.line(Line {
                color: Some(palette.grid_stroke),
                stroke_width: 0.75,
                stroke_dash_array: Some("2,3".to_string()),
                left: x,
                top: y0,
                right: x,
                bottom: y1,
                ..Default::default()
            });
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_group_brackets(
    canvas: &mut Canvas,
    rows: &[FlatRow<'_>],
    brackets: &[GroupBracket<'_>],
    depth_widths: &[f32],
    gutter_right_x: f32,
    lanes_y0: f32,
    font_family: &str,
    palette: &WaveDromPalette,
) {
    // Compute right edge of each nesting depth column (depth 0 is rightmost next to names).
    let mut depth_right = vec![gutter_right_x; depth_widths.len()];
    let mut acc = gutter_right_x;
    for (d, w) in depth_widths.iter().enumerate() {
        depth_right[d] = acc;
        acc -= w;
    }

    for b in brackets {
        let y_top = lanes_y0 + rows[b.start_row].y + 4.0;
        let y_bot = lanes_y0 + rows[b.end_row].y + rows[b.end_row].height - 4.0;
        let x_right = depth_right[b.depth] - 2.0;
        let x_tick = x_right - 5.0;

        let mut d = String::with_capacity(64);
        d.push_str("M ");
        write_float(&mut d, x_right);
        d.push(' ');
        write_float(&mut d, y_top);
        d.push_str(" L ");
        write_float(&mut d, x_tick);
        d.push(' ');
        write_float(&mut d, y_top);
        d.push_str(" L ");
        write_float(&mut d, x_tick);
        d.push(' ');
        write_float(&mut d, y_bot);
        d.push_str(" L ");
        write_float(&mut d, x_right);
        d.push(' ');
        write_float(&mut d, y_bot);

        canvas.append(super::super::component::Component::RawPath(RawPath {
            d,
            fill: None,
            stroke: Some(palette.group_stroke),
            stroke_width: 1.25,
            stroke_linecap: Some("round"),
            stroke_linejoin: Some("round"),
            ..Default::default()
        }));

        if !b.name.is_empty() {
            let cy = (y_top + y_bot) * 0.5;
            if b.rotated {
                let lx = x_tick - 6.0;
                canvas.text_unmeasured(Text {
                    text: b.name.to_string(),
                    font_family: Some(font_family.to_string()),
                    font_size: Some(GROUP_FONT_SIZE),
                    font_color: Some(palette.signal_name_color),
                    font_weight: Some("bold".to_string()),
                    x: Some(lx),
                    y: Some(cy),
                    text_anchor: Some("middle".to_string()),
                    dominant_baseline: Some("central".to_string()),
                    transform: Some(format!(
                        "rotate(-90 {} {})",
                        format_float(lx),
                        format_float(cy)
                    )),
                    ..Default::default()
                });
            } else {
                canvas.text_unmeasured(Text {
                    text: b.name.to_string(),
                    font_family: Some(font_family.to_string()),
                    font_size: Some(GROUP_FONT_SIZE),
                    font_color: Some(palette.signal_name_color),
                    font_weight: Some("bold".to_string()),
                    x: Some(x_tick - 4.0),
                    y: Some(cy),
                    text_anchor: Some("end".to_string()),
                    dominant_baseline: Some("central".to_string()),
                    ..Default::default()
                });
            }
        }
    }
}

fn compile_segments(lane: &SignalLane, lane_cw: f32) -> (Vec<WaveSegment>, Vec<f32>) {
    let mut segments: Vec<WaveSegment> = Vec::new();
    let mut gap_centers: Vec<f32> = Vec::new();
    let mut data_idx = 0usize;
    let mut last_token: Option<WaveToken> = None;

    for (i, &tok) in lane.wave.iter().enumerate() {
        let x0 = (i as f32 - lane.phase) * lane_cw;
        let x1 = ((i + 1) as f32 - lane.phase) * lane_cw;

        if tok == WaveToken::Gap {
            gap_centers.push((x0 + x1) * 0.5);
        }

        let is_extension = matches!(tok, WaveToken::Repeat | WaveToken::Gap);
        let eff = if is_extension {
            match last_token {
                Some(t) => t,
                None => {
                    if let Some(prev) = segments.last_mut()
                        && prev.kind == SegmentKind::Blank
                    {
                        prev.x1 = x1;
                    } else {
                        segments.push(WaveSegment {
                            kind: SegmentKind::Blank,
                            x0,
                            x1,
                            label: String::new(),
                        });
                    }
                    continue;
                }
            }
        } else {
            last_token = Some(tok);
            tok
        };

        let kind = match eff {
            WaveToken::Low => SegmentKind::Low {
                sharp: false,
                arrow: false,
            },
            WaveToken::LowSharp => SegmentKind::Low {
                sharp: true,
                arrow: false,
            },
            WaveToken::LowSharpArrow => SegmentKind::Low {
                sharp: true,
                arrow: !is_extension,
            },
            WaveToken::High => SegmentKind::High {
                sharp: false,
                arrow: false,
            },
            WaveToken::HighSharp => SegmentKind::High {
                sharp: true,
                arrow: false,
            },
            WaveToken::HighSharpArrow => SegmentKind::High {
                sharp: true,
                arrow: !is_extension,
            },
            WaveToken::Unknown => SegmentKind::Unknown,
            WaveToken::HighZ => SegmentKind::HighZ,
            WaveToken::DataDefault => SegmentKind::Data { color_idx: 0 },
            WaveToken::DataColor(idx) => SegmentKind::Data { color_idx: idx },
            WaveToken::PosPulse => SegmentKind::ClockPulse {
                rising: true,
                arrow: false,
            },
            WaveToken::PosPulseArrow => SegmentKind::ClockPulse {
                rising: true,
                arrow: true,
            },
            WaveToken::NegPulse => SegmentKind::ClockPulse {
                rising: false,
                arrow: false,
            },
            WaveToken::NegPulseArrow => SegmentKind::ClockPulse {
                rising: false,
                arrow: true,
            },
            WaveToken::PullUp => SegmentKind::PullUp,
            WaveToken::PullDown => SegmentKind::PullDown,
            WaveToken::Repeat | WaveToken::Gap => SegmentKind::Blank,
        };

        if matches!(kind, SegmentKind::ClockPulse { .. }) {
            segments.push(WaveSegment {
                kind,
                x0,
                x1,
                label: String::new(),
            });
            continue;
        }

        if is_extension && let Some(prev) = segments.last_mut() {
            prev.x1 = x1;
            continue;
        }

        if let Some(prev) = segments.last_mut()
            && prev.kind.is_level_mergeable(kind)
        {
            prev.x1 = x1;
            continue;
        }

        let label = if matches!(kind, SegmentKind::Data { .. }) {
            let s = lane.data.get(data_idx).cloned().unwrap_or_default();
            data_idx += 1;
            s
        } else {
            String::new()
        };

        segments.push(WaveSegment {
            kind,
            x0,
            x1,
            label,
        });
    }

    (segments, gap_centers)
}

#[allow(clippy::too_many_arguments)]
fn draw_lane_waveform(
    canvas: &mut Canvas,
    lane: &SignalLane,
    wave_x0: f32,
    lane_y: f32,
    wave_w: f32,
    lane_cw: f32,
    font_family: &str,
    palette: &WaveDromPalette,
    tooltip_show: bool,
) {
    let (segments, gap_centers) = compile_segments(lane, lane_cw);
    if segments.is_empty() {
        return;
    }

    let y_top = lane_y + 2.5;
    let y_bot = lane_y + LANE_H - 2.5;
    let y_mid = (y_top + y_bot) * 0.5;
    let slope = (lane_cw * 0.14).clamp(2.5, 6.0);

    // Compute bevel span around each boundary between adjacent segments.
    let n = segments.len();
    let mut left_bevel = vec![0.0_f32; n];
    let mut right_bevel = vec![0.0_f32; n];

    for i in 0..n {
        let seg = &segments[i];
        let seg_w = (seg.x1 - seg.x0).max(0.0);
        if i > 0 {
            let prev = &segments[i - 1];
            let sharp = is_sharp_transition(prev.kind, seg.kind);
            if !sharp && prev.kind != SegmentKind::Blank && seg.kind != SegmentKind::Blank {
                let half = (slope * 0.5)
                    .min(seg_w * 0.35)
                    .min(((prev.x1 - prev.x0) * 0.35).max(0.0));
                if seg.kind.is_box() {
                    left_bevel[i] = slope.min(seg_w * 0.4);
                } else {
                    left_bevel[i] = half;
                }
            }
        }
        if i + 1 < n {
            let next = &segments[i + 1];
            let sharp = is_sharp_transition(seg.kind, next.kind);
            if !sharp && seg.kind != SegmentKind::Blank && next.kind != SegmentKind::Blank {
                let half = (slope * 0.5)
                    .min(seg_w * 0.35)
                    .min(((next.x1 - next.x0) * 0.35).max(0.0));
                if seg.kind.is_box() {
                    right_bevel[i] = slope.min(seg_w * 0.4);
                } else {
                    right_bevel[i] = half;
                }
            }
        }
    }

    // Pass 1: Fills (and hatch lines for Unknown `x` blocks).
    for (i, seg) in segments.iter().enumerate() {
        if seg.x1 <= 0.0 || seg.x0 >= wave_w {
            continue;
        }
        if !seg.kind.is_box() {
            continue;
        }
        let vx0 = seg.x0.max(0.0);
        let vx1 = seg.x1.min(wave_w);
        if vx1 - vx0 <= 0.2 {
            continue;
        }

        let l_bev = if seg.x0 >= 0.0 && i > 0 {
            left_bevel[i].min((vx1 - vx0) * 0.45)
        } else {
            0.0
        };
        let r_bev = if seg.x1 <= wave_w && i + 1 < n {
            right_bevel[i].min((vx1 - vx0) * 0.45)
        } else {
            0.0
        };

        let mut pts = Vec::with_capacity(6);
        if l_bev > 0.0 {
            let l_mid_y = match segments.get(i.wrapping_sub(1)).map(|p| p.kind) {
                Some(SegmentKind::Low { .. } | SegmentKind::PullDown) => y_bot,
                Some(SegmentKind::High { .. } | SegmentKind::PullUp) => y_top,
                _ => y_mid,
            };
            if (l_mid_y - y_top).abs() > 0.1 {
                pts.push(Point {
                    x: wave_x0 + vx0,
                    y: l_mid_y,
                });
            }
            pts.push(Point {
                x: wave_x0 + vx0 + l_bev,
                y: y_top,
            });
        } else {
            pts.push(Point {
                x: wave_x0 + vx0,
                y: y_top,
            });
        }

        if r_bev > 0.0 {
            let r_mid_y = match segments.get(i + 1).map(|nx| nx.kind) {
                Some(SegmentKind::Low { .. } | SegmentKind::PullDown) => y_bot,
                Some(SegmentKind::High { .. } | SegmentKind::PullUp) => y_top,
                _ => y_mid,
            };
            if (r_mid_y - y_top).abs() < 0.1 {
                pts.push(Point {
                    x: wave_x0 + vx1,
                    y: y_top,
                });
                pts.push(Point {
                    x: wave_x0 + vx1 - r_bev,
                    y: y_bot,
                });
            } else if (r_mid_y - y_bot).abs() < 0.1 {
                pts.push(Point {
                    x: wave_x0 + vx1 - r_bev,
                    y: y_top,
                });
                pts.push(Point {
                    x: wave_x0 + vx1,
                    y: y_bot,
                });
            } else {
                pts.push(Point {
                    x: wave_x0 + vx1 - r_bev,
                    y: y_top,
                });
                pts.push(Point {
                    x: wave_x0 + vx1,
                    y: y_mid,
                });
                pts.push(Point {
                    x: wave_x0 + vx1 - r_bev,
                    y: y_bot,
                });
            }
        } else {
            pts.push(Point {
                x: wave_x0 + vx1,
                y: y_top,
            });
            pts.push(Point {
                x: wave_x0 + vx1,
                y: y_bot,
            });
        }

        if l_bev > 0.0 {
            pts.push(Point {
                x: wave_x0 + vx0 + l_bev,
                y: y_bot,
            });
        } else {
            pts.push(Point {
                x: wave_x0 + vx0,
                y: y_bot,
            });
        }

        let fill_color = match seg.kind {
            SegmentKind::Unknown => palette.x_fill,
            SegmentKind::Data { color_idx } => palette.wave_data_fill(color_idx),
            _ => unreachable!(),
        };

        let poly_title = match seg.kind {
            SegmentKind::Data { .. } if tooltip_show && !seg.label.is_empty() => {
                Some(if lane.name.is_empty() {
                    seg.label.clone()
                } else {
                    format!("{}: {}", lane.name, seg.label)
                })
            }
            _ => None,
        };
        canvas.polygon(Polygon {
            points: pts,
            fill: Some(fill_color),
            color: None,
            title: poly_title,
            ..Default::default()
        });

        if seg.kind == SegmentKind::Unknown {
            draw_diagonal_hatch(
                canvas,
                super::super::util::Box {
                    left: wave_x0 + vx0 + l_bev * 0.6,
                    top: y_top + 1.0,
                    right: wave_x0 + vx1 - r_bev * 0.6,
                    bottom: y_bot - 1.0,
                },
                5.0,
                0.9,
                palette.x_hatch_stroke,
            );
        }
    }

    // Pass 2: Waveform strokes & pulse arrows.
    let mut stroke_d = String::with_capacity(n * 32);
    let mut dashed_d = String::new();
    let mut prev_exit_y: Option<f32> = None;

    for (i, seg) in segments.iter().enumerate() {
        if seg.x1 <= 0.0 || seg.x0 >= wave_w {
            prev_exit_y = segment_exit_y(seg.kind, y_top, y_mid, y_bot);
            continue;
        }
        let vx0 = seg.x0.max(0.0);
        let vx1 = seg.x1.min(wave_w);
        if vx1 - vx0 <= 0.1 {
            prev_exit_y = segment_exit_y(seg.kind, y_top, y_mid, y_bot);
            continue;
        }

        match seg.kind {
            SegmentKind::Blank => {
                prev_exit_y = None;
            }
            SegmentKind::Low { sharp, arrow } => {
                let target_y = y_bot;
                let entry_x = wave_x0 + vx0;
                let end_x = wave_x0 + vx1;
                if seg.x0 >= 0.0
                    && let Some(py) = prev_exit_y
                    && (py - target_y).abs() > 0.2
                {
                    if sharp {
                        push_move_line(&mut stroke_d, entry_x, py, entry_x, target_y);
                        push_line(&mut stroke_d, end_x, target_y);
                    } else {
                        let bev = left_bevel[i].min((vx1 - vx0) * 0.5);
                        let trans_end = (entry_x + bev).min(end_x);
                        push_move_line(&mut stroke_d, entry_x, py, trans_end, target_y);
                        push_line(&mut stroke_d, end_x, target_y);
                    }
                } else if seg.x0 >= 0.0 && arrow {
                    push_move_line(&mut stroke_d, entry_x, y_top, entry_x, target_y);
                    push_line(&mut stroke_d, end_x, target_y);
                } else {
                    push_move_line(&mut stroke_d, entry_x, target_y, end_x, target_y);
                }
                if arrow && seg.x0 >= 0.0 {
                    draw_edge_arrowhead(canvas, entry_x, y_mid, false, palette.wave_stroke);
                }
                prev_exit_y = Some(target_y);
            }
            SegmentKind::High { sharp, arrow } => {
                let target_y = y_top;
                let entry_x = wave_x0 + vx0;
                let end_x = wave_x0 + vx1;
                if seg.x0 >= 0.0
                    && let Some(py) = prev_exit_y
                    && (py - target_y).abs() > 0.2
                {
                    if sharp {
                        push_move_line(&mut stroke_d, entry_x, py, entry_x, target_y);
                        push_line(&mut stroke_d, end_x, target_y);
                    } else {
                        let bev = left_bevel[i].min((vx1 - vx0) * 0.5);
                        let trans_end = (entry_x + bev).min(end_x);
                        push_move_line(&mut stroke_d, entry_x, py, trans_end, target_y);
                        push_line(&mut stroke_d, end_x, target_y);
                    }
                } else if seg.x0 >= 0.0 && arrow {
                    push_move_line(&mut stroke_d, entry_x, y_bot, entry_x, target_y);
                    push_line(&mut stroke_d, end_x, target_y);
                } else {
                    push_move_line(&mut stroke_d, entry_x, target_y, end_x, target_y);
                }
                if arrow && seg.x0 >= 0.0 {
                    draw_edge_arrowhead(canvas, entry_x, y_mid, true, palette.wave_stroke);
                }
                prev_exit_y = Some(target_y);
            }
            SegmentKind::HighZ => {
                let target_y = y_mid;
                let entry_x = wave_x0 + vx0;
                let end_x = wave_x0 + vx1;
                if seg.x0 >= 0.0
                    && let Some(py) = prev_exit_y
                    && (py - target_y).abs() > 0.2
                {
                    let bev = left_bevel[i].min((vx1 - vx0) * 0.5);
                    let trans_end = (entry_x + bev).min(end_x);
                    push_move_line(&mut stroke_d, entry_x, py, trans_end, target_y);
                    push_line(&mut stroke_d, end_x, target_y);
                } else {
                    push_move_line(&mut stroke_d, entry_x, target_y, end_x, target_y);
                }
                prev_exit_y = Some(target_y);
            }
            SegmentKind::PullUp => {
                let start_y = prev_exit_y.unwrap_or(y_bot);
                let x_a = wave_x0 + vx0;
                let x_b = wave_x0 + vx1;
                let x_m = x_a + (x_b - x_a) * 0.35;
                push_move_line(&mut dashed_d, x_a, start_y, x_m, y_top);
                push_line(&mut dashed_d, x_b, y_top);
                prev_exit_y = Some(y_top);
            }
            SegmentKind::PullDown => {
                let start_y = prev_exit_y.unwrap_or(y_top);
                let x_a = wave_x0 + vx0;
                let x_b = wave_x0 + vx1;
                let x_m = x_a + (x_b - x_a) * 0.35;
                push_move_line(&mut dashed_d, x_a, start_y, x_m, y_bot);
                push_line(&mut dashed_d, x_b, y_bot);
                prev_exit_y = Some(y_bot);
            }
            SegmentKind::ClockPulse { rising, arrow } => {
                let half_x = (seg.x0 + seg.x1) * 0.5;
                let first_y = if rising { y_top } else { y_bot };
                let second_y = if rising { y_bot } else { y_top };
                let start_y = prev_exit_y.unwrap_or(second_y);

                if seg.x0 >= 0.0 && seg.x0 <= wave_w {
                    let sx = wave_x0 + seg.x0;
                    if (start_y - first_y).abs() > 0.2 {
                        push_move_line(&mut stroke_d, sx, start_y, sx, first_y);
                    } else {
                        push_move(&mut stroke_d, sx, first_y);
                    }
                    if arrow {
                        draw_edge_arrowhead(canvas, sx, y_mid, rising, palette.wave_stroke);
                    }
                } else {
                    let cur_y = if half_x > 0.0 { first_y } else { second_y };
                    push_move(&mut stroke_d, wave_x0, cur_y);
                }

                if half_x > 0.0 && half_x < wave_w {
                    push_line(&mut stroke_d, wave_x0 + half_x, first_y);
                    push_line(&mut stroke_d, wave_x0 + half_x, second_y);
                }
                let active_end_y = if seg.x1 <= half_x { first_y } else { second_y };
                if vx1 > half_x.max(0.0) {
                    push_line(&mut stroke_d, wave_x0 + vx1, active_end_y);
                } else if vx1 > vx0 {
                    push_line(&mut stroke_d, wave_x0 + vx1, first_y);
                }

                prev_exit_y = Some(second_y);
            }
            SegmentKind::Unknown | SegmentKind::Data { .. } => {
                let l_bev = if seg.x0 >= 0.0 && i > 0 {
                    left_bevel[i].min((vx1 - vx0) * 0.45)
                } else {
                    0.0
                };
                let r_bev = if seg.x1 <= wave_w && i + 1 < n {
                    right_bevel[i].min((vx1 - vx0) * 0.45)
                } else {
                    0.0
                };
                let x_lt = wave_x0 + vx0 + l_bev;
                let x_rt = wave_x0 + vx1 - r_bev;
                let x_l = wave_x0 + vx0;
                let x_r = wave_x0 + vx1;

                // Top & bottom rails
                push_move_line(&mut stroke_d, x_lt, y_top, x_rt, y_top);
                push_move_line(&mut stroke_d, x_lt, y_bot, x_rt, y_bot);

                // Left transition edge
                if l_bev > 0.0 {
                    match segments.get(i.wrapping_sub(1)).map(|p| p.kind) {
                        Some(SegmentKind::Low { .. } | SegmentKind::PullDown) => {
                            push_move_line(&mut stroke_d, x_l, y_bot, x_lt, y_top);
                            push_move_line(&mut stroke_d, x_l, y_bot, x_lt, y_bot);
                        }
                        Some(SegmentKind::High { .. } | SegmentKind::PullUp) => {
                            push_move_line(&mut stroke_d, x_l, y_top, x_lt, y_top);
                            push_move_line(&mut stroke_d, x_l, y_top, x_lt, y_bot);
                        }
                        _ => {
                            push_move_line(&mut stroke_d, x_l, y_mid, x_lt, y_top);
                            push_move_line(&mut stroke_d, x_l, y_mid, x_lt, y_bot);
                        }
                    }
                } else if seg.x0 > 0.0 && i > 0 {
                    // Sharp boundary from previous segment or blank lead-in.
                    push_move_line(&mut stroke_d, x_l, y_top, x_l, y_bot);
                } else if i == 0 && seg.x0 >= 0.0 {
                    push_move_line(&mut stroke_d, x_l, y_top, x_l, y_bot);
                }

                // Right transition edge
                let next_exit_y = if r_bev > 0.0 {
                    match segments.get(i + 1).map(|nx| nx.kind) {
                        Some(SegmentKind::Low { .. } | SegmentKind::PullDown) => {
                            push_move_line(&mut stroke_d, x_rt, y_top, x_r, y_bot);
                            push_move_line(&mut stroke_d, x_rt, y_bot, x_r, y_bot);
                            y_bot
                        }
                        Some(SegmentKind::High { .. } | SegmentKind::PullUp) => {
                            push_move_line(&mut stroke_d, x_rt, y_bot, x_r, y_top);
                            push_move_line(&mut stroke_d, x_rt, y_top, x_r, y_top);
                            y_top
                        }
                        _ => {
                            push_move_line(&mut stroke_d, x_rt, y_top, x_r, y_mid);
                            push_move_line(&mut stroke_d, x_rt, y_bot, x_r, y_mid);
                            y_mid
                        }
                    }
                } else {
                    if seg.x1 <= wave_w && i + 1 == n {
                        push_move_line(&mut stroke_d, x_r, y_top, x_r, y_bot);
                    }
                    y_mid
                };

                prev_exit_y = Some(next_exit_y);
            }
        }
    }

    if !stroke_d.is_empty() {
        canvas.append(super::super::component::Component::RawPath(RawPath {
            d: stroke_d,
            fill: None,
            stroke: Some(palette.wave_stroke),
            stroke_width: 1.5,
            stroke_linecap: Some("round"),
            stroke_linejoin: Some("round"),
            ..Default::default()
        }));
    }
    if !dashed_d.is_empty() {
        canvas.append(super::super::component::Component::RawPath(RawPath {
            d: dashed_d,
            fill: None,
            stroke: Some(palette.wave_stroke),
            stroke_width: 1.4,
            stroke_dash_array: Some("3,2".to_string()),
            stroke_linecap: Some("round"),
            stroke_linejoin: Some("round"),
            ..Default::default()
        }));
    }

    // Pass 3: Data labels centered in visible data boxes (avoiding `|` gap breaks).
    for (i, seg) in segments.iter().enumerate() {
        let SegmentKind::Data { color_idx } = seg.kind else {
            continue;
        };
        if seg.label.is_empty() || seg.x1 <= 0.0 || seg.x0 >= wave_w {
            continue;
        }
        let vx0 = seg.x0.max(0.0) + left_bevel[i];
        let vx1 = seg.x1.min(wave_w) - right_bevel[i];
        if vx1 - vx0 < 6.0 {
            continue;
        }
        let (box_l, box_r) = widest_gap_free_interval(vx0, vx1, &gap_centers);
        let avail = (box_r - box_l - 4.0).max(2.0);
        let fill = palette.wave_data_fill(color_idx);
        let fg = ensure_readable_text(fill, palette.fg);

        let (sz, text) = fit_label_in_width(font_family, &seg.label, avail, DATA_FONT_SIZE, 8.5);
        if !text.is_empty() {
            canvas.text_unmeasured(Text {
                text,
                font_family: Some(font_family.to_string()),
                font_size: Some(sz),
                font_color: Some(fg),
                x: Some(wave_x0 + (box_l + box_r) * 0.5),
                y: Some(y_mid),
                text_anchor: Some("middle".to_string()),
                dominant_baseline: Some("central".to_string()),
                ..Default::default()
            });
        }
    }

    // Pass 4: Gap (`|`) break slashes on top of the waveform.
    for gx in gap_centers {
        if gx >= 2.0 && gx <= wave_w - 2.0 {
            draw_gap_break(canvas, wave_x0 + gx, y_top, y_bot, palette);
        }
    }
}

fn widest_gap_free_interval(vx0: f32, vx1: f32, gaps: &[f32]) -> (f32, f32) {
    let mut cuts: Vec<f32> = Vec::new();
    for &g in gaps {
        if g > vx0 + 4.0 && g < vx1 - 4.0 {
            cuts.push(g);
        }
    }
    if cuts.is_empty() {
        return (vx0, vx1);
    }
    let mut best = (vx0, cuts[0] - 4.0);
    let mut best_w = best.1 - best.0;
    for w in cuts.windows(2) {
        let a = w[0] + 4.0;
        let b = w[1] - 4.0;
        if b - a > best_w {
            best = (a, b);
            best_w = b - a;
        }
    }
    let last_a = cuts.last().copied().unwrap_or(vx0) + 4.0;
    if vx1 - last_a > best_w {
        best = (last_a, vx1);
    }
    best
}

fn is_sharp_transition(a: SegmentKind, b: SegmentKind) -> bool {
    matches!(
        a,
        SegmentKind::Low { sharp: true, .. }
            | SegmentKind::High { sharp: true, .. }
            | SegmentKind::ClockPulse { .. }
    ) || matches!(
        b,
        SegmentKind::Low { sharp: true, .. }
            | SegmentKind::High { sharp: true, .. }
            | SegmentKind::ClockPulse { .. }
    )
}

fn segment_exit_y(kind: SegmentKind, y_top: f32, y_mid: f32, y_bot: f32) -> Option<f32> {
    match kind {
        SegmentKind::Blank => None,
        SegmentKind::Low { .. } | SegmentKind::PullDown => Some(y_bot),
        SegmentKind::High { .. } | SegmentKind::PullUp => Some(y_top),
        SegmentKind::HighZ | SegmentKind::Unknown | SegmentKind::Data { .. } => Some(y_mid),
        SegmentKind::ClockPulse { rising, .. } => Some(if rising { y_bot } else { y_top }),
    }
}

fn push_move(out: &mut String, x: f32, y: f32) {
    if !out.is_empty() {
        out.push(' ');
    }
    out.push_str("M ");
    write_float(out, x);
    out.push(' ');
    write_float(out, y);
}

fn push_line(out: &mut String, x: f32, y: f32) {
    out.push_str(" L ");
    write_float(out, x);
    out.push(' ');
    write_float(out, y);
}

fn push_move_line(out: &mut String, x1: f32, y1: f32, x2: f32, y2: f32) {
    push_move(out, x1, y1);
    push_line(out, x2, y2);
}

fn draw_edge_arrowhead(canvas: &mut Canvas, x: f32, y: f32, up: bool, color: Color) {
    let pts = if up {
        vec![
            Point { x, y: y - 4.2 },
            Point {
                x: x - 3.2,
                y: y + 2.4,
            },
            Point {
                x: x + 3.2,
                y: y + 2.4,
            },
        ]
    } else {
        vec![
            Point { x, y: y + 4.2 },
            Point {
                x: x - 3.2,
                y: y - 2.4,
            },
            Point {
                x: x + 3.2,
                y: y - 2.4,
            },
        ]
    };
    canvas.polygon(Polygon {
        points: pts,
        fill: Some(color),
        color: None,
        ..Default::default()
    });
}

fn draw_gap_break(canvas: &mut Canvas, cx: f32, y_top: f32, y_bot: f32, palette: &WaveDromPalette) {
    let yt = y_top - 3.0;
    let yb = y_bot + 3.0;
    let h = yb - yt;
    let bow = 2.4_f32;
    let dx = 2.2_f32;

    let left_x = cx - dx;
    let right_x = cx + dx;
    let q1y = yt + h * 0.25;
    let q3y = yt + h * 0.75;

    let mut fill_d = String::with_capacity(160);
    let _ = write!(
        fill_d,
        "M {} {} C {} {}, {} {}, {} {} L {} {} C {} {}, {} {}, {} {} Z",
        format_float(left_x + 1.0),
        format_float(yt),
        format_float(left_x - bow),
        format_float(q1y),
        format_float(left_x + bow),
        format_float(q3y),
        format_float(left_x - 1.0),
        format_float(yb),
        format_float(right_x - 1.0),
        format_float(yb),
        format_float(right_x + bow),
        format_float(q3y),
        format_float(right_x - bow),
        format_float(q1y),
        format_float(right_x + 1.0),
        format_float(yt),
    );
    canvas.append(super::super::component::Component::RawPath(RawPath {
        d: fill_d,
        fill: Some(palette.opaque_bg),
        stroke: None,
        ..Default::default()
    }));

    let mut stroke_d = String::with_capacity(160);
    let _ = write!(
        stroke_d,
        "M {} {} C {} {}, {} {}, {} {} M {} {} C {} {}, {} {}, {} {}",
        format_float(left_x + 1.0),
        format_float(yt),
        format_float(left_x - bow),
        format_float(q1y),
        format_float(left_x + bow),
        format_float(q3y),
        format_float(left_x - 1.0),
        format_float(yb),
        format_float(right_x + 1.0),
        format_float(yt),
        format_float(right_x - bow),
        format_float(q1y),
        format_float(right_x + bow),
        format_float(q3y),
        format_float(right_x - 1.0),
        format_float(yb),
    );
    canvas.append(super::super::component::Component::RawPath(RawPath {
        d: stroke_d,
        fill: None,
        stroke: Some(palette.wave_stroke),
        stroke_width: 1.35,
        stroke_linecap: Some("round"),
        ..Default::default()
    }));
}

fn draw_edge(
    canvas: &mut Canvas,
    edge: &EdgeSpec,
    (x1, y1): (f32, f32),
    (x2, y2): (f32, f32),
    font_family: &str,
    palette: &WaveDromPalette,
) {
    let mut d = String::with_capacity(96);
    let (start_dir, end_dir, label_pt) = match edge.kind {
        EdgePathKind::Straight => {
            push_move_line(&mut d, x1, y1, x2, y2);
            let dir = (x2 - x1, y2 - y1);
            ((-dir.0, -dir.1), dir, ((x1 + x2) * 0.5, (y1 + y2) * 0.5))
        }
        EdgePathKind::Spline => {
            let dx = x2 - x1;
            let bow = if dx.abs() < 2.0 { 18.0 } else { 0.0 };
            let cx1 = x1 + dx * 0.5 + bow;
            let cx2 = x2 - dx * 0.5 + bow;
            let _ = write!(
                d,
                "M {} {} C {} {}, {} {}, {} {}",
                format_float(x1),
                format_float(y1),
                format_float(cx1),
                format_float(y1),
                format_float(cx2),
                format_float(y2),
                format_float(x2),
                format_float(y2),
            );
            let mid = cubic_eval((x1, y1), (cx1, y1), (cx2, y2), (x2, y2), 0.5);
            let s_dir = if (cx1 - x1).abs() > 0.1 {
                (x1 - cx1, 0.0)
            } else {
                (x1 - x2, y1 - y2)
            };
            let e_dir = if (x2 - cx2).abs() > 0.1 {
                (x2 - cx2, 0.0)
            } else {
                (x2 - x1, y2 - y1)
            };
            (s_dir, e_dir, mid)
        }
        EdgePathKind::StraightToCurve => {
            let cx1 = x2;
            let cy1 = y1;
            let cx2 = x2;
            let cy2 = (y1 + y2) * 0.5;
            let _ = write!(
                d,
                "M {} {} C {} {}, {} {}, {} {}",
                format_float(x1),
                format_float(y1),
                format_float(cx1),
                format_float(cy1),
                format_float(cx2),
                format_float(cy2),
                format_float(x2),
                format_float(y2),
            );
            let mid = cubic_eval((x1, y1), (cx1, cy1), (cx2, cy2), (x2, y2), 0.5);
            let s_dir = if (x1 - cx1).abs() > 0.1 {
                (x1 - cx1, 0.0)
            } else {
                (x1 - x2, y1 - y2)
            };
            let e_dir = if (y2 - cy2).abs() > 0.1 {
                (0.0, y2 - cy2)
            } else {
                (x2 - x1, y2 - y1)
            };
            (s_dir, e_dir, mid)
        }
        EdgePathKind::CurveToStraight => {
            let cx1 = x1;
            let cy1 = (y1 + y2) * 0.5;
            let cx2 = x1;
            let cy2 = y2;
            let _ = write!(
                d,
                "M {} {} C {} {}, {} {}, {} {}",
                format_float(x1),
                format_float(y1),
                format_float(cx1),
                format_float(cy1),
                format_float(cx2),
                format_float(cy2),
                format_float(x2),
                format_float(y2),
            );
            let mid = cubic_eval((x1, y1), (cx1, cy1), (cx2, cy2), (x2, y2), 0.5);
            let s_dir = if (y1 - cy1).abs() > 0.1 {
                (0.0, y1 - cy1)
            } else {
                (x1 - x2, y1 - y2)
            };
            let e_dir = if (x2 - cx2).abs() > 0.1 {
                (x2 - cx2, 0.0)
            } else {
                (x2 - x1, y2 - y1)
            };
            (s_dir, e_dir, mid)
        }
        EdgePathKind::OrthoHV => {
            let _ = write!(
                d,
                "M {} {} L {} {} L {} {}",
                format_float(x1),
                format_float(y1),
                format_float(x2),
                format_float(y1),
                format_float(x2),
                format_float(y2),
            );
            let mid = if (x2 - x1).abs() >= (y2 - y1).abs() {
                ((x1 + x2) * 0.5, y1)
            } else {
                (x2, (y1 + y2) * 0.5)
            };
            let s_dir = if (x1 - x2).abs() > 0.1 {
                (x1 - x2, 0.0)
            } else {
                (0.0, y1 - y2)
            };
            let e_dir = if (y2 - y1).abs() > 0.1 {
                (0.0, y2 - y1)
            } else {
                (x2 - x1, 0.0)
            };
            (s_dir, e_dir, mid)
        }
        EdgePathKind::OrthoVH => {
            let _ = write!(
                d,
                "M {} {} L {} {} L {} {}",
                format_float(x1),
                format_float(y1),
                format_float(x1),
                format_float(y2),
                format_float(x2),
                format_float(y2),
            );
            let mid = if (y2 - y1).abs() >= (x2 - x1).abs() {
                (x1, (y1 + y2) * 0.5)
            } else {
                ((x1 + x2) * 0.5, y2)
            };
            let s_dir = if (y1 - y2).abs() > 0.1 {
                (0.0, y1 - y2)
            } else {
                (x1 - x2, 0.0)
            };
            let e_dir = if (x2 - x1).abs() > 0.1 {
                (x2 - x1, 0.0)
            } else {
                (0.0, y2 - y1)
            };
            (s_dir, e_dir, mid)
        }
        EdgePathKind::OrthoHVH => {
            let mx = (x1 + x2) * 0.5;
            let _ = write!(
                d,
                "M {} {} L {} {} L {} {} L {} {}",
                format_float(x1),
                format_float(y1),
                format_float(mx),
                format_float(y1),
                format_float(mx),
                format_float(y2),
                format_float(x2),
                format_float(y2),
            );
            let s_dir = if (x1 - mx).abs() > 0.1 {
                (x1 - mx, 0.0)
            } else {
                (0.0, y1 - y2)
            };
            let e_dir = if (x2 - mx).abs() > 0.1 {
                (x2 - mx, 0.0)
            } else {
                (0.0, y2 - y1)
            };
            (s_dir, e_dir, (mx, (y1 + y2) * 0.5))
        }
    };

    canvas.append(super::super::component::Component::RawPath(RawPath {
        d,
        fill: None,
        stroke: Some(palette.edge_stroke),
        stroke_width: 1.4,
        stroke_linecap: Some("round"),
        stroke_linejoin: Some("round"),
        ..Default::default()
    }));

    if edge.start_arrow {
        draw_oriented_arrowhead(
            canvas,
            x1,
            y1,
            start_dir.0,
            start_dir.1,
            palette.edge_stroke,
        );
    }
    if edge.end_arrow {
        draw_oriented_arrowhead(canvas, x2, y2, end_dir.0, end_dir.1, palette.edge_stroke);
    }

    if !edge.label.is_empty() {
        let tw = measure_text(font_family, EDGE_FONT_SIZE, &edge.label);
        let pw = tw + 8.0;
        let ph = 15.0;
        canvas.rect(Rect {
            left: label_pt.0 - pw * 0.5,
            top: label_pt.1 - ph * 0.5,
            width: pw,
            height: ph,
            rx: Some(3.0),
            ry: Some(3.0),
            fill: Some(Fill::Solid(palette.edge_label_bg)),
            color: Some(palette.grid_stroke),
            stroke_width: Some(0.6),
            ..Default::default()
        });
        canvas.text_unmeasured(Text {
            text: edge.label.clone(),
            font_family: Some(font_family.to_string()),
            font_size: Some(EDGE_FONT_SIZE),
            font_color: Some(palette.edge_label_color),
            x: Some(label_pt.0),
            y: Some(label_pt.1),
            text_anchor: Some("middle".to_string()),
            dominant_baseline: Some("central".to_string()),
            ..Default::default()
        });
    }
}

fn cubic_eval(
    p0: (f32, f32),
    p1: (f32, f32),
    p2: (f32, f32),
    p3: (f32, f32),
    t: f32,
) -> (f32, f32) {
    let mt = 1.0 - t;
    let a = mt * mt * mt;
    let b = 3.0 * mt * mt * t;
    let c = 3.0 * mt * t * t;
    let d = t * t * t;
    (
        a * p0.0 + b * p1.0 + c * p2.0 + d * p3.0,
        a * p0.1 + b * p1.1 + c * p2.1 + d * p3.1,
    )
}

fn draw_oriented_arrowhead(
    canvas: &mut Canvas,
    tip_x: f32,
    tip_y: f32,
    dx: f32,
    dy: f32,
    color: Color,
) {
    let len = dx.hypot(dy);
    if len < 0.01 {
        return;
    }
    let ux = dx / len;
    let uy = dy / len;
    let nx = -uy;
    let ny = ux;
    let head_len = 7.0_f32;
    let half_w = 3.2_f32;
    let bx = tip_x - ux * head_len;
    let by = tip_y - uy * head_len;

    canvas.polygon(Polygon {
        points: vec![
            Point { x: tip_x, y: tip_y },
            Point {
                x: bx + nx * half_w,
                y: by + ny * half_w,
            },
            Point {
                x: bx - nx * half_w,
                y: by - ny * half_w,
            },
        ],
        fill: Some(color),
        color: None,
        ..Default::default()
    });
}
