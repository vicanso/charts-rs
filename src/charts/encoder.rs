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

use image::ImageFormat;
use resvg::{tiny_skia, usvg};
use std::io::Cursor;
use std::sync::Arc;
use std::sync::OnceLock;
use usvg::fontdb;

// Crate-level error/result (see `error.rs`); re-exported to keep
// `encoder::Error` / `encoder::Result` paths working.
pub use super::error::{Error, Result};

static GLOBAL_FONT_DB: OnceLock<arc_swap::ArcSwap<fontdb::Database>> = OnceLock::new();

fn build_fontdb(datas: &[super::font::FontData]) -> Arc<fontdb::Database> {
    let mut fontdb = fontdb::Database::new();
    if datas.is_empty() {
        fontdb.load_system_fonts();
    } else {
        for item in datas.iter() {
            // Shares the registry's bytes instead of copying them.
            fontdb.load_font_source(fontdb::Source::Binary(item.clone()));
        }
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

fn render_to_pixmap(
    tree: &usvg::Tree,
    target_width: Option<u32>,
    target_height: Option<u32>,
) -> Result<tiny_skia::Pixmap> {
    let svg_size = tree.size().to_int_size();
    let svg_w = svg_size.width();
    let svg_h = svg_size.height();
    if svg_w == 0 || svg_h == 0 {
        return Err(Error::Size {
            width: svg_w,
            height: svg_h,
        });
    }
    let (out_w, out_h, sx, sy) = match (target_width, target_height) {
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
    let mut pixmap = tiny_skia::Pixmap::new(out_w, out_h).ok_or(Error::Size {
        width: out_w,
        height: out_h,
    })?;
    resvg::render(
        tree,
        tiny_skia::Transform::from_scale(sx, sy),
        &mut pixmap.as_mut(),
    );
    Ok(pixmap)
}

fn encode_pixmap(pixmap: tiny_skia::Pixmap, format: image::ImageFormat) -> Result<Vec<u8>> {
    let (width, height) = (pixmap.width(), pixmap.height());
    // `take` hands over the pixel buffer without copying the whole frame.
    let data = pixmap.take();
    let size = data.len();
    #[cfg(feature = "png")]
    if format == ImageFormat::Png {
        use image::ImageEncoder;
        use image::codecs::png::{CompressionType, FilterType, PngEncoder};
        let Some(expected_len) = (width as usize)
            .checked_mul(height as usize)
            .and_then(|px| px.checked_mul(4))
            .filter(|&len| size >= len)
        else {
            return Err(Error::Raw { size });
        };
        // Charts are mostly solid background + crisp vector edges, so a PNG
        // typically compresses well below a quarter of the raw RGBA size.
        let mut buf = Vec::with_capacity((expected_len / 4).max(16 * 1024));
        PngEncoder::new_with_quality(&mut buf, CompressionType::Fast, FilterType::Sub)
            .write_image(
                &data[..expected_len],
                width,
                height,
                image::ExtendedColorType::Rgba8,
            )
            .map_err(|source| Error::Image { source })?;
        return Ok(buf);
    }
    let rgba_image = image::RgbaImage::from_raw(width, height, data).ok_or(Error::Raw { size })?;
    let mut buf = Cursor::new(vec![]);
    if format == ImageFormat::Jpeg {
        image::DynamicImage::ImageRgba8(rgba_image)
            .to_rgb8()
            .write_to(&mut buf, format)
            .map_err(|source| Error::Image { source })?;
    } else {
        rgba_image
            .write_to(&mut buf, format)
            .map_err(|source| Error::Image { source })?;
    }
    Ok(buf.into_inner())
}

fn save_image(svg: &str, format: image::ImageFormat) -> Result<Vec<u8>> {
    let tree = parse_tree(svg)?;
    let pixmap = render_to_pixmap(&tree, None, None)?;
    encode_pixmap(pixmap, format)
}

fn save_image_with_size(
    svg: &str,
    format: image::ImageFormat,
    width: Option<u32>,
    height: Option<u32>,
) -> Result<Vec<u8>> {
    let tree = parse_tree(svg)?;
    let pixmap = render_to_pixmap(&tree, width, height)?;
    encode_pixmap(pixmap, format)
}

/// Converts svg to png.
#[cfg(feature = "png")]
#[cfg_attr(docsrs, doc(cfg(feature = "png")))]
pub fn svg_to_png(svg: &str) -> Result<Vec<u8>> {
    save_image(svg, image::ImageFormat::Png)
}

/// Converts svg to png, scaling to the given width and/or height.
/// If only one dimension is provided the other is computed to preserve aspect ratio.
#[cfg(feature = "png")]
#[cfg_attr(docsrs, doc(cfg(feature = "png")))]
pub fn svg_to_png_with_size(svg: &str, width: Option<u32>, height: Option<u32>) -> Result<Vec<u8>> {
    save_image_with_size(svg, image::ImageFormat::Png, width, height)
}

/// Converts svg to jpeg.
#[cfg(feature = "jpeg")]
#[cfg_attr(docsrs, doc(cfg(feature = "jpeg")))]
pub fn svg_to_jpeg(svg: &str) -> Result<Vec<u8>> {
    save_image(svg, image::ImageFormat::Jpeg)
}

/// Converts svg to jpeg, scaling to the given width and/or height.
#[cfg(feature = "jpeg")]
#[cfg_attr(docsrs, doc(cfg(feature = "jpeg")))]
pub fn svg_to_jpeg_with_size(
    svg: &str,
    width: Option<u32>,
    height: Option<u32>,
) -> Result<Vec<u8>> {
    save_image_with_size(svg, image::ImageFormat::Jpeg, width, height)
}

/// Converts svg to webp.
#[cfg(feature = "webp")]
#[cfg_attr(docsrs, doc(cfg(feature = "webp")))]
pub fn svg_to_webp(svg: &str) -> Result<Vec<u8>> {
    save_image(svg, image::ImageFormat::WebP)
}

/// Converts svg to webp, scaling to the given width and/or height.
#[cfg(feature = "webp")]
#[cfg_attr(docsrs, doc(cfg(feature = "webp")))]
pub fn svg_to_webp_with_size(
    svg: &str,
    width: Option<u32>,
    height: Option<u32>,
) -> Result<Vec<u8>> {
    save_image_with_size(svg, image::ImageFormat::WebP, width, height)
}

/// Converts svg to avif.
#[cfg(feature = "avif")]
#[cfg_attr(docsrs, doc(cfg(feature = "avif")))]
pub fn svg_to_avif(svg: &str) -> Result<Vec<u8>> {
    save_image(svg, image::ImageFormat::Avif)
}

/// Converts svg to avif, scaling to the given width and/or height.
#[cfg(feature = "avif")]
#[cfg_attr(docsrs, doc(cfg(feature = "avif")))]
pub fn svg_to_avif_with_size(
    svg: &str,
    width: Option<u32>,
    height: Option<u32>,
) -> Result<Vec<u8>> {
    save_image_with_size(svg, image::ImageFormat::Avif, width, height)
}

#[cfg(all(test, feature = "png"))]
mod tests {
    use super::*;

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

        let tree = parse_tree(&svg).unwrap();
        let expected_pixmap = render_to_pixmap(&tree, None, None).unwrap();

        let png_bytes = svg_to_png(&svg).unwrap();
        assert!(png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));

        let decoded = image::load_from_memory_with_format(&png_bytes, ImageFormat::Png)
            .expect("valid PNG")
            .to_rgba8();
        assert_eq!(decoded.width(), expected_pixmap.width());
        assert_eq!(decoded.height(), expected_pixmap.height());
        assert_eq!(decoded.as_raw().as_slice(), expected_pixmap.data());

        // Also check scaled output via svg_to_png_with_size.
        let scaled_pixmap = render_to_pixmap(&tree, Some(400), None).unwrap();
        let scaled_png = svg_to_png_with_size(&svg, Some(400), None).unwrap();
        let scaled_decoded = image::load_from_memory_with_format(&scaled_png, ImageFormat::Png)
            .expect("valid scaled PNG")
            .to_rgba8();
        assert_eq!(scaled_decoded.width(), scaled_pixmap.width());
        assert_eq!(scaled_decoded.height(), scaled_pixmap.height());
        assert_eq!(scaled_decoded.as_raw().as_slice(), scaled_pixmap.data());
    }
}
