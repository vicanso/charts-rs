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

//! Deterministic Fruchterman–Reingold force-directed and circular layout.

#[cfg(any(test, feature = "dot"))]
use super::PositionedNode;
use crate::charts::limits;

#[cfg(any(test, feature = "dot"))]
const CANVAS_PAD: f32 = 24.0;

const LARGE_FORCE_THRESHOLD: usize = 128;

/// Computes `dx.hypot(dy)` using hardware `f64` `sqrt` without `libm::hypotf`
/// call overhead while matching `f32::hypot` rounding on finite coordinates.
#[inline]
fn hypot_f32(dx: f32, dy: f32) -> f32 {
    let x = dx as f64;
    let y = dy as f64;
    (x * x + y * y).sqrt() as f32
}

/// Applies spring attraction along `edges` and advances `xs`/`ys` within `temp`.
#[inline]
fn apply_edges_and_step<const EXACT_HYPOT: bool>(
    xs: &mut [f32],
    ys: &mut [f32],
    dx: &mut [f32],
    dy: &mut [f32],
    edges: &[(usize, usize)],
    k: f32,
    temp: f32,
) {
    let n = xs.len();
    for &(a, b) in edges {
        if a >= n || b >= n || a == b {
            continue;
        }
        let ddx = xs[a] - xs[b];
        let ddy = ys[a] - ys[b];
        let raw_dist = if EXACT_HYPOT {
            hypot_f32(ddx, ddy)
        } else {
            (ddx * ddx + ddy * ddy).sqrt()
        };
        let dist = raw_dist.max(0.01);
        let force = dist * dist / k;
        let ux = ddx / dist * force;
        let uy = ddy / dist * force;
        dx[a] -= ux;
        dy[a] -= uy;
        dx[b] += ux;
        dy[b] += uy;
    }
    for i in 0..n {
        let d = if EXACT_HYPOT {
            hypot_f32(dx[i], dy[i])
        } else {
            (dx[i] * dx[i] + dy[i] * dy[i]).sqrt()
        };
        if d > 0.0 {
            let step = d.min(temp);
            xs[i] += dx[i] / d * step;
            ys[i] += dy[i] / d * step;
        }
    }
}

/// Computes normalized `(xs, ys)` node positions inside `[0, cw] x [0, ch]`.
///
/// Seeds points deterministically around a circle, optionally runs
/// Fruchterman–Reingold relaxation (capped cleanly on very large graphs), and
/// scales the resulting bounding box into the padded content area.
#[allow(clippy::too_many_arguments)]
pub(crate) fn layout_points(
    n: usize,
    edges: &[(usize, usize)],
    cw: f32,
    ch: f32,
    max_r: f32,
    label_reserve_h: f32,
    circular: bool,
    iterations: usize,
) -> (Vec<f32>, Vec<f32>) {
    let mut xs = vec![0.0_f32; n];
    let mut ys = vec![0.0_f32; n];
    if n == 0 {
        return (xs, ys);
    }

    let cx = cw / 2.0;
    let cy = ch / 2.0;
    let init_r = (cw.min(ch) / 2.0 - max_r).max(1.0);
    for i in 0..n {
        let a = std::f32::consts::TAU * i as f32 / n as f32;
        xs[i] = cx + init_r * a.cos();
        ys[i] = cy + init_r * a.sin();
    }

    let capped_iters = if n > 1_200 {
        iterations.min(20)
    } else if n > 500 {
        iterations.min(40)
    } else {
        iterations
    };

    if !circular && n > 1 {
        let area = cw * ch;
        let k = (area / n as f32).sqrt().max(1.0);
        let k2 = k * k;
        let mut dx = vec![0.0_f32; n];
        let mut dy = vec![0.0_f32; n];
        if n <= LARGE_FORCE_THRESHOLD {
            for iter in 0..capped_iters {
                let units = ((n * n.saturating_sub(1)) / 2 + edges.len() + n).max(1) as u64;
                if !limits::charge_work(units) {
                    break;
                }
                dx.fill(0.0);
                dy.fill(0.0);
                for i in 0..n {
                    for j in (i + 1)..n {
                        let ddx = xs[i] - xs[j];
                        let ddy = ys[i] - ys[j];
                        let dist = hypot_f32(ddx, ddy).max(0.01);
                        let force = k2 / dist;
                        let ux = ddx / dist * force;
                        let uy = ddy / dist * force;
                        dx[i] += ux;
                        dy[i] += uy;
                        dx[j] -= ux;
                        dy[j] -= uy;
                    }
                }
                let temp = cw.max(ch) * 0.1 * (1.0 - iter as f32 / capped_iters.max(1) as f32);
                apply_edges_and_step::<true>(&mut xs, &mut ys, &mut dx, &mut dy, edges, k, temp);
            }
        } else {
            // Deterministic CSR spatial grid for large graphs (n > 128).
            let mut node_cell = vec![0usize; n];
            let mut order = vec![0usize; n];
            let mut counts: Vec<usize> = Vec::new();
            let mut offsets: Vec<usize> = Vec::new();
            let mut write_pos: Vec<usize> = Vec::new();
            let reach = (3.0 * k).max(1.0);
            let reach2 = reach * reach;
            'iter_loop: for iter in 0..capped_iters {
                dx.fill(0.0);
                dy.fill(0.0);

                let (mut min_x, mut max_x, mut min_y, mut max_y) =
                    (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
                for i in 0..n {
                    min_x = min_x.min(xs[i]);
                    max_x = max_x.max(xs[i]);
                    min_y = min_y.min(ys[i]);
                    max_y = max_y.max(ys[i]);
                }
                let span_x = (max_x - min_x).max(1.0);
                let span_y = (max_y - min_y).max(1.0);
                let cell = reach.max(span_x / 128.0).max(span_y / 128.0);
                let inv_cell = 1.0 / cell;
                let cols = ((span_x * inv_cell).floor() as usize + 1).min(129);
                let rows = ((span_y * inv_cell).floor() as usize + 1).min(129);
                let num_cells = cols * rows;
                if !limits::charge_work((n * 2 + num_cells + edges.len()).max(1) as u64) {
                    break 'iter_loop;
                }

                counts.clear();
                counts.resize(num_cells, 0);
                for i in 0..n {
                    let cx_i = (((xs[i] - min_x) * inv_cell).floor() as usize).min(cols - 1);
                    let cy_i = (((ys[i] - min_y) * inv_cell).floor() as usize).min(rows - 1);
                    let c = cy_i * cols + cx_i;
                    node_cell[i] = c;
                    counts[c] += 1;
                }
                offsets.resize(num_cells + 1, 0);
                write_pos.resize(num_cells, 0);
                let mut sum = 0usize;
                for c in 0..num_cells {
                    offsets[c] = sum;
                    write_pos[c] = sum;
                    sum += counts[c];
                }
                offsets[num_cells] = sum;
                for (i, &c) in node_cell.iter().enumerate() {
                    order[write_pos[c]] = i;
                    write_pos[c] += 1;
                }

                for i in 0..n {
                    let c = node_cell[i];
                    let cx_i = c % cols;
                    let cy_i = c / cols;
                    let xi = xs[i];
                    let yi = ys[i];
                    let mut dxi = 0.0_f32;
                    let mut dyi = 0.0_f32;
                    let y0 = cy_i.saturating_sub(1);
                    let y1 = (cy_i + 1).min(rows - 1);
                    let x0 = cx_i.saturating_sub(1);
                    let x1 = (cx_i + 1).min(cols - 1);
                    for ny in y0..=y1 {
                        let row_off = ny * cols;
                        for nx in x0..=x1 {
                            let nc = row_off + nx;
                            let slice = &order[offsets[nc]..offsets[nc + 1]];
                            if !limits::charge_work(slice.len().max(1) as u64) {
                                break 'iter_loop;
                            }
                            for &j in slice {
                                if j <= i {
                                    continue;
                                }
                                let ddx = xi - xs[j];
                                let ddy = yi - ys[j];
                                let d2 = ddx * ddx + ddy * ddy;
                                if d2 > reach2 {
                                    continue;
                                }
                                let dist = d2.sqrt().max(0.01);
                                let force = k2 / dist;
                                let ux = ddx / dist * force;
                                let uy = ddy / dist * force;
                                dxi += ux;
                                dyi += uy;
                                dx[j] -= ux;
                                dy[j] -= uy;
                            }
                        }
                    }
                    dx[i] += dxi;
                    dy[i] += dyi;
                }

                let temp = cw.max(ch) * 0.1 * (1.0 - iter as f32 / capped_iters.max(1) as f32);
                apply_edges_and_step::<false>(&mut xs, &mut ys, &mut dx, &mut dy, edges, k, temp);
            }
        }
    }

    let (mut min_x, mut max_x, mut min_y, mut max_y) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    for i in 0..n {
        min_x = min_x.min(xs[i]);
        max_x = max_x.max(xs[i]);
        min_y = min_y.min(ys[i]);
        max_y = max_y.max(ys[i]);
    }
    let span_x = (max_x - min_x).max(1e-3);
    let span_y = (max_y - min_y).max(1e-3);
    let pad = max_r + 2.0;
    let avail_w = (cw - 2.0 * pad).max(1.0);
    let avail_h = (ch - 2.0 * pad - label_reserve_h).max(1.0);
    let scale = (avail_w / span_x).min(avail_h / span_y);
    let off_x = pad + (avail_w - span_x * scale) / 2.0;
    let off_y = pad + (avail_h - span_y * scale) / 2.0;
    for i in 0..n {
        xs[i] = off_x + (xs[i] - min_x) * scale;
        ys[i] = off_y + (ys[i] - min_y) * scale;
    }

    (xs, ys)
}

/// Result of deterministic box-aware undirected force layout.
#[cfg(any(test, feature = "dot"))]
#[derive(Clone, Debug)]
pub(crate) struct ForceBoxLayout {
    pub(crate) width: f32,
    pub(crate) height: f32,
    pub(crate) nodes: Vec<PositionedNode>,
}

/// Places box nodes `sizes` deterministically using Fruchterman–Reingold or
/// circular placement, followed by AABB overlap removal so node boxes never
/// collide.
#[cfg(any(test, feature = "dot"))]
pub(crate) fn layout_boxes(
    sizes: &[(f32, f32)],
    edges: &[(usize, usize)],
    node_sep: f32,
    circular: bool,
    iterations: usize,
) -> ForceBoxLayout {
    let n = sizes.len();
    if n == 0 {
        return ForceBoxLayout {
            width: CANVAS_PAD * 2.0,
            height: CANVAS_PAD * 2.0,
            nodes: Vec::new(),
        };
    }
    if n == 1 {
        let (w, h) = sizes[0];
        return ForceBoxLayout {
            width: w + CANVAS_PAD * 2.0,
            height: h + CANVAS_PAD * 2.0,
            nodes: vec![PositionedNode {
                cx: CANVAS_PAD + w * 0.5,
                cy: CANVAS_PAD + h * 0.5,
            }],
        };
    }

    let gap = node_sep.max(16.0);
    let avg_w = sizes.iter().map(|s| s.0).sum::<f32>() / n as f32 + gap;
    let avg_h = sizes.iter().map(|s| s.1).sum::<f32>() / n as f32 + gap;
    let side = ((n as f32).sqrt().ceil() * avg_w.max(avg_h) * 1.35).max(260.0);
    let cw = side;
    let ch = (side * 0.85).max(220.0);

    let eff_iters = if n > 600 {
        iterations.min(30)
    } else if n > 250 {
        iterations.min(60)
    } else {
        iterations
    };

    let (mut xs, mut ys) = layout_points(n, edges, cw, ch, 20.0, 0.0, circular, eff_iters);

    if circular {
        // Expand circular radius until adjacent rim boxes clear each other.
        let mut req_r = 0.0_f32;
        let step_angle = std::f32::consts::TAU / n as f32;
        let chord_factor = (2.0 * (step_angle * 0.5).sin()).max(0.05);
        for (i, &(w, h)) in sizes.iter().enumerate() {
            let next = sizes[(i + 1) % n];
            let need_chord = (w.hypot(h) + next.0.hypot(next.1)) * 0.35 + gap * 0.6;
            req_r = req_r.max(need_chord / chord_factor);
        }
        let cx = req_r + CANVAS_PAD;
        let cy = req_r + CANVAS_PAD;
        for i in 0..n {
            let a = std::f32::consts::TAU * i as f32 / n as f32;
            xs[i] = cx + req_r * a.cos();
            ys[i] = cy + req_r * a.sin();
        }
    }

    // Iterative AABB de-overlap pass preserving layout symmetry.
    let min_gap = gap * 0.65;
    let overlap_iters = if n > 500 { 20 } else { 48 };
    if n <= LARGE_FORCE_THRESHOLD {
        for _ in 0..overlap_iters {
            if !limits::charge_work(((n * n.saturating_sub(1)) / 2).max(1) as u64) {
                break;
            }
            let mut any = false;
            for i in 0..n {
                for j in (i + 1)..n {
                    if resolve_box_pair(i, j, &mut xs, &mut ys, sizes, min_gap) {
                        any = true;
                    }
                }
            }
            if !any {
                break;
            }
        }
    } else {
        let max_w = sizes.iter().map(|s| s.0).fold(0.0_f32, f32::max);
        let sweep_span = (max_w + min_gap) * 2.5;
        let mut order: Vec<usize> = (0..n).collect();
        let mut snapshot_x = xs.clone();
        'box_iters: for _ in 0..overlap_iters {
            if !limits::charge_work((n * 4).max(1) as u64) {
                break 'box_iters;
            }
            snapshot_x.copy_from_slice(&xs);
            order.sort_by(|&a, &b| snapshot_x[a].total_cmp(&snapshot_x[b]).then(a.cmp(&b)));
            let mut any = false;
            for p in 0..n {
                let i = order[p];
                let xi0 = snapshot_x[i];
                for &j in &order[(p + 1)..] {
                    if snapshot_x[j] - xi0 > sweep_span {
                        break;
                    }
                    if !limits::charge_work(1) {
                        break 'box_iters;
                    }
                    let (lo, hi) = if i < j { (i, j) } else { (j, i) };
                    if resolve_box_pair(lo, hi, &mut xs, &mut ys, sizes, min_gap) {
                        any = true;
                    }
                }
            }
            if !any {
                break;
            }
        }
    }

    let mut min_x = f32::MAX;
    let mut min_y = f32::MAX;
    let mut max_x = f32::MIN;
    let mut max_y = f32::MIN;
    for i in 0..n {
        let hw = sizes[i].0 * 0.5;
        let hh = sizes[i].1 * 0.5;
        min_x = min_x.min(xs[i] - hw);
        min_y = min_y.min(ys[i] - hh);
        max_x = max_x.max(xs[i] + hw);
        max_y = max_y.max(ys[i] + hh);
    }
    let shift_x = CANVAS_PAD - min_x;
    let shift_y = CANVAS_PAD - min_y;

    let nodes = (0..n)
        .map(|i| PositionedNode {
            cx: xs[i] + shift_x,
            cy: ys[i] + shift_y,
        })
        .collect();

    ForceBoxLayout {
        width: (max_x - min_x + CANVAS_PAD * 2.0).max(1.0),
        height: (max_y - min_y + CANVAS_PAD * 2.0).max(1.0),
        nodes,
    }
}

#[cfg(any(test, feature = "dot"))]
#[inline]
fn resolve_box_pair(
    i: usize,
    j: usize,
    xs: &mut [f32],
    ys: &mut [f32],
    sizes: &[(f32, f32)],
    min_gap: f32,
) -> bool {
    let dx = xs[j] - xs[i];
    let dy = ys[j] - ys[i];
    let req_x = (sizes[i].0 + sizes[j].0) * 0.5 + min_gap;
    let req_y = (sizes[i].1 + sizes[j].1) * 0.5 + min_gap;
    let ox = req_x - dx.abs();
    let oy = req_y - dy.abs();
    if ox > 0.0 && oy > 0.0 {
        if dx.abs() < 1e-3 && dy.abs() < 1e-3 {
            let angle = (i * 7 + j * 13) as f32 * 0.7;
            xs[i] -= angle.cos() * min_gap * 0.5;
            ys[i] -= angle.sin() * min_gap * 0.5;
            xs[j] += angle.cos() * min_gap * 0.5;
            ys[j] += angle.sin() * min_gap * 0.5;
        } else if ox <= oy {
            let sign = if dx >= 0.0 { 1.0 } else { -1.0 };
            let push = ox * 0.52 * sign;
            xs[i] -= push;
            xs[j] += push;
        } else {
            let sign = if dy >= 0.0 { 1.0 } else { -1.0 };
            let push = oy * 0.52 * sign;
            ys[i] -= push;
            ys[j] += push;
        }
        true
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_boxes_is_deterministic_and_non_overlapping() {
        let sizes = vec![(80.0, 36.0); 10];
        let edges = vec![
            (0, 1),
            (1, 2),
            (2, 3),
            (3, 4),
            (0, 5),
            (5, 6),
            (6, 7),
            (7, 8),
            (8, 9),
            (9, 4),
        ];
        let a = layout_boxes(&sizes, &edges, 24.0, false, 120);
        let b = layout_boxes(&sizes, &edges, 24.0, false, 120);
        assert_eq!(a.width, b.width);
        assert_eq!(a.height, b.height);
        for (na, nb) in a.nodes.iter().zip(b.nodes.iter()) {
            assert_eq!(na.cx, nb.cx);
            assert_eq!(na.cy, nb.cy);
        }
        for i in 0..sizes.len() {
            for j in (i + 1)..sizes.len() {
                let dx = (a.nodes[i].cx - a.nodes[j].cx).abs();
                let dy = (a.nodes[i].cy - a.nodes[j].cy).abs();
                let sep_x = (sizes[i].0 + sizes[j].0) * 0.5;
                let sep_y = (sizes[i].1 + sizes[j].1) * 0.5;
                assert!(dx >= sep_x || dy >= sep_y, "overlap {i} vs {j}");
            }
        }
    }

    #[test]
    fn layout_boxes_circular_and_edge_cases() {
        let empty = layout_boxes(&[], &[], 20.0, false, 100);
        assert!(empty.nodes.is_empty());
        let single = layout_boxes(&[(100.0, 40.0)], &[], 20.0, false, 100);
        assert_eq!(single.nodes.len(), 1);
        assert!(single.nodes[0].cx.is_finite());

        let sizes = vec![(70.0, 34.0); 6];
        let circ = layout_boxes(
            &sizes,
            &[(0, 1), (1, 2), (2, 3), (3, 4), (4, 5)],
            20.0,
            true,
            0,
        );
        assert!(circ.width.is_finite() && circ.height.is_finite());
        for i in 0..sizes.len() {
            for j in (i + 1)..sizes.len() {
                let dx = (circ.nodes[i].cx - circ.nodes[j].cx).abs();
                let dy = (circ.nodes[i].cy - circ.nodes[j].cy).abs();
                assert!(dx >= 70.0 || dy >= 34.0);
            }
        }
    }

    #[test]
    fn layout_points_handles_large_graph() {
        let edges: Vec<(usize, usize)> = (0..599).map(|i| (i, i + 1)).collect();
        let (xs, ys) = layout_points(600, &edges, 800.0, 600.0, 12.0, 14.0, false, 120);
        assert_eq!(xs.len(), 600);
        assert_eq!(ys.len(), 600);
        assert!(xs.iter().all(|v| v.is_finite()));
        assert!(ys.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn layout_boxes_handles_large_graph() {
        let sizes = vec![(60.0, 30.0); 200];
        let edges: Vec<(usize, usize)> = (0..199).map(|i| (i, i + 1)).collect();
        let a = layout_boxes(&sizes, &edges, 20.0, false, 80);
        let b = layout_boxes(&sizes, &edges, 20.0, false, 80);
        assert_eq!(a.width, b.width);
        assert_eq!(a.height, b.height);
        for (na, nb) in a.nodes.iter().zip(b.nodes.iter()) {
            assert_eq!(na.cx, nb.cx);
            assert_eq!(na.cy, nb.cy);
            assert!(na.cx.is_finite() && na.cy.is_finite());
        }
        for i in 0..sizes.len() {
            for j in (i + 1)..sizes.len() {
                let dx = (a.nodes[i].cx - a.nodes[j].cx).abs();
                let dy = (a.nodes[i].cy - a.nodes[j].cy).abs();
                let sep_x = (sizes[i].0 + sizes[j].0) * 0.5;
                let sep_y = (sizes[i].1 + sizes[j].1) * 0.5;
                assert!(dx >= sep_x || dy >= sep_y, "overlap {i} vs {j}");
            }
        }
    }
}
