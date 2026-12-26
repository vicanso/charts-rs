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

/// Builds compact SVG path `d` strings directly into an output `String` in
/// exact 0.1 px (`i64` tenths) integer coordinates with zero intermediate
/// allocations.
pub(crate) struct PathBuilder<'a> {
    out: &'a mut String,
    cx: i64,
    cy: i64,
    sx: i64,
    sy: i64,
    last_cmd: u8,
    after_num: bool,
    last_has_dot: bool,
    has_moved: bool,
}

#[inline]
pub(crate) fn to_tenths(v: f32) -> i64 {
    if !v.is_finite() {
        return 0;
    }
    (v.clamp(-1e14, 1e14) as f64 * 10.0).round_ties_even() as i64
}

#[inline]
pub(crate) fn tenths_to_f32(t: i64) -> f32 {
    ((t as f64) / 10.0) as f32
}

/// Typed path command in absolute canvas coordinates (0.1 px quantized when
/// produced through [`PathCmdBuf`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum PathCmd {
    MoveTo(f32, f32),
    LineTo(f32, f32),
    CubicTo(f32, f32, f32, f32, f32, f32),
    QuadTo(f32, f32, f32, f32),
    ArcTo {
        rx: f32,
        ry: f32,
        rot: f32,
        large_arc: bool,
        sweep: bool,
        x: f32,
        y: f32,
    },
    Close,
}

/// Shared sink implemented by both [`PathBuilder`] (streaming SVG `d`) and
/// [`PathCmdBuf`] (collecting typed [`PathCmd`] segments without string
/// serialization).
pub(crate) trait PathSink {
    fn move_to(&mut self, x: f32, y: f32);
    fn line_to(&mut self, x: f32, y: f32);
    fn cubic_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32);
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32);
    #[allow(clippy::too_many_arguments)]
    fn arc_to(&mut self, rx: f32, ry: f32, rot: f32, large: u8, sweep: u8, x: f32, y: f32);
    fn close(&mut self);
}

/// Collects typed [`PathCmd`] segments using the exact same `0.1 px` tenths
/// quantization rules as [`PathBuilder`].
#[derive(Default)]
pub(crate) struct PathCmdBuf {
    pub(crate) cmds: Vec<PathCmd>,
}

impl PathCmdBuf {
    pub(crate) fn with_capacity(cap: usize) -> Self {
        Self {
            cmds: Vec::with_capacity(cap),
        }
    }
}

impl PathSink for PathCmdBuf {
    #[inline]
    fn move_to(&mut self, x: f32, y: f32) {
        self.cmds.push(PathCmd::MoveTo(
            tenths_to_f32(to_tenths(x)),
            tenths_to_f32(to_tenths(y)),
        ));
    }

    #[inline]
    fn line_to(&mut self, x: f32, y: f32) {
        self.cmds.push(PathCmd::LineTo(
            tenths_to_f32(to_tenths(x)),
            tenths_to_f32(to_tenths(y)),
        ));
    }

    #[inline]
    fn cubic_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.cmds.push(PathCmd::CubicTo(
            tenths_to_f32(to_tenths(x1)),
            tenths_to_f32(to_tenths(y1)),
            tenths_to_f32(to_tenths(x2)),
            tenths_to_f32(to_tenths(y2)),
            tenths_to_f32(to_tenths(x)),
            tenths_to_f32(to_tenths(y)),
        ));
    }

    #[inline]
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.cmds.push(PathCmd::QuadTo(
            tenths_to_f32(to_tenths(x1)),
            tenths_to_f32(to_tenths(y1)),
            tenths_to_f32(to_tenths(x)),
            tenths_to_f32(to_tenths(y)),
        ));
    }

    #[inline]
    fn arc_to(&mut self, rx: f32, ry: f32, rot: f32, large: u8, sweep: u8, x: f32, y: f32) {
        let rx_t = to_tenths(rx);
        let ry_t = to_tenths(ry);
        if rx_t == 0 && ry_t == 0 {
            self.line_to(x, y);
            return;
        }
        self.cmds.push(PathCmd::ArcTo {
            rx: tenths_to_f32(rx_t),
            ry: tenths_to_f32(ry_t),
            rot: tenths_to_f32(to_tenths(rot)),
            large_arc: large != 0,
            sweep: sweep != 0,
            x: tenths_to_f32(to_tenths(x)),
            y: tenths_to_f32(to_tenths(y)),
        });
    }

    #[inline]
    fn close(&mut self) {
        self.cmds.push(PathCmd::Close);
    }
}

#[inline]
fn digit_count(mut mag: u64) -> usize {
    if mag < 10 {
        return 1;
    }
    if mag < 100 {
        return 2;
    }
    if mag < 1_000 {
        return 3;
    }
    if mag < 10_000 {
        return 4;
    }
    if mag < 100_000 {
        return 5;
    }
    if mag < 1_000_000 {
        return 6;
    }
    let mut digits = 6;
    mag /= 1_000_000;
    while mag > 0 {
        digits += 1;
        mag /= 10;
    }
    digits
}

#[inline]
fn tenths_len(t: i64) -> usize {
    if t == 0 {
        return 1;
    }
    let neg = usize::from(t < 0);
    let mag = t.unsigned_abs();
    let int_part = mag / 10;
    let frac = mag % 10;
    let int_len = if int_part == 0 {
        0
    } else {
        digit_count(int_part)
    };
    let frac_len = if frac == 0 { 0 } else { 2 };
    neg + int_len + frac_len
}

#[inline]
fn needs_sep(after_num: bool, last_has_dot: bool, t: i64) -> bool {
    if !after_num || t < 0 {
        return false;
    }
    !(t > 0 && t < 10 && last_has_dot)
}

#[inline]
fn format_tenths_into(t: i64, buf: &mut [u8; 24]) -> (&str, bool) {
    if t == 0 {
        buf[23] = b'0';
        return (std::str::from_utf8(&buf[23..]).unwrap_or("0"), false);
    }
    let neg = t < 0;
    let mag = t.unsigned_abs();
    let mut int_part = mag / 10;
    let frac = (mag % 10) as u8;
    let mut pos = buf.len();
    let has_dot = frac != 0;
    if has_dot {
        pos -= 1;
        buf[pos] = b'0' + frac;
        pos -= 1;
        buf[pos] = b'.';
    }
    while int_part > 0 {
        pos -= 1;
        buf[pos] = b'0' + (int_part % 10) as u8;
        int_part /= 10;
    }
    if neg {
        pos -= 1;
        buf[pos] = b'-';
    }
    (std::str::from_utf8(&buf[pos..]).unwrap_or(""), has_dot)
}

impl<'a> PathBuilder<'a> {
    #[inline]
    pub(crate) fn new(out: &'a mut String) -> Self {
        Self {
            out,
            cx: 0,
            cy: 0,
            sx: 0,
            sy: 0,
            last_cmd: 0,
            after_num: false,
            last_has_dot: false,
            has_moved: false,
        }
    }

    #[inline]
    fn command(&mut self, cmd: u8) {
        if self.last_cmd == cmd && !matches!(cmd, b'M' | b'm' | b'z') {
            return;
        }
        self.out.push(cmd as char);
        self.last_cmd = cmd;
        self.after_num = false;
        self.last_has_dot = false;
    }

    #[inline]
    fn push_tenths(&mut self, t: i64) {
        if needs_sep(self.after_num, self.last_has_dot, t) {
            self.out.push(' ');
        }
        let mut buf = [0u8; 24];
        let (s, has_dot) = format_tenths_into(t, &mut buf);
        self.out.push_str(s);
        self.after_num = true;
        self.last_has_dot = has_dot;
    }

    #[inline]
    fn push_flag(&mut self, flag: u8) {
        if self.after_num {
            self.out.push(' ');
        }
        self.out.push(if flag != 0 { '1' } else { '0' });
        self.after_num = true;
        self.last_has_dot = false;
    }

    #[inline]
    fn single_cost(&self, cmd: u8, a: i64) -> usize {
        let prefix = if self.last_cmd == cmd && !matches!(cmd, b'M' | b'm' | b'z') {
            usize::from(needs_sep(self.after_num, self.last_has_dot, a))
        } else {
            1
        };
        prefix + tenths_len(a)
    }

    #[inline]
    fn pair_cost(&self, cmd: u8, a: i64, b: i64) -> usize {
        let a_has_dot = !a.unsigned_abs().is_multiple_of(10);
        self.single_cost(cmd, a) + usize::from(needs_sep(true, a_has_dot, b)) + tenths_len(b)
    }

    #[inline]
    pub(crate) fn move_to(&mut self, x: f32, y: f32) {
        let x_t = to_tenths(x);
        let y_t = to_tenths(y);
        let dx = x_t - self.cx;
        let dy = y_t - self.cy;
        if !self.has_moved || self.pair_cost(b'M', x_t, y_t) <= self.pair_cost(b'm', dx, dy) {
            self.command(b'M');
            self.push_tenths(x_t);
            self.push_tenths(y_t);
        } else {
            self.command(b'm');
            self.push_tenths(dx);
            self.push_tenths(dy);
        }
        self.has_moved = true;
        self.cx = x_t;
        self.cy = y_t;
        self.sx = x_t;
        self.sy = y_t;
    }

    #[inline]
    pub(crate) fn line_to(&mut self, x: f32, y: f32) {
        let x_t = to_tenths(x);
        let y_t = to_tenths(y);
        let dx = x_t - self.cx;
        let dy = y_t - self.cy;
        if dy == 0 {
            if self.single_cost(b'H', x_t) < self.single_cost(b'h', dx) {
                self.command(b'H');
                self.push_tenths(x_t);
            } else {
                self.command(b'h');
                self.push_tenths(dx);
            }
        } else if dx == 0 {
            if self.single_cost(b'V', y_t) < self.single_cost(b'v', dy) {
                self.command(b'V');
                self.push_tenths(y_t);
            } else {
                self.command(b'v');
                self.push_tenths(dy);
            }
        } else if self.pair_cost(b'L', x_t, y_t) < self.pair_cost(b'l', dx, dy) {
            self.command(b'L');
            self.push_tenths(x_t);
            self.push_tenths(y_t);
        } else {
            self.command(b'l');
            self.push_tenths(dx);
            self.push_tenths(dy);
        }
        self.cx = x_t;
        self.cy = y_t;
    }

    #[inline]
    pub(crate) fn line_segment(&mut self, x1: f32, y1: f32, x2: f32, y2: f32) {
        self.move_to(x1, y1);
        self.line_to(x2, y2);
    }

    #[inline]
    pub(crate) fn cubic_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let x1_t = to_tenths(x1);
        let y1_t = to_tenths(y1);
        let x2_t = to_tenths(x2);
        let y2_t = to_tenths(y2);
        let x_t = to_tenths(x);
        let y_t = to_tenths(y);
        self.command(b'c');
        self.push_tenths(x1_t - self.cx);
        self.push_tenths(y1_t - self.cy);
        self.push_tenths(x2_t - self.cx);
        self.push_tenths(y2_t - self.cy);
        self.push_tenths(x_t - self.cx);
        self.push_tenths(y_t - self.cy);
        self.cx = x_t;
        self.cy = y_t;
    }

    #[inline]
    pub(crate) fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let x1_t = to_tenths(x1);
        let y1_t = to_tenths(y1);
        let x_t = to_tenths(x);
        let y_t = to_tenths(y);
        self.command(b'q');
        self.push_tenths(x1_t - self.cx);
        self.push_tenths(y1_t - self.cy);
        self.push_tenths(x_t - self.cx);
        self.push_tenths(y_t - self.cy);
        self.cx = x_t;
        self.cy = y_t;
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    pub(crate) fn arc_to(
        &mut self,
        rx: f32,
        ry: f32,
        rot: f32,
        large: u8,
        sweep: u8,
        x: f32,
        y: f32,
    ) {
        let rx_t = to_tenths(rx);
        let ry_t = to_tenths(ry);
        if rx_t == 0 && ry_t == 0 {
            self.line_to(x, y);
            return;
        }
        let rot_t = to_tenths(rot);
        let x_t = to_tenths(x);
        let y_t = to_tenths(y);
        let dx = x_t - self.cx;
        let dy = y_t - self.cy;
        let abs_cmd_cost = if self.last_cmd == b'A' {
            usize::from(needs_sep(self.after_num, self.last_has_dot, rx_t))
        } else {
            1
        };
        let rel_cmd_cost = if self.last_cmd == b'a' {
            usize::from(needs_sep(self.after_num, self.last_has_dot, rx_t))
        } else {
            1
        };
        let x_has_dot = !x_t.unsigned_abs().is_multiple_of(10);
        let dx_has_dot = !dx.unsigned_abs().is_multiple_of(10);
        let abs_cost = abs_cmd_cost
            + usize::from(x_t >= 0)
            + tenths_len(x_t)
            + usize::from(needs_sep(true, x_has_dot, y_t))
            + tenths_len(y_t);
        let rel_cost = rel_cmd_cost
            + usize::from(dx >= 0)
            + tenths_len(dx)
            + usize::from(needs_sep(true, dx_has_dot, dy))
            + tenths_len(dy);
        if abs_cost < rel_cost {
            self.command(b'A');
            self.push_tenths(rx_t);
            self.push_tenths(ry_t);
            self.push_tenths(rot_t);
            self.push_flag(large);
            self.push_flag(sweep);
            self.push_tenths(x_t);
            self.push_tenths(y_t);
        } else {
            self.command(b'a');
            self.push_tenths(rx_t);
            self.push_tenths(ry_t);
            self.push_tenths(rot_t);
            self.push_flag(large);
            self.push_flag(sweep);
            self.push_tenths(dx);
            self.push_tenths(dy);
        }
        self.cx = x_t;
        self.cy = y_t;
    }

    #[inline]
    pub(crate) fn close(&mut self) {
        self.command(b'z');
        self.cx = self.sx;
        self.cy = self.sy;
    }
}

impl PathSink for PathBuilder<'_> {
    #[inline]
    fn move_to(&mut self, x: f32, y: f32) {
        self.move_to(x, y);
    }

    #[inline]
    fn line_to(&mut self, x: f32, y: f32) {
        self.line_to(x, y);
    }

    #[inline]
    fn cubic_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.cubic_to(x1, y1, x2, y2, x, y);
    }

    #[inline]
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.quad_to(x1, y1, x, y);
    }

    #[inline]
    fn arc_to(&mut self, rx: f32, ry: f32, rot: f32, large: u8, sweep: u8, x: f32, y: f32) {
        self.arc_to(rx, ry, rot, large, sweep, x, y);
    }

    #[inline]
    fn close(&mut self) {
        self.close();
    }
}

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
    #[cfg(test)]
    pub(crate) fn write_monotone_points(
        points: &[Point],
        close: bool,
        out: &mut impl fmt::Write,
    ) -> fmt::Result {
        Self::write_points_with(points, close, true, out)
    }

    /// Writes smooth path data directly into a [`PathSink`].
    pub(crate) fn write_points_into(
        points: &[Point],
        close: bool,
        monotone_y: bool,
        sink: &mut impl PathSink,
    ) {
        Self::write_points_pb(points, close, monotone_y, false, sink);
    }

    /// Writes smooth path data starting with a line-to instead of a move-to,
    /// for chaining the return edge of a `SmoothBand`.
    pub(crate) fn write_points_joined_into(
        points: &[Point],
        monotone_y: bool,
        sink: &mut impl PathSink,
    ) {
        Self::write_points_pb(points, false, monotone_y, true, sink);
    }

    /// Collects typed [`PathCmd`] segments for smooth curves.
    pub(crate) fn to_path_cmds(points: &[Point], close: bool, monotone_y: bool) -> Vec<PathCmd> {
        let mut buf = PathCmdBuf::with_capacity(points.len() + 1);
        Self::write_points_into(points, close, monotone_y, &mut buf);
        buf.cmds
    }

    fn write_points_with(
        points: &[Point],
        close: bool,
        monotone_y: bool,
        out: &mut impl fmt::Write,
    ) -> fmt::Result {
        if points.is_empty() {
            return Ok(());
        }
        let mut buf = String::with_capacity(points.len() * 20);
        let mut pb = PathBuilder::new(&mut buf);
        Self::write_points_pb(points, close, monotone_y, false, &mut pb);
        out.write_str(&buf)
    }

    fn write_points_pb(
        points: &[Point],
        close: bool,
        monotone_y: bool,
        join_with_line: bool,
        pb: &mut impl PathSink,
    ) {
        let count = points.len();
        if count == 0 {
            return;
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
            pb.line_to(points[0].x, points[0].y);
        } else {
            pb.move_to(points[0].x, points[0].y);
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
                pb.cubic_to(
                    cp1_value.x,
                    cp1_value.y,
                    cp2_value.x,
                    cp2_value.y,
                    next_point.x,
                    next_point.y,
                );
            } else {
                let p = cp1.unwrap_or(cp2.unwrap_or_default());
                pb.quad_to(p.x, p.y, next_point.x, next_point.y);
            }
            curr_cp = next_cp;
        }
    }
}

impl fmt::Display for SmoothCurve {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        SmoothCurve::write_points(&self.points, self.close, f)
    }
}

/// Computes the Euclidean length of a straight polyline path (closing back to
/// `points[0]` when `close` is true).
pub(crate) fn straight_path_length(points: &[Point], close: bool) -> f32 {
    if points.len() < 2 {
        return 0.0;
    }
    let mut total = 0.0_f64;
    for w in points.windows(2) {
        let dx = f64::from(w[1].x - w[0].x);
        let dy = f64::from(w[1].y - w[0].y);
        total += (dx * dx + dy * dy).sqrt();
    }
    if close && points.len() > 2 {
        let last = points[points.len() - 1];
        let first = points[0];
        let dx = f64::from(first.x - last.x);
        let dy = f64::from(first.y - last.y);
        total += (dx * dx + dy * dy).sqrt();
    }
    total as f32
}

fn cubic_bezier_length(p0: Point, p1: Point, p2: Point, p3: Point) -> f64 {
    const STEPS: usize = 16;
    let mut len = 0.0_f64;
    let mut prev_x = f64::from(p0.x);
    let mut prev_y = f64::from(p0.y);
    for step in 1..=STEPS {
        let t = step as f64 / STEPS as f64;
        let u = 1.0 - t;
        let b0 = u * u * u;
        let b1 = 3.0 * u * u * t;
        let b2 = 3.0 * u * t * t;
        let b3 = t * t * t;
        let x = b0 * f64::from(p0.x)
            + b1 * f64::from(p1.x)
            + b2 * f64::from(p2.x)
            + b3 * f64::from(p3.x);
        let y = b0 * f64::from(p0.y)
            + b1 * f64::from(p1.y)
            + b2 * f64::from(p2.y)
            + b3 * f64::from(p3.y);
        len += ((x - prev_x).powi(2) + (y - prev_y).powi(2)).sqrt();
        prev_x = x;
        prev_y = y;
    }
    len
}

fn quad_bezier_length(p0: Point, p1: Point, p2: Point) -> f64 {
    const STEPS: usize = 16;
    let mut len = 0.0_f64;
    let mut prev_x = f64::from(p0.x);
    let mut prev_y = f64::from(p0.y);
    for step in 1..=STEPS {
        let t = step as f64 / STEPS as f64;
        let u = 1.0 - t;
        let b0 = u * u;
        let b1 = 2.0 * u * t;
        let b2 = t * t;
        let x = b0 * f64::from(p0.x) + b1 * f64::from(p1.x) + b2 * f64::from(p2.x);
        let y = b0 * f64::from(p0.y) + b1 * f64::from(p1.y) + b2 * f64::from(p2.y);
        len += ((x - prev_x).powi(2) + (y - prev_y).powi(2)).sqrt();
        prev_x = x;
        prev_y = y;
    }
    len
}

/// Computes the arc length of a `SmoothCurve` through `points` using the exact
/// same control points emitted by [`SmoothCurve::write_points_into`].
pub(crate) fn smooth_path_length(points: &[Point], close: bool, monotone_y: bool) -> f32 {
    let count = points.len();
    if count < 2 {
        return 0.0;
    }
    let tension = 0.25;
    let clamp_monotone = monotone_y
        && !close
        && count >= 3
        && (points.windows(2).all(|w| w[1].x > w[0].x)
            || points.windows(2).all(|w| w[1].x < w[0].x));

    let first_cp = control_point_at(points, 0, close, tension, clamp_monotone);
    let mut curr_cp = first_cp;
    let mut total = 0.0_f64;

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
        if let (Some(cp1), Some(cp2)) = (curr_cp.right, next_cp.left) {
            total += cubic_bezier_length(points[index], cp1, cp2, *next_point);
        } else {
            let p = curr_cp.right.or(next_cp.left).unwrap_or_default();
            total += quad_bezier_length(points[index], p, *next_point);
        }
        curr_cp = next_cp;
    }
    total as f32
}

#[cfg(test)]
mod tests {
    use super::{
        PathBuilder, QuadraticBezier, SmoothCurve, format_tenths_into, tenths_len, to_tenths,
    };
    use pretty_assertions::assert_eq;
    #[test]
    fn path_builder_tenths_and_separators() {
        let mut buf = [0u8; 24];
        for t in (-1050..=1050).chain([i64::MAX / 16, i64::MIN / 16]) {
            let (s, has_dot) = format_tenths_into(t, &mut buf);
            assert_eq!(s.len(), tenths_len(t), "len mismatch for t={t}: {s:?}");
            assert_eq!(s.contains('.'), has_dot, "dot mismatch for t={t}: {s:?}");
        }
        assert_eq!(0, to_tenths(f32::NAN));
        assert_eq!(0, to_tenths(-0.0));

        let mut d = String::new();
        let mut pb = PathBuilder::new(&mut d);
        pb.move_to(0.0, 0.0);
        pb.line_to(1.5, 0.5);
        pb.line_to(3.0, 1.0);
        pb.line_to(3.0, 1.5);
        assert_eq!("M0 0l1.5.5L3 1v.5", d);

        d.clear();
        let mut pb = PathBuilder::new(&mut d);
        pb.move_to(1.0, -2.0);
        pb.line_to(0.5, 0.5);
        pb.line_to(-0.5, 0.0);
        assert_eq!("M1-2L.5.5-.5 0", d);

        d.clear();
        let mut pb = PathBuilder::new(&mut d);
        pb.line_segment(38.0, 87.0, 550.0, 87.0);
        pb.line_segment(38.0, 133.3, 550.0, 133.3);
        assert_eq!("M38 87h512M38 133.3h512", d);

        d.clear();
        let mut pb = PathBuilder::new(&mut d);
        pb.move_to(10.0, 10.0);
        pb.arc_to(2.0, 2.0, 0.0, 0, 1, 14.0, 10.0);
        pb.close();
        assert_eq!("M10 10a2 2 0 0 1 4 0z", d);
    }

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
            "M10 10c2.5 10 7.2 30.1 10 40 2.2 7.6 8.1 31.9 10 30 3.1-3.1 6.5-37.8 10-50 1.5-5.3 7.5-15 10-20",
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
            "M10 10c-3.8 5.1 7.2 30.1 10 40 2.2 7.6 8.1 31.9 10 30 3.1-3.1 6.5-37.8 10-50 1.5-5.3 12.7-18.2 10-20-4.8-3.2-36.3-4.9-40 0",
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
            "M10 20",
            SmoothCurve {
                points: vec![(10.0, 20.0).into()],
                close: false
            }
            .to_string()
        );
        assert_eq!(
            "M10 20c-10-20-10-20 0 0",
            SmoothCurve {
                points: vec![(10.0, 20.0).into()],
                close: true
            }
            .to_string()
        );
        assert_eq!(
            "M10 20c0 0 20 20 20 20 0 0-20-20-20-20",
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
            // Tokenize numbers after 'M' and 'c' (relative cubic control points).
            let mut nums = Vec::new();
            let bytes = d.as_bytes();
            let mut i = 0;
            while i < bytes.len() {
                let b = bytes[i];
                if b.is_ascii_digit() || b == b'-' || b == b'.' {
                    let start = i;
                    i += 1;
                    while i < bytes.len() && bytes[i].is_ascii_digit() {
                        i += 1;
                    }
                    if i < bytes.len() && bytes[i] == b'.' && bytes[start] != b'.' {
                        i += 1;
                        while i < bytes.len() && bytes[i].is_ascii_digit() {
                            i += 1;
                        }
                    }
                    nums.push(d[start..i].parse::<f32>().unwrap());
                } else {
                    i += 1;
                }
            }
            assert_eq!(nums.len(), 2 + (pts.len() - 1) * 6, "d={d}");
            let (mut cx, mut cy) = (nums[0], nums[1]);
            for (i, chunk) in nums[2..].as_chunks::<6>().0.iter().enumerate() {
                let y_lo = pts[i].y.min(pts[i + 1].y);
                let y_hi = pts[i].y.max(pts[i + 1].y);
                for &dy in &[chunk[1], chunk[3], chunk[5]] {
                    let y = cy + dy;
                    assert!(
                        y >= y_lo - 0.05 && y <= y_hi + 0.05,
                        "segment {i} y={y} overshoots [{y_lo}, {y_hi}] in {d}"
                    );
                }
                cx += chunk[4];
                cy += chunk[5];
                let _ = cx;
            }
        }
    }
}
