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

use super::canvas::ChromeRole;
use super::color::Color;
use super::common::{Fill, SketchConfig, Symbol};
use super::component::{
    Axis, Circle, Component, Grid, LEGEND_TEXT_MARGIN, LEGEND_WIDTH, Legend, Line, Pie, Polygon,
    RawPath, Rect, Ribbon, Sector, Shape, SmoothBand, SmoothLineFill, StraightLineFill, Text,
    step_points,
};
use super::error::Result;
use super::path::{PathBuilder, PathCmd, PathCmdBuf, SmoothCurve};
use super::util::{Point, format_float, write_float};

struct SketchRng(u64);

impl SketchRng {
    fn new(seed: u64, index: usize) -> Self {
        let mixed =
            seed ^ (index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xBF58_476D_1CE4_E5B9;
        let mut rng = Self(mixed);
        rng.next_u64();
        rng
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn next_f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / ((1_u32 << 24) as f32)
    }

    fn signed(&mut self) -> f32 {
        self.next_f32() * 2.0 - 1.0
    }

    fn jitter(&mut self, amp: f32) -> f32 {
        self.signed() * amp
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SketchPaintMode {
    FullHex,
    CompactHex,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SketchStroke {
    pub(crate) color: Option<Color>,
    pub(crate) mode: SketchPaintMode,
    pub(crate) opacity_override: Option<&'static str>,
    pub(crate) width: Option<f32>,
    pub(crate) dash: Option<String>,
    pub(crate) linecap: Option<&'static str>,
    pub(crate) linejoin: Option<&'static str>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SketchPath {
    pub(crate) d: String,
    pub(crate) fill: Option<Option<(Fill, SketchPaintMode, bool)>>,
    pub(crate) stroke: Option<SketchStroke>,
    pub(crate) stroke_width_first: bool,
    pub(crate) fill_rule: Option<&'static str>,
    pub(crate) transform: Option<String>,
    pub(crate) path_length: Option<f32>,
    pub(crate) class: Option<String>,
    pub(crate) style: Option<String>,
    pub(crate) dataset: Vec<(String, String)>,
    pub(crate) title: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SketchGroup {
    pub(crate) fill_none: bool,
    pub(crate) stroke: Option<(Color, SketchPaintMode)>,
    pub(crate) stroke_width: Option<f32>,
    pub(crate) dash: Option<String>,
    pub(crate) linecap: Option<&'static str>,
    pub(crate) linejoin: Option<&'static str>,
    pub(crate) class: Option<String>,
    pub(crate) style: Option<String>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct SketchLowerCtx<'a> {
    pub(crate) cfg: &'a SketchConfig,
    pub(crate) index: usize,
    pub(crate) viewport: (f32, f32),
    pub(crate) chrome_role: Option<ChromeRole>,
    pub(crate) explicit_chrome: bool,
    pub(crate) retain_transparent: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum SketchItem {
    Passthrough(Component),
    Path(SketchPath),
    GroupOpen(SketchGroup),
    GroupClose,
}

fn push_point(out: &mut String, x: f32, y: f32) {
    write_float(out, x);
    out.push(' ');
    write_float(out, y);
}

fn push_cmd_point(out: &mut String, cmd: char, x: f32, y: f32) {
    if !out.is_empty() {
        out.push(' ');
    }
    out.push(cmd);
    out.push(' ');
    push_point(out, x, y);
}

#[derive(Clone, Copy)]
struct SegStyle {
    roughness: f32,
    overshoot: bool,
    emit_move: bool,
}

fn push_sketch_segment(
    out: &mut String,
    from: (f32, f32),
    to: (f32, f32),
    opts: SegStyle,
    rng: &mut SketchRng,
) {
    let (x1, y1) = from;
    let (x2, y2) = to;
    let dx = x2 - x1;
    let dy = y2 - y1;
    let len = dx.hypot(dy);
    if !len.is_finite() {
        return;
    }
    if opts.roughness <= 0.0 || len < 0.5 {
        if opts.emit_move {
            push_cmd_point(out, 'M', x1, y1);
        }
        push_cmd_point(out, 'L', x2, y2);
        return;
    }

    let ux = dx / len;
    let uy = dy / len;
    let nx = -uy;
    let ny = ux;

    let (sx, sy, ex, ey) = if opts.overshoot {
        let ov = (len * 0.025).min(1.8) * opts.roughness;
        let s_ov = ov * (0.35 + 0.65 * rng.next_f32());
        let e_ov = ov * (0.35 + 0.65 * rng.next_f32());
        (
            x1 - ux * s_ov,
            y1 - uy * s_ov,
            x2 + ux * e_ov,
            y2 + uy * e_ov,
        )
    } else {
        (x1, y1, x2, y2)
    };

    let amp = (len * 0.016).clamp(0.25, 2.4).min(len * 0.14) * opts.roughness;
    let mx = (sx + ex) * 0.5 + nx * rng.jitter(amp) + ux * rng.jitter(amp * 0.4);
    let my = (sy + ey) * 0.5 + ny * rng.jitter(amp) + uy * rng.jitter(amp * 0.4);

    let pt = |t: f32, n_j: f32, u_j: f32| -> (f32, f32) {
        (
            sx + (ex - sx) * t + nx * n_j + ux * u_j,
            sy + (ey - sy) * t + ny * n_j + uy * u_j,
        )
    };
    let c1 = pt(0.18, rng.jitter(amp * 0.7), rng.jitter(amp * 0.25));
    let c2 = pt(0.36, rng.jitter(amp * 0.65), rng.jitter(amp * 0.25));
    let c3 = pt(0.64, rng.jitter(amp * 0.65), rng.jitter(amp * 0.25));
    let c4 = pt(0.82, rng.jitter(amp * 0.7), rng.jitter(amp * 0.25));

    if opts.emit_move {
        push_cmd_point(out, 'M', sx, sy);
    }
    if !out.is_empty() {
        out.push(' ');
    }
    out.push_str("C ");
    push_point(out, c1.0, c1.1);
    out.push_str(", ");
    push_point(out, c2.0, c2.1);
    out.push_str(", ");
    push_point(out, mx, my);
    out.push_str(" C ");
    push_point(out, c3.0, c3.1);
    out.push_str(", ");
    push_point(out, c4.0, c4.1);
    out.push_str(", ");
    push_point(out, ex, ey);
}

fn sketch_line_d(
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    roughness: f32,
    double_pass: bool,
    rng: &mut SketchRng,
) -> String {
    let mut d = String::with_capacity(128);
    push_sketch_segment(
        &mut d,
        (x1, y1),
        (x2, y2),
        SegStyle {
            roughness,
            overshoot: true,
            emit_move: true,
        },
        rng,
    );
    if double_pass && roughness > 0.0 && (x2 - x1).hypot(y2 - y1) >= 0.5 {
        push_sketch_segment(
            &mut d,
            (x1, y1),
            (x2, y2),
            SegStyle {
                roughness: roughness * 0.65,
                overshoot: false,
                emit_move: true,
            },
            rng,
        );
    }
    d
}

fn push_polyline_pass(
    out: &mut String,
    points: &[Point],
    close: bool,
    roughness: f32,
    rng: &mut SketchRng,
) {
    if points.len() < 2 {
        return;
    }
    let opts = SegStyle {
        roughness,
        overshoot: false,
        emit_move: false,
    };
    push_cmd_point(out, 'M', points[0].x, points[0].y);
    for pair in points.windows(2) {
        push_sketch_segment(
            out,
            (pair[0].x, pair[0].y),
            (pair[1].x, pair[1].y),
            opts,
            rng,
        );
    }
    if close {
        let last = points[points.len() - 1];
        let first = points[0];
        push_sketch_segment(out, (last.x, last.y), (first.x, first.y), opts, rng);
        out.push_str(" Z");
    }
}

fn sketch_polyline_d(
    points: &[Point],
    close: bool,
    roughness: f32,
    double_pass: bool,
    rng: &mut SketchRng,
) -> String {
    let mut d = String::with_capacity(points.len() * 48);
    push_polyline_pass(&mut d, points, close, roughness, rng);
    if double_pass && roughness > 0.0 {
        push_polyline_pass(&mut d, points, close, roughness * 0.65, rng);
    }
    d
}

fn push_rounded_rect_pass(
    out: &mut String,
    rect: (f32, f32, f32, f32),
    radii: (f32, f32),
    roughness: f32,
    rng: &mut SketchRng,
) {
    let (x, y, w, h) = rect;
    let rx = radii.0.max(0.0).min(w * 0.5);
    let ry = radii.1.max(0.0).min(h * 0.5);
    if rx <= 0.5 && ry <= 0.5 {
        let pts = [
            Point { x, y },
            Point { x: x + w, y },
            Point { x: x + w, y: y + h },
            Point { x, y: y + h },
        ];
        push_polyline_pass(out, &pts, true, roughness, rng);
        return;
    }

    let push_arc = |out: &mut String, ex: f32, ey: f32| {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str("A ");
        push_point(out, rx, ry);
        out.push_str(" 0 0 1 ");
        push_point(out, ex, ey);
    };
    let opts = SegStyle {
        roughness,
        overshoot: false,
        emit_move: false,
    };

    push_cmd_point(out, 'M', x + rx, y);
    push_sketch_segment(out, (x + rx, y), (x + w - rx, y), opts, rng);
    push_arc(out, x + w, y + ry);
    push_sketch_segment(out, (x + w, y + ry), (x + w, y + h - ry), opts, rng);
    push_arc(out, x + w - rx, y + h);
    push_sketch_segment(out, (x + w - rx, y + h), (x + rx, y + h), opts, rng);
    push_arc(out, x, y + h - ry);
    push_sketch_segment(out, (x, y + h - ry), (x, y + ry), opts, rng);
    push_arc(out, x + rx, y);
    out.push_str(" Z");
}

fn sketch_rect_fill_d(
    rect: (f32, f32, f32, f32),
    radii: (f32, f32),
    roughness: f32,
    rng: &mut SketchRng,
) -> String {
    let mut d = String::with_capacity(256);
    push_rounded_rect_pass(&mut d, rect, radii, roughness, rng);
    d
}

fn sketch_rect_stroke_d(
    rect: (f32, f32, f32, f32),
    radii: (f32, f32),
    roughness: f32,
    double_pass: bool,
    rng: &mut SketchRng,
) -> String {
    let (x, y, w, h) = rect;
    let (rx, ry) = radii;
    let mut d = String::with_capacity(512);
    if roughness <= 0.0 || rx > 0.5 || ry > 0.5 {
        push_rounded_rect_pass(&mut d, rect, radii, roughness, rng);
        if double_pass && roughness > 0.0 {
            push_rounded_rect_pass(&mut d, rect, radii, roughness * 0.65, rng);
        }
        return d;
    }

    let sides = [
        ((x, y), (x + w, y)),
        ((x + w, y), (x + w, y + h)),
        ((x + w, y + h), (x, y + h)),
        ((x, y + h), (x, y)),
    ];
    let opts = SegStyle {
        roughness,
        overshoot: true,
        emit_move: true,
    };
    for &(from, to) in &sides {
        push_sketch_segment(&mut d, from, to, opts, rng);
    }
    if double_pass {
        let pts = [
            Point { x, y },
            Point { x: x + w, y },
            Point { x: x + w, y: y + h },
            Point { x, y: y + h },
        ];
        push_polyline_pass(&mut d, &pts, true, roughness * 0.65, rng);
    }
    d
}

fn push_circle_pass(
    out: &mut String,
    cx: f32,
    cy: f32,
    r: f32,
    roughness: f32,
    overlap: bool,
    rng: &mut SketchRng,
) {
    if r <= 0.0 || !r.is_finite() {
        return;
    }
    if roughness <= 0.0 {
        let x_left = cx - r;
        let x_right = cx + r;
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str("M ");
        push_point(out, x_right, cy);
        out.push_str(" A ");
        push_point(out, r, r);
        out.push_str(" 0 1 0 ");
        push_point(out, x_left, cy);
        out.push_str(" A ");
        push_point(out, r, r);
        out.push_str(" 0 1 0 ");
        push_point(out, x_right, cy);
        out.push_str(" Z");
        return;
    }

    const SEGMENTS: usize = 8;
    const KAPPA: f32 = 0.265_216_5; // 4/3 * tan(pi/16)
    let rad_amp = (r * 0.035).clamp(0.2, 2.0).min(r * 0.12) * roughness;
    let total_angle = std::f32::consts::TAU + if overlap { 0.14 } else { 0.0 };
    let angle_offset = rng.next_f32() * std::f32::consts::TAU;
    let seg_angle = total_angle / SEGMENTS as f32;

    let mut radii = Vec::with_capacity(SEGMENTS + 1);
    for _ in 0..=SEGMENTS {
        radii.push(r + rng.jitter(rad_amp));
    }
    if !overlap {
        radii[SEGMENTS] = radii[0];
    }

    let a0 = angle_offset;
    let p0x = cx + radii[0] * a0.cos();
    let p0y = cy + radii[0] * a0.sin();
    push_cmd_point(out, 'M', p0x, p0y);

    for i in 0..SEGMENTS {
        let th1 = angle_offset + i as f32 * seg_angle;
        let th2 = th1 + seg_angle;
        let r1 = radii[i];
        let r2 = radii[i + 1];

        let t1 = r1 * KAPPA * (1.0 + rng.jitter(0.08 * roughness));
        let t2 = r2 * KAPPA * (1.0 + rng.jitter(0.08 * roughness));

        let c1x = cx + r1 * th1.cos() - t1 * th1.sin();
        let c1y = cy + r1 * th1.sin() + t1 * th1.cos();

        let ex = cx + r2 * th2.cos();
        let ey = cy + r2 * th2.sin();
        let c2x = ex + t2 * th2.sin();
        let c2y = ey - t2 * th2.cos();

        out.push_str(" C ");
        push_point(out, c1x, c1y);
        out.push_str(", ");
        push_point(out, c2x, c2y);
        out.push_str(", ");
        push_point(out, ex, ey);
    }
    if !overlap {
        out.push_str(" Z");
    }
}

fn sketch_circle_fill_d(cx: f32, cy: f32, r: f32, roughness: f32, rng: &mut SketchRng) -> String {
    let mut d = String::with_capacity(256);
    push_circle_pass(&mut d, cx, cy, r, roughness, false, rng);
    d
}

fn sketch_circle_stroke_d(
    cx: f32,
    cy: f32,
    r: f32,
    roughness: f32,
    double_pass: bool,
    rng: &mut SketchRng,
) -> String {
    let mut d = String::with_capacity(512);
    push_circle_pass(&mut d, cx, cy, r, roughness, roughness > 0.0, rng);
    if double_pass && roughness > 0.0 {
        push_circle_pass(&mut d, cx, cy, r, roughness * 0.65, true, rng);
    }
    d
}

struct PathScanner<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> PathScanner<'a> {
    fn new(s: &'a str) -> Self {
        Self {
            bytes: s.as_bytes(),
            pos: 0,
        }
    }

    fn skip_sep(&mut self) {
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b.is_ascii_whitespace() || b == b',' {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn next_flag(&mut self) -> Option<bool> {
        self.skip_sep();
        if self.pos < self.bytes.len() && matches!(self.bytes[self.pos], b'0' | b'1') {
            let v = self.bytes[self.pos] == b'1';
            self.pos += 1;
            return Some(v);
        }
        self.read_number().map(|v| v > 0.5)
    }

    fn next_number(&mut self) -> Option<f32> {
        self.skip_sep();
        self.read_number()
    }

    fn read_number(&mut self) -> Option<f32> {
        let start = self.pos;
        if self.pos < self.bytes.len() && matches!(self.bytes[self.pos], b'+' | b'-') {
            self.pos += 1;
        }
        let mut saw_digit = false;
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
            saw_digit = true;
            self.pos += 1;
        }
        if self.pos < self.bytes.len() && self.bytes[self.pos] == b'.' {
            self.pos += 1;
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
                saw_digit = true;
                self.pos += 1;
            }
        }
        if !saw_digit {
            self.pos = start;
            return None;
        }
        if self.pos < self.bytes.len() && matches!(self.bytes[self.pos], b'e' | b'E') {
            let exp_start = self.pos;
            self.pos += 1;
            if self.pos < self.bytes.len() && matches!(self.bytes[self.pos], b'+' | b'-') {
                self.pos += 1;
            }
            let mut exp_digits = false;
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
                exp_digits = true;
                self.pos += 1;
            }
            if !exp_digits {
                self.pos = exp_start;
            }
        }
        std::str::from_utf8(&self.bytes[start..self.pos])
            .ok()
            .and_then(|s| s.parse::<f32>().ok())
    }
}

/// Parses an external SVG `d` attribute into absolute [`PathCmd`] segments
/// once so multi-pass sketch perturbation avoids re-scanning string data.
pub(crate) fn parse_svg_path_cmds(d: &str) -> Vec<PathCmd> {
    let mut cmds = Vec::with_capacity(d.len() / 8 + 4);
    let mut scan = PathScanner::new(d);
    let mut cmd = 'M';
    let (mut cur_x, mut cur_y) = (0.0_f32, 0.0_f32);
    let (mut sub_x, mut sub_y) = (0.0_f32, 0.0_f32);
    let (mut last_c2x, mut last_c2y) = (0.0_f32, 0.0_f32);
    let (mut last_qx, mut last_qy) = (0.0_f32, 0.0_f32);
    let mut prev_cmd = '\0';

    let read_next = |scan: &mut PathScanner<'_>| -> Option<f32> {
        scan.skip_sep();
        if scan.pos >= scan.bytes.len() || scan.bytes[scan.pos].is_ascii_alphabetic() {
            None
        } else {
            scan.read_number()
        }
    };

    loop {
        scan.skip_sep();
        if scan.pos >= scan.bytes.len() {
            break;
        }
        if scan.bytes[scan.pos].is_ascii_alphabetic() {
            cmd = scan.bytes[scan.pos] as char;
            scan.pos += 1;
        } else {
            cmd = match cmd {
                'M' => 'L',
                'm' => 'l',
                other => other,
            };
        }

        let is_rel = cmd.is_ascii_lowercase();
        let abs = cmd.to_ascii_uppercase();
        match abs {
            'Z' => {
                cmds.push(PathCmd::Close);
                cur_x = sub_x;
                cur_y = sub_y;
                prev_cmd = 'Z';
            }
            'M' => {
                let (Some(x), Some(y)) = (read_next(&mut scan), read_next(&mut scan)) else {
                    break;
                };
                let (ax, ay) = if is_rel {
                    (cur_x + x, cur_y + y)
                } else {
                    (x, y)
                };
                cmds.push(PathCmd::MoveTo(ax, ay));
                cur_x = ax;
                cur_y = ay;
                sub_x = ax;
                sub_y = ay;
                prev_cmd = 'M';
            }
            'L' => {
                let (Some(x), Some(y)) = (read_next(&mut scan), read_next(&mut scan)) else {
                    break;
                };
                let (ax, ay) = if is_rel {
                    (cur_x + x, cur_y + y)
                } else {
                    (x, y)
                };
                cmds.push(PathCmd::LineTo(ax, ay));
                cur_x = ax;
                cur_y = ay;
                prev_cmd = 'L';
            }
            'H' => {
                let Some(x) = read_next(&mut scan) else {
                    break;
                };
                let ax = if is_rel { cur_x + x } else { x };
                cmds.push(PathCmd::LineTo(ax, cur_y));
                cur_x = ax;
                prev_cmd = 'H';
            }
            'V' => {
                let Some(y) = read_next(&mut scan) else {
                    break;
                };
                let ay = if is_rel { cur_y + y } else { y };
                cmds.push(PathCmd::LineTo(cur_x, ay));
                cur_y = ay;
                prev_cmd = 'V';
            }
            'C' => {
                let (Some(x1), Some(y1), Some(x2), Some(y2), Some(x), Some(y)) = (
                    read_next(&mut scan),
                    read_next(&mut scan),
                    read_next(&mut scan),
                    read_next(&mut scan),
                    read_next(&mut scan),
                    read_next(&mut scan),
                ) else {
                    break;
                };
                let (ax1, ay1, ax2, ay2, ax, ay) = if is_rel {
                    (
                        cur_x + x1,
                        cur_y + y1,
                        cur_x + x2,
                        cur_y + y2,
                        cur_x + x,
                        cur_y + y,
                    )
                } else {
                    (x1, y1, x2, y2, x, y)
                };
                cmds.push(PathCmd::CubicTo(ax1, ay1, ax2, ay2, ax, ay));
                last_c2x = ax2;
                last_c2y = ay2;
                cur_x = ax;
                cur_y = ay;
                prev_cmd = 'C';
            }
            'S' => {
                let (Some(x2), Some(y2), Some(x), Some(y)) = (
                    read_next(&mut scan),
                    read_next(&mut scan),
                    read_next(&mut scan),
                    read_next(&mut scan),
                ) else {
                    break;
                };
                let (ax1, ay1) = if matches!(prev_cmd, 'C' | 'S') {
                    (2.0 * cur_x - last_c2x, 2.0 * cur_y - last_c2y)
                } else {
                    (cur_x, cur_y)
                };
                let (ax2, ay2, ax, ay) = if is_rel {
                    (cur_x + x2, cur_y + y2, cur_x + x, cur_y + y)
                } else {
                    (x2, y2, x, y)
                };
                cmds.push(PathCmd::CubicTo(ax1, ay1, ax2, ay2, ax, ay));
                last_c2x = ax2;
                last_c2y = ay2;
                cur_x = ax;
                cur_y = ay;
                prev_cmd = 'S';
            }
            'Q' => {
                let (Some(x1), Some(y1), Some(x), Some(y)) = (
                    read_next(&mut scan),
                    read_next(&mut scan),
                    read_next(&mut scan),
                    read_next(&mut scan),
                ) else {
                    break;
                };
                let (ax1, ay1, ax, ay) = if is_rel {
                    (cur_x + x1, cur_y + y1, cur_x + x, cur_y + y)
                } else {
                    (x1, y1, x, y)
                };
                cmds.push(PathCmd::QuadTo(ax1, ay1, ax, ay));
                last_qx = ax1;
                last_qy = ay1;
                cur_x = ax;
                cur_y = ay;
                prev_cmd = 'Q';
            }
            'T' => {
                let (Some(x), Some(y)) = (read_next(&mut scan), read_next(&mut scan)) else {
                    break;
                };
                let (ax1, ay1) = if matches!(prev_cmd, 'Q' | 'T') {
                    (2.0 * cur_x - last_qx, 2.0 * cur_y - last_qy)
                } else {
                    (cur_x, cur_y)
                };
                let (ax, ay) = if is_rel {
                    (cur_x + x, cur_y + y)
                } else {
                    (x, y)
                };
                cmds.push(PathCmd::QuadTo(ax1, ay1, ax, ay));
                last_qx = ax1;
                last_qy = ay1;
                cur_x = ax;
                cur_y = ay;
                prev_cmd = 'T';
            }
            'A' => {
                let (Some(rx), Some(ry), Some(rot), Some(large_arc), Some(sweep), Some(x), Some(y)) = (
                    read_next(&mut scan),
                    read_next(&mut scan),
                    read_next(&mut scan),
                    scan.next_flag(),
                    scan.next_flag(),
                    scan.next_number(),
                    scan.next_number(),
                ) else {
                    break;
                };
                let (ax, ay) = if is_rel {
                    (cur_x + x, cur_y + y)
                } else {
                    (x, y)
                };
                cmds.push(PathCmd::ArcTo {
                    rx,
                    ry,
                    rot,
                    large_arc,
                    sweep,
                    x: ax,
                    y: ay,
                });
                cur_x = ax;
                cur_y = ay;
                prev_cmd = 'A';
            }
            _ => break,
        }
    }
    cmds
}

fn perturb_path_cmds_pass(out: &mut String, cmds: &[PathCmd], roughness: f32, rng: &mut SketchRng) {
    let (mut cur_x, mut cur_y) = (0.0_f32, 0.0_f32);
    let (mut sub_x, mut sub_y) = (0.0_f32, 0.0_f32);

    for &cmd in cmds {
        match cmd {
            PathCmd::Close => {
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push('Z');
                cur_x = sub_x;
                cur_y = sub_y;
            }
            PathCmd::MoveTo(ax, ay) => {
                let jx = rng.jitter(0.35 * roughness);
                let jy = rng.jitter(0.35 * roughness);
                push_cmd_point(out, 'M', ax + jx, ay + jy);
                cur_x = ax;
                cur_y = ay;
                sub_x = ax;
                sub_y = ay;
            }
            PathCmd::LineTo(ax, ay) => {
                let opts = SegStyle {
                    roughness,
                    overshoot: false,
                    emit_move: false,
                };
                push_sketch_segment(out, (cur_x, cur_y), (ax, ay), opts, rng);
                cur_x = ax;
                cur_y = ay;
            }
            PathCmd::CubicTo(ax1, ay1, ax2, ay2, ax, ay) => {
                let span = (ax - cur_x).hypot(ay - cur_y);
                let amp = (span * 0.022).clamp(0.18, 1.8).min(span * 0.14) * roughness;
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push_str("C ");
                push_point(out, ax1 + rng.jitter(amp), ay1 + rng.jitter(amp));
                out.push_str(", ");
                push_point(out, ax2 + rng.jitter(amp), ay2 + rng.jitter(amp));
                out.push_str(", ");
                push_point(
                    out,
                    ax + rng.jitter(amp * 0.45),
                    ay + rng.jitter(amp * 0.45),
                );
                cur_x = ax;
                cur_y = ay;
            }
            PathCmd::QuadTo(ax1, ay1, ax, ay) => {
                let span = (ax - cur_x).hypot(ay - cur_y);
                let amp = (span * 0.022).clamp(0.18, 1.8).min(span * 0.14) * roughness;
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push_str("Q ");
                push_point(out, ax1 + rng.jitter(amp), ay1 + rng.jitter(amp));
                out.push_str(", ");
                push_point(
                    out,
                    ax + rng.jitter(amp * 0.45),
                    ay + rng.jitter(amp * 0.45),
                );
                cur_x = ax;
                cur_y = ay;
            }
            PathCmd::ArcTo {
                rx,
                ry,
                rot,
                large_arc,
                sweep,
                x: ax,
                y: ay,
            } => {
                let span = (ax - cur_x).hypot(ay - cur_y);
                let amp = (span * 0.015).clamp(0.1, 0.75).min(span * 0.1) * roughness;
                let s_rx = if rx > 0.0 { rx * 1.015 } else { rx };
                let s_ry = if ry > 0.0 { ry * 1.015 } else { ry };
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push_str("A ");
                push_point(out, s_rx, s_ry);
                out.push(' ');
                write_float(out, rot);
                out.push(' ');
                out.push(if large_arc { '1' } else { '0' });
                out.push(' ');
                out.push(if sweep { '1' } else { '0' });
                out.push(' ');
                push_point(out, ax + rng.jitter(amp), ay + rng.jitter(amp));
                cur_x = ax;
                cur_y = ay;
            }
        }
    }
}

fn format_clean_path_cmds(cmds: &[PathCmd]) -> String {
    let mut out = String::with_capacity(cmds.len() * 14);
    let mut pb = PathBuilder::new(&mut out);
    for &cmd in cmds {
        match cmd {
            PathCmd::MoveTo(x, y) => pb.move_to(x, y),
            PathCmd::LineTo(x, y) => pb.line_to(x, y),
            PathCmd::CubicTo(x1, y1, x2, y2, x, y) => pb.cubic_to(x1, y1, x2, y2, x, y),
            PathCmd::QuadTo(x1, y1, x, y) => pb.quad_to(x1, y1, x, y),
            PathCmd::ArcTo {
                rx,
                ry,
                rot,
                large_arc,
                sweep,
                x,
                y,
            } => pb.arc_to(rx, ry, rot, u8::from(large_arc), u8::from(sweep), x, y),
            PathCmd::Close => pb.close(),
        }
    }
    out
}

fn sketch_path_cmds_d(
    cmds: &[PathCmd],
    roughness: f32,
    double_pass: bool,
    rng: &mut SketchRng,
) -> String {
    if cmds.is_empty() {
        return String::new();
    }
    if roughness <= 0.0 {
        return format_clean_path_cmds(cmds);
    }
    let mut out = String::with_capacity(cmds.len() * 32 + 32);
    perturb_path_cmds_pass(&mut out, cmds, roughness, rng);
    if double_pass {
        perturb_path_cmds_pass(&mut out, cmds, roughness * 0.65, rng);
    }
    out
}

#[cfg(test)]
fn sketch_svg_path_d(d: &str, roughness: f32, double_pass: bool, rng: &mut SketchRng) -> String {
    if roughness <= 0.0 || d.is_empty() {
        return d.to_string();
    }
    let cmds = parse_svg_path_cmds(d);
    let mut out = String::with_capacity(d.len() * 2 + 32);
    perturb_path_cmds_pass(&mut out, &cmds, roughness, rng);
    if double_pass {
        perturb_path_cmds_pass(&mut out, &cmds, roughness * 0.65, rng);
    }
    out
}

fn darken_color(c: Color, factor: f32) -> Color {
    let f = (1.0 - factor).clamp(0.0, 1.0);
    Color::from((
        (c.r as f32 * f).round() as u8,
        (c.g as f32 * f).round() as u8,
        (c.b as f32 * f).round() as u8,
        255,
    ))
}

fn fill_effective_opacity(fill: &Fill) -> f32 {
    match fill {
        Fill::Solid(c) => {
            if c.is_transparent() {
                0.0
            } else {
                c.opacity()
            }
        }
        Fill::LinearGradient {
            start_color,
            end_color,
            ..
        } => start_color.opacity().max(end_color.opacity()),
    }
}

fn sketch_outline_color(fill: &Fill) -> Color {
    match fill {
        Fill::Solid(c) => darken_color(*c, 0.32),
        Fill::LinearGradient { start_color, .. } => darken_color(*start_color, 0.35),
    }
}

pub(crate) fn text_with_sketch_font(t: &Text, cfg: &SketchConfig) -> Text {
    match cfg
        .font_family
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(ff) => {
            let mut cloned = t.clone();
            cloned.font_family = Some(ff.to_string());
            cloned
        }
        None => t.clone(),
    }
}

fn has_trigger_class(class: Option<&String>) -> bool {
    class.is_some_and(|c| c.split_whitespace().any(|t| t == "ct-trigger"))
}

fn is_legacy_canvas_bg(r: &Rect, viewport: (f32, f32)) -> bool {
    r.color.is_none()
        && r.left <= 0.5
        && r.top <= 0.5
        && r.width >= viewport.0 - 1.0
        && r.height >= viewport.1 - 1.0
        && r.rx.is_none()
        && r.ry.is_none()
}

fn is_legacy_table_band(r: &Rect, viewport: (f32, f32)) -> bool {
    r.color.is_none()
        && r.left <= 0.5
        && r.width >= viewport.0 - 1.0
        && r.height <= 45.0
        && r.rx.is_none()
        && r.ry.is_none()
        && !has_trigger_class(r.class.as_ref())
        && r.title.is_none()
        && r.dataset.is_empty()
}

#[derive(Default)]
struct StrokeStyle<'a> {
    color: Option<Color>,
    width: f32,
    opacity: Option<&'static str>,
    dash: Option<&'a String>,
    class: Option<&'a String>,
    style: Option<&'a String>,
    title: Option<&'a String>,
    dataset: Option<&'a [(String, String)]>,
    path_length: Option<f32>,
}

fn push_stroke_path(out: &mut Vec<SketchItem>, d: String, opts: &StrokeStyle<'_>) {
    if d.is_empty() || opts.width <= 0.0 {
        return;
    }
    out.push(SketchItem::Path(SketchPath {
        d,
        fill: Some(None),
        stroke: Some(SketchStroke {
            color: opts.color,
            mode: SketchPaintMode::FullHex,
            opacity_override: opts.opacity,
            width: Some(opts.width),
            dash: opts.dash.filter(|s| !s.is_empty()).cloned(),
            linecap: Some("round"),
            linejoin: Some("round"),
        }),
        stroke_width_first: false,
        fill_rule: None,
        transform: None,
        path_length: opts.path_length,
        class: opts.class.cloned(),
        style: opts.style.cloned(),
        dataset: opts
            .dataset
            .map(<[(String, String)]>::to_vec)
            .unwrap_or_default(),
        title: opts.title.cloned(),
    }));
}

fn auto_outline_paint(
    opaque: bool,
    outline: impl FnOnce() -> Color,
    retain_transparent: bool,
) -> Option<(Color, &'static str)> {
    if opaque {
        Some((outline(), "0.55"))
    } else if retain_transparent {
        Some((Color::transparent(), "0"))
    } else {
        None
    }
}

fn lower_sketch_line(
    out: &mut Vec<SketchItem>,
    l: &Line,
    roughness: f32,
    retain_transparent: bool,
    rng: &mut SketchRng,
) {
    if l.stroke_width <= 0.0 || (!retain_transparent && l.color.is_some_and(|c| c.is_transparent()))
    {
        return;
    }
    if has_trigger_class(l.class.as_ref()) {
        out.push(SketchItem::Passthrough(Component::Line(l.clone())));
        return;
    }
    let dashed = l.stroke_dash_array.as_ref().is_some_and(|d| !d.is_empty());
    let d = sketch_line_d(l.left, l.top, l.right, l.bottom, roughness, !dashed, rng);
    push_stroke_path(
        out,
        d,
        &StrokeStyle {
            color: l.color,
            width: l.stroke_width,
            dash: l.stroke_dash_array.as_ref(),
            class: l.class.as_ref(),
            style: l.style.as_ref(),
            title: l.title.as_ref(),
            dataset: (!l.dataset.is_empty()).then_some(l.dataset.as_slice()),
            ..Default::default()
        },
    );
}

#[derive(Clone, Copy)]
struct RectLowerOpts {
    viewport: (f32, f32),
    chrome_role: Option<ChromeRole>,
    explicit_chrome: bool,
    retain_transparent: bool,
}

fn lower_sketch_rect(
    out: &mut Vec<SketchItem>,
    r: &Rect,
    roughness: f32,
    opts: RectLowerOpts,
    rng: &mut SketchRng,
) {
    let retain_transparent = opts.retain_transparent;
    let has_fill = r
        .fill
        .as_ref()
        .is_some_and(|f| retain_transparent || !f.is_transparent());
    let has_stroke = r
        .color
        .is_some_and(|c| retain_transparent || !c.is_transparent());
    let is_trigger = has_trigger_class(r.class.as_ref()) || (!has_fill && !has_stroke);
    let is_chrome = if opts.explicit_chrome {
        matches!(
            opts.chrome_role,
            Some(ChromeRole::CanvasBackground | ChromeRole::TableRowBand)
        )
    } else {
        is_legacy_canvas_bg(r, opts.viewport) || is_legacy_table_band(r, opts.viewport)
    };

    if is_trigger || is_chrome || r.width <= 0.0 || r.height <= 0.0 {
        out.push(SketchItem::Passthrough(Component::Rect(r.clone())));
        return;
    }

    let rect = (r.left, r.top, r.width, r.height);
    let rx = r.rx.unwrap_or(0.0);
    let ry = r.ry.unwrap_or(rx);
    let radii = (rx, ry);

    if has_fill && let Some(ref fill) = r.fill {
        let fill_d = sketch_rect_fill_d(rect, radii, roughness, rng);
        out.push(SketchItem::Path(SketchPath {
            d: fill_d,
            fill: Some(Some((*fill, SketchPaintMode::FullHex, true))),
            stroke: None,
            stroke_width_first: false,
            fill_rule: None,
            transform: None,
            path_length: None,
            class: r.class.clone(),
            style: r.style.clone(),
            dataset: r.dataset.clone(),
            title: r.title.clone(),
        }));
    }

    if has_stroke {
        let dashed = r.stroke_dash_array.as_ref().is_some_and(|d| !d.is_empty());
        let stroke_d = sketch_rect_stroke_d(rect, radii, roughness, !dashed, rng);
        let sw = r.stroke_width.unwrap_or(1.0);
        if !has_fill {
            out.push(SketchItem::Path(SketchPath {
                d: stroke_d,
                fill: Some(None),
                stroke: Some(SketchStroke {
                    color: r.color,
                    mode: SketchPaintMode::CompactHex,
                    opacity_override: None,
                    width: Some(sw),
                    dash: r
                        .stroke_dash_array
                        .as_ref()
                        .filter(|d| !d.is_empty())
                        .cloned(),
                    linecap: Some("round"),
                    linejoin: Some("round"),
                }),
                stroke_width_first: false,
                fill_rule: None,
                transform: None,
                path_length: None,
                class: r.class.clone(),
                style: r.style.clone(),
                dataset: r.dataset.clone(),
                title: r.title.clone(),
            }));
        } else {
            push_stroke_path(
                out,
                stroke_d,
                &StrokeStyle {
                    color: r.color,
                    width: sw,
                    dash: r.stroke_dash_array.as_ref(),
                    class: r.class.as_ref(),
                    style: r.style.as_ref(),
                    ..Default::default()
                },
            );
        }
    } else if roughness > 0.0
        && let Some(ref fill) = r.fill
        && r.width >= 3.0
        && r.height >= 3.0
        && let Some((outline, opacity)) = auto_outline_paint(
            fill_effective_opacity(fill) >= 0.5,
            || sketch_outline_color(fill),
            retain_transparent,
        )
    {
        let stroke_d = sketch_rect_stroke_d(rect, radii, roughness, false, rng);
        push_stroke_path(
            out,
            stroke_d,
            &StrokeStyle {
                color: Some(outline),
                width: 1.1,
                opacity: Some(opacity),
                class: r.class.as_ref(),
                style: r.style.as_ref(),
                ..Default::default()
            },
        );
    }
}

fn lower_sketch_circle(
    out: &mut Vec<SketchItem>,
    c: &Circle,
    roughness: f32,
    retain_transparent: bool,
    rng: &mut SketchRng,
) {
    let has_fill = c
        .fill
        .is_some_and(|col| retain_transparent || !col.is_transparent());
    let has_stroke = c.stroke_width > 0.0
        && c.stroke_color
            .is_some_and(|col| retain_transparent || !col.is_transparent());
    if has_trigger_class(c.class.as_ref()) || (!has_fill && !has_stroke) || c.r <= 0.0 {
        out.push(SketchItem::Passthrough(Component::Circle(c.clone())));
        return;
    }

    if has_fill && let Some(fill) = c.fill {
        let d = sketch_circle_fill_d(c.cx, c.cy, c.r, roughness, rng);
        out.push(SketchItem::Path(SketchPath {
            d,
            fill: Some(Some((Fill::Solid(fill), SketchPaintMode::FullHex, false))),
            stroke: None,
            stroke_width_first: false,
            fill_rule: None,
            transform: None,
            path_length: None,
            class: c.class.clone(),
            style: c.style.clone(),
            dataset: c.dataset.clone(),
            title: c.title.clone(),
        }));
    }

    if has_stroke {
        let dashed = c.stroke_dash_array.as_ref().is_some_and(|d| !d.is_empty());
        let d = sketch_circle_stroke_d(c.cx, c.cy, c.r, roughness, !dashed, rng);
        if !has_fill {
            out.push(SketchItem::Path(SketchPath {
                d,
                fill: Some(None),
                stroke: Some(SketchStroke {
                    color: c.stroke_color,
                    mode: SketchPaintMode::CompactHex,
                    opacity_override: None,
                    width: Some(c.stroke_width),
                    dash: c
                        .stroke_dash_array
                        .as_ref()
                        .filter(|s| !s.is_empty())
                        .cloned(),
                    linecap: Some("round"),
                    linejoin: Some("round"),
                }),
                stroke_width_first: false,
                fill_rule: None,
                transform: None,
                path_length: None,
                class: c.class.clone(),
                style: c.style.clone(),
                dataset: c.dataset.clone(),
                title: c.title.clone(),
            }));
        } else {
            push_stroke_path(
                out,
                d,
                &StrokeStyle {
                    color: c.stroke_color,
                    width: c.stroke_width,
                    dash: c.stroke_dash_array.as_ref(),
                    class: c.class.as_ref(),
                    style: c.style.as_ref(),
                    ..Default::default()
                },
            );
        }
    } else if roughness > 0.0
        && let Some(fill) = c.fill
        && c.r >= 3.0
        && let Some((outline, opacity)) = auto_outline_paint(
            !fill.is_transparent() && fill.opacity() >= 0.5,
            || darken_color(fill, 0.32),
            retain_transparent,
        )
    {
        let d = sketch_circle_stroke_d(c.cx, c.cy, c.r, roughness, false, rng);
        push_stroke_path(
            out,
            d,
            &StrokeStyle {
                color: Some(outline),
                width: 1.0,
                opacity: Some(opacity),
                class: c.class.as_ref(),
                style: c.style.as_ref(),
                ..Default::default()
            },
        );
    }
}

fn lower_sketch_polygon(
    out: &mut Vec<SketchItem>,
    p: &Polygon,
    roughness: f32,
    retain_transparent: bool,
    rng: &mut SketchRng,
) {
    if p.points.is_empty() {
        return;
    }
    if p.points.len() < 2 || has_trigger_class(p.class.as_ref()) {
        out.push(SketchItem::Passthrough(Component::Polygon(p.clone())));
        return;
    }
    let has_grad = p.gradient.is_some();
    let has_fill = has_grad
        || p.fill
            .is_some_and(|c| retain_transparent || !c.is_transparent());
    let has_stroke = p
        .color
        .is_some_and(|c| retain_transparent || !c.is_transparent());
    if !has_fill && !has_stroke {
        out.push(SketchItem::Passthrough(Component::Polygon(p.clone())));
        return;
    }

    let fill_d = sketch_polyline_d(&p.points, true, roughness, false, rng);
    if has_fill {
        let fill_spec = if let Some(ref fill) = p.gradient {
            Some((*fill, SketchPaintMode::FullHex, true))
        } else {
            p.fill
                .map(|c| (Fill::Solid(c), SketchPaintMode::CompactHex, false))
        };
        if fill_spec.is_some() {
            out.push(SketchItem::Path(SketchPath {
                d: fill_d,
                fill: Some(fill_spec),
                stroke: None,
                stroke_width_first: false,
                fill_rule: None,
                transform: None,
                path_length: None,
                class: p.class.clone(),
                style: p.style.clone(),
                dataset: p.dataset.clone(),
                title: p.title.clone(),
            }));
        }
    }

    if has_stroke {
        let stroke_d = sketch_polyline_d(&p.points, true, roughness, true, rng);
        if !has_fill {
            out.push(SketchItem::Path(SketchPath {
                d: stroke_d,
                fill: Some(None),
                stroke: Some(SketchStroke {
                    color: p.color,
                    mode: SketchPaintMode::CompactHex,
                    opacity_override: None,
                    width: Some(1.0),
                    dash: None,
                    linecap: Some("round"),
                    linejoin: Some("round"),
                }),
                stroke_width_first: false,
                fill_rule: None,
                transform: None,
                path_length: None,
                class: p.class.clone(),
                style: p.style.clone(),
                dataset: p.dataset.clone(),
                title: p.title.clone(),
            }));
        } else {
            push_stroke_path(
                out,
                stroke_d,
                &StrokeStyle {
                    color: p.color,
                    width: 1.0,
                    class: p.class.as_ref(),
                    style: p.style.as_ref(),
                    ..Default::default()
                },
            );
        }
    } else if roughness > 0.0 {
        let outline_info = if let Some(ref fill) = p.gradient {
            auto_outline_paint(
                fill_effective_opacity(fill) >= 0.5,
                || sketch_outline_color(fill),
                retain_transparent,
            )
        } else if let Some(c) = p.fill {
            auto_outline_paint(
                !c.is_transparent() && c.opacity() >= 0.5,
                || darken_color(c, 0.32),
                retain_transparent,
            )
        } else {
            None
        };
        if let Some((outline, opacity)) = outline_info {
            let stroke_d = sketch_polyline_d(&p.points, true, roughness, false, rng);
            push_stroke_path(
                out,
                stroke_d,
                &StrokeStyle {
                    color: Some(outline),
                    width: 1.1,
                    opacity: Some(opacity),
                    class: p.class.as_ref(),
                    style: p.style.as_ref(),
                    ..Default::default()
                },
            );
        }
    }
}

fn push_symbol_path(
    out: &mut Vec<SketchItem>,
    d: String,
    fill: Option<Color>,
    stroke_color: Option<Color>,
) {
    out.push(SketchItem::Path(SketchPath {
        d,
        fill: Some(fill.map(|c| (Fill::Solid(c), SketchPaintMode::FullHex, false))),
        stroke: Some(SketchStroke {
            color: stroke_color,
            mode: SketchPaintMode::CompactHex,
            opacity_override: None,
            width: Some(1.0),
            dash: None,
            linecap: Some("round"),
            linejoin: Some("round"),
        }),
        stroke_width_first: true,
        fill_rule: None,
        transform: None,
        path_length: None,
        class: None,
        style: None,
        dataset: Vec::new(),
        title: None,
    }));
}

fn lower_sketch_symbol(
    out: &mut Vec<SketchItem>,
    symbol: &Symbol,
    line: &BaseSketchLine<'_>,
    roughness: f32,
    retain_transparent: bool,
    rng: &mut SketchRng,
) {
    for p in line.points {
        match *symbol {
            Symbol::Circle(r, fill) => {
                let c = Circle {
                    stroke_color: line.color,
                    fill,
                    stroke_width: line.stroke_width,
                    cx: p.x,
                    cy: p.y,
                    r,
                    ..Default::default()
                };
                lower_sketch_circle(out, &c, roughness, retain_transparent, rng);
            }
            Symbol::Rect(r, fill) => {
                let d = sketch_rect_stroke_d(
                    (p.x - r, p.y - r, r * 2.0, r * 2.0),
                    (0.0, 0.0),
                    roughness,
                    false,
                    rng,
                );
                push_symbol_path(out, d, fill, line.color);
            }
            Symbol::Triangle(r, fill) => {
                let pts = [
                    Point { x: p.x, y: p.y - r },
                    Point {
                        x: p.x + r * 0.866,
                        y: p.y + r * 0.5,
                    },
                    Point {
                        x: p.x - r * 0.866,
                        y: p.y + r * 0.5,
                    },
                ];
                let d = sketch_polyline_d(&pts, true, roughness, false, rng);
                push_symbol_path(out, d, fill, line.color);
            }
            Symbol::Diamond(r, fill) => {
                let pts = [
                    Point { x: p.x, y: p.y - r },
                    Point { x: p.x + r, y: p.y },
                    Point { x: p.x, y: p.y + r },
                    Point { x: p.x - r, y: p.y },
                ];
                let d = sketch_polyline_d(&pts, true, roughness, false, rng);
                push_symbol_path(out, d, fill, line.color);
            }
            Symbol::None => {}
        }
    }
}

#[derive(Default)]
struct BaseSketchLine<'a> {
    points: &'a [Point],
    color: Option<Color>,
    fill: Option<Color>,
    stroke_width: f32,
    symbol: Option<&'a Symbol>,
    is_smooth: bool,
    monotone_y: bool,
    step: Option<super::common::LineStep>,
    close: bool,
    stroke_dash_array: Option<&'a String>,
    class: Option<&'a String>,
    style: Option<&'a String>,
    path_length: Option<f32>,
}

fn lower_sketch_base_line(
    out: &mut Vec<SketchItem>,
    line: &BaseSketchLine<'_>,
    roughness: f32,
    retain_transparent: bool,
    rng: &mut SketchRng,
) {
    if line.points.is_empty() || line.stroke_width <= 0.0 {
        return;
    }
    let has_symbol = matches!(
        line.symbol,
        Some(
            Symbol::Circle(_, _)
                | Symbol::Rect(_, _)
                | Symbol::Triangle(_, _)
                | Symbol::Diamond(_, _)
        )
    );
    let is_line_draw = line.class.is_some_and(|c| c.starts_with("line-anim"));
    let class_on_group = has_symbol && !is_line_draw;
    if has_symbol {
        out.push(SketchItem::GroupOpen(SketchGroup {
            class: class_on_group.then_some(line.class).flatten().cloned(),
            style: class_on_group.then_some(line.style).flatten().cloned(),
            ..Default::default()
        }));
    }

    let dashed = line.stroke_dash_array.is_some_and(|d| !d.is_empty());
    let has_fill = line
        .fill
        .is_some_and(|c| retain_transparent || !c.is_transparent());
    let double_pass = !has_fill && !dashed && line.path_length.is_none();

    let raw_smooth_cmds = line
        .is_smooth
        .then(|| SmoothCurve::to_path_cmds(line.points, false, line.monotone_y));

    let build_d = |double: bool, rng: &mut SketchRng| -> String {
        if let Some(ref cmds) = raw_smooth_cmds {
            sketch_path_cmds_d(cmds, roughness * 0.8, double, rng)
        } else if let Some(step) = line.step {
            let stepped = step_points(line.points, step);
            sketch_polyline_d(&stepped, line.close, roughness * 0.9, double, rng)
        } else {
            sketch_polyline_d(line.points, line.close, roughness * 0.9, double, rng)
        }
    };

    let d = build_d(double_pass, rng);
    let path_class = (!class_on_group).then_some(line.class).flatten();
    let path_style = (!class_on_group).then_some(line.style).flatten();

    if has_fill && let Some(fc) = line.fill {
        out.push(SketchItem::Path(SketchPath {
            d,
            fill: Some(Some((Fill::Solid(fc), SketchPaintMode::FullHex, false))),
            stroke: None,
            stroke_width_first: false,
            fill_rule: None,
            transform: None,
            path_length: None,
            class: path_class.cloned(),
            style: path_style.cloned(),
            dataset: Vec::new(),
            title: None,
        }));
        if let Some(sc) = line.color
            && (retain_transparent || !sc.is_transparent())
        {
            let stroke_d = build_d(!dashed && line.path_length.is_none(), rng);
            push_stroke_path(
                out,
                stroke_d,
                &StrokeStyle {
                    color: Some(sc),
                    width: line.stroke_width,
                    dash: line.stroke_dash_array,
                    class: path_class,
                    style: path_style,
                    path_length: line.path_length,
                    ..Default::default()
                },
            );
        }
    } else {
        push_stroke_path(
            out,
            d,
            &StrokeStyle {
                color: line.color,
                width: line.stroke_width,
                dash: line.stroke_dash_array,
                class: path_class,
                style: path_style,
                path_length: line.path_length,
                ..Default::default()
            },
        );
    }

    if has_symbol && let Some(sym) = line.symbol {
        lower_sketch_symbol(out, sym, line, roughness, retain_transparent, rng);
        out.push(SketchItem::GroupClose);
    }
}

fn lower_sketch_grid(out: &mut Vec<SketchItem>, g: &Grid, roughness: f32, rng: &mut SketchRng) {
    let segs = g.segments();
    if segs.is_empty() {
        return;
    }
    out.push(SketchItem::GroupOpen(SketchGroup {
        fill_none: true,
        stroke: g.color.map(|c| (c, SketchPaintMode::CompactHex)),
        stroke_width: Some(g.stroke_width),
        dash: g
            .stroke_dash_array
            .as_ref()
            .filter(|d| !d.is_empty())
            .cloned(),
        linecap: Some("round"),
        ..Default::default()
    }));
    for &(x1, y1, x2, y2) in &segs {
        let d = sketch_line_d(x1, y1, x2, y2, roughness * 0.75, false, rng);
        out.push(SketchItem::Path(SketchPath {
            d,
            fill: None,
            stroke: None,
            stroke_width_first: false,
            fill_rule: None,
            transform: None,
            path_length: None,
            class: None,
            style: None,
            dataset: Vec::new(),
            title: None,
        }));
    }
    out.push(SketchItem::GroupClose);
}

fn lower_sketch_axis(
    out: &mut Vec<SketchItem>,
    a: &Axis,
    cfg: &SketchConfig,
    rng: &mut SketchRng,
    retain_transparent: bool,
) -> Result<()> {
    let roughness = if cfg.roughness.is_finite() {
        cfg.roughness.max(0.0)
    } else {
        1.0
    };
    let super::component::AxisParts {
        is_transparent,
        segments: segs,
        texts,
    } = a.build_parts_with(retain_transparent)?;

    out.push(SketchItem::GroupOpen(SketchGroup::default()));
    out.push(SketchItem::GroupOpen(SketchGroup {
        fill_none: true,
        stroke: a.stroke_color.map(|c| (c, SketchPaintMode::FullHex)),
        stroke_width: Some(a.stroke_width),
        dash: None,
        linecap: Some("round"),
        linejoin: Some("round"),
        class: None,
        style: None,
    }));
    if !is_transparent && a.stroke_width > 0.0 {
        for (i, &(x1, y1, x2, y2)) in segs.iter().enumerate() {
            let d = sketch_line_d(x1, y1, x2, y2, roughness * 0.85, i == 0, rng);
            out.push(SketchItem::Path(SketchPath {
                d,
                fill: None,
                stroke: None,
                stroke_width_first: false,
                fill_rule: None,
                transform: None,
                path_length: None,
                class: None,
                style: None,
                dataset: Vec::new(),
                title: None,
            }));
        }
    }
    out.push(SketchItem::GroupClose);

    for t in &texts {
        out.push(SketchItem::Passthrough(Component::Text(
            text_with_sketch_font(t, cfg),
        )));
    }
    out.push(SketchItem::GroupClose);
    Ok(())
}

fn lower_sketch_legend(
    out: &mut Vec<SketchItem>,
    l: &Legend,
    cfg: &SketchConfig,
    viewport: (f32, f32),
    retain_transparent: bool,
    rng: &mut SketchRng,
) {
    let roughness = if cfg.roughness.is_finite() {
        cfg.roughness.max(0.0)
    } else {
        1.0
    };
    out.push(SketchItem::GroupOpen(SketchGroup::default()));
    for shape in l.marker() {
        match shape {
            Component::Rect(r) => lower_sketch_rect(
                out,
                &r,
                roughness,
                RectLowerOpts {
                    viewport,
                    chrome_role: None,
                    explicit_chrome: false,
                    retain_transparent,
                },
                rng,
            ),
            Component::Circle(c) => {
                lower_sketch_circle(out, &c, roughness, retain_transparent, rng)
            }
            Component::Line(line) => {
                lower_sketch_line(out, &line, roughness, retain_transparent, rng)
            }
            _ => {}
        }
    }
    let label = Text {
        text: l.text.clone(),
        font_family: Some(l.font_family.clone()),
        font_color: l.font_color,
        font_size: Some(l.font_size),
        font_weight: l.font_weight.clone(),
        x: Some(l.left + LEGEND_WIDTH + LEGEND_TEXT_MARGIN),
        y: Some(l.top + l.font_size),
        ..Default::default()
    };
    out.push(SketchItem::Passthrough(Component::Text(
        text_with_sketch_font(&label, cfg),
    )));
    out.push(SketchItem::GroupClose);
}

struct FilledCmdPath<'a> {
    cmds: &'a [PathCmd],
    fill: &'a Fill,
    stroke_color: Option<Color>,
    auto_outline: bool,
    class: Option<&'a String>,
    style: Option<&'a String>,
    dataset: &'a [(String, String)],
    title: &'a Option<String>,
}

fn lower_sketch_filled_cmds(
    out: &mut Vec<SketchItem>,
    shape: &FilledCmdPath<'_>,
    roughness: f32,
    retain_transparent: bool,
    rng: &mut SketchRng,
) {
    let d = sketch_path_cmds_d(shape.cmds, roughness * 0.85, false, rng);
    out.push(SketchItem::Path(SketchPath {
        d,
        fill: Some(Some((*shape.fill, SketchPaintMode::FullHex, true))),
        stroke: None,
        stroke_width_first: false,
        fill_rule: None,
        transform: None,
        path_length: None,
        class: shape.class.cloned(),
        style: shape.style.cloned(),
        dataset: shape.dataset.to_vec(),
        title: shape.title.clone(),
    }));

    if let Some(sc) = shape.stroke_color {
        let sd = sketch_path_cmds_d(shape.cmds, roughness * 0.8, true, rng);
        push_stroke_path(
            out,
            sd,
            &StrokeStyle {
                color: Some(sc),
                width: 1.2,
                class: shape.class,
                style: shape.style,
                ..Default::default()
            },
        );
    } else if shape.auto_outline
        && roughness > 0.0
        && let Some((outline, opacity)) = auto_outline_paint(
            fill_effective_opacity(shape.fill) >= 0.5,
            || sketch_outline_color(shape.fill),
            retain_transparent,
        )
    {
        let sd = sketch_path_cmds_d(shape.cmds, roughness * 0.8, false, rng);
        push_stroke_path(
            out,
            sd,
            &StrokeStyle {
                color: Some(outline),
                width: 1.1,
                opacity: Some(opacity),
                class: shape.class,
                style: shape.style,
                ..Default::default()
            },
        );
    }
}

fn lower_sketch_pie(
    out: &mut Vec<SketchItem>,
    p: &Pie,
    roughness: f32,
    retain_transparent: bool,
    rng: &mut SketchRng,
) {
    let mut buf = PathCmdBuf::with_capacity(16);
    p.emit_path(&mut buf);
    lower_sketch_filled_cmds(
        out,
        &FilledCmdPath {
            cmds: &buf.cmds,
            fill: &p.fill,
            stroke_color: p.stroke_color,
            auto_outline: true,
            class: p.class.as_ref(),
            style: p.style.as_ref(),
            dataset: &p.dataset,
            title: &p.title,
        },
        roughness,
        retain_transparent,
        rng,
    );
}

fn lower_sketch_sector(
    out: &mut Vec<SketchItem>,
    s: &Sector,
    roughness: f32,
    retain_transparent: bool,
    rng: &mut SketchRng,
) {
    let mut buf = PathCmdBuf::with_capacity(8);
    s.emit_path(&mut buf);
    lower_sketch_filled_cmds(
        out,
        &FilledCmdPath {
            cmds: &buf.cmds,
            fill: &s.fill,
            stroke_color: None,
            auto_outline: true,
            class: s.class.as_ref(),
            style: s.style.as_ref(),
            dataset: &s.dataset,
            title: &s.title,
        },
        roughness,
        retain_transparent,
        rng,
    );
}

fn lower_sketch_ribbon(
    out: &mut Vec<SketchItem>,
    r: &Ribbon,
    roughness: f32,
    retain_transparent: bool,
    rng: &mut SketchRng,
) {
    let mut buf = PathCmdBuf::with_capacity(8);
    r.emit_path(&mut buf);
    lower_sketch_filled_cmds(
        out,
        &FilledCmdPath {
            cmds: &buf.cmds,
            fill: &r.fill,
            stroke_color: None,
            auto_outline: false,
            class: r.class.as_ref(),
            style: r.style.as_ref(),
            dataset: &r.dataset,
            title: &r.title,
        },
        roughness,
        retain_transparent,
        rng,
    );
}

fn ring_signed_area(ring: &[Point]) -> f32 {
    if ring.len() < 3 {
        return 0.0;
    }
    let mut area = 0.0_f32;
    for i in 0..ring.len() {
        let a = ring[i];
        let b = ring[(i + 1) % ring.len()];
        area += a.x * b.y - b.x * a.y;
    }
    area
}

fn point_in_ring(ring: &[Point], x: f32, y: f32) -> bool {
    let n = ring.len();
    if n < 3 {
        return false;
    }
    let mut inside = false;
    let mut prev = ring[n - 1];
    for &curr in ring {
        if (curr.y > y) != (prev.y > y) {
            let x_intersect = (prev.x - curr.x) * (y - curr.y) / (prev.y - curr.y) + curr.x;
            if x < x_intersect {
                inside = !inside;
            }
        }
        prev = curr;
    }
    inside
}

fn ring_strictly_inside(inner: &[Point], outer: &[Point]) -> bool {
    if inner.is_empty() || outer.len() < 3 {
        return false;
    }
    let mut hits = 0usize;
    let mut checked = 0usize;
    for &p in inner {
        if outer
            .iter()
            .any(|&q| (q.x - p.x).abs() < 1e-4 && (q.y - p.y).abs() < 1e-4)
        {
            continue;
        }
        checked += 1;
        if point_in_ring(outer, p.x, p.y) {
            hits += 1;
        }
    }
    checked > 0 && hits * 2 >= checked
}

fn orient_shape_rings(rings: &[Vec<Point>]) -> Vec<Vec<Point>> {
    let outer_positive = rings.first().is_none_or(|r| ring_signed_area(r) >= 0.0);
    rings
        .iter()
        .enumerate()
        .map(|(i, ring)| {
            if ring.len() < 3 {
                return ring.clone();
            }
            let depth = (0..rings.len())
                .filter(|&j| j != i && ring_strictly_inside(ring, &rings[j]))
                .count();
            let want_positive = if depth.is_multiple_of(2) {
                outer_positive
            } else {
                !outer_positive
            };
            let mut out = ring.clone();
            if (ring_signed_area(&out) >= 0.0) != want_positive {
                out.reverse();
            }
            out
        })
        .collect()
}

fn lower_sketch_shape(
    out: &mut Vec<SketchItem>,
    s: &Shape,
    roughness: f32,
    retain_transparent: bool,
    rng: &mut SketchRng,
) {
    let oriented;
    let path_shape = if s.rings.len() > 1 {
        oriented = Shape {
            rings: orient_shape_rings(&s.rings),
            ..Default::default()
        };
        &oriented
    } else {
        s
    };
    let mut buf = PathCmdBuf::with_capacity(s.rings.iter().map(Vec::len).sum());
    path_shape.emit_path(&mut buf);
    if buf.cmds.is_empty() {
        return;
    }
    if has_trigger_class(s.class.as_ref()) {
        out.push(SketchItem::Passthrough(Component::Shape(s.clone())));
        return;
    }

    let has_fill = s
        .fill
        .is_some_and(|c| retain_transparent || !c.is_transparent());
    let has_stroke = s.stroke_width > 0.0
        && s.color
            .is_some_and(|c| retain_transparent || !c.is_transparent());
    let fill_d = sketch_path_cmds_d(&buf.cmds, roughness * 0.8, false, rng);

    if has_fill {
        out.push(SketchItem::Path(SketchPath {
            d: fill_d,
            fill: Some(
                s.fill
                    .map(|c| (Fill::Solid(c), SketchPaintMode::CompactHex, false)),
            ),
            stroke: None,
            stroke_width_first: false,
            fill_rule: (s.rings.len() > 1).then_some("evenodd"),
            transform: None,
            path_length: None,
            class: s.class.clone(),
            style: s.style.clone(),
            dataset: s.dataset.clone(),
            title: s.title.clone(),
        }));
    }

    if has_stroke {
        let stroke_d = sketch_path_cmds_d(&buf.cmds, roughness * 0.75, false, rng);
        push_stroke_path(
            out,
            stroke_d,
            &StrokeStyle {
                color: s.color,
                width: s.stroke_width,
                class: s.class.as_ref(),
                style: s.style.as_ref(),
                ..Default::default()
            },
        );
    } else if !has_fill {
        out.push(SketchItem::Passthrough(Component::Shape(s.clone())));
    }
}

fn push_sketch_fill_d(out: &mut Vec<SketchItem>, d: String, fill: &Fill) {
    out.push(SketchItem::Path(SketchPath {
        d,
        fill: Some(Some((*fill, SketchPaintMode::FullHex, true))),
        stroke: None,
        stroke_width_first: false,
        fill_rule: None,
        transform: None,
        path_length: None,
        class: None,
        style: None,
        dataset: Vec::new(),
        title: None,
    }));
}

fn lower_sketch_smooth_line_fill(
    out: &mut Vec<SketchItem>,
    s: &SmoothLineFill,
    monotone_y: bool,
    roughness: f32,
    retain_transparent: bool,
    rng: &mut SketchRng,
) {
    if s.points.is_empty() || (!retain_transparent && s.fill.is_transparent()) {
        return;
    }
    if !retain_transparent && (roughness <= 0.0 || s.points.len() < 2) {
        out.push(SketchItem::Passthrough(if monotone_y {
            Component::MonotoneSmoothLineFill(s.clone())
        } else {
            Component::SmoothLineFill(s.clone())
        }));
        return;
    }
    let mut buf = PathCmdBuf::with_capacity(s.points.len() + 4);
    s.emit_path(monotone_y, &mut buf);
    let d = sketch_path_cmds_d(&buf.cmds, roughness * 0.8, false, rng);
    push_sketch_fill_d(out, d, &s.fill);
}

fn lower_sketch_straight_line_fill(
    out: &mut Vec<SketchItem>,
    s: &StraightLineFill,
    roughness: f32,
    retain_transparent: bool,
    rng: &mut SketchRng,
) {
    if s.points.is_empty() || (!retain_transparent && s.fill.is_transparent()) {
        return;
    }
    if !retain_transparent && (roughness <= 0.0 || s.points.len() < 2) {
        out.push(SketchItem::Passthrough(Component::StraightLineFill(
            s.clone(),
        )));
        return;
    }
    let last = s.points[s.points.len() - 1];
    let first = s.points[0];
    let mut pts = Vec::with_capacity(s.points.len() + 2);
    pts.extend_from_slice(&s.points);
    pts.push((last.x, s.bottom).into());
    pts.push((first.x, s.bottom).into());
    let d = sketch_polyline_d(&pts, true, roughness * 0.85, false, rng);
    push_sketch_fill_d(out, d, &s.fill);
}

fn lower_sketch_smooth_band(
    out: &mut Vec<SketchItem>,
    b: &SmoothBand,
    monotone_y: bool,
    roughness: f32,
    rng: &mut SketchRng,
) {
    if b.top.len() < 2 || b.bottom.len() < 2 {
        return;
    }
    if roughness <= 0.0 {
        out.push(SketchItem::Passthrough(if monotone_y {
            Component::MonotoneSmoothBand(b.clone())
        } else {
            Component::SmoothBand(b.clone())
        }));
        return;
    }
    let mut buf = PathCmdBuf::with_capacity(b.top.len() + b.bottom.len() + 2);
    b.emit_path(monotone_y, &mut buf);
    let d = sketch_path_cmds_d(&buf.cmds, roughness * 0.8, false, rng);
    out.push(SketchItem::Path(SketchPath {
        d,
        fill: Some(
            b.fill
                .map(|c| (Fill::Solid(c), SketchPaintMode::CompactHex, false)),
        ),
        stroke: None,
        stroke_width_first: false,
        fill_rule: None,
        transform: None,
        path_length: None,
        class: b.class.clone(),
        style: b.style.clone(),
        dataset: b.dataset.clone(),
        title: b.title.clone(),
    }));
}

fn lower_sketch_raw_path(
    out: &mut Vec<SketchItem>,
    r: &RawPath,
    roughness: f32,
    retain_transparent: bool,
    rng: &mut SketchRng,
) {
    if r.d.is_empty() {
        return;
    }
    let has_fill = r
        .fill
        .is_some_and(|c| retain_transparent || !c.is_transparent());
    let has_stroke = r.stroke_width > 0.0
        && r.stroke
            .is_some_and(|c| retain_transparent || !c.is_transparent());
    if has_trigger_class(r.class.as_ref()) || (!has_fill && !has_stroke) {
        out.push(SketchItem::Passthrough(Component::RawPath(r.clone())));
        return;
    }
    let dashed = r.stroke_dash_array.as_ref().is_some_and(|d| !d.is_empty());
    let transform = (r.offset != (0.0, 0.0)).then(|| {
        format!(
            "translate({},{})",
            format_float(r.offset.0),
            format_float(r.offset.1)
        )
    });
    let cmds = (roughness > 0.0).then(|| parse_svg_path_cmds(&r.d));

    if has_fill && let Some(fill) = r.fill {
        let fill_d = match cmds {
            Some(ref parsed) => sketch_path_cmds_d(parsed, roughness * 0.8, false, rng),
            None => r.d.clone(),
        };
        out.push(SketchItem::Path(SketchPath {
            d: fill_d,
            fill: Some(Some((Fill::Solid(fill), SketchPaintMode::FullHex, false))),
            stroke: None,
            stroke_width_first: false,
            fill_rule: None,
            transform: transform.clone(),
            path_length: None,
            class: r.class.clone(),
            style: r.style.clone(),
            dataset: r.dataset.clone(),
            title: r.title.clone(),
        }));
    }

    if has_stroke {
        let double_pass = !dashed && !has_fill;
        let stroke_d = match cmds {
            Some(ref parsed) => sketch_path_cmds_d(parsed, roughness * 0.85, double_pass, rng),
            None => r.d.clone(),
        };
        out.push(SketchItem::Path(SketchPath {
            d: stroke_d,
            fill: Some(None),
            stroke: Some(SketchStroke {
                color: r.stroke,
                mode: SketchPaintMode::CompactHex,
                opacity_override: None,
                width: Some(r.stroke_width),
                dash: r
                    .stroke_dash_array
                    .as_ref()
                    .filter(|d| !d.is_empty())
                    .cloned(),
                linecap: Some(r.stroke_linecap.unwrap_or("round")),
                linejoin: Some(r.stroke_linejoin.unwrap_or("round")),
            }),
            stroke_width_first: false,
            fill_rule: None,
            transform,
            path_length: None,
            class: r.class.clone(),
            style: r.style.clone(),
            dataset: if !has_fill {
                r.dataset.clone()
            } else {
                Vec::new()
            },
            title: if !has_fill { r.title.clone() } else { None },
        }));
    }
}

/// Lowers one canvas component into typed sketch primitives without producing
/// XML markup directly.
pub(crate) fn lower_component(
    c: &Component,
    ctx: SketchLowerCtx<'_>,
    out: &mut Vec<SketchItem>,
) -> Result<()> {
    let SketchLowerCtx {
        cfg,
        index,
        viewport,
        chrome_role,
        explicit_chrome,
        retain_transparent,
    } = ctx;
    let roughness = if cfg.roughness.is_finite() {
        cfg.roughness.max(0.0)
    } else {
        1.0
    };
    let mut rng = SketchRng::new(cfg.seed, index);
    match c {
        Component::Line(l) => lower_sketch_line(out, l, roughness, retain_transparent, &mut rng),
        Component::Rect(r) => lower_sketch_rect(
            out,
            r,
            roughness,
            RectLowerOpts {
                viewport,
                chrome_role,
                explicit_chrome,
                retain_transparent,
            },
            &mut rng,
        ),
        Component::Polyline(p) => {
            if p.stroke_width <= 0.0 || p.points.len() < 2 {
                return Ok(());
            }
            if has_trigger_class(p.class.as_ref()) {
                out.push(SketchItem::Passthrough(Component::Polyline(p.clone())));
                return Ok(());
            }
            let d = sketch_polyline_d(&p.points, false, roughness, true, &mut rng);
            push_stroke_path(
                out,
                d,
                &StrokeStyle {
                    color: p.color,
                    width: p.stroke_width,
                    class: p.class.as_ref(),
                    style: p.style.as_ref(),
                    title: p.title.as_ref(),
                    dataset: (!p.dataset.is_empty()).then_some(p.dataset.as_slice()),
                    ..Default::default()
                },
            );
        }
        Component::Circle(circle) => {
            lower_sketch_circle(out, circle, roughness, retain_transparent, &mut rng)
        }
        Component::Polygon(p) => {
            lower_sketch_polygon(out, p, roughness, retain_transparent, &mut rng)
        }
        Component::Arrow(a) => {
            let half = a.width / 2.0;
            let pts = vec![
                Point { x: a.x, y: a.y },
                Point {
                    x: a.x - half,
                    y: a.y - half,
                },
                Point {
                    x: a.x + a.width,
                    y: a.y,
                },
                Point {
                    x: a.x - half,
                    y: a.y + half,
                },
            ];
            lower_sketch_base_line(
                out,
                &BaseSketchLine {
                    points: &pts,
                    color: Some(a.stroke_color),
                    fill: Some(a.stroke_color),
                    stroke_width: 1.0,
                    close: true,
                    ..Default::default()
                },
                roughness,
                retain_transparent,
                &mut rng,
            );
        }
        Component::Bubble(b) => {
            let mut buf = PathCmdBuf::with_capacity(8);
            b.emit_path(&mut buf);
            let d = sketch_path_cmds_d(&buf.cmds, roughness * 0.85, false, &mut rng);
            out.push(SketchItem::Path(SketchPath {
                d,
                fill: Some(Some((Fill::Solid(b.fill), SketchPaintMode::FullHex, false))),
                stroke: None,
                stroke_width_first: false,
                fill_rule: None,
                transform: None,
                path_length: None,
                class: None,
                style: None,
                dataset: Vec::new(),
                title: None,
            }));
            if roughness > 0.0
                && let Some((outline, opacity)) = auto_outline_paint(
                    !b.fill.is_transparent() && b.fill.opacity() >= 0.5,
                    || darken_color(b.fill, 0.32),
                    retain_transparent,
                )
            {
                let sd = sketch_path_cmds_d(&buf.cmds, roughness * 0.8, false, &mut rng);
                push_stroke_path(
                    out,
                    sd,
                    &StrokeStyle {
                        color: Some(outline),
                        width: 1.0,
                        opacity: Some(opacity),
                        ..Default::default()
                    },
                );
            }
        }
        Component::Text(t) => {
            out.push(SketchItem::Passthrough(Component::Text(
                text_with_sketch_font(t, cfg),
            )));
        }
        Component::SmoothLine(s) => lower_sketch_base_line(
            out,
            &BaseSketchLine {
                points: &s.points,
                color: s.color,
                stroke_width: s.stroke_width,
                symbol: s.symbol.as_ref(),
                is_smooth: true,
                stroke_dash_array: s.stroke_dash_array.as_ref(),
                class: s.class.as_ref(),
                style: s.style.as_ref(),
                path_length: s.path_length,
                ..Default::default()
            },
            roughness,
            retain_transparent,
            &mut rng,
        ),
        Component::MonotoneSmoothLine(s) => lower_sketch_base_line(
            out,
            &BaseSketchLine {
                points: &s.points,
                color: s.color,
                stroke_width: s.stroke_width,
                symbol: s.symbol.as_ref(),
                is_smooth: true,
                monotone_y: true,
                stroke_dash_array: s.stroke_dash_array.as_ref(),
                class: s.class.as_ref(),
                style: s.style.as_ref(),
                path_length: s.path_length,
                ..Default::default()
            },
            roughness,
            retain_transparent,
            &mut rng,
        ),
        Component::StraightLine(s) => lower_sketch_base_line(
            out,
            &BaseSketchLine {
                points: &s.points,
                color: s.color,
                fill: s.fill,
                stroke_width: s.stroke_width,
                symbol: s.symbol.as_ref(),
                step: s.step,
                close: s.close,
                stroke_dash_array: s.stroke_dash_array.as_ref(),
                class: s.class.as_ref(),
                style: s.style.as_ref(),
                path_length: s.path_length,
                ..Default::default()
            },
            roughness,
            retain_transparent,
            &mut rng,
        ),
        Component::SmoothLineFill(s) => {
            lower_sketch_smooth_line_fill(out, s, false, roughness, retain_transparent, &mut rng)
        }
        Component::MonotoneSmoothLineFill(s) => {
            lower_sketch_smooth_line_fill(out, s, true, roughness, retain_transparent, &mut rng)
        }
        Component::StraightLineFill(s) => {
            lower_sketch_straight_line_fill(out, s, roughness, retain_transparent, &mut rng)
        }
        Component::SmoothBand(b) => lower_sketch_smooth_band(out, b, false, roughness, &mut rng),
        Component::MonotoneSmoothBand(b) => {
            lower_sketch_smooth_band(out, b, true, roughness, &mut rng)
        }
        Component::Grid(g) => lower_sketch_grid(out, g, roughness, &mut rng),
        Component::Axis(a) => lower_sketch_axis(out, a, cfg, &mut rng, retain_transparent)?,
        Component::Legend(l) => {
            lower_sketch_legend(out, l, cfg, viewport, retain_transparent, &mut rng)
        }
        Component::Pie(p) => lower_sketch_pie(out, p, roughness, retain_transparent, &mut rng),
        Component::Sector(s) => {
            lower_sketch_sector(out, s, roughness, retain_transparent, &mut rng)
        }
        Component::Ribbon(r) => {
            lower_sketch_ribbon(out, r, roughness, retain_transparent, &mut rng)
        }
        Component::Shape(s) => lower_sketch_shape(out, s, roughness, retain_transparent, &mut rng),
        Component::RawPath(r) => {
            lower_sketch_raw_path(out, r, roughness, retain_transparent, &mut rng)
        }
        Component::LinkOpen { .. }
        | Component::LinkClose
        | Component::GroupOpen { .. }
        | Component::GroupClose => {
            out.push(SketchItem::Passthrough(c.clone()));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LineStep;

    #[test]
    fn sketch_rng_and_paths_are_deterministic() {
        let mut r1 = SketchRng::new(42, 3);
        let mut r2 = SketchRng::new(42, 3);
        let d1 = sketch_line_d(10.0, 20.0, 120.0, 80.0, 1.0, true, &mut r1);
        let d2 = sketch_line_d(10.0, 20.0, 120.0, 80.0, 1.0, true, &mut r2);
        assert_eq!(d1, d2);
        assert!(d1.starts_with("M "));
        assert!(d1.contains(" C "));
    }

    #[test]
    fn sketch_path_rewriter_preserves_zero_roughness_and_curves_lines() {
        let mut rng = SketchRng::new(7, 1);
        let raw = "M 0 0 L 100 0 h 20 v 30 C 120 40 110 50 100 50 A 20 20 0 0 1 80 70 Z";
        assert_eq!(sketch_svg_path_d(raw, 0.0, false, &mut rng), raw);
        let sketched = sketch_svg_path_d(raw, 1.2, false, &mut rng);
        assert!(sketched.contains(" C "));
        assert!(sketched.contains(" A "));
        assert!(sketched.ends_with(" Z"));
    }

    #[test]
    fn sketch_zero_length_and_step_do_not_panic() {
        let mut rng = SketchRng::new(1, 0);
        assert_eq!(
            sketch_line_d(5.0, 5.0, 5.0, 5.0, 1.5, true, &mut rng),
            "M 5 5 L 5 5"
        );
        let mut items = Vec::new();
        let pts = vec![Point { x: 0.0, y: 10.0 }, Point { x: 50.0, y: 20.0 }];
        lower_sketch_base_line(
            &mut items,
            &BaseSketchLine {
                points: &pts,
                color: Some((0, 0, 0).into()),
                stroke_width: 2.0,
                step: Some(LineStep::End),
                ..Default::default()
            },
            1.0,
            false,
            &mut rng,
        );
        assert!(matches!(
            items.first(),
            Some(SketchItem::Path(p)) if p.fill == Some(None)
        ));
    }

    #[test]
    fn sketch_area_fills_and_bands_emit_curved_paths_and_preserve_fill_def() {
        let grad = Fill::LinearGradient {
            start_color: (84, 112, 198, 200).into(),
            end_color: (84, 112, 198, 20).into(),
            angle: 0.0,
        };
        let pts = vec![
            Point { x: 0.0, y: 100.0 },
            Point { x: 80.0, y: 40.0 },
            Point { x: 160.0, y: 70.0 },
        ];
        let bot = vec![
            Point { x: 0.0, y: 130.0 },
            Point { x: 80.0, y: 90.0 },
            Point { x: 160.0, y: 110.0 },
        ];
        let cfg = SketchConfig::default();

        for (idx, comp) in [
            Component::SmoothLineFill(SmoothLineFill {
                fill: grad,
                points: pts.clone(),
                bottom: 150.0,
            }),
            Component::MonotoneSmoothLineFill(SmoothLineFill {
                fill: grad,
                points: pts.clone(),
                bottom: 150.0,
            }),
            Component::StraightLineFill(StraightLineFill {
                fill: Fill::Solid((145, 204, 117, 160).into()),
                points: pts.clone(),
                bottom: 150.0,
                close: false,
            }),
            Component::SmoothBand(SmoothBand {
                top: pts.clone(),
                bottom: bot.clone(),
                fill: Some((250, 200, 88, 120).into()),
                class: Some("ct-band".to_string()),
                ..Default::default()
            }),
            Component::MonotoneSmoothBand(SmoothBand {
                top: pts,
                bottom: bot,
                fill: Some((238, 102, 102, 120).into()),
                class: Some("ct-band".to_string()),
                ..Default::default()
            }),
        ]
        .iter()
        .enumerate()
        {
            let mut items = Vec::new();
            lower_component(
                comp,
                SketchLowerCtx {
                    cfg: &cfg,
                    index: idx,
                    viewport: (200.0, 200.0),
                    chrome_role: None,
                    explicit_chrome: false,
                    retain_transparent: false,
                },
                &mut items,
            )
            .unwrap();
            let Some(SketchItem::Path(p)) = items.first() else {
                panic!("expected SketchPath for component {idx}: {items:?}");
            };
            assert!(p.d.contains(" C "), "component {idx} should curve: {}", p.d);
            assert!(p.d.ends_with(" Z"), "component {idx} should close: {}", p.d);
            assert!(!p.d.contains("NaN"), "{}", p.d);
        }
    }

    #[test]
    fn legacy_external_canvas_size_fallback_keeps_background_rect_unsketched() {
        use super::super::canvas::Canvas;

        let mut c = Canvas::new(400.0, 300.0);
        c.sketch = Some(SketchConfig::default());
        assert!(!c.explicit_chrome);

        // Full-bleed background rect without explicit ChromeRole should still be
        // exempted via legacy size heuristic on external Canvas::new.
        c.rect(Rect {
            fill: Some(Color::white().into()),
            left: 0.0,
            top: 0.0,
            width: 400.0,
            height: 300.0,
            ..Default::default()
        });
        // Inner data bar rect must be sketched into cubic `<path>`.
        c.rect(Rect {
            fill: Some(Color::from((84, 112, 198)).into()),
            left: 40.0,
            top: 40.0,
            width: 80.0,
            height: 160.0,
            ..Default::default()
        });

        let svg = c.svg().unwrap();
        assert_eq!(
            1,
            svg.matches("<rect ").count(),
            "expected 1 bg rect: {svg}"
        );
        assert!(
            svg.contains("<path d=\""),
            "expected sketched bar path: {svg}"
        );
    }
}
