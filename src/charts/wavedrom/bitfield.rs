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

//! Renderer for WaveDrom register bitfield (`reg`) diagrams.

use super::super::base::{
    compute_diagram_header_height, create_scaled_diagram_canvas, draw_diagram_header,
};
use super::super::canvas::Canvas;
use super::super::color::Color;
use super::super::common::{AnimationConfig, Fill};
use super::super::component::{RawPath, Rect, Text};
use super::super::error::Result;
use super::super::theme::Theme;
use super::super::util::{format_float, write_float};
use super::palette::WaveDromPalette;
use super::parser::{BitfieldColor, BitfieldDiagram, BitfieldEntry, WaveSkin};
use super::{
    WaveDromChart, compute_chart_header_min_width, draw_diagonal_hatch, fit_label_in_width,
    measure_text,
};

const TOP_PAD: f32 = 12.0;
const BOTTOM_PAD: f32 = 12.0;
const SIDE_PAD: f32 = 16.0;

struct LaneSegment<'a> {
    lo_bit: usize,
    hi_bit: usize,
    field_lo: usize,
    field_hi: usize,
    field_idx: usize,
    entry: &'a BitfieldEntry,
    is_reserved: bool,
}

struct LaneLayout<'a> {
    segments: Vec<LaneSegment<'a>>,
    bitnum_h: f32,
    box_h: f32,
    y: f32,
}

pub(crate) fn render(
    chart: &WaveDromChart,
    diagram: &BitfieldDiagram,
    theme: &Theme,
) -> Result<(String, f32, f32)> {
    let bg_override = chart
        .has_custom_background()
        .then_some(chart.base.background_color);
    let palette = WaveDromPalette::from_theme(theme, bg_override, WaveSkin::Default);
    let font_family = chart.resolved_font_family(theme);

    let field_sum: usize = diagram.fields.iter().map(|f| f.bits).sum();
    let total_bits = diagram.config.bits.unwrap_or(field_sum).max(field_sum);
    let reserved_tail = (total_bits > field_sum).then(|| BitfieldEntry {
        bits: total_bits - field_sum,
        name: None,
        attr: Vec::new(),
        color: BitfieldColor::Default,
        rotate: 0.0,
    });

    let mut all_entries: Vec<(&BitfieldEntry, bool)> = diagram
        .fields
        .iter()
        .map(|e| (e, e.name.is_none()))
        .collect();
    if let Some(ref tail) = reserved_tail {
        all_entries.push((tail, true));
    }

    let lanes = diagram.config.lanes.max(1);
    let bits_per_lane = total_bits.div_ceil(lanes).max(1);
    let grid_w = diagram
        .config
        .hspace
        .unwrap_or_else(|| (bits_per_lane as f32 * 40.0).clamp(320.0, 800.0));
    let bit_w = grid_w / bits_per_lane as f32;

    let base_fs = diagram.config.fontsize;
    let bitnum_fs = (base_fs * 0.78).clamp(8.5, 13.0);
    let attr_fs = (base_fs * 0.82).clamp(9.0, 14.0);
    let attr_line_h = attr_fs + 3.0;

    // Slice fields into lane-level segments.
    let mut per_lane: Vec<Vec<LaneSegment<'_>>> = (0..lanes).map(|_| Vec::new()).collect();
    let mut bit_cursor = 0usize;
    for (field_idx, (entry, is_reserved)) in all_entries.iter().enumerate() {
        let f_lo = bit_cursor;
        let f_hi = bit_cursor + entry.bits - 1;
        bit_cursor += entry.bits;

        let start_lane = f_lo / bits_per_lane;
        let end_lane = f_hi / bits_per_lane;
        for (lane_idx, lane_segs) in per_lane
            .iter_mut()
            .enumerate()
            .take(end_lane + 1)
            .skip(start_lane)
        {
            let lane_base = lane_idx * bits_per_lane;
            let lane_top = (lane_base + bits_per_lane - 1).min(total_bits - 1);
            let seg_lo = f_lo.max(lane_base);
            let seg_hi = f_hi.min(lane_top);
            lane_segs.push(LaneSegment {
                lo_bit: seg_lo,
                hi_bit: seg_hi,
                field_lo: f_lo,
                field_hi: f_hi,
                field_idx,
                entry,
                is_reserved: *is_reserved,
            });
        }
    }

    // Order lanes vertically: vflip=false puts MSB lane at top; vflip=true puts LSB lane at top.
    let lane_order: Vec<usize> = if diagram.config.vflip {
        (0..lanes).collect()
    } else {
        (0..lanes).rev().collect()
    };

    let compact = diagram.config.compact;
    let default_box_h = if compact {
        32.0
    } else {
        (diagram.config.vspace * 0.48).clamp(32.0, 56.0)
    };

    let mut row_layouts: Vec<LaneLayout<'_>> = Vec::with_capacity(lanes);
    let mut cursor_y = 0.0_f32;

    for (row_idx, &lane_idx) in lane_order.iter().enumerate() {
        let segs = std::mem::take(&mut per_lane[lane_idx]);
        let mut max_attr_lines = 0usize;
        let mut max_rot_h = 0.0_f32;
        for seg in &segs {
            max_attr_lines = max_attr_lines.max(seg.entry.attr.len());
            if seg.entry.rotate.abs() > 0.01
                && let Some(ref nm) = seg.entry.name
            {
                let tw = measure_text(&font_family, base_fs, nm);
                let sin_a = seg.entry.rotate.to_radians().sin().abs();
                let cos_a = seg.entry.rotate.to_radians().cos().abs();
                let needed_h = tw * sin_a + base_fs * cos_a;
                max_rot_h = max_rot_h.max(needed_h);
            }
        }

        let bitnum_h = if compact { 14.0 } else { 16.0 };
        let box_h = default_box_h.max(max_rot_h + 10.0);
        let raw_attr_h = if max_attr_lines == 0 {
            if compact {
                if row_idx + 1 < lanes { 4.0 } else { 2.0 }
            } else {
                12.0
            }
        } else {
            max_attr_lines as f32 * attr_line_h + if compact { 6.0 } else { 12.0 }
        };
        let min_row_h = if compact {
            bitnum_h + box_h + raw_attr_h
        } else {
            diagram.config.vspace.max(bitnum_h + box_h + raw_attr_h)
        };
        let attr_h = (min_row_h - bitnum_h - box_h).max(raw_attr_h);

        row_layouts.push(LaneLayout {
            segments: segs,
            bitnum_h,
            box_h,
            y: cursor_y,
        });
        cursor_y += bitnum_h + box_h + attr_h;
    }
    let grid_total_h = cursor_y.max(40.0);

    // Side margin labels (`config.label.left` / `right`).
    let left_label_w = diagram
        .config
        .label_left
        .iter()
        .map(|s| measure_text(&font_family, base_fs, s))
        .fold(0.0_f32, f32::max);
    let right_label_w = diagram
        .config
        .label_right
        .iter()
        .map(|s| measure_text(&font_family, base_fs, s))
        .fold(0.0_f32, f32::max);
    let left_gutter = if left_label_w > 0.0 {
        left_label_w + 14.0
    } else {
        0.0
    };
    let right_gutter = if right_label_w > 0.0 {
        right_label_w + 14.0
    } else {
        0.0
    };

    let inner_diag_w = SIDE_PAD * 2.0 + left_gutter + grid_w + right_gutter;
    let inner_diag_h = TOP_PAD + grid_total_h + BOTTOM_PAD;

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

    let grid_x0 = chart.base.margin.left + center_shift + SIDE_PAD + left_gutter;
    let grid_y0 = chart.base.margin.top + chart_header_h + TOP_PAD;

    // Draw side labels if present.
    draw_side_labels(
        &mut canvas,
        &diagram.config.label_left,
        &row_layouts,
        grid_x0 - 10.0,
        grid_y0,
        true,
        &font_family,
        base_fs,
        palette.fg,
    );
    draw_side_labels(
        &mut canvas,
        &diagram.config.label_right,
        &row_layouts,
        grid_x0 + grid_w + 10.0,
        grid_y0,
        false,
        &font_family,
        base_fs,
        palette.fg,
    );

    // Draw each lane's bitfield cells, bit numbers, dividers, and attributes.
    for (row_idx, layout) in row_layouts.iter().enumerate() {
        let lane_idx = lane_order[row_idx];
        let lane_base = lane_idx * bits_per_lane;
        let box_y = grid_y0 + layout.y + layout.bitnum_h;

        for seg in &layout.segments {
            let local_lo = seg.lo_bit - lane_base;
            let local_hi = seg.hi_bit - lane_base;
            let (col_start, col_end) = if diagram.config.hflip {
                (local_lo, local_hi)
            } else {
                (bits_per_lane - 1 - local_hi, bits_per_lane - 1 - local_lo)
            };

            let cell_x = grid_x0 + col_start as f32 * bit_w;
            let cell_bits = col_end - col_start + 1;
            let cell_w = cell_bits as f32 * bit_w;

            let seg_tip = tooltip_show.then(|| bitfield_tooltip(seg));
            let wrap_seg = anim.is_some() || seg_tip.is_some();
            if wrap_seg {
                canvas.push_group_open(
                    anim.map(|_| "diag-anim".to_string()),
                    anim.map(|a| a.delay_style(seg.field_idx)),
                    seg_tip,
                );
            }

            let fill = palette.bitfield_fill(seg.entry.color, seg.is_reserved);
            canvas.rect(Rect {
                left: cell_x,
                top: box_y,
                width: cell_w,
                height: layout.box_h,
                fill: Some(Fill::Solid(fill)),
                color: Some(palette.wave_stroke),
                stroke_width: Some(1.2),
                ..Default::default()
            });

            if seg.is_reserved && seg.entry.color == BitfieldColor::Default {
                draw_diagonal_hatch(
                    &mut canvas,
                    super::super::util::Box {
                        left: cell_x + 1.0,
                        top: box_y + 1.0,
                        right: cell_x + cell_w - 1.0,
                        bottom: box_y + layout.box_h - 1.0,
                    },
                    7.0,
                    0.75,
                    palette.x_hatch_stroke,
                );
            }

            // Internal bit-tick marks along top and bottom borders.
            if cell_bits > 1 {
                let tick_h = 4.0_f32.min(layout.box_h * 0.2);
                let mut tick_d = String::new();
                for k in 1..cell_bits {
                    let tx = cell_x + k as f32 * bit_w;
                    if !tick_d.is_empty() {
                        tick_d.push(' ');
                    }
                    tick_d.push_str("M ");
                    write_float(&mut tick_d, tx);
                    tick_d.push(' ');
                    write_float(&mut tick_d, box_y);
                    tick_d.push_str(" L ");
                    write_float(&mut tick_d, tx);
                    tick_d.push(' ');
                    write_float(&mut tick_d, box_y + tick_h);
                    tick_d.push_str(" M ");
                    write_float(&mut tick_d, tx);
                    tick_d.push(' ');
                    write_float(&mut tick_d, box_y + layout.box_h - tick_h);
                    tick_d.push_str(" L ");
                    write_float(&mut tick_d, tx);
                    tick_d.push(' ');
                    write_float(&mut tick_d, box_y + layout.box_h);
                }
                canvas.append(super::super::component::Component::RawPath(RawPath {
                    d: tick_d,
                    fill: None,
                    stroke: Some(palette.wave_stroke),
                    stroke_width: 0.9,
                    ..Default::default()
                }));
            }

            // Bit index labels above the cell.
            let num_y = box_y - 5.0;
            if seg.lo_bit == seg.hi_bit {
                canvas.text_unmeasured(Text {
                    text: seg.lo_bit.to_string(),
                    font_family: Some(font_family.clone()),
                    font_size: Some(bitnum_fs),
                    font_color: Some(palette.muted_text),
                    x: Some(cell_x + cell_w * 0.5),
                    y: Some(num_y),
                    text_anchor: Some("middle".to_string()),
                    ..Default::default()
                });
            } else {
                let (left_num, right_num) = if diagram.config.hflip {
                    (seg.lo_bit.to_string(), seg.hi_bit.to_string())
                } else {
                    (seg.hi_bit.to_string(), seg.lo_bit.to_string())
                };
                let mut nfs = bitnum_fs;
                let pair_w = measure_text(&font_family, nfs, &left_num)
                    + measure_text(&font_family, nfs, &right_num)
                    + 8.0;
                if pair_w > cell_w {
                    nfs = (bitnum_fs * (cell_w / pair_w)).clamp(7.0, bitnum_fs);
                }
                canvas.text_unmeasured(Text {
                    text: left_num,
                    font_family: Some(font_family.clone()),
                    font_size: Some(nfs),
                    font_color: Some(palette.muted_text),
                    x: Some(cell_x + 3.0),
                    y: Some(num_y),
                    text_anchor: Some("start".to_string()),
                    ..Default::default()
                });
                canvas.text_unmeasured(Text {
                    text: right_num,
                    font_family: Some(font_family.clone()),
                    font_size: Some(nfs),
                    font_color: Some(palette.muted_text),
                    x: Some(cell_x + cell_w - 3.0),
                    y: Some(num_y),
                    text_anchor: Some("end".to_string()),
                    ..Default::default()
                });
            }

            // Field name inside cell.
            if let Some(ref name) = seg.entry.name
                && !name.is_empty()
            {
                let text_color = palette.text_on(fill);
                let cx = cell_x + cell_w * 0.5;
                let cy = box_y + layout.box_h * 0.5;
                if seg.entry.rotate.abs() > 0.01 {
                    let rad = seg.entry.rotate.to_radians();
                    let cos_a = rad.cos().abs();
                    let sin_a = rad.sin().abs();
                    let avail = if sin_a > 0.5 {
                        (layout.box_h - 6.0) / sin_a
                    } else {
                        (cell_w - 6.0) / cos_a.max(0.2)
                    };
                    let (sz, label) = fit_label_in_width(&font_family, name, avail, base_fs, 8.0);
                    if !label.is_empty() {
                        canvas.text_unmeasured(Text {
                            text: label,
                            font_family: Some(font_family.clone()),
                            font_size: Some(sz),
                            font_color: Some(text_color),
                            x: Some(cx),
                            y: Some(cy),
                            text_anchor: Some("middle".to_string()),
                            dominant_baseline: Some("central".to_string()),
                            transform: Some(format!(
                                "rotate({} {} {})",
                                format_float(seg.entry.rotate),
                                format_float(cx),
                                format_float(cy)
                            )),
                            ..Default::default()
                        });
                    }
                } else {
                    let avail = (cell_w - 6.0).max(4.0);
                    let (sz, label) = fit_label_in_width(&font_family, name, avail, base_fs, 8.0);
                    if !label.is_empty() {
                        canvas.text_unmeasured(Text {
                            text: label,
                            font_family: Some(font_family.clone()),
                            font_size: Some(sz),
                            font_color: Some(text_color),
                            x: Some(cx),
                            y: Some(cy),
                            text_anchor: Some("middle".to_string()),
                            dominant_baseline: Some("central".to_string()),
                            ..Default::default()
                        });
                    }
                }
            }

            // Attributes below cell.
            if !seg.entry.attr.is_empty() {
                let avail = (cell_w - 4.0).max(8.0);
                for (ai, raw_attr) in seg.entry.attr.iter().enumerate() {
                    if raw_attr.is_empty() {
                        continue;
                    }
                    let (sz, shown) =
                        fit_label_in_width(&font_family, raw_attr, avail, attr_fs, 7.5);
                    if !shown.is_empty() {
                        canvas.text_unmeasured(Text {
                            text: shown,
                            font_family: Some(font_family.clone()),
                            font_size: Some(sz),
                            font_color: Some(palette.muted_text),
                            x: Some(cell_x + cell_w * 0.5),
                            y: Some(box_y + layout.box_h + 10.0 + ai as f32 * attr_line_h),
                            text_anchor: Some("middle".to_string()),
                            dominant_baseline: Some("central".to_string()),
                            ..Default::default()
                        });
                    }
                }
            }

            if wrap_seg {
                canvas.push_group_close();
            }
        }
    }

    let svg = canvas.svg()?;
    Ok((svg, out_w, out_h))
}

fn bitfield_tooltip(seg: &LaneSegment<'_>) -> String {
    let bits_part = if seg.field_hi == seg.field_lo {
        format!("[{}]", seg.field_lo)
    } else {
        format!("[{}:{}]", seg.field_hi, seg.field_lo)
    };
    let mut tip = match seg.entry.name.as_deref().filter(|s| !s.is_empty()) {
        Some(name) => format!("{name} {bits_part}"),
        None => format!("reserved {bits_part}"),
    };
    let attrs: Vec<&str> = seg
        .entry
        .attr
        .iter()
        .map(String::as_str)
        .filter(|s| !s.is_empty())
        .collect();
    if !attrs.is_empty() {
        tip.push_str(" (");
        tip.push_str(&attrs.join(", "));
        tip.push(')');
    }
    tip
}

#[allow(clippy::too_many_arguments)]
fn draw_side_labels(
    canvas: &mut Canvas,
    labels: &[String],
    rows: &[LaneLayout<'_>],
    x: f32,
    grid_y0: f32,
    is_left: bool,
    font_family: &str,
    font_size: f32,
    color: Color,
) {
    if labels.is_empty() || rows.is_empty() {
        return;
    }
    let anchor = if is_left { "end" } else { "start" };
    if labels.len() == 1 && rows.len() > 1 {
        let top = grid_y0 + rows[0].y + rows[0].bitnum_h;
        let last = &rows[rows.len() - 1];
        let bot = grid_y0 + last.y + last.bitnum_h + last.box_h;
        if !labels[0].is_empty() {
            canvas.text_unmeasured(Text {
                text: labels[0].clone(),
                font_family: Some(font_family.to_string()),
                font_size: Some(font_size),
                font_color: Some(color),
                x: Some(x),
                y: Some((top + bot) * 0.5),
                text_anchor: Some(anchor.to_string()),
                dominant_baseline: Some("central".to_string()),
                ..Default::default()
            });
        }
        return;
    }

    for (row_idx, layout) in rows.iter().enumerate() {
        if let Some(lbl) = labels.get(row_idx)
            && !lbl.is_empty()
        {
            let cy = grid_y0 + layout.y + layout.bitnum_h + layout.box_h * 0.5;
            canvas.text_unmeasured(Text {
                text: lbl.clone(),
                font_family: Some(font_family.to_string()),
                font_size: Some(font_size),
                font_color: Some(color),
                x: Some(x),
                y: Some(cy),
                text_anchor: Some(anchor.to_string()),
                dominant_baseline: Some("central".to_string()),
                ..Default::default()
            });
        }
    }
}
