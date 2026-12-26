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

//! Canvas-free numeric solvers for scatter charts: least-squares regression
//! fitting, marginal histogram binning, 2D KDE contour tracing, work estimation,
//! and curve-vs-label box intersection testing.

use super::common::{AxisScale, Series};
use super::kde;
use super::util::{NIL_VALUE, Point};
use serde::{Deserialize, Serialize};

/// The curve fitted through the points of a scatter series.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Regression {
    /// A straight line: `y = a + b·x`.
    Linear,
    /// `y = a·e^(b·x)`; fitted to the points above 0.
    Exponential,
    /// `y = a + b·ln(x)`; fitted to the points right of 0.
    Logarithmic,
    /// A polynomial of the order given by `regression_order`.
    Polynomial,
}

/// Highest order of a fitted polynomial: beyond it the curve only chases
/// the noise of the points.
pub(crate) const MAX_REGRESSION_ORDER: usize = 6;
/// Number of straight pieces a fitted curve is drawn with.
pub(crate) const REGRESSION_SEGMENTS: usize = 64;
/// Most bins a marginal histogram draws. More than this are hairlines
/// beside the plot, not a distribution.
pub(crate) const MAX_MARGINAL_BINS: usize = 40;
/// A series with fewer points than this has no density worth a line.
pub(crate) const MIN_CONTOUR_POINTS: usize = 8;
/// Lines drawn when `levels` is 0: at 20%, 40%, 60% and 80% of the peak.
pub(crate) const DEFAULT_CONTOUR_LEVELS: usize = 4;
/// More lines than this crowd the same peak.
pub(crate) const MAX_CONTOUR_LEVELS: usize = 8;
/// Cells along each axis of the density grid when `grid_size` is 0.
pub(crate) const DEFAULT_CONTOUR_GRID: usize = 64;
/// The grid stays inside this range: coarser than 16 misses the shape,
/// finer than 128 only lengthens the same lines.
pub(crate) const MIN_CONTOUR_GRID: usize = 16;
pub(crate) const MAX_CONTOUR_GRID: usize = 128;

/// A curve fitted to points by least squares.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RegressionFit {
    pub(crate) kind: Regression,
    /// The coefficients, lowest order first: of the polynomial in `x` (a
    /// line is one of order 1), or `[a, b]` of the other curves.
    pub(crate) coefficients: Vec<f64>,
}

/// Solves the linear system `matrix · x = rhs` by elimination; `None` when
/// the equations do not determine `x`.
fn solve(mut matrix: Vec<Vec<f64>>, mut rhs: Vec<f64>) -> Option<Vec<f64>> {
    let n = rhs.len();
    for col in 0..n {
        // The row with the largest entry in this column goes on top.
        let pivot =
            (col..n).max_by(|a, b| matrix[*a][col].abs().total_cmp(&matrix[*b][col].abs()))?;
        if matrix[pivot][col].abs() < 1e-12 {
            return None;
        }
        matrix.swap(col, pivot);
        rhs.swap(col, pivot);
        // The rows below lose their entry in this column.
        let (above, below) = matrix.split_at_mut(col + 1);
        let top = &above[col];
        for (offset, row) in below.iter_mut().enumerate() {
            let factor = row[col] / top[col];
            for (entry, of_top) in row[col..].iter_mut().zip(&top[col..]) {
                *entry -= factor * of_top;
            }
            rhs[col + 1 + offset] -= factor * rhs[col];
        }
    }
    let mut x = vec![0.0; n];
    for row in (0..n).rev() {
        let known: f64 = (row + 1..n).map(|k| matrix[row][k] * x[k]).sum();
        x[row] = (rhs[row] - known) / matrix[row][row];
    }
    x.iter().all(|v| v.is_finite()).then_some(x)
}

/// The polynomial of `order` closest to the points, lowest order first.
fn fit_polynomial(points: &[(f64, f64)], order: usize) -> Option<Vec<f64>> {
    let order = order.min(points.len().saturating_sub(1));
    if order == 0 {
        return None;
    }
    // Fitted in a variable that runs from about -1 to 1 over the points:
    // high powers of large x values would drown the small ones.
    let n = points.len() as f64;
    let mean = points.iter().map(|p| p.0).sum::<f64>() / n;
    let scale = points
        .iter()
        .map(|p| (p.0 - mean).abs())
        .fold(0.0, f64::max);
    if scale <= 0.0 {
        return None;
    }
    let size = order + 1;
    let mut matrix = vec![vec![0.0; size]; size];
    let mut rhs = vec![0.0; size];
    for (x, y) in points {
        let t = (x - mean) / scale;
        let powers: Vec<f64> = (0..2 * size).map(|k| t.powi(k as i32)).collect();
        for row in 0..size {
            for col in 0..size {
                matrix[row][col] += powers[row + col];
            }
            rhs[row] += powers[row] * y;
        }
    }
    let scaled = solve(matrix, rhs)?;
    // Back to a polynomial in x: every power of `(x - mean) / scale` is
    // the one before it times that line.
    let mut coefficients = vec![0.0; size];
    let mut power = vec![1.0];
    for c in scaled {
        for (k, p) in power.iter().enumerate() {
            coefficients[k] += c * p;
        }
        let mut next = vec![0.0; power.len() + 1];
        for (k, p) in power.iter().enumerate() {
            next[k] -= p * mean / scale;
            next[k + 1] += p / scale;
        }
        power = next;
    }
    Some(coefficients)
}

impl RegressionFit {
    /// Fits a curve of `kind` to the points; `None` when they do not tell
    /// one (a single point, or all of them above each other).
    pub(crate) fn new(kind: Regression, order: usize, points: &[(f64, f64)]) -> Option<Self> {
        let finite = |p: &&(f64, f64)| p.0.is_finite() && p.1.is_finite();
        let coefficients = match kind {
            Regression::Linear | Regression::Polynomial => {
                let order = if kind == Regression::Linear {
                    1
                } else {
                    order.clamp(1, MAX_REGRESSION_ORDER)
                };
                let points: Vec<(f64, f64)> = points.iter().filter(finite).copied().collect();
                fit_polynomial(&points, order)?
            }
            // A line through (x, ln y): ln y = ln a + b·x.
            Regression::Exponential => {
                let points: Vec<(f64, f64)> = points
                    .iter()
                    .filter(finite)
                    .filter(|p| p.1 > 0.0)
                    .map(|p| (p.0, p.1.ln()))
                    .collect();
                let line = fit_polynomial(&points, 1)?;
                vec![line[0].exp(), line[1]]
            }
            // A line through (ln x, y).
            Regression::Logarithmic => {
                let points: Vec<(f64, f64)> = points
                    .iter()
                    .filter(finite)
                    .filter(|p| p.0 > 0.0)
                    .map(|p| (p.0.ln(), p.1))
                    .collect();
                fit_polynomial(&points, 1)?
            }
        };
        coefficients
            .iter()
            .all(|c| c.is_finite())
            .then_some(Self { kind, coefficients })
    }

    /// The value of the curve at `x`.
    pub(crate) fn value(&self, x: f64) -> f64 {
        let c = &self.coefficients;
        match self.kind {
            Regression::Linear | Regression::Polynomial => {
                c.iter().rev().fold(0.0, |sum, c| sum * x + c)
            }
            Regression::Exponential => c[0] * (c[1] * x).exp(),
            Regression::Logarithmic => c[0] + c[1] * x.ln(),
        }
    }

    /// The curve as it is written: `y = 1.5x + 2`.
    pub(crate) fn formula(&self) -> String {
        // Three digits tell a coefficient, whatever its size.
        let number = |value: f64| -> String {
            let value = value.abs();
            if value == 0.0 {
                return "0".to_string();
            }
            let decimals = (2 - value.log10().floor() as i32).clamp(0, 9) as usize;
            let text = format!("{value:.decimals$}");
            if text.contains('.') {
                text.trim_end_matches('0').trim_end_matches('.').to_string()
            } else {
                text
            }
        };
        let sign = |value: f64| if value < 0.0 { "-" } else { "+" };
        let lead = |value: f64| if value < 0.0 { "-" } else { "" };
        let c = &self.coefficients;
        match self.kind {
            Regression::Exponential => {
                format!(
                    "y = {}{}e^({}{}x)",
                    lead(c[0]),
                    number(c[0]),
                    lead(c[1]),
                    number(c[1])
                )
            }
            Regression::Logarithmic => format!(
                "y = {}{} {} {}ln(x)",
                lead(c[0]),
                number(c[0]),
                sign(c[1]),
                number(c[1])
            ),
            Regression::Linear | Regression::Polynomial => {
                let mut text = "y =".to_string();
                for (power, value) in c.iter().enumerate().rev() {
                    let first = power + 1 == c.len();
                    let x = match power {
                        0 => String::new(),
                        1 => "x".to_string(),
                        _ => format!("x^{power}"),
                    };
                    // `x`, not `1x`.
                    let mut factor = number(*value);
                    if power > 0 && factor == "1" {
                        factor.clear();
                    }
                    if first {
                        text.push_str(&format!(" {}{factor}{x}", lead(*value)));
                    } else {
                        text.push_str(&format!(" {} {factor}{x}", sign(*value)));
                    }
                }
                text
            }
        }
    }
}

/// Equal-width bins from an axis minimum to its maximum.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MarginalBins {
    pub(crate) start: f64,
    pub(crate) width: f64,
    pub(crate) count: usize,
}

impl MarginalBins {
    /// Bins spanning `min..=max`. `bin_count` of 0 derives the number from a
    /// sample of `n` points. `None` when the axis has no range to divide.
    pub(crate) fn new(min: f32, max: f32, n: usize, bin_count: usize) -> Option<Self> {
        let (min, max) = (f64::from(min), f64::from(max));
        if !min.is_finite() || !max.is_finite() || max <= min {
            return None;
        }
        let count = if bin_count > 0 {
            bin_count
        } else {
            (n.max(1) as f64).log2().ceil() as usize + 1
        };
        let count = count.clamp(1, MAX_MARGINAL_BINS);
        Some(Self {
            start: min,
            width: (max - min) / count as f64,
            count,
        })
    }

    pub(crate) fn edge(&self, i: usize) -> f64 {
        self.start + self.width * i as f64
    }

    /// The bin `value` falls in. Every bin holds its left edge, and the last
    /// one its right edge too. A value outside the axis belongs to no bin.
    pub(crate) fn index(&self, value: f64) -> Option<usize> {
        let slack = self.width * 1e-9;
        if value < self.start - slack || value > self.edge(self.count) + slack {
            return None;
        }
        let index = ((value - self.start) / self.width).floor().max(0.0) as usize;
        Some(index.min(self.count - 1))
    }

    pub(crate) fn count_values(&self, values: impl Iterator<Item = f32>) -> Vec<u32> {
        let mut counts = vec![0; self.count];
        for value in values {
            if let Some(index) = self.index(f64::from(value)) {
                counts[index] += 1;
            }
        }
        counts
    }
}

/// Complete `(x, y)` points of a series. A bubble chart stores them as
/// `x, y, size` triples; the size is not a coordinate.
pub(crate) fn plotted_point_count(series: &Series, bubble: bool) -> usize {
    let mut coords = series.iter_values();
    let mut count = 0;
    while let (Some(x), Some(y)) = (coords.next(), coords.next()) {
        if bubble {
            coords.next();
        }
        if x != NIL_VALUE && y != NIL_VALUE {
            count += 1;
        }
    }
    count
}

/// Unfilled density contours of each scatter series. The density is a
/// Gaussian kernel estimate of that series' own points, and the lines sit
/// at even fractions of its highest density. `None` on the chart draws the
/// points alone.
#[derive(Clone, Debug, PartialEq)]
pub struct DensityContour {
    /// How many lines to draw. They fall at `k / (levels + 1)` of the
    /// highest density, so 4 (the default) is 20%, 40%, 60% and 80%.
    /// `0` is those four. Never more than 8.
    pub levels: usize,
    /// Cells along each axis of the grid the density is estimated on.
    /// `0` is 64, the default. Clamped to 16..=128.
    pub grid_size: usize,
}

impl Default for DensityContour {
    fn default() -> Self {
        Self {
            levels: DEFAULT_CONTOUR_LEVELS,
            grid_size: DEFAULT_CONTOUR_GRID,
        }
    }
}

impl DensityContour {
    /// The line count and the grid the chart actually draws with.
    pub(crate) fn resolved(&self) -> (usize, usize) {
        let levels = if self.levels == 0 {
            DEFAULT_CONTOUR_LEVELS
        } else {
            self.levels.min(MAX_CONTOUR_LEVELS)
        };
        let grid_size = if self.grid_size == 0 {
            DEFAULT_CONTOUR_GRID
        } else {
            self.grid_size.clamp(MIN_CONTOUR_GRID, MAX_CONTOUR_GRID)
        };
        (levels, grid_size)
    }
}

/// Numeric scale and range of one axis used to estimate and invert 2D KDE contours.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ContourAxisScale {
    pub(crate) min: f32,
    pub(crate) max: f32,
    pub(crate) scale: AxisScale,
}

impl ContourAxisScale {
    pub(crate) fn new(min: f32, max: f32, scale: AxisScale) -> Self {
        Self { min, max, scale }
    }

    pub(crate) fn is_valid_scale(scale: &AxisScale) -> bool {
        match scale {
            AxisScale::Linear => true,
            AxisScale::Log(base) => {
                let b = f64::from(*base);
                b > 0.0 && (b - 1.0).abs() >= 1e-9
            }
        }
    }

    pub(crate) fn accepts_point(scale: &AxisScale, value: f32) -> bool {
        value != NIL_VALUE
            && value.is_finite()
            && match scale {
                AxisScale::Linear => true,
                AxisScale::Log(_) => value > 0.0,
            }
    }

    /// The axis, as the coordinate the kernel is estimated in. `None` when the
    /// axis has no span.
    pub(crate) fn span(&self) -> Option<(f64, f64)> {
        let (min, max) = match &self.scale {
            AxisScale::Linear => (f64::from(self.min), f64::from(self.max)),
            AxisScale::Log(base) => {
                if !Self::is_valid_scale(&self.scale) {
                    return None;
                }
                let base = f64::from(*base);
                let min = f64::from(self.min.max(f32::MIN_POSITIVE)).log(base);
                let max = f64::from(self.max.max(f32::MIN_POSITIVE)).log(base);
                (min, max)
            }
        };
        (min.is_finite() && max.is_finite() && max > min).then_some((min, max))
    }

    /// `value` in the same coordinate as [`Self::span`]. A missing value, a
    /// non-positive value on a log axis, and a value outside the axis are left
    /// out.
    pub(crate) fn to_scale(&self, value: f32) -> Option<f64> {
        let (min, max) = self.span()?;
        let scaled = match self.scale {
            AxisScale::Linear => f64::from(value),
            AxisScale::Log(base) => {
                if value <= 0.0 {
                    return None;
                }
                f64::from(value).log(f64::from(base))
            }
        };
        if !scaled.is_finite() {
            return None;
        }
        let slack = (max - min) * 1e-9;
        (scaled >= min - slack && scaled <= max + slack).then_some(scaled.clamp(min, max))
    }

    /// The value whose scale coordinate is `scaled`, ready for the axis.
    pub(crate) fn invert(&self, scaled: f64) -> f32 {
        match self.scale {
            AxisScale::Linear => scaled as f32,
            AxisScale::Log(base) => f64::from(base).powf(scaled) as f32,
        }
    }
}

/// One contour line, in the scale coordinates of the axes: a linear value,
/// or the logarithm of a value on a log axis.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ContourLine {
    pub(crate) points: Vec<(f64, f64)>,
    pub(crate) closed: bool,
    /// 1-based. `1` is the lowest line, the widest ring around the peak.
    pub(crate) level: usize,
}

/// Points of `series` that land on both axes. A bubble's size is skipped:
/// it is not a coordinate.
pub(crate) fn contour_samples(
    series: &Series,
    bubble: bool,
    x_axis: &ContourAxisScale,
    y_axis: &ContourAxisScale,
) -> Vec<(f64, f64)> {
    let mut coords = series.iter_values();
    let mut samples = Vec::new();
    while let (Some(x), Some(y)) = (coords.next(), coords.next()) {
        if bubble {
            coords.next();
        }
        if x == NIL_VALUE || y == NIL_VALUE {
            continue;
        }
        let (Some(x), Some(y)) = (x_axis.to_scale(x), y_axis.to_scale(y)) else {
            continue;
        };
        samples.push((x, y));
    }
    samples
}

/// Estimates constructive layout work for 2D KDE contour evaluation and tracing.
pub(crate) fn estimate_contour_work(
    contour: &DensityContour,
    x_scale: &AxisScale,
    y_scale: &AxisScale,
    series_list: &[Series],
    bubble: bool,
) -> u64 {
    let (levels, cells) = contour.resolved();
    if cells < 2 || levels == 0 {
        return 0;
    }
    if !ContourAxisScale::is_valid_scale(x_scale) || !ContourAxisScale::is_valid_scale(y_scale) {
        return 0;
    }
    let grid_pts = ((cells as u64) + 1).saturating_mul((cells as u64) + 1);
    let trace_work = (levels as u64)
        .saturating_mul(cells as u64)
        .saturating_mul(cells as u64);
    let mut scatter_work = 0u64;
    for series in series_list {
        let mut coords = series.iter_values();
        let mut samples = 0u64;
        while let (Some(x), Some(y)) = (coords.next(), coords.next()) {
            if bubble {
                coords.next();
            }
            if ContourAxisScale::accepts_point(x_scale, x)
                && ContourAxisScale::accepts_point(y_scale, y)
            {
                samples += 1;
            }
        }
        if samples >= MIN_CONTOUR_POINTS as u64 {
            scatter_work = scatter_work
                .saturating_add(samples.saturating_mul(grid_pts))
                .saturating_add(trace_work);
        }
    }
    scatter_work
}

/// Where a line at `threshold` crosses an edge, as a fraction from the
/// first corner to the second. An edge whose ends are equal is crossed
/// in the middle.
fn edge_fraction(start: f64, end: f64, threshold: f64) -> f64 {
    let span = end - start;
    if span.abs() < 1e-15 {
        0.5
    } else {
        ((threshold - start) / span).clamp(0.0, 1.0)
    }
}

/// The two edges a cell of this mask connects. Bits, from the low corner:
/// `1` at `(i, j)`, `2` at `(i+1, j)`, `4` at `(i+1, j+1)`, `8` at `(i, j+1)`.
/// Sides of the pair are `0` south, `1` east, `2` north, `3` west.
/// A saddle (`5` and `10`) joins its two high corners when their average
/// with the low ones is itself over the line.
fn cell_segments(mask: u8, joined: bool) -> &'static [(u8, u8)] {
    match mask {
        0 | 15 => &[],
        1 | 14 => &[(0, 3)],
        2 | 13 => &[(0, 1)],
        3 | 12 => &[(3, 1)],
        4 | 11 => &[(2, 1)],
        5 => {
            if joined {
                &[(0, 1), (3, 2)]
            } else {
                &[(0, 3), (2, 1)]
            }
        }
        6 | 9 => &[(0, 2)],
        7 | 8 => &[(3, 2)],
        10 => {
            if joined {
                &[(0, 3), (2, 1)]
            } else {
                &[(0, 1), (3, 2)]
            }
        }
        _ => &[],
    }
}

/// Index of one side of the cell `(i, j)` on a grid of `cells` cells.
/// Horizontal edges come first, then vertical ones, so an edge shared by
/// two cells has one index.
fn edge_index(cells: usize, i: usize, j: usize, side: u8) -> usize {
    let horizontal = cells * (cells + 1);
    match side {
        0 => j * cells + i,
        1 => horizontal + j * (cells + 1) + i + 1,
        2 => (j + 1) * cells + i,
        _ => horizontal + j * (cells + 1) + i,
    }
}

/// The two nodes of `edge`, each `(column, row)`.
fn edge_nodes(cells: usize, edge: usize) -> ((usize, usize), (usize, usize)) {
    let horizontal = cells * (cells + 1);
    if edge < horizontal {
        let row = edge / cells;
        let column = edge % cells;
        ((column, row), (column + 1, row))
    } else {
        let vertical = edge - horizontal;
        let row = vertical / (cells + 1);
        let column = vertical % (cells + 1);
        ((column, row), (column, row + 1))
    }
}

/// Lines of one threshold. An edge is the pair of grid nodes it joins, so
/// the two cells that share it meet on the same point. A line that reaches
/// the boundary of the grid stays open; one that comes back to its start
/// is closed.
fn trace_threshold(
    grid: &[f64],
    cells: usize,
    threshold: f64,
    x: (f64, f64),
    y: (f64, f64),
) -> Vec<(Vec<(f64, f64)>, bool)> {
    let stride = cells + 1;
    let at = |column: usize, row: usize| grid[row * stride + column];
    let edge_count = 2 * cells * (cells + 1);
    let mut segments: Vec<(usize, usize)> = Vec::new();
    let mut crossing = vec![None; edge_count];
    let dx = (x.1 - x.0) / cells as f64;
    let dy = (y.1 - y.0) / cells as f64;
    let point_on = |edge: usize, fraction: f64| -> (f64, f64) {
        let (a, b) = edge_nodes(cells, edge);
        let column = a.0 as f64 + fraction * (b.0 as f64 - a.0 as f64);
        let row = a.1 as f64 + fraction * (b.1 as f64 - a.1 as f64);
        (x.0 + dx * column, y.0 + dy * row)
    };
    for row in 0..cells {
        for column in 0..cells {
            let (sw, se, ne, nw) = (
                at(column, row),
                at(column + 1, row),
                at(column + 1, row + 1),
                at(column, row + 1),
            );
            let mut mask = 0_u8;
            if sw >= threshold {
                mask |= 1;
            }
            if se >= threshold {
                mask |= 2;
            }
            if ne >= threshold {
                mask |= 4;
            }
            if nw >= threshold {
                mask |= 8;
            }
            let joined = (sw + se + ne + nw) / 4.0 >= threshold;
            for &(side_a, side_b) in cell_segments(mask, joined) {
                let a = edge_index(cells, column, row, side_a);
                let b = edge_index(cells, column, row, side_b);
                if crossing[a].is_none() {
                    let (start, end) = edge_nodes(cells, a);
                    let fraction = edge_fraction(at(start.0, start.1), at(end.0, end.1), threshold);
                    crossing[a] = Some(point_on(a, fraction));
                }
                if crossing[b].is_none() {
                    let (start, end) = edge_nodes(cells, b);
                    let fraction = edge_fraction(at(start.0, start.1), at(end.0, end.1), threshold);
                    crossing[b] = Some(point_on(b, fraction));
                }
                segments.push((a, b));
            }
        }
    }
    chain_edges(&segments, &crossing)
}

/// Walks the segments into polylines. Each edge records the segments that
/// end on it; an edge of the grid boundary has one, an edge between two
/// cells has two.
fn chain_edges(
    segments: &[(usize, usize)],
    crossing: &[Option<(f64, f64)>],
) -> Vec<(Vec<(f64, f64)>, bool)> {
    let mut adjacent: Vec<Vec<usize>> = vec![Vec::new(); crossing.len()];
    for (index, &(a, b)) in segments.iter().enumerate() {
        adjacent[a].push(index);
        adjacent[b].push(index);
    }
    let degrees: Vec<usize> = adjacent.iter().map(Vec::len).collect();
    let mut used = vec![false; segments.len()];
    let step = |current: usize, used: &mut [bool]| -> Option<usize> {
        for &segment in &adjacent[current] {
            if used[segment] {
                continue;
            }
            used[segment] = true;
            let (a, b) = segments[segment];
            return Some(if a == current { b } else { a });
        }
        None
    };
    let walk = |start: usize, closed: bool, used: &mut [bool]| -> Option<Vec<(f64, f64)>> {
        if adjacent[start].iter().all(|&segment| used[segment]) {
            return None;
        }
        let mut edges = vec![start];
        let mut current = start;
        for _ in 0..=segments.len() {
            let Some(next) = step(current, used) else {
                break;
            };
            if next == start {
                break;
            }
            edges.push(next);
            current = next;
        }
        let mut points = Vec::with_capacity(edges.len());
        for edge in edges {
            let Some(point) = crossing[edge] else {
                continue;
            };
            if points.last() == Some(&point) {
                continue;
            }
            points.push(point);
        }
        if closed && points.len() > 1 && points.first() == points.last() {
            points.pop();
        }
        let enough = if closed { 3 } else { 2 };
        (points.len() >= enough).then_some(points)
    };
    let mut lines = Vec::new();
    for (start, degree) in degrees.iter().enumerate() {
        if *degree != 1 {
            continue;
        }
        if let Some(points) = walk(start, false, &mut used) {
            lines.push((points, false));
        }
    }
    for (start, degree) in degrees.iter().enumerate() {
        if *degree != 2 {
            continue;
        }
        if let Some(points) = walk(start, true, &mut used) {
            lines.push((points, true));
        }
    }
    lines
}

/// The contour lines of `samples`, over the rectangle `x` × `y`, in that
/// same coordinate. `levels` lines, the first the lowest.
pub(crate) fn trace_density_contours(
    samples: &[(f64, f64)],
    x: (f64, f64),
    y: (f64, f64),
    cells: usize,
    levels: usize,
) -> Vec<ContourLine> {
    if samples.len() < MIN_CONTOUR_POINTS || cells < 2 || levels == 0 {
        return Vec::new();
    }
    if !(x.1 > x.0 && y.1 > y.0) {
        return Vec::new();
    }
    let grid = kde::density_grid_2d(samples, x, y, cells);
    let peak = grid.iter().copied().fold(0.0_f64, f64::max);
    if peak <= 0.0 {
        return Vec::new();
    }
    let mut lines = Vec::new();
    for level in 1..=levels {
        let threshold = peak * level as f64 / (levels as f64 + 1.0);
        for (points, closed) in trace_threshold(&grid, cells, threshold, x, y) {
            lines.push(ContourLine {
                points,
                closed,
                level,
            });
        }
    }
    lines
}

/// Returns `true` if segment `a..b` intersects the axis-aligned box `[x0, x1] x [y0, y1]`.
pub(crate) fn segment_intersects_box(
    a: Point,
    b: Point,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
) -> bool {
    let mut t0 = 0.0_f32;
    let mut t1 = 1.0_f32;
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    for (p, q) in [
        (-dx, a.x - x0),
        (dx, x1 - a.x),
        (-dy, a.y - y0),
        (dy, y1 - a.y),
    ] {
        if p.abs() <= f32::EPSILON {
            if q < 0.0 {
                return false;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
            if t0 > t1 {
                return false;
            }
        }
    }
    true
}

/// Returns `true` if any polyline intersects the slightly padded label box.
pub(crate) fn box_intersects_polylines(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    runs: &[Vec<Point>],
) -> bool {
    let (x0, y0, x1, y1) = (x - 2.0, y - 2.0, x + w + 2.0, y + h + 2.0);
    runs.iter().any(|run| {
        run.windows(2)
            .any(|pair| segment_intersects_box(pair[0], pair[1], x0, y0, x1, y1))
    })
}

#[cfg(test)]
mod tests {
    use super::{
        ContourAxisScale, ContourLine, DensityContour, MarginalBins, Regression, RegressionFit,
        box_intersects_polylines, estimate_contour_work, trace_density_contours, trace_threshold,
    };
    use crate::{AxisScale, Point, Series};

    fn close(found: &[f64], wanted: &[f64]) {
        assert_eq!(wanted.len(), found.len(), "{found:?}");
        for (a, b) in found.iter().zip(wanted) {
            assert!(
                (a - b).abs() < 1e-6 * b.abs().max(1.0),
                "{found:?} is not {wanted:?}"
            );
        }
    }

    #[test]
    fn fitted_curves() {
        // Points on a line give the line back.
        let line = RegressionFit::new(Regression::Linear, 2, &[(0.0, 1.0), (1.0, 3.0), (2.0, 5.0)])
            .unwrap();
        close(&line.coefficients, &[1.0, 2.0]);
        assert_eq!("y = 2x + 1", line.formula());
        assert!((line.value(10.0) - 21.0).abs() < 1e-9);
        // Otherwise the line closest to them, by least squares.
        let line = RegressionFit::new(Regression::Linear, 2, &[(0.0, 0.0), (1.0, 1.0), (2.0, 1.0)])
            .unwrap();
        close(&line.coefficients, &[1.0 / 6.0, 0.5]);
        assert_eq!("y = 0.5x + 0.167", line.formula());
        let down = RegressionFit::new(Regression::Linear, 2, &[(0.0, -1.0), (1.0, -3.0)]).unwrap();
        assert_eq!("y = -2x - 1", down.formula());

        // A parabola: y = x² - 2x + 3.
        let points: Vec<(f64, f64)> = (-2..=3)
            .map(|x| (x as f64, (x * x - 2 * x + 3) as f64))
            .collect();
        let parabola = RegressionFit::new(Regression::Polynomial, 2, &points).unwrap();
        close(&parabola.coefficients, &[3.0, -2.0, 1.0]);
        assert_eq!("y = x^2 - 2x + 3", parabola.formula());
        // A higher order than the points can tell is cut down to it, and
        // to 6 at most.
        let cut = RegressionFit::new(Regression::Polynomial, 5, &points[..3]).unwrap();
        assert_eq!(3, cut.coefficients.len());
        let many: Vec<(f64, f64)> = (0..20).map(|x| (x as f64, (x % 3) as f64)).collect();
        assert_eq!(
            7,
            RegressionFit::new(Regression::Polynomial, 50, &many)
                .unwrap()
                .coefficients
                .len()
        );
        // Far from 0 the fit holds as well: y = x²/2 around x = 1000.
        let far: Vec<(f64, f64)> = (1000..=1010)
            .map(|x| (x as f64, (x * x) as f64 / 2.0))
            .collect();
        let fit = RegressionFit::new(Regression::Polynomial, 2, &far).unwrap();
        assert!(
            (fit.value(1005.0) - 505_012.5).abs() < 1e-3,
            "{}",
            fit.value(1005.0)
        );

        // y = 2·e^(x/2), and y = 1 + 3·ln(x).
        let points: Vec<(f64, f64)> = (0..5)
            .map(|x| (x as f64, 2.0 * (x as f64 / 2.0).exp()))
            .collect();
        let exponential = RegressionFit::new(Regression::Exponential, 2, &points).unwrap();
        close(&exponential.coefficients, &[2.0, 0.5]);
        assert_eq!("y = 2e^(0.5x)", exponential.formula());
        let points: Vec<(f64, f64)> = (1..6)
            .map(|x| (x as f64, 1.0 + 3.0 * (x as f64).ln()))
            .collect();
        let logarithmic = RegressionFit::new(Regression::Logarithmic, 2, &points).unwrap();
        close(&logarithmic.coefficients, &[1.0, 3.0]);
        assert_eq!("y = 1 + 3ln(x)", logarithmic.formula());
        // Points that have no logarithm are left out of the fit.
        let mixed = [
            (-1.0, 5.0),
            (0.0, 9.0),
            (1.0, 1.0),
            (std::f64::consts::E, 4.0),
        ];
        close(
            &RegressionFit::new(Regression::Logarithmic, 2, &mixed)
                .unwrap()
                .coefficients,
            &[1.0, 3.0],
        );

        // Nothing to fit: one point, points above each other, no numbers.
        for points in [
            vec![(1.0, 2.0)],
            vec![(1.0, 2.0), (1.0, 5.0)],
            vec![(f64::NAN, 1.0), (2.0, f64::INFINITY)],
            vec![],
        ] {
            for kind in [
                Regression::Linear,
                Regression::Polynomial,
                Regression::Exponential,
                Regression::Logarithmic,
            ] {
                assert_eq!(
                    None,
                    RegressionFit::new(kind, 2, &points),
                    "{kind:?} {points:?}"
                );
            }
        }
    }

    #[test]
    fn marginal_bins_span_the_axis() {
        // Four equal bins from the axis minimum to its maximum, the last
        // edge included and a value outside the axis left out.
        let bins = MarginalBins::new(0.0, 4.0, 100, 4).unwrap();
        assert_eq!((0.0, 1.0, 4), (bins.start, bins.width, bins.count));
        assert_eq!(Some(0), bins.index(0.0));
        assert_eq!(Some(0), bins.index(0.999));
        assert_eq!(Some(1), bins.index(1.0));
        assert_eq!(Some(3), bins.index(4.0));
        assert_eq!(None, bins.index(-0.1));
        assert_eq!(None, bins.index(4.1));
        assert_eq!(
            vec![2, 1, 0, 1],
            bins.count_values([0.0, 0.5, 1.0, 4.0, 5.0].into_iter())
        );
        // No range to divide: the points all sit on one value.
        assert_eq!(None, MarginalBins::new(2.0, 2.0, 10, 4));
        // Asked for too many, and asked for none: capped, or derived.
        assert_eq!(40, MarginalBins::new(0.0, 10.0, 5, 1000).unwrap().count);
        // 20 points → Sturges asks for 6.
        assert_eq!(6, MarginalBins::new(0.0, 12.0, 20, 0).unwrap().count);
    }

    fn near(found: (f64, f64), wanted: (f64, f64)) -> bool {
        (found.0 - wanted.0).abs() < 1e-6 && (found.1 - wanted.1).abs() < 1e-6
    }

    fn has_point(points: &[(f64, f64)], wanted: (f64, f64)) -> bool {
        points.iter().any(|point| near(*point, wanted))
    }

    /// Even-odd ray cast. A point on the boundary is not what the tests ask.
    fn encloses(points: &[(f64, f64)], x: f64, y: f64) -> bool {
        let mut crossings = 0;
        for index in 0..points.len() {
            let (x1, y1) = points[index];
            let (x2, y2) = points[(index + 1) % points.len()];
            if (y1 > y) != (y2 > y) {
                let at = x1 + (y - y1) * (x2 - x1) / (y2 - y1);
                if x < at {
                    crossings += 1;
                }
            }
        }
        crossings % 2 == 1
    }

    #[test]
    fn marching_squares_rings_a_peak_and_skips_a_flat_cell() {
        // A single high node in the middle of a 3×3 grid. The four cells
        // around it share their edges and come back to one diamond.
        let mut grid = vec![0.0; 9];
        grid[4] = 1.0;
        let lines = trace_threshold(&grid, 2, 0.5, (0.0, 2.0), (0.0, 2.0));
        assert_eq!(1, lines.len(), "{lines:?}");
        assert!(lines[0].1);
        for point in [(1.0, 0.5), (0.5, 1.0), (1.0, 1.5), (1.5, 1.0)] {
            assert!(
                has_point(&lines[0].0, point),
                "{point:?} missing from {lines:?}"
            );
        }
        assert!(encloses(&lines[0].0, 1.0, 1.0));
        assert!(!encloses(&lines[0].0, 0.0, 0.0));

        // Over the peak there is nothing to cross, and a cell that is high
        // in every corner has no edge to cross either.
        assert!(trace_threshold(&grid, 2, 2.0, (0.0, 2.0), (0.0, 2.0)).is_empty());
        let flat = vec![1.0; 9];
        assert!(trace_threshold(&flat, 2, 0.5, (0.0, 2.0), (0.0, 2.0)).is_empty());
    }

    #[test]
    fn marching_squares_splits_a_saddle_by_its_middle() {
        // The two high corners are diagonal. The middle of the cell is the
        // average of the four corners.
        //   0 -- 1
        //   |    |
        //   1 -- 0
        let grid = vec![1.0, 0.0, 0.0, 1.0];
        let joined = trace_threshold(&grid, 1, 0.5, (0.0, 1.0), (0.0, 1.0));
        assert_eq!(2, joined.len(), "{joined:?}");
        assert!(joined.iter().all(|line| !line.1));
        assert!(
            joined
                .iter()
                .any(|line| has_point(&line.0, (0.5, 0.0)) && has_point(&line.0, (1.0, 0.5)))
        );
        assert!(
            joined
                .iter()
                .any(|line| has_point(&line.0, (0.0, 0.5)) && has_point(&line.0, (0.5, 1.0)))
        );

        // A higher line leaves the two high corners separate.
        let separate = trace_threshold(&grid, 1, 0.6, (0.0, 1.0), (0.0, 1.0));
        assert_eq!(2, separate.len(), "{separate:?}");
        assert!(
            separate
                .iter()
                .any(|line| has_point(&line.0, (0.4, 0.0)) && has_point(&line.0, (0.0, 0.4)))
        );
        assert!(
            separate
                .iter()
                .any(|line| has_point(&line.0, (0.6, 1.0)) && has_point(&line.0, (1.0, 0.6)))
        );
    }

    fn bounds_of(lines: &[ContourLine], level: usize) -> (f64, f64, f64, f64) {
        let mut bounds = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for line in lines
            .iter()
            .filter(|line| line.level == level && line.closed)
        {
            for (x, y) in &line.points {
                bounds.0 = bounds.0.min(*x);
                bounds.1 = bounds.1.min(*y);
                bounds.2 = bounds.2.max(*x);
                bounds.3 = bounds.3.max(*y);
            }
        }
        bounds
    }

    #[test]
    fn density_lines_ring_a_cluster_and_nest() {
        let samples: Vec<(f64, f64)> = (0..24)
            .map(|i| {
                let t = i as f64;
                (0.12 * (t * 1.3).sin(), 0.12 * (t * 0.7).cos())
            })
            .collect();
        let lines = trace_density_contours(&samples, (-8.0, 8.0), (-8.0, 8.0), 32, 4);
        let outer: Vec<_> = lines
            .iter()
            .filter(|line| line.level == 1 && line.closed)
            .collect();
        assert_eq!(
            1,
            outer.len(),
            "levels: {:?}",
            lines.iter().map(|l| l.level).collect::<Vec<_>>()
        );
        for (x, y) in &samples {
            assert!(
                encloses(&outer[0].points, *x, *y),
                "({x}, {y}) is outside the outer line"
            );
        }
        assert!(!encloses(&outer[0].points, -8.0, -8.0));
        let (outer_box, inner_box) = (bounds_of(&lines, 1), bounds_of(&lines, 4));
        assert!(outer_box.0 < inner_box.0 && inner_box.2 < outer_box.2);
        assert!(outer_box.1 < inner_box.1 && inner_box.3 < outer_box.3);
    }

    #[test]
    fn density_lines_split_two_clusters_at_the_high_line() {
        let mut samples = Vec::new();
        for i in 0..20 {
            let t = i as f64 * 0.2;
            samples.push((-6.0 + 0.05 * t.sin(), 0.05 * t.cos()));
            samples.push((6.0 + 0.05 * t.sin(), 0.05 * t.cos()));
        }
        let lines = trace_density_contours(&samples, (-12.0, 12.0), (-8.0, 8.0), 48, 4);
        let high: Vec<_> = lines
            .iter()
            .filter(|line| line.level == 4 && line.closed)
            .collect();
        assert_eq!(2, high.len(), "{high:?}");
        assert!(high.iter().any(|line| encloses(&line.points, -6.0, 0.0)));
        assert!(high.iter().any(|line| encloses(&line.points, 6.0, 0.0)));
        assert!(high.iter().all(|line| !encloses(&line.points, 0.0, 0.0)));
    }

    #[test]
    fn density_lines_of_a_straight_row_stay_finite() {
        // A short row in the middle of the axes: the contour stays off the
        // boundary, where it would be an open line.
        let samples: Vec<(f64, f64)> = (0..16).map(|i| (i as f64 * 0.2 - 1.5, 0.0)).collect();
        let lines = trace_density_contours(&samples, (-8.0, 8.0), (-8.0, 8.0), 16, 4);
        assert!(!lines.is_empty());
        for line in &lines {
            assert!(
                line.points
                    .iter()
                    .all(|p| p.0.is_finite() && p.1.is_finite())
            );
        }
        let outer = lines
            .iter()
            .find(|line| line.level == 1 && line.closed)
            .unwrap();
        assert!(encloses(&outer.points, 0.0, 0.0));
    }

    #[test]
    fn contour_axis_scale_and_work_contracts() {
        let log_axis = ContourAxisScale::new(1.0, 1000.0, AxisScale::Log(10.0));
        let (lo, hi) = log_axis.span().unwrap();
        assert!((lo - 0.0).abs() < 1e-12 && (hi - 3.0).abs() < 1e-12);
        let scaled = log_axis.to_scale(100.0).unwrap();
        assert!((scaled - 2.0).abs() < 1e-12);
        assert_eq!(None, log_axis.to_scale(0.0));
        assert_eq!(None, log_axis.to_scale(1001.0));
        assert!((log_axis.invert(2.0) - 100.0).abs() < 1e-4);
        assert_eq!(
            None,
            ContourAxisScale::new(1.0, 10.0, AxisScale::Log(1.0)).span()
        );

        let contour = DensityContour {
            levels: 2,
            grid_size: 16,
        };
        let series_small: Series = ("few", vec![1.0, 2.0, 3.0, 4.0]).into();
        assert_eq!(
            0,
            estimate_contour_work(
                &contour,
                &AxisScale::Linear,
                &AxisScale::Linear,
                &[series_small],
                false
            )
        );
        let series_large: Series = (
            "enough",
            (0..16).map(|v| (v + 1) as f32).collect::<Vec<f32>>(),
        )
            .into();
        let expected = 8 * 17 * 17 + 2 * 16 * 16;
        assert_eq!(
            expected,
            estimate_contour_work(
                &contour,
                &AxisScale::Linear,
                &AxisScale::Linear,
                &[series_large],
                false
            )
        );
    }

    #[test]
    fn box_intersects_polylines_detects_crossings() {
        let runs = vec![vec![Point::from((0.0, 0.0)), Point::from((10.0, 10.0))]];
        assert!(box_intersects_polylines(4.0, 4.0, 2.0, 2.0, &runs));
        assert!(!box_intersects_polylines(20.0, 0.0, 4.0, 4.0, &runs));
    }
}
