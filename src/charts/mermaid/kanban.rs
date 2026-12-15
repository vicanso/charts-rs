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

//! Mermaid `kanban` board renderer.

use super::super::color::Color;
use super::super::component::{RawPath, Rect, Text};
use super::super::diagram::{close_diagram_group, finish_diagram_svg, open_diagram_group};
use super::super::error::{Error, Result};
use super::super::font::text_ellipsis;
use super::super::limits::{charge_nodes_diagram, check_nesting_diagram};
use super::super::timeline_chart::wrap_text;
use super::super::util::format_float;
use super::MermaidChart;
use super::preprocess::SourceLine;
use super::style::{ensure_readable_text, unquote_text};

const COL_W: f32 = 220.0;
const COL_GAP: f32 = 16.0;
const COL_PAD: f32 = 10.0;
const COL_HEADER_H: f32 = 36.0;
const CARD_GAP: f32 = 8.0;
const CARD_PAD_X: f32 = 12.0;
const CARD_PAD_Y: f32 = 8.0;
const FONT: f32 = 13.0;
const META_FONT: f32 = 11.0;
const LINE_H: f32 = FONT * 1.35;
const MAX_LINES: usize = 6;
const PRIORITY_W: f32 = 4.0;
const EMPTY_COL_BODY: f32 = 48.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Priority {
    VeryHigh,
    High,
    Low,
    VeryLow,
}

impl Priority {
    fn color(self) -> Color {
        match self {
            Priority::VeryHigh => Color::from("#EF4444"),
            Priority::High => Color::from("#F97316"),
            Priority::Low => Color::from("#3B82F6"),
            Priority::VeryLow => Color::from("#93C5FD"),
        }
    }
}

struct KanbanCard {
    label: String,
    ticket: Option<String>,
    assigned: Option<String>,
    priority: Option<Priority>,
}

struct KanbanColumn {
    title: String,
    cards: Vec<KanbanCard>,
}

fn replace_br(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'<'
            && i + 3 < bytes.len()
            && bytes[i + 1..i + 3].eq_ignore_ascii_case(b"br")
        {
            let mut j = i + 3;
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'/' {
                j += 1;
            }
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'>' {
                out.push('\n');
                i = j + 1;
                continue;
            }
        }
        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn parse_item(text: &str, line_no: usize) -> Result<(String, Option<String>)> {
    let (remaining, meta) = if let Some(start) = text.find("@{") {
        let after = &text[start + 2..];
        let Some(end_rel) = after.rfind('}') else {
            return Err(Error::Mermaid {
                line: Some(line_no),
                message: "unclosed `@{` metadata in kanban item".to_string(),
            });
        };
        (text[..start].trim(), Some(after[..end_rel].to_string()))
    } else {
        (text.trim(), None)
    };

    let raw_label = if remaining.ends_with(']')
        && let Some(open) = remaining.find('[')
    {
        unquote_text(&remaining[open + 1..remaining.len() - 1])
    } else {
        unquote_text(remaining)
    };

    let label = replace_br(&raw_label);
    if label.trim().is_empty() {
        return Err(Error::Mermaid {
            line: Some(line_no),
            message: "kanban item needs a label".to_string(),
        });
    }
    Ok((label, meta))
}

fn split_meta_parts(meta: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut quote: Option<char> = None;
    for (idx, ch) in meta.char_indices() {
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            }
        } else if ch == '\'' || ch == '"' {
            quote = Some(ch);
        } else if ch == ',' {
            parts.push(&meta[start..idx]);
            start = idx + 1;
        }
    }
    parts.push(&meta[start..]);
    parts
}

fn parse_meta(
    meta: &str,
    line_no: usize,
) -> Result<(Option<String>, Option<String>, Option<Priority>)> {
    let mut assigned = None;
    let mut ticket = None;
    let mut priority = None;

    for part in split_meta_parts(meta) {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let Some((k, v)) = part.split_once(':') else {
            continue;
        };
        let key = k.trim().to_ascii_lowercase();
        let val = unquote_text(v.trim());
        match key.as_str() {
            "assigned" => {
                if !val.is_empty() {
                    assigned = Some(val);
                }
            }
            "ticket" => {
                if !val.is_empty() {
                    ticket = Some(val);
                }
            }
            "priority" => {
                let norm: String = val
                    .split_whitespace()
                    .map(str::to_ascii_lowercase)
                    .collect::<Vec<_>>()
                    .join(" ");
                priority = Some(match norm.as_str() {
                    "very high" => Priority::VeryHigh,
                    "high" => Priority::High,
                    "low" => Priority::Low,
                    "very low" => Priority::VeryLow,
                    _ => {
                        return Err(Error::Mermaid {
                            line: Some(line_no),
                            message: format!(
                                "unknown kanban priority `{val}` (expected Very High, High, Low or Very Low)"
                            ),
                        });
                    }
                });
            }
            _ => {}
        }
    }

    Ok((assigned, ticket, priority))
}

fn parse_kanban(lines: &[SourceLine]) -> Result<Vec<KanbanColumn>> {
    let mut column_indent: Option<usize> = None;
    let mut columns: Vec<KanbanColumn> = Vec::new();

    for sl in lines {
        let trimmed = sl.text.trim();
        if trimmed.is_empty() {
            continue;
        }
        let col_ind = *column_indent.get_or_insert(sl.indent);
        let (label, meta) = parse_item(trimmed, sl.line_no)?;
        if sl.indent <= col_ind {
            charge_nodes_diagram("mermaid", Some(sl.line_no), 1, "Mermaid kanban item")?;
            columns.push(KanbanColumn {
                title: label,
                cards: Vec::new(),
            });
        } else {
            let (assigned, ticket, priority) = if let Some(ref m) = meta {
                parse_meta(m, sl.line_no)?
            } else {
                (None, None, None)
            };
            if let Some(col) = columns.last_mut() {
                check_nesting_diagram("mermaid", Some(sl.line_no), 1, "Mermaid kanban card")?;
                charge_nodes_diagram("mermaid", Some(sl.line_no), 1, "Mermaid kanban item")?;
                col.cards.push(KanbanCard {
                    label,
                    ticket,
                    assigned,
                    priority,
                });
            }
        }
    }

    if columns.is_empty() {
        return Err(Error::Mermaid {
            line: lines.first().map(|l| l.line_no),
            message: "kanban diagram has no columns".to_string(),
        });
    }

    Ok(columns)
}

pub(crate) fn render(
    chart: &MermaidChart,
    theme_name: &str,
    fm_title: Option<&str>,
    lines: &[SourceLine],
) -> Result<(String, f32, f32)> {
    let columns = parse_kanban(lines)?;
    let (theme, palette) = chart.resolve_theme_and_palette(theme_name);
    let font_family = chart.resolved_font_family(&theme);

    let title_text = if !chart.base.title.text.is_empty() {
        Some(chart.base.title.text.clone())
    } else {
        fm_title.map(str::to_string)
    };
    let header_h = super::compute_header_height(chart, title_text.as_deref(), &theme);

    let text_w = COL_W - 2.0 * COL_PAD - 2.0 * CARD_PAD_X - PRIORITY_W;

    struct CardLayout<'a> {
        card: &'a KanbanCard,
        lines: Vec<String>,
        height: f32,
    }

    let mut col_layouts: Vec<Vec<CardLayout<'_>>> = Vec::with_capacity(columns.len());
    let mut max_col_h: f32 = 0.0;
    for col in &columns {
        let mut cards = Vec::with_capacity(col.cards.len());
        let mut body_h = 0.0;
        for card in &col.cards {
            let wrapped = wrap_text(&font_family, FONT, &card.label, text_w, MAX_LINES);
            let has_meta = card.ticket.is_some() || card.assigned.is_some();
            let card_h = 2.0 * CARD_PAD_Y
                + wrapped.len() as f32 * LINE_H
                + if has_meta { META_FONT + 8.0 } else { 0.0 };
            body_h += card_h;
            cards.push(CardLayout {
                card,
                lines: wrapped,
                height: card_h,
            });
        }
        if col.cards.is_empty() {
            body_h = EMPTY_COL_BODY;
        } else {
            body_h += CARD_GAP * col.cards.len().saturating_sub(1) as f32;
        }
        let col_h = COL_HEADER_H + COL_PAD + body_h + COL_PAD;
        max_col_h = max_col_h.max(col_h);
        col_layouts.push(cards);
    }

    let n = columns.len() as f32;
    let diag_w = n * COL_W + (n - 1.0) * COL_GAP;
    let (content_w, center_shift) =
        super::compute_canvas_width(chart, title_text.as_deref(), &theme, diag_w);
    let content_h = chart.base.margin.top + header_h + max_col_h + chart.base.margin.bottom;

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

    let meta_max_w = (text_w * 0.5 - 4.0).max(1.0);
    for (i, (col, cards)) in columns.iter().zip(col_layouts.iter()).enumerate() {
        let x = i as f32 * (COL_W + COL_GAP);
        let col_bg = palette.subgraph_fill(0);
        let col_group = open_diagram_group(&mut cc, &chart.base, Some(i), Some(&col.title));
        cc.rect(Rect {
            left: x,
            top: 0.0,
            width: COL_W,
            height: max_col_h,
            rx: Some(6.0),
            ry: Some(6.0),
            fill: Some(col_bg.into()),
            color: Some(palette.subgraph_stroke),
            stroke_width: Some(1.0),
            ..Default::default()
        });

        let col_header_fg = if palette.subgraph_fill_override.is_some() {
            ensure_readable_text(col_bg, palette.text_color)
        } else {
            palette.text_color
        };
        let col_title = text_ellipsis(&font_family, FONT, &col.title, COL_W - 16.0);
        cc.text(Text {
            text: col_title,
            font_family: Some(font_family.clone()),
            font_size: Some(FONT),
            font_color: Some(col_header_fg),
            font_weight: Some("bold".to_string()),
            x: Some(x + COL_W * 0.5),
            y: Some(COL_HEADER_H * 0.5),
            text_anchor: Some("middle".to_string()),
            dominant_baseline: Some("central".to_string()),
            ..Default::default()
        });
        close_diagram_group(&mut cc, col_group);

        let mut y = COL_HEADER_H + COL_PAD;
        let card_x = x + COL_PAD;
        let card_w = COL_W - 2.0 * COL_PAD;
        let text_x = card_x + PRIORITY_W + CARD_PAD_X;
        let assigned_x = x + COL_W - COL_PAD - CARD_PAD_X;

        for (card_idx, cl) in cards.iter().enumerate() {
            let mut card_tip = cl.card.label.clone();
            if let Some(ref ticket) = cl.card.ticket {
                card_tip.push_str(" [");
                card_tip.push_str(ticket);
                card_tip.push(']');
            }
            if let Some(ref assigned) = cl.card.assigned {
                card_tip.push_str(" (@");
                card_tip.push_str(assigned);
                card_tip.push(')');
            }
            let card_group = open_diagram_group(
                &mut cc,
                &chart.base,
                Some(i + 1 + card_idx),
                Some(&card_tip),
            );
            cc.rect(Rect {
                left: card_x,
                top: y,
                width: card_w,
                height: cl.height,
                rx: Some(4.0),
                ry: Some(4.0),
                fill: Some(palette.opaque_bg.into()),
                color: Some(palette.edge_label_stroke),
                stroke_width: Some(1.0),
                ..Default::default()
            });

            if let Some(p) = cl.card.priority {
                let r = 4.0_f32.min(PRIORITY_W).min(cl.height * 0.5);
                let x0 = card_x;
                let x1 = card_x + PRIORITY_W;
                let y0 = y;
                let y1 = y + cl.height;
                let mut d = format!(
                    "M{} {} L{} {} ",
                    format_float(x1),
                    format_float(y0),
                    format_float(x1),
                    format_float(y1),
                );
                if PRIORITY_W > r {
                    d.push_str(&format!("L{} {} ", format_float(x0 + r), format_float(y1)));
                }
                d.push_str(&format!(
                    "A{} {} 0 0 1 {} {} L{} {} A{} {} 0 0 1 {} {} Z",
                    format_float(r),
                    format_float(r),
                    format_float(x0),
                    format_float(y1 - r),
                    format_float(x0),
                    format_float(y0 + r),
                    format_float(r),
                    format_float(r),
                    format_float(x0 + r),
                    format_float(y0),
                ));
                cc.raw_path(RawPath {
                    d,
                    fill: Some(p.color()),
                    ..Default::default()
                });
            }

            for (k, line_text) in cl.lines.iter().enumerate() {
                if line_text.is_empty() {
                    continue;
                }
                cc.text(Text {
                    text: line_text.clone(),
                    font_family: Some(font_family.clone()),
                    font_size: Some(FONT),
                    font_color: Some(palette.text_color),
                    x: Some(text_x),
                    y: Some(y + CARD_PAD_Y + (k as f32 + 0.5) * LINE_H),
                    dominant_baseline: Some("central".to_string()),
                    ..Default::default()
                });
            }

            let meta_y = y + cl.height - CARD_PAD_Y - META_FONT * 0.5;
            if let Some(ref ticket) = cl.card.ticket {
                let shown = text_ellipsis(&font_family, META_FONT, ticket, meta_max_w);
                cc.text(Text {
                    text: shown,
                    font_family: Some(font_family.clone()),
                    font_size: Some(META_FONT),
                    font_color: Some(palette.muted_text),
                    x: Some(text_x),
                    y: Some(meta_y),
                    text_anchor: Some("start".to_string()),
                    dominant_baseline: Some("central".to_string()),
                    ..Default::default()
                });
            }
            if let Some(ref assigned) = cl.card.assigned {
                let shown = text_ellipsis(&font_family, META_FONT, assigned, meta_max_w);
                cc.text(Text {
                    text: shown,
                    font_family: Some(font_family.clone()),
                    font_size: Some(META_FONT),
                    font_color: Some(palette.muted_text),
                    x: Some(assigned_x),
                    y: Some(meta_y),
                    text_anchor: Some("end".to_string()),
                    dominant_baseline: Some("central".to_string()),
                    ..Default::default()
                });
            }

            close_diagram_group(&mut cc, card_group);
            y += cl.height + CARD_GAP;
        }
    }

    let svg = finish_diagram_svg(&chart.base, &canvas)?;
    Ok((svg, out_w, out_h))
}
