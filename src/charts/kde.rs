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

/// Scott's rule for two dimensions: `σ · n^(-1/6)`, with the sample standard
/// deviation. A line of points has `σ` of 0 on one axis; the bandwidth is
/// then at least one cell of the grid, so the line still grows a thin contour.
pub(crate) fn bandwidth_2d(values: &[f64], span: f64, cells: usize) -> f64 {
    let n = values.len();
    let mean = values.iter().sum::<f64>() / n as f64;
    let variance = values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (n - 1) as f64;
    let scott = variance.sqrt() * (n as f64).powf(-1.0 / 6.0);
    scott.max(span / cells as f64)
}

/// Density of `samples` on the `(cells + 1)²` nodes of the grid that spans
/// `x` and `y`. The constant in front of the kernel is left out: the lines
/// are fractions of whatever the highest node is.
pub(crate) fn density_grid_2d(
    samples: &[(f64, f64)],
    x: (f64, f64),
    y: (f64, f64),
    cells: usize,
) -> Vec<f64> {
    let nodes = cells + 1;
    let mut grid = vec![0.0; nodes * nodes];
    let xs: Vec<f64> = samples.iter().map(|p| p.0).collect();
    let ys: Vec<f64> = samples.iter().map(|p| p.1).collect();
    let hx = bandwidth_2d(&xs, x.1 - x.0, cells);
    let hy = bandwidth_2d(&ys, y.1 - y.0, cells);
    let dx = (x.1 - x.0) / cells as f64;
    let dy = (y.1 - y.0) / cells as f64;
    let reach_x = KERNEL_REACH * hx;
    let reach_y = KERNEL_REACH * hy;
    for &(px, py) in samples {
        let i0 = node_index(px - reach_x, x.0, dx, cells, true);
        let i1 = node_index(px + reach_x, x.0, dx, cells, false);
        let j0 = node_index(py - reach_y, y.0, dy, cells, true);
        let j1 = node_index(py + reach_y, y.0, dy, cells, false);
        for j in j0..=j1 {
            let gy = y.0 + dy * j as f64;
            let dy2 = ((gy - py) / hy).powi(2);
            if dy2 > KERNEL_REACH * KERNEL_REACH {
                continue;
            }
            for i in i0..=i1 {
                let gx = x.0 + dx * i as f64;
                let dx2 = ((gx - px) / hx).powi(2);
                if dx2 + dy2 > KERNEL_REACH * KERNEL_REACH {
                    continue;
                }
                grid[j * nodes + i] += (-0.5 * (dx2 + dy2)).exp();
            }
        }
    }
    grid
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
) -> Vec<f64> {
    let span = range.1 - range.0;
    if span <= 0.0 || sorted_samples.is_empty() || cells == 0 {
        return vec![0.0; cells + 1];
    }
    let min_h = span / cells as f64;
    let h = bandwidth_override
        .filter(|b| b.is_finite() && *b > 0.0)
        .unwrap_or_else(|| bandwidth_1d(sorted_samples, span, cells))
        .max(min_h);
    let step = span / cells as f64;
    let reach = KERNEL_REACH * h;
    let mut grid = vec![0.0; cells + 1];
    for &px in sorted_samples {
        let i0 = node_index(px - reach, range.0, step, cells, true);
        let i1 = node_index(px + reach, range.0, step, cells, false);
        for (i, slot) in grid.iter_mut().enumerate().take(i1 + 1).skip(i0) {
            let gx = range.0 + step * i as f64;
            let u = (gx - px) / h;
            if u * u <= KERNEL_REACH * KERNEL_REACH {
                *slot += (-0.5 * u * u).exp();
            }
        }
    }
    grid
}
