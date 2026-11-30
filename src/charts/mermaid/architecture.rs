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

//! Pure-SVG Mermaid `architecture-beta` / `architecture` diagram parser,
//! hierarchical constraint-grid layout engine, built-in vector infrastructure
//! icons, and 4-side (`L`/`R`/`T`/`B`) orthogonal port router.

use std::collections::{HashMap, HashSet, VecDeque};

use super::super::canvas::Canvas;
use super::super::color::Color;
use super::super::component::{Circle, Line, Polygon, RawPath, Rect};
use super::super::error::{Error, Result};
use super::super::util::{Point, write_float};
use super::MermaidChart;
use super::block::{GridCellPlacement, pack_row_major};
use super::draw::{
    EdgeMarker, EdgeStroke, build_orthogonal_edge_path, draw_edge_label, draw_edge_marker,
};
use super::preprocess::{MermaidInitConfig, SourceLine};
use super::style::{
    EDGE_STROKE_WIDTH, MermaidPalette, SUBGRAPH_RADIUS, SUBGRAPH_STROKE_WIDTH,
    ensure_readable_text, mix_color, unquote_text,
};
use super::text::{FormattedText, draw_multiline_text, format_and_measure};

const ICON_SIZE: f32 = 52.0;
const ICON_RADIUS: f32 = 11.0;
const LABEL_GAP: f32 = 6.0;
const PORT_STEP: f32 = 10.0;
const JUNCTION_R: f32 = 4.2;
const COL_GAP: f32 = 64.0;
const ROW_GAP: f32 = 52.0;
const GROUP_PAD: f32 = 22.0;
const GROUP_HEADER_H: f32 = 30.0;
const OUTER_PAD: f32 = 16.0;
const STUB_LEN: f32 = 18.0;
const ORTHO_RADIUS: f32 = 6.0;

// ── AST & Validation ───────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum PortSide {
    Left,
    Right,
    Top,
    Bottom,
}

impl PortSide {
    fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_uppercase().as_str() {
            "L" => Some(Self::Left),
            "R" => Some(Self::Right),
            "T" => Some(Self::Top),
            "B" => Some(Self::Bottom),
            _ => None,
        }
    }

    fn unit_normal(self) -> (f32, f32) {
        match self {
            Self::Left => (-1.0, 0.0),
            Self::Right => (1.0, 0.0),
            Self::Top => (0.0, -1.0),
            Self::Bottom => (0.0, 1.0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum ArchTarget {
    Group(usize),   // index into `groups` (0 is virtual root, user groups start at 1)
    Service(usize), // index into `services`
    Junction(usize),
}

#[derive(Clone, Debug)]
struct ArchGroup {
    id: String,
    icon: Option<String>,
    title: String,
    parent: usize, // group index; 0 = root
    line_no: usize,
    children: Vec<ArchTarget>,
}

#[derive(Clone, Debug)]
struct ArchService {
    icon: String,
    title: String,
    parent: usize, // group index; 0 = root
}

#[derive(Clone, Debug)]
struct ArchJunction {
    parent: usize, // group index; 0 = root
}

#[derive(Clone, Debug)]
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

#[derive(Clone, Debug)]
struct ResolvedEdge {
    from: ArchTarget,
    from_side: PortSide,
    to: ArchTarget,
    to_side: PortSide,
    stroke: EdgeStroke,
    start_marker: EdgeMarker,
    end_marker: EdgeMarker,
    label: Option<String>,
}

struct ParsedArchitecture {
    title: Option<String>,
    groups: Vec<ArchGroup>, // index 0 is virtual root
    services: Vec<ArchService>,
    junctions: Vec<ArchJunction>,
    edges: Vec<ResolvedEdge>,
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
    }
    for sidx in 0..services.len() {
        services[sidx].parent = resolve_parent(service_parent_ids[sidx].as_ref())?;
    }
    for jidx in 0..junctions.len() {
        junctions[jidx].parent = resolve_parent(junction_parent_ids[jidx].as_ref())?;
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

// ── Hierarchical Constraint Grid Layout ────────────────────────────────────────

#[derive(Clone, Copy, Default, Debug)]
struct RectF {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

#[derive(Clone, Debug)]
struct ScopeLayoutPlan {
    grid_cols: usize,
    grid_rows: usize,
    child_pos: Vec<(usize, usize)>, // (gx, gy) per child in `groups[g].children`
    child_span: Vec<(usize, usize)>, // (col_span, row_span)
    col_widths: Vec<f32>,
    row_heights: Vec<f32>,
    nat_w: f32,
    nat_h: f32,
}

fn target_parent(parsed: &ParsedArchitecture, target: ArchTarget) -> usize {
    match target {
        ArchTarget::Group(g) => parsed.groups[g].parent,
        ArchTarget::Service(s) => parsed.services[s].parent,
        ArchTarget::Junction(j) => parsed.junctions[j].parent,
    }
}

fn ancestor_chain(parsed: &ParsedArchitecture, target: ArchTarget) -> Vec<usize> {
    let mut chain = Vec::new();
    let mut p = target_parent(parsed, target);
    loop {
        chain.push(p);
        if p == 0 {
            break;
        }
        p = parsed.groups[p].parent;
    }
    chain.reverse();
    chain
}

/// Returns `(lca_group, child_of_lca_for_from, child_of_lca_for_to)` when `a` and `b`
/// do not enclose one another.
fn lca_children(
    parsed: &ParsedArchitecture,
    a: ArchTarget,
    b: ArchTarget,
) -> Option<(usize, ArchTarget, ArchTarget)> {
    if a == b {
        return None;
    }
    let mut path_a = ancestor_chain(parsed, a);
    let mut path_b = ancestor_chain(parsed, b);
    // Append the item itself as step when it is a group so nesting is handled cleanly.
    if let ArchTarget::Group(g) = a {
        path_a.push(g);
    }
    if let ArchTarget::Group(g) = b {
        path_b.push(g);
    }

    // Walk shared prefix of group ancestors.
    let mut common = 0usize;
    while common + 1 < path_a.len()
        && common + 1 < path_b.len()
        && path_a[common + 1] == path_b[common + 1]
    {
        common += 1;
    }
    let lca = path_a[common];
    let child_target = |t: ArchTarget, path: &[usize]| -> Option<ArchTarget> {
        if common + 1 < path.len() {
            Some(ArchTarget::Group(path[common + 1]))
        } else if target_parent(parsed, t) == lca {
            Some(t)
        } else {
            // One endpoint is the `lca` group itself while the other is inside it.
            None
        }
    };
    let ca = child_target(a, &path_a)?;
    let cb = child_target(b, &path_b)?;
    (ca != cb).then_some((lca, ca, cb))
}

fn port_grid_delta(from_side: PortSide, to_side: PortSide) -> (i32, i32, bool) {
    match (from_side, to_side) {
        (PortSide::Right, PortSide::Left) => (1, 0, true),
        (PortSide::Left, PortSide::Right) => (-1, 0, true),
        (PortSide::Bottom, PortSide::Top) => (0, 1, true),
        (PortSide::Top, PortSide::Bottom) => (0, -1, true),
        (PortSide::Right, PortSide::Top) => (1, 1, false),
        (PortSide::Right, PortSide::Bottom) => (1, -1, false),
        (PortSide::Left, PortSide::Top) => (-1, 1, false),
        (PortSide::Left, PortSide::Bottom) => (-1, -1, false),
        (PortSide::Bottom, PortSide::Left) => (1, 1, false),
        (PortSide::Bottom, PortSide::Right) => (-1, 1, false),
        (PortSide::Top, PortSide::Left) => (1, -1, false),
        (PortSide::Top, PortSide::Right) => (-1, -1, false),
        (PortSide::Right, PortSide::Right) | (PortSide::Left, PortSide::Left) => (0, 1, false),
        (PortSide::Top, PortSide::Top) | (PortSide::Bottom, PortSide::Bottom) => (1, 0, false),
    }
}

/// Computes local grid cell `(lx, ly)` of descendant `desc` inside ancestor `child`.
fn local_cell_within(
    parsed: &ParsedArchitecture,
    ancestor_child: ArchTarget,
    desc: ArchTarget,
    scope_plans: &[Option<ScopeLayoutPlan>],
) -> (usize, usize) {
    if ancestor_child == desc {
        return (0, 0);
    }
    let ArchTarget::Group(root_g) = ancestor_child else {
        return (0, 0);
    };
    let mut cur = desc;
    let mut lx = 0usize;
    let mut ly = 0usize;
    while cur != ArchTarget::Group(root_g) {
        let p = target_parent(parsed, cur);
        if let Some(plan) = scope_plans[p].as_ref()
            && let Some(cidx) = parsed.groups[p].children.iter().position(|&c| c == cur)
        {
            lx += plan.child_pos[cidx].0;
            ly += plan.child_pos[cidx].1;
        }
        cur = ArchTarget::Group(p);
        if p == 0 {
            break;
        }
    }
    (lx, ly)
}

fn solve_scope_recursive(
    gidx: usize,
    parsed: &ParsedArchitecture,
    svc_sizes: &[(f32, f32)],
    group_titles: &[Option<FormattedText>],
    scope_plans: &mut [Option<ScopeLayoutPlan>],
) -> (f32, f32) {
    let children = &parsed.groups[gidx].children;
    let n = children.len();

    // Recurse into child groups first so their internal grids & local offsets are known.
    let mut child_sizes: Vec<(f32, f32)> = Vec::with_capacity(n);
    let mut child_span: Vec<(usize, usize)> = Vec::with_capacity(n);
    for &ch in children {
        match ch {
            ArchTarget::Group(cg) => {
                let sz = solve_scope_recursive(cg, parsed, svc_sizes, group_titles, scope_plans);
                child_sizes.push(sz);
                let cp = scope_plans[cg].as_ref().unwrap();
                child_span.push((cp.grid_cols.max(1), cp.grid_rows.max(1)));
            }
            ArchTarget::Service(sidx) => {
                child_sizes.push(svc_sizes[sidx]);
                child_span.push((1, 1));
            }
            ArchTarget::Junction(_) => {
                child_sizes.push((JUNCTION_R * 2.0 + 4.0, JUNCTION_R * 2.0 + 4.0));
                child_span.push((1, 1));
            }
        }
    }

    if n == 0 {
        let title_w = group_titles[gidx]
            .as_ref()
            .map(|ft| ft.width + 44.0)
            .unwrap_or(100.0);
        let title_h = if gidx == 0 { 0.0 } else { GROUP_HEADER_H };
        let nat_w = if gidx == 0 { 100.0 } else { title_w.max(120.0) };
        let nat_h = if gidx == 0 {
            60.0
        } else {
            title_h + GROUP_PAD * 2.0 + 36.0
        };
        scope_plans[gidx] = Some(ScopeLayoutPlan {
            grid_cols: 1,
            grid_rows: 1,
            child_pos: Vec::new(),
            child_span: Vec::new(),
            col_widths: vec![nat_w],
            row_heights: vec![nat_h],
            nat_w,
            nat_h,
        });
        return (nat_w, nat_h);
    }

    let child_index: HashMap<ArchTarget, usize> =
        children.iter().enumerate().map(|(i, &t)| (t, i)).collect();

    // Collect lifted grid constraints `(u, v, target_offset_of_v_anchor_from_u_anchor, is_primary)`.
    // `v_pos = u_pos + local_a + (dx, dy) - local_b`
    #[derive(Clone, Copy)]
    struct EdgeConstraint {
        u: usize,
        v: usize,
        off_x: i32,
        off_y: i32,
        primary: bool,
    }
    let mut adj: Vec<Vec<EdgeConstraint>> = vec![Vec::new(); n];
    for edge in &parsed.edges {
        let Some((lca, ca, cb)) = lca_children(parsed, edge.from, edge.to) else {
            continue;
        };
        if lca != gidx {
            continue;
        }
        let Some(&ui) = child_index.get(&ca) else {
            continue;
        };
        let Some(&vi) = child_index.get(&cb) else {
            continue;
        };
        let (lax, lay) = local_cell_within(parsed, ca, edge.from, scope_plans);
        let (lbx, lby) = local_cell_within(parsed, cb, edge.to, scope_plans);
        let (dx, dy, primary) = port_grid_delta(edge.from_side, edge.to_side);
        let off_x = lax as i32 + dx - lbx as i32;
        let off_y = lay as i32 + dy - lby as i32;
        adj[ui].push(EdgeConstraint {
            u: ui,
            v: vi,
            off_x,
            off_y,
            primary,
        });
        adj[vi].push(EdgeConstraint {
            u: vi,
            v: ui,
            off_x: -off_x,
            off_y: -off_y,
            primary,
        });
    }

    // BFS connected components deterministically, placing primary axis constraints first.
    let mut raw_pos: Vec<Option<(i32, i32)>> = vec![None; n];
    let mut comp_id: Vec<usize> = vec![0; n];
    let mut comps: Vec<Vec<usize>> = Vec::new();
    for start in 0..n {
        if raw_pos[start].is_some() {
            continue;
        }
        let cid = comps.len();
        let mut comp_nodes = Vec::new();
        let mut occupied: HashSet<(i32, i32)> = HashSet::new();
        let mark_box = |occ: &mut HashSet<(i32, i32)>, gx: i32, gy: i32, span: (usize, usize)| {
            for sx in 0..span.0 as i32 {
                for sy in 0..span.1 as i32 {
                    occ.insert((gx + sx, gy + sy));
                }
            }
        };
        let box_free = |occ: &HashSet<(i32, i32)>, gx: i32, gy: i32, span: (usize, usize)| {
            for sx in 0..span.0 as i32 {
                for sy in 0..span.1 as i32 {
                    if occ.contains(&(gx + sx, gy + sy)) {
                        return false;
                    }
                }
            }
            true
        };

        raw_pos[start] = Some((0, 0));
        comp_id[start] = cid;
        comp_nodes.push(start);
        mark_box(&mut occupied, 0, 0, child_span[start]);

        let mut queue = VecDeque::new();
        queue.push_back(start);
        while let Some(u) = queue.pop_front() {
            let (ux, uy) = raw_pos[u].unwrap();
            // Process axis-aligned constraints before diagonal ones for cleaner trees.
            let mut edges_sorted = adj[u].clone();
            edges_sorted.sort_by_key(|c| (!c.primary, c.v));
            for c in edges_sorted {
                let _ = c.u;
                if raw_pos[c.v].is_some() {
                    continue;
                }
                let ideal_x = ux + c.off_x;
                let ideal_y = uy + c.off_y;
                let mut placed = None;
                let span = child_span[c.v];
                if box_free(&occupied, ideal_x, ideal_y, span) {
                    placed = Some((ideal_x, ideal_y));
                } else {
                    // Search nearby rings perpendicular to the link first.
                    let pref = if c.off_x.abs() >= c.off_y.abs() {
                        [(0, 1), (0, -1), (1, 0), (-1, 0)]
                    } else {
                        [(1, 0), (-1, 0), (0, 1), (0, -1)]
                    };
                    'ring: for radius in 1..=16_i32 {
                        for &(px, py) in &pref {
                            let cx = ideal_x + px * radius;
                            let cy = ideal_y + py * radius;
                            if box_free(&occupied, cx, cy, span) {
                                placed = Some((cx, cy));
                                break 'ring;
                            }
                        }
                    }
                }
                let pos = placed.unwrap_or((ideal_x, ideal_y + comp_nodes.len() as i32));
                raw_pos[c.v] = Some(pos);
                comp_id[c.v] = cid;
                comp_nodes.push(c.v);
                mark_box(&mut occupied, pos.0, pos.1, span);
                queue.push_back(c.v);
            }
        }
        comps.push(comp_nodes);
    }

    // Normalize each connected component to `(0, 0)` and record component cell bounds.
    struct CompBox {
        nodes: Vec<usize>,
        cols: usize,
        rows: usize,
    }
    let mut comp_boxes = Vec::with_capacity(comps.len());
    let mut local_pos: Vec<(usize, usize)> = vec![(0, 0); n];
    for comp in comps {
        let mut min_x = i32::MAX;
        let mut min_y = i32::MAX;
        let mut max_x = i32::MIN;
        let mut max_y = i32::MIN;
        for &idx in &comp {
            let (px, py) = raw_pos[idx].unwrap();
            let (sw, sh) = child_span[idx];
            min_x = min_x.min(px);
            min_y = min_y.min(py);
            max_x = max_x.max(px + sw as i32);
            max_y = max_y.max(py + sh as i32);
        }
        for &idx in &comp {
            let (px, py) = raw_pos[idx].unwrap();
            local_pos[idx] = ((px - min_x) as usize, (py - min_y) as usize);
        }
        comp_boxes.push(CompBox {
            nodes: comp,
            cols: (max_x - min_x).max(1) as usize,
            rows: (max_y - min_y).max(1) as usize,
        });
    }

    // Pack multiple disconnected components cleanly with `pack_row_major`.
    let total_comp_cols: usize = comp_boxes.iter().map(|c| c.cols).sum();
    let max_single_comp = comp_boxes.iter().map(|c| c.cols).max().unwrap_or(1);
    let pack_cols = if comp_boxes.len() <= 1 {
        max_single_comp.max(1)
    } else if comp_boxes.iter().all(|c| c.cols == 1 && c.rows == 1) {
        comp_boxes.len().clamp(1, 4)
    } else {
        total_comp_cols.min(max_single_comp.max(4))
    };
    let spans: Vec<usize> = comp_boxes.iter().map(|c| c.cols).collect();
    let (pack_rows, comp_cells): (usize, Vec<GridCellPlacement>) =
        pack_row_major(&spans, pack_cols);
    let mut row_cell_h = vec![0usize; pack_rows.max(1)];
    for (ci, pl) in comp_cells.iter().enumerate() {
        row_cell_h[pl.row] = row_cell_h[pl.row].max(comp_boxes[ci].rows);
    }
    let mut row_cell_y = vec![0usize; pack_rows.max(1)];
    let mut acc_y = 0usize;
    for r in 0..row_cell_h.len() {
        row_cell_y[r] = acc_y;
        acc_y += row_cell_h[r];
    }

    let mut child_pos = vec![(0usize, 0usize); n];
    let mut grid_cols = 1usize;
    let mut grid_rows = 1usize;
    for (ci, comp) in comp_boxes.iter().enumerate() {
        let base_x = comp_cells[ci].col;
        let base_y = row_cell_y[comp_cells[ci].row];
        for &idx in &comp.nodes {
            let gx = base_x + local_pos[idx].0;
            let gy = base_y + local_pos[idx].1;
            let (sw, sh) = child_span[idx];
            child_pos[idx] = (gx, gy);
            grid_cols = grid_cols.max(gx + sw);
            grid_rows = grid_rows.max(gy + sh);
        }
    }

    // Compute per-column widths and per-row heights respecting single-cell and spanned children.
    let mut col_widths = vec![12.0_f32; grid_cols];
    let mut row_heights = vec![12.0_f32; grid_rows];
    for idx in 0..n {
        let (gx, gy) = child_pos[idx];
        let (sw, sh) = child_span[idx];
        let (cw, ch) = child_sizes[idx];
        if sw == 1 {
            col_widths[gx] = col_widths[gx].max(cw);
        }
        if sh == 1 {
            row_heights[gy] = row_heights[gy].max(ch);
        }
    }
    for idx in 0..n {
        let (gx, gy) = child_pos[idx];
        let (sw, sh) = child_span[idx];
        let (cw, ch) = child_sizes[idx];
        if sw > 1 {
            let span_w =
                col_widths[gx..gx + sw].iter().sum::<f32>() + sw.saturating_sub(1) as f32 * COL_GAP;
            if cw > span_w {
                let extra = (cw - span_w) / sw as f32;
                for w in &mut col_widths[gx..gx + sw] {
                    *w += extra;
                }
            }
        }
        if sh > 1 {
            let span_h = row_heights[gy..gy + sh].iter().sum::<f32>()
                + sh.saturating_sub(1) as f32 * ROW_GAP;
            if ch > span_h {
                let extra = (ch - span_h) / sh as f32;
                for h in &mut row_heights[gy..gy + sh] {
                    *h += extra;
                }
            }
        }
    }

    let inner_w = col_widths.iter().sum::<f32>() + grid_cols.saturating_sub(1) as f32 * COL_GAP;
    let inner_h = row_heights.iter().sum::<f32>() + grid_rows.saturating_sub(1) as f32 * ROW_GAP;
    let title_min_w = if gidx > 0 {
        group_titles[gidx]
            .as_ref()
            .map(|ft| {
                ft.width
                    + if parsed.groups[gidx].icon.is_some() {
                        48.0
                    } else {
                        28.0
                    }
            })
            .unwrap_or(0.0)
    } else {
        0.0
    };
    let (nat_w, nat_h) = if gidx == 0 {
        (inner_w, inner_h)
    } else {
        (
            (inner_w + GROUP_PAD * 2.0).max(title_min_w),
            inner_h + GROUP_PAD * 2.0 + GROUP_HEADER_H,
        )
    };

    scope_plans[gidx] = Some(ScopeLayoutPlan {
        grid_cols,
        grid_rows,
        child_pos,
        child_span,
        col_widths,
        row_heights,
        nat_w,
        nat_h,
    });
    (nat_w, nat_h)
}

#[derive(Clone, Copy, Default)]
struct PlacedService {
    badge_x: f32,
    badge_y: f32,
    full_h: f32,
    label_w: f32,
}

#[allow(clippy::too_many_arguments)]
fn assign_rects_recursive(
    gidx: usize,
    bounds: RectF,
    parsed: &ParsedArchitecture,
    scope_plans: &[Option<ScopeLayoutPlan>],
    svc_sizes: &[(f32, f32)],
    svc_fts: &[FormattedText],
    group_rects: &mut [RectF],
    placed_svcs: &mut [PlacedService],
    junction_centers: &mut [Point],
) {
    group_rects[gidx] = bounds;
    let Some(plan) = scope_plans[gidx].as_ref() else {
        return;
    };
    let (inner_x, inner_y, inner_w, _inner_h) = if gidx == 0 {
        (bounds.x, bounds.y, bounds.w, bounds.h)
    } else {
        (
            bounds.x + GROUP_PAD,
            bounds.y + GROUP_PAD + GROUP_HEADER_H,
            (bounds.w - GROUP_PAD * 2.0).max(1.0),
            (bounds.h - GROUP_PAD * 2.0 - GROUP_HEADER_H).max(1.0),
        )
    };

    // Stretch grid columns proportionally only if group title forced extra width.
    let nat_inner_w =
        plan.col_widths.iter().sum::<f32>() + plan.grid_cols.saturating_sub(1) as f32 * COL_GAP;
    let gap_x_total = plan.grid_cols.saturating_sub(1) as f32 * COL_GAP;
    let col_scale = if inner_w > nat_inner_w && (nat_inner_w - gap_x_total) > 1.0 {
        (inner_w - gap_x_total) / (nat_inner_w - gap_x_total)
    } else {
        1.0
    };

    let mut col_xs = Vec::with_capacity(plan.grid_cols);
    let mut scaled_cw = Vec::with_capacity(plan.grid_cols);
    let mut cx = inner_x;
    for &w in &plan.col_widths {
        let sw = w * col_scale;
        col_xs.push(cx);
        scaled_cw.push(sw);
        cx += sw + COL_GAP;
    }

    let mut row_ys = Vec::with_capacity(plan.grid_rows);
    let mut cy = inner_y;
    for &h in &plan.row_heights {
        row_ys.push(cy);
        cy += h + ROW_GAP;
    }

    for (i, &child) in parsed.groups[gidx].children.iter().enumerate() {
        let (gx, gy) = plan.child_pos[i];
        let (sw, sh) = plan.child_span[i];
        let cell_x = col_xs[gx];
        let cell_y = row_ys[gy];
        let cell_w =
            scaled_cw[gx..gx + sw].iter().sum::<f32>() + sw.saturating_sub(1) as f32 * COL_GAP;
        let cell_h = plan.row_heights[gy..gy + sh].iter().sum::<f32>()
            + sh.saturating_sub(1) as f32 * ROW_GAP;

        match child {
            ArchTarget::Group(cg) => {
                let nat_gw = scope_plans[cg].as_ref().unwrap().nat_w;
                let nat_gh = scope_plans[cg].as_ref().unwrap().nat_h;
                let gw = cell_w.max(nat_gw);
                let gh = cell_h.max(nat_gh);
                assign_rects_recursive(
                    cg,
                    RectF {
                        x: cell_x + (cell_w - gw) * 0.5,
                        y: cell_y + (cell_h - gh) * 0.5,
                        w: gw,
                        h: gh,
                    },
                    parsed,
                    scope_plans,
                    svc_sizes,
                    svc_fts,
                    group_rects,
                    placed_svcs,
                    junction_centers,
                );
            }
            ArchTarget::Service(sidx) => {
                // Align top of icon badge across siblings in the same grid row so
                // horizontal `R -> L` connections stay dead level regardless of label lines.
                let (_, full_h) = svc_sizes[sidx];
                let badge_x = cell_x + (cell_w - ICON_SIZE) * 0.5;
                let badge_y = cell_y;
                placed_svcs[sidx] = PlacedService {
                    badge_x,
                    badge_y,
                    full_h,
                    label_w: svc_fts[sidx].width,
                };
            }
            ArchTarget::Junction(jidx) => {
                // Align junction center vertically with icon badge centers in the same row
                // when row holds services, otherwise vertical center of its compact cell.
                let jx = cell_x + cell_w * 0.5;
                let jy = if plan.row_heights[gy] >= ICON_SIZE {
                    cell_y + ICON_SIZE * 0.5
                } else {
                    cell_y + cell_h * 0.5
                };
                junction_centers[jidx] = Point::from((jx, jy));
            }
        }
    }
}

// ── Built-in Pure-SVG Infrastructure Icons ─────────────────────────────────────

#[derive(Clone, Copy)]
enum ArchIconKind {
    Cloud,
    Database,
    Disk,
    Internet,
    Server,
    Gateway,
    Queue,
    Cache,
    Function,
    Shield,
    Client,
    Container,
    Generic,
}

fn classify_icon(raw: &str) -> ArchIconKind {
    let lower = raw.trim().to_ascii_lowercase();
    let short = lower.rsplit(':').next().unwrap_or(lower.as_str());
    let has = |keys: &[&str]| keys.iter().any(|k| short.contains(k) || lower.contains(k));

    if has(&["cloud", "vpc", "region", "aws-vpc"]) {
        ArchIconKind::Cloud
    } else if has(&[
        "database", "db", "rds", "sql", "postgres", "mysql", "mongo", "dynamo",
    ]) {
        ArchIconKind::Database
    } else if has(&["disk", "storage", "bucket", "s3", "ebs", "volume", "blob"]) {
        ArchIconKind::Disk
    } else if has(&["internet", "globe", "web", "cdn", "dns", "world"]) {
        ArchIconKind::Internet
    } else if has(&[
        "gateway", "api", "router", "proxy", "ingress", "elb", "alb", "lb",
    ]) {
        ArchIconKind::Gateway
    } else if has(&[
        "queue", "mq", "kafka", "sqs", "sns", "pubsub", "stream", "eventbus",
    ]) {
        ArchIconKind::Queue
    } else if has(&["cache", "redis", "memcache"]) {
        ArchIconKind::Cache
    } else if has(&["function", "lambda", "serverless", "faas"]) {
        ArchIconKind::Function
    } else if has(&["shield", "auth", "waf", "firewall", "security", "iam"]) {
        ArchIconKind::Shield
    } else if has(&["client", "user", "browser", "mobile", "device", "laptop"]) {
        ArchIconKind::Client
    } else if has(&["container", "docker", "k8s", "kube", "pod", "ecs", "eks"]) {
        ArchIconKind::Container
    } else if has(&["server", "compute", "host", "ec2", "vm", "node", "worker"]) {
        ArchIconKind::Server
    } else {
        ArchIconKind::Generic
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_icon_glyph(
    c: &mut Canvas,
    kind: ArchIconKind,
    cx: f32,
    cy: f32,
    scale: f32,
    stroke: Color,
    accent: Color,
    fill_bg: Color,
) {
    let sw = (1.65 * scale).max(1.1);
    let soft = mix_color(fill_bg, accent, 0.24);
    let x = |dx: f32| cx + dx * scale;
    let y = |dy: f32| cy + dy * scale;
    let fmt = |v: f32| -> String {
        let mut s = String::new();
        write_float(&mut s, v);
        s
    };

    match kind {
        ArchIconKind::Cloud => {
            let d = format!(
                "M {} {} A {} {} 0 0 1 {} {} A {} {} 0 0 1 {} {} A {} {} 0 0 1 {} {} A {} {} 0 0 1 {} {} Z",
                fmt(x(-7.5)),
                fmt(y(6.5)),
                fmt(4.4 * scale),
                fmt(4.4 * scale),
                fmt(x(-8.5)),
                fmt(y(-1.8)),
                fmt(5.8 * scale),
                fmt(5.8 * scale),
                fmt(x(1.5)),
                fmt(y(-6.8)),
                fmt(5.0 * scale),
                fmt(5.0 * scale),
                fmt(x(9.2)),
                fmt(y(-1.5)),
                fmt(4.2 * scale),
                fmt(4.2 * scale),
                fmt(x(7.5)),
                fmt(y(6.5)),
            );
            c.raw_path(RawPath {
                d,
                fill: Some(soft),
                stroke: Some(accent),
                stroke_width: sw,
                stroke_linejoin: Some("round"),
                ..Default::default()
            });
        }
        ArchIconKind::Database => {
            let ry = 3.2 * scale;
            let body_d = format!(
                "M {} {} A {} {} 0 0 1 {} {} L {} {} A {} {} 0 0 1 {} {} Z",
                fmt(x(-9.0)),
                fmt(y(-6.0)),
                fmt(9.0 * scale),
                fmt(ry),
                fmt(x(9.0)),
                fmt(y(-6.0)),
                fmt(x(9.0)),
                fmt(y(6.0)),
                fmt(9.0 * scale),
                fmt(ry),
                fmt(x(-9.0)),
                fmt(y(6.0)),
            );
            c.raw_path(RawPath {
                d: body_d,
                fill: Some(soft),
                stroke: Some(accent),
                stroke_width: sw,
                ..Default::default()
            });
            for dy in [-6.0_f32, -0.2_f32] {
                let arc_d = format!(
                    "M {} {} A {} {} 0 0 0 {} {}",
                    fmt(x(-9.0)),
                    fmt(y(dy)),
                    fmt(9.0 * scale),
                    fmt(ry),
                    fmt(x(9.0)),
                    fmt(y(dy)),
                );
                c.raw_path(RawPath {
                    d: arc_d,
                    fill: None,
                    stroke: Some(accent),
                    stroke_width: sw * 0.9,
                    ..Default::default()
                });
            }
        }
        ArchIconKind::Disk => {
            c.rect(Rect {
                left: x(-10.0),
                top: y(-7.5),
                width: 20.0 * scale,
                height: 15.0 * scale,
                rx: Some(2.6 * scale),
                ry: Some(2.6 * scale),
                fill: Some(soft.into()),
                color: Some(accent),
                stroke_width: Some(sw),
                ..Default::default()
            });
            c.line(Line {
                color: Some(accent),
                stroke_width: sw,
                left: x(-10.0),
                top: y(1.5),
                right: x(10.0),
                bottom: y(1.5),
                ..Default::default()
            });
            c.circle(Circle {
                cx: x(5.8),
                cy: y(4.6),
                r: 1.5 * scale,
                fill: Some(accent),
                stroke_color: None,
                ..Default::default()
            });
            c.line(Line {
                color: Some(stroke),
                stroke_width: sw * 0.9,
                left: x(-6.5),
                top: y(4.6),
                right: x(1.5),
                bottom: y(4.6),
                ..Default::default()
            });
        }
        ArchIconKind::Internet => {
            c.circle(Circle {
                cx,
                cy,
                r: 10.2 * scale,
                fill: Some(soft),
                stroke_color: Some(accent),
                stroke_width: sw,
                ..Default::default()
            });
            c.line(Line {
                color: Some(accent),
                stroke_width: sw * 0.9,
                left: x(-10.2),
                top: cy,
                right: x(10.2),
                bottom: cy,
                ..Default::default()
            });
            let meridian = format!(
                "M {} {} A {} {} 0 0 1 {} {} A {} {} 0 0 1 {} {}",
                fmt(cx),
                fmt(y(-10.2)),
                fmt(4.8 * scale),
                fmt(10.2 * scale),
                fmt(cx),
                fmt(y(10.2)),
                fmt(4.8 * scale),
                fmt(10.2 * scale),
                fmt(cx),
                fmt(y(-10.2)),
            );
            c.raw_path(RawPath {
                d: meridian,
                fill: None,
                stroke: Some(accent),
                stroke_width: sw * 0.9,
                ..Default::default()
            });
        }
        ArchIconKind::Server => {
            for (i, dy) in [-8.2_f32, -2.5_f32, 3.2_f32].iter().enumerate() {
                c.rect(Rect {
                    left: x(-10.0),
                    top: y(*dy),
                    width: 20.0 * scale,
                    height: 4.8 * scale,
                    rx: Some(1.4 * scale),
                    ry: Some(1.4 * scale),
                    fill: Some(soft.into()),
                    color: Some(accent),
                    stroke_width: Some(sw * 0.9),
                    ..Default::default()
                });
                c.circle(Circle {
                    cx: x(-6.8),
                    cy: y(*dy + 2.4),
                    r: 1.1 * scale,
                    fill: Some(if i == 0 { accent } else { stroke }),
                    stroke_color: None,
                    ..Default::default()
                });
                c.line(Line {
                    color: Some(stroke),
                    stroke_width: sw * 0.85,
                    left: x(1.0),
                    top: y(*dy + 2.4),
                    right: x(7.2),
                    bottom: y(*dy + 2.4),
                    ..Default::default()
                });
            }
        }
        ArchIconKind::Gateway => {
            let hex = vec![
                Point::from((x(-9.5), cy)),
                Point::from((x(-4.8), y(-8.5))),
                Point::from((x(4.8), y(-8.5))),
                Point::from((x(9.5), cy)),
                Point::from((x(4.8), y(8.5))),
                Point::from((x(-4.8), y(8.5))),
            ];
            c.polygon(Polygon {
                points: hex,
                fill: Some(soft),
                color: Some(accent),
                ..Default::default()
            });
            for (dy, dir) in [(-3.0_f32, 1.0_f32), (3.0_f32, -1.0_f32)] {
                c.line(Line {
                    color: Some(accent),
                    stroke_width: sw,
                    left: x(-4.5),
                    top: y(dy),
                    right: x(4.5),
                    bottom: y(dy),
                    ..Default::default()
                });
                let tip_x = x(4.8 * dir);
                let wing_x = x(2.0 * dir);
                c.line(Line {
                    color: Some(accent),
                    stroke_width: sw * 0.9,
                    left: wing_x,
                    top: y(dy - 2.0),
                    right: tip_x,
                    bottom: y(dy),
                    ..Default::default()
                });
                c.line(Line {
                    color: Some(accent),
                    stroke_width: sw * 0.9,
                    left: wing_x,
                    top: y(dy + 2.0),
                    right: tip_x,
                    bottom: y(dy),
                    ..Default::default()
                });
            }
        }
        ArchIconKind::Queue => {
            c.rect(Rect {
                left: x(-10.5),
                top: y(-6.2),
                width: 21.0 * scale,
                height: 12.4 * scale,
                rx: Some(6.0 * scale),
                ry: Some(6.0 * scale),
                fill: Some(soft.into()),
                color: Some(accent),
                stroke_width: Some(sw),
                ..Default::default()
            });
            for dx in [-5.5_f32, -1.5_f32, 2.5_f32] {
                c.line(Line {
                    color: Some(accent),
                    stroke_width: sw,
                    left: x(dx),
                    top: y(-3.4),
                    right: x(dx),
                    bottom: y(3.4),
                    ..Default::default()
                });
            }
            c.line(Line {
                color: Some(stroke),
                stroke_width: sw,
                left: x(5.8),
                top: y(-2.6),
                right: x(8.2),
                bottom: cy,
                ..Default::default()
            });
            c.line(Line {
                color: Some(stroke),
                stroke_width: sw,
                left: x(5.8),
                top: y(2.6),
                right: x(8.2),
                bottom: cy,
                ..Default::default()
            });
        }
        ArchIconKind::Cache => {
            let bolt = vec![
                Point::from((x(1.5), y(-10.0))),
                Point::from((x(-5.5), y(0.8))),
                Point::from((x(-0.2), y(0.8))),
                Point::from((x(-2.0), y(10.0))),
                Point::from((x(5.8), y(-1.2))),
                Point::from((x(0.4), y(-1.2))),
            ];
            c.polygon(Polygon {
                points: bolt,
                fill: Some(soft),
                color: Some(accent),
                ..Default::default()
            });
        }
        ArchIconKind::Function => {
            let d = format!(
                "M {} {} Q {} {} {} {} T {} {} M {} {} L {} {}",
                fmt(x(-3.5)),
                fmt(y(-7.5)),
                fmt(x(0.5)),
                fmt(y(-7.5)),
                fmt(x(1.5)),
                fmt(cy),
                fmt(x(5.5)),
                fmt(y(8.5)),
                fmt(x(-0.2)),
                fmt(y(0.8)),
                fmt(x(-5.2)),
                fmt(y(8.5)),
            );
            c.raw_path(RawPath {
                d,
                fill: None,
                stroke: Some(accent),
                stroke_width: sw * 1.15,
                stroke_linecap: Some("round"),
                stroke_linejoin: Some("round"),
                ..Default::default()
            });
        }
        ArchIconKind::Shield => {
            let d = format!(
                "M {} {} L {} {} L {} {} Q {} {} {} {} Q {} {} {} {} L {} {} Z",
                fmt(cx),
                fmt(y(-10.0)),
                fmt(x(8.5)),
                fmt(y(-6.5)),
                fmt(x(8.5)),
                fmt(y(0.5)),
                fmt(x(8.0)),
                fmt(y(7.2)),
                fmt(cx),
                fmt(y(10.2)),
                fmt(x(-8.0)),
                fmt(y(7.2)),
                fmt(x(-8.5)),
                fmt(y(0.5)),
                fmt(x(-8.5)),
                fmt(y(-6.5)),
            );
            c.raw_path(RawPath {
                d,
                fill: Some(soft),
                stroke: Some(accent),
                stroke_width: sw,
                stroke_linejoin: Some("round"),
                ..Default::default()
            });
            let check = format!(
                "M {} {} L {} {} L {} {}",
                fmt(x(-3.8)),
                fmt(y(0.2)),
                fmt(x(-1.0)),
                fmt(y(3.2)),
                fmt(x(4.2)),
                fmt(y(-2.8)),
            );
            c.raw_path(RawPath {
                d: check,
                fill: None,
                stroke: Some(accent),
                stroke_width: sw,
                stroke_linecap: Some("round"),
                stroke_linejoin: Some("round"),
                ..Default::default()
            });
        }
        ArchIconKind::Client => {
            c.circle(Circle {
                cx,
                cy: y(-4.8),
                r: 3.6 * scale,
                fill: Some(soft),
                stroke_color: Some(accent),
                stroke_width: sw,
                ..Default::default()
            });
            let arc = format!(
                "M {} {} A {} {} 0 0 1 {} {} Z",
                fmt(x(-8.5)),
                fmt(y(8.5)),
                fmt(8.5 * scale),
                fmt(7.0 * scale),
                fmt(x(8.5)),
                fmt(y(8.5)),
            );
            c.raw_path(RawPath {
                d: arc,
                fill: Some(soft),
                stroke: Some(accent),
                stroke_width: sw,
                stroke_linejoin: Some("round"),
                ..Default::default()
            });
        }
        ArchIconKind::Container => {
            for (dx, dy) in [
                (-4.8_f32, -5.5_f32),
                (4.8_f32, -5.5_f32),
                (-4.8_f32, 2.5_f32),
                (4.8_f32, 2.5_f32),
            ] {
                c.rect(Rect {
                    left: x(dx - 3.6),
                    top: y(dy - 2.8),
                    width: 7.2 * scale,
                    height: 5.6 * scale,
                    rx: Some(1.2 * scale),
                    ry: Some(1.2 * scale),
                    fill: Some(soft.into()),
                    color: Some(accent),
                    stroke_width: Some(sw * 0.9),
                    ..Default::default()
                });
            }
        }
        ArchIconKind::Generic => {
            c.rect(Rect {
                left: x(-7.5),
                top: y(-7.5),
                width: 15.0 * scale,
                height: 15.0 * scale,
                rx: Some(2.6 * scale),
                ry: Some(2.6 * scale),
                fill: Some(soft.into()),
                color: Some(accent),
                stroke_width: Some(sw),
                ..Default::default()
            });
            c.rect(Rect {
                left: x(-3.0),
                top: y(-3.0),
                width: 6.0 * scale,
                height: 6.0 * scale,
                rx: Some(1.0 * scale),
                ry: Some(1.0 * scale),
                fill: Some(accent.into()),
                color: None,
                ..Default::default()
            });
            for d in [-3.5_f32, 3.5_f32] {
                c.line(Line {
                    color: Some(accent),
                    stroke_width: sw * 0.85,
                    left: x(d),
                    top: y(-10.5),
                    right: x(d),
                    bottom: y(-7.5),
                    ..Default::default()
                });
                c.line(Line {
                    color: Some(accent),
                    stroke_width: sw * 0.85,
                    left: x(d),
                    top: y(7.5),
                    right: x(d),
                    bottom: y(10.5),
                    ..Default::default()
                });
                c.line(Line {
                    color: Some(accent),
                    stroke_width: sw * 0.85,
                    left: x(-10.5),
                    top: y(d),
                    right: x(-7.5),
                    bottom: y(d),
                    ..Default::default()
                });
                c.line(Line {
                    color: Some(accent),
                    stroke_width: sw * 0.85,
                    left: x(7.5),
                    top: y(d),
                    right: x(10.5),
                    bottom: y(d),
                    ..Default::default()
                });
            }
        }
    }
}

// ── 4-Side Orthogonal Port Routing ─────────────────────────────────────────────

fn endpoint_port_anchor(
    target: ArchTarget,
    side: PortSide,
    offset: f32,
    group_rects: &[RectF],
    placed_svcs: &[PlacedService],
    junction_centers: &[Point],
) -> Point {
    match target {
        ArchTarget::Group(g) => {
            let r = group_rects[g];
            match side {
                PortSide::Left => Point::from((
                    r.x,
                    (r.y + r.h * 0.5 + offset).clamp(r.y + 12.0, r.y + r.h - 12.0),
                )),
                PortSide::Right => Point::from((
                    r.x + r.w,
                    (r.y + r.h * 0.5 + offset).clamp(r.y + 12.0, r.y + r.h - 12.0),
                )),
                PortSide::Top => Point::from((
                    (r.x + r.w * 0.5 + offset).clamp(r.x + 12.0, r.x + r.w - 12.0),
                    r.y,
                )),
                PortSide::Bottom => Point::from((
                    (r.x + r.w * 0.5 + offset).clamp(r.x + 12.0, r.x + r.w - 12.0),
                    r.y + r.h,
                )),
            }
        }
        ArchTarget::Service(sidx) => {
            let ps = placed_svcs[sidx];
            let cx = ps.badge_x + ICON_SIZE * 0.5;
            let bcy = ps.badge_y + ICON_SIZE * 0.5;
            match side {
                PortSide::Left => Point::from((
                    ps.badge_x,
                    (bcy + offset).clamp(ps.badge_y + 10.0, ps.badge_y + ICON_SIZE - 10.0),
                )),
                PortSide::Right => Point::from((
                    ps.badge_x + ICON_SIZE,
                    (bcy + offset).clamp(ps.badge_y + 10.0, ps.badge_y + ICON_SIZE - 10.0),
                )),
                PortSide::Top => Point::from((
                    (cx + offset).clamp(ps.badge_x + 10.0, ps.badge_x + ICON_SIZE - 10.0),
                    ps.badge_y,
                )),
                PortSide::Bottom => Point::from((
                    (cx + offset).clamp(ps.badge_x + 10.0, ps.badge_x + ICON_SIZE - 10.0),
                    ps.badge_y + ps.full_h + 3.0,
                )),
            }
        }
        ArchTarget::Junction(jidx) => junction_centers[jidx],
    }
}

fn segment_hits_box(a: Point, b: Point, r: RectF, pad: f32) -> bool {
    let min_x = a.x.min(b.x);
    let max_x = a.x.max(b.x);
    let min_y = a.y.min(b.y);
    let max_y = a.y.max(b.y);
    let rx0 = r.x - pad;
    let rx1 = r.x + r.w + pad;
    let ry0 = r.y - pad;
    let ry1 = r.y + r.h + pad;
    max_x > rx0 && min_x < rx1 && max_y > ry0 && min_y < ry1
}

#[derive(Clone, Copy)]
struct PortRouteEnd {
    point: Point,
    side: PortSide,
    box_rect: Option<RectF>,
}

fn route_port_edge(
    from: PortRouteEnd,
    to: PortRouteEnd,
    obstacles: &[RectF],
    detour_obstacles: &[RectF],
) -> Vec<Point> {
    let (p0, s0, src_box) = (from.point, from.side, from.box_rect);
    let (p1, s1, dst_box) = (to.point, to.side, to.box_rect);
    let (ux0, uy0) = s0.unit_normal();
    let (ux1, uy1) = s1.unit_normal();

    let h0 = ux0.abs() > 0.5;
    let h1 = ux1.abs() > 0.5;

    // 1. Opposite sides facing each other (e.g. R -> L with p1.x > p0.x, B -> T with p1.y > p0.y).
    if (ux0 + ux1).abs() < 0.1 && (uy0 + uy1).abs() < 0.1 {
        let forward = if h0 {
            (p1.x - p0.x) * ux0 > 4.0
        } else {
            (p1.y - p0.y) * uy0 > 4.0
        };
        if forward {
            let aligned = if h0 {
                (p1.y - p0.y).abs() < 1.5
            } else {
                (p1.x - p0.x).abs() < 1.5
            };
            if aligned {
                let candidate = if h0 {
                    let y = (p0.y + p1.y) * 0.5;
                    vec![Point::from((p0.x, y)), Point::from((p1.x, y))]
                } else {
                    let x = (p0.x + p1.x) * 0.5;
                    vec![Point::from((x, p0.y)), Point::from((x, p1.y))]
                };
                if !obstacles
                    .iter()
                    .any(|&ob| segment_hits_box(candidate[0], candidate[1], ob, 4.0))
                {
                    return candidate;
                }
            } else {
                let candidate = if h0 {
                    let mx = (p0.x + p1.x) * 0.5;
                    vec![p0, Point::from((mx, p0.y)), Point::from((mx, p1.y)), p1]
                } else {
                    let my = (p0.y + p1.y) * 0.5;
                    vec![p0, Point::from((p0.x, my)), Point::from((p1.x, my)), p1]
                };
                let blocked = candidate.windows(2).any(|w| {
                    obstacles
                        .iter()
                        .any(|&ob| segment_hits_box(w[0], w[1], ob, 3.0))
                });
                if !blocked {
                    return candidate;
                }
            }
        }
    }

    // 2. Clean 1-corner L-bend when perpendicular ports face cleanly into each other.
    if h0 != h1 {
        let corner = if h0 {
            Point::from((p1.x, p0.y))
        } else {
            Point::from((p0.x, p1.y))
        };
        let out_ok = if h0 {
            (corner.x - p0.x) * ux0 >= 8.0
        } else {
            (corner.y - p0.y) * uy0 >= 8.0
        };
        let in_ok = if h1 {
            (corner.x - p1.x) * ux1 >= 8.0
        } else {
            (corner.y - p1.y) * uy1 >= 8.0
        };
        if out_ok && in_ok {
            let pts = vec![p0, corner, p1];
            let blocked = pts.windows(2).any(|w| {
                obstacles
                    .iter()
                    .any(|&ob| segment_hits_box(w[0], w[1], ob, 3.0))
            });
            if !blocked {
                return pts;
            }
        }
    }

    // 3. General stubbed orthogonal detour avoiding node obstacles (including
    //    endpoint boxes for the intermediate span, exempting outer port stubs).
    let mut e0 = Point::from((p0.x + ux0 * STUB_LEN, p0.y + uy0 * STUB_LEN));
    let mut e1 = Point::from((p1.x + ux1 * STUB_LEN, p1.y + uy1 * STUB_LEN));
    let push_stub_outside_wide_box =
        |stub: &mut Point, ux: f32, bx: Option<RectF>, target_y: f32| {
            if let Some(b) = bx
                && target_y > b.y + b.h * 0.5
                && stub.x > b.x - 4.0
                && stub.x < b.x + b.w + 4.0
            {
                stub.x = if ux < 0.0 {
                    stub.x.min(b.x - 10.0)
                } else {
                    stub.x.max(b.x + b.w + 10.0)
                };
            }
        };

    if h0 && h1 {
        let mut lane_y = (e0.y + e1.y) * 0.5;
        let x_lo = e0.x.min(e1.x);
        let x_hi = e0.x.max(e1.x);
        let span_obs: Vec<RectF> = detour_obstacles
            .iter()
            .copied()
            .filter(|ob| ob.x + ob.w > x_lo && ob.x < x_hi)
            .collect();
        let hits_span = |y: f32| {
            span_obs
                .iter()
                .any(|ob| y > ob.y - 6.0 && y < ob.y + ob.h + 6.0)
        };
        if hits_span(lane_y) {
            let mut candidates: Vec<f32> = Vec::with_capacity(span_obs.len() * 2 + 2);
            let mut min_top = f32::MAX;
            let mut max_bot = f32::MIN;
            for ob in &span_obs {
                min_top = min_top.min(ob.y);
                max_bot = max_bot.max(ob.y + ob.h);
                candidates.push(ob.y - 16.0);
                candidates.push(ob.y + ob.h + 16.0);
            }
            if min_top.is_finite() {
                candidates.push(min_top - 16.0);
            }
            if max_bot.is_finite() {
                candidates.push(max_bot + 16.0);
            }
            if let Some(best_y) =
                candidates
                    .into_iter()
                    .filter(|&y| !hits_span(y))
                    .min_by(|&a, &b| {
                        let ca = (a - e0.y).abs() + (a - e1.y).abs();
                        let cb = (b - e0.y).abs() + (b - e1.y).abs();
                        ca.total_cmp(&cb).then_with(|| a.total_cmp(&b))
                    })
            {
                lane_y = best_y;
            }
        }
        push_stub_outside_wide_box(&mut e0, ux0, src_box, lane_y);
        push_stub_outside_wide_box(&mut e1, ux1, dst_box, lane_y);
        return vec![
            p0,
            e0,
            Point::from((e0.x, lane_y)),
            Point::from((e1.x, lane_y)),
            e1,
            p1,
        ];
    }

    if !h0 && !h1 {
        let mut lane_x = (e0.x + e1.x) * 0.5;
        let y_lo = e0.y.min(e1.y);
        let y_hi = e0.y.max(e1.y);
        let span_obs: Vec<RectF> = detour_obstacles
            .iter()
            .copied()
            .filter(|ob| ob.y + ob.h > y_lo && ob.y < y_hi)
            .collect();
        let hits_span = |x: f32| {
            span_obs
                .iter()
                .any(|ob| x > ob.x - 6.0 && x < ob.x + ob.w + 6.0)
        };
        if hits_span(lane_x) {
            let mut candidates: Vec<f32> = Vec::with_capacity(span_obs.len() * 2 + 2);
            let mut min_left = f32::MAX;
            let mut max_right = f32::MIN;
            for ob in &span_obs {
                min_left = min_left.min(ob.x);
                max_right = max_right.max(ob.x + ob.w);
                candidates.push(ob.x - 16.0);
                candidates.push(ob.x + ob.w + 16.0);
            }
            if min_left.is_finite() {
                candidates.push(min_left - 16.0);
            }
            if max_right.is_finite() {
                candidates.push(max_right + 16.0);
            }
            if let Some(best_x) =
                candidates
                    .into_iter()
                    .filter(|&x| !hits_span(x))
                    .min_by(|&a, &b| {
                        let ca = (a - e0.x).abs() + (a - e1.x).abs();
                        let cb = (b - e0.x).abs() + (b - e1.x).abs();
                        ca.total_cmp(&cb).then_with(|| b.total_cmp(&a))
                    })
            {
                lane_x = best_x;
            }
        }
        return vec![
            p0,
            e0,
            Point::from((lane_x, e0.y)),
            Point::from((lane_x, e1.y)),
            e1,
            p1,
        ];
    }

    if h0 {
        push_stub_outside_wide_box(&mut e0, ux0, src_box, e1.y);
        vec![p0, e0, Point::from((e0.x, e1.y)), e1, p1]
    } else {
        push_stub_outside_wide_box(&mut e1, ux1, dst_box, e0.y);
        vec![p0, e0, Point::from((e1.x, e0.y)), e1, p1]
    }
}

fn trim_end_marker_on_junction(
    pts: &mut [Point],
    is_start: bool,
    target: ArchTarget,
    marker: EdgeMarker,
) {
    if !matches!(target, ArchTarget::Junction(_)) || marker == EdgeMarker::None || pts.len() < 2 {
        return;
    }
    let trim = JUNCTION_R + 1.0;
    if is_start {
        let (dx, dy) = (pts[1].x - pts[0].x, pts[1].y - pts[0].y);
        let len = dx.hypot(dy);
        if len > trim + 2.0 {
            pts[0].x += dx / len * trim;
            pts[0].y += dy / len * trim;
        }
    } else {
        let n = pts.len();
        let (dx, dy) = (pts[n - 1].x - pts[n - 2].x, pts[n - 1].y - pts[n - 2].y);
        let len = dx.hypot(dy);
        if len > trim + 2.0 {
            pts[n - 1].x -= dx / len * trim;
            pts[n - 1].y -= dy / len * trim;
        }
    }
}

// ── Rendering ──────────────────────────────────────────────────────────────────

struct GroupDrawCtx<'a> {
    parsed: &'a ParsedArchitecture,
    group_rects: &'a [RectF],
    group_titles: &'a [Option<FormattedText>],
    palette: &'a MermaidPalette,
    font_family: &'a str,
    title_font_size: f32,
}

fn draw_groups_recursive(gidx: usize, depth: usize, ctx: &GroupDrawCtx<'_>, cc: &mut Canvas) {
    if gidx > 0 {
        let g = &ctx.parsed.groups[gidx];
        let b = ctx.group_rects[gidx];
        let fill = ctx.palette.subgraph_fill(depth);
        cc.rect(Rect {
            left: b.x,
            top: b.y,
            width: b.w,
            height: b.h,
            rx: Some(SUBGRAPH_RADIUS),
            ry: Some(SUBGRAPH_RADIUS),
            fill: Some(fill.into()),
            color: Some(ctx.palette.subgraph_stroke),
            stroke_width: Some(SUBGRAPH_STROKE_WIDTH.max(1.2)),
            stroke_dash_array: Some("5,4".to_string()),
            ..Default::default()
        });
        let mut title_x = b.x + 12.0;
        let group_title_color = if ctx.palette.subgraph_fill_override.is_some() {
            ensure_readable_text(fill, ctx.palette.text_color)
        } else {
            ctx.palette.text_color
        };
        if let Some(icon_name) = &g.icon {
            draw_icon_glyph(
                cc,
                classify_icon(icon_name),
                b.x + 18.0,
                b.y + 15.0,
                0.56,
                if ctx.palette.subgraph_fill_override.is_some() {
                    ensure_readable_text(fill, ctx.palette.muted_text)
                } else {
                    ctx.palette.muted_text
                },
                ctx.palette.accent,
                fill,
            );
            title_x = b.x + 30.0;
        }
        if let Some(ft) = &ctx.group_titles[gidx] {
            draw_multiline_text(
                cc,
                title_x,
                b.y + 15.0,
                ft,
                ctx.font_family,
                ctx.title_font_size,
                group_title_color,
                "start",
                true,
            );
        }
    }

    let next_depth = if gidx == 0 { 0 } else { depth + 1 };
    for &ch in &ctx.parsed.groups[gidx].children {
        if let ArchTarget::Group(cg) = ch {
            draw_groups_recursive(cg, next_depth, ctx, cc);
        }
    }
}

/// Renders a Mermaid `architecture-beta` / `architecture` diagram into pure SVG.
pub(crate) fn render(
    chart: &MermaidChart,
    effective_theme: &str,
    fm_title: Option<&str>,
    init_cfg: &MermaidInitConfig,
    lines: &[SourceLine],
) -> Result<(String, f32, f32)> {
    let parsed = parse_architecture(lines)?;
    let (theme, palette) = chart.resolve_theme_and_palette(effective_theme);
    let font_family = chart.resolved_font_family(&theme);
    let font_size = init_cfg.font_size.unwrap_or(12.0);
    let group_title_fs = (font_size + 0.5).clamp(11.5, 14.0);

    let title_text = if !chart.base.title.text.is_empty() {
        Some(chart.base.title.text.clone())
    } else {
        parsed
            .title
            .clone()
            .or_else(|| fm_title.map(str::to_string))
    };
    let header_h = super::compute_header_height(chart, title_text.as_deref(), &theme);

    let svc_fts: Vec<FormattedText> = parsed
        .services
        .iter()
        .map(|s| format_and_measure(&s.title, &font_family, font_size))
        .collect();
    let svc_sizes: Vec<(f32, f32)> = svc_fts
        .iter()
        .map(|ft| {
            (
                ICON_SIZE.max(ft.width + 12.0),
                ICON_SIZE + LABEL_GAP + ft.height,
            )
        })
        .collect();
    let group_titles: Vec<Option<FormattedText>> = parsed
        .groups
        .iter()
        .enumerate()
        .map(|(i, g)| {
            (i > 0 && !g.title.is_empty())
                .then(|| format_and_measure(&g.title, &font_family, group_title_fs))
        })
        .collect();

    let mut scope_plans: Vec<Option<ScopeLayoutPlan>> =
        (0..parsed.groups.len()).map(|_| None).collect();
    let (root_w, root_h) =
        solve_scope_recursive(0, &parsed, &svc_sizes, &group_titles, &mut scope_plans);

    let mut group_rects = vec![RectF::default(); parsed.groups.len()];
    let mut placed_svcs = vec![PlacedService::default(); parsed.services.len()];
    let mut junction_centers = vec![Point::default(); parsed.junctions.len()];
    assign_rects_recursive(
        0,
        RectF {
            x: OUTER_PAD,
            y: OUTER_PAD,
            w: root_w,
            h: root_h,
        },
        &parsed,
        &scope_plans,
        &svc_sizes,
        &svc_fts,
        &mut group_rects,
        &mut placed_svcs,
        &mut junction_centers,
    );

    // Precompute symmetrical port spread offsets per `(ArchTarget, PortSide)`.
    let mut port_counts: HashMap<(ArchTarget, PortSide), usize> = HashMap::new();
    let mut edge_ranks: Vec<(usize, usize)> = Vec::with_capacity(parsed.edges.len());
    for edge in &parsed.edges {
        let c_from = port_counts.entry((edge.from, edge.from_side)).or_insert(0);
        let r_from = *c_from;
        *c_from += 1;
        let c_to = port_counts.entry((edge.to, edge.to_side)).or_insert(0);
        let r_to = *c_to;
        *c_to += 1;
        edge_ranks.push((r_from, r_to));
    }

    // Build obstacle rectangles for all services to help detour lines cleanly.
    let all_svc_boxes: Vec<RectF> = placed_svcs
        .iter()
        .map(|ps| {
            let box_w = ICON_SIZE.max(ps.label_w);
            RectF {
                x: ps.badge_x + (ICON_SIZE - box_w) * 0.5,
                y: ps.badge_y,
                w: box_w,
                h: ps.full_h,
            }
        })
        .collect();

    let mut routed_edges = Vec::with_capacity(parsed.edges.len());
    let mut extra_min_x = 0.0_f32;
    let mut extra_max_x = OUTER_PAD * 2.0 + root_w;
    let mut extra_min_y = 0.0_f32;
    let mut extra_max_y = OUTER_PAD * 2.0 + root_h;

    for (eidx, edge) in parsed.edges.iter().enumerate() {
        let (rf, rt) = edge_ranks[eidx];
        let cf = port_counts[&(edge.from, edge.from_side)];
        let ct = port_counts[&(edge.to, edge.to_side)];
        let off_f = if matches!(edge.from, ArchTarget::Junction(_)) {
            0.0
        } else {
            (rf as f32 - (cf as f32 - 1.0) * 0.5) * PORT_STEP
        };
        let off_t = if matches!(edge.to, ArchTarget::Junction(_)) {
            0.0
        } else {
            (rt as f32 - (ct as f32 - 1.0) * 0.5) * PORT_STEP
        };

        let p0 = endpoint_port_anchor(
            edge.from,
            edge.from_side,
            off_f,
            &group_rects,
            &placed_svcs,
            &junction_centers,
        );
        let p1 = endpoint_port_anchor(
            edge.to,
            edge.to_side,
            off_t,
            &group_rects,
            &placed_svcs,
            &junction_centers,
        );

        let src_box = match edge.from {
            ArchTarget::Service(idx) => Some(all_svc_boxes[idx]),
            _ => None,
        };
        let dst_box = match edge.to {
            ArchTarget::Service(idx) => Some(all_svc_boxes[idx]),
            _ => None,
        };
        let obstacles: Vec<RectF> = all_svc_boxes
            .iter()
            .enumerate()
            .filter(|(idx, _)| {
                ArchTarget::Service(*idx) != edge.from && ArchTarget::Service(*idx) != edge.to
            })
            .map(|(_, r)| *r)
            .collect();

        let mut pts = route_port_edge(
            PortRouteEnd {
                point: p0,
                side: edge.from_side,
                box_rect: src_box,
            },
            PortRouteEnd {
                point: p1,
                side: edge.to_side,
                box_rect: dst_box,
            },
            &obstacles,
            &all_svc_boxes,
        );
        trim_end_marker_on_junction(&mut pts, true, edge.from, edge.start_marker);
        trim_end_marker_on_junction(&mut pts, false, edge.to, edge.end_marker);
        for p in &pts {
            extra_min_x = extra_min_x.min(p.x - 10.0);
            extra_max_x = extra_max_x.max(p.x + 10.0);
            extra_min_y = extra_min_y.min(p.y - 10.0);
            extra_max_y = extra_max_y.max(p.y + 10.0);
        }
        routed_edges.push((edge, pts));
    }

    let shift_x = (-extra_min_x).max(0.0);
    let shift_y = (-extra_min_y).max(0.0);
    let diag_w = (extra_max_x + shift_x).max(root_w + OUTER_PAD * 2.0);
    let diag_h = (extra_max_y + shift_y).max(root_h + OUTER_PAD * 2.0);

    let (content_w, center_shift) =
        super::compute_canvas_width(chart, title_text.as_deref(), &theme, diag_w);
    let content_h = (diag_h + header_h + chart.base.margin.top + chart.base.margin.bottom).max(1.0);

    let (mut canvas, out_w, out_h) = super::create_scaled_canvas(chart, content_w, content_h);
    if !palette.bg.is_transparent() {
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
        left: chart.base.margin.left + shift_x + center_shift,
        top: chart.base.margin.top + header_h + shift_y,
        right: chart.base.margin.right,
        bottom: chart.base.margin.bottom,
    });

    // 1. Draw group containers (outer to inner).
    let group_ctx = GroupDrawCtx {
        parsed: &parsed,
        group_rects: &group_rects,
        group_titles: &group_titles,
        palette: &palette,
        font_family: &font_family,
        title_font_size: group_title_fs,
    };
    draw_groups_recursive(0, 0, &group_ctx, &mut cc);

    // 2. Draw orthogonal port-directed edges underneath nodes/badges (above groups).
    let mut deferred_labels = Vec::new();
    for (edge, pts) in &routed_edges {
        if pts.len() < 2 {
            continue;
        }
        let (d, mid, start_dir, end_dir) = build_orthogonal_edge_path(pts, ORTHO_RADIUS);
        let dash = (edge.stroke == EdgeStroke::Dotted).then(|| "5,4".to_string());
        cc.raw_path(RawPath {
            d,
            fill: None,
            stroke: Some(palette.edge_stroke),
            stroke_width: EDGE_STROKE_WIDTH.max(1.4),
            stroke_dash_array: dash,
            stroke_linecap: Some("round"),
            stroke_linejoin: Some("round"),
            ..Default::default()
        });
        draw_edge_marker(
            &mut cc,
            edge.start_marker,
            pts[0],
            (-start_dir.0, -start_dir.1),
            palette.edge_stroke,
            palette.opaque_bg,
            EDGE_STROKE_WIDTH.max(1.4),
        );
        draw_edge_marker(
            &mut cc,
            edge.end_marker,
            pts[pts.len() - 1],
            end_dir,
            palette.edge_stroke,
            palette.opaque_bg,
            EDGE_STROKE_WIDTH.max(1.4),
        );
        if let Some(ref lbl) = edge.label {
            let ft = format_and_measure(lbl, &font_family, (font_size - 1.0).max(10.0));
            deferred_labels.push((mid, ft));
        }
    }

    // 3. Draw junctions.
    for jc in &junction_centers {
        cc.circle(Circle {
            cx: jc.x,
            cy: jc.y,
            r: JUNCTION_R,
            fill: Some(palette.edge_stroke),
            stroke_color: Some(palette.opaque_bg),
            stroke_width: 1.5,
            ..Default::default()
        });
    }

    // 4. Draw service badges, vector glyphs, and centered multiline labels below each badge.
    let glyph_accent = if chart.theme_var_color("primaryColor").is_some()
        || chart.theme_var_color("mainBkg").is_some()
    {
        ensure_readable_text(palette.node_fill, palette.node_stroke)
    } else {
        palette.accent
    };
    let glyph_stroke = if chart.theme_var_color("primaryColor").is_some()
        || chart.theme_var_color("mainBkg").is_some()
    {
        glyph_accent
    } else {
        palette.node_stroke
    };
    for (sidx, svc) in parsed.services.iter().enumerate() {
        let ps = placed_svcs[sidx];
        cc.rect(Rect {
            left: ps.badge_x,
            top: ps.badge_y,
            width: ICON_SIZE,
            height: ICON_SIZE,
            rx: Some(ICON_RADIUS),
            ry: Some(ICON_RADIUS),
            fill: Some(palette.node_fill.into()),
            color: Some(palette.node_stroke),
            stroke_width: Some(1.4),
            ..Default::default()
        });
        draw_icon_glyph(
            &mut cc,
            classify_icon(&svc.icon),
            ps.badge_x + ICON_SIZE * 0.5,
            ps.badge_y + ICON_SIZE * 0.5,
            1.05,
            glyph_stroke,
            glyph_accent,
            palette.node_fill,
        );
        let ft = &svc_fts[sidx];
        draw_multiline_text(
            &mut cc,
            ps.badge_x + ICON_SIZE * 0.5,
            ps.badge_y + ICON_SIZE + LABEL_GAP + ft.height * 0.5,
            ft,
            &font_family,
            font_size,
            palette.text_color,
            "middle",
            false,
        );
    }

    // 5. Draw edge labels on top.
    let edge_lbl_fs = (font_size - 1.0).max(10.0);
    for (mid, ft) in &deferred_labels {
        draw_edge_label(
            &mut cc,
            *mid,
            ft,
            &palette,
            palette.text_color,
            &font_family,
            edge_lbl_fs,
        );
    }

    let svg = canvas.svg()?;
    Ok((svg, out_w, out_h))
}
