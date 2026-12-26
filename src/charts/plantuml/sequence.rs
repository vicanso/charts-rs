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

//! PlantUML sequence diagram parser lowering into
//! [`diagram::sequence::ParsedSequence`].

use std::collections::HashMap;

use super::super::canvas::Canvas;
use super::super::color::Color;
use super::super::diagram::sequence as diag_seq;
use super::super::diagram::sequence::{
    ArrowHead, ArrowSpec, BlockKind, NotePos, ParsedSequence, ParticipantKind, SeqBox, SeqEvent,
    SeqParticipant, SequenceOptions,
};
use super::super::error::Result;
use super::super::limits::{charge_edges_diagram, charge_nodes_diagram, check_nesting_diagram};
use super::PlantUmlChart;
use super::preprocess::{
    Preprocessed, SourceLine, extract_stereo_and_color, normalize_puml_label, parse_puml_color,
    split_as_alias, strip_kw_ci, syntax_err, unquote,
};

#[derive(Clone, Copy)]
enum OpenFrame {
    Box(usize),
    Block(BlockKind, usize),
}

struct SeqBuilder {
    seq: ParsedSequence,
    aliases: HashMap<String, usize>,
    orders: Vec<Option<i32>>,
    spanning_notes: Vec<usize>,
    act_stack: Vec<(usize, Option<usize>)>,
    last_actor: Option<usize>,
}

impl SeqBuilder {
    fn new() -> Self {
        Self {
            seq: ParsedSequence {
                title: None,
                autonumber: false,
                participants: Vec::new(),
                participant_map: HashMap::new(),
                boxes: Vec::new(),
                events: Vec::new(),
            },
            aliases: HashMap::new(),
            orders: Vec::new(),
            spanning_notes: Vec::new(),
            act_stack: Vec::new(),
            last_actor: None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn ensure_participant(
        &mut self,
        raw_id: &str,
        label: Option<&str>,
        alias_display: Option<&str>,
        kind: Option<ParticipantKind>,
        box_idx: Option<usize>,
        order: Option<i32>,
        line_no: usize,
    ) -> Result<usize> {
        let id = unquote(raw_id.trim());
        if let Some(&idx) = self
            .seq
            .participant_map
            .get(&id)
            .or_else(|| self.aliases.get(&id))
        {
            let p = &mut self.seq.participants[idx];
            if let Some(l) = label {
                p.label = l.to_string();
            }
            if let Some(k) = kind {
                p.kind = k;
            }
            if p.box_idx.is_none() && box_idx.is_some() {
                p.box_idx = box_idx;
                if let Some(b_idx) = box_idx
                    && !self.seq.boxes[b_idx].members.contains(&idx)
                {
                    self.seq.boxes[b_idx].members.push(idx);
                }
            }
            if order.is_some() {
                self.orders[idx] = order;
            }
            return Ok(idx);
        }

        charge_nodes_diagram("plantuml", Some(line_no), 1, "PlantUML participant")?;
        let idx = self.seq.participants.len();
        self.seq.participant_map.insert(id.clone(), idx);
        if let Some(disp) = alias_display {
            self.aliases.entry(disp.to_string()).or_insert(idx);
        }
        self.seq.participants.push(SeqParticipant {
            label: label.unwrap_or(&id).to_string(),
            kind: kind.unwrap_or(ParticipantKind::Participant),
            box_idx,
            created: false,
        });
        self.orders.push(order);
        if let Some(b_idx) = box_idx
            && !self.seq.boxes[b_idx].members.contains(&idx)
        {
            self.seq.boxes[b_idx].members.push(idx);
        }
        Ok(idx)
    }

    fn finish(mut self) -> ParsedSequence {
        if self.seq.participants.len() > 1 {
            let last_p = self.seq.participants.len() - 1;
            for ev_idx in self.spanning_notes {
                if let Some(SeqEvent::Note { to, .. }) = self.seq.events.get_mut(ev_idx) {
                    *to = last_p;
                }
            }
        }
        if self.orders.iter().any(Option::is_some) && self.seq.participants.len() > 1 {
            let mut perm: Vec<usize> = (0..self.seq.participants.len()).collect();
            perm.sort_by_key(|&i| (self.orders[i].unwrap_or(0), i));
            let mut inv = vec![0usize; perm.len()];
            for (new_i, &old_i) in perm.iter().enumerate() {
                inv[old_i] = new_i;
            }
            let old_parts = std::mem::take(&mut self.seq.participants);
            self.seq.participants = perm.iter().map(|&i| old_parts[i].clone()).collect();
            for v in self.seq.participant_map.values_mut() {
                *v = inv[*v];
            }
            for b in &mut self.seq.boxes {
                for m in &mut b.members {
                    *m = inv[*m];
                }
                b.members.sort_unstable();
            }
            for ev in &mut self.seq.events {
                match ev {
                    SeqEvent::Message { from, to, .. } => {
                        *from = inv[*from];
                        *to = inv[*to];
                    }
                    SeqEvent::Note { from, to, .. } => {
                        *from = inv[*from];
                        *to = inv[*to];
                    }
                    SeqEvent::Activate(p)
                    | SeqEvent::Deactivate(p)
                    | SeqEvent::Create(p)
                    | SeqEvent::Destroy(p) => {
                        *p = inv[*p];
                    }
                    SeqEvent::BlockStart { .. }
                    | SeqEvent::BlockDivider { .. }
                    | SeqEvent::BlockEnd => {}
                }
            }
        }
        self.seq
    }
}

fn parse_order_clause(raw: &str) -> (String, Option<i32>) {
    let mut in_quotes = false;
    let mut escaped = false;
    for (i, ch) in raw.char_indices() {
        if in_quotes {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_quotes = false;
            }
            continue;
        }
        if ch == '"' {
            in_quotes = true;
            continue;
        }
        if (i == 0 || raw[..i].ends_with(char::is_whitespace))
            && let Some(rest) = raw[i..]
                .get(..5)
                .filter(|k| k.eq_ignore_ascii_case("order"))
        {
            let _ = rest;
            let after = &raw[i + 5..];
            if after.starts_with(char::is_whitespace) {
                let mut parts = after.trim().splitn(2, char::is_whitespace);
                let num_tok = parts.next().unwrap_or("");
                if let Ok(ord) = num_tok.parse::<i32>() {
                    let tail = parts.next().unwrap_or("").trim();
                    let head = raw[..i].trim();
                    let combined = match (head.is_empty(), tail.is_empty()) {
                        (true, true) => String::new(),
                        (false, true) => head.to_string(),
                        (true, false) => tail.to_string(),
                        (false, false) => format!("{head} {tail}"),
                    };
                    return (combined, Some(ord));
                }
            }
        }
    }
    (raw.trim().to_string(), None)
}

struct ParsedParticipantDecl {
    id: String,
    label: Option<String>,
    alias_display: Option<String>,
    order: Option<i32>,
}

fn parse_participant_decl(rest: &str, line_no: usize) -> Result<ParsedParticipantDecl> {
    let (without_order, order) = parse_order_clause(rest);
    let (cleaned, _stereo, _color) = extract_stereo_and_color(&without_order);
    let r = cleaned.trim();
    if r.is_empty() {
        return Err(syntax_err(
            line_no,
            "expected participant identifier",
            "provide a participant name such as `participant Alice` or `participant \"Web App\" as web`",
        ));
    }

    if let Some((lhs, rhs)) = split_as_alias(r) {
        let lhs_quoted = lhs.starts_with('"') && lhs.ends_with('"');
        let rhs_quoted = rhs.starts_with('"') && rhs.ends_with('"');
        if lhs.is_empty() || rhs.is_empty() {
            return Err(syntax_err(
                line_no,
                "invalid participant `as` declaration",
                "use `participant \"Display Name\" as Alias`",
            ));
        }
        if rhs_quoted && !lhs_quoted {
            let label = normalize_puml_label(rhs);
            let id = unquote(lhs);
            return Ok(ParsedParticipantDecl {
                id,
                label: Some(label.clone()),
                alias_display: Some(label),
                order,
            });
        }
        let label = normalize_puml_label(lhs);
        let id = unquote(rhs);
        return Ok(ParsedParticipantDecl {
            id,
            label: Some(label.clone()),
            alias_display: Some(label),
            order,
        });
    }

    let name = normalize_puml_label(r);
    Ok(ParsedParticipantDecl {
        id: name.clone(),
        label: Some(name),
        alias_display: None,
        order,
    })
}

fn parse_box_header(rest: &str) -> (Option<Color>, String) {
    let trimmed = rest.trim();
    if trimmed.is_empty() {
        return (None, String::new());
    }
    let (no_color, tail_color) = super::preprocess::strip_trailing_color(trimmed);
    let mut parts = no_color.splitn(2, char::is_whitespace);
    let first = parts.next().unwrap_or("");
    let tail = parts.next().unwrap_or("").trim();
    if !first.starts_with('"')
        && let Some(c) = parse_puml_color(first)
    {
        return (Some(c), normalize_puml_label(tail));
    }
    (tail_color, normalize_puml_label(no_color))
}

#[derive(Clone, Copy)]
struct MatchedArrow {
    start: usize,
    end: usize,
    arrow: ArrowSpec,
    reversed: bool,
    gate_left: bool,
    gate_right: bool,
}

fn strip_inline_arrow_style(arrow_slice: &str) -> String {
    let mut out = String::with_capacity(arrow_slice.len());
    let mut in_bracket = false;
    for ch in arrow_slice.chars() {
        if ch == '[' && !out.is_empty() {
            in_bracket = true;
            continue;
        }
        if in_bracket {
            if ch == ']' {
                in_bracket = false;
            }
            continue;
        }
        out.push(ch);
    }
    out
}

fn classify_arrow(norm: &str) -> Option<(ArrowSpec, bool, bool, bool)> {
    let mut s = norm;
    let mut gate_left = false;
    let mut gate_right = false;
    if let Some(r) = s.strip_prefix('[') {
        gate_left = true;
        s = r;
    }
    if let Some(r) = s.strip_suffix(']') {
        gate_right = true;
        s = r;
    }
    // Strip optional `o` / `/` / `\` endpoint decorations used in PlantUML.
    s = s.trim_matches(['o', '/', '\\']);

    let spec = match s {
        "<<-->>" => (
            ArrowSpec {
                dashed: true,
                bidirectional: true,
                head: ArrowHead::Filled,
            },
            false,
        ),
        "<<->>" => (
            ArrowSpec {
                dashed: false,
                bidirectional: true,
                head: ArrowHead::Filled,
            },
            false,
        ),
        "<-->" => (
            ArrowSpec {
                dashed: true,
                bidirectional: true,
                head: ArrowHead::Filled,
            },
            false,
        ),
        "<->" => (
            ArrowSpec {
                dashed: false,
                bidirectional: true,
                head: ArrowHead::Filled,
            },
            false,
        ),
        "-->>" => (
            ArrowSpec {
                dashed: true,
                bidirectional: false,
                head: ArrowHead::Open,
            },
            false,
        ),
        "->>" => (
            ArrowSpec {
                dashed: false,
                bidirectional: false,
                head: ArrowHead::Open,
            },
            false,
        ),
        "-->x" | "--x" => (
            ArrowSpec {
                dashed: true,
                bidirectional: false,
                head: ArrowHead::Cross,
            },
            false,
        ),
        "->x" | "-x" => (
            ArrowSpec {
                dashed: false,
                bidirectional: false,
                head: ArrowHead::Cross,
            },
            false,
        ),
        "-->" => (
            ArrowSpec {
                dashed: true,
                bidirectional: false,
                head: ArrowHead::Filled,
            },
            false,
        ),
        "->" => (
            ArrowSpec {
                dashed: false,
                bidirectional: false,
                head: ArrowHead::Filled,
            },
            false,
        ),
        "<<--" => (
            ArrowSpec {
                dashed: true,
                bidirectional: false,
                head: ArrowHead::Open,
            },
            true,
        ),
        "<<-" => (
            ArrowSpec {
                dashed: false,
                bidirectional: false,
                head: ArrowHead::Open,
            },
            true,
        ),
        "x<--" | "x<-" => (
            ArrowSpec {
                dashed: s.contains("--"),
                bidirectional: false,
                head: ArrowHead::Cross,
            },
            true,
        ),
        "<--" => (
            ArrowSpec {
                dashed: true,
                bidirectional: false,
                head: ArrowHead::Filled,
            },
            true,
        ),
        "<-" => (
            ArrowSpec {
                dashed: false,
                bidirectional: false,
                head: ArrowHead::Filled,
            },
            true,
        ),
        _ => return None,
    };
    Some((spec.0, spec.1, gate_left, gate_right))
}

fn find_message_arrow(line: &str) -> Option<MatchedArrow> {
    // Only inspect up to the first `:` outside quotes so arrows inside message text
    // do not interfere.
    let mut in_quotes = false;
    let mut escaped = false;
    let mut colon_pos = line.len();
    for (i, ch) in line.char_indices() {
        if in_quotes {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_quotes = false;
            }
            continue;
        }
        if ch == '"' {
            in_quotes = true;
        } else if ch == ':' {
            colon_pos = i;
            break;
        }
    }
    let head = &line[..colon_pos];

    in_quotes = false;
    escaped = false;
    let bytes = head.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let ch = head[i..].chars().next()?;
        if in_quotes {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_quotes = false;
            }
            i += ch.len_utf8();
            continue;
        }
        if ch == '"' {
            in_quotes = true;
            i += 1;
            continue;
        }

        let at_token_start =
            i == 0 || head[..i].ends_with(char::is_whitespace) || head[..i].ends_with('"');
        let starts_arrow = matches!(ch, '-' | '<')
            || (ch == '[' && (head[i..].starts_with("[->") || head[i..].starts_with("[-->")))
            || (at_token_start
                && matches!(ch, 'x' | 'o' | '/' | '\\')
                && (head[i + 1..].starts_with("<-") || head[i + 1..].starts_with("->")));

        if starts_arrow {
            // Scan to whitespace, quote, or alphanumeric identifier after the arrow head.
            let mut j = i;
            let mut in_br = false;
            while j < bytes.len() {
                let c = head[j..].chars().next()?;
                if in_br {
                    if c == ']' {
                        in_br = false;
                    }
                    j += c.len_utf8();
                    continue;
                }
                if c == '[' && j > i {
                    in_br = true;
                    j += 1;
                    continue;
                }
                if matches!(c, '-' | '>' | '<' | '[' | ']' | 'x' | 'o' | '/' | '\\') {
                    // Only treat `x` / `o` as arrow suffix when followed by whitespace,
                    // end-of-head, or arrow char (not an identifier like `A->order`).
                    if matches!(c, 'x' | 'o')
                        && j > i
                        && head[j + 1..]
                            .chars()
                            .next()
                            .is_some_and(|nc| nc.is_alphanumeric() || nc == '_')
                    {
                        break;
                    }
                    j += c.len_utf8();
                    // Stop right after `->x` / `-->x` or `]` gate so identifier doesn't stick.
                    if matches!(c, ']' | 'x') && j > i + 1 {
                        break;
                    }
                    if c == '>'
                        && !head[j..].starts_with('>')
                        && !head[j..].starts_with(']')
                        && !((head[j..].starts_with('x') || head[j..].starts_with('o'))
                            && head[j + 1..]
                                .chars()
                                .next()
                                .is_none_or(|nc| nc.is_whitespace() || nc == '['))
                    {
                        break;
                    }
                } else {
                    break;
                }
            }
            let raw_arrow = &head[i..j];
            let norm = strip_inline_arrow_style(raw_arrow);
            if let Some((arrow, reversed, gate_left, gate_right)) = classify_arrow(&norm) {
                return Some(MatchedArrow {
                    start: i,
                    end: j,
                    arrow,
                    reversed,
                    gate_left,
                    gate_right,
                });
            }
        }
        i += ch.len_utf8();
    }
    None
}

fn split_message_colon(after_arrow: &str) -> (&str, &str) {
    let mut in_quotes = false;
    let mut escaped = false;
    for (i, ch) in after_arrow.char_indices() {
        if in_quotes {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_quotes = false;
            }
            continue;
        }
        if ch == '"' {
            in_quotes = true;
        } else if ch == ':' {
            return (after_arrow[..i].trim(), after_arrow[i + 1..].trim());
        }
    }
    (after_arrow.trim(), "")
}

#[derive(Default)]
struct TargetModifiers {
    activate: bool,
    deactivate: bool,
    create: bool,
    destroy: bool,
}

fn strip_target_modifiers(raw_to: &str) -> (&str, TargetModifiers) {
    let mut s = raw_to.trim();
    let mut mods = TargetModifiers::default();
    // Strip optional trailing `#color` activation color e.g. `++ #lightblue`.
    let (no_color, _) = super::preprocess::strip_trailing_color(s);
    s = no_color.trim();

    loop {
        if let Some(r) = s.strip_suffix("++") {
            mods.activate = true;
            s = r.trim_end();
        } else if let Some(r) = s.strip_suffix("--") {
            mods.deactivate = true;
            s = r.trim_end();
        } else if let Some(r) = s.strip_suffix("**") {
            mods.create = true;
            s = r.trim_end();
        } else if let Some(r) = s.strip_suffix("!!") {
            mods.destroy = true;
            s = r.trim_end();
        } else if let Some(r) = s.strip_suffix('+')
            && !r.is_empty()
        {
            mods.activate = true;
            s = r.trim_end();
        } else if let Some(r) = s.strip_suffix('-')
            && !r.is_empty()
            && !r.ends_with('"')
        {
            mods.deactivate = true;
            s = r.trim_end();
        } else {
            break;
        }
    }
    (s.trim(), mods)
}

fn parse_note_placement(
    placement: &str,
    builder: &SeqBuilder,
    line_no: usize,
) -> Result<(NotePos, String, String)> {
    // Strip optional `#color` on placement, e.g. `note right of Alice #pink`.
    let (cleaned, _) = super::preprocess::strip_trailing_color(placement);
    let p = cleaned.trim();
    let norm = p.split_whitespace().collect::<Vec<_>>().join(" ");
    let lower = norm.to_ascii_lowercase();

    if let Some(rest) = lower
        .strip_prefix("left of ")
        .map(|_| &norm[8..])
        .or_else(|| lower.strip_prefix("left ").map(|_| &norm[5..]))
    {
        let target = unquote(rest.trim());
        return Ok((NotePos::LeftOf, target.clone(), target));
    }
    if lower == "left" {
        let fallback = builder
            .last_actor
            .and_then(|idx| builder.seq.participants.get(idx))
            .map(|p| p.label.clone())
            .unwrap_or_else(|| "Participant".to_string());
        return Ok((NotePos::LeftOf, fallback.clone(), fallback));
    }
    if let Some(rest) = lower
        .strip_prefix("right of ")
        .map(|_| &norm[9..])
        .or_else(|| lower.strip_prefix("right ").map(|_| &norm[6..]))
    {
        let target = unquote(rest.trim());
        return Ok((NotePos::RightOf, target.clone(), target));
    }
    if lower == "right" {
        let fallback = builder
            .last_actor
            .and_then(|idx| builder.seq.participants.get(idx))
            .map(|p| p.label.clone())
            .unwrap_or_else(|| "Participant".to_string());
        return Ok((NotePos::RightOf, fallback.clone(), fallback));
    }
    if lower == "across" {
        let first = builder
            .seq
            .participants
            .first()
            .map(|p| p.label.clone())
            .unwrap_or_else(|| "Participant".to_string());
        let last = builder
            .seq
            .participants
            .last()
            .map(|p| p.label.clone())
            .unwrap_or_else(|| first.clone());
        return Ok((NotePos::Over, first, last));
    }
    if let Some(rest) = lower.strip_prefix("over ").map(|_| norm[5..].trim()) {
        if let Some((a, b)) = rest.split_once(',') {
            return Ok((NotePos::Over, unquote(a.trim()), unquote(b.trim())));
        }
        let target = unquote(rest);
        return Ok((NotePos::Over, target.clone(), target));
    }

    Err(syntax_err(
        line_no,
        format!("unsupported PlantUML note placement `{p}`"),
        "use `note left of A : text`, `note right of A : text`, or `note over A[,B] : text`",
    ))
}

/// Parses preprocessed PlantUML sequence diagram lines into [`ParsedSequence`].
pub(crate) fn parse(lines: &[SourceLine]) -> Result<ParsedSequence> {
    let mut builder = SeqBuilder::new();
    let mut frames: Vec<OpenFrame> = Vec::new();
    let mut current_box: Option<usize> = None;
    let mut pending_note: Option<(NotePos, String, String, usize, Vec<String>, bool)> = None;

    for sl in lines {
        let text = sl.text.trim();
        if text.is_empty() {
            continue;
        }

        if let Some((pos, from_id, to_id, start_line, mut note_lines, is_ref)) = pending_note.take()
        {
            let norm = text
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_ascii_lowercase();
            let ends = if is_ref {
                matches!(norm.as_str(), "end ref" | "endref" | "end note" | "endnote")
            } else {
                matches!(
                    norm.as_str(),
                    "end note" | "endnote" | "end hnote" | "end rnote"
                )
            };
            if ends {
                let from = builder
                    .ensure_participant(&from_id, None, None, None, None, None, start_line)?;
                let to =
                    builder.ensure_participant(&to_id, None, None, None, None, None, start_line)?;
                let body = note_lines.join("\n");
                let msg = if is_ref && !body.is_empty() {
                    format!("ref: {body}")
                } else {
                    body
                };
                builder.seq.events.push(SeqEvent::Note {
                    pos,
                    from,
                    to,
                    text: msg,
                });
            } else {
                note_lines.push(normalize_puml_label(text));
                pending_note = Some((pos, from_id, to_id, start_line, note_lines, is_ref));
            }
            continue;
        }

        let norm_ws = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let lower = norm_ws.to_ascii_lowercase();

        // `autonumber`
        if let Some(rest) = strip_kw_ci(&norm_ws, "autonumber") {
            builder.seq.autonumber = !rest.eq_ignore_ascii_case("stop");
            continue;
        }

        // `|||` or `||45||` spacer
        if text == "|||"
            || (text.starts_with("||")
                && text.ends_with("||")
                && text.len() > 4
                && text[2..text.len() - 2].chars().all(|c| c.is_ascii_digit()))
        {
            continue;
        }

        // `== divider ==`
        if text.starts_with("==") && text.ends_with("==") && text.len() > 4 {
            let label = text[2..text.len() - 2].trim().to_string();
            let p0 = if builder.seq.participants.is_empty() {
                builder.ensure_participant("Timeline", None, None, None, None, None, sl.line_no)?
            } else {
                0
            };
            let ev_idx = builder.seq.events.len();
            builder.seq.events.push(SeqEvent::Note {
                pos: NotePos::Over,
                from: p0,
                to: p0,
                text: if label.is_empty() {
                    "---".to_string()
                } else {
                    label
                },
            });
            builder.spanning_notes.push(ev_idx);
            continue;
        }

        // `...` or `...delay...`
        if text.starts_with("...") {
            let inner = text.trim_matches('.').trim();
            let label = if inner.is_empty() {
                "...".to_string()
            } else {
                format!("... {inner} ...")
            };
            let p0 = if builder.seq.participants.is_empty() {
                builder.ensure_participant("Timeline", None, None, None, None, None, sl.line_no)?
            } else {
                0
            };
            let ev_idx = builder.seq.events.len();
            builder.seq.events.push(SeqEvent::Note {
                pos: NotePos::Over,
                from: p0,
                to: p0,
                text: label,
            });
            builder.spanning_notes.push(ev_idx);
            continue;
        }

        // `end box` / `endbox`
        if matches!(lower.as_str(), "end box" | "endbox") {
            match frames.pop() {
                Some(OpenFrame::Box(_)) => {
                    current_box = None;
                }
                _ => {
                    return Err(syntax_err(
                        sl.line_no,
                        "unexpected `end box` without matching `box`",
                        "open a participant group with `box \"Name\"` before `end box`",
                    ));
                }
            }
            continue;
        }

        // `end` (closes fragment block or fallback box)
        if lower == "end" {
            match frames.pop() {
                Some(OpenFrame::Box(_)) => {
                    current_box = None;
                }
                Some(OpenFrame::Block(_, _)) => {
                    builder.seq.events.push(SeqEvent::BlockEnd);
                }
                None => {
                    return Err(syntax_err(
                        sl.line_no,
                        "unexpected `end` in sequence diagram",
                        "match every `alt`, `opt`, `loop`, `par`, `break`, `critical`, or `group` with `end`",
                    ));
                }
            }
            continue;
        }

        // `box ...`
        if let Some(rest) = strip_kw_ci(text, "box") {
            check_nesting_diagram(
                "plantuml",
                Some(sl.line_no),
                frames.len() + 1,
                "PlantUML frame",
            )?;
            charge_nodes_diagram("plantuml", Some(sl.line_no), 1, "PlantUML box")?;
            let (color, title) = parse_box_header(rest);
            let box_idx = builder.seq.boxes.len();
            builder.seq.boxes.push(SeqBox {
                title,
                color,
                members: Vec::new(),
            });
            current_box = Some(box_idx);
            frames.push(OpenFrame::Box(sl.line_no));
            continue;
        }

        // `create <kind>? <decl>`
        let (is_create, decl_text) = if let Some(rest) = strip_kw_ci(text, "create") {
            (true, rest)
        } else {
            (false, text)
        };

        let mut matched_participant = false;
        for (kw, kind) in [
            ("participant", ParticipantKind::Participant),
            ("actor", ParticipantKind::Actor),
            ("boundary", ParticipantKind::Participant),
            ("control", ParticipantKind::Participant),
            ("entity", ParticipantKind::Participant),
            ("database", ParticipantKind::Participant),
            ("collections", ParticipantKind::Participant),
            ("queue", ParticipantKind::Participant),
        ] {
            if let Some(rest) = strip_kw_ci(decl_text, kw) {
                let decl = parse_participant_decl(rest, sl.line_no)?;
                let idx = builder.ensure_participant(
                    &decl.id,
                    decl.label.as_deref(),
                    decl.alias_display.as_deref(),
                    Some(kind),
                    current_box,
                    decl.order,
                    sl.line_no,
                )?;
                if is_create {
                    builder.seq.participants[idx].created = true;
                    builder.seq.events.push(SeqEvent::Create(idx));
                }
                builder.last_actor = Some(idx);
                matched_participant = true;
                break;
            }
        }
        if matched_participant {
            continue;
        }
        if is_create {
            let decl = parse_participant_decl(decl_text, sl.line_no)?;
            let idx = builder.ensure_participant(
                &decl.id,
                decl.label.as_deref(),
                decl.alias_display.as_deref(),
                Some(ParticipantKind::Participant),
                current_box,
                decl.order,
                sl.line_no,
            )?;
            builder.seq.participants[idx].created = true;
            builder.seq.events.push(SeqEvent::Create(idx));
            builder.last_actor = Some(idx);
            continue;
        }

        // `activate` / `deactivate` / `destroy`
        if let Some(rest) = strip_kw_ci(text, "activate") {
            let (id_part, _) = super::preprocess::strip_trailing_color(rest);
            if id_part.is_empty() {
                return Err(syntax_err(
                    sl.line_no,
                    "expected participant name after `activate`",
                    "specify the participant to activate, e.g. `activate Server`",
                ));
            }
            let idx =
                builder.ensure_participant(id_part, None, None, None, None, None, sl.line_no)?;
            builder.seq.events.push(SeqEvent::Activate(idx));
            builder.act_stack.push((idx, None));
            builder.last_actor = Some(idx);
            continue;
        }
        if let Some(rest) = strip_kw_ci(text, "deactivate") {
            let id_part = rest.trim();
            if id_part.is_empty() {
                return Err(syntax_err(
                    sl.line_no,
                    "expected participant name after `deactivate`",
                    "specify the participant to deactivate, e.g. `deactivate Server`",
                ));
            }
            let idx =
                builder.ensure_participant(id_part, None, None, None, None, None, sl.line_no)?;
            builder.seq.events.push(SeqEvent::Deactivate(idx));
            if let Some(pos) = builder.act_stack.iter().rposition(|&(p, _)| p == idx) {
                builder.act_stack.remove(pos);
            }
            builder.last_actor = Some(idx);
            continue;
        }
        if let Some(rest) = strip_kw_ci(text, "destroy") {
            let id_part = rest.trim();
            if id_part.is_empty() {
                return Err(syntax_err(
                    sl.line_no,
                    "expected participant name after `destroy`",
                    "specify the participant to destroy, e.g. `destroy Worker`",
                ));
            }
            let idx =
                builder.ensure_participant(id_part, None, None, None, None, None, sl.line_no)?;
            builder.seq.events.push(SeqEvent::Destroy(idx));
            builder.last_actor = Some(idx);
            continue;
        }

        // `return <label>`
        if let Some(rest) = strip_kw_ci(text, "return") {
            charge_edges_diagram("plantuml", Some(sl.line_no), 1, "PlantUML message")?;
            let (from, to) = if let Some((active, caller_opt)) = builder.act_stack.pop() {
                let caller = caller_opt.unwrap_or(if active > 0 { active - 1 } else { 0 });
                (active, caller)
            } else if builder.seq.participants.len() >= 2 {
                (1, 0)
            } else {
                (0, 0)
            };
            builder.seq.events.push(SeqEvent::Message {
                from,
                to,
                arrow: ArrowSpec {
                    dashed: true,
                    bidirectional: false,
                    head: ArrowHead::Filled,
                },
                text: normalize_puml_label(rest),
                activate_to: false,
                deactivate_from: true,
            });
            continue;
        }

        // `ref over A, B : label`
        if let Some(rest) = strip_kw_ci(text, "ref") {
            if let Some((placement, body)) = rest.split_once(':') {
                let (pos, from_id, to_id) = parse_note_placement(placement, &builder, sl.line_no)?;
                let from = builder
                    .ensure_participant(&from_id, None, None, None, None, None, sl.line_no)?;
                let to =
                    builder.ensure_participant(&to_id, None, None, None, None, None, sl.line_no)?;
                let lbl = normalize_puml_label(body);
                builder.seq.events.push(SeqEvent::Note {
                    pos,
                    from,
                    to,
                    text: if lbl.is_empty() {
                        "ref".to_string()
                    } else {
                        format!("ref: {lbl}")
                    },
                });
            } else {
                let (pos, from_id, to_id) = parse_note_placement(rest, &builder, sl.line_no)?;
                pending_note = Some((pos, from_id, to_id, sl.line_no, Vec::new(), true));
            }
            continue;
        }

        // `note` / `hnote` / `rnote`
        if let Some(rest) = strip_kw_ci(text, "note")
            .or_else(|| strip_kw_ci(text, "hnote"))
            .or_else(|| strip_kw_ci(text, "rnote"))
        {
            if let Some((placement, body)) = split_note_colon(rest) {
                let (pos, from_id, to_id) = parse_note_placement(placement, &builder, sl.line_no)?;
                let from = builder
                    .ensure_participant(&from_id, None, None, None, None, None, sl.line_no)?;
                let to =
                    builder.ensure_participant(&to_id, None, None, None, None, None, sl.line_no)?;
                builder.seq.events.push(SeqEvent::Note {
                    pos,
                    from,
                    to,
                    text: normalize_puml_label(body),
                });
            } else {
                let (pos, from_id, to_id) = parse_note_placement(rest, &builder, sl.line_no)?;
                pending_note = Some((pos, from_id, to_id, sl.line_no, Vec::new(), false));
            }
            continue;
        }

        // Combined fragments: `alt`, `opt`, `loop`, `par`, `break`, `critical`, `group`.
        let mut matched_block = false;
        for (kw, kind) in [
            ("alt", BlockKind::Alt),
            ("opt", BlockKind::Opt),
            ("loop", BlockKind::Loop),
            ("par", BlockKind::Par),
            ("break", BlockKind::Break),
            ("critical", BlockKind::Critical),
            ("group", BlockKind::Opt),
        ] {
            if let Some(rest) = strip_kw_ci(text, kw) {
                check_nesting_diagram(
                    "plantuml",
                    Some(sl.line_no),
                    frames.len() + 1,
                    "PlantUML frame",
                )?;
                frames.push(OpenFrame::Block(kind, sl.line_no));
                builder.seq.events.push(SeqEvent::BlockStart {
                    kind,
                    label: normalize_puml_label(rest),
                    rect_color: None,
                });
                matched_block = true;
                break;
            }
        }
        if matched_block {
            continue;
        }

        // Fragment dividers: `else`
        if let Some(rest) = strip_kw_ci(text, "else") {
            let in_block = frames
                .iter()
                .rev()
                .any(|f| matches!(f, OpenFrame::Block(_, _)));
            if !in_block {
                return Err(syntax_err(
                    sl.line_no,
                    "unexpected `else` outside `alt`/`par`/`loop` block",
                    "place `else` inside an `alt ... end` block",
                ));
            }
            builder.seq.events.push(SeqEvent::BlockDivider {
                label: normalize_puml_label(rest),
            });
            continue;
        }

        // Messages: `<from> <arrow> <to>[++|--|**|!!] [: <text>]`
        if let Some(matched) = find_message_arrow(text) {
            let mut raw_from = text[..matched.start].trim();
            let after = &text[matched.end..];
            let (raw_to_all, msg_text) = split_message_colon(after);
            let (mut raw_to, mods) = strip_target_modifiers(raw_to_all);

            if matched.gate_left && raw_from.is_empty() {
                raw_from = "External";
            }
            if matched.gate_right && raw_to.is_empty() {
                raw_to = "External";
            }

            if raw_from.is_empty() || raw_to.is_empty() {
                return Err(syntax_err(
                    sl.line_no,
                    format!("incomplete sequence message `{text}`"),
                    "specify both sender and receiver, e.g. `Alice -> Bob : Hello`",
                ));
            }

            let mut from_idx =
                builder.ensure_participant(raw_from, None, None, None, None, None, sl.line_no)?;
            let mut to_idx =
                builder.ensure_participant(raw_to, None, None, None, None, None, sl.line_no)?;
            if matched.reversed {
                std::mem::swap(&mut from_idx, &mut to_idx);
            }
            charge_edges_diagram("plantuml", Some(sl.line_no), 1, "PlantUML message")?;

            if mods.create {
                builder.seq.participants[to_idx].created = true;
                builder.seq.events.push(SeqEvent::Create(to_idx));
            }

            let activate_to = mods.activate;
            let mut deactivate_from = false;
            let mut deactivate_to_after = false;

            if mods.deactivate {
                if builder.act_stack.iter().any(|&(p, _)| p == from_idx) {
                    deactivate_from = true;
                    if let Some(pos) = builder.act_stack.iter().rposition(|&(p, _)| p == from_idx) {
                        builder.act_stack.remove(pos);
                    }
                } else {
                    deactivate_to_after = true;
                    if let Some(pos) = builder.act_stack.iter().rposition(|&(p, _)| p == to_idx) {
                        builder.act_stack.remove(pos);
                    }
                }
            }
            if activate_to {
                builder.act_stack.push((to_idx, Some(from_idx)));
            }

            builder.seq.events.push(SeqEvent::Message {
                from: from_idx,
                to: to_idx,
                arrow: matched.arrow,
                text: normalize_puml_label(msg_text),
                activate_to,
                deactivate_from,
            });
            if deactivate_to_after {
                builder.seq.events.push(SeqEvent::Deactivate(to_idx));
            }
            if mods.destroy {
                builder.seq.events.push(SeqEvent::Destroy(to_idx));
            }
            builder.last_actor = Some(to_idx);
            continue;
        }

        // `skinparam` / `hide` / `show` harmless sequence modifiers like `hide unlinked`.
        if lower == "hide unlinked" || lower.starts_with("mainframe ") {
            continue;
        }

        return Err(syntax_err(
            sl.line_no,
            format!("unrecognized PlantUML sequence statement `{text}`"),
            "expected a participant declaration, message (`A -> B : text`), note, or control block (`alt`/`opt`/`loop`/`end`)",
        ));
    }

    if let Some((_, _, _, start_line, _, is_ref)) = pending_note {
        let what = if is_ref { "ref" } else { "note" };
        return Err(syntax_err(
            start_line,
            format!("unclosed `{what}` block (missing `end {what}`)"),
            format!("close the multiline `{what}` block with `end {what}`"),
        ));
    }
    if let Some(frame) = frames.last() {
        let (what, line_no) = match frame {
            OpenFrame::Box(l) => ("box", *l),
            OpenFrame::Block(kind, l) => (kind.keyword(), *l),
        };
        return Err(syntax_err(
            line_no,
            format!("unclosed `{what}` block (missing `end`)"),
            format!("add `end` (or `end box` for `box`) to close `{what}`"),
        ));
    }
    if builder.seq.participants.is_empty() {
        return Err(syntax_err(
            lines.first().map_or(1, |l| l.line_no),
            "PlantUML sequence diagram has no participants or messages",
            "add at least one message or participant such as `Alice -> Bob : Hello`",
        ));
    }

    Ok(builder.finish())
}

fn split_note_colon(rest: &str) -> Option<(&str, &str)> {
    let mut in_quotes = false;
    let mut escaped = false;
    for (i, ch) in rest.char_indices() {
        if in_quotes {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_quotes = false;
            }
            continue;
        }
        if ch == '"' {
            in_quotes = true;
        } else if ch == ':' {
            return Some((rest[..i].trim(), rest[i + 1..].trim()));
        }
    }
    None
}

pub(crate) fn render(
    chart: &PlantUmlChart,
    theme_name: &str,
    prep: &Preprocessed,
) -> Result<(Canvas, f32, f32)> {
    let mut seq = parse(&prep.lines)?;
    if seq.title.is_none() {
        seq.title = prep.title.clone();
    }
    let (theme, palette) = chart.resolve_theme_and_palette(theme_name, &prep.skinparam);
    let font_family = chart.resolved_font_family(&theme);
    let ctx = chart.diagram_context(&theme, &palette, &font_family);
    let options = SequenceOptions {
        font_size: prep.skinparam.default_font_size,
        mirror_actors: !prep.hide_footbox,
    };
    diag_seq::render(&ctx, &seq, &options)
}
