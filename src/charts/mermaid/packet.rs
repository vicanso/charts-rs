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

//! Mermaid `packet-beta` / `packet` bit-field protocol diagram renderer.

use super::super::component::{Rect, Text};
use super::super::diagram::{close_diagram_group, finish_diagram_svg, open_diagram_group};
use super::super::error::{Error, Result};
use super::super::font::{measure_text_width_family, text_ellipsis};
use super::super::limits::charge_nodes_diagram;
use super::MermaidChart;
use super::preprocess::SourceLine;
use super::style::unquote_text;

const BITS_PER_ROW: u32 = 32;
const BIT_W: f32 = 24.0;
const ROW_H: f32 = 32.0;
const BITNUM_H: f32 = 16.0;
const LABEL_FONT: f32 = 12.0;
const SMALL_FONT: f32 = 10.0;
const TINY_FONT: f32 = 8.0;
const MAX_BITS: u32 = 65_536;

struct PacketField {
    start: u32,
    end: u32,
    label: String,
}

fn invalid_field(line_no: usize, raw: &str) -> Error {
    Error::Mermaid {
        line: Some(line_no),
        message: format!(
            "invalid packet field `{raw}` (expected `start-end: \"label\"`, `bit: \"label\"` or `+bits: \"label\"`)"
        ),
    }
}

fn parse_packet(lines: &[SourceLine]) -> Result<(Option<String>, Vec<PacketField>)> {
    let mut title: Option<String> = None;
    let mut fields: Vec<PacketField> = Vec::new();
    let mut next_bit: u32 = 0;

    for sl in lines {
        let trimmed = sl.text.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed
            .get(..5)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("title"))
        {
            let rest = &trimmed[5..];
            if rest.is_empty() || rest.starts_with(char::is_whitespace) {
                let t = unquote_text(rest.trim());
                if !t.is_empty() {
                    title = Some(t);
                }
                continue;
            }
        }

        let Some((left, right)) = trimmed.split_once(':') else {
            return Err(invalid_field(sl.line_no, trimmed));
        };
        let spec = left.trim();
        let label = unquote_text(right.trim());

        let (start, end) = if let Some(n_str) = spec.strip_prefix('+') {
            let Ok(bits) = n_str.trim().parse::<u32>() else {
                return Err(invalid_field(sl.line_no, trimmed));
            };
            if bits == 0 {
                return Err(Error::Mermaid {
                    line: Some(sl.line_no),
                    message: "packet field size must be at least 1 bit".to_string(),
                });
            }
            let start = next_bit;
            let Some(end) = start.checked_add(bits - 1) else {
                return Err(Error::Mermaid {
                    line: Some(sl.line_no),
                    message: "packet diagram exceeds 65536 bits".to_string(),
                });
            };
            (start, end)
        } else if let Some((a_str, b_str)) = spec.split_once('-') {
            let (Ok(start), Ok(end)) = (a_str.trim().parse::<u32>(), b_str.trim().parse::<u32>())
            else {
                return Err(invalid_field(sl.line_no, trimmed));
            };
            if end < start {
                return Err(Error::Mermaid {
                    line: Some(sl.line_no),
                    message: format!("packet field end bit `{end}` is before start bit `{start}`"),
                });
            }
            (start, end)
        } else {
            let Ok(bit) = spec.parse::<u32>() else {
                return Err(invalid_field(sl.line_no, trimmed));
            };
            (bit, bit)
        };

        if start != next_bit {
            return Err(Error::Mermaid {
                line: Some(sl.line_no),
                message: format!("packet field `{spec}` must start at bit {next_bit}"),
            });
        }
        if end >= MAX_BITS {
            return Err(Error::Mermaid {
                line: Some(sl.line_no),
                message: "packet diagram exceeds 65536 bits".to_string(),
            });
        }
        charge_nodes_diagram("mermaid", Some(sl.line_no), 1, "Mermaid packet field")?;
        next_bit = end + 1;
        fields.push(PacketField { start, end, label });
    }

    if fields.is_empty() {
        return Err(Error::Mermaid {
            line: lines.first().map(|l| l.line_no),
            message: "packet diagram has no fields".to_string(),
        });
    }

    Ok((title, fields))
}

pub(crate) fn render(
    chart: &MermaidChart,
    theme_name: &str,
    fm_title: Option<&str>,
    lines: &[SourceLine],
) -> Result<(String, f32, f32)> {
    let (body_title, fields) = parse_packet(lines)?;
    let (theme, palette) = chart.resolve_theme_and_palette(theme_name);
    let font_family = chart.resolved_font_family(&theme);

    let title_text = if !chart.base.title.text.is_empty() {
        Some(chart.base.title.text.clone())
    } else {
        body_title.or_else(|| fm_title.map(str::to_string))
    };
    let header_h = super::compute_header_height(chart, title_text.as_deref(), &theme);

    let last_end = fields.last().map(|f| f.end).unwrap_or(0);
    let (bit_w, bitnum_font) = if last_end >= 1000 {
        let max_num = last_end.to_string();
        let num_font = 9.0_f32;
        let num_w = measure_text_width_family(&font_family, num_font, &max_num)
            .map(|b| b.width())
            .unwrap_or_else(|_| max_num.len() as f32 * num_font * 0.6);
        (BIT_W.max(num_w + 8.0), num_font)
    } else {
        (BIT_W, SMALL_FONT)
    };
    let rows = (last_end / BITS_PER_ROW) + 1;
    let diag_w = BITS_PER_ROW as f32 * bit_w;
    let (content_w, center_shift) =
        super::compute_canvas_width(chart, title_text.as_deref(), &theme, diag_w);
    let content_h = chart.base.margin.top
        + header_h
        + rows as f32 * (BITNUM_H + ROW_H)
        + chart.base.margin.bottom;

    let (mut canvas, out_w, out_h) = super::create_scaled_canvas(chart, content_w, content_h);
    if !palette.bg.is_transparent() || super::super::adaptive::in_dual_pass_mode() {
        canvas.rect(Rect {
            fill: Some(palette.bg.into()),
            left: 0.0,
            top: 0.0,
            width: content_w,
            height: content_h,
            ..Default::default()
        });
    }
    super::draw_header(&mut canvas, chart, title_text.as_deref(), &theme, content_w);

    let mut cc = canvas.child(super::super::util::Box {
        left: chart.base.margin.left + center_shift,
        top: chart.base.margin.top + header_h,
        right: chart.base.margin.right,
        bottom: chart.base.margin.bottom,
    });

    for field in &fields {
        let start_row = field.start / BITS_PER_ROW;
        let end_row = field.end / BITS_PER_ROW;
        for r in start_row..=end_row {
            let row_base = r * BITS_PER_ROW;
            let seg_start = field.start.max(row_base);
            let seg_end = field.end.min(row_base + BITS_PER_ROW - 1);
            let x = (seg_start % BITS_PER_ROW) as f32 * bit_w;
            let w = (seg_end - seg_start + 1) as f32 * bit_w;
            let y = r as f32 * (BITNUM_H + ROW_H) + BITNUM_H;
            let tip = if field.label.is_empty() {
                if field.start == field.end {
                    format!("{}", field.start)
                } else {
                    format!("{}-{}", field.start, field.end)
                }
            } else if field.start == field.end {
                format!("{}: {}", field.start, field.label)
            } else {
                format!("{}-{}: {}", field.start, field.end, field.label)
            };
            let grp = open_diagram_group(&mut cc, &chart.base, Some(r as usize), Some(&tip));

            cc.rect(Rect {
                left: x + 1.0,
                top: y,
                width: (w - 2.0).max(1.0),
                height: ROW_H,
                fill: Some(palette.node_fill.into()),
                color: Some(palette.node_stroke),
                stroke_width: Some(1.0),
                ..Default::default()
            });

            let label_avail = w - 6.0;
            if !field.label.is_empty() && label_avail > 0.0 {
                let fits = |sz: f32, avail: f32| {
                    measure_text_width_family(&font_family, sz, &field.label)
                        .map(|b| b.width() <= avail)
                        .unwrap_or(false)
                };
                let (size, shown) = if fits(LABEL_FONT, label_avail) {
                    (LABEL_FONT, field.label.clone())
                } else if fits(SMALL_FONT, label_avail) {
                    (SMALL_FONT, field.label.clone())
                } else if fits(TINY_FONT, label_avail) {
                    (TINY_FONT, field.label.clone())
                } else if seg_start == seg_end {
                    let tight_avail = (w - 3.0).max(1.0);
                    if let Some(sz) = [8.5_f32, TINY_FONT, 7.5, 7.0]
                        .into_iter()
                        .find(|&sz| fits(sz, tight_avail))
                    {
                        (sz, field.label.clone())
                    } else {
                        (
                            TINY_FONT,
                            text_ellipsis(&font_family, TINY_FONT, &field.label, tight_avail),
                        )
                    }
                } else {
                    (
                        TINY_FONT,
                        text_ellipsis(&font_family, TINY_FONT, &field.label, label_avail),
                    )
                };
                if !shown.is_empty() {
                    cc.text(Text {
                        text: shown,
                        font_family: Some(font_family.clone()),
                        font_size: Some(size),
                        font_color: Some(palette.node_text_color),
                        x: Some(x + w * 0.5),
                        y: Some(y + ROW_H * 0.5),
                        text_anchor: Some("middle".to_string()),
                        dominant_baseline: Some("central".to_string()),
                        ..Default::default()
                    });
                }
            }

            if seg_start == seg_end {
                cc.text(Text {
                    text: seg_start.to_string(),
                    font_family: Some(font_family.clone()),
                    font_size: Some(bitnum_font),
                    font_color: Some(palette.muted_text),
                    x: Some(x + w * 0.5),
                    y: Some(y - 4.0),
                    text_anchor: Some("middle".to_string()),
                    ..Default::default()
                });
            } else {
                cc.text(Text {
                    text: seg_start.to_string(),
                    font_family: Some(font_family.clone()),
                    font_size: Some(bitnum_font),
                    font_color: Some(palette.muted_text),
                    x: Some(x + 2.0),
                    y: Some(y - 4.0),
                    text_anchor: Some("start".to_string()),
                    ..Default::default()
                });
                cc.text(Text {
                    text: seg_end.to_string(),
                    font_family: Some(font_family.clone()),
                    font_size: Some(bitnum_font),
                    font_color: Some(palette.muted_text),
                    x: Some(x + w - 2.0),
                    y: Some(y - 4.0),
                    text_anchor: Some("end".to_string()),
                    ..Default::default()
                });
            }
            close_diagram_group(&mut cc, grp);
        }
    }

    let svg = finish_diagram_svg(&chart.base, &canvas)?;
    Ok((svg, out_w, out_h))
}
