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

//! Mermaid `sequenceDiagram` parser delegating layout & rendering to [`diagram::sequence`].

use std::collections::HashMap;

use super::super::canvas::Canvas;
use super::super::color::Color;
use super::super::diagram::sequence as diag_seq;
pub(crate) use super::super::diagram::sequence::{
    ArrowHead, ArrowSpec, BlockKind, NotePos, ParsedSequence, ParticipantKind, SeqBox, SeqEvent,
    SeqParticipant, SequenceOptions,
};
use super::super::error::{Error, Result};
use super::super::limits::{charge_edges_diagram, charge_nodes_diagram, check_nesting_diagram};
use super::MermaidChart;
use super::preprocess::{MermaidInitConfig, SourceLine};
use super::style::parse_css_color;

impl ParsedSequence {
    fn new() -> Self {
        Self {
            title: None,
            autonumber: false,
            participants: Vec::new(),
            participant_map: HashMap::new(),
            boxes: Vec::new(),
            events: Vec::new(),
        }
    }

    fn ensure_participant(
        &mut self,
        id: &str,
        label: Option<&str>,
        kind: Option<ParticipantKind>,
        box_idx: Option<usize>,
        line_no: usize,
    ) -> Result<usize> {
        if let Some(&idx) = self.participant_map.get(id) {
            let p = &mut self.participants[idx];
            if let Some(l) = label {
                p.label = l.to_string();
            }
            if let Some(k) = kind {
                p.kind = k;
            }
            if p.box_idx.is_none() && box_idx.is_some() {
                p.box_idx = box_idx;
            }
            return Ok(idx);
        }
        charge_nodes_diagram("mermaid", Some(line_no), 1, "Mermaid participant")?;
        let idx = self.participants.len();
        self.participant_map.insert(id.to_string(), idx);
        self.participants.push(SeqParticipant {
            label: label.unwrap_or(id).to_string(),
            kind: kind.unwrap_or(ParticipantKind::Participant),
            box_idx,
            created: false,
        });
        if let Some(b_idx) = box_idx
            && !self.boxes[b_idx].members.contains(&idx)
        {
            self.boxes[b_idx].members.push(idx);
        }
        Ok(idx)
    }
}

fn parse_participant_decl(rest: &str, line_no: usize) -> Result<(String, Option<String>)> {
    let r = rest.trim();
    if r.is_empty() {
        return Err(Error::Mermaid {
            line: Some(line_no),
            message: "expected participant identifier".to_string(),
        });
    }
    if let Some((id, label)) = r.split_once(" as ") {
        let id = id.trim();
        let label = label.trim().trim_matches('"');
        if id.is_empty() {
            return Err(Error::Mermaid {
                line: Some(line_no),
                message: "empty participant identifier before `as`".to_string(),
            });
        }
        Ok((id.to_string(), Some(label.to_string())))
    } else {
        Ok((r.to_string(), None))
    }
}

fn parse_box_header(rest: &str) -> (Option<Color>, String) {
    let trimmed = rest.trim();
    if trimmed.is_empty() {
        return (None, String::new());
    }
    // Check `rgb(...)` or `rgba(...)` prefix first.
    let lower = trimmed.to_ascii_lowercase();
    if (lower.starts_with("rgb(") || lower.starts_with("rgba("))
        && let Some(end_p) = trimmed.find(')')
    {
        let color_str = &trimmed[..=end_p];
        if let Some(c) = parse_css_color(color_str) {
            return (Some(c), trimmed[end_p + 1..].trim().to_string());
        }
    }
    let mut parts = trimmed.splitn(2, char::is_whitespace);
    let first = parts.next().unwrap_or_default();
    let tail = parts.next().unwrap_or_default().trim();
    if let Some(c) = parse_css_color(first) {
        (Some(c), tail.to_string())
    } else {
        (None, trimmed.to_string())
    }
}

fn find_message_arrow(line: &str) -> Option<(usize, usize, ArrowSpec)> {
    const ARROWS: &[(&str, ArrowSpec)] = &[
        (
            "<<-->>",
            ArrowSpec {
                dashed: true,
                bidirectional: true,
                head: ArrowHead::Filled,
            },
        ),
        (
            "<<->>",
            ArrowSpec {
                dashed: false,
                bidirectional: true,
                head: ArrowHead::Filled,
            },
        ),
        (
            "-->>",
            ArrowSpec {
                dashed: true,
                bidirectional: false,
                head: ArrowHead::Filled,
            },
        ),
        (
            "->>",
            ArrowSpec {
                dashed: false,
                bidirectional: false,
                head: ArrowHead::Filled,
            },
        ),
        (
            "-->",
            ArrowSpec {
                dashed: true,
                bidirectional: false,
                head: ArrowHead::Open,
            },
        ),
        (
            "->",
            ArrowSpec {
                dashed: false,
                bidirectional: false,
                head: ArrowHead::Open,
            },
        ),
        (
            "--x",
            ArrowSpec {
                dashed: true,
                bidirectional: false,
                head: ArrowHead::Cross,
            },
        ),
        (
            "-x",
            ArrowSpec {
                dashed: false,
                bidirectional: false,
                head: ArrowHead::Cross,
            },
        ),
        (
            "--)",
            ArrowSpec {
                dashed: true,
                bidirectional: false,
                head: ArrowHead::Async,
            },
        ),
        (
            "-)",
            ArrowSpec {
                dashed: false,
                bidirectional: false,
                head: ArrowHead::Async,
            },
        ),
    ];

    // Match before any `:` (text separator) so arrows inside message text aren't matched.
    let head_part = match line.find(':') {
        Some(pos) => &line[..pos],
        None => line,
    };
    let mut best: Option<(usize, usize, ArrowSpec)> = None;
    for &(pat, spec) in ARROWS {
        if let Some(pos) = head_part.find(pat) {
            let candidate = (pos, pat.len(), spec);
            let replace = match best {
                None => true,
                Some((bpos, blen, _)) => pos < bpos || (pos == bpos && pat.len() > blen),
            };
            if replace {
                best = Some(candidate);
            }
        }
    }
    best
}

#[derive(Clone, Copy)]
enum OpenFrame {
    Box(usize),
    Block(BlockKind, usize),
}

fn parse_sequence(lines: &[SourceLine]) -> Result<ParsedSequence> {
    let mut seq = ParsedSequence::new();
    let mut frames: Vec<OpenFrame> = Vec::new();
    let mut current_box: Option<usize> = None;
    let mut in_acc_descr_block = false;

    for sl in lines {
        let text = sl.text.trim();
        if text.is_empty() {
            continue;
        }
        if in_acc_descr_block {
            if text.contains('}') {
                in_acc_descr_block = false;
            }
            continue;
        }
        let lower = text.to_ascii_lowercase();
        if lower.starts_with("acctitle")
            || lower.starts_with("link ")
            || lower.starts_with("links ")
            || lower.starts_with("properties ")
        {
            continue;
        }
        if lower.starts_with("accdescr") {
            if text.contains('{') && !text.contains('}') {
                in_acc_descr_block = true;
            }
            continue;
        }

        if text.eq_ignore_ascii_case("autonumber") {
            seq.autonumber = true;
            continue;
        }
        if let Some(rest) = text.strip_prefix("title")
            && (rest.is_empty() || rest.starts_with(char::is_whitespace) || rest.starts_with(':'))
        {
            let t = rest.trim().trim_start_matches(':').trim();
            if !t.is_empty() {
                seq.title = Some(t.to_string());
            }
            continue;
        }

        if text == "end" {
            match frames.pop() {
                Some(OpenFrame::Box(_)) => {
                    current_box = None;
                }
                Some(OpenFrame::Block(_, _)) => {
                    seq.events.push(SeqEvent::BlockEnd);
                }
                None => {
                    return Err(Error::Mermaid {
                        line: Some(sl.line_no),
                        message: "unexpected `end` in sequenceDiagram".to_string(),
                    });
                }
            }
            continue;
        }

        if let Some(rest) = text.strip_prefix("box")
            && (rest.is_empty() || rest.starts_with(char::is_whitespace))
        {
            check_nesting_diagram(
                "mermaid",
                Some(sl.line_no),
                frames.len() + 1,
                "Mermaid frame",
            )?;
            charge_nodes_diagram("mermaid", Some(sl.line_no), 1, "Mermaid participant")?;
            let (color, title) = parse_box_header(rest);
            let box_idx = seq.boxes.len();
            seq.boxes.push(SeqBox {
                title,
                color,
                members: Vec::new(),
            });
            current_box = Some(box_idx);
            frames.push(OpenFrame::Box(sl.line_no));
            continue;
        }

        // `create participant A as Alice` / `create actor U`
        let (is_create, decl_text) = if let Some(rest) = text.strip_prefix("create")
            && rest.starts_with(char::is_whitespace)
        {
            (true, rest.trim())
        } else {
            (false, text)
        };

        if let Some(rest) = decl_text.strip_prefix("participant")
            && rest.starts_with(char::is_whitespace)
        {
            let (id, label) = parse_participant_decl(rest, sl.line_no)?;
            let idx = seq.ensure_participant(
                &id,
                label.as_deref(),
                Some(ParticipantKind::Participant),
                current_box,
                sl.line_no,
            )?;
            if is_create {
                seq.participants[idx].created = true;
                seq.events.push(SeqEvent::Create(idx));
            }
            continue;
        }
        if let Some(rest) = decl_text.strip_prefix("actor")
            && rest.starts_with(char::is_whitespace)
        {
            let (id, label) = parse_participant_decl(rest, sl.line_no)?;
            let idx = seq.ensure_participant(
                &id,
                label.as_deref(),
                Some(ParticipantKind::Actor),
                current_box,
                sl.line_no,
            )?;
            if is_create {
                seq.participants[idx].created = true;
                seq.events.push(SeqEvent::Create(idx));
            }
            continue;
        }

        if let Some(rest) = text.strip_prefix("destroy")
            && rest.starts_with(char::is_whitespace)
        {
            let id = rest.trim();
            let idx = seq.ensure_participant(id, None, None, None, sl.line_no)?;
            seq.events.push(SeqEvent::Destroy(idx));
            continue;
        }

        if let Some(rest) = text.strip_prefix("activate")
            && rest.starts_with(char::is_whitespace)
        {
            let id = rest.trim();
            let idx = seq.ensure_participant(id, None, None, None, sl.line_no)?;
            seq.events.push(SeqEvent::Activate(idx));
            continue;
        }
        if let Some(rest) = text.strip_prefix("deactivate")
            && rest.starts_with(char::is_whitespace)
        {
            let id = rest.trim();
            let idx = seq.ensure_participant(id, None, None, None, sl.line_no)?;
            seq.events.push(SeqEvent::Deactivate(idx));
            continue;
        }

        // Notes: `Note left of A: ...`, `Note right of A: ...`, `Note over A[,B]: ...`
        if text
            .get(..5)
            .is_some_and(|p| p.eq_ignore_ascii_case("note "))
        {
            let after_note = text[4..].trim();
            let Some((placement, note_body)) = after_note.split_once(':') else {
                return Err(Error::Mermaid {
                    line: Some(sl.line_no),
                    message: "expected `:` in Note statement".to_string(),
                });
            };
            let p_trim = placement.trim();
            let (pos, target_str) = if p_trim
                .get(..8)
                .is_some_and(|p| p.eq_ignore_ascii_case("left of "))
            {
                (NotePos::LeftOf, p_trim[8..].trim())
            } else if p_trim
                .get(..9)
                .is_some_and(|p| p.eq_ignore_ascii_case("right of "))
            {
                (NotePos::RightOf, p_trim[9..].trim())
            } else if p_trim
                .get(..5)
                .is_some_and(|p| p.eq_ignore_ascii_case("over "))
            {
                (NotePos::Over, p_trim[5..].trim())
            } else {
                return Err(super::super::diag::Diag::mermaid(
                    super::super::error_codes::ErrorCode::UnsupportedSyntax,
                    Some(sl.line_no),
                    format!("unsupported Note placement `{p_trim}`"),
                )
                .with_feature(super::super::error_codes::FeatureTag::MermaidUnsupportedSyntax)
                .into_tagged_error());
            };
            let (from_id, to_id) = match target_str.split_once(',') {
                Some((a, b)) => (a.trim(), b.trim()),
                None => (target_str, target_str),
            };
            let from = seq.ensure_participant(from_id, None, None, None, sl.line_no)?;
            let to = seq.ensure_participant(to_id, None, None, None, sl.line_no)?;
            seq.events.push(SeqEvent::Note {
                pos,
                from,
                to,
                text: note_body.trim().to_string(),
            });
            continue;
        }

        // Control blocks & dividers.
        let mut matched_block = false;
        for (kw, kind) in [
            ("alt", BlockKind::Alt),
            ("opt", BlockKind::Opt),
            ("loop", BlockKind::Loop),
            ("par", BlockKind::Par),
            ("critical", BlockKind::Critical),
            ("break", BlockKind::Break),
            ("rect", BlockKind::Rect),
        ] {
            if let Some(rest) = text.strip_prefix(kw)
                && (rest.is_empty() || rest.starts_with(char::is_whitespace))
            {
                let rest = rest.trim();
                let rect_color = if kind == BlockKind::Rect {
                    parse_css_color(rest)
                } else {
                    None
                };
                let label = if kind == BlockKind::Rect {
                    String::new()
                } else {
                    rest.to_string()
                };
                check_nesting_diagram(
                    "mermaid",
                    Some(sl.line_no),
                    frames.len() + 1,
                    "Mermaid frame",
                )?;
                frames.push(OpenFrame::Block(kind, sl.line_no));
                seq.events.push(SeqEvent::BlockStart {
                    kind,
                    label,
                    rect_color,
                });
                matched_block = true;
                break;
            }
        }
        if matched_block {
            continue;
        }

        for div_kw in ["else", "and", "option"] {
            if let Some(rest) = text.strip_prefix(div_kw)
                && (rest.is_empty() || rest.starts_with(char::is_whitespace))
            {
                let in_block = frames
                    .iter()
                    .rev()
                    .any(|f| matches!(f, OpenFrame::Block(_, _)));
                if !in_block {
                    return Err(Error::Mermaid {
                        line: Some(sl.line_no),
                        message: format!("unexpected `{div_kw}` outside control block"),
                    });
                }
                seq.events.push(SeqEvent::BlockDivider {
                    label: rest.trim().to_string(),
                });
                matched_block = true;
                break;
            }
        }
        if matched_block {
            continue;
        }

        // Messages: `<from> <arrow>[+|-] <to>: <text>`
        if let Some((pos, len, arrow)) = find_message_arrow(text) {
            let from_id = text[..pos].trim();
            if from_id.is_empty() {
                return Err(Error::Mermaid {
                    line: Some(sl.line_no),
                    message: "missing sender participant in message".to_string(),
                });
            }
            let mut after = &text[pos + len..];
            let mut activate_to = false;
            let mut deactivate_from = false;
            if let Some(rest) = after.strip_prefix('+') {
                activate_to = true;
                after = rest;
            } else if let Some(rest) = after.strip_prefix('-') {
                deactivate_from = true;
                after = rest;
            }
            let (to_raw, msg_text) = match after.split_once(':') {
                Some((t, m)) => (t.trim(), m.trim()),
                None => (after.trim(), ""),
            };
            if to_raw.is_empty() {
                return Err(Error::Mermaid {
                    line: Some(sl.line_no),
                    message: "missing receiver participant in message".to_string(),
                });
            }
            let from = seq.ensure_participant(from_id, None, None, None, sl.line_no)?;
            let to = seq.ensure_participant(to_raw, None, None, None, sl.line_no)?;
            charge_edges_diagram("mermaid", Some(sl.line_no), 1, "Mermaid message")?;
            seq.events.push(SeqEvent::Message {
                from,
                to,
                arrow,
                text: msg_text.to_string(),
                activate_to,
                deactivate_from,
            });
            continue;
        }

        return Err(Error::Mermaid {
            line: Some(sl.line_no),
            message: format!("unrecognized sequenceDiagram statement `{text}`"),
        });
    }

    if let Some(frame) = frames.last() {
        let (what, line_no) = match frame {
            OpenFrame::Box(l) => ("box", *l),
            OpenFrame::Block(kind, l) => (kind.keyword(), *l),
        };
        return Err(Error::Mermaid {
            line: Some(line_no),
            message: format!("unclosed `{what}` block (missing `end`)"),
        });
    }

    Ok(seq)
}

pub(crate) fn render(
    chart: &MermaidChart,
    theme_name: &str,
    fm_title: Option<&str>,
    init_cfg: &MermaidInitConfig,
    lines: &[SourceLine],
) -> Result<(Canvas, f32, f32)> {
    let mut seq = parse_sequence(lines)?;
    if init_cfg.sequence_show_numbers == Some(true) {
        seq.autonumber = true;
    }
    if seq.participants.is_empty() {
        return Err(Error::Mermaid {
            line: lines.first().map(|l| l.line_no),
            message: "sequenceDiagram has no participants or messages".to_string(),
        });
    }
    if seq.title.is_none() {
        seq.title = fm_title.map(str::to_string);
    }

    let (theme, palette) = chart.resolve_theme_and_palette(theme_name);
    let font_family = chart.resolved_font_family(&theme);
    let ctx = chart.diagram_context(&theme, &palette, &font_family);
    let options = SequenceOptions {
        font_size: init_cfg.font_size,
        mirror_actors: init_cfg.sequence_mirror_actors.unwrap_or(true),
    };
    diag_seq::render(&ctx, &seq, &options)
}
