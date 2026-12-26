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

use serde::{Deserialize, Serialize};

/// An RGBA color. Parses from hex strings (`"#345"`, `"#3456"`, `"#ffcc00"`,
/// `"#ffcc0080"`), CSS `rgb()` / `rgba()` functions and `"transparent"` via
/// [`Color::parse`], and converts from `(r, g, b)` / `(r, g, b, a)` tuples.
///
/// Serializes as a hex string (`"#RRGGBB"`, or `"#RRGGBBAA"` when not fully
/// opaque) and deserializes from any string [`Color::parse`] accepts, or from
/// the `{r, g, b, a}` object of earlier versions.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Color {
    /// Red channel.
    pub r: u8,
    /// Green channel.
    pub g: u8,
    /// Blue channel.
    pub b: u8,
    /// Alpha channel; 0 is transparent, 255 is opaque.
    pub a: u8,
}

const HEX_UPPER: &[u8; 16] = b"0123456789ABCDEF";

impl Color {
    /// Writes `#RRGGBB` into a 7-byte stack buffer.
    pub(crate) fn hex_bytes(&self) -> [u8; 7] {
        [
            b'#',
            HEX_UPPER[(self.r >> 4) as usize],
            HEX_UPPER[(self.r & 0x0F) as usize],
            HEX_UPPER[(self.g >> 4) as usize],
            HEX_UPPER[(self.g & 0x0F) as usize],
            HEX_UPPER[(self.b >> 4) as usize],
            HEX_UPPER[(self.b & 0x0F) as usize],
        ]
    }
    /// Writes `#RGB` (when each channel's nibbles match) or `#RRGGBB` into a
    /// 7-byte stack buffer and returns `(buf, len)`.
    #[inline]
    pub(crate) fn hex_compact_bytes(&self) -> ([u8; 7], usize) {
        if (((self.r ^ (self.r >> 4)) | (self.g ^ (self.g >> 4)) | (self.b ^ (self.b >> 4))) & 0x0F)
            == 0
        {
            (
                [
                    b'#',
                    HEX_UPPER[(self.r & 0x0F) as usize],
                    HEX_UPPER[(self.g & 0x0F) as usize],
                    HEX_UPPER[(self.b & 0x0F) as usize],
                    0,
                    0,
                    0,
                ],
                4,
            )
        } else {
            (self.hex_bytes(), 7)
        }
    }
    /// Appends `#RRGGBB` directly to `out` without allocating.
    pub(crate) fn write_hex(&self, out: &mut String) {
        let bytes = self.hex_bytes();
        if let Ok(s) = std::str::from_utf8(&bytes) {
            out.push_str(s);
        }
    }
    /// Formats alpha `0..=255` as a compact SVG opacity attribute value into
    /// `buf` (`""` for 255, `"0"` for 0, else `.d` / `.dd` without leading `0`).
    pub(crate) fn alpha_opacity_str(a: u8, buf: &mut [u8; 4]) -> &str {
        if a == 255 {
            return "";
        }
        if a == 0 {
            return "0";
        }
        let pct = ((a as u16) * 100 + 127) / 255;
        if pct == 0 {
            return "0";
        }
        if pct == 100 {
            return "1";
        }
        let d1 = (pct / 10) as u8;
        let d2 = (pct % 10) as u8;
        buf[0] = b'.';
        buf[1] = b'0' + d1;
        if d2 == 0 {
            return std::str::from_utf8(&buf[..2]).unwrap_or("");
        }
        buf[2] = b'0' + d2;
        std::str::from_utf8(&buf[..3]).unwrap_or("")
    }
    /// Converts color to hex format.
    pub fn hex(&self) -> String {
        let mut out = String::with_capacity(7);
        self.write_hex(&mut out);
        out
    }
    /// Converts color to rgba format.
    pub fn rgba(&self) -> String {
        let fa = (self.a as f32) / 255.0;
        format!("rgba({},{},{},{:.1})", self.r, self.g, self.b, fa)
    }
    /// Gets opacity value of color.
    pub fn opacity(&self) -> f32 {
        let a = self.a as f32;
        a / 255.0
    }
    /// Returns true if color is zero.
    pub fn is_zero(&self) -> bool {
        self.r == 0 && self.g == 0 && self.b == 0 && self.a == 0
    }
    /// Returns true if color is transparent.
    pub fn is_transparent(&self) -> bool {
        self.a == 0
    }
    /// Returns true if color is not transparent.
    pub fn is_nontransparent(&self) -> bool {
        self.a == 255
    }
    /// Returns white color.
    pub fn white() -> Color {
        (255, 255, 255).into()
    }
    /// Returns black color.
    pub fn black() -> Color {
        (0, 0, 0).into()
    }
    /// Returns a fully transparent color.
    pub fn transparent() -> Color {
        (0, 0, 0, 0).into()
    }
    /// Sets color with new alpha.
    pub fn with_alpha(&self, a: u8) -> Color {
        let mut c = *self;
        c.a = a;
        c
    }
    /// Returns ture if the color is light.
    pub fn is_light(&self) -> bool {
        let mut r = self.r as f64;
        let mut g = self.g as f64;
        let mut b = self.b as f64;
        r = r * r * 0.299;
        g = g * g * 0.587;
        b = b * b * 0.114;
        (r + g + b).sqrt() > 127.5
    }
}

/// Linearly blends two colors by `t` (`0.0` = `a`, `1.0` = `b`).
#[allow(dead_code)]
pub(crate) fn mix_color(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    let mix = |ca: u8, cb: u8| -> u8 { (ca as f32 + (cb as f32 - ca as f32) * t).round() as u8 };
    Color {
        r: mix(a.r, b.r),
        g: mix(a.g, b.g),
        b: mix(a.b, b.b),
        a: mix(a.a, b.a),
    }
}

/// Alpha-composites `fg` over `bg` using source-over blending.
#[allow(dead_code)]
pub(crate) fn composite_over(bg: Color, fg: Color) -> Color {
    if fg.is_transparent() {
        return bg;
    }
    if fg.a == 255 || bg.is_transparent() {
        return fg.with_alpha(255);
    }
    mix_color(bg.with_alpha(255), fg.with_alpha(255), fg.a as f32 / 255.0)
}

#[allow(dead_code)]
fn srgb_channel(c: u8) -> f32 {
    let s = c as f32 / 255.0;
    if s <= 0.03928 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

#[allow(dead_code)]
fn relative_luminance(c: Color) -> f32 {
    0.2126 * srgb_channel(c.r) + 0.7152 * srgb_channel(c.g) + 0.0722 * srgb_channel(c.b)
}

/// WCAG contrast ratio between two opaque colors.
#[allow(dead_code)]
pub(crate) fn contrast_ratio(a: Color, b: Color) -> f32 {
    let l1 = relative_luminance(a);
    let l2 = relative_luminance(b);
    (l1.max(l2) + 0.05) / (l1.min(l2) + 0.05)
}

/// Returns `preferred` when it achieves >= 3.5 contrast against `bg`, otherwise
/// picks a crisp dark or white ink color.
#[allow(dead_code)]
pub(crate) fn ensure_readable_text(bg: Color, preferred: Color) -> Color {
    if bg.is_transparent() {
        return preferred;
    }
    let eff_bg = bg.with_alpha(255);
    if contrast_ratio(eff_bg, preferred.with_alpha(255)) >= 3.5 {
        return preferred;
    }
    let dark: Color = (31, 35, 40).into();
    let light: Color = (255, 255, 255).into();
    if contrast_ratio(eff_bg, light) >= contrast_ratio(eff_bg, dark) {
        light
    } else {
        dark
    }
}

/// Parses CSS hex / `rgb()` / `rgba()`, `"none"` / `"transparent"`, or a
/// CSS / X11 named color (including `gray0..100` / `grey0..100`).
#[allow(dead_code)]
pub(crate) fn parse_css_color(raw: &str) -> Option<Color> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.eq_ignore_ascii_case("none") || trimmed.eq_ignore_ascii_case("transparent") {
        return Some(Color::transparent());
    }
    let lowered_fn;
    let candidate = if trimmed
        .get(..4)
        .is_some_and(|p| p.eq_ignore_ascii_case("rgb("))
        || trimmed
            .get(..5)
            .is_some_and(|p| p.eq_ignore_ascii_case("rgba("))
    {
        lowered_fn = trimmed.to_ascii_lowercase();
        lowered_fn.as_str()
    } else {
        trimmed
    };
    if let Some(c) = Color::parse(candidate) {
        return Some(c);
    }
    named_css_color(trimmed)
}

/// Parses a standard CSS / X11 named color (and `gray0`..`gray100`).
#[allow(dead_code)]
pub(crate) fn named_css_color(name: &str) -> Option<Color> {
    let lower = name.to_ascii_lowercase();
    if let Some(rest) = lower
        .strip_prefix("gray")
        .or_else(|| lower.strip_prefix("grey"))
        && !rest.is_empty()
        && let Ok(pct) = rest.parse::<u8>()
        && pct <= 100
    {
        let v = ((pct as f32 / 100.0) * 255.0).round() as u8;
        return Some((v, v, v).into());
    }
    let rgb = match lower.as_str() {
        "aliceblue" => (240, 248, 255),
        "antiquewhite" => (250, 235, 215),
        "aqua" | "cyan" => (0, 255, 255),
        "aquamarine" => (127, 255, 212),
        "azure" => (240, 255, 255),
        "beige" => (245, 245, 220),
        "bisque" => (255, 228, 196),
        "black" => (0, 0, 0),
        "blanchedalmond" => (255, 235, 205),
        "blue" => (0, 0, 255),
        "blueviolet" => (138, 43, 226),
        "brown" => (165, 42, 42),
        "burlywood" => (222, 184, 135),
        "cadetblue" => (95, 158, 160),
        "chartreuse" => (127, 255, 0),
        "chocolate" => (210, 105, 30),
        "coral" => (255, 127, 80),
        "cornflowerblue" => (100, 149, 237),
        "cornsilk" => (255, 248, 220),
        "crimson" => (220, 20, 60),
        "darkblue" => (0, 0, 139),
        "darkcyan" => (0, 139, 139),
        "darkgoldenrod" => (184, 134, 11),
        "darkgray" | "darkgrey" => (169, 169, 169),
        "darkgreen" => (0, 100, 0),
        "darkkhaki" => (189, 183, 107),
        "darkmagenta" => (139, 0, 139),
        "darkolivegreen" => (85, 107, 47),
        "darkorange" => (255, 140, 0),
        "darkorchid" => (153, 50, 204),
        "darkred" => (139, 0, 0),
        "darksalmon" => (233, 150, 122),
        "darkseagreen" => (143, 188, 143),
        "darkslateblue" => (72, 61, 139),
        "darkslategray" | "darkslategrey" => (47, 79, 79),
        "darkturquoise" => (0, 206, 209),
        "darkviolet" => (148, 0, 211),
        "deeppink" => (255, 20, 147),
        "deepskyblue" => (0, 191, 255),
        "dimgray" | "dimgrey" => (105, 105, 105),
        "dodgerblue" => (30, 144, 255),
        "firebrick" => (178, 34, 34),
        "floralwhite" => (255, 250, 240),
        "forestgreen" => (34, 139, 34),
        "fuchsia" | "magenta" => (255, 0, 255),
        "gainsboro" => (220, 220, 220),
        "ghostwhite" => (248, 248, 255),
        "gold" => (255, 215, 0),
        "goldenrod" => (218, 165, 32),
        "gray" | "grey" => (128, 128, 128),
        "green" => (0, 128, 0),
        "greenyellow" => (173, 255, 47),
        "honeydew" => (240, 255, 240),
        "hotpink" => (255, 105, 180),
        "indianred" => (205, 92, 92),
        "indigo" => (75, 0, 130),
        "ivory" => (255, 255, 240),
        "khaki" => (240, 230, 140),
        "lavender" => (230, 230, 250),
        "lavenderblush" => (255, 240, 245),
        "lawngreen" => (124, 252, 0),
        "lemonchiffon" => (255, 250, 205),
        "lightblue" => (173, 216, 230),
        "lightcoral" => (240, 128, 128),
        "lightcyan" => (224, 255, 255),
        "lightgoldenrodyellow" => (250, 250, 210),
        "lightgray" | "lightgrey" => (211, 211, 211),
        "lightgreen" => (144, 238, 144),
        "lightpink" => (255, 182, 193),
        "lightsalmon" => (255, 160, 122),
        "lightseagreen" => (32, 178, 170),
        "lightskyblue" => (135, 206, 250),
        "lightslategray" | "lightslategrey" => (119, 136, 153),
        "lightsteelblue" => (176, 196, 222),
        "lightyellow" => (255, 255, 224),
        "lime" => (0, 255, 0),
        "limegreen" => (50, 205, 50),
        "linen" => (250, 240, 230),
        "maroon" => (128, 0, 0),
        "mediumaquamarine" => (102, 205, 170),
        "mediumblue" => (0, 0, 205),
        "mediumorchid" => (186, 85, 211),
        "mediumpurple" => (147, 112, 219),
        "mediumseagreen" => (60, 179, 113),
        "mediumslateblue" => (123, 104, 238),
        "mediumspringgreen" => (0, 250, 154),
        "mediumturquoise" => (72, 209, 204),
        "mediumvioletred" => (199, 21, 133),
        "midnightblue" => (25, 25, 112),
        "mintcream" => (245, 255, 250),
        "mistyrose" => (255, 228, 225),
        "moccasin" => (255, 228, 181),
        "navajowhite" => (255, 222, 173),
        "navy" => (0, 0, 128),
        "oldlace" => (253, 245, 230),
        "olive" => (128, 128, 0),
        "olivedrab" => (107, 142, 35),
        "orange" => (255, 165, 0),
        "orangered" => (255, 69, 0),
        "orchid" => (218, 112, 214),
        "palegoldenrod" => (238, 232, 170),
        "palegreen" => (152, 251, 152),
        "paleturquoise" => (175, 238, 238),
        "palevioletred" => (219, 112, 147),
        "papayawhip" => (255, 239, 213),
        "peachpuff" => (255, 218, 185),
        "peru" => (205, 133, 63),
        "pink" => (255, 192, 203),
        "plum" => (221, 160, 221),
        "powderblue" => (176, 224, 230),
        "purple" => (128, 0, 128),
        "rebeccapurple" => (102, 51, 153),
        "red" => (255, 0, 0),
        "rosybrown" => (188, 143, 143),
        "royalblue" => (65, 105, 225),
        "saddlebrown" => (139, 69, 19),
        "salmon" => (250, 128, 114),
        "sandybrown" => (244, 164, 96),
        "seagreen" => (46, 139, 87),
        "seashell" => (255, 245, 238),
        "sienna" => (160, 82, 45),
        "silver" => (192, 192, 192),
        "skyblue" => (135, 206, 235),
        "slateblue" => (106, 90, 205),
        "slategray" | "slategrey" => (112, 128, 144),
        "snow" => (255, 250, 250),
        "springgreen" => (0, 255, 127),
        "steelblue" => (70, 130, 180),
        "tan" => (210, 180, 140),
        "teal" => (0, 128, 128),
        "thistle" => (216, 191, 216),
        "tomato" => (255, 99, 71),
        "turquoise" => (64, 224, 208),
        "violet" => (238, 130, 238),
        "wheat" => (245, 222, 179),
        "white" => (255, 255, 255),
        "whitesmoke" => (245, 245, 245),
        "yellow" => (255, 255, 0),
        "yellowgreen" => (154, 205, 50),
        _ => return None,
    };
    Some(rgb.into())
}

impl From<(u8, u8, u8)> for Color {
    fn from(values: (u8, u8, u8)) -> Self {
        Color {
            r: values.0,
            g: values.1,
            b: values.2,
            a: 255,
        }
    }
}
impl From<(u8, u8, u8, u8)> for Color {
    fn from(values: (u8, u8, u8, u8)) -> Self {
        Color {
            r: values.0,
            g: values.1,
            b: values.2,
            a: values.3,
        }
    }
}

fn parse_hex(hex: &str) -> Option<u8> {
    u8::from_str_radix(hex, 16).ok()
}

/// Parses a CSS `rgb(r, g, b)` / `rgba(r, g, b, a)` body. Channels are
/// `0..=255`; alpha is `0..=1` (or a percentage) as in CSS.
fn parse_rgb_function(body: &str, with_alpha: bool) -> Option<Color> {
    let body = body.strip_suffix(')')?;
    let parts: Vec<&str> = body.split(',').map(str::trim).collect();
    if parts.len() != if with_alpha { 4 } else { 3 } {
        return None;
    }
    let channel = |s: &str| -> Option<u8> {
        let v: f32 = s.parse().ok()?;
        if (0.0..=255.0).contains(&v) {
            Some(v.round() as u8)
        } else {
            None
        }
    };
    let a = if with_alpha {
        let s = parts[3];
        let v: f32 = if let Some(pct) = s.strip_suffix('%') {
            pct.trim().parse::<f32>().ok()? / 100.0
        } else {
            s.parse().ok()?
        };
        if !(0.0..=1.0).contains(&v) {
            return None;
        }
        (v * 255.0).round() as u8
    } else {
        255
    };
    Some(Color {
        r: channel(parts[0])?,
        g: channel(parts[1])?,
        b: channel(parts[2])?,
        a,
    })
}

impl Color {
    /// Parses a color string: `#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`,
    /// `rgb(r, g, b)`, `rgba(r, g, b, a)` or `transparent`. Returns `None`
    /// for anything else, so callers can report the bad value instead of
    /// silently drawing with a wrong color.
    pub fn parse(value: &str) -> Option<Color> {
        let value = value.trim();
        if value.eq_ignore_ascii_case("transparent") {
            return Some(Color::transparent());
        }
        if let Some(body) = value.strip_prefix("rgba(") {
            return parse_rgb_function(body, true);
        }
        if let Some(body) = value.strip_prefix("rgb(") {
            return parse_rgb_function(body, false);
        }
        let hex = value.strip_prefix('#')?;
        if !hex.is_ascii() {
            return None;
        }
        match hex.len() {
            // Shorthand "#abc" / "#abcd": each digit doubles ("a" → 0xaa).
            3 | 4 => {
                let digit = |i: usize| parse_hex(&hex[i..i + 1]).map(|d| d * 17);
                Some(Color {
                    r: digit(0)?,
                    g: digit(1)?,
                    b: digit(2)?,
                    a: if hex.len() == 4 { digit(3)? } else { 255 },
                })
            }
            6 | 8 => Some(Color {
                r: parse_hex(&hex[0..2])?,
                g: parse_hex(&hex[2..4])?,
                b: parse_hex(&hex[4..6])?,
                a: if hex.len() == 8 {
                    parse_hex(&hex[6..8])?
                } else {
                    255
                },
            }),
            _ => None,
        }
    }
}

impl From<&str> for Color {
    /// Infallible conversion for the builder API; an unparsable string yields
    /// the transparent default. Use [`Color::parse`] to detect bad input.
    fn from(value: &str) -> Self {
        Color::parse(value).unwrap_or_default()
    }
}

impl Serialize for Color {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let hex = self.hex_bytes();
        if self.a == 255 {
            serializer.serialize_str(std::str::from_utf8(&hex).unwrap_or(""))
        } else {
            let bytes = [
                hex[0],
                hex[1],
                hex[2],
                hex[3],
                hex[4],
                hex[5],
                hex[6],
                HEX_UPPER[(self.a >> 4) as usize],
                HEX_UPPER[(self.a & 0x0F) as usize],
            ];
            serializer.serialize_str(std::str::from_utf8(&bytes).unwrap_or(""))
        }
    }
}

impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Repr {
            Text(String),
            Channels { r: u8, g: u8, b: u8, a: u8 },
        }
        match Repr::deserialize(deserializer)? {
            Repr::Text(s) => Color::parse(&s)
                .ok_or_else(|| serde::de::Error::custom(format!("invalid color {s:?}"))),
            Repr::Channels { r, g, b, a } => Ok(Color { r, g, b, a }),
        }
    }
}

/// Where `value` lies on a color scale from `min` to `max`, from 0 to 1.
///
/// Without classes the scale is continuous. With `thresholds` (the values
/// where one class ends and the next begins) or `steps` (that many classes
/// of the same width) the values of a class all lie at the same place: the
/// first class at 0, the last one at 1, the others evenly between them.
pub(crate) fn scale_position(
    value: f32,
    (min, max): (f32, f32),
    steps: usize,
    thresholds: &[f32],
) -> f32 {
    if !value.is_finite() {
        return 0.0;
    }
    let mut limits: Vec<f32> = thresholds
        .iter()
        .copied()
        .filter(|t| t.is_finite())
        .collect();
    if !limits.is_empty() {
        limits.sort_by(f32::total_cmp);
        let class = limits.iter().filter(|limit| value >= **limit).count();
        return class as f32 / limits.len() as f32;
    }
    let range = f64::from(max) - f64::from(min);
    let share = if range.is_finite() && range > 0.0 {
        ((f64::from(value) - f64::from(min)) / range).clamp(0.0, 1.0) as f32
    } else {
        1.0
    };
    if steps < 2 || !share.is_finite() {
        return if share.is_finite() { share } else { 0.0 };
    }
    let class = ((share * steps as f32) as usize).min(steps - 1);
    class as f32 / (steps - 1) as f32
}

/// The color at `position` (from 0 to 1) of a gradient through `colors`,
/// which are spread evenly over it.
pub(crate) fn gradient_color(colors: &[Color], position: f32) -> Color {
    let (Some(first), Some(last)) = (colors.first(), colors.last()) else {
        return Color::default();
    };
    // The start of the scale, also when it is a single color.
    if !position.is_finite() || position <= 0.0 || colors.len() < 2 {
        return *first;
    }
    if position >= 1.0 {
        return *last;
    }
    let place = position * (colors.len() - 1) as f32;
    let index = (place as usize).min(colors.len() - 2);
    let share = place - index as f32;
    let (from, to) = (colors[index], colors[index + 1]);
    let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * share).round() as u8;
    Color {
        r: mix(from.r, to.r),
        g: mix(from.g, to.g),
        b: mix(from.b, to.b),
        a: mix(from.a, to.a),
    }
}

pub(crate) fn get_color(colors: &[Color], index: usize) -> Color {
    // Guard against an empty palette (e.g. `"series_colors": []` from JSON),
    // which would otherwise panic on `index % 0` / out-of-bounds indexing.
    if colors.is_empty() {
        return Color::default();
    }
    let i = index % colors.len();
    *colors.get(i).unwrap_or(&colors[0])
}

#[cfg(test)]
mod tests {
    #[test]
    fn color_scales() {
        use super::{gradient_color, scale_position};
        // Continuous: where the value lies between the ends, kept on them.
        assert_eq!(0.25, scale_position(25.0, (0.0, 100.0), 0, &[]));
        assert_eq!(0.0, scale_position(-5.0, (0.0, 100.0), 1, &[]));
        assert_eq!(1.0, scale_position(500.0, (0.0, 100.0), 0, &[]));
        // Classes of the same width: the first at 0, the last at 1.
        let class = |value: f32| scale_position(value, (0.0, 100.0), 5, &[]);
        assert_eq!(
            vec![0.0, 0.0, 0.25, 0.5, 0.75, 1.0, 1.0],
            [0.0, 19.9, 20.0, 59.9, 60.0, 99.9, 100.0]
                .map(class)
                .to_vec()
        );
        // Classes of one's own, whatever the order they are given in.
        let class = |value: f32| scale_position(value, (0.0, 0.0), 9, &[50.0, 10.0, f32::NAN]);
        assert_eq!(
            vec![0.0, 0.5, 0.5, 1.0, 1.0],
            [9.9, 10.0, 49.9, 50.0, 1e9].map(class).to_vec()
        );
        // A scale without a range, and a value that is no number.
        assert_eq!(1.0, scale_position(3.0, (7.0, 7.0), 0, &[]));
        assert_eq!(0.0, scale_position(f32::NAN, (0.0, 100.0), 0, &[]));

        let (red, white, blue): (Color, Color, Color) =
            ("#ff0000".into(), "#ffffff".into(), "#0000ff".into());
        let colors = [red, white, blue];
        // The colors are spread evenly: the middle one in the middle.
        assert_eq!(red, gradient_color(&colors, 0.0));
        assert_eq!(white, gradient_color(&colors, 0.5));
        assert_eq!(blue, gradient_color(&colors, 1.0));
        assert_eq!("#FF8080", gradient_color(&colors, 0.25).hex());
        assert_eq!("#8080FF", gradient_color(&colors, 0.75).hex());
        // Off the scale is its end.
        assert_eq!(red, gradient_color(&colors, -3.0));
        assert_eq!(blue, gradient_color(&colors, 3.0));
        assert_eq!(red, gradient_color(&colors, f32::NAN));
        assert_eq!(red, gradient_color(&[red], 0.7));
        assert_eq!(Color::default(), gradient_color(&[], 0.5));
    }

    use super::Color;
    use pretty_assertions::assert_eq;
    #[test]
    fn color_hex() {
        let mut c: Color = (200, 200, 200).into();
        assert_eq!("#C8C8C8", c.hex());

        c = (51, 51, 51).into();
        assert_eq!("#333333", c.hex());

        let mut streamed = String::new();
        Color::from((0, 15, 171)).write_hex(&mut streamed);
        assert_eq!("#000FAB", streamed);
    }

    #[test]
    fn alpha_opacity_matches_format_opacity_for_all_u8() {
        for a in 0..=255u8 {
            let c = Color {
                r: 0,
                g: 0,
                b: 0,
                a,
            };
            let mut buf = [0u8; 4];
            let fast = Color::alpha_opacity_str(a, &mut buf);
            let expected = if a == 255 {
                String::new()
            } else {
                super::super::util::format_opacity(c.opacity())
            };
            let expected = if expected.starts_with("0.") {
                &expected[1..]
            } else {
                &expected
            };
            assert_eq!(expected, fast, "opacity mismatch for a={a}");
        }
    }
    #[test]
    fn hex_compact_shortens_matching_nibbles() {
        let cases = [
            ((255, 255, 255), "#FFF"),
            ((0, 0, 0), "#000"),
            ((238, 238, 238), "#EEE"),
            ((0x11, 0x22, 0x33), "#123"),
            ((0x54, 0x70, 0xC6), "#5470C6"),
            ((0x11, 0x22, 0x34), "#112234"),
            ((0x12, 0x22, 0x33), "#122233"),
        ];
        for ((r, g, b), expected) in cases {
            let c: Color = (r, g, b).into();
            let (buf, len) = c.hex_compact_bytes();
            assert_eq!(expected, std::str::from_utf8(&buf[..len]).unwrap());
        }
    }
    #[test]
    fn color_rgba() {
        let mut c: Color = (200, 200, 200).into();
        assert_eq!("rgba(200,200,200,1.0)", c.rgba());
        c = (51, 51, 51, 51).into();
        assert_eq!("rgba(51,51,51,0.2)", c.rgba());
    }
    #[test]
    fn color_opacity() {
        let mut c: Color = (200, 200, 200).into();
        assert_eq!(1.0, c.opacity());
        c = (51, 51, 51, 51).into();
        assert_eq!(0.2, c.opacity());
    }
    #[test]
    fn color_is_zero() {
        let mut c: Color = (200, 200, 200).into();
        assert!(!c.is_zero());
        c = (0, 0, 0, 0).into();
        assert!(c.is_zero());
    }
    #[test]
    fn color_is_transparent() {
        let mut c: Color = (200, 200, 200).into();
        assert!(!c.is_transparent());
        assert!(c.is_nontransparent());
        c = (200, 200, 200, 0).into();
        assert!(c.is_transparent());
        c = (200, 200, 200, 100).into();
        assert!(!c.is_nontransparent());
    }
    #[test]
    fn color_static() {
        assert_eq!("rgba(255,255,255,1.0)", Color::white().rgba());
        assert_eq!("rgba(0,0,0,1.0)", Color::black().rgba());
    }

    #[test]
    fn color_with_alpha() {
        let mut c = Color::white();
        assert_eq!("rgba(255,255,255,1.0)", c.rgba());
        c = c.with_alpha(51);
        assert_eq!("rgba(255,255,255,0.2)", c.rgba());
    }

    #[test]
    fn color_parse() {
        assert_eq!(Some((51, 68, 85, 255).into()), Color::parse("#345"));
        assert_eq!(Some((51, 68, 85, 102).into()), Color::parse("#3456"));
        assert_eq!(Some((255, 204, 0, 255).into()), Color::parse("#ffcc00"));
        assert_eq!(Some((255, 204, 0, 128).into()), Color::parse("#ffcc0080"));
        assert_eq!(Some((255, 204, 0, 255).into()), Color::parse(" #FFCC00 "));
        assert_eq!(
            Some((10, 20, 30, 255).into()),
            Color::parse("rgb(10, 20, 30)")
        );
        assert_eq!(
            Some((10, 20, 30, 128).into()),
            Color::parse("rgba(10,20,30,0.5)")
        );
        assert_eq!(
            Some((10, 20, 30, 64).into()),
            Color::parse("rgba(10,20,30,25%)")
        );
        assert_eq!(Some(Color::transparent()), Color::parse("transparent"));
        for bad in [
            "",
            "red",
            "#12345",
            "#GGG",
            "#ffcc00ff00",
            "rgb(1,2)",
            "rgba(1,2,3,2)",
        ] {
            assert_eq!(None, Color::parse(bad), "{bad:?} should not parse");
        }
        // The infallible conversion keeps its transparent fallback.
        let c: Color = "red".into();
        assert!(c.is_zero());
        let c: Color = "#345".into();
        assert_eq!("#334455", c.hex());
    }

    #[test]
    fn color_serde() {
        let c: Color = (255, 204, 0, 128).into();
        assert_eq!("\"#FFCC0080\"", serde_json::to_string(&c).unwrap());
        let opaque: Color = (255, 204, 0).into();
        assert_eq!("\"#FFCC00\"", serde_json::to_string(&opaque).unwrap());
        assert_eq!(c, serde_json::from_str("\"#ffcc0080\"").unwrap());
        assert_eq!(
            c,
            serde_json::from_str(r#"{"r": 255, "g": 204, "b": 0, "a": 128}"#).unwrap()
        );
        assert!(serde_json::from_str::<Color>("\"red\"").is_err());
    }
}
