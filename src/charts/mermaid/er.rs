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

//! Mermaid `erDiagram` parser delegating layout & rendering to [`diagram::er`].

use super::super::canvas::Canvas;
use super::super::diagram::er as diag_er;
pub(crate) use super::super::diagram::er::{ErAttr, ErRelation, ParsedErDiagram};
use super::super::error::{Error, Result};
use super::super::limits::{charge_edges_diagram, charge_nodes_diagram, check_nesting_diagram};
use super::MermaidChart;
use super::draw::EdgeMarker;
use super::preprocess::{Direction, SourceLine, StyleDirective, try_parse_style_directive};
use super::style::unquote_text;

fn parse_entity_header(raw: &str, line_no: usize) -> Result<(&str, Option<String>)> {
    let r = raw.trim();
    if r.is_empty() {
        return Err(Error::Mermaid {
            line: Some(line_no),
            message: "expected entity name".to_string(),
        });
    }
    if let Some(lb) = r.find('[')
        && let Some(rb) = r.rfind(']')
        && rb > lb
    {
        let id_part = r[..lb].trim();
        let display = unquote_text(&r[lb + 1..rb]);
        let suffix = r[rb + 1..].trim();
        if !suffix.is_empty() && suffix.starts_with(":::") {
            // Re-attach trailing inline classes to ID for downstream splitting.
            return Err(Error::Mermaid {
                line: Some(line_no),
                message: format!("place `:::` on entity name rather than after alias in `{r}`"),
            });
        }
        return Ok((id_part, Some(display)));
    }
    Ok((r, None))
}

fn parse_attr_line(line: &str, line_no: usize) -> Result<ErAttr> {
    let trimmed = line.trim();
    let (main, comment) = if let Some(without_end) = trimmed.strip_suffix('"') {
        if let Some(open) = without_end.rfind('"')
            && (open == 0 || without_end[..open].ends_with(char::is_whitespace))
        {
            (
                without_end[..open].trim(),
                Some(without_end[open + 1..].replace("\\\"", "\"")),
            )
        } else {
            (trimmed, None)
        }
    } else {
        (trimmed, None)
    };

    let tokens: Vec<&str> = main.split_whitespace().collect();
    if tokens.len() < 2 {
        return Err(Error::Mermaid {
            line: Some(line_no),
            message: format!("expected `<type> <name> [PK|FK|UK]` in entity block, got `{line}`"),
        });
    }

    let mut keys_list: Vec<String> = Vec::new();
    for &tok in &tokens[2..] {
        for part in tok.split(',') {
            let k = part.trim().to_ascii_uppercase();
            if !k.is_empty() {
                keys_list.push(k);
            }
        }
    }
    let keys = (!keys_list.is_empty()).then(|| keys_list.join(", "));

    Ok(ErAttr {
        attr_type: tokens[0].to_string(),
        name: tokens[1].to_string(),
        keys,
        comment,
    })
}

fn split_er_label(raw: &str) -> (&str, Option<String>) {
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
        if ch == ':' && !raw[i..].starts_with(":::") {
            let lbl = unquote_text(&raw[i + 1..]);
            return (raw[..i].trim(), (!lbl.is_empty()).then_some(lbl));
        }
    }
    (raw.trim(), None)
}

fn parse_er_symbol(sym: &str) -> Option<EdgeMarker> {
    match sym {
        "||" => Some(EdgeMarker::ErOnlyOne),
        "|o" | "o|" => Some(EdgeMarker::ErZeroOrOne),
        "}|" | "|{" => Some(EdgeMarker::ErOneOrMore),
        "}o" | "o{" => Some(EdgeMarker::ErZeroOrMore),
        _ => None,
    }
}

fn parse_er_phrase(phrase: &str) -> Option<EdgeMarker> {
    let norm: Vec<&str> = phrase.split_whitespace().collect();
    let joined = norm.join(" ").to_ascii_lowercase();
    match joined.as_str() {
        "only one" | "1" => Some(EdgeMarker::ErOnlyOne),
        "zero or one" | "one or zero" | "0..1" => Some(EdgeMarker::ErZeroOrOne),
        "one or more" | "one or many" | "1+" | "1..*" => Some(EdgeMarker::ErOneOrMore),
        "zero or more" | "zero or many" | "0+" | "0..*" => Some(EdgeMarker::ErZeroOrMore),
        _ => None,
    }
}

struct ParsedErRel<'a> {
    left_ent: &'a str,
    right_ent: &'a str,
    left_marker: EdgeMarker,
    right_marker: EdgeMarker,
    dashed: bool,
    label: Option<String>,
}

fn take_first_entity(s: &str) -> Option<(&str, &str)> {
    let t = s.trim_start();
    if let Some(after_q) = t.strip_prefix('"') {
        let mut escaped = false;
        for (i, ch) in after_q.char_indices() {
            if escaped {
                escaped = false;
                continue;
            }
            if ch == '\\' {
                escaped = true;
                continue;
            }
            if ch == '"' {
                let end = t.len() - after_q.len() + i + 1;
                return Some((t[..end].trim(), t[end..].trim()));
            }
        }
        return None;
    }
    let idx = t.find(char::is_whitespace)?;
    Some((t[..idx].trim(), t[idx..].trim()))
}

fn take_last_entity(s: &str) -> Option<(&str, &str)> {
    let t = s.trim_end();
    if let Some(before_q) = t.strip_suffix('"') {
        let open = before_q.rfind('"')?;
        return Some((t[..open].trim(), t[open..].trim()));
    }
    let idx = t.rfind(char::is_whitespace)?;
    Some((t[..idx].trim(), t[idx..].trim()))
}

fn try_parse_er_relation(trimmed: &str) -> Option<ParsedErRel<'_>> {
    let (main, label) = split_er_label(trimmed);
    let (left_ent, after_left) = take_first_entity(main)?;
    let (middle_part, right_ent) = take_last_entity(after_left)?;
    if left_ent.is_empty() || right_ent.is_empty() || middle_part.is_empty() {
        return None;
    }

    // 1. Try symbolic notation (`||--o{`, `}|..||`, etc.).
    let compact: String = middle_part.split_whitespace().collect();
    for (stem, dashed) in [("--", false), ("..", true)] {
        if let Some((ls, rs)) = compact.split_once(stem)
            && let Some(lm) = parse_er_symbol(ls)
            && let Some(rm) = parse_er_symbol(rs)
        {
            return Some(ParsedErRel {
                left_ent,
                right_ent,
                left_marker: lm,
                right_marker: rm,
                dashed,
                label,
            });
        }
    }

    // 2. Try natural-language cardinality aliases (`only one to zero or more`).
    let lower = middle_part.to_ascii_lowercase();
    for (conn, dashed) in [(" optionally to ", true), (" to ", false)] {
        if let Some(pos) = lower.find(conn) {
            let lp = middle_part[..pos].trim();
            let rp = middle_part[pos + conn.len()..].trim();
            if let Some(lm) = parse_er_phrase(lp)
                && let Some(rm) = parse_er_phrase(rp)
            {
                return Some(ParsedErRel {
                    left_ent,
                    right_ent,
                    left_marker: lm,
                    right_marker: rm,
                    dashed,
                    label,
                });
            }
        }
    }

    None
}

fn ensure_er_entity(
    er: &mut ParsedErDiagram,
    raw_id: &str,
    display: Option<String>,
    line_no: usize,
) -> Result<usize> {
    let existed = er.entities.len();
    let idx = er.ensure_entity(raw_id, display);
    if er.entities.len() > existed {
        charge_nodes_diagram("mermaid", Some(line_no), 1, "Mermaid entity")?;
    }
    Ok(idx)
}

fn parse_er_diagram(lines: &[SourceLine]) -> Result<ParsedErDiagram> {
    let mut er = ParsedErDiagram::new();
    let mut open_entity: Option<(usize, usize)> = None; // (entity_idx, open_line)
    let mut in_acc_descr_block = false;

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

        if let Some((ent_idx, _)) = open_entity {
            if trimmed == "}" {
                open_entity = None;
            } else {
                let attr = parse_attr_line(trimmed, sl.line_no)?;
                er.entities[ent_idx].attrs.push(attr);
            }
            continue;
        }

        if trimmed == "}" {
            return Err(Error::Mermaid {
                line: Some(sl.line_no),
                message: "unexpected `}` with no open entity `{`".to_string(),
            });
        }

        if let Some(rest) = trimmed.strip_prefix("direction")
            && rest.starts_with(char::is_whitespace)
        {
            let dir_tok = rest.trim();
            er.direction = Direction::from_token(dir_tok).ok_or_else(|| Error::Mermaid {
                line: Some(sl.line_no),
                message: format!("unknown direction `{dir_tok}`"),
            })?;
            continue;
        }

        if let Some(directive) = try_parse_style_directive(trimmed, sl.line_no)? {
            match directive {
                StyleDirective::ClassDef(name, props) => {
                    er.class_defs.entry(name).or_default().merge_from(&props);
                }
                StyleDirective::ClassAssign { ids, classes } => {
                    for id in ids {
                        let idx = ensure_er_entity(&mut er, &id, None, sl.line_no)?;
                        for cls in &classes {
                            if !er.entities[idx].classes.contains(cls) {
                                er.entities[idx].classes.push(cls.clone());
                            }
                        }
                    }
                }
                StyleDirective::NodeStyle { ids, props } => {
                    for id in ids {
                        let idx = ensure_er_entity(&mut er, &id, None, sl.line_no)?;
                        er.entities[idx].inline_style.merge_from(&props);
                    }
                }
            }
            continue;
        }

        if let Some(header) = trimmed.strip_suffix('{') {
            let (id_part, display_opt) = parse_entity_header(header, sl.line_no)?;
            check_nesting_diagram("mermaid", Some(sl.line_no), 1, "Mermaid ER block")?;
            let idx = ensure_er_entity(&mut er, id_part, display_opt, sl.line_no)?;
            open_entity = Some((idx, sl.line_no));
            continue;
        }

        if let Some(rel) = try_parse_er_relation(trimmed) {
            let from = ensure_er_entity(&mut er, rel.left_ent, None, sl.line_no)?;
            let to = ensure_er_entity(&mut er, rel.right_ent, None, sl.line_no)?;
            charge_edges_diagram("mermaid", Some(sl.line_no), 1, "Mermaid relation")?;
            er.relations.push(ErRelation {
                from,
                to,
                left_marker: rel.left_marker,
                right_marker: rel.right_marker,
                dashed: rel.dashed,
                label: rel.label,
            });
            continue;
        }

        if trimmed.contains('[') && trimmed.ends_with(']') && !trimmed.contains(char::is_whitespace)
        {
            let (id_part, display_opt) = parse_entity_header(trimmed, sl.line_no)?;
            ensure_er_entity(&mut er, id_part, display_opt, sl.line_no)?;
            continue;
        }

        if !trimmed.contains(char::is_whitespace) {
            ensure_er_entity(&mut er, trimmed, None, sl.line_no)?;
            continue;
        }

        return Err(Error::Mermaid {
            line: Some(sl.line_no),
            message: format!("invalid erDiagram statement `{trimmed}`"),
        });
    }

    if let Some((_, open_line)) = open_entity {
        return Err(Error::Mermaid {
            line: Some(open_line),
            message: "unclosed entity block (missing `}`)".to_string(),
        });
    }

    Ok(er)
}

pub(crate) fn render(
    chart: &MermaidChart,
    theme_name: &str,
    fm_title: Option<&str>,
    lines: &[SourceLine],
) -> Result<(Canvas, f32, f32)> {
    let mut er = parse_er_diagram(lines)?;
    if er.entities.is_empty() {
        return Err(Error::Mermaid {
            line: lines.first().map(|l| l.line_no),
            message: "erDiagram has no entities".to_string(),
        });
    }
    er.title = fm_title.map(str::to_string);
    let (theme, palette) = chart.resolve_theme_and_palette(theme_name);
    let font_family = chart.resolved_font_family(&theme);
    let ctx = chart.diagram_context(&theme, &palette, &font_family);
    diag_er::render(&ctx, &er)
}

#[cfg(test)]
mod tests {
    use super::super::preprocess::preprocess;
    use super::*;

    #[test]
    fn renders_crows_foot_aliases_attributes_and_badges() {
        let src = r#"
erDiagram
    CUSTOMER["Customer"] {
        uuid id PK
        varchar email UK "unique login"
    }
    ORDER {
        uuid id PK
        uuid customer_id FK
    }
    ORDER_ITEM {
        uuid order_id PK,FK
        int qty
    }
    TAG {
        string label
    }
    CUSTOMER ||--o{ ORDER : places
    ORDER one or more to zero or more TAG : tagged
    ORDER }|..|{ ORDER_ITEM : "contains"
"#;
        let prep = preprocess(src).unwrap();
        let chart = MermaidChart::new(src);
        let (canvas, w, h) = render(&chart, "light", prep.title.as_deref(), &prep.lines).unwrap();
        let svg = canvas.svg().unwrap();
        assert!(svg.starts_with("<svg") && w > 100.0 && h > 100.0);
        assert!(svg.contains("Customer"));
        assert!(svg.contains("unique login"));
        assert!(svg.contains("PK, FK"));
        assert!(svg.contains("fill=\"none\""));
    }

    #[test]
    fn reports_line_numbered_errors_in_er_diagram() {
        let unclosed = preprocess("erDiagram\n  USER {\n    int id PK")
            .unwrap()
            .lines;
        let err = parse_er_diagram(&unclosed).unwrap_err().to_string();
        assert!(err.contains("line 2"), "{err}");

        let bad_attr = preprocess("erDiagram\n  USER {\n    onlyone\n  }")
            .unwrap()
            .lines;
        let err = parse_er_diagram(&bad_attr).unwrap_err().to_string();
        assert!(err.contains("line 3"), "{err}");
    }
}
