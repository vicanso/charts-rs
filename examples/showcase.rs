use std::env;
use std::fs;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use charts_rs::{
    BarChart, Box as ChartBox, SeriesCategory, THEME_CHALK, THEME_DARK, THEME_GRAFANA, THEME_LIGHT,
    THEME_SHADCN, THEME_VINTAGE, add_fonts, get_font_families, measure_text_width_family,
    svg_to_rgba,
};

const WIDTH: u32 = 1920;
const HEIGHT: u32 = 1080;
const FPS: usize = 60;
const TRANS_FRAMES: usize = 18; // 0.30s crossfade between scenes
const SHADOW_PAD: i32 = 14;

const STAGE_X: i32 = 120;
const STAGE_Y: i32 = 114;
const STAGE_W: u32 = 1680;
const STAGE_H: u32 = 790;

const PROGRESS_X: i32 = 1560;
const PROGRESS_Y: i32 = 65;
const PROGRESS_W: i32 = 240;
const PROGRESS_H: i32 = 6;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Lang {
    En,
    Zh,
}

struct CliArgs {
    lang: Lang,
    out: Option<PathBuf>,
    font: Option<PathBuf>,
    frames_only: bool,
}

/// Straight (unpremultiplied) RGBA8 pixel buffer.
#[derive(Clone)]
struct Surface {
    width: u32,
    height: u32,
    data: Vec<u8>,
}

impl Surface {
    fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            data: vec![0_u8; (width as usize) * (height as usize) * 4],
        }
    }
}

struct Localized<'a> {
    en: &'a str,
    zh: &'a str,
}

impl<'a> Localized<'a> {
    const fn pick(&self, lang: Lang) -> &'a str {
        match lang {
            Lang::En => self.en,
            Lang::Zh => self.zh,
        }
    }
}

struct CardSpec<'a> {
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    svg: String,
    badge: Option<Localized<'a>>,
    theme_badge: Option<&'a str>,
    delay_frames: usize,
}

struct ThemeFrameSpec {
    theme_name: &'static str,
    svg: String,
}

enum SceneBody<'a> {
    Layers(Vec<AnimatedLayer>),
    Cards(Vec<CardSpec<'a>>),
    ThemeMontage {
        x: i32,
        y: i32,
        w: u32,
        h: u32,
        variants: Vec<ThemeFrameSpec>,
    },
}

struct AnimatedLayer {
    x: i32,
    y: i32,
    surface: Surface,
    delay_frames: usize,
    anim_frames: usize,
    lift_px: f32,
}

struct SceneSpec<'a> {
    duration_secs: f32,
    is_content: bool,
    category: Localized<'a>,
    title: Localized<'a>,
    subtitle: Localized<'a>,
    body: SceneBody<'a>,
}

struct PreparedScene {
    total_frames: usize,
    is_content: bool,
    intro_shimmer: bool,
    base: Surface,
    kind: PreparedKind,
    settled_cache: Option<Surface>,
}

enum PreparedKind {
    Layers {
        layers: Vec<AnimatedLayer>,
        settle_frame: usize,
    },
    ThemeMontage {
        x: i32,
        y: i32,
        variants: Vec<Surface>,
        frames_per_variant: usize,
        fade_frames: usize,
        enter_frames: usize,
    },
}

fn parse_args() -> Result<CliArgs, Box<dyn std::error::Error>> {
    let mut lang = Lang::En;
    let mut out = None;
    let mut font = None;
    let mut frames_only = false;

    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--lang" => {
                let val = args.next().ok_or("missing value after --lang")?;
                lang = match val.as_str() {
                    "en" => Lang::En,
                    "zh" => Lang::Zh,
                    other => return Err(format!("unsupported --lang `{other}` (use en|zh)").into()),
                };
            }
            "--out" => {
                let val = args.next().ok_or("missing value after --out")?;
                out = Some(PathBuf::from(val));
            }
            "--font" => {
                let val = args.next().ok_or("missing value after --font")?;
                font = Some(PathBuf::from(val));
            }
            "--frames-only" => frames_only = true,
            "--help" | "-h" => {
                println!(
                    "Usage: cargo run --release --example showcase --features \"mermaid,png\" -- [--lang en|zh] [--out PATH] [--font PATH] [--frames-only]"
                );
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument `{other}`").into()),
        }
    }

    Ok(CliArgs {
        lang,
        out,
        font,
        frames_only,
    })
}

/// Registers a Unicode/CJK fallback font (even in English mode) so gallery SVGs
/// containing symbols (`→`, `≥`, `°`, `–`) and CJK labels render cleanly.
fn setup_font_family(
    explicit_font: Option<&Path>,
) -> Result<(String, Option<String>), Box<dyn std::error::Error>> {
    let before = get_font_families().unwrap_or_default();
    let probe_paths: Vec<PathBuf> = if let Some(p) = explicit_font {
        vec![p.to_path_buf()]
    } else {
        [
            "/System/Library/Fonts/STHeiti Medium.ttc",
            "/System/Library/Fonts/Hiragino Sans GB.ttc",
            "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
            "/Library/Fonts/Arial Unicode.ttf",
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
        ]
        .into_iter()
        .map(PathBuf::from)
        .collect()
    };

    for path in probe_paths {
        if !path.exists() {
            continue;
        }
        let data = fs::read(&path)?;
        if add_fonts(&[&data]).is_ok() {
            let after = get_font_families().unwrap_or_default();
            if let Some(added) = after
                .iter()
                .find(|f| !before.contains(f) && f.as_str() != "Roboto")
                .or_else(|| after.iter().find(|f| f.as_str() != "Roboto"))
            {
                let added_owned = added.clone();
                return Ok((format!("Roboto, {added_owned}"), Some(added_owned)));
            }
        }
    }

    if explicit_font.is_some() {
        return Err("failed to load the font passed via --font".into());
    }
    Ok(("Roboto".to_string(), None))
}

fn escape_xml(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn asset_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("asset")
}

/// Loads a gallery SVG from `asset/` and injects the fallback font family so
/// non-ASCII glyphs fall back cleanly without mutating the source file.
fn load_gallery_svg(
    rel_path: &str,
    fallback_font: Option<&str>,
) -> Result<String, Box<dyn std::error::Error>> {
    let path = asset_root().join(rel_path);
    let mut svg =
        fs::read_to_string(&path).map_err(|e| format!("failed to read {}: {e}", path.display()))?;
    if let Some(fb) = fallback_font {
        let replacement = format!("font-family=\"Roboto, {}\"", escape_xml(fb));
        svg = svg.replace("font-family=\"Roboto\"", &replacement);
        svg = svg.replace("font-family='Roboto'", &replacement);
    }
    Ok(svg)
}

fn extract_attr<'a>(tag: &'a str, attr: &str) -> Option<&'a str> {
    for quote in ['"', '\''] {
        let pat = format!("{attr}={quote}");
        if let Some(start) = tag.find(&pat).map(|pos| pos + pat.len())
            && let Some(end) = tag[start..].find(quote)
        {
            return Some(&tag[start..start + end]);
        }
    }
    None
}

fn normalize_hex(color: &str) -> Option<String> {
    let trimmed = color.trim();
    let hex = trimmed.strip_prefix('#')?;
    match hex.len() {
        3 | 4 => {
            let mut chars = hex.chars();
            let r = chars.next()?;
            let g = chars.next()?;
            let b = chars.next()?;
            Some(format!("#{r}{r}{g}{g}{b}{b}").to_uppercase())
        }
        6 | 8 => Some(format!("#{}", &hex[..6]).to_uppercase()),
        _ => None,
    }
}

fn parse_rgb_triplet(color: &str) -> Option<(u8, u8, u8)> {
    let trimmed = color.trim();
    if let Some(norm) = normalize_hex(trimmed) {
        let h = &norm[1..];
        let r = u8::from_str_radix(&h[0..2], 16).ok()?;
        let g = u8::from_str_radix(&h[2..4], 16).ok()?;
        let b = u8::from_str_radix(&h[4..6], 16).ok()?;
        return Some((r, g, b));
    }
    let inner = trimmed
        .strip_prefix("rgb(")
        .or_else(|| trimmed.strip_prefix("rgba("))?
        .strip_suffix(')')?;
    let mut parts = inner.split(',').map(|p| p.trim().parse::<f32>().ok());
    let r = parts.next()??.clamp(0.0, 255.0) as u8;
    let g = parts.next()??.clamp(0.0, 255.0) as u8;
    let b = parts.next()??.clamp(0.0, 255.0) as u8;
    Some((r, g, b))
}

fn is_dark_color(color: &str) -> bool {
    let Some((r, g, b)) = parse_rgb_triplet(color) else {
        return false;
    };
    (0.299 * f32::from(r) + 0.587 * f32::from(g) + 0.114 * f32::from(b)) < 130.0
}

fn strip_tag_block(mut s: &str, tag_name: &str) -> String {
    let open = format!("<{tag_name}");
    let close = format!("</{tag_name}>");
    let mut out = String::with_capacity(s.len());
    while let Some(start) = s.find(&open) {
        out.push_str(&s[..start]);
        if let Some(end) = s[start..].find(&close) {
            s = &s[start + end + close.len()..];
        } else {
            return out;
        }
    }
    out.push_str(s);
    out
}

/// Extracts `(width, height, background_color)` from an SVG document.
fn parse_svg_meta(svg: &str) -> (f32, f32, String) {
    let open_start = svg.find("<svg").unwrap_or(0);
    let open_end = svg[open_start..]
        .find('>')
        .map(|i| open_start + i)
        .unwrap_or(svg.len());
    let open_tag = &svg[open_start..open_end];

    let mut w = extract_attr(open_tag, "width")
        .and_then(|s| s.trim_end_matches("px").parse::<f32>().ok())
        .filter(|&v| v > 0.0);
    let mut h = extract_attr(open_tag, "height")
        .and_then(|s| s.trim_end_matches("px").parse::<f32>().ok())
        .filter(|&v| v > 0.0);

    if (w.is_none() || h.is_none())
        && let Some(vb) = extract_attr(open_tag, "viewBox")
    {
        let nums: Vec<f32> = vb
            .split(|c: char| c.is_ascii_whitespace() || c == ',')
            .filter(|s| !s.is_empty())
            .filter_map(|s| s.parse::<f32>().ok())
            .collect();
        if nums.len() == 4 {
            if w.is_none() && nums[2] > 0.0 {
                w = Some(nums[2]);
            }
            if h.is_none() && nums[3] > 0.0 {
                h = Some(nums[3]);
            }
        }
    }

    let body = &svg[(open_end + 1).min(svg.len())..];
    let stripped = strip_tag_block(&strip_tag_block(body, "defs"), "style");
    let bg = find_first_bg_fill(&stripped).unwrap_or_else(|| "#FFFFFF".to_string());

    (w.unwrap_or(600.0), h.unwrap_or(400.0), bg)
}

fn find_first_bg_fill(body: &str) -> Option<String> {
    let mut rest = body;
    while let Some(pos) = rest.find("<rect") {
        let after = &rest[pos..];
        let end = after.find('>')?;
        let rect_tag = &after[..end];
        if let Some(fill) = extract_attr(rect_tag, "fill") {
            let f = fill.trim();
            if !f.is_empty() && f != "none" && !f.starts_with("url(") {
                return Some(normalize_hex(f).unwrap_or_else(|| f.to_string()));
            }
        }
        rest = &after[end + 1..];
    }
    None
}

fn measure_mixed_width(font_family: &str, text: &str, font_size: f32) -> f32 {
    let primary = font_family.split(',').next().unwrap_or("Roboto").trim();
    let fallback = font_family
        .split(',')
        .next_back()
        .unwrap_or("Roboto")
        .trim();

    let mut total = 0.0_f32;
    let mut chunk = String::new();
    let mut chunk_ascii = true;

    for ch in text.chars() {
        let is_ascii = ch.is_ascii();
        if !chunk.is_empty() && is_ascii != chunk_ascii {
            let fam = if chunk_ascii { primary } else { fallback };
            total += measure_text_width_family(fam, font_size, &chunk)
                .map(|b| b.width())
                .unwrap_or_else(|_| chunk.chars().count() as f32 * font_size * 0.85);
            chunk.clear();
        }
        chunk_ascii = is_ascii;
        chunk.push(ch);
    }
    if !chunk.is_empty() {
        let fam = if chunk_ascii { primary } else { fallback };
        total += measure_text_width_family(fam, font_size, &chunk)
            .map(|b| b.width())
            .unwrap_or_else(|_| chunk.chars().count() as f32 * font_size * 0.85);
    }
    total
}

fn pill_width(font_family: &str, text: &str, font_size: f32, pad_x: f32) -> f32 {
    measure_mixed_width(font_family, text, font_size) + pad_x * 2.0
}

fn rasterize_svg(svg: &str, width: Option<u32>, height: Option<u32>) -> Result<Surface, String> {
    let (w, h, data) = svg_to_rgba(svg, width, height).map_err(|e| format!("{e}"))?;
    Ok(Surface {
        width: w,
        height: h,
        data,
    })
}

/// Rasterizes an SVG independently to fit within `(max_w, max_h)` while strictly
/// preserving aspect ratio and avoiding any `<defs>` / `<style>` ID collisions.
fn rasterize_svg_fit(svg: &str, max_w: u32, max_h: u32) -> Result<Surface, String> {
    let (orig_w, orig_h, _) = parse_svg_meta(svg);
    let max_w = max_w.max(1);
    let max_h = max_h.max(1);
    let scale = (max_w as f32 / orig_w).min(max_h as f32 / orig_h);
    let target_w = ((orig_w * scale).floor() as u32).clamp(1, max_w);
    let target_h = ((orig_h * scale).floor() as u32).clamp(1, max_h);
    rasterize_svg(svg, Some(target_w), Some(target_h))
}

#[inline]
fn ease_out_cubic(t: f32) -> f32 {
    let u = 1.0 - t.clamp(0.0, 1.0);
    1.0 - u * u * u
}

/// Straight-alpha over-compositing with optional uniform opacity (`0..=255`).
fn blit_over(dst: &mut Surface, src: &Surface, dst_x: i32, dst_y: i32, opacity: u8) {
    if opacity == 0 || src.width == 0 || src.height == 0 {
        return;
    }

    let x0 = dst_x.max(0);
    let y0 = dst_y.max(0);
    let x1 = (dst_x + src.width as i32).min(dst.width as i32);
    let y1 = (dst_y + src.height as i32).min(dst.height as i32);
    if x0 >= x1 || y0 >= y1 {
        return;
    }

    let src_x_start = (x0 - dst_x) as usize;
    let src_y_start = (y0 - dst_y) as usize;
    let copy_w = (x1 - x0) as usize;
    let rows = (y1 - y0) as usize;

    let dst_stride = dst.width as usize * 4;
    let src_stride = src.width as usize * 4;
    let dst_x_off = x0 as usize * 4;
    let src_x_off = src_x_start * 4;
    let op = u32::from(opacity);

    for row in 0..rows {
        let d_off = (y0 as usize + row) * dst_stride + dst_x_off;
        let s_off = (src_y_start + row) * src_stride + src_x_off;
        let d_row = &mut dst.data[d_off..d_off + copy_w * 4];
        let s_row = &src.data[s_off..s_off + copy_w * 4];

        if opacity == 255 {
            for (dp, sp) in d_row
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(s_row.as_chunks::<4>().0.iter())
            {
                let sa = sp[3];
                if sa == 0 {
                    continue;
                }
                if sa == 255 {
                    dp.copy_from_slice(sp);
                } else {
                    let a = u32::from(sa);
                    let inv = 255 - a;
                    dp[0] = ((u32::from(sp[0]) * a + u32::from(dp[0]) * inv + 127) / 255) as u8;
                    dp[1] = ((u32::from(sp[1]) * a + u32::from(dp[1]) * inv + 127) / 255) as u8;
                    dp[2] = ((u32::from(sp[2]) * a + u32::from(dp[2]) * inv + 127) / 255) as u8;
                    dp[3] = (a + ((u32::from(dp[3]) * inv + 127) / 255)).min(255) as u8;
                }
            }
        } else {
            for (dp, sp) in d_row
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(s_row.as_chunks::<4>().0.iter())
            {
                let sa = u32::from(sp[3]);
                if sa == 0 {
                    continue;
                }
                let a = (sa * op + 127) / 255;
                if a == 0 {
                    continue;
                }
                let inv = 255 - a;
                dp[0] = ((u32::from(sp[0]) * a + u32::from(dp[0]) * inv + 127) / 255) as u8;
                dp[1] = ((u32::from(sp[1]) * a + u32::from(dp[1]) * inv + 127) / 255) as u8;
                dp[2] = ((u32::from(sp[2]) * a + u32::from(dp[2]) * inv + 127) / 255) as u8;
                dp[3] = (a + ((u32::from(dp[3]) * inv + 127) / 255)).min(255) as u8;
            }
        }
    }
}

/// Blends two opaque 1920x1080 RGBA buffers: `dst = a * (1 - alpha_b) + b * alpha_b`.
fn blend_frames(dst: &mut [u8], a: &[u8], b: &[u8], alpha_b: u8) {
    let ab = u32::from(alpha_b);
    let aa = 255 - ab;
    for (out, (pa, pb)) in dst
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0.iter()))
    {
        out[0] = ((u32::from(pa[0]) * aa + u32::from(pb[0]) * ab + 127) / 255) as u8;
        out[1] = ((u32::from(pa[1]) * aa + u32::from(pb[1]) * ab + 127) / 255) as u8;
        out[2] = ((u32::from(pa[2]) * aa + u32::from(pb[2]) * ab + 127) / 255) as u8;
        out[3] = 255;
    }
}

/// Draws the top-right continuous progress bar (`x=1560..1800, y=65..71`)
/// directly on the frame buffer for smooth 60fps progress motion.
fn draw_progress_bar(dst: &mut Surface, progress: f32) {
    let p = progress.clamp(0.0, 1.0);
    let fill_px = ((PROGRESS_W as f32 * p).round() as i32).clamp(0, PROGRESS_W);
    let stride = dst.width as usize * 4;

    for row in 0..PROGRESS_H {
        let y = (PROGRESS_Y + row) as usize;
        let row_off = y * stride;
        let edge_trim = i32::from(row == 0 || row == PROGRESS_H - 1);
        for col in edge_trim..(PROGRESS_W - edge_trim) {
            let x = (PROGRESS_X + col) as usize;
            let idx = row_off + x * 4;
            if col < fill_px {
                let t = col as f32 / (PROGRESS_W - 1) as f32;
                // Linear interpolation from #38BDF8 (56, 189, 248) to #818CF8 (129, 140, 248)
                dst.data[idx] = (56.0 + t * (129.0 - 56.0)).round() as u8;
                dst.data[idx + 1] = (189.0 + t * (140.0 - 189.0)).round() as u8;
                dst.data[idx + 2] = 248;
                dst.data[idx + 3] = 255;
            } else {
                // Dark slate track #1E293B
                dst.data[idx] = 0x1E;
                dst.data[idx + 1] = 0x29;
                dst.data[idx + 2] = 0x3B;
                dst.data[idx + 3] = 255;
            }
        }
    }
}

/// Draws a subtle cyan-to-indigo highlight shimmer along the `y=266` divider line in Scene 0.
fn draw_intro_shimmer(dst: &mut Surface, local_frame: usize, total_frames: usize) {
    const LINE_X0: usize = 80;
    const LINE_X1: usize = 1840;
    const LINE_Y: usize = 266;
    const LINE_H: usize = 2;

    let span = total_frames.saturating_sub(1).max(1) as f32;
    let t = (local_frame as f32 / span).clamp(0.0, 1.0);
    let center = LINE_X0 as f32 + (LINE_X1 - LINE_X0) as f32 * t;
    let half_w = 220.0_f32;
    let stride = dst.width as usize * 4;

    for row in 0..LINE_H {
        let row_off = (LINE_Y + row) * stride;
        for x in LINE_X0..LINE_X1 {
            let dist = (x as f32 - center).abs();
            if dist >= half_w {
                continue;
            }
            let u = 1.0 - dist / half_w;
            let intensity = u * u * 0.85;
            let grad_t = (x - LINE_X0) as f32 / (LINE_X1 - LINE_X0 - 1) as f32;
            let sr = 56.0 + grad_t * (129.0 - 56.0);
            let sg = 189.0 + grad_t * (140.0 - 189.0);
            let sb = 248.0;

            let idx = row_off + x * 4;
            dst.data[idx] =
                (f32::from(dst.data[idx]) * (1.0 - intensity) + sr * intensity).round() as u8;
            dst.data[idx + 1] =
                (f32::from(dst.data[idx + 1]) * (1.0 - intensity) + sg * intensity).round() as u8;
            dst.data[idx + 2] =
                (f32::from(dst.data[idx + 2]) * (1.0 - intensity) + sb * intensity).round() as u8;
        }
    }
}

/// Renders the shared 1920x1080 midnight-slate backdrop with ambient glows and subtle dot grid.
fn build_backdrop_surface() -> Result<Surface, String> {
    let svg = format!(
        r##"<svg width="{WIDTH}" height="{HEIGHT}" viewBox="0 0 {WIDTH} {HEIGHT}" xmlns="http://www.w3.org/2000/svg">
  <defs>
    <linearGradient id="bg_grad" x1="0%" y1="0%" x2="100%" y2="100%">
      <stop offset="0%" stop-color="#050816"/>
      <stop offset="52%" stop-color="#0B1224"/>
      <stop offset="100%" stop-color="#0F1A32"/>
    </linearGradient>
    <radialGradient id="glow_tl" cx="16%" cy="12%" r="54%">
      <stop offset="0%" stop-color="#38BDF8" stop-opacity="0.18"/>
      <stop offset="100%" stop-color="#38BDF8" stop-opacity="0"/>
    </radialGradient>
    <radialGradient id="glow_br" cx="86%" cy="86%" r="50%">
      <stop offset="0%" stop-color="#6366F1" stop-opacity="0.16"/>
      <stop offset="100%" stop-color="#6366F1" stop-opacity="0"/>
    </radialGradient>
    <pattern id="dot_grid" width="48" height="48" patternUnits="userSpaceOnUse">
      <circle cx="24" cy="24" r="1.2" fill="#94A3B8" fill-opacity="0.11"/>
    </pattern>
  </defs>
  <rect x="0" y="0" width="{WIDTH}" height="{HEIGHT}" fill="url(#bg_grad)"/>
  <rect x="0" y="0" width="{WIDTH}" height="{HEIGHT}" fill="url(#dot_grid)"/>
  <rect x="0" y="0" width="{WIDTH}" height="{HEIGHT}" fill="url(#glow_tl)"/>
  <rect x="0" y="0" width="{WIDTH}" height="{HEIGHT}" fill="url(#glow_br)"/>
</svg>"##
    );
    rasterize_svg(&svg, None, None)
}

/// Renders a card frame surface with drop shadow, rounded corners, optional footer strip,
/// optional top-right theme badge, and centered independently-rasterized chart SVG.
fn build_card_surface(
    card_w: u32,
    card_h: u32,
    chart_svg: &str,
    badge_label: Option<&str>,
    theme_badge: Option<&str>,
    lang: Lang,
    font: &str,
) -> Result<Surface, String> {
    let (_, _, card_bg) = parse_svg_meta(chart_svg);
    let dark_card = is_dark_color(&card_bg);
    let card_border = if dark_card { "#334155" } else { "#CBD5E1" };
    let rx = if card_h <= 220 { 12.0 } else { 16.0 };

    let total_w = card_w + (SHADOW_PAD as u32) * 2;
    let total_h = card_h + (SHADOW_PAD as u32) * 2;
    let sx = SHADOW_PAD as f32;
    let sy = SHADOW_PAD as f32;
    let cw = card_w as f32;
    let ch = card_h as f32;

    let compact = card_h <= 220;
    let footer_h = if badge_label.is_some() {
        if compact { 30.0 } else { 38.0 }
    } else {
        0.0
    };

    let footer_svg = if let Some(label) = badge_label {
        let fy = sy + ch - footer_h;
        let (f_bg, f_line, f_txt) = if dark_card {
            ("#0F172A", "#1E293B", "#E2E8F0")
        } else {
            ("#F1F5F9", "#E2E8F0", "#0F172A")
        };
        let font_sz = if compact { 14.0 } else { 16.0 };
        let dot_r = if compact { 3.5 } else { 4.0 };
        format!(
            r##"<g clip-path="url(#card_clip)">
  <rect x="{sx}" y="{fy}" width="{cw}" height="{footer_h}" fill="{f_bg}"/>
  <line x1="{sx}" y1="{fy}" x2="{ex}" y2="{fy}" stroke="{f_line}" stroke-width="1"/>
  <circle cx="{dx}" cy="{cy}" r="{dot_r}" fill="#38BDF8"/>
  <text x="{tx}" y="{cy}" font-family="{font}" font-size="{font_sz}" font-weight="bold" fill="{f_txt}" dominant-baseline="central">{label}</text>
</g>"##,
            ex = sx + cw,
            dx = sx + 18.0,
            tx = sx + 30.0,
            cy = fy + footer_h * 0.5,
            font = escape_xml(font),
            label = escape_xml(label),
        )
    } else {
        String::new()
    };

    let theme_svg = if let Some(theme_name) = theme_badge {
        let label = match lang {
            Lang::En => format!("Theme: {theme_name}"),
            Lang::Zh => format!("主题: {theme_name}"),
        };
        let pw = pill_width(font, &label, 16.0, 20.0).max(150.0);
        let px = sx + cw - pw - 20.0;
        let py = sy + 18.0;
        format!(
            r##"<rect x="{px:.1}" y="{py:.1}" width="{pw:.1}" height="34" rx="17" fill="#0F172A" fill-opacity="0.92" stroke="#38BDF8" stroke-width="1.5"/>
<text x="{cx:.1}" y="{cy:.1}" font-family="{font}" font-size="16" font-weight="bold" fill="#7DD3FC" text-anchor="middle" dominant-baseline="central">{label}</text>"##,
            cx = px + pw * 0.5,
            cy = py + 17.0,
            font = escape_xml(font),
            label = escape_xml(&label),
        )
    } else {
        String::new()
    };

    let frame_svg = format!(
        r##"<svg width="{total_w}" height="{total_h}" viewBox="0 0 {total_w} {total_h}" xmlns="http://www.w3.org/2000/svg">
  <defs>
    <clipPath id="card_clip">
      <rect x="{sx}" y="{sy}" width="{cw}" height="{ch}" rx="{rx}"/>
    </clipPath>
  </defs>
  <rect x="{s1x}" y="{s1y}" width="{s1w}" height="{s1h}" rx="{sr1}" fill="#020617" fill-opacity="0.22"/>
  <rect x="{s2x}" y="{s2y}" width="{s2w}" height="{s2h}" rx="{sr2}" fill="#020617" fill-opacity="0.28"/>
  <rect x="{s3x}" y="{s3y}" width="{s3w}" height="{s3h}" rx="{sr3}" fill="#020617" fill-opacity="0.34"/>
  <rect x="{sx}" y="{sy}" width="{cw}" height="{ch}" rx="{rx}" fill="{card_bg}"/>
  {footer_svg}
  <rect x="{sx}" y="{sy}" width="{cw}" height="{ch}" rx="{rx}" fill="none" stroke="{card_border}" stroke-width="1.5"/>
  {theme_svg}
</svg>"##,
        s1x = sx - 6.0,
        s1y = sy + 2.0,
        s1w = cw + 12.0,
        s1h = ch + 10.0,
        sr1 = rx + 4.0,
        s2x = sx - 3.0,
        s2y = sy + 2.0,
        s2w = cw + 6.0,
        s2h = ch + 6.0,
        sr2 = rx + 2.0,
        s3x = sx - 1.0,
        s3y = sy + 1.0,
        s3w = cw + 2.0,
        s3h = ch + 3.0,
        sr3 = rx + 1.0,
        card_bg = escape_xml(&card_bg),
    );

    let mut frame = rasterize_svg(&frame_svg, None, None)?;

    let pad_x: u32 = if card_w >= 1000 {
        28
    } else if compact {
        16
    } else {
        18
    };
    let pad_top: u32 = if compact { 8 } else { 14 };
    let pad_bot: u32 = if badge_label.is_some() {
        (footer_h as u32) + if compact { 8 } else { 10 }
    } else {
        14
    };

    let inner_w = card_w.saturating_sub(pad_x * 2).max(16);
    let inner_h = card_h.saturating_sub(pad_top + pad_bot).max(16);
    let chart_surf = rasterize_svg_fit(chart_svg, inner_w, inner_h)?;

    let cx = SHADOW_PAD + pad_x as i32 + ((inner_w - chart_surf.width) / 2) as i32;
    let cy = SHADOW_PAD + pad_top as i32 + ((inner_h - chart_surf.height) / 2) as i32;
    blit_over(&mut frame, &chart_surf, cx, cy, 255);

    // Re-draw crisp border & theme pill if needed so chart never covers rounded corners;
    // since chart is inset by pad_x/pad_top/pad_bot inside rx, corners stay pristine.
    Ok(frame)
}

fn build_content_chrome_surface(
    scene: &SceneSpec<'_>,
    scene_num: usize,
    total_content_scenes: usize,
    lang: Lang,
    font: &str,
    logo_svg: &str,
) -> Result<Surface, String> {
    let category = scene.category.pick(lang);
    let title = scene.title.pick(lang);
    let subtitle = scene.subtitle.pick(lang);
    let cat_w = pill_width(font, category, 15.0, 22.0).max(160.0);
    let counter = format!("{scene_num:02} / {total_content_scenes:02}");
    let brand_note = match lang {
        Lang::En => "Pure Rust · No Browser · <1ms SVG",
        Lang::Zh => "纯 Rust · 无浏览器 · <1ms 生成 SVG",
    };

    let wordmark_w = measure_mixed_width("Roboto", "charts-rs", 24.0);
    let logo_size = 34_u32;
    let logo_x = (1800.0 - wordmark_w - logo_size as f32 - 12.0).round() as i32;

    let chrome_svg = format!(
        r##"<svg width="{WIDTH}" height="{HEIGHT}" viewBox="0 0 {WIDTH} {HEIGHT}" xmlns="http://www.w3.org/2000/svg">
  <rect x="120" y="50" width="{cat_w:.1}" height="36" rx="18" fill="#0F1A33" stroke="#38BDF8" stroke-opacity="0.55" stroke-width="1.3"/>
  <text x="{cat_cx:.1}" y="68" font-family="{font}" font-size="15" font-weight="bold" fill="#93C5FD" text-anchor="middle" dominant-baseline="central">{category}</text>
  <text x="1540" y="68" font-family="{font}" font-size="15" font-weight="bold" fill="#94A3B8" text-anchor="end" dominant-baseline="central">{counter}</text>

  <text x="120" y="964" font-family="{font}" font-size="28" font-weight="bold" fill="#F8FAFC" dominant-baseline="central">{title}</text>
  <text x="120" y="1008" font-family="{font}" font-size="18" fill="#94A3B8" dominant-baseline="central">{subtitle}</text>

  <text x="1800" y="964" font-family="Roboto" font-size="24" font-weight="bold" fill="#E2E8F0" text-anchor="end" dominant-baseline="central">charts-rs</text>
  <text x="1800" y="1008" font-family="{font}" font-size="16" fill="#64748B" text-anchor="end" dominant-baseline="central">{brand_note}</text>
</svg>"##,
        cat_cx = 120.0 + cat_w * 0.5,
        font = escape_xml(font),
        category = escape_xml(category),
        counter = escape_xml(&counter),
        title = escape_xml(title),
        subtitle = escape_xml(subtitle),
        brand_note = escape_xml(brand_note),
    );

    let mut surf = rasterize_svg(&chrome_svg, None, None)?;
    let logo_surf = rasterize_svg_fit(logo_svg, logo_size, logo_size)?;
    blit_over(&mut surf, &logo_surf, logo_x, 947, 255);
    Ok(surf)
}

fn build_intro_layers(
    lang: Lang,
    font: &str,
    fallback_font: Option<&str>,
    logo_svg: &str,
) -> Result<Vec<AnimatedLayer>, Box<dyn std::error::Error>> {
    let (badge, tagline, pills): (&str, &str, [&str; 4]) = match lang {
        Lang::En => (
            "PURE RUST",
            "Charts & Diagrams for Rust, without a browser.",
            [
                "31 Charts + MultiChart",
                "8 Diagram Languages",
                "10 Built-in Themes",
                "< 1ms Pure-Rust SVG",
            ],
        ),
        Lang::Zh => (
            "纯 RUST",
            "无需浏览器的纯 Rust 图表与技术绘图库",
            [
                "31 种图表 + 组合图",
                "8 种文本绘图语言",
                "10 套内置主题配色",
                "< 1ms 纯 Rust 生成 SVG",
            ],
        ),
    };

    let mut layers = Vec::with_capacity(7);

    // Top Brand Header (y = 0..276): immediately visible at Frame 0 so video thumbnail is a full hero poster.
    let logo_surf = rasterize_svg_fit(logo_svg, 72, 72)?;
    let word_w = measure_mixed_width("Roboto", "charts-rs", 72.0);
    let badge_w = pill_width(font, badge, 14.0, 16.0).max(96.0);
    let lockup_w = logo_surf.width as f32 + 20.0 + word_w + 18.0 + badge_w;
    let start_x = (WIDTH as f32 - lockup_w) * 0.5;
    let word_x = start_x + logo_surf.width as f32 + 20.0;
    let badge_x = word_x + word_w + 18.0;

    let gap = 18.0_f32;
    let widths: Vec<f32> = pills
        .iter()
        .map(|p| pill_width(font, p, 16.0, 22.0).max(170.0))
        .collect();
    let total_pills_w: f32 = widths.iter().sum::<f32>() + gap * (widths.len() as f32 - 1.0);
    let mut px = (WIDTH as f32 - total_pills_w) * 0.5;
    let mut pills_svg = String::new();
    for (label, w) in pills.iter().zip(widths) {
        pills_svg.push_str(&format!(
            r##"<rect x="{px:.1}" y="196" width="{w:.1}" height="40" rx="20" fill="#131E36" stroke="#334155" stroke-width="1.4"/>
  <text x="{cx:.1}" y="216" font-family="{font}" font-size="16" font-weight="bold" fill="#E2E8F0" text-anchor="middle" dominant-baseline="central">{label}</text>
"##,
            cx = px + w * 0.5,
            font = escape_xml(font),
            label = escape_xml(label),
        ));
        px += w + gap;
    }

    let header_svg = format!(
        r##"<svg width="{WIDTH}" height="276" viewBox="0 0 {WIDTH} 276" xmlns="http://www.w3.org/2000/svg">
  <defs>
    <linearGradient id="intro_div" x1="0%" y1="0%" x2="100%" y2="0%">
      <stop offset="0%" stop-color="#1E293B"/>
      <stop offset="50%" stop-color="#334155"/>
      <stop offset="100%" stop-color="#1E293B"/>
    </linearGradient>
  </defs>
  <text x="{word_x:.1}" y="72" font-family="Roboto" font-size="72" font-weight="bold" fill="#F8FAFC" dominant-baseline="central">charts-rs</text>
  <rect x="{badge_x:.1}" y="57" width="{badge_w:.1}" height="34" rx="17" fill="#0F172A" stroke="#38BDF8" stroke-opacity="0.65" stroke-width="1.5"/>
  <text x="{badge_cx:.1}" y="74" font-family="{font}" font-size="14" font-weight="bold" fill="#7DD3FC" text-anchor="middle" dominant-baseline="central">{badge}</text>
  <text x="960" y="148" font-family="{font}" font-size="25" fill="#CBD5E1" text-anchor="middle" dominant-baseline="central">{tagline}</text>
  {pills_svg}
  <rect x="80" y="266" width="1760" height="2" rx="1" fill="url(#intro_div)"/>
</svg>"##,
        badge_cx = badge_x + badge_w * 0.5,
        font = escape_xml(font),
        badge = escape_xml(badge),
        tagline = escape_xml(tagline),
    );
    let mut header_surf = rasterize_svg(&header_svg, None, None)?;
    blit_over(
        &mut header_surf,
        &logo_surf,
        start_x.round() as i32,
        38,
        255,
    );
    layers.push(AnimatedLayer {
        x: 0,
        y: 0,
        surface: header_surf,
        delay_frames: 0,
        anim_frames: 0,
        lift_px: 0.0,
    });

    // 6-Chart Hero Showcase Wall (y = 294..1028, x = 80..1840): 3x2 Dark/Light checkerboard.
    let showcase_cards = [
        (
            build_mixed_bar_chart(THEME_GRAFANA)?,
            l("Dual-Axis Bar & Line", "双 Y 轴柱线混合图"),
        ),
        (
            load_gallery_svg("map_chart/basic_json.svg", fallback_font)?,
            l("GeoJSON Choropleth Map", "GeoJSON 分级填色地图"),
        ),
        (
            load_gallery_svg("chord_chart/gradient_json.svg", fallback_font)?,
            l("Gradient Chord Diagram", "渐变色和弦关系图"),
        ),
        (
            load_gallery_svg("mermaid_chart/flowchart_json.svg", fallback_font)?,
            l("Pure-Rust Mermaid", "纯 Rust Mermaid 流程图"),
        ),
        (
            load_gallery_svg("polar_bar_chart/radial_json.svg", fallback_font)?,
            l("Radial Polar Bar", "极坐标环形柱状图"),
        ),
        (
            load_gallery_svg("word_cloud_chart/basic_json.svg", fallback_font)?,
            l("Word Cloud · 40 Categories", "词云图 · 40 大类全覆盖"),
        ),
    ];

    let cw: u32 = 572;
    let ch: u32 = 355;
    let gap_x: i32 = 22;
    let gap_y: i32 = 24;
    let x0: i32 = 80;
    let y0: i32 = 294;

    for (idx, (svg, label)) in showcase_cards.into_iter().enumerate() {
        let col = (idx % 3) as i32;
        let row = (idx / 3) as i32;
        let card_surf = build_card_surface(cw, ch, &svg, Some(label.pick(lang)), None, lang, font)?;
        layers.push(AnimatedLayer {
            x: x0 + col * (cw as i32 + gap_x) - SHADOW_PAD,
            y: y0 + row * (ch as i32 + gap_y) - SHADOW_PAD,
            surface: card_surf,
            delay_frames: 0,
            anim_frames: 0,
            lift_px: 0.0,
        });
    }

    Ok(layers)
}

fn build_outro_layers(
    lang: Lang,
    font: &str,
    logo_svg: &str,
) -> Result<Vec<AnimatedLayer>, String> {
    let (headline, sub, cta): (&str, &str, &str) = match lang {
        Lang::En => (
            "Ship crisp SVG & PNG charts in pure Rust.",
            "31 Charts · 8 Diagram Languages · 10 Themes · 10 Source Transpilers",
            "github.com/vicanso/charts-rs   ·   charts.vicanso.dev",
        ),
        Lang::Zh => (
            "用纯 Rust 交付高清 SVG 与 PNG 图表",
            "31 种图表 · 8 种图语言 · 10 套主题 · 10 种源格式转译",
            "github.com/vicanso/charts-rs   ·   charts.vicanso.dev",
        ),
    };
    let cmd = "$ cargo add charts-rs --features \"cli\"";

    let mut layers = Vec::new();

    // Decorative ring
    let ring_svg = r##"<svg width="960" height="960" viewBox="0 0 960 960" xmlns="http://www.w3.org/2000/svg">
  <circle cx="480" cy="480" r="440" fill="none" stroke="#1E293B" stroke-width="1.2"/>
</svg>"##;
    layers.push(AnimatedLayer {
        x: 480,
        y: 60,
        surface: rasterize_svg(ring_svg, None, None)?,
        delay_frames: 0,
        anim_frames: 24,
        lift_px: 0.0,
    });

    // Layer 1: Logo + charts-rs lockup
    let logo_surf = rasterize_svg_fit(logo_svg, 96, 96)?;
    let word_svg = r##"<svg width="480" height="110" viewBox="0 0 480 110" xmlns="http://www.w3.org/2000/svg">
  <text x="0" y="55" font-family="Roboto" font-size="86" font-weight="bold" fill="#F8FAFC" dominant-baseline="central">charts-rs</text>
</svg>"##;
    let word_surf = rasterize_svg(word_svg, None, None)?;
    let word_w = measure_mixed_width("Roboto", "charts-rs", 86.0);
    let lockup_w = logo_surf.width as f32 + 26.0 + word_w;
    let lockup_x = ((WIDTH as f32 - lockup_w) * 0.5).round() as i32;
    layers.push(AnimatedLayer {
        x: lockup_x,
        y: 238,
        surface: logo_surf,
        delay_frames: 2,
        anim_frames: 22,
        lift_px: 20.0,
    });
    layers.push(AnimatedLayer {
        x: lockup_x + 96 + 26,
        y: 231,
        surface: word_surf,
        delay_frames: 4,
        anim_frames: 22,
        lift_px: 20.0,
    });

    // Layer 2: Headline
    let head_svg = format!(
        r##"<svg width="1400" height="54" viewBox="0 0 1400 54" xmlns="http://www.w3.org/2000/svg">
  <text x="700" y="27" font-family="{font}" font-size="32" fill="#CBD5E1" text-anchor="middle" dominant-baseline="central">{headline}</text>
</svg>"##,
        font = escape_xml(font),
        headline = escape_xml(headline),
    );
    layers.push(AnimatedLayer {
        x: (WIDTH as i32 - 1400) / 2,
        y: 382,
        surface: rasterize_svg(&head_svg, None, None)?,
        delay_frames: 8,
        anim_frames: 22,
        lift_px: 20.0,
    });

    // Layer 3: CLI pill
    let cmd_w = pill_width(font, cmd, 28.0, 48.0).max(860.0).ceil() as u32;
    let cmd_svg = format!(
        r##"<svg width="{cmd_w}" height="88" viewBox="0 0 {cmd_w} 88" xmlns="http://www.w3.org/2000/svg">
  <rect x="2" y="2" width="{rw}" height="84" rx="18" fill="#0B1325" stroke="#38BDF8" stroke-opacity="0.6" stroke-width="1.6"/>
  <text x="{cx}" y="44" font-family="{font}" font-size="28" font-weight="bold" fill="#7DD3FC" text-anchor="middle" dominant-baseline="central">{cmd}</text>
</svg>"##,
        rw = cmd_w - 4,
        cx = cmd_w as f32 * 0.5,
        font = escape_xml(font),
        cmd = escape_xml(cmd),
    );
    layers.push(AnimatedLayer {
        x: (WIDTH as i32 - cmd_w as i32) / 2,
        y: 486,
        surface: rasterize_svg(&cmd_svg, None, None)?,
        delay_frames: 14,
        anim_frames: 24,
        lift_px: 22.0,
    });

    // Layer 4: Subline + CTA
    let footer_svg = format!(
        r##"<svg width="1500" height="140" viewBox="0 0 1500 140" xmlns="http://www.w3.org/2000/svg">
  <text x="750" y="34" font-family="{font}" font-size="22" fill="#94A3B8" text-anchor="middle" dominant-baseline="central">{sub}</text>
  <text x="750" y="102" font-family="{font}" font-size="24" font-weight="bold" fill="#E2E8F0" text-anchor="middle" dominant-baseline="central">{cta}</text>
</svg>"##,
        font = escape_xml(font),
        sub = escape_xml(sub),
        cta = escape_xml(cta),
    );
    layers.push(AnimatedLayer {
        x: (WIDTH as i32 - 1500) / 2,
        y: 626,
        surface: rasterize_svg(&footer_svg, None, None)?,
        delay_frames: 20,
        anim_frames: 22,
        lift_px: 18.0,
    });

    Ok(layers)
}

fn build_mixed_bar_chart(theme: &str) -> Result<String, Box<dyn std::error::Error>> {
    let mut bar_chart = BarChart::new_with_theme(
        vec![
            ("Evaporation", vec![2.0, 4.9, 7.0, 23.2, 25.6, 76.7, 135.6]).into(),
            (
                "Precipitation",
                vec![2.6, 5.9, 9.0, 26.4, 28.7, 70.7, 175.6],
            )
                .into(),
            ("Temperature", vec![2.0, 2.2, 3.3, 4.5, 6.3, 10.2, 20.3]).into(),
        ],
        vec![
            "Mon".to_string(),
            "Tue".to_string(),
            "Wed".to_string(),
            "Thu".to_string(),
            "Fri".to_string(),
            "Sat".to_string(),
            "Sun".to_string(),
        ],
        theme,
    );
    bar_chart.title.text = "Mixed Line and Bar".to_string();
    bar_chart.legend.margin = Some(ChartBox {
        top: bar_chart.title.height,
        bottom: 5.0,
        ..Default::default()
    });
    bar_chart.series_list[2].category = Some(SeriesCategory::Line);
    bar_chart.series_list[2].y_axis_index = 1;
    bar_chart.series_list[2].label_show = true;
    bar_chart.x_axis.name_rotate = 0.785;
    bar_chart
        .y_axis_configs
        .push(bar_chart.y_axis_configs[0].clone());
    bar_chart.y_axis_configs[0].formatter = Some("{c} ml".to_string());
    bar_chart.y_axis_configs[1].formatter = Some("{c} °C".to_string());
    Ok(bar_chart.svg()?)
}

fn grid_2x2_cards<'a>(
    items: [(&str, Localized<'a>); 4],
    fallback_font: Option<&str>,
) -> Result<Vec<CardSpec<'a>>, Box<dyn std::error::Error>> {
    let gap = 24;
    let cw = (STAGE_W - gap as u32) / 2; // 828
    let ch = (STAGE_H - gap as u32) / 2; // 383
    let mut cards = Vec::with_capacity(4);
    for (idx, (rel, badge)) in items.into_iter().enumerate() {
        let col = (idx % 2) as i32;
        let row = (idx / 2) as i32;
        cards.push(CardSpec {
            x: STAGE_X + col * (cw as i32 + gap),
            y: STAGE_Y + row * (ch as i32 + gap),
            w: cw,
            h: ch,
            svg: load_gallery_svg(rel, fallback_font)?,
            badge: Some(badge),
            theme_badge: None,
            delay_frames: idx * 5, // ~83ms stagger
        });
    }
    Ok(cards)
}

fn grid_3x2_cards<'a>(
    items: [(&str, Localized<'a>); 6],
    fallback_font: Option<&str>,
) -> Result<Vec<CardSpec<'a>>, Box<dyn std::error::Error>> {
    let gap = 24;
    let cw = (STAGE_W - gap as u32 * 2) / 3; // 544
    let ch = (STAGE_H - gap as u32) / 2; // 383
    let mut cards = Vec::with_capacity(6);
    for (idx, (rel, badge)) in items.into_iter().enumerate() {
        let col = (idx % 3) as i32;
        let row = (idx / 3) as i32;
        cards.push(CardSpec {
            x: STAGE_X + col * (cw as i32 + gap),
            y: STAGE_Y + row * (ch as i32 + gap),
            w: cw,
            h: ch,
            svg: load_gallery_svg(rel, fallback_font)?,
            badge: Some(badge),
            theme_badge: None,
            delay_frames: idx * 4, // ~66ms wave stagger
        });
    }
    Ok(cards)
}

fn hero_card<'a>(svg: String) -> Vec<CardSpec<'a>> {
    vec![CardSpec {
        x: STAGE_X,
        y: STAGE_Y,
        w: STAGE_W,
        h: STAGE_H,
        svg,
        badge: None,
        theme_badge: None,
        delay_frames: 0,
    }]
}

const fn l<'a>(en: &'a str, zh: &'a str) -> Localized<'a> {
    Localized { en, zh }
}

fn build_storyboard<'a>(
    lang: Lang,
    font: &str,
    fallback_font: Option<&str>,
    logo_svg: &str,
) -> Result<Vec<SceneSpec<'a>>, Box<dyn std::error::Error>> {
    let mut scenes = Vec::with_capacity(17);

    // Scene 0: Multi-Chart Hero Showcase Opening (fully settled at Frame 0 for poster thumbnail)
    scenes.push(SceneSpec {
        duration_secs: 2.80,
        is_content: false,
        category: l("", ""),
        title: l("", ""),
        subtitle: l("", ""),
        body: SceneBody::Layers(build_intro_layers(lang, font, fallback_font, logo_svg)?),
    });

    // Scene 1: Hero — Dual-Axis Combo Bar & Line
    scenes.push(SceneSpec {
        duration_secs: 2.00,
        is_content: true,
        category: l("CORE CHARTS", "基础图表"),
        title: l("Mixed Line & Dual-Axis Bar", "柱线混合双 Y 轴图表"),
        subtitle: l(
            "Combine bar and line series with independent left/right scales",
            "柱状与折线系列混排，支持左右独立刻度与单位格式化",
        ),
        body: SceneBody::Cards(hero_card(build_mixed_bar_chart(THEME_GRAFANA)?)),
    });

    // Scene 2: 2x2 Grid — Core Business Charts
    scenes.push(SceneSpec {
        duration_secs: 2.80,
        is_content: true,
        category: l("CORE CHARTS", "基础图表"),
        title: l(
            "Bar, Horizontal, Line & Pie Variants",
            "柱状、水平、折线与饼图变体",
        ),
        subtitle: l(
            "Hand-drawn sketch bars, dumbbells, bump rankings, and nested donuts",
            "支持手绘风格柱图、哑铃对比图、排名曲线及嵌套环形饼图",
        ),
        body: SceneBody::Cards(grid_2x2_cards(
            [
                (
                    "bar_chart/sketch_json.svg",
                    l("Bar · Hand-Drawn Sketch", "柱状图 · 手绘风格"),
                ),
                (
                    "horizontal_bar_chart/dumbbell_json.svg",
                    l("Horizontal Bar · Dumbbell", "水平柱状图 · 哑铃对比"),
                ),
                (
                    "line_chart/bump_json.svg",
                    l("Line · Bump Ranking", "折线图 · 排名演变"),
                ),
                (
                    "pie_chart/nested_json.svg",
                    l("Pie · Nested Donut", "饼图 · 嵌套环形"),
                ),
            ],
            fallback_font,
        )?),
    });

    // Scene 3: Hero — Scatter & 2D Density Contours
    scenes.push(SceneSpec {
        duration_secs: 2.00,
        is_content: true,
        category: l("STATISTICAL", "统计分析"),
        title: l(
            "Scatter & 2D KDE Density Contours",
            "散点图与二维核密度等高线",
        ),
        subtitle: l(
            "Automatic KDE contour bands over multi-group scatter distributions",
            "在多分组散点上自动叠加二维核密度等高线区间",
        ),
        body: SceneBody::Cards(hero_card(load_gallery_svg(
            "scatter_chart/contour.svg",
            fallback_font,
        )?)),
    });

    // Scene 4: 2x2 Grid — Financial & Statistical Analytics
    scenes.push(SceneSpec {
        duration_secs: 2.80,
        is_content: true,
        category: l("FINANCIAL & STATS", "金融与统计"),
        title: l(
            "Candlesticks, Violins, Histograms & Waterfalls",
            "K 线、小提琴、直方与瀑布图",
        ),
        subtitle: l(
            "OHLC candlesticks with moving averages, distribution overlays, and bridges",
            "开盘收盘蜡烛图、核密度小提琴、分布叠加直方图与财务拆解瀑布图",
        ),
        body: SceneBody::Cards(grid_2x2_cards(
            [
                (
                    "candlestick_chart/basic_json.svg",
                    l("Candlestick · OHLC + MA", "K 线图 · 蜡烛与均线"),
                ),
                (
                    "box_plot_chart/violin_json.svg",
                    l("Box Plot · Violin Distribution", "箱线图 · 小提琴分布"),
                ),
                (
                    "histogram_chart/overlay_json.svg",
                    l("Histogram · Distribution Overlay", "直方图 · 密度叠加"),
                ),
                (
                    "waterfall_chart/grafana_json.svg",
                    l("Waterfall · Financial Bridge", "瀑布图 · 财务拆解"),
                ),
            ],
            fallback_font,
        )?),
    });

    // Scene 5: Hero — Gradient Chord Diagram
    scenes.push(SceneSpec {
        duration_secs: 2.00,
        is_content: true,
        category: l("FLOW & RELATIONS", "关系与流向"),
        title: l("Gradient Chord Diagram", "渐变色和弦关系图"),
        subtitle: l(
            "Directed pairwise flows rendered with smooth linear-gradient ribbons",
            "用渐变色带精准展示实体之间的双向流量分布",
        ),
        body: SceneBody::Cards(hero_card(load_gallery_svg(
            "chord_chart/gradient_json.svg",
            fallback_font,
        )?)),
    });

    // Scene 6: 3x2 Grid — Flows, Hierarchies & Networks
    scenes.push(SceneSpec {
        duration_secs: 3.20,
        is_content: true,
        category: l("FLOWS & HIERARCHIES", "流向与层级网络"),
        title: l(
            "Sankey, Sunburst, Treemap, Tree, Graph & Parallel",
            "桑基、旭日、树图、网络与平行坐标",
        ),
        subtitle: l(
            "Multi-stage resource flows, radial hierarchies, and high-dimensional axes",
            "涵盖多级流向布局、径向树与旭日层叠、关联网络及多维平行坐标",
        ),
        body: SceneBody::Cards(grid_3x2_cards(
            [
                (
                    "sankey_chart/integration_json.svg",
                    l("Sankey Flow", "桑基流向图"),
                ),
                ("sunburst_chart/grafana_json.svg", l("Sunburst", "旭日图")),
                ("treemap_chart/grafana_json.svg", l("Treemap", "矩形树图")),
                ("tree_chart/radial_json.svg", l("Radial Tree", "径向树图")),
                (
                    "graph_chart/integration_json.svg",
                    l("Relation Graph", "关系网络图"),
                ),
                (
                    "parallel_chart/integration_json.svg",
                    l("Parallel Coordinates", "平行坐标图"),
                ),
            ],
            fallback_font,
        )?),
    });

    // Scene 7: 3x2 Grid — Radial, Matrix & Time Series
    scenes.push(SceneSpec {
        duration_secs: 3.20,
        is_content: true,
        category: l("RADIAL & TIME SERIES", "极坐标与时序"),
        title: l(
            "Polar Bar, Radar, Heatmap, Theme River & Gantt",
            "极坐标、雷达、热力、河流与甘特图",
        ),
        subtitle: l(
            "Concentric progress arcs, matrix density, stacked streams, and schedules",
            "支持同心圆弧进度、二维矩阵热力、河流流变、甘特排期与面积堆叠",
        ),
        body: SceneBody::Cards(grid_3x2_cards(
            [
                (
                    "polar_bar_chart/radial_json.svg",
                    l("Radial Polar Bar", "极坐标环形柱"),
                ),
                ("radar_chart/circle.svg", l("Circular Radar", "圆形雷达图")),
                (
                    "heatmap_chart/basic_grafana_json.svg",
                    l("Heatmap", "热力图"),
                ),
                (
                    "theme_river_chart/integration_json.svg",
                    l("Theme River", "主题河流图"),
                ),
                (
                    "gantt_chart/basic_json.svg",
                    l("Gantt Schedule", "甘特排期图"),
                ),
                (
                    "line_chart/stacked_area_json.svg",
                    l("Stacked Area", "堆叠面积图"),
                ),
            ],
            fallback_font,
        )?),
    });

    // Scene 8: 3x2 Grid — Geospatial, KPI & Text Analytics
    scenes.push(SceneSpec {
        duration_secs: 3.20,
        is_content: true,
        category: l("GEOSPATIAL & KPI", "地理空间与指标"),
        title: l(
            "Maps, Geo Flows, Gauges, Funnel, Bullet & Word Cloud",
            "地图、流向线、仪表盘、漏斗与词云",
        ),
        subtitle: l(
            "Pure-Rust GeoJSON projection, multi-ring gauges, conversion funnels & tags",
            "原生 GeoJSON 地图投影与轨迹线、多环仪表盘、转化漏斗及词云图",
        ),
        body: SceneBody::Cards(grid_3x2_cards(
            [
                ("map_chart/basic_json.svg", l("GeoJSON Map", "GeoJSON 地图")),
                ("lines_chart/flows.svg", l("Geo Flow Lines", "地理流向线")),
                (
                    "gauge_chart/rings_json.svg",
                    l("Multi-Ring Gauge", "多环仪表盘"),
                ),
                (
                    "funnel_chart/grafana_json.svg",
                    l("Conversion Funnel", "转化漏斗图"),
                ),
                ("bullet_chart/basic_json.svg", l("Bullet KPI", "子弹目标图")),
                ("word_cloud_chart/basic_json.svg", l("Word Cloud", "词云图")),
            ],
            fallback_font,
        )?),
    });

    // Scene 9: Asymmetric Bento — MultiChart & Wide Dashboard Widgets
    scenes.push(SceneSpec {
        duration_secs: 3.00,
        is_content: true,
        category: l("DASHBOARD & COMPOSITE", "组合图与看板组件"),
        title: l(
            "MultiChart, Stat Cards, Calendar, Timeline & Tables",
            "多图组合、指标卡、日历、时间线与表格",
        ),
        subtitle: l(
            "Compose multiple charts into one SVG alongside KPI stats and sparkline tables",
            "支持多图自由网格拼合，并内置 KPI 指标卡、贡献日历、时间线与微图表表格",
        ),
        body: SceneBody::Cards(vec![
            CardSpec {
                x: STAGE_X,
                y: STAGE_Y,
                w: 780,
                h: STAGE_H,
                svg: load_gallery_svg("multi_chart/grid_json.svg", fallback_font)?,
                badge: Some(l("MultiChart · Grid Composition", "组合图 · 多图网格排布")),
                theme_badge: None,
                delay_frames: 0,
            },
            CardSpec {
                x: STAGE_X + 780 + 24,
                y: STAGE_Y,
                w: 876,
                h: 182,
                svg: load_gallery_svg("stat_chart/dark_json.svg", fallback_font)?,
                badge: Some(l("Stat KPI Cards", "指标卡")),
                theme_badge: None,
                delay_frames: 4,
            },
            CardSpec {
                x: STAGE_X + 780 + 24,
                y: STAGE_Y + 182 + 20,
                w: 876,
                h: 182,
                svg: load_gallery_svg("calendar_chart/grafana_json.svg", fallback_font)?,
                badge: Some(l("Calendar Heatmap", "日历热力图")),
                theme_badge: None,
                delay_frames: 8,
            },
            CardSpec {
                x: STAGE_X + 780 + 24,
                y: STAGE_Y + (182 + 20) * 2,
                w: 876,
                h: 182,
                svg: load_gallery_svg("timeline_chart/dark_json.svg", fallback_font)?,
                badge: Some(l("Milestone Timeline", "里程碑时间线")),
                theme_badge: None,
                delay_frames: 12,
            },
            CardSpec {
                x: STAGE_X + 780 + 24,
                y: STAGE_Y + (182 + 20) * 3,
                w: 876,
                h: 182,
                svg: load_gallery_svg("table_chart/sparkline_json.svg", fallback_font)?,
                badge: Some(l("Sparkline Table", "微图表数据表")),
                theme_badge: None,
                delay_frames: 16,
            },
        ]),
    });

    // Scene 10: Hero — Pure-Rust Mermaid Flowchart
    scenes.push(SceneSpec {
        duration_secs: 2.20,
        is_content: true,
        category: l("DIAGRAM LANGUAGES (1/5)", "图语言引擎 (1/5)"),
        title: l(
            "Mermaid Flowchart · Pure Rust, Zero JS",
            "Mermaid 流程图 · 纯 Rust 原生渲染",
        ),
        subtitle: l(
            "Orthogonal port routing, nested subgraphs, cylinders, and custom node styles",
            "无需浏览器与 Node.js，原生解析并输出正交路由、子图容器与圆柱节点",
        ),
        body: SceneBody::Cards(hero_card(load_gallery_svg(
            "mermaid_chart/flowchart_json.svg",
            fallback_font,
        )?)),
    });

    // Scene 11: 2x2 Grid — 19 Pure-Rust Mermaid Diagrams
    scenes.push(SceneSpec {
        duration_secs: 2.90,
        is_content: true,
        category: l("DIAGRAM LANGUAGES (2/5)", "图语言引擎 (2/5)"),
        title: l(
            "19 Mermaid Diagram Types Built In",
            "内置 19 种 Mermaid 图表类型",
        ),
        subtitle: l(
            "Sequence, class, mindmap, architecture, ER, state, gitGraph, kanban & more",
            "全面覆盖时序图、类图、思维导图、架构图、ER 图、状态图与看板等",
        ),
        body: SceneBody::Cards(grid_2x2_cards(
            [
                (
                    "mermaid_chart/sequence_lifecycle_json.svg",
                    l("Mermaid · Sequence", "Mermaid · 时序图"),
                ),
                (
                    "mermaid_chart/class_json.svg",
                    l("Mermaid · Class", "Mermaid · 类图"),
                ),
                (
                    "mermaid_chart/mindmap_json.svg",
                    l("Mermaid · Mindmap", "Mermaid · 思维导图"),
                ),
                (
                    "mermaid_chart/architecture_json.svg",
                    l("Mermaid · Architecture", "Mermaid · 架构图"),
                ),
            ],
            fallback_font,
        )?),
    });

    // Scene 12: 2-Row Wide Stack — Graphviz DOT & D2
    scenes.push(SceneSpec {
        duration_secs: 2.70,
        is_content: true,
        category: l("DIAGRAM LANGUAGES (3/5)", "图语言引擎 (3/5)"),
        title: l(
            "Graphviz DOT & D2 Declarative Diagrams",
            "Graphviz DOT 与 D2 声明式绘图",
        ),
        subtitle: l(
            "Sugiyama layered digraphs, neato/circo networks, and D2 nested containers",
            "纯 Rust 实现 DOT 分层有向图、力导向网络及 D2 多层容器架构图",
        ),
        body: SceneBody::Cards(vec![
            CardSpec {
                x: STAGE_X,
                y: STAGE_Y,
                w: STAGE_W,
                h: 383,
                svg: load_gallery_svg("dot_chart/digraph_architecture.svg", fallback_font)?,
                badge: Some(l(
                    "Graphviz DOT · Sugiyama Digraph",
                    "Graphviz DOT · 有向架构图",
                )),
                theme_badge: None,
                delay_frames: 0,
            },
            CardSpec {
                x: STAGE_X,
                y: STAGE_Y + 383 + 24,
                w: STAGE_W,
                h: 383,
                svg: load_gallery_svg("d2_chart/architecture.svg", fallback_font)?,
                badge: Some(l("D2 · Declarative Architecture", "D2 · 声明式架构图")),
                theme_badge: None,
                delay_frames: 6,
            },
        ]),
    });

    // Scene 13: 2-Col Side-by-Side — C4 Architecture & DBML ER Schema
    scenes.push(SceneSpec {
        duration_secs: 2.70,
        is_content: true,
        category: l("DIAGRAM LANGUAGES (4/5)", "图语言引擎 (4/5)"),
        title: l(
            "C4 Architecture & DBML Database ER",
            "C4 系统架构与 DBML 数据库模型",
        ),
        subtitle: l(
            "Structurizr / Mermaid / PlantUML C4 models alongside DBML schema tables",
            "兼容 Structurizr / Mermaid / PlantUML C4 语法与 DBML 实体关系自动布局",
        ),
        body: SceneBody::Cards(vec![
            CardSpec {
                x: STAGE_X,
                y: STAGE_Y,
                w: 828,
                h: STAGE_H,
                svg: load_gallery_svg("c4_chart/plantuml_deployment.svg", fallback_font)?,
                badge: Some(l("C4 · Deployment Architecture", "C4 · 系统部署架构")),
                theme_badge: None,
                delay_frames: 0,
            },
            CardSpec {
                x: STAGE_X + 828 + 24,
                y: STAGE_Y,
                w: 828,
                h: STAGE_H,
                svg: load_gallery_svg("dbml_chart/ecommerce.svg", fallback_font)?,
                badge: Some(l("DBML · E-Commerce ER Schema", "DBML · 数据库 ER 模型")),
                theme_badge: None,
                delay_frames: 6,
            },
        ]),
    });

    // Scene 14: 3-Column Bento — PlantUML, WaveDrom & svgbob
    scenes.push(SceneSpec {
        duration_secs: 2.90,
        is_content: true,
        category: l("DIAGRAM LANGUAGES (5/5)", "图语言引擎 (5/5)"),
        title: l(
            "PlantUML, WaveDrom Timing & svgbob ASCII",
            "PlantUML、WaveDrom 时序与 svgbob",
        ),
        subtitle: l(
            "UML diagrams, digital hardware waveforms/registers, and ASCII-to-SVG art",
            "覆盖 UML 序列与活动图、芯片时序波形/位域寄存器及 ASCII 文本转 SVG",
        ),
        body: SceneBody::Cards(vec![
            CardSpec {
                x: STAGE_X,
                y: STAGE_Y,
                w: 544,
                h: STAGE_H,
                svg: load_gallery_svg("plantuml_chart/sequence.svg", fallback_font)?,
                badge: Some(l("PlantUML · Sequence", "PlantUML · 序列图")),
                theme_badge: None,
                delay_frames: 0,
            },
            CardSpec {
                x: STAGE_X + 544 + 24,
                y: STAGE_Y,
                w: 544,
                h: STAGE_H,
                svg: load_gallery_svg("wavedrom_chart/axi_handshake.svg", fallback_font)?,
                badge: Some(l("WaveDrom · AXI Timing", "WaveDrom · 时序波形")),
                theme_badge: None,
                delay_frames: 5,
            },
            CardSpec {
                x: STAGE_X + (544 + 24) * 2,
                y: STAGE_Y,
                w: 544,
                h: 383,
                svg: load_gallery_svg("svgbob_chart/architecture.svg", fallback_font)?,
                badge: Some(l("svgbob · ASCII Architecture", "svgbob · ASCII 架构图")),
                theme_badge: None,
                delay_frames: 10,
            },
            CardSpec {
                x: STAGE_X + (544 + 24) * 2,
                y: STAGE_Y + 383 + 24,
                w: 544,
                h: 383,
                svg: load_gallery_svg("wavedrom_chart/csr_bitfield.svg", fallback_font)?,
                badge: Some(l("WaveDrom · CSR Bitfield", "WaveDrom · 寄存器位域")),
                theme_badge: None,
                delay_frames: 15,
            },
        ]),
    });

    // Scene 15: Rapid Theme Switching Montage
    let theme_variants = [
        THEME_DARK,
        THEME_LIGHT,
        THEME_SHADCN,
        THEME_GRAFANA,
        THEME_CHALK,
        THEME_VINTAGE,
    ]
    .into_iter()
    .map(|theme_name| {
        Ok(ThemeFrameSpec {
            theme_name,
            svg: build_mixed_bar_chart(theme_name)?,
        })
    })
    .collect::<Result<Vec<_>, Box<dyn std::error::Error>>>()?;

    scenes.push(SceneSpec {
        duration_secs: 3.30,
        is_content: true,
        category: l("10 BUILT-IN THEMES", "10 套内置主题"),
        title: l("Instant Theme Switching", "一键切换整图主题配色"),
        subtitle: l(
            "One chart definition rendered across dark, light, and editorial palettes",
            "同一份图表定义无缝切换暗色、亮色、Grafana、shadcn 及出版级配色",
        ),
        body: SceneBody::ThemeMontage {
            x: STAGE_X,
            y: STAGE_Y,
            w: STAGE_W,
            h: STAGE_H,
            variants: theme_variants,
        },
    });

    // Scene 16: Outro CTA
    scenes.push(SceneSpec {
        duration_secs: 3.00,
        is_content: false,
        category: l("", ""),
        title: l("", ""),
        subtitle: l("", ""),
        body: SceneBody::Layers(build_outro_layers(lang, font, logo_svg)?),
    });

    Ok(scenes)
}

fn prepare_scene(
    scene: SceneSpec<'_>,
    scene_idx: usize,
    total_content_scenes: usize,
    backdrop: &Surface,
    lang: Lang,
    font: &str,
    logo_svg: &str,
) -> Result<PreparedScene, Box<dyn std::error::Error>> {
    let total_frames = ((scene.duration_secs * FPS as f32).round() as usize).max(TRANS_FRAMES + 2);
    // `scene_idx` tracks content-scene numbering, so `0` with `!scene.is_content` uniquely identifies Scene 0.
    let intro_shimmer = !scene.is_content && scene_idx == 0;
    let mut base = backdrop.clone();

    if scene.is_content {
        let chrome = build_content_chrome_surface(
            &scene,
            scene_idx,
            total_content_scenes,
            lang,
            font,
            logo_svg,
        )?;
        blit_over(&mut base, &chrome, 0, 0, 255);
    }

    let kind = match scene.body {
        SceneBody::Layers(layers) => {
            let settle_frame = layers
                .iter()
                .map(|l| l.delay_frames + l.anim_frames)
                .max()
                .unwrap_or(0);
            PreparedKind::Layers {
                layers,
                settle_frame,
            }
        }
        SceneBody::Cards(cards) => {
            let mut layers = Vec::with_capacity(cards.len());
            for card in cards {
                let card_surf = build_card_surface(
                    card.w,
                    card.h,
                    &card.svg,
                    card.badge.as_ref().map(|b| b.pick(lang)),
                    card.theme_badge,
                    lang,
                    font,
                )?;
                layers.push(AnimatedLayer {
                    x: card.x - SHADOW_PAD,
                    y: card.y - SHADOW_PAD,
                    surface: card_surf,
                    delay_frames: card.delay_frames,
                    anim_frames: 25, // ~0.42s entrance
                    lift_px: 26.0,
                });
            }
            let settle_frame = layers
                .iter()
                .map(|l| l.delay_frames + l.anim_frames)
                .max()
                .unwrap_or(0);
            PreparedKind::Layers {
                layers,
                settle_frame,
            }
        }
        SceneBody::ThemeMontage {
            x,
            y,
            w,
            h,
            variants,
        } => {
            let frames_per_variant = (total_frames / variants.len()).max(12);
            let mut surfs = Vec::with_capacity(variants.len());
            for v in variants {
                surfs.push(build_card_surface(
                    w,
                    h,
                    &v.svg,
                    None,
                    Some(v.theme_name),
                    lang,
                    font,
                )?);
            }
            PreparedKind::ThemeMontage {
                x: x - SHADOW_PAD,
                y: y - SHADOW_PAD,
                variants: surfs,
                frames_per_variant,
                fade_frames: 7, // ~0.12s crisp theme morph
                enter_frames: 22,
            }
        }
    };

    Ok(PreparedScene {
        total_frames,
        is_content: scene.is_content,
        intro_shimmer,
        base,
        kind,
        settled_cache: None,
    })
}

impl PreparedScene {
    fn render_frame(&mut self, local_frame: usize, progress: f32, out: &mut Surface) {
        match &self.kind {
            PreparedKind::Layers {
                layers,
                settle_frame,
            } => {
                if local_frame >= *settle_frame {
                    if let Some(cached) = &self.settled_cache {
                        out.data.copy_from_slice(&cached.data);
                    } else {
                        let mut settled = self.base.clone();
                        for layer in layers {
                            blit_over(&mut settled, &layer.surface, layer.x, layer.y, 255);
                        }
                        out.data.copy_from_slice(&settled.data);
                        self.settled_cache = Some(settled);
                    }
                } else {
                    out.data.copy_from_slice(&self.base.data);
                    for layer in layers {
                        if local_frame < layer.delay_frames {
                            continue;
                        }
                        let elapsed = local_frame - layer.delay_frames;
                        let t = if layer.anim_frames <= 1 {
                            1.0
                        } else {
                            (elapsed as f32 / layer.anim_frames as f32).min(1.0)
                        };
                        let e = ease_out_cubic(t);
                        let dy = ((1.0 - e) * layer.lift_px).round() as i32;
                        let alpha = (e * 255.0).round() as u8;
                        blit_over(out, &layer.surface, layer.x, layer.y + dy, alpha);
                    }
                }
            }
            PreparedKind::ThemeMontage {
                x,
                y,
                variants,
                frames_per_variant,
                fade_frames,
                enter_frames,
            } => {
                out.data.copy_from_slice(&self.base.data);
                let count = variants.len();
                let slot = (local_frame / *frames_per_variant).min(count - 1);
                let in_slot = local_frame - slot * *frames_per_variant;

                if slot == 0 {
                    let t = if *enter_frames <= 1 {
                        1.0
                    } else {
                        (local_frame as f32 / *enter_frames as f32).min(1.0)
                    };
                    let e = ease_out_cubic(t);
                    let dy = ((1.0 - e) * 26.0).round() as i32;
                    let alpha = (e * 255.0).round() as u8;
                    blit_over(out, &variants[0], *x, *y + dy, alpha);
                } else if in_slot < *fade_frames {
                    let alpha_curr =
                        (((in_slot + 1) as f32 / (*fade_frames + 1) as f32) * 255.0).round() as u8;
                    blit_over(out, &variants[slot - 1], *x, *y, 255);
                    blit_over(out, &variants[slot], *x, *y, alpha_curr);
                } else {
                    blit_over(out, &variants[slot], *x, *y, 255);
                }
            }
        }

        if self.intro_shimmer {
            draw_intro_shimmer(out, local_frame, self.total_frames);
        }
        if self.is_content {
            draw_progress_bar(out, progress);
        }
    }

    fn keyframe_local_frame(&self) -> usize {
        match &self.kind {
            PreparedKind::Layers { settle_frame, .. } => (*settle_frame).min(self.total_frames - 1),
            PreparedKind::ThemeMontage {
                variants,
                frames_per_variant,
                ..
            } => {
                // Capture the vibrant Grafana or Dark settled state cleanly
                let idx = 3.min(variants.len() - 1);
                (idx * *frames_per_variant + 12).min(self.total_frames - 1)
            }
        }
    }
}

fn save_keyframe_png(
    scene: &mut PreparedScene,
    scene_idx: usize,
    progress: f32,
    frames_dir: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut frame = Surface::new(WIDTH, HEIGHT);
    let kf = scene.keyframe_local_frame();
    scene.render_frame(kf, progress, &mut frame);
    let path = frames_dir.join(format!("scene_{scene_idx:02}.png"));
    image::save_buffer(&path, &frame.data, WIDTH, HEIGHT, image::ColorType::Rgba8)?;
    Ok(())
}

fn content_progress(
    global_frame: usize,
    first_content_frame: usize,
    last_content_frame: usize,
) -> f32 {
    if global_frame <= first_content_frame {
        return 0.02;
    }
    if global_frame >= last_content_frame {
        return 1.0;
    }
    let span = (last_content_frame - first_content_frame).max(1) as f32;
    (0.02 + 0.98 * ((global_frame - first_content_frame) as f32 / span)).clamp(0.02, 1.0)
}

fn stream_encode_mp4(
    scenes: &mut [PreparedScene],
    out_path: &Path,
    frames_dir: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    if scenes.len() < 2 {
        return Err("need at least 2 scenes to encode video".into());
    }
    if let Some(parent) = out_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }

    // Compute exact global frame start offsets with 0.30s (18-frame) overlaps.
    let mut starts = Vec::with_capacity(scenes.len());
    let mut cursor = 0_usize;
    for (idx, s) in scenes.iter().enumerate() {
        starts.push(cursor);
        if idx + 1 < scenes.len() {
            cursor += s.total_frames - TRANS_FRAMES;
        } else {
            cursor += s.total_frames;
        }
    }
    let total_video_frames = cursor;

    let first_content_idx = scenes.iter().position(|s| s.is_content).unwrap_or(0);
    let last_content_idx = scenes
        .iter()
        .rposition(|s| s.is_content)
        .unwrap_or(scenes.len() - 1);
    let first_content_frame = starts[first_content_idx];
    let last_content_frame =
        starts[last_content_idx] + scenes[last_content_idx].total_frames.saturating_sub(1);

    for (idx, scene) in scenes.iter_mut().enumerate() {
        let p = content_progress(
            starts[idx] + scene.keyframe_local_frame(),
            first_content_frame,
            last_content_frame,
        );
        save_keyframe_png(scene, idx, p, frames_dir)?;
    }
    println!(
        "Saved {} scene keyframe PNGs into {}",
        scenes.len(),
        frames_dir.display()
    );

    let mut child = Command::new("ffmpeg")
        .arg("-y")
        .arg("-f")
        .arg("rawvideo")
        .arg("-pix_fmt")
        .arg("rgba")
        .arg("-s")
        .arg(format!("{WIDTH}x{HEIGHT}"))
        .arg("-r")
        .arg(format!("{FPS}"))
        .arg("-i")
        .arg("-")
        .arg("-c:v")
        .arg("libx264")
        .arg("-preset")
        .arg("medium")
        .arg("-crf")
        .arg("17")
        .arg("-pix_fmt")
        .arg("yuv420p")
        .arg("-movflags")
        .arg("+faststart")
        .arg(out_path)
        .stdin(Stdio::piped())
        .spawn()?;

    let stdin = child
        .stdin
        .take()
        .ok_or("failed to open ffmpeg stdin pipe")?;
    let mut writer = BufWriter::with_capacity(4 * 1024 * 1024, stdin);

    let mut buf_a = Surface::new(WIDTH, HEIGHT);
    let mut buf_b = Surface::new(WIDTH, HEIGHT);
    let mut mix = Surface::new(WIDTH, HEIGHT);

    for idx in 0..scenes.len() {
        let s_start = starts[idx];
        let s_len = scenes[idx].total_frames;
        let has_prev = idx > 0;
        let has_next = idx + 1 < scenes.len();

        let body_start = if has_prev { TRANS_FRAMES } else { 0 };
        let body_end = if has_next {
            s_len - TRANS_FRAMES
        } else {
            s_len
        };

        // Main solo frames for scene `idx`
        for lf in body_start..body_end {
            let gf = s_start + lf;
            let p = content_progress(gf, first_content_frame, last_content_frame);
            scenes[idx].render_frame(lf, p, &mut buf_a);
            writer.write_all(&buf_a.data)?;
        }

        // Crossfade tail of scene `idx` into head of scene `idx + 1`
        if has_next {
            let next_idx = idx + 1;
            let (left, right) = scenes.split_at_mut(next_idx);
            let curr_scene = &mut left[idx];
            let next_scene = &mut right[0];
            let next_start = starts[next_idx];

            for step in 0..TRANS_FRAMES {
                let lf_curr = (s_len - TRANS_FRAMES) + step;
                let lf_next = step;
                let gf = next_start + step;
                let p = content_progress(gf, first_content_frame, last_content_frame);

                curr_scene.render_frame(lf_curr, p, &mut buf_a);
                next_scene.render_frame(lf_next, p, &mut buf_b);

                let alpha_b =
                    (((step + 1) as f32 / (TRANS_FRAMES + 1) as f32) * 255.0).round() as u8;
                blend_frames(&mut mix.data, &buf_a.data, &buf_b.data, alpha_b);
                writer.write_all(&mix.data)?;
            }
        }
    }

    writer.flush()?;
    drop(writer);

    let status = child.wait()?;
    if !status.success() {
        return Err(format!("ffmpeg exited with status {status}").into());
    }

    let dur_secs = total_video_frames as f32 / FPS as f32;
    println!(
        "Encoded {} ({:.2}s, {} frames @ {}fps, {} scenes)",
        out_path.display(),
        dur_secs,
        total_video_frames,
        FPS,
        scenes.len()
    );
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = parse_args()?;
    let (ui_font, fallback_font) = setup_font_family(args.font.as_deref())?;
    let logo_svg = load_gallery_svg("logo.svg", fallback_font.as_deref())?;

    let storyboard = build_storyboard(args.lang, &ui_font, fallback_font.as_deref(), &logo_svg)?;
    let total_content_scenes = storyboard.iter().filter(|s| s.is_content).count();
    let backdrop = build_backdrop_surface()?;

    let mut prepared = Vec::with_capacity(storyboard.len());
    let mut content_num = 0_usize;
    for scene in storyboard {
        if scene.is_content {
            content_num += 1;
        }
        prepared.push(prepare_scene(
            scene,
            content_num,
            total_content_scenes,
            &backdrop,
            args.lang,
            &ui_font,
            &logo_svg,
        )?);
    }

    let base_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("showcase");
    let frames_dir = base_dir.join(match args.lang {
        Lang::En => "frames",
        Lang::Zh => "frames-zh",
    });
    fs::create_dir_all(&frames_dir)?;

    if args.frames_only {
        let total_scenes = prepared.len();
        for (idx, scene) in prepared.iter_mut().enumerate() {
            let p = (idx as f32 / total_scenes.saturating_sub(1).max(1) as f32).clamp(0.02, 1.0);
            save_keyframe_png(scene, idx, p, &frames_dir)?;
        }
        println!(
            "Saved {} scene keyframe PNGs into {}",
            total_scenes,
            frames_dir.display()
        );
        return Ok(());
    }

    let out_path = args.out.unwrap_or_else(|| {
        base_dir.join(match args.lang {
            Lang::En => "charts-rs-showcase.mp4",
            Lang::Zh => "charts-rs-showcase-zh.mp4",
        })
    });
    stream_encode_mp4(&mut prepared, &out_path, &frames_dir)?;

    Ok(())
}
