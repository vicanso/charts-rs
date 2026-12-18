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

use std::sync::{Arc, OnceLock};

use krilla::color::rgb;
use krilla::geom::{PathBuilder, Rect, Size};
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::{Fill, FillRule};
use krilla::{Document, SerializeSettings};
use krilla_svg::{SurfaceExt, SvgSettings, render_svg_glyph};
use krilla_usvg::{self as usvg, fontdb};

pub use super::error::{Error, Result};

// Separate from encoder.rs's usvg 0.50 fontdb while krilla-svg pins usvg 0.47;
// still shares the registered font Arc<Vec<u8>> buffers zero-copy.
static GLOBAL_PDF_FONT_DB: OnceLock<arc_swap::ArcSwap<fontdb::Database>> = OnceLock::new();

fn build_fontdb(datas: &[super::font::FontData]) -> Arc<fontdb::Database> {
    let mut fontdb = fontdb::Database::new();
    for item in datas {
        // Shares the registry's bytes instead of copying them.
        fontdb.load_font_source(fontdb::Source::Binary(item.clone()));
    }
    Arc::new(fontdb)
}

/// Rebuilds the PDF `fontdb` from the given font datas; called by the font
/// registry whenever fonts are added, so late registrations still reach the
/// vector PDF converter.
pub(crate) fn rebuild_fontdb(datas: &[super::font::FontData]) {
    let db = build_fontdb(datas);
    let cell = GLOBAL_PDF_FONT_DB.get_or_init(|| arc_swap::ArcSwap::new(db.clone()));
    cell.store(db);
}

fn get_fontdb() -> Arc<fontdb::Database> {
    GLOBAL_PDF_FONT_DB
        .get_or_init(|| arc_swap::ArcSwap::new(build_fontdb(&super::font::registered_font_datas())))
        .load_full()
}

/// Default maximum PDF page width or height in points enforced by
/// [`PdfOptions::default`] (`14_400.0` pt, matching the 200-inch limit in
/// PDF 1.7).
#[cfg_attr(docsrs, doc(cfg(feature = "pdf")))]
pub const DEFAULT_MAX_PDF_PAGE_SIZE: f32 = 14_400.0;

/// Options controlling vector SVG-to-PDF export via [`svg_to_pdf_with`].
#[cfg_attr(docsrs, doc(cfg(feature = "pdf")))]
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct PdfOptions {
    /// Optional base page width in points before [`scale`](Self::scale)
    /// (preserves aspect ratio when [`height`](Self::height) is `None`).
    pub width: Option<f32>,
    /// Optional base page height in points before [`scale`](Self::scale)
    /// (preserves aspect ratio when [`width`](Self::width) is `None`).
    pub height: Option<f32>,
    /// Multiplicative scale factor applied after resolving
    /// [`width`](Self::width)/[`height`](Self::height) (default: `1.0`, must be finite and `> 0.0`).
    pub scale: f32,
    /// Maximum allowed output page width or height in points checked prior to
    /// rendering (default: [`DEFAULT_MAX_PDF_PAGE_SIZE`], `14_400.0` pt).
    pub max_page_size: f32,
    /// Optional background color painted across the full page prior to
    /// drawing the SVG.
    pub background: Option<super::Color>,
    /// Whether SVG text should be embedded as selectable PDF text (`true`) or
    /// drawn as outlined vector paths (`false`) (default: `true`).
    pub embed_text: bool,
    /// Scale multiplier for SVG filters rasterized during PDF conversion
    /// (default: `4.0`, must be finite and `> 0.0`).
    pub filter_scale: f32,
    /// Whether PDF content streams should be deflate-compressed
    /// (default: `true`).
    pub compress: bool,
}

impl Default for PdfOptions {
    fn default() -> Self {
        Self {
            width: None,
            height: None,
            scale: 1.0,
            max_page_size: DEFAULT_MAX_PDF_PAGE_SIZE,
            background: None,
            embed_text: true,
            filter_scale: 4.0,
            compress: true,
        }
    }
}

fn validate_pdf_options(options: &PdfOptions) -> Result<()> {
    if !options.scale.is_finite() || options.scale <= 0.0 {
        return Err(Error::Params {
            message: format!("PDF scale must be finite and > 0.0 (got {})", options.scale),
        });
    }
    if !options.filter_scale.is_finite() || options.filter_scale <= 0.0 {
        return Err(Error::Params {
            message: format!(
                "PDF filter_scale must be finite and > 0.0 (got {})",
                options.filter_scale
            ),
        });
    }
    if !options.max_page_size.is_finite() || options.max_page_size <= 0.0 {
        return Err(Error::Params {
            message: format!(
                "PDF max_page_size must be finite and > 0.0 (got {})",
                options.max_page_size
            ),
        });
    }
    if let Some(w) = options.width
        && (!w.is_finite() || w <= 0.0)
    {
        return Err(Error::Params {
            message: format!("PDF width must be finite and > 0.0 (got {w})"),
        });
    }
    if let Some(h) = options.height
        && (!h.is_finite() || h <= 0.0)
    {
        return Err(Error::Params {
            message: format!("PDF height must be finite and > 0.0 (got {h})"),
        });
    }
    Ok(())
}

/// Converts `svg` to a vector PDF document using [`PdfOptions`], sharing the
/// fonts registered in `charts-rs`.
///
/// Enforces [`PdfOptions::max_page_size`] prior to serialization and returns
/// [`Error::LimitExceeded`] when exceeded.
#[cfg_attr(docsrs, doc(cfg(feature = "pdf")))]
pub fn svg_to_pdf_with(svg: &str, options: &PdfOptions) -> Result<Vec<u8>> {
    validate_pdf_options(options)?;
    let fontdb = get_fontdb();
    let tree = usvg::Tree::from_str(
        svg,
        &usvg::Options {
            fontdb,
            ..Default::default()
        },
    )
    .map_err(|err| Error::Pdf {
        message: format!("failed to parse SVG: {err}"),
    })?;

    let svg_w = f64::from(tree.size().width());
    let svg_h = f64::from(tree.size().height());
    if !svg_w.is_finite() || !svg_h.is_finite() || svg_w <= 0.0 || svg_h <= 0.0 {
        return Err(Error::Pdf {
            message: "SVG has non-positive dimensions".to_string(),
        });
    }

    let (base_w, base_h) = match (options.width, options.height) {
        (Some(w), Some(h)) => (f64::from(w), f64::from(h)),
        (Some(w), None) => {
            let w = f64::from(w);
            (w, svg_h * (w / svg_w))
        }
        (None, Some(h)) => {
            let h = f64::from(h);
            (svg_w * (h / svg_h), h)
        }
        (None, None) => (svg_w, svg_h),
    };
    let scale = f64::from(options.scale);
    let out_w_f64 = base_w * scale;
    let out_h_f64 = base_h * scale;
    let max_side = f64::from(options.max_page_size);
    if !out_w_f64.is_finite()
        || !out_h_f64.is_finite()
        || out_w_f64 > max_side
        || out_h_f64 > max_side
    {
        return Err(Error::LimitExceeded {
            limit: "max_page_size",
            message: format!(
                "PDF page size ({out_w_f64:.2}x{out_h_f64:.2} pt) exceeds max_page_size ({})",
                options.max_page_size
            ),
        });
    }

    let out_w = out_w_f64 as f32;
    let out_h = out_h_f64 as f32;
    let page_size = Size::from_wh(out_w, out_h).ok_or_else(|| Error::Params {
        message: format!("PDF page size ({out_w}x{out_h} pt) must be positive"),
    })?;

    let serialize_settings = SerializeSettings {
        compress_content_streams: options.compress,
        render_svg_glyph_fn: render_svg_glyph,
        ..SerializeSettings::default()
    };
    let mut document = Document::new_with(serialize_settings);
    let mut page = document.start_page_with(PageSettings::new(page_size));
    let mut surface = page.surface();

    if let Some(bg) = options.background
        && bg.a > 0
        && let Some(rect) = Rect::from_xywh(0.0, 0.0, out_w, out_h)
    {
        let mut pb = PathBuilder::new();
        pb.push_rect(rect);
        if let Some(path) = pb.finish() {
            let opacity = NormalizedF32::new(f32::from(bg.a) / 255.0).unwrap_or(NormalizedF32::ONE);
            surface.set_fill(Some(Fill {
                paint: rgb::Color::new(bg.r, bg.g, bg.b).into(),
                opacity,
                rule: FillRule::NonZero,
            }));
            surface.draw_path(&path);
            surface.set_fill(None);
        }
    }

    let svg_settings = SvgSettings {
        embed_text: options.embed_text,
        filter_scale: options.filter_scale,
    };
    surface
        .draw_svg(&tree, page_size, svg_settings)
        .ok_or_else(|| Error::Pdf {
            message: "failed to render SVG onto PDF surface".to_string(),
        })?;

    surface.finish();
    page.finish();
    document.finish().map_err(|err| Error::Pdf {
        message: err.to_string(),
    })
}

/// Converts `svg` to a vector PDF document at the SVG's natural dimensions.
#[cfg_attr(docsrs, doc(cfg(feature = "pdf")))]
pub fn svg_to_pdf(svg: &str) -> Result<Vec<u8>> {
    svg_to_pdf_with(svg, &PdfOptions::default())
}

/// Converts `svg` to a vector PDF document, scaling to the given page width
/// and/or height in points.
///
/// If only one dimension is provided, the other is computed to preserve the
/// aspect ratio.
#[cfg_attr(docsrs, doc(cfg(feature = "pdf")))]
pub fn svg_to_pdf_with_size(svg: &str, width: Option<u32>, height: Option<u32>) -> Result<Vec<u8>> {
    if width == Some(0) || height == Some(0) {
        return Err(Error::Params {
            message: format!(
                "PDF output size must be positive (got width={width:?}, height={height:?})"
            ),
        });
    }
    svg_to_pdf_with(
        svg,
        &PdfOptions {
            width: width.map(|w| w as f32),
            height: height.map(|h| h as f32),
            ..PdfOptions::default()
        },
    )
}
