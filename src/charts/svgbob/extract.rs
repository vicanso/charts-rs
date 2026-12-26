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

//! Vector primitive extraction from a classified [`DiagramGrid`]: closed boxes
//! and polygons, merged lines/diagonals, rounded arcs/bridges, 4-way arrows,
//! markers, and column-aware text fragments.

use super::super::error::Result;
use super::super::limits;
use super::grid::{
    ArmStyle, ArrowDir, ArrowStyle, CellRole, CornerKind, DiagramGrid, MarkerKind, SideArcKind,
    is_wide_codepoint,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StrokePattern {
    Solid,
    Heavy,
    Double,
    Dashed,
    Dotted,
}

#[derive(Clone, Debug)]
pub(crate) struct BoxShape {
    pub(crate) r0: usize,
    pub(crate) c0: usize,
    pub(crate) r1: usize,
    pub(crate) c1: usize,
    pub(crate) tl_round: bool,
    pub(crate) tr_round: bool,
    pub(crate) br_round: bool,
    pub(crate) bl_round: bool,
    pub(crate) is_container: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct PolygonShape {
    /// Vertices in normalized grid units `(gx, gy)`.
    pub(crate) points: Vec<(f32, f32)>,
}

#[derive(Clone, Debug)]
pub(crate) struct LineSegment {
    /// Start and end in normalized grid units `(gx, gy)`.
    pub(crate) x1: f32,
    pub(crate) y1: f32,
    pub(crate) x2: f32,
    pub(crate) y2: f32,
    pub(crate) pattern: StrokePattern,
    pub(crate) horizontal: bool,
    pub(crate) vertical: bool,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum ArcShapeKind {
    Corner(CornerKind),
    CornerDiagSlashTopLeft,
    CornerDiagBackslashTopRight,
    CornerDiagBackslashBotLeft,
    CornerDiagSlashBotRight,
    Side(SideArcKind),
    Bridge,
}

#[derive(Clone, Debug)]
pub(crate) struct ArcElem {
    pub(crate) r: usize,
    pub(crate) c: usize,
    pub(crate) kind: ArcShapeKind,
}

#[derive(Clone, Debug)]
pub(crate) struct ArrowElem {
    pub(crate) r: usize,
    pub(crate) gx: f32,
    pub(crate) dir: ArrowDir,
    pub(crate) style: ArrowStyle,
    pub(crate) touches_wall: bool,
    pub(crate) touches_bottom_line: bool,
    pub(crate) double_shaft: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct MarkerElem {
    pub(crate) r: usize,
    pub(crate) c: usize,
    pub(crate) kind: MarkerKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TextAnchor {
    Start,
    Middle,
    End,
}

#[derive(Clone, Debug)]
pub(crate) struct TextElem {
    pub(crate) row: usize,
    pub(crate) gx: f32,
    pub(crate) gy: f32,
    pub(crate) anchor: TextAnchor,
    pub(crate) max_width_cells: Option<f32>,
    pub(crate) text: String,
    pub(crate) wide_char_count: usize,
    pub(crate) link_url: Option<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct Scene {
    pub(crate) cols: usize,
    pub(crate) rows: usize,
    pub(crate) boxes: Vec<BoxShape>,
    pub(crate) polygons: Vec<PolygonShape>,
    pub(crate) lines: Vec<LineSegment>,
    pub(crate) arcs: Vec<ArcElem>,
    pub(crate) arrows: Vec<ArrowElem>,
    pub(crate) markers: Vec<MarkerElem>,
    pub(crate) texts: Vec<TextElem>,
}

fn charge_work_step(work: &mut u64, threshold: u64) -> Result<()> {
    if *work >= threshold {
        let units = std::mem::take(work);
        limits::charge_constructive_work_diagram(
            "svgbob",
            None,
            units,
            "svgbob geometry extraction",
        )?;
    }
    Ok(())
}

fn is_box_border_segment(seg: &LineSegment, boxes: &[BoxShape]) -> bool {
    const EPS: f32 = 0.01;
    boxes.iter().any(|b| {
        let left = b.c0 as f32 + 0.5;
        let right = b.c1 as f32 + 0.5;
        let top = b.r0 as f32 + 0.5;
        let bot = b.r1 as f32 + 0.5;
        if seg.horizontal && (seg.y1 - seg.y2).abs() < EPS {
            let on_top_or_bot = (seg.y1 - top).abs() < EPS || (seg.y1 - bot).abs() < EPS;
            let min_x = seg.x1.min(seg.x2);
            let max_x = seg.x1.max(seg.x2);
            return on_top_or_bot && min_x >= left - EPS && max_x <= right + EPS;
        }
        if seg.vertical && (seg.x1 - seg.x2).abs() < EPS {
            let on_left_or_right = (seg.x1 - left).abs() < EPS || (seg.x1 - right).abs() < EPS;
            let min_y = seg.y1.min(seg.y2);
            let max_y = seg.y1.max(seg.y2);
            return on_left_or_right && min_y >= top - EPS && max_y <= bot + EPS;
        }
        false
    })
}

pub(crate) fn extract_scene(grid: &DiagramGrid) -> Result<Scene> {
    let boxes = detect_boxes(grid)?;
    let (polygons, pointed_diamonds) = detect_closed_polygons(grid)?;
    limits::charge_constructive_work_diagram(
        "svgbob",
        None,
        (grid.rows as u64).saturating_mul(grid.cols as u64),
        "svgbob geometry extraction",
    )?;
    let mut lines = Vec::new();
    extract_horizontal_lines(grid, &boxes, &mut lines);
    let vert_stems = extract_vertical_lines(grid, &mut lines);
    extract_diagonal_lines(grid, &mut lines);
    let arcs = extract_arcs(grid);
    let arrows = extract_arrows(grid, &boxes, &vert_stems)?;
    let markers = extract_markers(grid);
    let mut texts = extract_texts(grid, &boxes)?;
    center_pointed_diamond_texts(&mut texts, &pointed_diamonds)?;

    for b in &boxes {
        limits::charge_nodes_diagram("svgbob", Some(b.r0 + 1), 1, "svgbob box")?;
    }
    for _ in &polygons {
        limits::charge_nodes_diagram("svgbob", None, 1, "svgbob polygon")?;
    }
    for _ in &markers {
        limits::charge_nodes_diagram("svgbob", None, 1, "svgbob marker")?;
    }
    let edge_count = lines
        .iter()
        .filter(|seg| !is_box_border_segment(seg, &boxes))
        .count()
        .saturating_add(arcs.len());
    if edge_count > 0 {
        limits::charge_edges_diagram("svgbob", None, edge_count, "svgbob connector")?;
    }

    Ok(Scene {
        cols: grid.cols,
        rows: grid.rows,
        boxes,
        polygons,
        lines,
        arcs,
        arrows,
        markers,
        texts,
    })
}

fn is_horiz_border_cell(role: CellRole) -> bool {
    role.has_west() && role.has_east() && !matches!(role, CellRole::Arrow(_, _) | CellRole::Bridge)
}

fn is_vert_border_cell(role: CellRole) -> bool {
    role.has_north() && role.has_south() && !matches!(role, CellRole::Arrow(_, _))
}

fn detect_boxes(grid: &DiagramGrid) -> Result<Vec<BoxShape>> {
    let rows = grid.rows;
    let cols = grid.cols;
    let mut found: Vec<BoxShape> = Vec::new();
    let mut work = (rows as u64).saturating_mul(cols as u64);
    charge_work_step(&mut work, 1024)?;

    for r0 in 0..rows {
        for c0 in 0..cols {
            let tl = grid.role_at(r0 as isize, c0 as isize);
            if !(tl.connects_east_to_right() && tl.connects_south_to_below())
                || matches!(tl, CellRole::Arrow(_, _) | CellRole::Marker(_))
            {
                continue;
            }
            // Trace East along row r0 to find all candidate right corners c1.
            let mut c1 = c0 + 1;
            while c1 < cols {
                work += 1;
                let tr = grid.role_at(r0 as isize, c1 as isize);
                if c1 >= c0 + 2
                    && tr.connects_west_to_left()
                    && tr.connects_south_to_below()
                    && !matches!(tr, CellRole::Arrow(_, _) | CellRole::Marker(_))
                {
                    // Trace South along c0 and c1 simultaneously.
                    let mut r1 = r0 + 1;
                    while r1 < rows {
                        work += 1;
                        let bl = grid.role_at(r1 as isize, c0 as isize);
                        let br = grid.role_at(r1 as isize, c1 as isize);
                        let min_h = if matches!(tl, CellRole::RoundCorner(_))
                            && matches!(tr, CellRole::RoundCorner(_))
                            && matches!(bl, CellRole::RoundCorner(_))
                            && matches!(br, CellRole::RoundCorner(_))
                        {
                            1
                        } else {
                            2
                        };
                        if r1 >= r0 + min_h
                            && bl.connects_north_to_above()
                            && bl.connects_east_to_right()
                            && br.connects_north_to_above()
                            && br.connects_west_to_left()
                            && !matches!(bl, CellRole::Arrow(_, _) | CellRole::Marker(_))
                            && !matches!(br, CellRole::Arrow(_, _) | CellRole::Marker(_))
                        {
                            work += (c1 - c0) as u64;
                            let bottom_ok = (c0 + 1..c1).all(|cc| {
                                is_horiz_border_cell(grid.role_at(r1 as isize, cc as isize))
                            });
                            if bottom_ok {
                                found.push(BoxShape {
                                    r0,
                                    c0,
                                    r1,
                                    c1,
                                    tl_round: matches!(tl, CellRole::RoundCorner(_)),
                                    tr_round: matches!(tr, CellRole::RoundCorner(_)),
                                    br_round: matches!(br, CellRole::RoundCorner(_)),
                                    bl_round: matches!(bl, CellRole::RoundCorner(_)),
                                    is_container: false,
                                });
                            }
                        }
                        charge_work_step(&mut work, 1024)?;
                        if !is_vert_border_cell(bl) || !is_vert_border_cell(br) {
                            break;
                        }
                        r1 += 1;
                    }
                }
                charge_work_step(&mut work, 1024)?;
                if !is_horiz_border_cell(tr) {
                    break;
                }
                c1 += 1;
            }
        }
    }

    // Mark boxes that strictly enclose another box as containers, filter out
    // redundant sliced composite table spans, and sort outer-to-inner.
    let len = found.len();
    let mut keep = vec![true; len];
    for i in 0..len {
        let (r0, c0, r1, c1) = (found[i].r0, found[i].c0, found[i].r1, found[i].c1);
        let mut encloses_inner = false;
        for (j, bj) in found.iter().enumerate() {
            work += 1;
            if i != j && bj.r0 > r0 && bj.r1 < r1 && bj.c0 > c0 && bj.c1 < c1 {
                encloses_inner = true;
                break;
            }
        }
        charge_work_step(&mut work, 1024)?;
        found[i].is_container = encloses_inner;

        if !encloses_inner {
            let sliced_vert = (c0 + 1..c1).any(|cm| {
                (r0 + 1..r1).all(|rr| is_vert_border_cell(grid.role_at(rr as isize, cm as isize)))
                    && grid.role_at(r0 as isize, cm as isize).has_south()
                    && grid.role_at(r1 as isize, cm as isize).has_north()
            });
            let sliced_horiz = (r0 + 1..r1).any(|rm| {
                (c0 + 1..c1).all(|cc| is_horiz_border_cell(grid.role_at(rm as isize, cc as isize)))
                    && grid.role_at(rm as isize, c0 as isize).has_east()
                    && grid.role_at(rm as isize, c1 as isize).has_west()
            });
            if sliced_vert || sliced_horiz {
                keep[i] = false;
            }
            work += ((c1 - c0) + (r1 - r0)) as u64;
            charge_work_step(&mut work, 1024)?;
        }
    }
    charge_work_step(&mut work, 1)?;

    let mut filtered: Vec<BoxShape> = found
        .into_iter()
        .zip(keep)
        .filter_map(|(b, k)| k.then_some(b))
        .collect();

    filtered.sort_by(|a, b| {
        let area_a = (a.r1 - a.r0) * (a.c1 - a.c0);
        let area_b = (b.r1 - b.r0) * (b.c1 - b.c0);
        area_b
            .cmp(&area_a)
            .then_with(|| a.r0.cmp(&b.r0))
            .then_with(|| a.c0.cmp(&b.c0))
    });
    Ok(filtered)
}

#[derive(Clone, Copy, Debug)]
struct PointedDiamond {
    r0: usize,
    cl: usize,
    mid_r: usize,
    bot_r: usize,
}

/// Detects symmetric closed ASCII/Unicode diamonds (`/\` ... `\/`) and
/// bottom-lined triangles/trapezoids (`/___\`) for clean themed fill.
fn detect_closed_polygons(grid: &DiagramGrid) -> Result<(Vec<PolygonShape>, Vec<PointedDiamond>)> {
    let mut polys = Vec::new();
    let mut pointed_diamonds = Vec::new();
    let rows = grid.rows;
    let cols = grid.cols;
    let mut work = (rows as u64).saturating_mul(cols as u64);
    charge_work_step(&mut work, 1024)?;

    // 1. Symmetric diamonds: top apex `/\` at (r0, c_l, c_r = c_l + 1), or flat top `/--\`
    for r0 in 0..rows {
        for cl in 0..cols {
            if grid.role_at(r0 as isize, cl as isize) != CellRole::DiagSlash {
                continue;
            }
            // Find matching `\` on row r0 (either adjacent `/\`, separated by `-`/`─`,
            // or closed one row above by `____` BottomLine).
            let mut cr = cl + 1;
            let mut flat_top_dash = false;
            let mut flat_top_under = false;
            while cr < cols
                && matches!(grid.role_at(r0 as isize, cr as isize), CellRole::Box(a) if a.w.is_some() && a.e.is_some())
            {
                flat_top_dash = true;
                cr += 1;
                work += 1;
            }
            if cr == cl + 1 && r0 > 0 {
                // Check for flat `____` top on row `r0 - 1`: `/<text>\` on row `r0`
                let mut probe = cl + 1;
                while probe < cols
                    && grid.role_at(r0 as isize - 1, probe as isize) == CellRole::BottomLine
                {
                    probe += 1;
                    work += 1;
                }
                if probe > cl + 1
                    && probe < cols
                    && grid.role_at(r0 as isize, probe as isize) == CellRole::DiagBackslash
                {
                    cr = probe;
                    flat_top_under = true;
                }
            }
            charge_work_step(&mut work, 1024)?;
            if cr >= cols || grid.role_at(r0 as isize, cr as isize) != CellRole::DiagBackslash {
                continue;
            }
            let flat_top = flat_top_dash || flat_top_under;
            // Expand down while left moves (r+1, l-1) with `/` and right moves (r+1, r+1) with `\`.
            let mut k = 0usize;
            while r0 + k + 1 < rows
                && cl > k
                && cr + k + 1 < cols
                && grid.role_at((r0 + k + 1) as isize, (cl - k - 1) as isize) == CellRole::DiagSlash
                && grid.role_at((r0 + k + 1) as isize, (cr + k + 1) as isize)
                    == CellRole::DiagBackslash
            {
                k += 1;
                work += 1;
            }
            let mid_r = r0 + k;
            let left_c = cl - k;
            let right_c = cr + k;

            let top_y = if flat_top_under {
                r0 as f32
            } else if flat_top_dash {
                r0 as f32 + 0.5
            } else {
                r0 as f32
            };

            // Check triangle/trapezoid closed by BottomLine `_` on mid_r.
            work += right_c.saturating_sub(left_c) as u64;
            if (left_c + 1..right_c)
                .all(|cc| grid.role_at(mid_r as isize, cc as isize) == CellRole::BottomLine)
            {
                let bot_y = mid_r as f32 + 1.0;
                let mut pts = Vec::new();
                if flat_top {
                    pts.push((cl as f32 + 1.0, top_y));
                    pts.push((cr as f32, top_y));
                } else {
                    pts.push((cr as f32, top_y));
                }
                pts.push((right_c as f32 + 1.0, bot_y));
                pts.push((left_c as f32, bot_y));
                polys.push(PolygonShape { points: pts });
                charge_work_step(&mut work, 1024)?;
                continue;
            }

            // Otherwise check diamond/hexagon closing downward with `\` on left and `/` on right.
            let mut d = 0usize;
            while mid_r + 1 + d < rows
                && left_c + d <= right_c - d
                && grid.role_at((mid_r + 1 + d) as isize, (left_c + d) as isize)
                    == CellRole::DiagBackslash
                && grid.role_at((mid_r + 1 + d) as isize, (right_c - d) as isize)
                    == CellRole::DiagSlash
            {
                d += 1;
                work += 1;
            }
            if d == k + 1 {
                let bot_r = mid_r + d;
                if flat_top {
                    work += cr.saturating_sub(cl) as u64;
                }
                let bot_flat = flat_top
                    && (cl + 1..cr)
                        .all(|cc| is_horiz_border_cell(grid.role_at(bot_r as isize, cc as isize)));
                if !flat_top || bot_flat {
                    let bot_y = if bot_flat {
                        bot_r as f32 + 0.5
                    } else {
                        bot_r as f32 + 1.0
                    };
                    let mid_y = (mid_r + 1) as f32;
                    let mut pts = Vec::new();
                    if flat_top {
                        pts.push((cl as f32 + 1.0, top_y));
                        pts.push((cr as f32, top_y));
                    } else {
                        pts.push((cr as f32, top_y));
                    }
                    pts.push((right_c as f32 + 1.0, mid_y));
                    if bot_flat {
                        pts.push((cr as f32, bot_y));
                        pts.push((cl as f32 + 1.0, bot_y));
                    } else {
                        pts.push((cr as f32, bot_y));
                    }
                    pts.push((left_c as f32, mid_y));
                    polys.push(PolygonShape { points: pts });
                    if !flat_top {
                        pointed_diamonds.push(PointedDiamond {
                            r0,
                            cl,
                            mid_r,
                            bot_r,
                        });
                    }
                }
            }
            charge_work_step(&mut work, 1024)?;
        }
    }
    charge_work_step(&mut work, 1)?;

    Ok((polys, pointed_diamonds))
}

fn horiz_pattern_at(role: CellRole) -> Option<StrokePattern> {
    match role {
        CellRole::Box(a) if a.w.is_some() || a.e.is_some() => {
            let arm = if a.w.is_some() { a.w } else { a.e };
            Some(match arm {
                ArmStyle::Heavy | ArmStyle::HeavyDashed => StrokePattern::Heavy,
                ArmStyle::Double => StrokePattern::Double,
                ArmStyle::Dashed => StrokePattern::Dashed,
                _ => StrokePattern::Solid,
            })
        }
        CellRole::DoubleHoriz => Some(StrokePattern::Double),
        CellRole::DashedHoriz => Some(StrokePattern::Dashed),
        _ => None,
    }
}

fn vert_pattern_at(role: CellRole) -> Option<StrokePattern> {
    match role {
        CellRole::Box(a) if a.n.is_some() || a.s.is_some() => {
            let arm = if a.n.is_some() { a.n } else { a.s };
            Some(match arm {
                ArmStyle::Heavy | ArmStyle::HeavyDashed => StrokePattern::Heavy,
                ArmStyle::Double => StrokePattern::Double,
                ArmStyle::Dashed => StrokePattern::Dashed,
                _ => StrokePattern::Solid,
            })
        }
        CellRole::DashedVert => Some(StrokePattern::Dotted),
        _ => None,
    }
}

fn is_box_vertical_wall(
    grid: &DiagramGrid,
    boxes: &[BoxShape],
    r: usize,
    c: usize,
    is_left_wall: bool,
) -> bool {
    let matches_role = matches!(
        grid.role_at(r as isize, c as isize),
        CellRole::Box(a) if a.n.is_some() && a.s.is_some()
    );
    if !matches_role {
        return false;
    }
    boxes
        .iter()
        .any(|b| b.r0 < r && r < b.r1 && if is_left_wall { b.c0 == c } else { b.c1 == c })
}

fn right_arrow_snaps_to_wall(grid: &DiagramGrid, boxes: &[BoxShape], r: usize, c: usize) -> bool {
    if c == 0 || c + 2 >= grid.cols {
        return false;
    }
    let ri = r as isize;
    let ci = c as isize;
    let prev = grid.role_at(ri, ci - 1);
    horiz_pattern_at(prev).is_some()
        && prev.has_east()
        && grid.role_at(ri, ci + 1) == CellRole::Empty
        && is_box_vertical_wall(grid, boxes, r, c + 2, true)
}

fn left_arrow_snaps_to_wall(grid: &DiagramGrid, boxes: &[BoxShape], r: usize, c: usize) -> bool {
    if c < 2 || c + 1 >= grid.cols {
        return false;
    }
    let ri = r as isize;
    let ci = c as isize;
    let next = grid.role_at(ri, ci + 1);
    horiz_pattern_at(next).is_some()
        && next.has_west()
        && grid.role_at(ri, ci - 1) == CellRole::Empty
        && is_box_vertical_wall(grid, boxes, r, c - 2, false)
}

fn extract_horizontal_lines(grid: &DiagramGrid, boxes: &[BoxShape], out: &mut Vec<LineSegment>) {
    let rows = grid.rows;
    let cols = grid.cols;

    for r in 0..rows {
        let ri = r as isize;
        let mut c = 0usize;
        while c < cols {
            let role = grid.role_at(ri, c as isize);
            if role == CellRole::BottomLine {
                let c0 = c;
                while c < cols && grid.role_at(ri, c as isize) == CellRole::BottomLine {
                    c += 1;
                }
                let x1 = if grid.role_at(ri, c0 as isize - 1) == CellRole::DiagSlash {
                    (c0 - 1) as f32
                } else if matches!(
                    grid.role_at(ri, c0 as isize - 1),
                    CellRole::Box(a) if a.n.is_some() || a.s.is_some()
                ) {
                    c0 as f32 - 0.5
                } else {
                    c0 as f32
                };
                let x2 = if grid.role_at(ri, c as isize) == CellRole::DiagBackslash {
                    (c + 1) as f32
                } else if matches!(
                    grid.role_at(ri, c as isize),
                    CellRole::Box(a) if a.n.is_some() || a.s.is_some()
                ) {
                    c as f32 + 0.5
                } else {
                    c as f32
                };
                let y = (r + 1) as f32;
                out.push(LineSegment {
                    x1,
                    y1: y,
                    x2,
                    y2: y,
                    pattern: StrokePattern::Solid,
                    horizontal: true,
                    vertical: false,
                });
                continue;
            }

            let Some(mut pat) = horiz_pattern_at(role) else {
                c += 1;
                continue;
            };
            // Check dotted `.` vs dashed `-`:
            if pat == StrokePattern::Dashed && grid.ch_at(ri, c as isize) == Some('.') {
                pat = StrokePattern::Dotted;
            }

            let c0 = c;
            // Only extend run through cells that connect East -> West.
            loop {
                let cur_role = grid.role_at(ri, c as isize);
                let cur_continues_east = cur_role.has_east();
                c += 1;
                if c >= cols || !cur_continues_east {
                    break;
                }
                let next_role = grid.role_at(ri, c as isize);
                let Some(mut next_pat) = horiz_pattern_at(next_role) else {
                    break;
                };
                if next_pat == StrokePattern::Dashed && grid.ch_at(ri, c as isize) == Some('.') {
                    next_pat = StrokePattern::Dotted;
                }
                if next_pat != pat || !next_role.has_west() {
                    break;
                }
            }
            let c1 = c;

            // Compute seamless start X:
            let first_role = grid.role_at(ri, c0 as isize);
            let x1 = if !first_role.has_west() {
                c0 as f32 + 0.5
            } else {
                let left = grid.role_at(ri, c0 as isize - 1);
                match left {
                    CellRole::RoundCorner(CornerKind::TopLeft | CornerKind::BotLeft)
                    | CellRole::Bridge
                    | CellRole::DiagSlash
                    | CellRole::DiagBackslash => c0 as f32,
                    CellRole::Arrow(ArrowDir::Left, _)
                        if c0 >= 1 && left_arrow_snaps_to_wall(grid, boxes, r, c0 - 1) =>
                    {
                        c0 as f32 - 1.5
                    }
                    CellRole::Arrow(_, _) | CellRole::Marker(_) => c0 as f32 - 0.5,
                    CellRole::Box(a) if a.e.is_some() || a.n.is_some() || a.s.is_some() => {
                        c0 as f32 - 0.5
                    }
                    CellRole::Empty
                        if matches!(pat, StrokePattern::Dashed | StrokePattern::Dotted)
                            && matches!(
                                grid.role_at(ri, c0 as isize - 2),
                                CellRole::Box(a) if a.n.is_some() || a.s.is_some() || a.e.is_some()
                            ) =>
                    {
                        c0 as f32 - 1.5
                    }
                    CellRole::DoubleHoriz => c0 as f32 - 0.5,
                    _ => c0 as f32,
                }
            };

            // Compute seamless end X:
            let last_role = grid.role_at(ri, (c1 - 1) as isize);
            let x2 = if !last_role.has_east() {
                (c1 - 1) as f32 + 0.5
            } else {
                let right = grid.role_at(ri, c1 as isize);
                match right {
                    CellRole::RoundCorner(CornerKind::TopRight | CornerKind::BotRight)
                    | CellRole::Bridge
                    | CellRole::DiagSlash
                    | CellRole::DiagBackslash => c1 as f32,
                    CellRole::Arrow(ArrowDir::Right, _)
                        if right_arrow_snaps_to_wall(grid, boxes, r, c1) =>
                    {
                        c1 as f32 + 1.5
                    }
                    CellRole::Arrow(_, _) | CellRole::Marker(_) => c1 as f32 + 0.5,
                    CellRole::Box(a) if a.w.is_some() || a.n.is_some() || a.s.is_some() => {
                        c1 as f32 + 0.5
                    }
                    CellRole::Empty
                        if matches!(pat, StrokePattern::Dashed | StrokePattern::Dotted)
                            && matches!(
                                grid.role_at(ri, c1 as isize + 1),
                                CellRole::Box(a) if a.n.is_some() || a.s.is_some() || a.w.is_some()
                            ) =>
                    {
                        c1 as f32 + 1.5
                    }
                    CellRole::DoubleHoriz => c1 as f32 + 0.5,
                    _ => c1 as f32,
                }
            };

            if x2 > x1 {
                let y = r as f32 + 0.5;
                out.push(LineSegment {
                    x1,
                    y1: y,
                    x2,
                    y2: y,
                    pattern: pat,
                    horizontal: true,
                    vertical: false,
                });
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct DiamondApex {
    other_c: usize,
    apex_x: f32,
}

#[derive(Clone, Copy, Debug)]
struct VerticalStem {
    col: usize,
    r0: usize,
    r1: usize,
    aligned_gx: Option<f32>,
}

fn two_cell_apex_at(
    grid: &DiagramGrid,
    r: usize,
    c: usize,
    left_role: CellRole,
    right_role: CellRole,
) -> Option<DiamondApex> {
    let ri = r as isize;
    let ci = c as isize;
    if grid.role_at(ri, ci) == left_role && grid.role_at(ri, ci + 1) == right_role {
        Some(DiamondApex {
            other_c: c + 1,
            apex_x: (c + 1) as f32,
        })
    } else if c > 0 && grid.role_at(ri, ci - 1) == left_role && grid.role_at(ri, ci) == right_role {
        Some(DiamondApex {
            other_c: c - 1,
            apex_x: c as f32,
        })
    } else {
        None
    }
}

/// Detects a 2-char `\/` bottom apex at `(r, cl)` / `(r, cl + 1)` containing `c`.
fn bottom_apex_at(grid: &DiagramGrid, r: usize, c: usize) -> Option<DiamondApex> {
    two_cell_apex_at(grid, r, c, CellRole::DiagBackslash, CellRole::DiagSlash)
}

/// Detects a 2-char `/\` top apex at `(r, cl)` / `(r, cl + 1)` containing `c`.
fn top_apex_at(grid: &DiagramGrid, r: usize, c: usize) -> Option<DiamondApex> {
    two_cell_apex_at(grid, r, c, CellRole::DiagSlash, CellRole::DiagBackslash)
}

fn is_vert_stem_or_arrow(role: CellRole) -> bool {
    vert_pattern_at(role).is_some()
        || matches!(role, CellRole::Arrow(ArrowDir::Up | ArrowDir::Down, _))
}

fn is_box_side_corner_wall(role: CellRole) -> bool {
    match role {
        CellRole::RoundCorner(_) | CellRole::SideArc(_) => true,
        CellRole::Box(a) => a.w.is_some() != a.e.is_some(),
        _ => false,
    }
}

fn apex_touching_stem_end(
    grid: &DiagramGrid,
    stem_r: usize,
    c: usize,
    step: isize,
    arrow_dir: ArrowDir,
    is_bottom_apex: bool,
) -> Option<f32> {
    let adj_r = stem_r as isize + step;
    if adj_r < 0 || adj_r >= grid.rows as isize {
        return None;
    }
    let find_apex = |r: usize| {
        if is_bottom_apex {
            bottom_apex_at(grid, r, c)
        } else {
            top_apex_at(grid, r, c)
        }
    };
    if let Some(apex) = find_apex(adj_r as usize) {
        return (!is_vert_stem_or_arrow(grid.role_at(stem_r as isize, apex.other_c as isize)))
            .then_some(apex.apex_x);
    }
    let far_r = adj_r + step;
    if far_r >= 0
        && far_r < grid.rows as isize
        && matches!(grid.role_at(adj_r, c as isize), CellRole::Arrow(d, _) if d == arrow_dir)
    {
        return find_apex(far_r as usize).and_then(|apex| {
            let clear = !is_vert_stem_or_arrow(grid.role_at(adj_r, apex.other_c as isize))
                && !is_vert_stem_or_arrow(grid.role_at(stem_r as isize, apex.other_c as isize));
            clear.then_some(apex.apex_x)
        });
    }
    None
}

fn hits_corner_wall_beyond(
    grid: &DiagramGrid,
    stem_r: usize,
    ci: isize,
    step: isize,
    arrow_dir: ArrowDir,
) -> bool {
    let adj = stem_r as isize + step;
    let role = grid.role_at(adj, ci);
    if matches!(role, CellRole::Arrow(d, _) if d == arrow_dir) {
        is_box_side_corner_wall(grid.role_at(adj + step, ci))
    } else {
        is_box_side_corner_wall(role)
    }
}

fn stem_aligned_gx(
    grid: &DiagramGrid,
    c: usize,
    r0: usize,
    r1: usize,
    first_role: CellRole,
    last_role: CellRole,
) -> Option<f32> {
    let ci = c as isize;
    let has_side_corner = (r0..r1).any(|rr| {
        matches!(
            grid.role_at(rr as isize, ci),
            CellRole::Box(a) if a.w.is_some() != a.e.is_some()
        )
    });
    if has_side_corner {
        return None;
    }

    let top_apex = first_role
        .has_north()
        .then(|| apex_touching_stem_end(grid, r0, c, -1, ArrowDir::Up, true))
        .flatten();
    let bot_apex = last_role
        .has_south()
        .then(|| apex_touching_stem_end(grid, r1 - 1, c, 1, ArrowDir::Down, false))
        .flatten();

    let hits_wall_at_top =
        first_role.has_north() && hits_corner_wall_beyond(grid, r0, ci, -1, ArrowDir::Up);
    let hits_wall_at_bot = (last_role.has_south() || last_role == CellRole::Bridge)
        && hits_corner_wall_beyond(grid, r1 - 1, ci, 1, ArrowDir::Down);

    match (top_apex, bot_apex) {
        (Some(a), Some(b)) if (a - b).abs() < 0.01 => Some(a),
        (Some(a), None) if !hits_wall_at_bot => Some(a),
        (None, Some(b)) if !hits_wall_at_top => Some(b),
        _ => None,
    }
}

fn extract_vertical_lines(grid: &DiagramGrid, out: &mut Vec<LineSegment>) -> Vec<VerticalStem> {
    let rows = grid.rows;
    let cols = grid.cols;
    let mut stems = Vec::new();

    for c in 0..cols {
        let ci = c as isize;
        let mut r = 0usize;
        while r < rows {
            let role = grid.role_at(r as isize, ci);
            let Some(pat) = vert_pattern_at(role) else {
                r += 1;
                continue;
            };

            let r0 = r;
            loop {
                let cur_role = grid.role_at(r as isize, ci);
                let cur_continues_south = cur_role.has_south() || cur_role == CellRole::Bridge;
                r += 1;
                if r >= rows || !cur_continues_south {
                    break;
                }
                let next_role = grid.role_at(r as isize, ci);
                // Allow vertical stroke to pass seamlessly under a Bridge hop.
                if next_role == CellRole::Bridge {
                    let after_bridge = grid.role_at(r as isize + 1, ci);
                    if vert_pattern_at(after_bridge) == Some(pat) && after_bridge.has_north() {
                        continue;
                    }
                    break;
                }
                let Some(next_pat) = vert_pattern_at(next_role) else {
                    break;
                };
                if next_pat != pat || !next_role.has_north() {
                    break;
                }
            }
            let r1 = r;

            let first_role = grid.role_at(r0 as isize, ci);
            let y1 = if !first_role.has_north() {
                r0 as f32 + 0.5
            } else {
                let above = grid.role_at(r0 as isize - 1, ci);
                match above {
                    CellRole::RoundCorner(CornerKind::TopLeft | CornerKind::TopRight)
                    | CellRole::SideArc(_)
                    | CellRole::BottomLine => r0 as f32,
                    CellRole::Arrow(_, _) | CellRole::Marker(_) => r0 as f32 - 0.5,
                    CellRole::Box(a) if a.s.is_some() || a.w.is_some() || a.e.is_some() => {
                        r0 as f32 - 0.5
                    }
                    CellRole::DoubleHoriz => r0 as f32 - 0.5,
                    _ => r0 as f32,
                }
            };

            let last_role = grid.role_at((r1 - 1) as isize, ci);
            let y2 = if !last_role.has_south() && last_role != CellRole::Bridge {
                (r1 - 1) as f32 + 0.5
            } else {
                let below = grid.role_at(r1 as isize, ci);
                match below {
                    CellRole::RoundCorner(CornerKind::BotLeft | CornerKind::BotRight)
                    | CellRole::SideArc(_) => r1 as f32,
                    CellRole::BottomLine => r1 as f32 + 1.0,
                    CellRole::Arrow(_, _) | CellRole::Marker(_) => r1 as f32 + 0.5,
                    CellRole::Box(a) if a.n.is_some() || a.w.is_some() || a.e.is_some() => {
                        r1 as f32 + 0.5
                    }
                    CellRole::DoubleHoriz => r1 as f32 + 0.5,
                    _ => r1 as f32,
                }
            };

            if y2 > y1 {
                let aligned_gx = stem_aligned_gx(grid, c, r0, r1, first_role, last_role);
                let x = aligned_gx.unwrap_or(c as f32 + 0.5);
                out.push(LineSegment {
                    x1: x,
                    y1,
                    x2: x,
                    y2,
                    pattern: pat,
                    horizontal: false,
                    vertical: true,
                });
                stems.push(VerticalStem {
                    col: c,
                    r0,
                    r1,
                    aligned_gx,
                });
            }
        }
    }

    stems
}

fn extract_diagonal_lines(grid: &DiagramGrid, out: &mut Vec<LineSegment>) {
    let rows = grid.rows;
    let cols = grid.cols;

    // 1. Anti-diagonal `/` (SW to NE, stepping r-1, c+1)
    let mut visited_slash = vec![false; rows * cols];
    for r in 0..rows {
        for c in 0..cols {
            let idx = r * cols + c;
            if visited_slash[idx] {
                continue;
            }
            let role = grid.role_at(r as isize, c as isize);
            if !matches!(role, CellRole::DiagSlash | CellRole::DiagCross) {
                continue;
            }
            // Walk to bottom-left start of this anti-diagonal run
            let mut sr = r;
            let mut sc = c;
            while sr + 1 < rows && sc >= 1 {
                let nr = sr + 1;
                let nc = sc - 1;
                if matches!(
                    grid.role_at(nr as isize, nc as isize),
                    CellRole::DiagSlash | CellRole::DiagCross
                ) {
                    sr = nr;
                    sc = nc;
                } else {
                    break;
                }
            }
            // Walk NE to find end
            let mut er = sr;
            let mut ec = sc;
            visited_slash[sr * cols + sc] = true;
            while er >= 1 && ec + 1 < cols {
                let nr = er - 1;
                let nc = ec + 1;
                if matches!(
                    grid.role_at(nr as isize, nc as isize),
                    CellRole::DiagSlash | CellRole::DiagCross
                ) {
                    er = nr;
                    ec = nc;
                    visited_slash[er * cols + ec] = true;
                } else {
                    break;
                }
            }

            let mut x1 = sc as f32;
            let mut y1 = (sr + 1) as f32;
            let mut x2 = (ec + 1) as f32;
            let mut y2 = er as f32;

            // Snap endpoints smoothly onto abutting horizontal `-` / `─` or `+` / `o` / `^` / `v`
            if grid.role_at(sr as isize, sc as isize - 1).has_east()
                && !matches!(
                    grid.role_at(sr as isize, sc as isize - 1),
                    CellRole::DiagSlash | CellRole::DiagBackslash
                )
            {
                y1 = sr as f32 + 0.5;
            } else if matches!(
                grid.role_at(sr as isize + 1, sc as isize - 1),
                CellRole::Box(a) if a.ne
            ) || matches!(
                grid.role_at(sr as isize + 1, sc as isize - 1),
                CellRole::Marker(_) | CellRole::Arrow(ArrowDir::Down, _)
            ) {
                x1 -= 0.5;
                y1 += 0.5;
            }

            if grid.role_at(er as isize, ec as isize + 1).has_west()
                && !matches!(
                    grid.role_at(er as isize, ec as isize + 1),
                    CellRole::DiagSlash | CellRole::DiagBackslash
                )
            {
                y2 = er as f32 + 0.5;
            } else if matches!(
                grid.role_at(er as isize - 1, ec as isize + 1),
                CellRole::Box(a) if a.sw
            ) || matches!(
                grid.role_at(er as isize - 1, ec as isize + 1),
                CellRole::Marker(_) | CellRole::Arrow(ArrowDir::Up, _)
            ) {
                x2 += 0.5;
                y2 -= 0.5;
            }

            out.push(LineSegment {
                x1,
                y1,
                x2,
                y2,
                pattern: StrokePattern::Solid,
                horizontal: false,
                vertical: false,
            });
        }
    }

    // 2. Main-diagonal `\` (NW to SE, stepping r+1, c+1)
    let mut visited_bslash = vec![false; rows * cols];
    for r in 0..rows {
        for c in 0..cols {
            let idx = r * cols + c;
            if visited_bslash[idx] {
                continue;
            }
            let role = grid.role_at(r as isize, c as isize);
            if !matches!(role, CellRole::DiagBackslash | CellRole::DiagCross) {
                continue;
            }
            let mut sr = r;
            let mut sc = c;
            while sr >= 1 && sc >= 1 {
                let nr = sr - 1;
                let nc = sc - 1;
                if matches!(
                    grid.role_at(nr as isize, nc as isize),
                    CellRole::DiagBackslash | CellRole::DiagCross
                ) {
                    sr = nr;
                    sc = nc;
                } else {
                    break;
                }
            }
            let mut er = sr;
            let mut ec = sc;
            visited_bslash[sr * cols + sc] = true;
            while er + 1 < rows && ec + 1 < cols {
                let nr = er + 1;
                let nc = ec + 1;
                if matches!(
                    grid.role_at(nr as isize, nc as isize),
                    CellRole::DiagBackslash | CellRole::DiagCross
                ) {
                    er = nr;
                    ec = nc;
                    visited_bslash[er * cols + ec] = true;
                } else {
                    break;
                }
            }

            let mut x1 = sc as f32;
            let mut y1 = sr as f32;
            let mut x2 = (ec + 1) as f32;
            let mut y2 = (er + 1) as f32;

            if grid.role_at(sr as isize, sc as isize - 1).has_east()
                && !matches!(
                    grid.role_at(sr as isize, sc as isize - 1),
                    CellRole::DiagSlash | CellRole::DiagBackslash
                )
            {
                y1 = sr as f32 + 0.5;
            } else if matches!(
                grid.role_at(sr as isize - 1, sc as isize - 1),
                CellRole::Box(a) if a.se
            ) || matches!(
                grid.role_at(sr as isize - 1, sc as isize - 1),
                CellRole::Marker(_) | CellRole::Arrow(ArrowDir::Up, _)
            ) {
                x1 -= 0.5;
                y1 -= 0.5;
            }

            if grid.role_at(er as isize, ec as isize + 1).has_west()
                && !matches!(
                    grid.role_at(er as isize, ec as isize + 1),
                    CellRole::DiagSlash | CellRole::DiagBackslash
                )
            {
                y2 = er as f32 + 0.5;
            } else if matches!(
                grid.role_at(er as isize + 1, ec as isize + 1),
                CellRole::Box(a) if a.nw
            ) || matches!(
                grid.role_at(er as isize + 1, ec as isize + 1),
                CellRole::Marker(_) | CellRole::Arrow(ArrowDir::Down, _)
            ) {
                x2 += 0.5;
                y2 += 0.5;
            }

            out.push(LineSegment {
                x1,
                y1,
                x2,
                y2,
                pattern: StrokePattern::Solid,
                horizontal: false,
                vertical: false,
            });
        }
    }
}

fn extract_arcs(grid: &DiagramGrid) -> Vec<ArcElem> {
    let mut arcs = Vec::new();
    for r in 0..grid.rows {
        for c in 0..grid.cols {
            let ri = r as isize;
            let ci = c as isize;
            match grid.role_at(ri, ci) {
                CellRole::RoundCorner(CornerKind::TopLeft) => {
                    let kind = if grid.role_at(ri + 1, ci - 1) == CellRole::DiagSlash
                        && !grid.role_at(ri + 1, ci).has_north()
                    {
                        ArcShapeKind::CornerDiagSlashTopLeft
                    } else {
                        ArcShapeKind::Corner(CornerKind::TopLeft)
                    };
                    arcs.push(ArcElem { r, c, kind });
                }
                CellRole::RoundCorner(CornerKind::TopRight) => {
                    let kind = if grid.role_at(ri + 1, ci + 1) == CellRole::DiagBackslash
                        && !grid.role_at(ri + 1, ci).has_north()
                    {
                        ArcShapeKind::CornerDiagBackslashTopRight
                    } else {
                        ArcShapeKind::Corner(CornerKind::TopRight)
                    };
                    arcs.push(ArcElem { r, c, kind });
                }
                CellRole::RoundCorner(CornerKind::BotLeft) => {
                    let kind = if grid.role_at(ri - 1, ci - 1) == CellRole::DiagBackslash
                        && !grid.role_at(ri - 1, ci).has_south()
                    {
                        ArcShapeKind::CornerDiagBackslashBotLeft
                    } else {
                        ArcShapeKind::Corner(CornerKind::BotLeft)
                    };
                    arcs.push(ArcElem { r, c, kind });
                }
                CellRole::RoundCorner(CornerKind::BotRight) => {
                    let kind = if grid.role_at(ri - 1, ci + 1) == CellRole::DiagSlash
                        && !grid.role_at(ri - 1, ci).has_south()
                    {
                        ArcShapeKind::CornerDiagSlashBotRight
                    } else {
                        ArcShapeKind::Corner(CornerKind::BotRight)
                    };
                    arcs.push(ArcElem { r, c, kind });
                }
                CellRole::SideArc(side) => arcs.push(ArcElem {
                    r,
                    c,
                    kind: ArcShapeKind::Side(side),
                }),
                CellRole::Bridge => arcs.push(ArcElem {
                    r,
                    c,
                    kind: ArcShapeKind::Bridge,
                }),
                _ => {}
            }
        }
    }
    arcs
}

fn extract_arrows(
    grid: &DiagramGrid,
    boxes: &[BoxShape],
    vert_stems: &[VerticalStem],
) -> Result<Vec<ArrowElem>> {
    let mut arrows = Vec::new();
    let mut work = 0u64;
    for r in 0..grid.rows {
        for c in 0..grid.cols {
            let ri = r as isize;
            let ci = c as isize;
            if let CellRole::Arrow(dir, style) = grid.role_at(ri, ci) {
                let (touches_wall, touches_bottom_line, double_shaft, horiz_snap_gx) = match dir {
                    ArrowDir::Right => {
                        let adj_wall =
                            matches!(
                                grid.role_at(ri, ci + 1),
                                CellRole::Box(a) if a.n.is_some() || a.s.is_some()
                            ) || matches!(grid.role_at(ri, ci + 1), CellRole::RoundCorner(_));
                        let snap = !adj_wall && right_arrow_snaps_to_wall(grid, boxes, r, c);
                        if !adj_wall {
                            work += boxes.len() as u64;
                        }
                        let dbl = grid.role_at(ri, ci - 1) == CellRole::DoubleHoriz;
                        (
                            adj_wall || snap,
                            false,
                            dbl,
                            snap.then(|| (c + 1) as f32 + 0.5),
                        )
                    }
                    ArrowDir::Left => {
                        let adj_wall =
                            matches!(
                                grid.role_at(ri, ci - 1),
                                CellRole::Box(a) if a.n.is_some() || a.s.is_some()
                            ) || matches!(grid.role_at(ri, ci - 1), CellRole::RoundCorner(_));
                        let snap = !adj_wall && left_arrow_snaps_to_wall(grid, boxes, r, c);
                        if !adj_wall {
                            work += boxes.len() as u64;
                        }
                        let dbl = grid.role_at(ri, ci + 1) == CellRole::DoubleHoriz;
                        (
                            adj_wall || snap,
                            false,
                            dbl,
                            snap.then(|| (c - 1) as f32 + 0.5),
                        )
                    }
                    ArrowDir::Up => {
                        let above = grid.role_at(ri - 1, ci);
                        let wall =
                            matches!(
                                above,
                                CellRole::Box(a) if a.w.is_some() || a.e.is_some()
                            ) || matches!(above, CellRole::RoundCorner(_) | CellRole::DoubleHoriz);
                        let bot = above == CellRole::BottomLine;
                        (wall, bot, false, None)
                    }
                    ArrowDir::Down => {
                        let below = grid.role_at(ri + 1, ci);
                        let wall =
                            matches!(
                                below,
                                CellRole::Box(a) if a.w.is_some() || a.e.is_some()
                            ) || matches!(below, CellRole::RoundCorner(_) | CellRole::DoubleHoriz);
                        (wall, false, false, None)
                    }
                };
                let gx = match dir {
                    ArrowDir::Up | ArrowDir::Down => {
                        work += vert_stems.len() as u64;
                        let attached_stem = match dir {
                            ArrowDir::Up => vert_stems
                                .iter()
                                .find(|s| s.col == c && s.r0 == r + 1)
                                .or_else(|| vert_stems.iter().find(|s| s.col == c && s.r1 == r)),
                            ArrowDir::Down => vert_stems
                                .iter()
                                .find(|s| s.col == c && s.r1 == r)
                                .or_else(|| {
                                    vert_stems.iter().find(|s| s.col == c && s.r0 == r + 1)
                                }),
                            ArrowDir::Left | ArrowDir::Right => None,
                        };
                        if let Some(stem) = attached_stem {
                            stem.aligned_gx.unwrap_or(c as f32 + 0.5)
                        } else {
                            let mut aligned = None;
                            if r > 0
                                && let Some(apex) = bottom_apex_at(grid, r - 1, c)
                                && !is_vert_stem_or_arrow(grid.role_at(ri, apex.other_c as isize))
                            {
                                aligned = Some(apex.apex_x);
                            }
                            if aligned.is_none()
                                && r + 1 < grid.rows
                                && let Some(apex) = top_apex_at(grid, r + 1, c)
                                && !is_vert_stem_or_arrow(grid.role_at(ri, apex.other_c as isize))
                            {
                                aligned = Some(apex.apex_x);
                            }
                            aligned.unwrap_or(c as f32 + 0.5)
                        }
                    }
                    ArrowDir::Left | ArrowDir::Right => horiz_snap_gx.unwrap_or(c as f32 + 0.5),
                };
                arrows.push(ArrowElem {
                    r,
                    gx,
                    dir,
                    style,
                    touches_wall,
                    touches_bottom_line,
                    double_shaft,
                });
                charge_work_step(&mut work, 1024)?;
            }
        }
    }
    charge_work_step(&mut work, 1)?;
    Ok(arrows)
}

fn extract_markers(grid: &DiagramGrid) -> Vec<MarkerElem> {
    let mut markers = Vec::new();
    for r in 0..grid.rows {
        for c in 0..grid.cols {
            if let CellRole::Marker(kind) = grid.role_at(r as isize, c as isize) {
                markers.push(MarkerElem { r, c, kind });
            }
        }
    }
    markers
}

#[derive(Clone, Debug)]
struct RawTextSpan {
    col_start: usize,
    col_end: usize,
    text: String,
    wide_char_count: usize,
}

fn is_wall_role(role: CellRole) -> bool {
    role.is_structural()
}

fn is_vertical_border(role: CellRole) -> bool {
    matches!(role, CellRole::Box(a) if a.n.is_some() || a.s.is_some())
        || matches!(
            role,
            CellRole::SideArc(_)
                | CellRole::DashedVert
                | CellRole::DiagSlash
                | CellRole::DiagBackslash
        )
}

struct TextCandidate {
    elem: TextElem,
    innermost_box: Option<usize>,
    sole_in_box: bool,
    col_start: usize,
    pad_r: usize,
    start_x: f32,
    start_rem: f32,
}

fn extract_texts(grid: &DiagramGrid, boxes: &[BoxShape]) -> Result<Vec<TextElem>> {
    let rows = grid.rows;
    let cols = grid.cols;
    let mut candidates: Vec<TextCandidate> = Vec::new();
    let mut work = 0u64;

    for r in 0..rows {
        let ri = r as isize;
        let mut row_spans: Vec<RawTextSpan> = Vec::new();
        let mut c = 0usize;

        while c < cols {
            if grid.role_at(ri, c as isize) != CellRole::Text {
                c += 1;
                continue;
            }
            let col_start = c;
            let mut text = String::new();
            let mut wide_char_count = 0usize;
            let mut col_end = c;

            while c < cols {
                let cell = grid.cell(r, c);
                let role = cell.role();
                if role == CellRole::Text {
                    if let Some(ch) = cell.ch {
                        text.push(ch);
                        if cell.width == 2 || is_wide_codepoint(ch as u32) {
                            wide_char_count += 1;
                        }
                        if let Some(comb) = &cell.combining {
                            text.push_str(comb);
                        }
                    }
                    c += (cell.width.max(1)) as usize;
                    col_end = c;
                } else if role == CellRole::Empty
                    && c + 1 < cols
                    && grid.role_at(ri, c as isize + 1) == CellRole::Text
                {
                    // Single space within a phrase/label stays in one text span.
                    text.push(' ');
                    c += 1;
                } else {
                    break;
                }
            }

            if !text.trim().is_empty() {
                row_spans.push(RawTextSpan {
                    col_start,
                    col_end,
                    text,
                    wide_char_count,
                });
            }
        }

        for (idx, span) in row_spans.iter().enumerate() {
            work += boxes.len() as u64;
            charge_work_step(&mut work, 1024)?;
            // Find nearest structural borders left and right on row `r`.
            let left_wall = (0..span.col_start)
                .rev()
                .find(|&cc| is_wall_role(grid.role_at(ri, cc as isize)));
            let right_wall =
                (span.col_end..cols).find(|&cc| is_wall_role(grid.role_at(ri, cc as isize)));

            let shares_compartment_left =
                idx > 0 && left_wall.is_none_or(|lw| row_spans[idx - 1].col_end > lw);
            let shares_compartment_right = idx + 1 < row_spans.len()
                && right_wall.is_none_or(|rw| row_spans[idx + 1].col_start < rw);
            let sole_in_compartment = !shares_compartment_left && !shares_compartment_right;

            let link_url = extract_safe_link_token(&span.text);
            let innermost_box = boxes
                .iter()
                .enumerate()
                .rev()
                .find(|(_, b)| {
                    b.r0 < r && r < b.r1 && b.c0 < span.col_start && span.col_end <= b.c1
                })
                .map(|(bi, _)| bi);

            let mut sole_in_box = false;
            let mut pad_r_val = 0usize;
            let mut start_x_val = span.col_start as f32;
            let mut start_rem_val = 0.8_f32;

            let (gx, anchor, max_width_cells) = match (left_wall, right_wall) {
                (Some(lw), Some(rw)) if sole_in_compartment => {
                    let lw_role = grid.role_at(ri, lw as isize);
                    let rw_role = grid.role_at(ri, rw as isize);
                    let min_x = match lw_role {
                        CellRole::DiagSlash | CellRole::DiagBackslash => (lw + 1) as f32 + 0.15,
                        _ => lw as f32 + 0.85,
                    };
                    let max_x = match rw_role {
                        CellRole::DiagSlash | CellRole::DiagBackslash => rw as f32 - 0.15,
                        _ => rw as f32 + 0.15,
                    };
                    let avail = (max_x - min_x).max(0.8);
                    let pad_l = span.col_start.saturating_sub(lw + 1);
                    let pad_r = rw.saturating_sub(span.col_end);
                    let start_x = (span.col_start as f32).max(min_x);
                    let rem = (max_x - start_x).max(0.8);
                    if let Some(bi) = innermost_box {
                        sole_in_box = lw == boxes[bi].c0 && rw == boxes[bi].c1;
                    }
                    pad_r_val = pad_r;
                    start_x_val = start_x;
                    start_rem_val = rem;

                    let both_vert = is_vertical_border(lw_role) && is_vertical_border(rw_role);
                    let is_inline_arrow_label = !both_vert
                        && pad_l <= 2
                        && pad_r <= 2
                        && (lw_role.has_east() || rw_role.has_west());

                    if is_inline_arrow_label
                        || (pad_l.abs_diff(pad_r) <= 2 && (pad_l >= 1 || pad_r == 0))
                    {
                        ((min_x + max_x) * 0.5, TextAnchor::Middle, Some(avail))
                    } else if pad_l >= 3 && pad_r <= 1 {
                        (max_x, TextAnchor::End, Some(avail))
                    } else {
                        (start_x, TextAnchor::Start, Some(rem))
                    }
                }
                _ => {
                    // Check if centered directly above or below a vertical lifeline/stem (sequence diagram)
                    let stem_under = (span.col_start..span.col_end).any(|cc| {
                        is_vertical_border(grid.role_at(ri + 1, cc as isize))
                            || is_vertical_border(grid.role_at(ri - 1, cc as isize))
                    });
                    let next_obstacle_col =
                        [right_wall, row_spans.get(idx + 1).map(|s| s.col_start)]
                            .into_iter()
                            .flatten()
                            .min();

                    let prev_obstacle_col = [
                        left_wall.map(|w| w + 1),
                        idx.checked_sub(1).map(|p| row_spans[p].col_end),
                    ]
                    .into_iter()
                    .flatten()
                    .max();

                    if stem_under {
                        let mid = (span.col_start + span.col_end) as f32 * 0.5;
                        let max_half = [
                            prev_obstacle_col.map(|p| (mid - p as f32 - 0.3).max(0.5)),
                            next_obstacle_col.map(|n| (n as f32 - mid - 0.3).max(0.5)),
                        ]
                        .into_iter()
                        .flatten()
                        .fold(f32::MAX, f32::min);
                        let max_w = if max_half < f32::MAX {
                            Some((max_half * 2.0).max(1.0))
                        } else {
                            None
                        };
                        (mid, TextAnchor::Middle, max_w)
                    } else {
                        let start_x = span.col_start as f32;
                        let max_w =
                            next_obstacle_col.map(|n| ((n as f32) - start_x - 0.25).max(0.8));
                        (start_x, TextAnchor::Start, max_w)
                    }
                }
            };

            candidates.push(TextCandidate {
                elem: TextElem {
                    row: r,
                    gx,
                    gy: r as f32 + 0.5,
                    anchor,
                    max_width_cells,
                    text: span.text.clone(),
                    wide_char_count: span.wide_char_count,
                    link_url,
                },
                innermost_box,
                sole_in_box,
                col_start: span.col_start,
                pad_r: pad_r_val,
                start_x: start_x_val,
                start_rem: start_rem_val,
            });
        }
    }

    // Keep multi-line left-padded boxes consistent: when every line inside an
    // innermost BoxShape is single-span starting at `b.c0 + 2` (`pad_l == 1`)
    // and at least one line has `pad_r >= 4`, anchor all lines at `Start`.
    for (bi, b) in boxes.iter().enumerate() {
        work += candidates.len() as u64;
        charge_work_step(&mut work, 1024)?;
        let in_box: Vec<usize> = candidates
            .iter()
            .enumerate()
            .filter_map(|(ti, tc)| (tc.innermost_box == Some(bi)).then_some(ti))
            .collect();
        let should_force_start = in_box.len() >= 2
            && in_box.iter().all(|&ti| {
                let tc = &candidates[ti];
                tc.sole_in_box && tc.col_start == b.c0 + 2
            })
            && in_box.iter().any(|&ti| candidates[ti].pad_r >= 4);
        if should_force_start {
            for ti in in_box {
                let tc = &mut candidates[ti];
                tc.elem.gx = tc.start_x;
                tc.elem.anchor = TextAnchor::Start;
                tc.elem.max_width_cells = Some(tc.start_rem);
            }
        }
    }
    charge_work_step(&mut work, 1)?;

    Ok(candidates.into_iter().map(|c| c.elem).collect())
}

fn center_pointed_diamond_texts(texts: &mut [TextElem], diamonds: &[PointedDiamond]) -> Result<()> {
    let mut work = (diamonds.len() as u64).saturating_mul(texts.len() as u64);
    charge_work_step(&mut work, 1)?;
    for d in diamonds {
        if d.bot_r <= d.r0 + 1 {
            continue;
        }
        let mut inside_indices = Vec::new();
        for (idx, t) in texts.iter().enumerate() {
            if t.row <= d.r0 || t.row >= d.bot_r {
                continue;
            }
            let step = if t.row <= d.mid_r {
                t.row - d.r0
            } else {
                d.bot_r - t.row
            };
            let lw = d.cl - step;
            let rw = d.cl + 1 + step;
            if t.gx > lw as f32 + 0.5 && t.gx < rw as f32 + 0.5 {
                inside_indices.push(idx);
            }
        }
        if inside_indices.len() == 1 {
            let t = &mut texts[inside_indices[0]];
            if (t.row == d.mid_r || t.row == d.mid_r + 1) && t.anchor == TextAnchor::Middle {
                t.gy = (d.mid_r + 1) as f32;
            }
        }
    }
    Ok(())
}

fn extract_safe_link_token(text: &str) -> Option<String> {
    for raw_tok in text.split_whitespace() {
        let tok = raw_tok.trim_matches(|c: char| {
            matches!(c, '(' | ')' | '[' | ']' | '<' | '>' | ',' | ';' | '"')
        });
        if (tok.starts_with("https://") || tok.starts_with("http://"))
            && super::super::diagram::chrome::is_safe_link_url(tok)
        {
            return Some(tok.to_string());
        }
    }
    None
}
