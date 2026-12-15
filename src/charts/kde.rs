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

//! Kernel density estimation helpers shared between 2D scatter contours and
//! 1D violin distributions.

/// A kernel sample beyond this many bandwidths is left out of a node.
pub(crate) const KERNEL_REACH: f64 = 4.0;

/// The node index of `position` along an axis. `low` rounds down, so a
/// point's window includes the nodes on either side of it.
pub(crate) fn node_index(position: f64, origin: f64, step: f64, cells: usize, low: bool) -> usize {
    let t = (position - origin) / step;
    let t = if low { t.floor() } else { t.ceil() };
    if t <= 0.0 {
        0
    } else if t >= cells as f64 {
        cells
    } else {
        t as usize
    }
}

/// Scott's rule for both axes of 2D samples without allocating coordinate vectors.
fn bandwidths_2d(samples: &[(f64, f64)], span_x: f64, span_y: f64, cells: usize) -> (f64, f64) {
    let cells_f = cells.max(1) as f64;
    let n = samples.len();
    if n < 2 {
        return (span_x / cells_f, span_y / cells_f);
    }
    let n_f = n as f64;
    let (mut sum_x, mut sum_y) = (0.0_f64, 0.0_f64);
    for &(px, py) in samples {
        sum_x += px;
        sum_y += py;
    }
    let mean_x = sum_x / n_f;
    let mean_y = sum_y / n_f;
    let (mut var_x, mut var_y) = (0.0_f64, 0.0_f64);
    for &(px, py) in samples {
        var_x += (px - mean_x).powi(2);
        var_y += (py - mean_y).powi(2);
    }
    let denom = (n - 1) as f64;
    let factor = n_f.powf(-1.0 / 6.0);
    let hx = ((var_x / denom).sqrt() * factor).max(span_x / cells_f);
    let hy = ((var_y / denom).sqrt() * factor).max(span_y / cells_f);
    (hx, hy)
}

/// Density of `samples` on the `(cells + 1)²` nodes of the grid that spans
/// `x` and `y`. The constant in front of the kernel is left out: the lines
/// are fractions of whatever the highest node is.
pub(crate) fn density_grid_2d(
    samples: &[(f64, f64)],
    x: (f64, f64),
    y: (f64, f64),
    cells: usize,
) -> super::canvas::Result<Vec<f64>> {
    let nodes_sq = (cells as u64)
        .saturating_add(1)
        .saturating_mul((cells as u64).saturating_add(1));
    let work = (samples.len() as u64).saturating_mul(nodes_sq);
    super::limits::charge_constructive_work(work, "scatter 2D KDE")?;
    let nodes = cells + 1;
    let mut grid = vec![0.0; nodes * nodes];
    let (hx, hy) = bandwidths_2d(samples, x.1 - x.0, y.1 - y.0, cells);
    let inv_hx = 1.0 / hx;
    let inv_hy = 1.0 / hy;
    let dx = (x.1 - x.0) / cells as f64;
    let dy = (y.1 - y.0) / cells as f64;
    let reach_x = KERNEL_REACH * hx;
    let reach_y = KERNEL_REACH * hy;
    let reach2 = KERNEL_REACH * KERNEL_REACH;
    let mut dx2_buf: Vec<f64> = Vec::with_capacity(nodes);
    let mut exp_x_buf: Vec<f64> = Vec::with_capacity(nodes);
    for &(px, py) in samples {
        let i0 = node_index(px - reach_x, x.0, dx, cells, true);
        let i1 = node_index(px + reach_x, x.0, dx, cells, false);
        let j0 = node_index(py - reach_y, y.0, dy, cells, true);
        let j1 = node_index(py + reach_y, y.0, dy, cells, false);
        dx2_buf.clear();
        exp_x_buf.clear();
        for i in i0..=i1 {
            let gx = x.0 + dx * i as f64;
            let u = (gx - px) * inv_hx;
            let dx2 = u * u;
            dx2_buf.push(dx2);
            exp_x_buf.push(if dx2 <= reach2 {
                (-0.5 * dx2).exp()
            } else {
                0.0
            });
        }
        for j in j0..=j1 {
            let gy = y.0 + dy * j as f64;
            let v = (gy - py) * inv_hy;
            let dy2 = v * v;
            if dy2 > reach2 {
                continue;
            }
            let ey = (-0.5 * dy2).exp();
            let row = &mut grid[j * nodes + i0..=j * nodes + i1];
            for ((slot, &dx2), &ex) in row.iter_mut().zip(dx2_buf.iter()).zip(exp_x_buf.iter()) {
                if dx2 + dy2 <= reach2 {
                    *slot += ex * ey;
                }
            }
        }
    }
    Ok(grid)
}

/// Linearly interpolated quantile at `p` in `0.0..=1.0` over a non-empty,
/// ascending slice (R type 7 / NumPy linear default).
pub(crate) fn quantile_sorted(sorted: &[f64], p: f64) -> f64 {
    if sorted.len() == 1 {
        return sorted[0];
    }
    let pos = p.clamp(0.0, 1.0) * (sorted.len() - 1) as f64;
    let lo = pos.floor() as usize;
    let hi = pos.ceil() as usize;
    sorted[lo] + (sorted[hi] - sorted[lo]) * (pos - lo as f64)
}

/// Silverman's 1D rule of thumb: `0.9 · min(σ, IQR / 1.34) · n^(-1/5)`,
/// clamped below at one grid cell.
pub(crate) fn bandwidth_1d(sorted: &[f64], span: f64, cells: usize) -> f64 {
    let min_h = (span / cells.max(1) as f64).max(1e-9);
    if sorted.len() < 2 || span <= 0.0 {
        return min_h;
    }
    let n = sorted.len() as f64;
    let mean = sorted.iter().sum::<f64>() / n;
    let variance = sorted.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (n - 1.0);
    let std_dev = variance.sqrt();
    let iqr = quantile_sorted(sorted, 0.75) - quantile_sorted(sorted, 0.25);
    let spread = if iqr > 0.0 && std_dev > 0.0 {
        std_dev.min(iqr / 1.34)
    } else {
        std_dev.max(iqr / 1.34)
    };
    (0.9 * spread * n.powf(-0.2)).max(min_h)
}

/// Evaluates unnormalized 1D Gaussian kernel density over `cells + 1` nodes
/// spanning `range.0..=range.1`.
pub(crate) fn density_1d(
    sorted_samples: &[f64],
    range: (f64, f64),
    cells: usize,
    bandwidth_override: Option<f64>,
) -> super::canvas::Result<Vec<f64>> {
    let span = range.1 - range.0;
    if span <= 0.0 || sorted_samples.is_empty() || cells == 0 {
        return Ok(vec![0.0; cells + 1]);
    }
    let work = (sorted_samples.len() as u64).saturating_mul((cells as u64).saturating_add(1));
    super::limits::charge_constructive_work(work, "violin 1D KDE")?;
    let min_h = span / cells as f64;
    let h = bandwidth_override
        .filter(|b| b.is_finite() && *b > 0.0)
        .unwrap_or_else(|| bandwidth_1d(sorted_samples, span, cells))
        .max(min_h);
    let step = span / cells as f64;
    let inv_h = 1.0 / h;
    let reach = KERNEL_REACH * h;
    let reach2 = KERNEL_REACH * KERNEL_REACH;
    let mut grid = vec![0.0; cells + 1];
    for &px in sorted_samples {
        let i0 = node_index(px - reach, range.0, step, cells, true);
        let i1 = node_index(px + reach, range.0, step, cells, false);
        for (i, slot) in grid.iter_mut().enumerate().take(i1 + 1).skip(i0) {
            let gx = range.0 + step * i as f64;
            let u = (gx - px) * inv_h;
            let u2 = u * u;
            if u2 <= reach2 {
                *slot += (-0.5 * u2).exp();
            }
        }
    }
    Ok(grid)
}
