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

use super::{DEFAULT_FONT_FAMILY, FontRegistry, global_fonts, symbol_glyph};
use ttf_parser::{Face, GlyphId, OutlineBuilder, Tag};

const VALUE_X_ADVANCE_BIT: u16 = 0x0004;

#[inline]
fn read_be_u16(bytes: &[u8], off: usize) -> Option<u16> {
    let b = bytes.get(off..off + 2)?;
    Some(u16::from_be_bytes([b[0], b[1]]))
}

#[inline]
fn read_be_i16(bytes: &[u8], off: usize) -> Option<i16> {
    let b = bytes.get(off..off + 2)?;
    Some(i16::from_be_bytes([b[0], b[1]]))
}

#[inline]
fn read_be_u32(bytes: &[u8], off: usize) -> Option<u32> {
    let b = bytes.get(off..off + 4)?;
    Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

fn coverage_index(cov: &[u8], gid: u16) -> Option<usize> {
    let format = read_be_u16(cov, 0)?;
    match format {
        1 => {
            let count = usize::from(read_be_u16(cov, 2)?);
            let mut lo = 0usize;
            let mut hi = count;
            while lo < hi {
                let mid = lo + (hi - lo) / 2;
                let g = read_be_u16(cov, 4 + mid * 2)?;
                match g.cmp(&gid) {
                    std::cmp::Ordering::Less => lo = mid + 1,
                    std::cmp::Ordering::Greater => hi = mid,
                    std::cmp::Ordering::Equal => return Some(mid),
                }
            }
            None
        }
        2 => {
            let count = usize::from(read_be_u16(cov, 2)?);
            let mut lo = 0usize;
            let mut hi = count;
            while lo < hi {
                let mid = lo + (hi - lo) / 2;
                let rec = 4 + mid * 6;
                let start = read_be_u16(cov, rec)?;
                let end = read_be_u16(cov, rec + 2)?;
                if gid < start {
                    hi = mid;
                } else if gid > end {
                    lo = mid + 1;
                } else {
                    let start_cov = read_be_u16(cov, rec + 4)?;
                    return Some(usize::from(start_cov) + usize::from(gid - start));
                }
            }
            None
        }
        _ => None,
    }
}

fn class_def_get(cd: &[u8], gid: u16) -> u16 {
    let Some(format) = read_be_u16(cd, 0) else {
        return 0;
    };
    match format {
        1 => {
            let Some(start) = read_be_u16(cd, 2) else {
                return 0;
            };
            let Some(count) = read_be_u16(cd, 4) else {
                return 0;
            };
            if gid < start {
                return 0;
            }
            let idx = usize::from(gid - start);
            if idx >= usize::from(count) {
                return 0;
            }
            read_be_u16(cd, 6 + idx * 2).unwrap_or(0)
        }
        2 => {
            let Some(count) = read_be_u16(cd, 2).map(usize::from) else {
                return 0;
            };
            let mut lo = 0usize;
            let mut hi = count;
            while lo < hi {
                let mid = lo + (hi - lo) / 2;
                let rec = 4 + mid * 6;
                let (Some(start), Some(end)) = (read_be_u16(cd, rec), read_be_u16(cd, rec + 2))
                else {
                    return 0;
                };
                if gid < start {
                    hi = mid;
                } else if gid > end {
                    lo = mid + 1;
                } else {
                    return read_be_u16(cd, rec + 4).unwrap_or(0);
                }
            }
            0
        }
        _ => 0,
    }
}

fn pair_pos_x_advance(sub: &[u8], prev: u16, curr: u16) -> Option<i16> {
    let format = read_be_u16(sub, 0)?;
    let cov_off = usize::from(read_be_u16(sub, 2)?);
    let vf1 = read_be_u16(sub, 4)?;
    let vf2 = read_be_u16(sub, 6)?;
    if (vf1 & VALUE_X_ADVANCE_BIT) == 0 {
        return None;
    }
    let vr1_len = usize::from((vf1 & 0x00FF).count_ones() as u16) * 2;
    let vr2_len = usize::from((vf2 & 0x00FF).count_ones() as u16) * 2;
    let xadv_off = usize::from((vf1 & 0x0003).count_ones() as u16) * 2;

    match format {
        1 => {
            let cov_idx = coverage_index(sub.get(cov_off..)?, prev)?;
            let pair_set_count = usize::from(read_be_u16(sub, 8)?);
            if cov_idx >= pair_set_count {
                return None;
            }
            let pset_off = usize::from(read_be_u16(sub, 10 + cov_idx * 2)?);
            let pset = sub.get(pset_off..)?;
            let pv_count = usize::from(read_be_u16(pset, 0)?);
            let stride = 2 + vr1_len + vr2_len;
            let mut lo = 0usize;
            let mut hi = pv_count;
            while lo < hi {
                let mid = lo + (hi - lo) / 2;
                let rec = 2 + mid * stride;
                let second = read_be_u16(pset, rec)?;
                match second.cmp(&curr) {
                    std::cmp::Ordering::Less => lo = mid + 1,
                    std::cmp::Ordering::Greater => hi = mid,
                    std::cmp::Ordering::Equal => return read_be_i16(pset, rec + 2 + xadv_off),
                }
            }
            None
        }
        2 => {
            coverage_index(sub.get(cov_off..)?, prev)?;
            let cd1_off = usize::from(read_be_u16(sub, 8)?);
            let cd2_off = usize::from(read_be_u16(sub, 10)?);
            let c1_count = read_be_u16(sub, 12)?;
            let c2_count = read_be_u16(sub, 14)?;
            let c1 = class_def_get(sub.get(cd1_off..)?, prev);
            let c2 = class_def_get(sub.get(cd2_off..)?, curr);
            if c1 >= c1_count || c2 >= c2_count {
                return None;
            }
            let rec_len = vr1_len + vr2_len;
            let rec = 16 + (usize::from(c1) * usize::from(c2_count) + usize::from(c2)) * rec_len;
            read_be_i16(sub, rec + xadv_off)
        }
        _ => None,
    }
}

fn gpos_kern(face: &Face<'_>, prev: GlyphId, curr: GlyphId) -> Option<i16> {
    let gpos = face.raw_face().table(Tag::from_bytes(b"GPOS"))?;
    let feat_off = usize::from(read_be_u16(gpos, 6)?);
    let lookup_off = usize::from(read_be_u16(gpos, 8)?);
    let feat_list = gpos.get(feat_off..)?;
    let lookup_list = gpos.get(lookup_off..)?;

    let feat_count = usize::from(read_be_u16(feat_list, 0)?);
    let lookup_count = usize::from(read_be_u16(lookup_list, 0)?);
    let mut kern_lookups: Vec<u16> = Vec::new();
    for i in 0..feat_count {
        let rec = 2 + i * 6;
        let tag = feat_list.get(rec..rec + 4)?;
        if tag == b"kern" {
            let f_off = usize::from(read_be_u16(feat_list, rec + 4)?);
            let feat = feat_list.get(f_off..)?;
            let l_cnt = usize::from(read_be_u16(feat, 2)?);
            for j in 0..l_cnt {
                let li = read_be_u16(feat, 4 + j * 2)?;
                if usize::from(li) < lookup_count && !kern_lookups.contains(&li) {
                    kern_lookups.push(li);
                    if kern_lookups.len() >= 64 {
                        break;
                    }
                }
            }
        }
    }
    if kern_lookups.is_empty() {
        return None;
    }
    kern_lookups.sort_unstable();

    for li in kern_lookups {
        let l_off = usize::from(read_be_u16(lookup_list, 2 + usize::from(li) * 2)?);
        let lookup = lookup_list.get(l_off..)?;
        let l_type = read_be_u16(lookup, 0)?;
        if l_type != 2 && l_type != 9 {
            continue;
        }
        let sub_count = usize::from(read_be_u16(lookup, 4)?);
        for s in 0..sub_count {
            let sub_off = usize::from(read_be_u16(lookup, 6 + s * 2)?);
            let mut sub = lookup.get(sub_off..)?;
            if l_type == 9 {
                let ext_fmt = read_be_u16(sub, 0)?;
                let ext_type = read_be_u16(sub, 2)?;
                if ext_fmt != 1 || ext_type != 2 {
                    continue;
                }
                let ext_off = usize::try_from(read_be_u32(sub, 4)?).ok()?;
                sub = sub.get(ext_off..)?;
            }
            if let Some(val) = pair_pos_x_advance(sub, prev.0, curr.0) {
                return Some(val);
            }
        }
    }
    None
}

fn glyph_pair_kerning(face: &Face<'_>, prev: GlyphId, curr: GlyphId) -> f32 {
    if let Some(k) = gpos_kern(face, prev, curr) {
        return f32::from(k);
    }
    if let Some(kern) = face.tables().kern {
        let mut total = 0_i32;
        for sub in kern.subtables {
            if sub.horizontal
                && !sub.variable
                && !sub.has_cross_stream
                && let Some(k) = sub.glyphs_kerning(prev, curr)
            {
                total += i32::from(k);
            }
        }
        return total as f32;
    }
    0.0
}

fn parse_target_weight(want_bold: bool, font_weight: Option<&str>) -> u16 {
    if want_bold {
        return 700;
    }
    let Some(raw) = font_weight.map(str::trim).filter(|s| !s.is_empty()) else {
        return 400;
    };
    if raw.eq_ignore_ascii_case("bold") || raw.eq_ignore_ascii_case("bolder") {
        700
    } else if raw.eq_ignore_ascii_case("lighter") {
        300
    } else if raw.eq_ignore_ascii_case("normal") {
        400
    } else if let Ok(n) = raw.parse::<u16>() {
        n.clamp(100, 1000)
    } else {
        400
    }
}

fn parse_target_italic(want_italic: bool, font_style: Option<&str>) -> bool {
    want_italic
        || font_style.is_some_and(|s| {
            let t = s.trim();
            t.eq_ignore_ascii_case("italic") || t.eq_ignore_ascii_case("oblique")
        })
}

fn select_primary_face_idx(
    reg: &FontRegistry,
    family_spec: &str,
    italic: bool,
    weight: u16,
) -> usize {
    let best_for_family = |family: &str| -> Option<usize> {
        reg.faces
            .iter()
            .enumerate()
            .filter(|(_, rf)| rf.families.iter().any(|f| f.eq_ignore_ascii_case(family)))
            .min_by_key(|(idx, rf)| {
                (
                    rf.is_italic != italic,
                    rf.weight.abs_diff(weight),
                    rf.width.abs_diff(5),
                    std::cmp::Reverse(*idx),
                )
            })
            .map(|(idx, _)| idx)
    };

    for raw in family_spec.split(',') {
        let name = raw.trim().trim_matches(|c| c == '"' || c == '\'').trim();
        if !name.is_empty()
            && let Some(idx) = best_for_family(name)
        {
            return idx;
        }
    }
    best_for_family(DEFAULT_FONT_FAMILY).unwrap_or(0)
}

fn ensure_parsed_face<'s, 'd>(
    reg: &'d FontRegistry,
    slots: &'s mut [Option<Face<'d>>],
    idx: usize,
) -> Option<&'s Face<'d>> {
    if slots[idx].is_none() {
        let rf = &reg.faces[idx];
        slots[idx] = Face::parse((*rf.face.data).as_ref(), rf.face.index).ok();
    }
    slots[idx].as_ref()
}

fn lookup_char_glyph<'a>(
    reg: &'a FontRegistry,
    parsed_faces: &mut [Option<Face<'a>>],
    primary_idx: usize,
    italic: bool,
    weight: u16,
    c: char,
) -> Option<(usize, GlyphId)> {
    if let Some(face) = ensure_parsed_face(reg, parsed_faces, primary_idx)
        && let Some(gid) = face.glyph_index(c).or_else(|| symbol_glyph(face, c))
    {
        return Some((primary_idx, gid));
    }

    let mut candidates: Vec<usize> = (0..reg.faces.len())
        .filter(|&idx| idx != primary_idx)
        .collect();
    candidates.sort_by_key(|&idx| {
        let rf = &reg.faces[idx];
        (
            rf.is_italic != italic,
            rf.weight.abs_diff(weight),
            std::cmp::Reverse(idx),
        )
    });
    for idx in candidates {
        if let Some(face) = ensure_parsed_face(reg, parsed_faces, idx)
            && let Some(gid) = face.glyph_index(c).or_else(|| symbol_glyph(face, c))
        {
            return Some((idx, gid));
        }
    }
    Some((primary_idx, GlyphId(0)))
}

fn alignment_baseline_shift(face: &Face<'_>, font_size: f32, baseline: Option<&str>) -> f32 {
    let Some(name) = baseline.map(str::trim).filter(|s| !s.is_empty()) else {
        return 0.0;
    };
    let upem = f32::from(face.units_per_em().max(1));
    let scale = font_size / upem;
    let ascent = f32::from(face.ascender()) * scale;
    let descent = f32::from(face.descender()) * scale;
    let x_height_units = face
        .x_height()
        .filter(|&x| x > 0)
        .map(f32::from)
        .unwrap_or_else(|| {
            ((f32::from(face.ascender()) - f32::from(face.descender())) * 0.45).round()
        });
    let x_height = x_height_units * scale;

    if name.eq_ignore_ascii_case("before-edge") || name.eq_ignore_ascii_case("text-before-edge") {
        ascent
    } else if name.eq_ignore_ascii_case("middle") {
        x_height * 0.5
    } else if name.eq_ignore_ascii_case("central") {
        0.5 * (ascent + descent)
    } else if name.eq_ignore_ascii_case("after-edge")
        || name.eq_ignore_ascii_case("text-after-edge")
        || name.eq_ignore_ascii_case("ideographic")
    {
        descent
    } else if name.eq_ignore_ascii_case("hanging") {
        ascent * 0.8
    } else if name.eq_ignore_ascii_case("mathematical") {
        ascent * 0.5
    } else {
        0.0
    }
}

fn push_path_num(out: &mut String, v: f32) {
    if !v.is_finite() || v.abs() > 1e14 {
        out.push('0');
        return;
    }
    let scaled = ((v as f64) * 100.0).round_ties_even() as i64;
    if scaled == 0 {
        out.push('0');
        return;
    }
    let mag = scaled.unsigned_abs();
    let int_part = mag / 100;
    let frac = (mag % 100) as u8;
    if scaled < 0 {
        out.push('-');
    }
    if int_part > 0 {
        let mut buf = [0_u8; 20];
        let mut pos = buf.len();
        let mut n = int_part;
        while n > 0 {
            pos -= 1;
            buf[pos] = b'0' + (n % 10) as u8;
            n /= 10;
        }
        out.push_str(std::str::from_utf8(&buf[pos..]).unwrap_or("0"));
    }
    if frac > 0 {
        out.push('.');
        let d1 = frac / 10;
        let d2 = frac % 10;
        out.push((b'0' + d1) as char);
        if d2 != 0 {
            out.push((b'0' + d2) as char);
        }
    }
}

struct SvgOutlineBuilder<'a> {
    out: &'a mut String,
    origin_x: f32,
    baseline_y: f32,
    scale: f32,
    transform: Option<[f32; 6]>,
    pending_sep: bool,
}

impl SvgOutlineBuilder<'_> {
    #[inline]
    fn map_point(&self, gx: f32, gy: f32) -> (f32, f32) {
        let px = self.origin_x + gx * self.scale;
        let py = self.baseline_y - gy * self.scale;
        if let Some([a, b, c, d, e, f]) = self.transform {
            (a * px + c * py + e, b * px + d * py + f)
        } else {
            (px, py)
        }
    }

    #[inline]
    fn push_xy(&mut self, gx: f32, gy: f32) {
        if self.pending_sep {
            self.out.push(' ');
        }
        let (x, y) = self.map_point(gx, gy);
        push_path_num(self.out, x);
        self.out.push(' ');
        push_path_num(self.out, y);
        self.pending_sep = true;
    }
}

impl OutlineBuilder for SvgOutlineBuilder<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.out.push('M');
        self.pending_sep = false;
        self.push_xy(x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.out.push('L');
        self.pending_sep = false;
        self.push_xy(x, y);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.out.push('Q');
        self.pending_sep = false;
        self.push_xy(x1, y1);
        self.push_xy(x, y);
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.out.push('C');
        self.pending_sep = false;
        self.push_xy(x1, y1);
        self.push_xy(x2, y2);
        self.push_xy(x, y);
    }

    fn close(&mut self) {
        self.out.push('Z');
        self.pending_sep = false;
    }
}

pub(crate) struct TextPathRun<'a> {
    pub(crate) text: &'a str,
    pub(crate) bold: bool,
    pub(crate) italic: bool,
}

pub(crate) struct TextPathSpec<'a> {
    pub(crate) font_family: Option<&'a str>,
    pub(crate) font_size: Option<f32>,
    pub(crate) font_weight: Option<&'a str>,
    pub(crate) font_style: Option<&'a str>,
    pub(crate) x: Option<f32>,
    pub(crate) y: Option<f32>,
    pub(crate) dx: Option<f32>,
    pub(crate) dy: Option<f32>,
    pub(crate) line_height: Option<f32>,
    pub(crate) dominant_baseline: Option<&'a str>,
    pub(crate) alignment_baseline: Option<&'a str>,
    pub(crate) text_anchor: Option<&'a str>,
    pub(crate) text: &'a str,
    pub(crate) runs: &'a [TextPathRun<'a>],
}

/// Parses simple SVG transform lists (`translate`, `rotate`, `scale`) into a
/// column-major 2x3 affine matrix `[a, b, c, d, e, f]`.
fn parse_svg_transform(raw: &str) -> Option<[f32; 6]> {
    #[inline]
    fn mul(m1: [f32; 6], m2: [f32; 6]) -> [f32; 6] {
        [
            m1[0] * m2[0] + m1[2] * m2[1],
            m1[1] * m2[0] + m1[3] * m2[1],
            m1[0] * m2[2] + m1[2] * m2[3],
            m1[1] * m2[2] + m1[3] * m2[3],
            m1[0] * m2[4] + m1[2] * m2[5] + m1[4],
            m1[1] * m2[4] + m1[3] * m2[5] + m1[5],
        ]
    }
    let mut acc = [1.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0];
    let mut rest = raw.trim();
    if rest.is_empty() {
        return None;
    }
    let mut any = false;
    while !rest.is_empty() {
        let open = rest.find('(')?;
        let close = rest[open..].find(')')? + open;
        let name = rest[..open].trim();
        let args: Vec<f32> = rest[open + 1..close]
            .split(|c: char| c == ',' || c.is_ascii_whitespace())
            .filter(|s| !s.is_empty())
            .map(|s| s.parse::<f32>().ok())
            .collect::<Option<Vec<_>>>()?;
        let mat = match name {
            "translate" => {
                let tx = *args.first()?;
                let ty = args.get(1).copied().unwrap_or(0.0);
                [1.0, 0.0, 0.0, 1.0, tx, ty]
            }
            "rotate" => {
                let rad = (*args.first()?).to_radians();
                let (s, c) = (rad.sin(), rad.cos());
                if args.len() >= 3 {
                    let (cx, cy) = (args[1], args[2]);
                    let r = [c, s, -s, c, 0.0, 0.0];
                    mul(
                        [1.0, 0.0, 0.0, 1.0, cx, cy],
                        mul(r, [1.0, 0.0, 0.0, 1.0, -cx, -cy]),
                    )
                } else {
                    [c, s, -s, c, 0.0, 0.0]
                }
            }
            "scale" => {
                let sx = *args.first()?;
                let sy = args.get(1).copied().unwrap_or(sx);
                [sx, 0.0, 0.0, sy, 0.0, 0.0]
            }
            _ => return None,
        };
        acc = mul(acc, mat);
        any = true;
        rest = rest[close + 1..].trim_start();
    }
    any.then_some(acc)
}

/// Converts a text element specification into merged SVG `<path d="...">` data
/// matching `usvg 0.50` baseline alignment, pair kerning, `text-anchor`,
/// bold/italic selection, multi-line stepping, and registered CJK glyph fallback,
/// optionally baking an SVG `transform` attribute directly into emitted
/// outline coordinates.
pub(crate) fn text_to_svg_path_transformed(
    spec: &TextPathSpec<'_>,
    transform: Option<&str>,
) -> String {
    let parsed_transform = transform.and_then(parse_svg_transform);
    let font_size = spec.font_size.unwrap_or(14.0);
    if !font_size.is_finite() || font_size <= 0.0 {
        return String::new();
    }
    let Ok(cell) = global_fonts() else {
        return String::new();
    };
    let reg = cell.load();
    if reg.faces.is_empty() {
        return String::new();
    }

    let family_spec = spec
        .font_family
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_FONT_FAMILY);
    let base_weight = parse_target_weight(false, spec.font_weight);
    let base_italic = parse_target_italic(false, spec.font_style);
    let base_primary_idx = select_primary_face_idx(&reg, family_spec, base_italic, base_weight);

    let mut parsed_faces: Vec<Option<Face<'_>>> = vec![None; reg.faces.len()];
    if parsed_faces[base_primary_idx].is_none() {
        let rf = &reg.faces[base_primary_idx];
        parsed_faces[base_primary_idx] = Face::parse((*rf.face.data).as_ref(), rf.face.index).ok();
    }
    let Some(base_face) = parsed_faces[base_primary_idx].as_ref() else {
        return String::new();
    };

    let eff_baseline = spec
        .alignment_baseline
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("auto"))
        .or(spec.dominant_baseline);
    let baseline_shift = alignment_baseline_shift(base_face, font_size, eff_baseline);
    let base_upem = f32::from(base_face.units_per_em().max(1));
    let base_new_line = f32::from(base_face.ascender()) - f32::from(base_face.descender())
        + f32::from(base_face.line_gap());
    let line_step = spec
        .line_height
        .filter(|&lh| lh.is_finite() && lh > 0.0)
        .unwrap_or_else(|| {
            (base_new_line * (font_size / base_upem))
                .ceil()
                .max(font_size)
        });

    let base_x = spec.x.unwrap_or(0.0) + spec.dx.unwrap_or(0.0);
    let base_y = spec.y.unwrap_or(0.0) + spec.dy.unwrap_or(0.0) + baseline_shift;
    if !base_x.is_finite() || !base_y.is_finite() {
        return String::new();
    }

    struct StyledGlyph {
        face_idx: usize,
        gid: GlyphId,
        kern: f32,
        advance: f32,
    }
    let mut lines: Vec<Vec<StyledGlyph>> = vec![Vec::new()];

    let fallback_runs = [TextPathRun {
        text: spec.text,
        bold: false,
        italic: false,
    }];
    let active_runs: &[TextPathRun<'_>] = if spec.runs.is_empty() {
        &fallback_runs
    } else {
        spec.runs
    };

    let mut prev_face_and_glyph: Option<(usize, GlyphId)> = None;
    for run in active_runs {
        if run.text.is_empty() {
            continue;
        }
        let weight = if run.bold { 700 } else { base_weight };
        let italic = run.italic || base_italic;
        let run_primary_idx = if weight == base_weight && italic == base_italic {
            base_primary_idx
        } else {
            select_primary_face_idx(&reg, family_spec, italic, weight)
        };

        for ch in run.text.chars() {
            if ch == '\r' {
                continue;
            }
            if ch == '\n' {
                lines.push(Vec::new());
                prev_face_and_glyph = None;
                continue;
            }
            if matches!(ch, '\0'..='\x1F' | '\x7F') {
                continue;
            }
            let Some((face_idx, gid)) =
                lookup_char_glyph(&reg, &mut parsed_faces, run_primary_idx, italic, weight, ch)
            else {
                continue;
            };
            let Some(face) = parsed_faces[face_idx].as_ref() else {
                continue;
            };
            let scale = font_size / f32::from(face.units_per_em().max(1));
            let kern = if let Some((p_face, p_gid)) = prev_face_and_glyph
                && p_face == face_idx
            {
                glyph_pair_kerning(face, p_gid, gid) * scale
            } else {
                0.0
            };
            let adv = face.glyph_hor_advance(gid).map(f32::from).unwrap_or(0.0) * scale;
            lines.last_mut().unwrap().push(StyledGlyph {
                face_idx,
                gid,
                kern,
                advance: adv,
            });
            prev_face_and_glyph = Some((face_idx, gid));
        }
    }

    let anchor = spec.text_anchor.map(str::trim).unwrap_or("start");
    let mut path_d = String::new();
    for (line_idx, line) in lines.iter().enumerate() {
        if line.is_empty() {
            continue;
        }
        let total_advance: f32 = line.iter().map(|g| g.kern + g.advance).sum();
        let start_x = if anchor.eq_ignore_ascii_case("middle") {
            base_x - 0.5 * total_advance
        } else if anchor.eq_ignore_ascii_case("end") {
            base_x - total_advance
        } else {
            base_x
        };
        let baseline_y = base_y + line_idx as f32 * line_step;
        let mut pen_x = start_x;
        for g in line {
            pen_x += g.kern;
            if let Some(face) = parsed_faces[g.face_idx].as_ref() {
                let scale = font_size / f32::from(face.units_per_em().max(1));
                let mut builder = SvgOutlineBuilder {
                    out: &mut path_d,
                    origin_x: pen_x,
                    baseline_y,
                    scale,
                    transform: parsed_transform,
                    pending_sep: false,
                };
                let _ = face.outline_glyph(g.gid, &mut builder);
            }
            pen_x += g.advance;
        }
    }
    path_d
}
