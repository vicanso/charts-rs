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

use super::util::*;
use std::fmt;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
/// A quadratic Bézier segment from `(x1, y1)` to `(x2, y2)` with a computed
/// control point.
pub struct QuadraticBezier {
    /// Start x coordinate.
    pub x1: f32,
    /// Start y coordinate.
    pub y1: f32,
    /// End x coordinate.
    pub x2: f32,
    /// End y coordinate.
    pub y2: f32,
}
impl fmt::Display for QuadraticBezier {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let x = (self.x1 + self.x1) / 2.0;
        let y = self.y1 + (self.y2 - self.y1) / 2.0;
        f.write_str("M")?;
        write_float_to(f, self.x1)?;
        f.write_str(" ")?;
        write_float_to(f, self.y1)?;
        f.write_str(" Q")?;
        write_float_to(f, x)?;
        f.write_str(" ")?;
        write_float_to(f, y)?;
        f.write_str(", ")?;
        write_float_to(f, self.x2)?;
        f.write_str(" ")?;
        write_float_to(f, self.y2)
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
struct ControlPoint {
    left: Option<Point>,
    right: Option<Point>,
}

// http://scaledinnovation.com/analytics/splines/aboutSplines.html
fn get_control_points(
    p: &Point,
    left: Option<&Point>,
    right: Option<&Point>,
    t: f32,
) -> ControlPoint {
    let x0 = left.unwrap_or(p).x;
    let y0 = left.unwrap_or(p).y;
    let x1 = p.x;
    let y1 = p.y;
    let x2 = right.unwrap_or(p).x;
    let y2 = right.unwrap_or(p).y;

    let dx01 = x1 - x0;
    let dy01 = y1 - y0;
    let d01 = (dx01 * dx01 + dy01 * dy01).sqrt();
    let dx12 = x2 - x1;
    let dy12 = y2 - y1;
    let d12 = (dx12 * dx12 + dy12 * dy12).sqrt();
    // scaling factor for triangle Ta
    let fa = t * d01 / (d01 + d12);
    // ditto for Tb, simplifies to fb=t-fa
    let fb = t * d12 / (d01 + d12);
    // x2-x0 is the width of triangle T
    let p1x = x1 - fa * (x2 - x0);
    // y2-y0 is the height of T
    let p1y = y1 - fa * (y2 - y0);
    let p2x = x1 + fb * (x2 - x0);
    let p2y = y1 + fb * (y2 - y0);

    let mut cpl = None;
    let mut cpr = None;
    if left.is_some() {
        cpl = Some((p1x, p1y).into());
    }
    if right.is_some() {
        cpr = Some((p2x, p2y).into());
    }
    ControlPoint {
        left: cpl,
        right: cpr,
    }
}

#[inline]
fn clamp_control_point(points: &[Point], index: usize, mut cp: ControlPoint) -> ControlPoint {
    let (Some(cpl), Some(cpr)) = (cp.left, cp.right) else {
        return cp;
    };
    let py = points[index].y;
    let seg_l = py - points[index - 1].y;
    let seg_r = points[index + 1].y - py;
    if seg_l * seg_r <= 0.0 {
        cp.left = Some((cpl.x, py).into());
        cp.right = Some((cpr.x, py).into());
    } else {
        let dy_l = (py - cpl.y).abs();
        let dy_r = (cpr.y - py).abs();
        let scale = (seg_l.abs() / dy_l.max(f32::EPSILON))
            .min(seg_r.abs() / dy_r.max(f32::EPSILON))
            .min(1.0);
        cp.left = Some((cpl.x, py - (py - cpl.y) * scale).into());
        cp.right = Some((cpr.x, py + (cpr.y - py) * scale).into());
    }
    cp
}

#[inline]
fn control_point_at(
    points: &[Point],
    index: usize,
    close: bool,
    tension: f32,
    clamp_monotone: bool,
) -> ControlPoint {
    let count = points.len();
    let left = if index >= 1 {
        Some(&points[index - 1])
    } else if close {
        points.last()
    } else {
        None
    };
    let right = if index + 1 < count {
        Some(&points[index + 1])
    } else if close {
        points.first()
    } else {
        None
    };
    let cp = get_control_points(&points[index], left, right, tension);
    if clamp_monotone && index > 0 && index + 1 < count {
        clamp_control_point(points, index, cp)
    } else {
        cp
    }
}

#[derive(Clone, PartialEq, Debug, Default)]
/// Builds an SVG path of smooth segments through the given points.
pub struct SmoothCurve {
    /// The points the curve passes through.
    pub points: Vec<Point>,
    /// Closes the curve back to the first point.
    pub close: bool,
}
impl SmoothCurve {
    /// Writes the path data for `points`. Coordinates are formatted into a
    /// stack buffer, so a long series does not allocate a string per number.
    pub(crate) fn write_points(
        points: &[Point],
        close: bool,
        out: &mut impl fmt::Write,
    ) -> fmt::Result {
        Self::write_points_with(points, close, false, out)
    }

    /// Writes smooth path data with vertical overshoot clamping when `points`
    /// form an open x-monotonic sequence (both increasing and decreasing x).
    pub(crate) fn write_monotone_points(
        points: &[Point],
        close: bool,
        out: &mut impl fmt::Write,
    ) -> fmt::Result {
        Self::write_points_with(points, close, true, out)
    }

    /// Writes smooth path data starting with `L x y` instead of `M x,y`, for
    /// chaining the return edge of a `SmoothBand`.
    pub(crate) fn write_points_joined(
        points: &[Point],
        monotone_y: bool,
        out: &mut impl fmt::Write,
    ) -> fmt::Result {
        Self::write_points_impl(points, false, monotone_y, true, out)
    }

    fn write_points_with(
        points: &[Point],
        close: bool,
        monotone_y: bool,
        out: &mut impl fmt::Write,
    ) -> fmt::Result {
        Self::write_points_impl(points, close, monotone_y, false, out)
    }

    fn write_points_impl(
        points: &[Point],
        close: bool,
        monotone_y: bool,
        join_with_line: bool,
        out: &mut impl fmt::Write,
    ) -> fmt::Result {
        let count = points.len();
        if count == 0 {
            return Ok(());
        }
        let tension = 0.25;
        // Prevent cubic spline overshoot on open x-monotonic series (e.g. bump
        // charts with flat plateaus or local extrema) by clamping control-point
        // y values inside their adjacent segment intervals while preserving C1
        // tangent continuity.
        let clamp_monotone = monotone_y
            && !close
            && count >= 3
            && (points.windows(2).all(|w| w[1].x > w[0].x)
                || points.windows(2).all(|w| w[1].x < w[0].x));

        let first_cp = control_point_at(points, 0, close, tension, clamp_monotone);
        let mut curr_cp = first_cp;

        if join_with_line {
            out.write_str(" L")?;
            write_float_to(out, points[0].x)?;
            out.write_str(" ")?;
            write_float_to(out, points[0].y)?;
        } else {
            out.write_str("M")?;
            write_float_to(out, points[0].x)?;
            out.write_str(",")?;
            write_float_to(out, points[0].y)?;
        }

        for index in 0..count {
            let (next_cp, next_point) = if index + 1 < count {
                (
                    control_point_at(points, index + 1, close, tension, clamp_monotone),
                    &points[index + 1],
                )
            } else if close {
                (first_cp, &points[0])
            } else {
                break;
            };
            let cp1 = curr_cp.right;
            let cp2 = next_cp.left;
            if let Some(cp1_value) = cp1
                && let Some(cp2_value) = cp2
            {
                out.write_str(" C")?;
                write_float_to(out, cp1_value.x)?;
                out.write_str(" ")?;
                write_float_to(out, cp1_value.y)?;
                out.write_str(", ")?;
                write_float_to(out, cp2_value.x)?;
                out.write_str(" ")?;
                write_float_to(out, cp2_value.y)?;
                out.write_str(", ")?;
                write_float_to(out, next_point.x)?;
                out.write_str(" ")?;
                write_float_to(out, next_point.y)?;
            } else {
                let p = cp1.unwrap_or(cp2.unwrap_or_default());
                out.write_str(" Q")?;
                write_float_to(out, p.x)?;
                out.write_str(" ")?;
                write_float_to(out, p.y)?;
                out.write_str(", ")?;
                write_float_to(out, next_point.x)?;
                out.write_str(" ")?;
                write_float_to(out, next_point.y)?;
            }
            curr_cp = next_cp;
        }
        Ok(())
    }
}

impl fmt::Display for SmoothCurve {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        SmoothCurve::write_points(&self.points, self.close, f)
    }
}

#[cfg(test)]
mod tests {
    use super::{QuadraticBezier, SmoothCurve};
    use pretty_assertions::assert_eq;
    #[test]
    fn quadratic_bezier() {
        let str = QuadraticBezier {
            x1: 10.0,
            y1: 30.0,
            x2: 30.0,
            y2: 10.0,
        }
        .to_string();
        assert_eq!("M10 30 Q10 20, 30 10", str);
    }

    #[test]
    fn smooth_curve() {
        let str = SmoothCurve {
            points: vec![
                (10.0, 10.0).into(),
                (20.0, 50.0).into(),
                (30.0, 80.0).into(),
                (40.0, 30.0).into(),
                (50.0, 10.0).into(),
            ],
            close: false,
        }
        .to_string();
        assert_eq!(
            "M10,10 C12.5 20, 17.2 40.1, 20 50 C22.2 57.6, 28.1 81.9, 30 80 C33.1 76.9, 36.5 42.2, 40 30 C41.5 24.7, 47.5 15, 50 10",
            str
        );

        let str = SmoothCurve {
            points: vec![
                (10.0, 10.0).into(),
                (20.0, 50.0).into(),
                (30.0, 80.0).into(),
                (40.0, 30.0).into(),
                (50.0, 10.0).into(),
            ],
            close: true,
        }
        .to_string();
        assert_eq!(
            "M10,10 C6.2 15.1, 17.2 40.1, 20 50 C22.2 57.6, 28.1 81.9, 30 80 C33.1 76.9, 36.5 42.2, 40 30 C41.5 24.7, 52.7 11.8, 50 10 C45.2 6.8, 13.7 5.1, 10 10",
            str
        );

        // Short & degenerate point slices with open/closed curves.
        assert_eq!(
            "",
            SmoothCurve {
                points: vec![],
                close: false
            }
            .to_string()
        );
        assert_eq!(
            "",
            SmoothCurve {
                points: vec![],
                close: true
            }
            .to_string()
        );
        assert_eq!(
            "M10,20",
            SmoothCurve {
                points: vec![(10.0, 20.0).into()],
                close: false
            }
            .to_string()
        );
        assert_eq!(
            "M10,20 C0 0, 0 0, 10 20",
            SmoothCurve {
                points: vec![(10.0, 20.0).into()],
                close: true
            }
            .to_string()
        );
        assert_eq!(
            "M10,20 C10 20, 30 40, 30 40 C30 40, 10 20, 10 20",
            SmoothCurve {
                points: vec![(10.0, 20.0).into(), (30.0, 40.0).into()],
                close: true
            }
            .to_string()
        );
    }

    #[test]
    fn smooth_curve_no_y_overshoot_on_monotonic_x() {
        // Simulates a bump-chart plateau series [1, 2, 2, 1, 1, 3] mapped to pixels,
        // both forward (ascending x) and reversed (descending x, as used by SmoothBand).
        let base = vec![
            (0.0, 20.0).into(),
            (50.0, 60.0).into(),
            (100.0, 60.0).into(),
            (150.0, 20.0).into(),
            (200.0, 20.0).into(),
            (250.0, 100.0).into(),
        ];
        let reversed: Vec<_> = base.iter().copied().rev().collect();
        for pts in [base, reversed] {
            let mut d = String::new();
            SmoothCurve::write_monotone_points(&pts, false, &mut d).unwrap();
            let segs: Vec<&str> = d.split(" C").skip(1).collect();
            assert_eq!(segs.len(), pts.len() - 1);
            for (i, seg) in segs.iter().enumerate() {
                let y_lo = pts[i].y.min(pts[i + 1].y);
                let y_hi = pts[i].y.max(pts[i + 1].y);
                let coords: Vec<f32> = seg
                    .replace(',', " ")
                    .split_whitespace()
                    .map(|s| s.parse::<f32>().unwrap())
                    .collect();
                assert_eq!(coords.len(), 6);
                for &cy in &[coords[1], coords[3], coords[5]] {
                    assert!(
                        cy >= y_lo - 0.05 && cy <= y_hi + 0.05,
                        "segment {i} y={cy} overshoots [{y_lo}, {y_hi}] in {d}"
                    );
                }
            }
        }
    }
}
