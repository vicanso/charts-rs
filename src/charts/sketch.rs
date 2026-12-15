use super::color::Color;
use super::common::{Fill, SketchConfig, Symbol};
use super::component::{
    ATTR_CLASS, ATTR_D, ATTR_FILL, ATTR_FILL_OPACITY, ATTR_PATH_LENGTH, ATTR_STROKE,
    ATTR_STROKE_DASH_ARRAY, ATTR_STROKE_OPACITY, ATTR_STROKE_WIDTH, ATTR_STYLE, ATTR_TRANSFORM,
    Axis, Circle, Component, Grid, LEGEND_HEIGHT, LEGEND_TEXT_MARGIN, LEGEND_WIDTH, Legend,
    LegendCategory, Line, Pie, Polygon, RawPath, Rect, Ribbon, Sector, Shape, SmoothBand,
    SmoothLineFill, StraightLineFill, TAG_GROUP, TAG_PATH, TagWriter, Text, convert_opacity,
    fill_svg_attr, fill_svg_defs, fill_svg_opacity, step_points, write_group_open_svg,
    write_link_open_svg,
};
use super::error::Result;
use super::path::{PathBuilder, SmoothCurve};
use super::util::{Point, format_float, write_float};
use std::collections::HashSet;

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

    fn next_flag(&mut self) -> Option<f32> {
        self.skip_sep();
        if self.pos < self.bytes.len() && matches!(self.bytes[self.pos], b'0' | b'1') {
            let v = if self.bytes[self.pos] == b'1' {
                1.0
            } else {
                0.0
            };
            self.pos += 1;
            return Some(v);
        }
        self.read_number()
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

fn perturb_svg_path_pass(out: &mut String, d: &str, roughness: f32, rng: &mut SketchRng) {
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
            // Bare numbers continue with the previous command (or L/l after M/m).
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
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push('Z');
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
                let jx = rng.jitter(0.35 * roughness);
                let jy = rng.jitter(0.35 * roughness);
                push_cmd_point(out, 'M', ax + jx, ay + jy);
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
                let opts = SegStyle {
                    roughness,
                    overshoot: false,
                    emit_move: false,
                };
                push_sketch_segment(out, (cur_x, cur_y), (ax, ay), opts, rng);
                cur_x = ax;
                cur_y = ay;
                prev_cmd = 'L';
            }
            'H' => {
                let Some(x) = read_next(&mut scan) else {
                    break;
                };
                let ax = if is_rel { cur_x + x } else { x };
                let opts = SegStyle {
                    roughness,
                    overshoot: false,
                    emit_move: false,
                };
                push_sketch_segment(out, (cur_x, cur_y), (ax, cur_y), opts, rng);
                cur_x = ax;
                prev_cmd = 'H';
            }
            'V' => {
                let Some(y) = read_next(&mut scan) else {
                    break;
                };
                let ay = if is_rel { cur_y + y } else { y };
                let opts = SegStyle {
                    roughness,
                    overshoot: false,
                    emit_move: false,
                };
                push_sketch_segment(out, (cur_x, cur_y), (cur_x, ay), opts, rng);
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
                out.push(if large_arc > 0.5 { '1' } else { '0' });
                out.push(' ');
                out.push(if sweep > 0.5 { '1' } else { '0' });
                out.push(' ');
                push_point(out, ax + rng.jitter(amp), ay + rng.jitter(amp));
                cur_x = ax;
                cur_y = ay;
                prev_cmd = 'A';
            }
            _ => break,
        }
    }
}

fn sketch_svg_path_d(d: &str, roughness: f32, double_pass: bool, rng: &mut SketchRng) -> String {
    if roughness <= 0.0 || d.is_empty() {
        return d.to_string();
    }
    let mut out = String::with_capacity(d.len() * 2 + 32);
    perturb_svg_path_pass(&mut out, d, roughness, rng);
    if double_pass {
        perturb_svg_path_pass(&mut out, d, roughness * 0.65, rng);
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

fn text_with_sketch_font(t: &Text, cfg: &SketchConfig) -> Text {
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

pub(crate) fn write_overlay_text_sketch(
    out: &mut String,
    t: &Text,
    cfg: &SketchConfig,
    text_as_paths: bool,
) {
    text_with_sketch_font(t, cfg).write_svg_with_options(out, None, text_as_paths);
}

fn has_trigger_class(class: Option<&String>) -> bool {
    class.is_some_and(|c| c.split_whitespace().any(|t| t == "ct-trigger"))
}

#[derive(Default)]
struct StrokeStyle<'a> {
    color: Option<Color>,
    width: f32,
    opacity: Option<&'a str>,
    dash: Option<&'a String>,
    class: Option<&'a String>,
    style: Option<&'a String>,
    title: Option<&'a String>,
    dataset: Option<&'a [(String, String)]>,
    path_length: Option<f32>,
}

fn write_stroke_path(out: &mut String, d: &str, opts: &StrokeStyle<'_>) {
    if d.is_empty() || opts.width <= 0.0 {
        return;
    }
    let mut w = TagWriter::open(out, TAG_PATH);
    w.raw(ATTR_D, d)
        .raw(ATTR_FILL, "none")
        .float(ATTR_STROKE_WIDTH, opts.width);
    if let Some(c) = opts.color {
        w.raw(ATTR_STROKE, &c.hex());
        if let Some(op) = opts.opacity {
            w.raw(ATTR_STROKE_OPACITY, op);
        } else {
            w.raw(ATTR_STROKE_OPACITY, &convert_opacity(&c));
        }
    }
    w.opt_text(ATTR_STROKE_DASH_ARRAY, opts.dash.filter(|d| !d.is_empty()))
        .opt_float(ATTR_PATH_LENGTH, opts.path_length)
        .raw("stroke-linecap", "round")
        .raw("stroke-linejoin", "round")
        .opt_text(ATTR_CLASS, opts.class)
        .opt_text(ATTR_STYLE, opts.style);
    if let Some(ds) = opts.dataset {
        w.dataset(ds);
    }
    if let Some(title) = opts.title {
        let title_opt = Some(title.clone());
        w.close_with_title(&title_opt);
    } else {
        w.close();
    }
}

fn write_sketch_line(out: &mut String, l: &Line, roughness: f32, rng: &mut SketchRng) {
    if l.stroke_width <= 0.0 {
        return;
    }
    if l.color.is_some_and(|c| c.is_transparent()) {
        return;
    }
    if has_trigger_class(l.class.as_ref()) {
        l.write_svg(out);
        return;
    }
    let dashed = l.stroke_dash_array.as_ref().is_some_and(|d| !d.is_empty());
    let d = sketch_line_d(l.left, l.top, l.right, l.bottom, roughness, !dashed, rng);
    write_stroke_path(
        out,
        &d,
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

fn write_sketch_rect(
    out: &mut String,
    r: &Rect,
    grad_seen: &mut HashSet<String>,
    roughness: f32,
    viewport: (f32, f32),
    rng: &mut SketchRng,
) {
    let no_fill = r.fill.as_ref().is_none_or(Fill::is_transparent);
    let no_stroke = r.color.is_none_or(|c| c.is_transparent());
    let is_trigger = has_trigger_class(r.class.as_ref()) || (no_fill && no_stroke);
    let is_canvas_bg = r.color.is_none()
        && r.left <= 0.5
        && r.top <= 0.5
        && r.width >= viewport.0 - 1.0
        && r.height >= viewport.1 - 1.0
        && r.rx.is_none()
        && r.ry.is_none();
    let is_table_band = r.color.is_none()
        && r.left <= 0.5
        && r.width >= viewport.0 - 1.0
        && r.height <= 45.0
        && r.rx.is_none()
        && r.ry.is_none()
        && !has_trigger_class(r.class.as_ref())
        && r.title.is_none()
        && r.dataset.is_empty();

    if is_trigger || is_canvas_bg || is_table_band || r.width <= 0.0 || r.height <= 0.0 {
        r.write_svg(out, Some(grad_seen));
        return;
    }

    let rect = (r.left, r.top, r.width, r.height);
    let rx = r.rx.unwrap_or(0.0);
    let ry = r.ry.unwrap_or(rx);
    let radii = (rx, ry);

    if let Some(ref fill) = r.fill {
        out.push_str(&fill_svg_defs(fill, Some(grad_seen)));
    }

    if !no_fill && let Some(ref fill) = r.fill {
        let fill_d = sketch_rect_fill_d(rect, radii, roughness, rng);
        let fill_attr = fill_svg_attr(fill);
        let mut w = TagWriter::open(out, TAG_PATH);
        w.raw(ATTR_D, &fill_d).raw(ATTR_FILL, &fill_attr);
        if fill_attr != "none" {
            w.raw(ATTR_FILL_OPACITY, &fill_svg_opacity(fill));
        }
        w.opt_text(ATTR_CLASS, r.class.as_ref())
            .opt_text(ATTR_STYLE, r.style.as_ref())
            .dataset(&r.dataset);
        w.close_with_title(&r.title);
    }

    if !no_stroke {
        let dashed = r.stroke_dash_array.as_ref().is_some_and(|d| !d.is_empty());
        let stroke_d = sketch_rect_stroke_d(rect, radii, roughness, !dashed, rng);
        let sw = r.stroke_width.unwrap_or(1.0);
        if no_fill {
            let mut w = TagWriter::open(out, TAG_PATH);
            w.raw(ATTR_D, &stroke_d)
                .raw(ATTR_FILL, "none")
                .float(ATTR_STROKE_WIDTH, sw)
                .color(ATTR_STROKE, ATTR_STROKE_OPACITY, r.color)
                .opt_text(
                    ATTR_STROKE_DASH_ARRAY,
                    r.stroke_dash_array.as_ref().filter(|d| !d.is_empty()),
                )
                .raw("stroke-linecap", "round")
                .raw("stroke-linejoin", "round")
                .opt_text(ATTR_CLASS, r.class.as_ref())
                .opt_text(ATTR_STYLE, r.style.as_ref())
                .dataset(&r.dataset);
            w.close_with_title(&r.title);
        } else {
            write_stroke_path(
                out,
                &stroke_d,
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
        && fill_effective_opacity(fill) >= 0.5
        && r.width >= 3.0
        && r.height >= 3.0
    {
        let outline = sketch_outline_color(fill);
        let stroke_d = sketch_rect_stroke_d(rect, radii, roughness, false, rng);
        write_stroke_path(
            out,
            &stroke_d,
            &StrokeStyle {
                color: Some(outline),
                width: 1.1,
                opacity: Some("0.55"),
                class: r.class.as_ref(),
                style: r.style.as_ref(),
                ..Default::default()
            },
        );
    }
}

fn write_sketch_circle(out: &mut String, c: &Circle, roughness: f32, rng: &mut SketchRng) {
    let no_fill = c.fill.is_none_or(|col| col.is_transparent());
    let no_stroke = c.stroke_color.is_none_or(|col| col.is_transparent()) || c.stroke_width <= 0.0;
    if has_trigger_class(c.class.as_ref()) || (no_fill && no_stroke) || c.r <= 0.0 {
        c.write_svg(out);
        return;
    }

    if !no_fill && let Some(fill) = c.fill {
        let d = sketch_circle_fill_d(c.cx, c.cy, c.r, roughness, rng);
        let mut w = TagWriter::open(out, TAG_PATH);
        w.raw(ATTR_D, &d)
            .raw(ATTR_FILL, &fill.hex())
            .raw(ATTR_FILL_OPACITY, &convert_opacity(&fill))
            .opt_text(ATTR_CLASS, c.class.as_ref())
            .opt_text(ATTR_STYLE, c.style.as_ref())
            .dataset(&c.dataset);
        w.close_with_title(&c.title);
    }

    if !no_stroke {
        let dashed = c.stroke_dash_array.as_ref().is_some_and(|d| !d.is_empty());
        let d = sketch_circle_stroke_d(c.cx, c.cy, c.r, roughness, !dashed, rng);
        if no_fill {
            let mut w = TagWriter::open(out, TAG_PATH);
            w.raw(ATTR_D, &d)
                .raw(ATTR_FILL, "none")
                .float(ATTR_STROKE_WIDTH, c.stroke_width)
                .color(ATTR_STROKE, ATTR_STROKE_OPACITY, c.stroke_color)
                .opt_text(
                    ATTR_STROKE_DASH_ARRAY,
                    c.stroke_dash_array.as_ref().filter(|s| !s.is_empty()),
                )
                .raw("stroke-linecap", "round")
                .raw("stroke-linejoin", "round")
                .opt_text(ATTR_CLASS, c.class.as_ref())
                .opt_text(ATTR_STYLE, c.style.as_ref())
                .dataset(&c.dataset);
            w.close_with_title(&c.title);
        } else {
            write_stroke_path(
                out,
                &d,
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
        && fill.opacity() >= 0.5
        && c.r >= 3.0
    {
        let outline = darken_color(fill, 0.32);
        let d = sketch_circle_stroke_d(c.cx, c.cy, c.r, roughness, false, rng);
        write_stroke_path(
            out,
            &d,
            &StrokeStyle {
                color: Some(outline),
                width: 1.0,
                opacity: Some("0.55"),
                class: c.class.as_ref(),
                style: c.style.as_ref(),
                ..Default::default()
            },
        );
    }
}

fn write_sketch_polygon(
    out: &mut String,
    p: &Polygon,
    grad_seen: &mut HashSet<String>,
    roughness: f32,
    rng: &mut SketchRng,
) {
    if p.points.is_empty() {
        return;
    }
    if p.points.len() < 2 || has_trigger_class(p.class.as_ref()) {
        p.write_svg(out, Some(grad_seen));
        return;
    }
    if let Some(ref fill) = p.gradient {
        out.push_str(&fill_svg_defs(fill, Some(grad_seen)));
    }
    let has_grad = p.gradient.is_some();
    let no_fill = !has_grad && p.fill.is_none_or(|c| c.is_transparent());
    let no_stroke = p.color.is_none_or(|c| c.is_transparent());
    if no_fill && no_stroke {
        p.write_svg(out, Some(grad_seen));
        return;
    }

    let fill_d = sketch_polyline_d(&p.points, true, roughness, false, rng);
    if !no_fill {
        let mut w = TagWriter::open(out, TAG_PATH);
        w.raw(ATTR_D, &fill_d);
        if let Some(ref fill) = p.gradient {
            w.raw(ATTR_FILL, &fill_svg_attr(fill))
                .raw(ATTR_FILL_OPACITY, &fill_svg_opacity(fill));
        } else {
            w.color(ATTR_FILL, ATTR_FILL_OPACITY, p.fill);
        }
        w.opt_text(ATTR_CLASS, p.class.as_ref())
            .opt_text(ATTR_STYLE, p.style.as_ref())
            .dataset(&p.dataset);
        w.close_with_title(&p.title);
    }

    if !no_stroke {
        let stroke_d = sketch_polyline_d(&p.points, true, roughness, true, rng);
        if no_fill {
            let mut w = TagWriter::open(out, TAG_PATH);
            w.raw(ATTR_D, &stroke_d)
                .raw(ATTR_FILL, "none")
                .float(ATTR_STROKE_WIDTH, 1.0)
                .color(ATTR_STROKE, ATTR_STROKE_OPACITY, p.color)
                .raw("stroke-linecap", "round")
                .raw("stroke-linejoin", "round")
                .opt_text(ATTR_CLASS, p.class.as_ref())
                .opt_text(ATTR_STYLE, p.style.as_ref())
                .dataset(&p.dataset);
            w.close_with_title(&p.title);
        } else {
            write_stroke_path(
                out,
                &stroke_d,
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
            (fill_effective_opacity(fill) >= 0.5).then(|| sketch_outline_color(fill))
        } else {
            p.fill
                .filter(|c| !c.is_transparent() && c.opacity() >= 0.5)
                .map(|c| darken_color(c, 0.32))
        };
        if let Some(outline) = outline_info {
            let stroke_d = sketch_polyline_d(&p.points, true, roughness, false, rng);
            write_stroke_path(
                out,
                &stroke_d,
                &StrokeStyle {
                    color: Some(outline),
                    width: 1.1,
                    opacity: Some("0.55"),
                    class: p.class.as_ref(),
                    style: p.style.as_ref(),
                    ..Default::default()
                },
            );
        }
    }
}

fn write_sketch_symbol(
    out: &mut String,
    symbol: &Symbol,
    points: &[Point],
    stroke_color: Option<Color>,
    stroke_width: f32,
    roughness: f32,
    rng: &mut SketchRng,
) {
    for p in points {
        match *symbol {
            Symbol::Circle(r, fill) => {
                let c = Circle {
                    stroke_color,
                    fill,
                    stroke_width,
                    cx: p.x,
                    cy: p.y,
                    r,
                    ..Default::default()
                };
                write_sketch_circle(out, &c, roughness, rng);
            }
            Symbol::Rect(r, fill) => {
                let d = sketch_rect_stroke_d(
                    (p.x - r, p.y - r, r * 2.0, r * 2.0),
                    (0.0, 0.0),
                    roughness,
                    false,
                    rng,
                );
                write_symbol_path(out, &d, fill, stroke_color);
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
                write_symbol_path(out, &d, fill, stroke_color);
            }
            Symbol::Diamond(r, fill) => {
                let pts = [
                    Point { x: p.x, y: p.y - r },
                    Point { x: p.x + r, y: p.y },
                    Point { x: p.x, y: p.y + r },
                    Point { x: p.x - r, y: p.y },
                ];
                let d = sketch_polyline_d(&pts, true, roughness, false, rng);
                write_symbol_path(out, &d, fill, stroke_color);
            }
            Symbol::None => {}
        }
    }
}

fn write_symbol_path(out: &mut String, d: &str, fill: Option<Color>, stroke_color: Option<Color>) {
    let mut w = TagWriter::open(out, TAG_PATH);
    w.raw(ATTR_D, d).float(ATTR_STROKE_WIDTH, 1.0);
    match fill {
        Some(c) => {
            w.raw(ATTR_FILL, &c.hex())
                .raw(ATTR_FILL_OPACITY, &convert_opacity(&c));
        }
        None => {
            w.raw(ATTR_FILL, "none");
        }
    }
    w.color(ATTR_STROKE, ATTR_STROKE_OPACITY, stroke_color)
        .raw("stroke-linecap", "round")
        .raw("stroke-linejoin", "round");
    w.close();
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

fn write_sketch_base_line(
    out: &mut String,
    line: &BaseSketchLine<'_>,
    roughness: f32,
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
        if class_on_group && (line.class.is_some() || line.style.is_some()) {
            let mut gw = TagWriter::open(out, TAG_GROUP);
            gw.opt_text(ATTR_CLASS, line.class)
                .opt_text(ATTR_STYLE, line.style);
            gw.open_group();
        } else {
            out.push_str("<g>");
        }
    }

    let dashed = line.stroke_dash_array.is_some_and(|d| !d.is_empty());
    let has_fill = line.fill.is_some_and(|c| !c.is_transparent());
    let double_pass = !has_fill && !dashed && line.path_length.is_none();

    let raw_smooth = if line.is_smooth {
        let mut raw_d = String::with_capacity(line.points.len() * 32);
        let _ = if line.monotone_y {
            SmoothCurve::write_monotone_points(line.points, false, &mut raw_d)
        } else {
            SmoothCurve::write_points(line.points, false, &mut raw_d)
        };
        Some(raw_d)
    } else {
        None
    };

    let build_d = |double: bool, rng: &mut SketchRng| -> String {
        if let Some(ref raw_d) = raw_smooth {
            sketch_svg_path_d(raw_d, roughness * 0.8, double, rng)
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
        let mut w = TagWriter::open(out, TAG_PATH);
        w.raw(ATTR_D, &d)
            .raw(ATTR_FILL, &fc.hex())
            .raw(ATTR_FILL_OPACITY, &convert_opacity(&fc))
            .opt_text(ATTR_CLASS, path_class)
            .opt_text(ATTR_STYLE, path_style);
        w.close();
        if let Some(sc) = line.color
            && !sc.is_transparent()
        {
            let stroke_d = build_d(!dashed && line.path_length.is_none(), rng);
            write_stroke_path(
                out,
                &stroke_d,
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
        write_stroke_path(
            out,
            &d,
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
        write_sketch_symbol(
            out,
            sym,
            line.points,
            line.color,
            line.stroke_width,
            roughness,
            rng,
        );
        out.push_str("</g>");
    }
}

fn write_sketch_grid(out: &mut String, g: &Grid, roughness: f32, rng: &mut SketchRng) {
    let segs = g.segments();
    if segs.is_empty() {
        return;
    }
    let mut w = TagWriter::open(out, TAG_GROUP);
    w.raw(ATTR_FILL, "none")
        .color(ATTR_STROKE, ATTR_STROKE_OPACITY, g.color)
        .float(ATTR_STROKE_WIDTH, g.stroke_width)
        .opt_text(
            ATTR_STROKE_DASH_ARRAY,
            g.stroke_dash_array.as_ref().filter(|d| !d.is_empty()),
        )
        .raw("stroke-linecap", "round");
    let mut paths = String::with_capacity(segs.len() * 96);
    for &(x1, y1, x2, y2) in &segs {
        let d = sketch_line_d(x1, y1, x2, y2, roughness * 0.75, false, rng);
        let mut pw = TagWriter::open(&mut paths, TAG_PATH);
        pw.raw(ATTR_D, &d);
        pw.close();
    }
    w.close_with(&paths);
}

fn write_sketch_axis(
    out: &mut String,
    a: &Axis,
    cfg: &SketchConfig,
    rng: &mut SketchRng,
    text_as_paths: bool,
) -> Result<()> {
    let roughness = cfg.roughness.max(0.0);
    let super::component::AxisParts {
        is_transparent,
        segments: segs,
        texts,
    } = a.build_parts()?;

    let mut line_group = String::new();
    let mut lw = TagWriter::open(&mut line_group, TAG_GROUP);
    lw.raw(ATTR_FILL, "none");
    if let Some(color) = a.stroke_color {
        lw.raw(ATTR_STROKE, &color.hex())
            .raw(ATTR_STROKE_OPACITY, &convert_opacity(&color));
    }
    lw.float(ATTR_STROKE_WIDTH, a.stroke_width)
        .raw("stroke-linecap", "round")
        .raw("stroke-linejoin", "round");
    let mut paths = String::with_capacity(segs.len() * 96);
    if !is_transparent && a.stroke_width > 0.0 {
        for (i, &(x1, y1, x2, y2)) in segs.iter().enumerate() {
            // Double-pass main axis spine, single-pass ticks for legibility.
            let d = sketch_line_d(x1, y1, x2, y2, roughness * 0.85, i == 0, rng);
            let mut pw = TagWriter::open(&mut paths, TAG_PATH);
            pw.raw(ATTR_D, &d);
            pw.close();
        }
    }
    lw.close_with(&paths);

    let mut children = String::with_capacity(line_group.len() + texts.len() * 96);
    children.push_str(&line_group);
    for t in &texts {
        text_with_sketch_font(t, cfg).write_svg_with_options(&mut children, None, text_as_paths);
    }
    let gw = TagWriter::open(out, TAG_GROUP);
    gw.close_with(&children);
    Ok(())
}

fn write_sketch_legend(
    out: &mut String,
    l: &Legend,
    grad_seen: &mut HashSet<String>,
    cfg: &SketchConfig,
    viewport: (f32, f32),
    rng: &mut SketchRng,
    text_as_paths: bool,
) {
    let roughness = cfg.roughness.max(0.0);
    let stroke_width = 2.0;
    let mut children = String::with_capacity(256);
    match l.category {
        LegendCategory::Rect | LegendCategory::RoundRect => {
            let height = 10.0_f32;
            let round = matches!(l.category, LegendCategory::RoundRect).then_some(2.0);
            let r = Rect {
                color: l.stroke_color,
                fill: l.stroke_color.map(Into::into),
                left: l.left,
                top: l.top + (LEGEND_HEIGHT - height) / 2.0,
                width: LEGEND_WIDTH,
                height,
                rx: round,
                ry: round,
                ..Default::default()
            };
            write_sketch_rect(&mut children, &r, grad_seen, roughness, viewport, rng);
        }
        LegendCategory::Circle => {
            let c = Circle {
                stroke_width,
                stroke_color: l.stroke_color,
                fill: l.fill,
                cx: l.left + LEGEND_WIDTH * 0.6,
                cy: l.top + LEGEND_HEIGHT / 2.0,
                r: 5.5,
                ..Default::default()
            };
            write_sketch_circle(&mut children, &c, roughness, rng);
        }
        LegendCategory::Normal => {
            let line = Line {
                stroke_width,
                color: l.stroke_color,
                left: l.left,
                top: l.top + LEGEND_HEIGHT / 2.0,
                right: l.left + LEGEND_WIDTH,
                bottom: l.top + LEGEND_HEIGHT / 2.0,
                ..Default::default()
            };
            write_sketch_line(&mut children, &line, roughness, rng);
            let dot = Circle {
                stroke_width,
                stroke_color: l.stroke_color,
                fill: l.fill,
                cx: l.left + LEGEND_WIDTH / 2.0,
                cy: l.top + LEGEND_HEIGHT / 2.0,
                r: 5.5,
                ..Default::default()
            };
            write_sketch_circle(&mut children, &dot, roughness, rng);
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
    text_with_sketch_font(&label, cfg).write_svg_with_options(&mut children, None, text_as_paths);

    let gw = TagWriter::open(out, TAG_GROUP);
    gw.close_with(&children);
}

struct FilledPath<'a> {
    raw_d: &'a str,
    fill: &'a Fill,
    stroke_color: Option<Color>,
    auto_outline: bool,
    class: Option<&'a String>,
    style: Option<&'a String>,
    dataset: &'a [(String, String)],
    title: &'a Option<String>,
}

fn write_sketch_filled_path(
    out: &mut String,
    shape: &FilledPath<'_>,
    grad_seen: &mut HashSet<String>,
    roughness: f32,
    rng: &mut SketchRng,
) {
    let d = sketch_svg_path_d(shape.raw_d, roughness * 0.85, false, rng);
    out.push_str(&fill_svg_defs(shape.fill, Some(grad_seen)));
    let fill_attr = fill_svg_attr(shape.fill);
    let mut w = TagWriter::open(out, TAG_PATH);
    w.raw(ATTR_D, &d).raw(ATTR_FILL, &fill_attr);
    if fill_attr != "none" {
        w.raw(ATTR_FILL_OPACITY, &fill_svg_opacity(shape.fill));
    }
    w.opt_text(ATTR_CLASS, shape.class)
        .opt_text(ATTR_STYLE, shape.style)
        .dataset(shape.dataset);
    w.close_with_title(shape.title);

    if let Some(sc) = shape.stroke_color {
        let sd = sketch_svg_path_d(shape.raw_d, roughness * 0.8, true, rng);
        write_stroke_path(
            out,
            &sd,
            &StrokeStyle {
                color: Some(sc),
                width: 1.2,
                class: shape.class,
                style: shape.style,
                ..Default::default()
            },
        );
    } else if shape.auto_outline && roughness > 0.0 && fill_effective_opacity(shape.fill) >= 0.5 {
        let outline = sketch_outline_color(shape.fill);
        let sd = sketch_svg_path_d(shape.raw_d, roughness * 0.8, false, rng);
        write_stroke_path(
            out,
            &sd,
            &StrokeStyle {
                color: Some(outline),
                width: 1.1,
                opacity: Some("0.55"),
                class: shape.class,
                style: shape.style,
                ..Default::default()
            },
        );
    }
}

fn write_sketch_pie(
    out: &mut String,
    p: &Pie,
    grad_seen: &mut HashSet<String>,
    roughness: f32,
    rng: &mut SketchRng,
) {
    write_sketch_filled_path(
        out,
        &FilledPath {
            raw_d: &p.path(),
            fill: &p.fill,
            stroke_color: p.stroke_color,
            auto_outline: true,
            class: p.class.as_ref(),
            style: p.style.as_ref(),
            dataset: &p.dataset,
            title: &p.title,
        },
        grad_seen,
        roughness,
        rng,
    );
}

fn write_sketch_sector(
    out: &mut String,
    s: &Sector,
    grad_seen: &mut HashSet<String>,
    roughness: f32,
    rng: &mut SketchRng,
) {
    write_sketch_filled_path(
        out,
        &FilledPath {
            raw_d: &s.path(),
            fill: &s.fill,
            stroke_color: None,
            auto_outline: true,
            class: s.class.as_ref(),
            style: s.style.as_ref(),
            dataset: &s.dataset,
            title: &s.title,
        },
        grad_seen,
        roughness,
        rng,
    );
}

fn write_sketch_ribbon(
    out: &mut String,
    r: &Ribbon,
    grad_seen: &mut HashSet<String>,
    roughness: f32,
    rng: &mut SketchRng,
) {
    write_sketch_filled_path(
        out,
        &FilledPath {
            raw_d: &r.path(),
            fill: &r.fill,
            stroke_color: None,
            auto_outline: false,
            class: r.class.as_ref(),
            style: r.style.as_ref(),
            dataset: &r.dataset,
            title: &r.title,
        },
        grad_seen,
        roughness,
        rng,
    );
}

fn write_sketch_shape(out: &mut String, s: &Shape, roughness: f32, rng: &mut SketchRng) {
    let mut raw_d = String::new();
    for ring in s.rings.iter().filter(|ring| ring.len() > 1) {
        if !raw_d.is_empty() {
            raw_d.push(' ');
        }
        super::component::write_straight_path(&mut raw_d, ring, true);
    }
    if raw_d.is_empty() {
        return;
    }
    if has_trigger_class(s.class.as_ref()) {
        s.write_svg(out);
        return;
    }

    let no_fill = s.fill.is_none_or(|c| c.is_transparent());
    let no_stroke = s.color.is_none_or(|c| c.is_transparent()) || s.stroke_width <= 0.0;
    let fill_d = sketch_svg_path_d(&raw_d, roughness * 0.8, false, rng);

    if !no_fill {
        let mut w = TagWriter::open(out, TAG_PATH);
        w.raw(ATTR_D, &fill_d);
        if s.rings.len() > 1 {
            w.raw("fill-rule", "evenodd");
        }
        w.color(ATTR_FILL, ATTR_FILL_OPACITY, s.fill)
            .opt_text(ATTR_CLASS, s.class.as_ref())
            .opt_text(ATTR_STYLE, s.style.as_ref())
            .dataset(&s.dataset);
        w.close_with_title(&s.title);
    }

    if !no_stroke {
        let stroke_d = sketch_svg_path_d(&raw_d, roughness * 0.75, false, rng);
        write_stroke_path(
            out,
            &stroke_d,
            &StrokeStyle {
                color: s.color,
                width: s.stroke_width,
                class: s.class.as_ref(),
                style: s.style.as_ref(),
                ..Default::default()
            },
        );
    } else if no_fill {
        s.write_svg(out);
    }
}

fn write_sketch_fill_d(out: &mut String, d: &str, fill: &Fill, grad_seen: &mut HashSet<String>) {
    out.push_str(&fill_svg_defs(fill, Some(grad_seen)));
    let fill_attr = fill_svg_attr(fill);
    let mut w = TagWriter::open(out, TAG_PATH);
    w.raw(ATTR_D, d).raw(ATTR_FILL, &fill_attr);
    if fill_attr != "none" {
        w.raw(ATTR_FILL_OPACITY, &fill_svg_opacity(fill));
    }
    w.close();
}

fn write_sketch_smooth_line_fill(
    out: &mut String,
    s: &SmoothLineFill,
    monotone_y: bool,
    grad_seen: &mut HashSet<String>,
    roughness: f32,
    rng: &mut SketchRng,
) {
    if s.points.is_empty() || s.fill.is_transparent() {
        return;
    }
    if roughness <= 0.0 || s.points.len() < 2 {
        if monotone_y {
            s.write_svg_monotone(out, Some(grad_seen));
        } else {
            s.write_svg(out, Some(grad_seen));
        }
        return;
    }
    let last = s.points[s.points.len() - 1];
    let first = s.points[0];
    let mut raw_d = String::with_capacity(s.points.len() * 32 + 64);
    let _ = if monotone_y {
        SmoothCurve::write_monotone_points(&s.points, false, &mut raw_d)
    } else {
        SmoothCurve::write_points(&s.points, false, &mut raw_d)
    };
    raw_d.push_str(" L ");
    push_point(&mut raw_d, last.x, s.bottom);
    raw_d.push_str(" L ");
    push_point(&mut raw_d, first.x, s.bottom);
    raw_d.push_str(" Z");
    let d = sketch_svg_path_d(&raw_d, roughness * 0.8, false, rng);
    write_sketch_fill_d(out, &d, &s.fill, grad_seen);
}

fn write_sketch_straight_line_fill(
    out: &mut String,
    s: &StraightLineFill,
    grad_seen: &mut HashSet<String>,
    roughness: f32,
    rng: &mut SketchRng,
) {
    if s.points.is_empty() || s.fill.is_transparent() {
        return;
    }
    if roughness <= 0.0 || s.points.len() < 2 {
        s.write_svg(out, Some(grad_seen));
        return;
    }
    let last = s.points[s.points.len() - 1];
    let first = s.points[0];
    let mut pts = Vec::with_capacity(s.points.len() + 2);
    pts.extend_from_slice(&s.points);
    pts.push((last.x, s.bottom).into());
    pts.push((first.x, s.bottom).into());
    let d = sketch_polyline_d(&pts, true, roughness * 0.85, false, rng);
    write_sketch_fill_d(out, &d, &s.fill, grad_seen);
}

fn write_sketch_smooth_band(
    out: &mut String,
    b: &SmoothBand,
    monotone_y: bool,
    roughness: f32,
    rng: &mut SketchRng,
) {
    if b.top.len() < 2 || b.bottom.len() < 2 {
        return;
    }
    if roughness <= 0.0 {
        out.push_str(&if monotone_y {
            b.svg_monotone()
        } else {
            b.svg()
        });
        return;
    }
    let mut raw_d = String::with_capacity((b.top.len() + b.bottom.len()) * 32);
    let mut bottom = b.bottom.clone();
    bottom.reverse();
    {
        let mut pb = PathBuilder::new(&mut raw_d);
        SmoothCurve::write_points_into(&b.top, false, monotone_y, &mut pb);
        SmoothCurve::write_points_joined_into(&bottom, monotone_y, &mut pb);
        pb.close();
    }
    let d = sketch_svg_path_d(&raw_d, roughness * 0.8, false, rng);
    let mut w = TagWriter::open(out, TAG_PATH);
    w.raw(ATTR_D, &d)
        .color(ATTR_FILL, ATTR_FILL_OPACITY, b.fill)
        .opt_text(ATTR_CLASS, b.class.as_ref())
        .opt_text(ATTR_STYLE, b.style.as_ref())
        .dataset(&b.dataset);
    w.close_with_title(&b.title);
}

fn write_sketch_raw_path(out: &mut String, r: &RawPath, roughness: f32, rng: &mut SketchRng) {
    if r.d.is_empty() {
        return;
    }
    let has_fill = r.fill.is_some_and(|c| !c.is_transparent());
    let has_stroke = r.stroke.is_some_and(|c| !c.is_transparent()) && r.stroke_width > 0.0;
    if has_trigger_class(r.class.as_ref()) || (!has_fill && !has_stroke) {
        r.write_svg(out);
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

    if has_fill && let Some(fill) = r.fill {
        let fill_d = sketch_svg_path_d(&r.d, roughness * 0.8, false, rng);
        let mut w = TagWriter::open(out, TAG_PATH);
        w.raw(ATTR_D, &fill_d);
        if let Some(ref tf) = transform {
            w.raw(ATTR_TRANSFORM, tf);
        }
        w.raw(ATTR_FILL, &fill.hex())
            .raw(ATTR_FILL_OPACITY, &convert_opacity(&fill))
            .opt_text(ATTR_CLASS, r.class.as_ref())
            .opt_text(ATTR_STYLE, r.style.as_ref())
            .dataset(&r.dataset);
        w.close_with_title(&r.title);
    }

    if has_stroke {
        let stroke_d = sketch_svg_path_d(&r.d, roughness * 0.85, !dashed && !has_fill, rng);
        let mut w = TagWriter::open(out, TAG_PATH);
        w.raw(ATTR_D, &stroke_d);
        if let Some(ref tf) = transform {
            w.raw(ATTR_TRANSFORM, tf);
        }
        w.raw(ATTR_FILL, "none")
            .float(ATTR_STROKE_WIDTH, r.stroke_width)
            .color(ATTR_STROKE, ATTR_STROKE_OPACITY, r.stroke)
            .opt_text(
                ATTR_STROKE_DASH_ARRAY,
                r.stroke_dash_array.as_ref().filter(|d| !d.is_empty()),
            )
            .raw("stroke-linecap", r.stroke_linecap.unwrap_or("round"))
            .raw("stroke-linejoin", r.stroke_linejoin.unwrap_or("round"))
            .opt_text(ATTR_CLASS, r.class.as_ref())
            .opt_text(ATTR_STYLE, r.style.as_ref());
        if !has_fill {
            w.dataset(&r.dataset);
            w.close_with_title(&r.title);
        } else {
            w.close();
        }
    }
}

pub(crate) fn write_component_sketch(
    c: &Component,
    out: &mut String,
    grad_seen: &mut HashSet<String>,
    cfg: &SketchConfig,
    index: usize,
    viewport: (f32, f32),
    text_as_paths: bool,
) -> Result<()> {
    let roughness = if cfg.roughness.is_finite() {
        cfg.roughness.max(0.0)
    } else {
        1.0
    };
    let mut rng = SketchRng::new(cfg.seed, index);
    match c {
        Component::Line(l) => write_sketch_line(out, l, roughness, &mut rng),
        Component::Rect(r) => write_sketch_rect(out, r, grad_seen, roughness, viewport, &mut rng),
        Component::Polyline(p) => {
            if p.stroke_width <= 0.0 || p.points.len() < 2 {
                return Ok(());
            }
            if has_trigger_class(p.class.as_ref()) {
                p.write_svg(out);
                return Ok(());
            }
            let d = sketch_polyline_d(&p.points, false, roughness, true, &mut rng);
            write_stroke_path(
                out,
                &d,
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
        Component::Circle(circle) => write_sketch_circle(out, circle, roughness, &mut rng),
        Component::Polygon(p) => write_sketch_polygon(out, p, grad_seen, roughness, &mut rng),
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
            write_sketch_base_line(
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
                &mut rng,
            );
        }
        Component::Bubble(b) => {
            let raw_d = b.path();
            let d = sketch_svg_path_d(&raw_d, roughness * 0.85, false, &mut rng);
            let mut w = TagWriter::open(out, TAG_PATH);
            w.raw(ATTR_D, &d)
                .raw(ATTR_FILL, &b.fill.hex())
                .raw(ATTR_FILL_OPACITY, &convert_opacity(&b.fill));
            w.close();
            if roughness > 0.0 && !b.fill.is_transparent() && b.fill.opacity() >= 0.5 {
                let outline = darken_color(b.fill, 0.32);
                let sd = sketch_svg_path_d(&raw_d, roughness * 0.8, false, &mut rng);
                write_stroke_path(
                    out,
                    &sd,
                    &StrokeStyle {
                        color: Some(outline),
                        width: 1.0,
                        opacity: Some("0.55"),
                        ..Default::default()
                    },
                );
            }
        }
        Component::Text(t) => {
            text_with_sketch_font(t, cfg).write_svg_with_options(out, None, text_as_paths);
        }
        Component::SmoothLine(s) => write_sketch_base_line(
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
            &mut rng,
        ),
        Component::MonotoneSmoothLine(s) => write_sketch_base_line(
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
            &mut rng,
        ),
        Component::StraightLine(s) => write_sketch_base_line(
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
            &mut rng,
        ),
        Component::SmoothLineFill(s) => {
            write_sketch_smooth_line_fill(out, s, false, grad_seen, roughness, &mut rng)
        }
        Component::MonotoneSmoothLineFill(s) => {
            write_sketch_smooth_line_fill(out, s, true, grad_seen, roughness, &mut rng)
        }
        Component::StraightLineFill(s) => {
            write_sketch_straight_line_fill(out, s, grad_seen, roughness, &mut rng)
        }
        Component::SmoothBand(b) => write_sketch_smooth_band(out, b, false, roughness, &mut rng),
        Component::MonotoneSmoothBand(b) => {
            write_sketch_smooth_band(out, b, true, roughness, &mut rng)
        }
        Component::Grid(g) => write_sketch_grid(out, g, roughness, &mut rng),
        Component::Axis(a) => write_sketch_axis(out, a, cfg, &mut rng, text_as_paths)?,
        Component::Legend(l) => {
            write_sketch_legend(out, l, grad_seen, cfg, viewport, &mut rng, text_as_paths)
        }
        Component::Pie(p) => write_sketch_pie(out, p, grad_seen, roughness, &mut rng),
        Component::Sector(s) => write_sketch_sector(out, s, grad_seen, roughness, &mut rng),
        Component::Ribbon(r) => write_sketch_ribbon(out, r, grad_seen, roughness, &mut rng),
        Component::Shape(s) => write_sketch_shape(out, s, roughness, &mut rng),
        Component::RawPath(r) => write_sketch_raw_path(out, r, roughness, &mut rng),
        Component::LinkOpen {
            href,
            target,
            tooltip,
        } => write_link_open_svg(out, href, target.as_deref(), tooltip.as_deref()),
        Component::LinkClose => out.push_str("</a>"),
        Component::GroupOpen {
            class,
            style,
            title,
        } => write_group_open_svg(out, class.as_deref(), style.as_deref(), title.as_deref()),
        Component::GroupClose => out.push_str("</g>"),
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
        let mut out = String::new();
        let pts = vec![Point { x: 0.0, y: 10.0 }, Point { x: 50.0, y: 20.0 }];
        write_sketch_base_line(
            &mut out,
            &BaseSketchLine {
                points: &pts,
                color: Some((0, 0, 0).into()),
                stroke_width: 2.0,
                step: Some(LineStep::End),
                ..Default::default()
            },
            1.0,
            &mut rng,
        );
        assert!(out.contains("fill=\"none\""));
    }

    #[test]
    fn sketch_area_fills_and_bands_emit_curved_paths_and_single_defs() {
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
        let mut grad_seen = HashSet::new();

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
            let mut out = String::new();
            write_component_sketch(
                comp,
                &mut out,
                &mut grad_seen,
                &cfg,
                idx,
                (200.0, 200.0),
                false,
            )
            .unwrap();
            assert!(out.contains(" C "), "component {idx} should curve: {out}");
            assert!(out.contains(" Z\""), "component {idx} should close: {out}");
            assert!(!out.contains("NaN"), "{out}");
        }
        assert_eq!(1, grad_seen.len(), "shared gradient must emit one <defs>");
    }
}
