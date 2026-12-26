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

//! Mermaid `architecture-beta` / `architecture` parser delegating layout &
//! rendering to [`diagram::architecture`].

use std::collections::{HashMap, HashSet};

use super::super::canvas::Canvas;
use super::super::diagram::architecture as diag_arch;
pub(crate) use super::super::diagram::architecture::{
    ArchGroup, ArchJunction, ArchService, ArchTarget, ArchitectureOptions, ParsedArchitecture,
    PortSide, ResolvedEdge,
};
use super::super::error::{Error, Result};
use super::super::limits::{charge_edges_diagram, charge_nodes_diagram, check_nesting_diagram};
use super::MermaidChart;
use super::draw::{EdgeMarker, EdgeStroke};
use super::preprocess::{MermaidInitConfig, SourceLine};
use super::style::unquote_text;

struct RawEdge {
    line_no: usize,
    lhs_id: String,
    lhs_group_mod: bool,
    lhs_side: PortSide,
    rhs_part_a: String,
    rhs_a_group_mod: bool,
    rhs_part_b: String,
    rhs_b_group_mod: bool,
    stroke: EdgeStroke,
    start_marker: EdgeMarker,
    end_marker: EdgeMarker,
    label: Option<String>,
}

fn split_semicolons(line: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut in_quotes = false;
    let mut escaped = false;
    let mut depth = 0usize;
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
        match ch {
            '"' => in_quotes = true,
            '[' | '(' | '{' => depth += 1,
            ']' | ')' | '}' => depth = depth.saturating_sub(1),
            ';' if depth == 0 => {
                let piece = line[start..i].trim();
                if !piece.is_empty() {
                    out.push(piece);
                }
                start = i + 1;
            }
            _ => {}
        }
    }
    let tail = line[start..].trim();
    if !tail.is_empty() {
        out.push(tail);
    }
    out
}

fn read_balanced(s: &str, open: char, close: char, line_no: usize) -> Result<(String, &str)> {
    let mut depth = 0usize;
    let mut in_quotes = false;
    let mut escaped = false;
    let open_len = open.len_utf8();
    for (idx, ch) in s.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if in_quotes {
            if ch == '\\' {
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
        if ch == open {
            depth += 1;
        } else if ch == close {
            depth -= 1;
            if depth == 0 {
                let inner = unquote_text(s[open_len..idx].trim());
                return Ok((inner, &s[idx + close.len_utf8()..]));
            }
        }
    }
    Err(Error::Mermaid {
        line: Some(line_no),
        message: format!("unclosed `{open}` delimiter near `{s}`"),
    })
}

struct ParsedDecl {
    id: String,
    icon: Option<String>,
    title: Option<String>,
    parent_id: Option<String>,
}

fn parse_decl_body(
    rest: &str,
    kw: &str,
    allow_icon_title: bool,
    line_no: usize,
) -> Result<ParsedDecl> {
    let mut s = rest.trim_start();
    let id_end = s
        .find(|c: char| c.is_whitespace() || matches!(c, '(' | '[' | '{'))
        .unwrap_or(s.len());
    let id = &s[..id_end];
    if id.is_empty() {
        return Err(Error::Mermaid {
            line: Some(line_no),
            message: format!("expected identifier after `{kw}`"),
        });
    }
    let id = id.to_string();
    s = s[id_end..].trim_start();

    let mut icon = None;
    let mut title = None;

    if allow_icon_title {
        for _ in 0..2 {
            if s.starts_with('(') {
                if icon.is_some() {
                    return Err(Error::Mermaid {
                        line: Some(line_no),
                        message: format!("duplicate `(...)` icon on `{kw} {id}`"),
                    });
                }
                let (val, after) = read_balanced(s, '(', ')', line_no)?;
                icon = Some(val);
                s = after.trim_start();
            } else if s.starts_with('[') {
                if title.is_some() {
                    return Err(Error::Mermaid {
                        line: Some(line_no),
                        message: format!("duplicate `[...]` title on `{kw} {id}`"),
                    });
                }
                let (val, after) = read_balanced(s, '[', ']', line_no)?;
                title = Some(val);
                s = after.trim_start();
            } else {
                break;
            }
        }
    }

    let mut parent_id = None;
    if !s.is_empty() {
        if let Some(after_in) = s.strip_prefix("in")
            && after_in.starts_with(char::is_whitespace)
        {
            let p = after_in.trim();
            if p.is_empty() || p.contains(char::is_whitespace) {
                return Err(Error::Mermaid {
                    line: Some(line_no),
                    message: format!("expected single group identifier after `in` for `{kw} {id}`"),
                });
            }
            parent_id = Some(p.to_string());
        } else {
            return Err(Error::Mermaid {
                line: Some(line_no),
                message: format!("unexpected trailing `{s}` in `{kw} {id}`"),
            });
        }
    }

    Ok(ParsedDecl {
        id,
        icon,
        title,
        parent_id,
    })
}

fn find_arrow_op(stmt: &str) -> Option<(usize, usize, EdgeStroke, EdgeMarker, EdgeMarker)> {
    // Ordered longest-first so `<-->` wins over `--`, `<-.->` over `-.->`, etc.
    const OPS: &[(&str, EdgeStroke, EdgeMarker, EdgeMarker)] = &[
        (
            "<-.->",
            EdgeStroke::Dotted,
            EdgeMarker::Arrow,
            EdgeMarker::Arrow,
        ),
        (
            "<-.-",
            EdgeStroke::Dotted,
            EdgeMarker::Arrow,
            EdgeMarker::None,
        ),
        (
            "-.->",
            EdgeStroke::Dotted,
            EdgeMarker::None,
            EdgeMarker::Arrow,
        ),
        (
            "-.-",
            EdgeStroke::Dotted,
            EdgeMarker::None,
            EdgeMarker::None,
        ),
        (
            "<-->",
            EdgeStroke::Solid,
            EdgeMarker::Arrow,
            EdgeMarker::Arrow,
        ),
        (
            "<--",
            EdgeStroke::Solid,
            EdgeMarker::Arrow,
            EdgeMarker::None,
        ),
        (
            "-->",
            EdgeStroke::Solid,
            EdgeMarker::None,
            EdgeMarker::Arrow,
        ),
        ("---", EdgeStroke::Solid, EdgeMarker::None, EdgeMarker::None),
        ("--", EdgeStroke::Solid, EdgeMarker::None, EdgeMarker::None),
    ];

    let mut in_quotes = false;
    let mut escaped = false;
    let mut brace = 0usize;
    for (i, ch) in stmt.char_indices() {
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
        if ch == '{' {
            brace += 1;
            continue;
        }
        if ch == '}' {
            brace = brace.saturating_sub(1);
            continue;
        }
        if brace == 0 {
            let tail = &stmt[i..];
            for &(op, stroke, start_m, end_m) in OPS {
                if tail.starts_with(op) {
                    // Require `--` / `---` not be embedded inside a hyphenated id like `my-service:R`.
                    if matches!(op, "--" | "---") {
                        let prev_ok = i == 0 || stmt[..i].ends_with(char::is_whitespace);
                        let next_ok = i + op.len() >= stmt.len()
                            || stmt[i + op.len()..].starts_with(char::is_whitespace);
                        if !prev_ok && !next_ok {
                            continue;
                        }
                    }
                    return Some((i, i + op.len(), stroke, start_m, end_m));
                }
            }
        }
    }
    None
}

fn strip_group_modifier(raw: &str, line_no: usize) -> Result<(String, bool)> {
    let s = raw.trim();
    if let Some(open) = s.find('{') {
        if !s.ends_with('}') {
            return Err(Error::Mermaid {
                line: Some(line_no),
                message: format!("malformed modifier in `{s}`"),
            });
        }
        let modifier = s[open + 1..s.len() - 1].trim();
        if !modifier.eq_ignore_ascii_case("group") {
            return Err(Error::Mermaid {
                line: Some(line_no),
                message: format!("unknown port modifier `{{{modifier}}}` (expected `{{group}}`)"),
            });
        }
        Ok((s[..open].trim().to_string(), true))
    } else {
        Ok((s.to_string(), false))
    }
}

fn split_optional_label(raw: &str, line_no: usize) -> Result<(String, Option<String>)> {
    let mut s = raw.trim();
    let mut label = None;
    if let Some(rest) = s.strip_prefix('|') {
        let Some(end_pipe) = rest.find('|') else {
            return Err(Error::Mermaid {
                line: Some(line_no),
                message: "unclosed `|...|` edge label".to_string(),
            });
        };
        let txt = unquote_text(rest[..end_pipe].trim());
        if !txt.is_empty() {
            label = Some(txt);
        }
        s = rest[end_pipe + 1..].trim();
    }
    // Trailing `: <label>` when there are two colons (e.g. `L:gateway: HTTPS`).
    if let Some(first_c) = s.find(':')
        && let Some(rel_second) = s[first_c + 1..].find(':')
    {
        let split_at = first_c + 1 + rel_second;
        let lbl = unquote_text(s[split_at + 1..].trim());
        if !lbl.is_empty() && label.is_none() {
            label = Some(lbl);
        }
        s = s[..split_at].trim();
    }
    Ok((s.to_string(), label))
}

fn resolve_target_with_modifier(
    id: &str,
    group_mod: bool,
    targets: &HashMap<String, ArchTarget>,
    services: &[ArchService],
    junctions: &[ArchJunction],
    line_no: usize,
) -> Result<ArchTarget> {
    let Some(&target) = targets.get(id) else {
        return Err(Error::Mermaid {
            line: Some(line_no),
            message: format!("unknown architecture node or group `{id}`"),
        });
    };
    if !group_mod {
        return Ok(target);
    }
    match target {
        ArchTarget::Group(g) => Ok(ArchTarget::Group(g)),
        ArchTarget::Service(sidx) => {
            let p = services[sidx].parent;
            if p == 0 {
                return Err(Error::Mermaid {
                    line: Some(line_no),
                    message: format!(
                        "`{id}{{group}}` requires service `{id}` to belong to a `group`"
                    ),
                });
            }
            Ok(ArchTarget::Group(p))
        }
        ArchTarget::Junction(jidx) => {
            let p = junctions[jidx].parent;
            if p == 0 {
                return Err(Error::Mermaid {
                    line: Some(line_no),
                    message: format!(
                        "`{id}{{group}}` requires junction `{id}` to belong to a `group`"
                    ),
                });
            }
            Ok(ArchTarget::Group(p))
        }
    }
}

fn parse_architecture(lines: &[SourceLine]) -> Result<ParsedArchitecture> {
    let mut title: Option<String> = None;
    let mut groups = vec![ArchGroup {
        id: "__root__".to_string(),
        icon: None,
        title: String::new(),
        parent: 0,
        line_no: 0,
        children: Vec::new(),
    }];
    let mut group_parent_ids: Vec<Option<(String, usize)>> = vec![None];
    let mut services: Vec<ArchService> = Vec::new();
    let mut service_parent_ids: Vec<Option<(String, usize)>> = Vec::new();
    let mut junctions: Vec<ArchJunction> = Vec::new();
    let mut junction_parent_ids: Vec<Option<(String, usize)>> = Vec::new();
    let mut targets: HashMap<String, ArchTarget> = HashMap::new();
    let mut raw_edges: Vec<RawEdge> = Vec::new();

    for sl in lines {
        let trimmed = sl.text.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(after) = trimmed.strip_prefix("title")
            && (after.is_empty()
                || after.starts_with(char::is_whitespace)
                || after.starts_with(':'))
        {
            let t = unquote_text(after.trim_start_matches(':').trim());
            if !t.is_empty() {
                title = Some(t);
            }
            continue;
        }

        for stmt in split_semicolons(trimmed) {
            if let Some(after) = stmt.strip_prefix("group")
                && after.starts_with(char::is_whitespace)
            {
                let decl = parse_decl_body(after, "group", true, sl.line_no)?;
                if targets.contains_key(&decl.id) {
                    return Err(Error::Mermaid {
                        line: Some(sl.line_no),
                        message: format!("duplicate architecture identifier `{}`", decl.id),
                    });
                }
                charge_nodes_diagram("mermaid", Some(sl.line_no), 1, "Mermaid architecture item")?;
                let gidx = groups.len();
                let target = ArchTarget::Group(gidx);
                targets.insert(decl.id.clone(), target);
                groups.push(ArchGroup {
                    title: decl.title.unwrap_or_else(|| decl.id.clone()),
                    id: decl.id,
                    icon: decl.icon,
                    parent: 0,
                    line_no: sl.line_no,
                    children: Vec::new(),
                });
                group_parent_ids.push(decl.parent_id.map(|p| (p, sl.line_no)));
                continue;
            }

            if let Some(after) = stmt.strip_prefix("service")
                && after.starts_with(char::is_whitespace)
            {
                let decl = parse_decl_body(after, "service", true, sl.line_no)?;
                if targets.contains_key(&decl.id) {
                    return Err(Error::Mermaid {
                        line: Some(sl.line_no),
                        message: format!("duplicate architecture identifier `{}`", decl.id),
                    });
                }
                charge_nodes_diagram("mermaid", Some(sl.line_no), 1, "Mermaid architecture item")?;
                let sidx = services.len();
                targets.insert(decl.id.clone(), ArchTarget::Service(sidx));
                services.push(ArchService {
                    title: decl.title.unwrap_or_else(|| decl.id.clone()),
                    icon: decl.icon.unwrap_or_else(|| "server".to_string()),
                    parent: 0,
                });
                service_parent_ids.push(decl.parent_id.map(|p| (p, sl.line_no)));
                continue;
            }

            if let Some(after) = stmt.strip_prefix("junction")
                && after.starts_with(char::is_whitespace)
            {
                let decl = parse_decl_body(after, "junction", false, sl.line_no)?;
                if targets.contains_key(&decl.id) {
                    return Err(Error::Mermaid {
                        line: Some(sl.line_no),
                        message: format!("duplicate architecture identifier `{}`", decl.id),
                    });
                }
                charge_nodes_diagram("mermaid", Some(sl.line_no), 1, "Mermaid architecture item")?;
                let jidx = junctions.len();
                targets.insert(decl.id.clone(), ArchTarget::Junction(jidx));
                junctions.push(ArchJunction { parent: 0 });
                junction_parent_ids.push(decl.parent_id.map(|p| (p, sl.line_no)));
                continue;
            }

            if let Some((op_start, op_end, stroke, start_marker, end_marker)) = find_arrow_op(stmt)
            {
                let lhs_raw = stmt[..op_start].trim();
                let (rhs_clean, label) = split_optional_label(&stmt[op_end..], sl.line_no)?;
                let Some((lhs_head, lhs_side_raw)) = lhs_raw.split_once(':') else {
                    return Err(Error::Mermaid {
                        line: Some(sl.line_no),
                        message: format!(
                            "architecture edge left endpoint `{lhs_raw}` must specify `:L`, `:R`, `:T`, or `:B`"
                        ),
                    });
                };
                let (lhs_id, lhs_group_mod) = strip_group_modifier(lhs_head, sl.line_no)?;
                if lhs_id.is_empty() {
                    return Err(Error::Mermaid {
                        line: Some(sl.line_no),
                        message: format!("missing left endpoint identifier in edge `{stmt}`"),
                    });
                }
                let Some(lhs_side) = PortSide::parse(lhs_side_raw) else {
                    return Err(Error::Mermaid {
                        line: Some(sl.line_no),
                        message: format!(
                            "invalid port side `{}` on `{lhs_id}` (expected L, R, T, or B)",
                            lhs_side_raw.trim()
                        ),
                    });
                };

                let Some((rhs_a_raw, rhs_b_raw)) = rhs_clean.split_once(':') else {
                    return Err(Error::Mermaid {
                        line: Some(sl.line_no),
                        message: format!(
                            "architecture edge right endpoint `{rhs_clean}` must specify `L:`, `R:`, `T:`, or `B:`"
                        ),
                    });
                };
                let (rhs_part_a, rhs_a_group_mod) = strip_group_modifier(rhs_a_raw, sl.line_no)?;
                let (rhs_part_b, rhs_b_group_mod) = strip_group_modifier(rhs_b_raw, sl.line_no)?;
                charge_edges_diagram("mermaid", Some(sl.line_no), 1, "Mermaid architecture edge")?;
                raw_edges.push(RawEdge {
                    line_no: sl.line_no,
                    lhs_id,
                    lhs_group_mod,
                    lhs_side,
                    rhs_part_a,
                    rhs_a_group_mod,
                    rhs_part_b,
                    rhs_b_group_mod,
                    stroke,
                    start_marker,
                    end_marker,
                    label,
                });
                continue;
            }

            return Err(Error::Mermaid {
                line: Some(sl.line_no),
                message: format!("unrecognized architecture-beta statement `{stmt}`"),
            });
        }
    }

    if groups.len() == 1 && services.is_empty() && junctions.is_empty() {
        return Err(Error::Mermaid {
            line: lines.first().map(|l| l.line_no),
            message: "architecture-beta diagram has no services or groups".to_string(),
        });
    }

    let resolve_parent = |parent_spec: Option<&(String, usize)>| -> Result<usize> {
        let Some((pid, line_no)) = parent_spec else {
            return Ok(0);
        };
        match targets.get(pid) {
            Some(ArchTarget::Group(gidx)) => Ok(*gidx),
            Some(_) => Err(Error::Mermaid {
                line: Some(*line_no),
                message: format!("`in {pid}` must reference a declared `group`"),
            }),
            None => Err(Error::Mermaid {
                line: Some(*line_no),
                message: format!("unknown parent group `{pid}` in `in {pid}`"),
            }),
        }
    };

    for gidx in 1..groups.len() {
        let p = resolve_parent(group_parent_ids[gidx].as_ref())?;
        groups[gidx].parent = p;
    }
    // Check group containment cycles (`group a in b`, `group b in a`, or self-parent).
    let mut group_depths = vec![0usize; groups.len()];
    for gidx in 1..groups.len() {
        let mut seen = HashSet::new();
        let mut cur = gidx;
        while cur != 0 {
            if !seen.insert(cur) {
                return Err(Error::Mermaid {
                    line: Some(groups[gidx].line_no),
                    message: format!("cyclic group nesting involving `{}`", groups[gidx].id),
                });
            }
            cur = groups[cur].parent;
        }
        let depth = seen.len();
        group_depths[gidx] = depth;
        check_nesting_diagram(
            "mermaid",
            Some(groups[gidx].line_no),
            depth,
            "Mermaid architecture group",
        )?;
    }
    for sidx in 0..services.len() {
        let p = resolve_parent(service_parent_ids[sidx].as_ref())?;
        services[sidx].parent = p;
        if p != 0 {
            let line_no = service_parent_ids[sidx].as_ref().map(|&(_, l)| l);
            check_nesting_diagram(
                "mermaid",
                line_no,
                group_depths[p],
                "Mermaid architecture group",
            )?;
        }
    }
    for jidx in 0..junctions.len() {
        let p = resolve_parent(junction_parent_ids[jidx].as_ref())?;
        junctions[jidx].parent = p;
        if p != 0 {
            let line_no = junction_parent_ids[jidx].as_ref().map(|&(_, l)| l);
            check_nesting_diagram(
                "mermaid",
                line_no,
                group_depths[p],
                "Mermaid architecture group",
            )?;
        }
    }

    // Build ordered children lists matching declaration order: groups, services, junctions.
    for gidx in 1..groups.len() {
        let p = groups[gidx].parent;
        groups[p].children.push(ArchTarget::Group(gidx));
    }
    for (sidx, svc) in services.iter().enumerate() {
        groups[svc.parent].children.push(ArchTarget::Service(sidx));
    }
    for (jidx, junc) in junctions.iter().enumerate() {
        groups[junc.parent]
            .children
            .push(ArchTarget::Junction(jidx));
    }

    let mut edges = Vec::with_capacity(raw_edges.len());
    for re in raw_edges {
        let from = resolve_target_with_modifier(
            &re.lhs_id,
            re.lhs_group_mod,
            &targets,
            &services,
            &junctions,
            re.line_no,
        )?;

        // Official syntax: `SIDE:rhsId{group}?`. Also support `rhsId{group}?:SIDE` when unambiguous.
        let side_a = (!re.rhs_a_group_mod)
            .then(|| PortSide::parse(&re.rhs_part_a))
            .flatten();
        let side_b = (!re.rhs_b_group_mod)
            .then(|| PortSide::parse(&re.rhs_part_b))
            .flatten();
        let (rhs_id, rhs_group_mod, to_side) = if let Some(s) = side_a
            && targets.contains_key(&re.rhs_part_b)
        {
            (re.rhs_part_b, re.rhs_b_group_mod, s)
        } else if let Some(s) = side_b
            && targets.contains_key(&re.rhs_part_a)
        {
            (re.rhs_part_a, re.rhs_a_group_mod, s)
        } else if side_a.is_some() {
            return Err(Error::Mermaid {
                line: Some(re.line_no),
                message: format!("unknown architecture node or group `{}`", re.rhs_part_b),
            });
        } else if side_b.is_some() {
            return Err(Error::Mermaid {
                line: Some(re.line_no),
                message: format!("unknown architecture node or group `{}`", re.rhs_part_a),
            });
        } else {
            return Err(Error::Mermaid {
                line: Some(re.line_no),
                message: format!(
                    "invalid port side in `{}:{}` (expected L, R, T, or B)",
                    re.rhs_part_a, re.rhs_part_b
                ),
            });
        };

        let to = resolve_target_with_modifier(
            &rhs_id,
            rhs_group_mod,
            &targets,
            &services,
            &junctions,
            re.line_no,
        )?;

        edges.push(ResolvedEdge {
            from,
            from_side: re.lhs_side,
            to,
            to_side,
            stroke: re.stroke,
            start_marker: re.start_marker,
            end_marker: re.end_marker,
            label: re.label,
        });
    }

    Ok(ParsedArchitecture {
        title,
        groups,
        services,
        junctions,
        edges,
    })
}

/// Renders a Mermaid `architecture-beta` / `architecture` diagram into pure SVG.
pub(crate) fn render(
    chart: &MermaidChart,
    effective_theme: &str,
    fm_title: Option<&str>,
    init_cfg: &MermaidInitConfig,
    lines: &[SourceLine],
) -> Result<(Canvas, f32, f32)> {
    let mut parsed = parse_architecture(lines)?;
    if parsed.title.is_none() {
        parsed.title = fm_title.map(str::to_string);
    }
    let (theme, palette) = chart.resolve_theme_and_palette(effective_theme);
    let font_family = chart.resolved_font_family(&theme);
    let ctx = chart.diagram_context(&theme, &palette, &font_family);
    let options = ArchitectureOptions {
        font_size: init_cfg.font_size,
    };
    diag_arch::render(&ctx, &parsed, &options)
}
