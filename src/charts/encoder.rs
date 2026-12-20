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

use resvg::{tiny_skia, usvg};
use std::sync::Arc;
use std::sync::OnceLock;
use usvg::fontdb;

// Crate-level error/result (see `error.rs`); re-exported to keep
// `encoder::Error` / `encoder::Result` paths working.
pub use super::error::{Error, Result};

static GLOBAL_FONT_DB: OnceLock<arc_swap::ArcSwap<fontdb::Database>> = OnceLock::new();

fn build_fontdb(datas: &[super::font::FontData]) -> Arc<fontdb::Database> {
    let mut fontdb = fontdb::Database::new();
    for item in datas {
        // Shares the registry's bytes instead of copying them.
        fontdb.load_font_source(fontdb::Source::Binary(item.clone()));
    }
    Arc::new(fontdb)
}

/// Rebuilds the raster fontdb from the given font datas; called by the font
/// registry whenever fonts are added, so late registrations still reach the
/// rasterizer (the previous OnceLock design silently ignored them).
pub(crate) fn rebuild_fontdb(datas: &[super::font::FontData]) {
    let db = build_fontdb(datas);
    let cell = GLOBAL_FONT_DB.get_or_init(|| arc_swap::ArcSwap::new(db.clone()));
    cell.store(db);
}

fn get_fontdb() -> Arc<fontdb::Database> {
    GLOBAL_FONT_DB
        .get_or_init(|| arc_swap::ArcSwap::new(build_fontdb(&super::font::registered_font_datas())))
        .load_full()
}

fn parse_tree(svg: &str) -> Result<usvg::Tree> {
    let fontdb = get_fontdb();
    usvg::Tree::from_str(
        svg,
        &usvg::Options {
            fontdb,
            ..Default::default()
        },
    )
    .map_err(|source| Error::Parse { source })
}

/// Default maximum output pixel count enforced by [`RasterOptions::default`]
/// (16M pixels, e.g. `4096 × 4096`).
#[cfg_attr(docsrs, doc(cfg(feature = "raster")))]
pub const DEFAULT_MAX_RASTER_PIXELS: u64 = 16_777_216;

/// Options controlling SVG rasterization via [`svg_to_rgba_with`] and
/// `svg_to_*_with` encoders (`R-32`).
#[cfg_attr(docsrs, doc(cfg(feature = "raster")))]
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct RasterOptions {
    /// Multiplicative HiDPI scale factor applied after resolving
    /// [`width`](Self::width)/[`height`](Self::height) (default: `1.0`, valid: `(0.0, 4.0]`).
    pub scale: f32,
    /// Optional base output width in pixels before [`scale`](Self::scale)
    /// (preserves aspect ratio when [`height`](Self::height) is `None`).
    pub width: Option<u32>,
    /// Optional base output height in pixels before [`scale`](Self::scale)
    /// (preserves aspect ratio when [`width`](Self::width) is `None`).
    pub height: Option<u32>,
    /// Maximum allowed output pixel count `out_width * out_height` checked
    /// before allocating the pixel buffer (default: `16_777_216`).
    pub max_pixels: u64,
    /// Optional background color painted onto the pixmap prior to rendering the SVG.
    pub background: Option<super::Color>,
    /// Optional output quality in `0..=100` (default: `None`).
    ///
    /// - `None` or `Some(0)`: format defaults — lossless 32-bit RGBA PNG,
    ///   JPEG quality `92`, AVIF quality `90`, and lossless VP8L WebP.
    /// - `Some(1..=100)`: 8-bit palette-quantized PNG (preserving alpha via
    ///   `tRNS`), and lossy JPEG / AVIF at the requested quality. WebP
    ///   always uses lossless VP8L encoding.
    pub quality: Option<u8>,
    /// Optional AVIF encoder speed preset in `1..=10` (`1` = slowest/smallest,
    /// `10` = fastest; defaults to `9` when `None`).
    pub avif_speed: Option<u8>,
}

impl Default for RasterOptions {
    fn default() -> Self {
        Self {
            scale: 1.0,
            width: None,
            height: None,
            max_pixels: DEFAULT_MAX_RASTER_PIXELS,
            background: None,
            quality: None,
            avif_speed: None,
        }
    }
}

fn validate_raster_options(options: &RasterOptions) -> Result<()> {
    if !options.scale.is_finite() || options.scale <= 0.0 || options.scale > 4.0 {
        return Err(Error::Params {
            message: format!(
                "raster scale must be finite and in (0.0, 4.0] (got {})",
                options.scale
            ),
        });
    }
    if options.width == Some(0) || options.height == Some(0) {
        return Err(Error::Size {
            width: options.width.unwrap_or(0),
            height: options.height.unwrap_or(0),
        });
    }
    if let Some(q) = options.quality
        && q > 100
    {
        return Err(Error::Params {
            message: format!("raster quality must be in 0..=100 (got {q})"),
        });
    }
    if let Some(s) = options.avif_speed
        && !(1..=10).contains(&s)
    {
        return Err(Error::Params {
            message: format!("raster avif_speed must be in 1..=10 (got {s})"),
        });
    }
    Ok(())
}

fn render_to_pixmap_with(tree: &usvg::Tree, options: &RasterOptions) -> Result<tiny_skia::Pixmap> {
    validate_raster_options(options)?;
    let svg_size = tree.size().to_int_size();
    let svg_w = svg_size.width();
    let svg_h = svg_size.height();
    if svg_w == 0 || svg_h == 0 {
        return Err(Error::Size {
            width: svg_w,
            height: svg_h,
        });
    }
    let (base_w, base_h, base_sx, base_sy) = match (options.width, options.height) {
        (Some(w), Some(h)) => (w, h, w as f32 / svg_w as f32, h as f32 / svg_h as f32),
        (Some(w), None) => {
            let sx = w as f32 / svg_w as f32;
            let h = (svg_h as f32 * sx).round() as u32;
            (w, h, sx, sx)
        }
        (None, Some(h)) => {
            let sy = h as f32 / svg_h as f32;
            let w = (svg_w as f32 * sy).round() as u32;
            (w, h, sy, sy)
        }
        (None, None) => (svg_w, svg_h, 1.0, 1.0),
    };
    let (out_w_u64, out_h_u64, sx, sy) = if (options.scale - 1.0).abs() <= f32::EPSILON {
        (u64::from(base_w), u64::from(base_h), base_sx, base_sy)
    } else {
        let scale_f64 = f64::from(options.scale);
        let w_f = (f64::from(base_w) * scale_f64).round();
        let h_f = (f64::from(base_h) * scale_f64).round();
        let w = if w_f.is_finite() && w_f >= 0.0 && w_f <= (u64::MAX as f64) {
            w_f as u64
        } else {
            u64::MAX
        };
        let h = if h_f.is_finite() && h_f >= 0.0 && h_f <= (u64::MAX as f64) {
            h_f as u64
        } else {
            u64::MAX
        };
        (w, h, base_sx * options.scale, base_sy * options.scale)
    };
    if out_w_u64 == 0 || out_h_u64 == 0 {
        return Err(Error::Size {
            width: out_w_u64.min(u64::from(u32::MAX)) as u32,
            height: out_h_u64.min(u64::from(u32::MAX)) as u32,
        });
    }
    let pixels = out_w_u64.checked_mul(out_h_u64);
    if pixels.is_none_or(|p| p > options.max_pixels) {
        return Err(Error::LimitExceeded {
            limit: "max_pixels",
            message: format!(
                "raster output ({out_w_u64}x{out_h_u64}) exceeds max_pixels ({})",
                options.max_pixels
            ),
        });
    }
    let out_w = u32::try_from(out_w_u64).map_err(|_| Error::LimitExceeded {
        limit: "max_pixels",
        message: format!("raster output width ({out_w_u64}) exceeds u32 bounds"),
    })?;
    let out_h = u32::try_from(out_h_u64).map_err(|_| Error::LimitExceeded {
        limit: "max_pixels",
        message: format!("raster output height ({out_h_u64}) exceeds u32 bounds"),
    })?;
    let mut pixmap = tiny_skia::Pixmap::new(out_w, out_h).ok_or(Error::Size {
        width: out_w,
        height: out_h,
    })?;
    if let Some(bg) = options.background
        && bg.a > 0
    {
        pixmap.fill(tiny_skia::Color::from_rgba8(bg.r, bg.g, bg.b, bg.a));
    }
    resvg::render(
        tree,
        tiny_skia::Transform::from_scale(sx, sy),
        &mut pixmap.as_mut(),
    );
    Ok(pixmap)
}

fn unbounded_size_options(width: Option<u32>, height: Option<u32>) -> RasterOptions {
    RasterOptions {
        width,
        height,
        max_pixels: u64::MAX,
        ..RasterOptions::default()
    }
}

#[cfg(any(feature = "png", feature = "jpeg", feature = "webp", feature = "avif"))]
fn checked_rgba_len(width: u32, height: u32, size: usize) -> Result<usize> {
    (width as usize)
        .checked_mul(height as usize)
        .and_then(|px| px.checked_mul(4))
        .filter(|&len| size >= len)
        .ok_or(Error::Raw { size })
}

#[cfg(feature = "png")]
fn png_encode_error(err: png::EncodingError) -> Error {
    Error::Image {
        source: image::ImageError::Encoding(image::error::EncodingError::new(
            image::ImageFormat::Png.into(),
            err,
        )),
    }
}

#[cfg(feature = "png")]
fn try_exact_palette(
    rgba: &[u8],
    max_colors: usize,
    indices: &mut Vec<u8>,
) -> Option<(Vec<u8>, Vec<u8>)> {
    let mut table = [u64::MAX; 1024];
    let mut palette = Vec::with_capacity(max_colors.min(64) * 3);
    let mut trns = Vec::with_capacity(max_colors.min(64));
    let mut palette_count = 0usize;
    let mut prev_key = u64::MAX;
    let mut prev_idx = 0u8;

    for px in rgba.as_chunks::<4>().0 {
        let key = u32::from_le_bytes(*px);
        let key_u64 = u64::from(key);
        if key_u64 == prev_key {
            indices.push(prev_idx);
            continue;
        }
        let mut slot = ((key.wrapping_mul(0x9E37_79B1)) >> 22) as usize;
        let idx = loop {
            let entry = table[slot];
            if entry == u64::MAX {
                if palette_count >= max_colors {
                    return None;
                }
                let new_idx = palette_count as u8;
                palette.extend_from_slice(&px[..3]);
                trns.push(px[3]);
                table[slot] = (u64::from(new_idx) << 32) | key_u64;
                palette_count += 1;
                break new_idx;
            }
            if (entry as u32) == key {
                break (entry >> 32) as u8;
            }
            slot = (slot + 1) & 1023;
        };
        prev_key = key_u64;
        prev_idx = idx;
        indices.push(idx);
    }

    Some((palette, trns))
}

#[cfg(feature = "png")]
fn encode_png_quantized(width: u32, height: u32, rgba: &[u8], quality: u8) -> Result<Vec<u8>> {
    let pixel_count = rgba.len() / 4;
    let max_colors = if quality >= 80 {
        256
    } else {
        ((u32::from(quality) * 256) / 80).clamp(16, 256) as usize
    };
    let mut indices = Vec::with_capacity(pixel_count);

    let (palette, trns) = match try_exact_palette(rgba, max_colors, &mut indices) {
        Some(exact) => exact,
        None => {
            indices.clear();
            let samplefac = (30 - ((i32::from(quality) - 1) * 29) / 99).clamp(1, 30);
            let nq = color_quant::NeuQuant::new(samplefac, max_colors, rgba);
            let mut rgba_map = nq.color_map_rgba();

            // Snap the uniform chart background palette entry back to its exact
            // RGBA value when NeuQuant introduces slight drift on large fills.
            if rgba.len() >= 4 {
                let first: [u8; 4] = [rgba[0], rgba[1], rgba[2], rgba[3]];
                let tail = rgba.len() - 4;
                let last: [u8; 4] = [rgba[tail], rgba[tail + 1], rgba[tail + 2], rgba[tail + 3]];
                if first == last {
                    let bg_idx = nq.index_of(&first);
                    let base = bg_idx * 4;
                    if base + 4 <= rgba_map.len() {
                        let drift: u16 = first
                            .iter()
                            .zip(&rgba_map[base..base + 4])
                            .map(|(&a, &b)| u16::from(a.abs_diff(b)))
                            .sum();
                        if drift <= 12 {
                            rgba_map[base..base + 4].copy_from_slice(&first);
                        }
                    }
                }
            }

            let color_count = rgba_map.len() / 4;
            let mut palette = Vec::with_capacity(color_count * 3);
            let mut trns = Vec::with_capacity(color_count);
            for entry in rgba_map.as_chunks::<4>().0 {
                palette.extend_from_slice(&entry[..3]);
                trns.push(entry[3]);
            }

            let mut cache = [u64::MAX; 1024];
            let mut prev_key = u64::MAX;
            let mut prev_idx = 0u8;
            for px in rgba.as_chunks::<4>().0 {
                let key = u32::from_le_bytes(*px);
                let key_u64 = u64::from(key);
                if key_u64 == prev_key {
                    indices.push(prev_idx);
                    continue;
                }
                let slot = ((key.wrapping_mul(0x9E37_79B1)) >> 22) as usize;
                let entry = cache[slot];
                let idx = if (entry & 0xFFFF_FF00_FFFF_FFFF) == key_u64 {
                    (entry >> 32) as u8
                } else {
                    let found = nq.index_of(px) as u8;
                    cache[slot] = (u64::from(found) << 32) | key_u64;
                    found
                };
                prev_key = key_u64;
                prev_idx = idx;
                indices.push(idx);
            }

            (palette, trns)
        }
    };

    let mut buf = Vec::with_capacity((rgba.len() / 8).max(8 * 1024));
    let mut encoder = png::Encoder::new(&mut buf, width, height);
    encoder.set_color(png::ColorType::Indexed);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Balanced);
    encoder.set_filter(png::Filter::NoFilter);
    encoder.set_palette(palette);
    if let Some(last_non_opaque) = trns.iter().rposition(|&a| a != 255) {
        encoder.set_trns(&trns[..=last_non_opaque]);
    }
    let mut writer = encoder.write_header().map_err(png_encode_error)?;
    writer
        .write_image_data(&indices)
        .map_err(png_encode_error)?;
    writer.finish().map_err(png_encode_error)?;
    Ok(buf)
}

#[cfg(feature = "png")]
fn encode_png(width: u32, height: u32, data: &[u8], quality: Option<u8>) -> Result<Vec<u8>> {
    use image::ImageEncoder;
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};

    let expected_len = checked_rgba_len(width, height, data.len())?;
    let rgba = &data[..expected_len];
    if let Some(q) = quality.filter(|&q| q > 0) {
        return encode_png_quantized(width, height, rgba, q);
    }
    // Charts are mostly solid background + crisp vector edges, so a PNG
    // typically compresses well below a quarter of the raw RGBA size.
    let mut buf = Vec::with_capacity((expected_len / 4).max(16 * 1024));
    PngEncoder::new_with_quality(&mut buf, CompressionType::Fast, FilterType::Sub)
        .write_image(rgba, width, height, image::ExtendedColorType::Rgba8)
        .map_err(|source| Error::Image { source })?;
    Ok(buf)
}

#[cfg(feature = "jpeg")]
fn encode_jpeg(
    width: u32,
    height: u32,
    data: &mut Vec<u8>,
    quality: Option<u8>,
) -> Result<Vec<u8>> {
    use image::ImageEncoder;
    use image::codecs::jpeg::JpegEncoder;

    let expected_len = checked_rgba_len(width, height, data.len())?;
    let pixel_count = expected_len / 4;
    let rgb_len = pixel_count * 3;
    // Composite straight RGBA onto white in-place since JPEG has no alpha channel
    // (render_to_pixmap_with already painted RasterOptions::background if set).
    for i in 0..pixel_count {
        let src = i * 4;
        let dst = i * 3;
        let (r, g, b, a) = (data[src], data[src + 1], data[src + 2], data[src + 3]);
        let (r, g, b) = match a {
            255 => (r, g, b),
            0 => (255, 255, 255),
            _ => {
                let a16 = u16::from(a);
                let inv = (255 - a16) * 255 + 127;
                (
                    ((u16::from(r) * a16 + inv) / 255) as u8,
                    ((u16::from(g) * a16 + inv) / 255) as u8,
                    ((u16::from(b) * a16 + inv) / 255) as u8,
                )
            }
        };
        data[dst] = r;
        data[dst + 1] = g;
        data[dst + 2] = b;
    }
    data.truncate(rgb_len);

    let q = quality.filter(|&q| q > 0).unwrap_or(92);
    let mut buf = Vec::with_capacity((rgb_len / 6).max(8 * 1024));
    JpegEncoder::new_with_quality(&mut buf, q)
        .write_image(
            &data[..rgb_len],
            width,
            height,
            image::ExtendedColorType::Rgb8,
        )
        .map_err(|source| Error::Image { source })?;
    Ok(buf)
}

#[cfg(feature = "webp")]
fn encode_webp(width: u32, height: u32, data: &[u8]) -> Result<Vec<u8>> {
    use image::ImageEncoder;
    use image::codecs::webp::WebPEncoder;

    let expected_len = checked_rgba_len(width, height, data.len())?;
    let mut buf = Vec::with_capacity((expected_len / 6).max(8 * 1024));
    WebPEncoder::new_lossless(&mut buf)
        .write_image(
            &data[..expected_len],
            width,
            height,
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|source| Error::Image { source })?;
    Ok(buf)
}

#[cfg(feature = "avif")]
fn encode_avif(
    width: u32,
    height: u32,
    data: &[u8],
    quality: Option<u8>,
    avif_speed: Option<u8>,
) -> Result<Vec<u8>> {
    use image::ImageEncoder;
    use image::codecs::avif::AvifEncoder;

    let expected_len = checked_rgba_len(width, height, data.len())?;
    let q = quality.filter(|&q| q > 0).unwrap_or(90);
    let speed = avif_speed.unwrap_or(9);
    let mut buf = Vec::with_capacity((expected_len / 8).max(8 * 1024));
    AvifEncoder::new_with_speed_quality(&mut buf, speed, q)
        .write_image(
            &data[..expected_len],
            width,
            height,
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|source| Error::Image { source })?;
    Ok(buf)
}

#[cold]
#[inline(never)]
fn demultiply_slice(slice: &mut [u8]) {
    for px in slice.as_chunks_mut::<4>().0 {
        let a = px[3];
        if a != 255
            && a != 0
            && let Some(pm) = tiny_skia::PremultipliedColorU8::from_rgba(px[0], px[1], px[2], a)
        {
            let c = pm.demultiply();
            px[0] = c.red();
            px[1] = c.green();
            px[2] = c.blue();
        }
    }
}

fn demultiply_rgba_in_place(rgba: &mut [u8]) {
    const ALPHA_MASK: u64 = u64::from_le_bytes([0, 0, 0, 0xFF, 0, 0, 0, 0xFF]);
    let (chunks, tail) = rgba.as_chunks_mut::<32>();
    for chunk in chunks {
        let (lanes, _) = chunk.as_chunks::<8>();
        let w0 = u64::from_le_bytes(lanes[0]);
        let w1 = u64::from_le_bytes(lanes[1]);
        let w2 = u64::from_le_bytes(lanes[2]);
        let w3 = u64::from_le_bytes(lanes[3]);
        let and_acc = w0 & w1 & w2 & w3;
        let or_acc = w0 | w1 | w2 | w3;
        if (and_acc & ALPHA_MASK) != ALPHA_MASK && (or_acc & ALPHA_MASK) != 0 {
            demultiply_slice(chunk);
        }
    }
    if tail
        .as_chunks::<4>()
        .0
        .iter()
        .any(|&[_, _, _, a]| a != 255 && a != 0)
    {
        demultiply_slice(tail);
    }
}

/// Rasterizes `svg` into straight (unpremultiplied) 8-bit RGBA pixels
/// `(width, height, rgba)` using [`RasterOptions`].
///
/// Enforces [`RasterOptions::max_pixels`] prior to allocating the pixel buffer
/// and returns [`Error::LimitExceeded`] when exceeded.
#[cfg_attr(docsrs, doc(cfg(feature = "raster")))]
pub fn svg_to_rgba_with(svg: &str, options: &RasterOptions) -> Result<(u32, u32, Vec<u8>)> {
    validate_raster_options(options)?;
    let tree = parse_tree(svg)?;
    let pixmap = render_to_pixmap_with(&tree, options)?;
    let (w, h) = (pixmap.width(), pixmap.height());
    let mut data = pixmap.take();
    demultiply_rgba_in_place(&mut data);
    Ok((w, h, data))
}

/// Rasterizes `svg` into straight (unpremultiplied) 8-bit RGBA pixels
/// `(width, height, rgba)`, using the fonts registered in `charts-rs`.
///
/// The returned buffer has length `width * height * 4` in row-major
/// `R, G, B, A` byte order, suitable for passing directly to external
/// encoders without maintaining a separate `resvg` font database.
///
/// When `width` and/or `height` are provided, the output is scaled
/// accordingly; if only one dimension is provided, the other is computed to
/// preserve aspect ratio.
#[cfg_attr(docsrs, doc(cfg(feature = "raster")))]
pub fn svg_to_rgba(
    svg: &str,
    width: Option<u32>,
    height: Option<u32>,
) -> Result<(u32, u32, Vec<u8>)> {
    svg_to_rgba_with(svg, &unbounded_size_options(width, height))
}

/// Converts `svg` to PNG using [`RasterOptions`].
#[cfg(feature = "png")]
#[cfg_attr(docsrs, doc(cfg(feature = "png")))]
pub fn svg_to_png_with(svg: &str, options: &RasterOptions) -> Result<Vec<u8>> {
    let (w, h, data) = svg_to_rgba_with(svg, options)?;
    encode_png(w, h, &data, options.quality)
}

/// Converts svg to png.
#[cfg(feature = "png")]
#[cfg_attr(docsrs, doc(cfg(feature = "png")))]
pub fn svg_to_png(svg: &str) -> Result<Vec<u8>> {
    svg_to_png_with(svg, &unbounded_size_options(None, None))
}

/// Converts svg to png, scaling to the given width and/or height.
/// If only one dimension is provided the other is computed to preserve aspect ratio.
#[cfg(feature = "png")]
#[cfg_attr(docsrs, doc(cfg(feature = "png")))]
pub fn svg_to_png_with_size(svg: &str, width: Option<u32>, height: Option<u32>) -> Result<Vec<u8>> {
    svg_to_png_with(svg, &unbounded_size_options(width, height))
}

/// Converts `svg` to JPEG using [`RasterOptions`].
#[cfg(feature = "jpeg")]
#[cfg_attr(docsrs, doc(cfg(feature = "jpeg")))]
pub fn svg_to_jpeg_with(svg: &str, options: &RasterOptions) -> Result<Vec<u8>> {
    let (w, h, mut data) = svg_to_rgba_with(svg, options)?;
    encode_jpeg(w, h, &mut data, options.quality)
}

/// Converts svg to jpeg.
#[cfg(feature = "jpeg")]
#[cfg_attr(docsrs, doc(cfg(feature = "jpeg")))]
pub fn svg_to_jpeg(svg: &str) -> Result<Vec<u8>> {
    svg_to_jpeg_with(svg, &unbounded_size_options(None, None))
}

/// Converts svg to jpeg, scaling to the given width and/or height.
#[cfg(feature = "jpeg")]
#[cfg_attr(docsrs, doc(cfg(feature = "jpeg")))]
pub fn svg_to_jpeg_with_size(
    svg: &str,
    width: Option<u32>,
    height: Option<u32>,
) -> Result<Vec<u8>> {
    svg_to_jpeg_with(svg, &unbounded_size_options(width, height))
}

/// Converts `svg` to WebP using [`RasterOptions`].
#[cfg(feature = "webp")]
#[cfg_attr(docsrs, doc(cfg(feature = "webp")))]
pub fn svg_to_webp_with(svg: &str, options: &RasterOptions) -> Result<Vec<u8>> {
    let (w, h, data) = svg_to_rgba_with(svg, options)?;
    encode_webp(w, h, &data)
}

/// Converts svg to webp.
#[cfg(feature = "webp")]
#[cfg_attr(docsrs, doc(cfg(feature = "webp")))]
pub fn svg_to_webp(svg: &str) -> Result<Vec<u8>> {
    svg_to_webp_with(svg, &unbounded_size_options(None, None))
}

/// Converts svg to webp, scaling to the given width and/or height.
#[cfg(feature = "webp")]
#[cfg_attr(docsrs, doc(cfg(feature = "webp")))]
pub fn svg_to_webp_with_size(
    svg: &str,
    width: Option<u32>,
    height: Option<u32>,
) -> Result<Vec<u8>> {
    svg_to_webp_with(svg, &unbounded_size_options(width, height))
}

/// Converts `svg` to AVIF using [`RasterOptions`].
#[cfg(feature = "avif")]
#[cfg_attr(docsrs, doc(cfg(feature = "avif")))]
pub fn svg_to_avif_with(svg: &str, options: &RasterOptions) -> Result<Vec<u8>> {
    let (w, h, data) = svg_to_rgba_with(svg, options)?;
    encode_avif(w, h, &data, options.quality, options.avif_speed)
}

/// Converts svg to avif.
#[cfg(feature = "avif")]
#[cfg_attr(docsrs, doc(cfg(feature = "avif")))]
pub fn svg_to_avif(svg: &str) -> Result<Vec<u8>> {
    svg_to_avif_with(svg, &unbounded_size_options(None, None))
}

/// Converts svg to avif, scaling to the given width and/or height.
#[cfg(feature = "avif")]
#[cfg_attr(docsrs, doc(cfg(feature = "avif")))]
pub fn svg_to_avif_with_size(
    svg: &str,
    width: Option<u32>,
    height: Option<u32>,
) -> Result<Vec<u8>> {
    svg_to_avif_with(svg, &unbounded_size_options(width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demultiply_matches_tiny_skia_across_all_pairs_and_block_boundaries() {
        let mut pixmap_ours = Vec::new();
        let mut pixmap_expected = Vec::new();
        for a in 0_u8..=255 {
            for c in 0_u8..=a {
                pixmap_ours.extend_from_slice(&[c, c, c, a]);
                let demul = tiny_skia::PremultipliedColorU8::from_rgba(c, c, c, a)
                    .unwrap()
                    .demultiply();
                pixmap_expected.extend_from_slice(&[
                    demul.red(),
                    demul.green(),
                    demul.blue(),
                    demul.alpha(),
                ]);
            }
        }
        demultiply_rgba_in_place(&mut pixmap_ours);
        assert_eq!(pixmap_ours, pixmap_expected);

        // Verify empty, opaque-only, transparent-only, and translucent pixels
        // across 32-byte chunks and non-multiple tails.
        let mut empty = Vec::new();
        demultiply_rgba_in_place(&mut empty);
        assert!(empty.is_empty());

        for len in [28, 32, 36, 100] {
            let mut opaque = vec![255_u8; len];
            demultiply_rgba_in_place(&mut opaque);
            assert!(opaque.iter().all(|&b| b == 255), "opaque len={len}");

            let mut transparent = vec![0_u8; len];
            demultiply_rgba_in_place(&mut transparent);
            assert!(transparent.iter().all(|&b| b == 0), "transparent len={len}");

            let mut buf = opaque;
            for offset in [0, 32.min(len - 4), len - 4] {
                buf[offset..offset + 4].copy_from_slice(&[64, 32, 0, 128]);
            }
            let expected_demul = tiny_skia::PremultipliedColorU8::from_rgba(64, 32, 0, 128)
                .unwrap()
                .demultiply();
            demultiply_rgba_in_place(&mut buf);
            for offset in [0, 32.min(len - 4), len - 4] {
                assert_eq!(
                    &buf[offset..offset + 4],
                    &[
                        expected_demul.red(),
                        expected_demul.green(),
                        expected_demul.blue(),
                        expected_demul.alpha(),
                    ],
                    "len={len} offset={offset}"
                );
            }
        }
    }

    #[cfg(feature = "png")]
    #[test]
    fn svg_to_png_matches_lossless_raster_pixels() {
        let mut chart = crate::BarChart::new(
            vec![
                ("Email", vec![120.0, 132.0, 101.0, 134.0]).into(),
                ("Direct", vec![220.0, 182.0, 191.0, 234.0]).into(),
            ],
            vec![
                "Mon".to_string(),
                "Tue".to_string(),
                "Wed".to_string(),
                "Thu".to_string(),
            ],
        );
        chart.title.text = "PNG Lossless Check".to_string();
        let svg = chart.svg().unwrap();

        let (expected_w, expected_h, expected_rgba) = svg_to_rgba(&svg, None, None).unwrap();

        let png_bytes = svg_to_png(&svg).unwrap();
        assert!(png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));

        let decoded = image::load_from_memory_with_format(&png_bytes, image::ImageFormat::Png)
            .expect("valid PNG")
            .to_rgba8();
        assert_eq!(decoded.width(), expected_w);
        assert_eq!(decoded.height(), expected_h);
        assert_eq!(decoded.as_raw().as_slice(), expected_rgba.as_slice());

        // Also check scaled output via svg_to_png_with_size.
        let (scaled_w, scaled_h, scaled_rgba) = svg_to_rgba(&svg, Some(400), None).unwrap();
        let scaled_png = svg_to_png_with_size(&svg, Some(400), None).unwrap();
        let scaled_decoded =
            image::load_from_memory_with_format(&scaled_png, image::ImageFormat::Png)
                .expect("valid scaled PNG")
                .to_rgba8();
        assert_eq!(scaled_decoded.width(), scaled_w);
        assert_eq!(scaled_decoded.height(), scaled_h);
        assert_eq!(scaled_decoded.as_raw().as_slice(), scaled_rgba.as_slice());
    }
}
