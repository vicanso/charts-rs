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

//! Isolated resource environment and deterministic execution scope (`ChartEnv`).

use std::borrow::Borrow;
use std::cell::RefCell;
use std::path::Path;
use std::sync::{Arc, OnceLock};

use super::Chart;
use super::diagram_lang::{
    DiagramLanguage, DiagramRenderOptions, DiagramRepairOutcome, DiagramValidation, render_diagram,
    render_diagram_with_limits, repair_diagram, repair_diagram_with_limits, validate_diagram,
    validate_diagram_with_limits,
};
use super::error::{Error, Result};
use super::fingerprint::format_fingerprint;
use super::font::{FontSlot, builtin_font_slot, measure_text_width_family};
use super::map_chart::{GeoSlot, builtin_geo_slot, insert_geo_cow, snapshot_global_geo_slot};
use super::markdown::{MarkdownOptions, MarkdownOutput, render_markdown};
use super::schema::{
    RenderLimits, RepairOptions, RepairOutcome, ValidationIssue, check_json_value_envelope,
    render_chart_from_json, render_chart_from_json_with_limits, render_chart_from_value,
    render_chart_from_value_with_limits, repair_chart_json_with_options, validate_chart_json,
    validate_chart_json_with_limits,
};
#[cfg(feature = "sources")]
use super::sources::{
    ConvertedDiagram, SourceFormat, convert_and_render_source,
    convert_and_render_source_with_limits, convert_source, convert_source_with_limits,
};
use super::theme::{
    Theme, ThemeSlot, builtin_theme_slot, insert_theme_cow, resolve_dark_theme_value,
    resolve_theme_value, snapshot_global_theme_slot,
};
use super::util::Box as ChartBox;

struct ActiveEnvFrame {
    fonts: Arc<FontSlot>,
    themes: Arc<ThemeSlot>,
    geo_maps: Arc<GeoSlot>,
    default_limits: Option<Arc<RenderLimits>>,
}

thread_local! {
    static ACTIVE_ENV: RefCell<Vec<ActiveEnvFrame>> = const { RefCell::new(Vec::new()) };
}

pub(crate) struct EnvScopeGuard {
    _private: (),
}

impl EnvScopeGuard {
    fn enter(env: &ChartEnv, default_limits: Option<Arc<RenderLimits>>) -> Self {
        ACTIVE_ENV.with(|cell| {
            cell.borrow_mut().push(ActiveEnvFrame {
                fonts: Arc::clone(&env.fonts),
                themes: Arc::clone(&env.themes),
                geo_maps: Arc::clone(&env.geo_maps),
                default_limits,
            });
        });
        Self { _private: () }
    }
}

impl Drop for EnvScopeGuard {
    fn drop(&mut self) {
        ACTIVE_ENV.with(|cell| {
            let _ = cell.borrow_mut().pop();
        });
    }
}

pub(crate) fn active_font_slot() -> Option<Arc<FontSlot>> {
    ACTIVE_ENV.with(|cell| cell.borrow().last().map(|frame| Arc::clone(&frame.fonts)))
}

pub(crate) fn try_with_active_themes<R>(f: impl FnOnce(&Arc<ThemeSlot>) -> R) -> Option<R> {
    let slot = ACTIVE_ENV.with(|cell| cell.borrow().last().map(|frame| Arc::clone(&frame.themes)));
    slot.map(|s| f(&s))
}

pub(crate) fn try_with_active_geo<R>(f: impl FnOnce(&Arc<GeoSlot>) -> R) -> Option<R> {
    let slot = ACTIVE_ENV.with(|cell| {
        cell.borrow()
            .last()
            .map(|frame| Arc::clone(&frame.geo_maps))
    });
    slot.map(|s| f(&s))
}

pub(crate) fn active_default_limits() -> Option<Arc<RenderLimits>> {
    ACTIVE_ENV.with(|cell| {
        cell.borrow()
            .last()
            .and_then(|frame| frame.default_limits.as_ref().map(Arc::clone))
    })
}

pub(crate) fn try_active_fingerprint() -> Option<String> {
    let slots = ACTIVE_ENV.with(|cell| {
        cell.borrow().last().map(|frame| {
            (
                Arc::clone(&frame.fonts),
                Arc::clone(&frame.themes),
                Arc::clone(&frame.geo_maps),
                frame.default_limits.as_ref().map(Arc::clone),
            )
        })
    });
    slots.map(|(fonts, themes, geo_maps, default_limits)| {
        let (_, font_digest) = fonts.digest();
        let theme_digest = themes.digest();
        let geo_digest = geo_maps.digest();
        format_fingerprint(
            font_digest,
            theme_digest,
            geo_digest,
            default_limits.as_deref(),
        )
    })
}

/// An isolated resource registry and deterministic execution context carrying
/// copy-on-write fonts (with lazy raster/PDF font databases), themes, GeoJSON
/// maps, and optional default [`RenderLimits`].
///
/// Cloning a [`ChartEnv`] is `O(1)`: font buffers, glyph tables, themes,
/// pre-parsed GeoJSON polygons, and unchanged lazy font databases are shared
/// zero-copy via `Arc` until mutated.
#[derive(Debug)]
pub struct ChartEnv {
    fonts: Arc<FontSlot>,
    themes: Arc<ThemeSlot>,
    geo_maps: Arc<GeoSlot>,
    limits: Option<Arc<RenderLimits>>,
    fingerprint: OnceLock<String>,
}

impl Clone for ChartEnv {
    fn clone(&self) -> Self {
        let fingerprint = OnceLock::new();
        if let Some(val) = self.fingerprint.get() {
            let _ = fingerprint.set(val.clone());
        }
        Self {
            fonts: Arc::clone(&self.fonts),
            themes: Arc::clone(&self.themes),
            geo_maps: Arc::clone(&self.geo_maps),
            limits: self.limits.as_ref().map(Arc::clone),
            fingerprint,
        }
    }
}

impl Default for ChartEnv {
    fn default() -> Self {
        Self::new()
    }
}

impl ChartEnv {
    /// Creates an isolated [`ChartEnv`] from the hermetic built-in baseline:
    /// embedded `Roboto`, the 10 built-in themes, an empty GeoJSON registry,
    /// and no default [`RenderLimits`].
    pub fn new() -> Self {
        Self {
            fonts: Arc::clone(builtin_font_slot().expect("embedded default font must be valid")),
            themes: Arc::clone(builtin_theme_slot()),
            geo_maps: Arc::clone(builtin_geo_slot()),
            limits: None,
            fingerprint: OnceLock::new(),
        }
    }

    /// Captures a copy-on-write snapshot of the current process-global font,
    /// theme, and GeoJSON registries with `limits` set to `None`.
    pub fn from_global() -> Self {
        Self {
            fonts: FontSlot::snapshot_from_global().expect("global font registry must initialize"),
            themes: snapshot_global_theme_slot(),
            geo_maps: snapshot_global_geo_slot(),
            limits: None,
            fingerprint: OnceLock::new(),
        }
    }

    /// Returns a derived [`ChartEnv`] sharing all resources zero-copy while
    /// binding `limits` as its default [`RenderLimits`].
    pub fn with_limits(&self, limits: impl Borrow<RenderLimits>) -> Self {
        let mut cloned = self.clone();
        cloned.limits = Some(Arc::new(limits.borrow().clone()));
        cloned.fingerprint = OnceLock::new();
        cloned
    }

    /// Returns a derived [`ChartEnv`] sharing all resources zero-copy with no
    /// default [`RenderLimits`].
    pub fn without_limits(&self) -> Self {
        let mut cloned = self.clone();
        cloned.limits = None;
        cloned.fingerprint = OnceLock::new();
        cloned
    }

    /// Replaces or clears the default [`RenderLimits`] on this environment.
    pub fn set_limits(&mut self, limits: Option<RenderLimits>) {
        self.limits = limits.map(Arc::new);
        self.fingerprint = OnceLock::new();
    }

    /// Returns the default [`RenderLimits`] bound to this environment, if any.
    pub fn limits(&self) -> Option<&RenderLimits> {
        self.limits.as_deref()
    }

    /// Registers borrowed font byte slices (TTF/OTF/TTC) into this environment.
    pub fn add_fonts(&mut self, fonts: &[&[u8]]) -> Result<()> {
        if FontSlot::register_cow_slices(&mut self.fonts, fonts)? {
            self.fingerprint = OnceLock::new();
        }
        Ok(())
    }

    /// Registers owned font buffers (TTF/OTF/TTC) into this environment without
    /// copying buffer bytes.
    pub fn add_font_buffers(&mut self, fonts: impl IntoIterator<Item = Vec<u8>>) -> Result<()> {
        if FontSlot::register_cow_buffers(&mut self.fonts, fonts)? {
            self.fingerprint = OnceLock::new();
        }
        Ok(())
    }

    /// Reads font files from disk and registers them into this environment.
    pub fn add_font_files<P: AsRef<Path>>(
        &mut self,
        paths: impl IntoIterator<Item = P>,
    ) -> Result<()> {
        let iter = paths.into_iter();
        let (_, upper) = iter.size_hint();
        let mut buffers = Vec::with_capacity(upper.unwrap_or(0));
        for path in iter {
            let path = path.as_ref();
            let bytes = std::fs::read(path).map_err(|source| Error::Io {
                path: path.to_path_buf(),
                source,
            })?;
            buffers.push(bytes);
        }
        self.add_font_buffers(buffers)
    }

    /// Lists all font families currently registered in this environment.
    pub fn get_font_families(&self) -> Result<Vec<String>> {
        Ok(self.fonts.list_families())
    }

    /// Measures `text` rendered in `font_family` at `font_size` using the
    /// fonts registered in this environment.
    pub fn measure_text_width_family(
        &self,
        font_family: &str,
        font_size: f32,
        text: &str,
    ) -> Result<ChartBox> {
        self.scope(|| measure_text_width_family(font_family, font_size, text))
    }

    /// Registers or replaces a named theme in this environment without mutating
    /// the global theme registry.
    pub fn add_theme(&mut self, name: &str, theme: Theme) {
        insert_theme_cow(&mut self.themes, name, theme);
        self.fingerprint = OnceLock::new();
    }

    /// Returns the resolved theme for `name` from this environment (falling back
    /// to the active default theme when unknown or empty).
    pub fn get_theme(&self, name: &str) -> Arc<Theme> {
        self.themes.get(name)
    }

    /// Lists all built-in and custom theme names registered in this environment.
    pub fn list_registered_themes(&self) -> Vec<String> {
        self.themes.list_names()
    }

    /// Resolves a light-mode theme JSON value (`null`, name, or inline object)
    /// against this environment's themes without mutating the global registry.
    pub fn resolve_theme_value(&self, value: &serde_json::Value) -> Result<Theme> {
        self.scope(|| resolve_theme_value(value))
    }

    /// Resolves a dark-mode theme JSON value (`null`, name, or inline object)
    /// against this environment's themes without mutating the global registry.
    pub fn resolve_dark_theme_value(&self, value: &serde_json::Value) -> Result<Theme> {
        self.scope(|| resolve_dark_theme_value(value))
    }

    /// Registers a named GeoJSON map in this environment without mutating the
    /// global map registry.
    pub fn register_geo_json(&mut self, name: &str, geo_json: serde_json::Value) -> Result<()> {
        insert_geo_cow(&mut self.geo_maps, name, &geo_json)?;
        self.fingerprint = OnceLock::new();
        Ok(())
    }

    /// Lists all GeoJSON map names registered in this environment in
    /// alphabetical order.
    pub fn list_geo_json(&self) -> Vec<String> {
        self.geo_maps.list_names()
    }

    /// Returns the deterministic rendering fingerprint for this environment.
    pub fn render_fingerprint(&self) -> String {
        self.fingerprint
            .get_or_init(|| {
                let (_, font_digest) = self.fonts.digest();
                let theme_digest = self.themes.digest();
                let geo_digest = self.geo_maps.digest();
                format_fingerprint(
                    font_digest,
                    theme_digest,
                    geo_digest,
                    self.limits.as_deref(),
                )
            })
            .clone()
    }

    /// Validates JSON chart `options` for `chart_type` using this
    /// environment's resources and optional default [`RenderLimits`].
    pub fn validate_chart_json(
        &self,
        chart_type: &str,
        options: &serde_json::Value,
    ) -> Result<Vec<ValidationIssue>> {
        self.scope(|| match self.limits {
            Some(ref limits) => validate_chart_json_with_limits(chart_type, options, limits),
            None => validate_chart_json(chart_type, options),
        })
    }

    /// Repairs common deterministic JSON issues for `chart_type` using this
    /// environment's resources and optional default [`RenderLimits`].
    pub fn repair_chart_json(
        &self,
        chart_type: &str,
        options: &serde_json::Value,
    ) -> Result<RepairOutcome> {
        self.repair_chart_json_with_options(chart_type, options, &RepairOptions::default())
    }

    /// Repairs common deterministic JSON issues with explicit [`RepairOptions`]
    /// using this environment's resources and optional default [`RenderLimits`].
    pub fn repair_chart_json_with_options(
        &self,
        chart_type: &str,
        options: &serde_json::Value,
        repair_options: &RepairOptions,
    ) -> Result<RepairOutcome> {
        self.scope(|| {
            repair_chart_json_with_options(
                chart_type,
                options,
                repair_options,
                self.limits.as_deref(),
            )
        })
    }

    /// Validates and renders a JSON chart payload string using this environment's
    /// resources and optional default [`RenderLimits`].
    pub fn render_chart_from_json(&self, chart_type: &str, json: &str) -> Result<String> {
        self.scope(|| match self.limits {
            Some(ref limits) => render_chart_from_json_with_limits(chart_type, json, limits),
            None => render_chart_from_json(chart_type, json),
        })
    }

    /// Validates and renders a parsed JSON chart value using this environment's
    /// resources and optional default [`RenderLimits`].
    pub fn render_chart_from_value(
        &self,
        chart_type: &str,
        options: &serde_json::Value,
    ) -> Result<String> {
        self.scope(|| match self.limits {
            Some(ref limits) => render_chart_from_value_with_limits(chart_type, options, limits),
            None => render_chart_from_value(chart_type, options),
        })
    }

    /// Deserializes a concrete chart type `C` from a JSON string using this
    /// environment's resources and optional default [`RenderLimits`] envelope.
    pub fn chart_from_json<C: Chart>(&self, json: &str) -> Result<C> {
        self.scope(|| {
            if let Some(ref limits) = self.limits {
                if json.len() > limits.max_json_bytes {
                    return Err(super::limits::fail_typed_limit(
                        "max_json_bytes",
                        format!(
                            "JSON payload ({} bytes) exceeds max_json_bytes ({})",
                            json.len(),
                            limits.max_json_bytes
                        ),
                    ));
                }
                let value: serde_json::Value = serde_json::from_str(json)?;
                check_json_value_envelope(C::chart_type_name(), &value, limits)?;
                let _guard = super::limits::LimitsGuard::enter_typed(limits);
                let chart = C::from_json_value(&value, json)?;
                chart.check_decoded_envelope(limits)?;
                Ok(chart)
            } else {
                C::from_json(json)
            }
        })
    }

    /// Renders any typed [`Chart`] (or `dyn Chart`) using this environment's
    /// isolated resources and optional default [`RenderLimits`].
    pub fn render_chart<C: Chart + ?Sized>(&self, chart: &C) -> Result<String> {
        self.scope(|| match self.limits {
            Some(ref limits) => {
                let guard = super::limits::LimitsGuard::enter_typed(limits);
                let svg = chart.svg()?;
                if guard.should_check_typed_svg_bytes() {
                    super::limits::check_svg_bytes(&svg)?;
                }
                Ok(svg)
            }
            None => chart.svg(),
        })
    }

    /// Validates diagram `source` explicitly as `language` using this
    /// environment's resources and optional default [`RenderLimits`].
    pub fn validate_diagram(&self, language: DiagramLanguage, source: &str) -> DiagramValidation {
        self.scope(|| match self.limits {
            Some(ref limits) => validate_diagram_with_limits(language, source, limits),
            None => validate_diagram(language, source),
        })
    }

    /// Repairs common deterministic formatting issues in `source` and validates
    /// against `language` using this environment's optional default [`RenderLimits`].
    pub fn repair_diagram(&self, language: DiagramLanguage, source: &str) -> DiagramRepairOutcome {
        self.scope(|| match self.limits {
            Some(ref limits) => repair_diagram_with_limits(language, source, limits),
            None => repair_diagram(language, source),
        })
    }

    /// Renders diagram `source` in `language` to SVG using this environment's
    /// resources and optional default [`RenderLimits`].
    pub fn render_diagram(
        &self,
        language: DiagramLanguage,
        source: &str,
        options: &DiagramRenderOptions,
    ) -> Result<String> {
        self.scope(|| match self.limits {
            Some(ref limits) => render_diagram_with_limits(language, source, options, limits),
            None => render_diagram(language, source, options),
        })
    }

    /// Transpiles structured `input` from `format` into target diagram source
    /// text using this environment's optional default [`RenderLimits`].
    #[cfg(feature = "sources")]
    #[cfg_attr(docsrs, doc(cfg(feature = "sources")))]
    pub fn convert_source(&self, format: SourceFormat, input: &str) -> Result<ConvertedDiagram> {
        self.scope(|| match self.limits {
            Some(ref limits) => convert_source_with_limits(format, input, limits),
            None => convert_source(format, input),
        })
    }

    /// Transpiles `input` from `format` and renders it to SVG using this
    /// environment's resources and optional default [`RenderLimits`].
    #[cfg(feature = "sources")]
    #[cfg_attr(docsrs, doc(cfg(feature = "sources")))]
    pub fn convert_and_render_source(
        &self,
        format: SourceFormat,
        input: &str,
        options: &DiagramRenderOptions,
    ) -> Result<(ConvertedDiagram, String)> {
        self.scope(|| match self.limits {
            Some(ref limits) => {
                convert_and_render_source_with_limits(format, input, options, limits)
            }
            None => convert_and_render_source(format, input, options),
        })
    }

    /// Processes diagram/chart code fences inside `markdown` using this
    /// environment's resources and inheriting [`ChartEnv::limits`] whenever
    /// `options.limits` is `None`.
    pub fn render_markdown(&self, markdown: &str, options: &MarkdownOptions) -> MarkdownOutput {
        self.scope(|| {
            let _guard = if options.limits.is_none() {
                self.limits
                    .as_deref()
                    .map(super::limits::LimitsGuard::enter_independent)
            } else {
                None
            };
            render_markdown(markdown, options)
        })
    }

    #[cfg(any(feature = "raster", feature = "pdf"))]
    fn check_export_svg(&self, svg: &str) -> Result<()> {
        if let Some(ref limits) = self.limits
            && svg.len() > limits.max_svg_bytes
        {
            return Err(Error::LimitExceeded {
                limit: "max_svg_bytes",
                message: format!(
                    "rendered SVG ({} bytes) exceeds max_svg_bytes ({})",
                    svg.len(),
                    limits.max_svg_bytes
                ),
            });
        }
        Ok(())
    }

    #[cfg(feature = "raster")]
    fn export_raster_options(
        &self,
        width: Option<u32>,
        height: Option<u32>,
    ) -> super::encoder::RasterOptions {
        let mut options = super::encoder::RasterOptions {
            width,
            height,
            ..Default::default()
        };
        if let Some(ref lim) = self.limits {
            let side = if lim.max_canvas_side.is_finite() && lim.max_canvas_side > 0.0 {
                lim.max_canvas_side.ceil() as u64
            } else {
                u64::MAX
            };
            options.max_pixels = side.saturating_mul(side);
        } else {
            options.max_pixels = u64::MAX;
        }
        options
    }

    /// Rasterizes `svg` into straight RGBA pixels using this environment's
    /// isolated fonts and `RasterOptions`.
    #[cfg(feature = "raster")]
    #[cfg_attr(docsrs, doc(cfg(feature = "raster")))]
    pub fn svg_to_rgba_with(
        &self,
        svg: &str,
        options: &super::encoder::RasterOptions,
    ) -> Result<(u32, u32, Vec<u8>)> {
        self.check_export_svg(svg)?;
        self.scope(|| super::encoder::svg_to_rgba_with(svg, options))
    }

    /// Rasterizes `svg` into straight RGBA pixels using this environment's
    /// isolated fonts.
    #[cfg(feature = "raster")]
    #[cfg_attr(docsrs, doc(cfg(feature = "raster")))]
    pub fn svg_to_rgba(
        &self,
        svg: &str,
        width: Option<u32>,
        height: Option<u32>,
    ) -> Result<(u32, u32, Vec<u8>)> {
        let options = self.export_raster_options(width, height);
        self.svg_to_rgba_with(svg, &options)
    }

    /// Encodes `svg` as PNG using this environment's isolated fonts and
    /// `RasterOptions`.
    #[cfg(feature = "png")]
    #[cfg_attr(docsrs, doc(cfg(feature = "png")))]
    pub fn svg_to_png_with(
        &self,
        svg: &str,
        options: &super::encoder::RasterOptions,
    ) -> Result<Vec<u8>> {
        self.check_export_svg(svg)?;
        self.scope(|| super::encoder::svg_to_png_with(svg, options))
    }

    /// Encodes `svg` as PNG using this environment's isolated fonts.
    #[cfg(feature = "png")]
    #[cfg_attr(docsrs, doc(cfg(feature = "png")))]
    pub fn svg_to_png(&self, svg: &str) -> Result<Vec<u8>> {
        self.svg_to_png_with_size(svg, None, None)
    }

    /// Encodes `svg` as PNG scaled to `width`/`height` using this environment's
    /// isolated fonts.
    #[cfg(feature = "png")]
    #[cfg_attr(docsrs, doc(cfg(feature = "png")))]
    pub fn svg_to_png_with_size(
        &self,
        svg: &str,
        width: Option<u32>,
        height: Option<u32>,
    ) -> Result<Vec<u8>> {
        let options = self.export_raster_options(width, height);
        self.svg_to_png_with(svg, &options)
    }

    /// Encodes `svg` as JPEG using this environment's isolated fonts and
    /// `RasterOptions`.
    #[cfg(feature = "jpeg")]
    #[cfg_attr(docsrs, doc(cfg(feature = "jpeg")))]
    pub fn svg_to_jpeg_with(
        &self,
        svg: &str,
        options: &super::encoder::RasterOptions,
    ) -> Result<Vec<u8>> {
        self.check_export_svg(svg)?;
        self.scope(|| super::encoder::svg_to_jpeg_with(svg, options))
    }

    /// Encodes `svg` as JPEG using this environment's isolated fonts.
    #[cfg(feature = "jpeg")]
    #[cfg_attr(docsrs, doc(cfg(feature = "jpeg")))]
    pub fn svg_to_jpeg(&self, svg: &str) -> Result<Vec<u8>> {
        self.svg_to_jpeg_with_size(svg, None, None)
    }

    /// Encodes `svg` as JPEG scaled to `width`/`height` using this environment's
    /// isolated fonts.
    #[cfg(feature = "jpeg")]
    #[cfg_attr(docsrs, doc(cfg(feature = "jpeg")))]
    pub fn svg_to_jpeg_with_size(
        &self,
        svg: &str,
        width: Option<u32>,
        height: Option<u32>,
    ) -> Result<Vec<u8>> {
        let options = self.export_raster_options(width, height);
        self.svg_to_jpeg_with(svg, &options)
    }

    /// Encodes `svg` as WebP using this environment's isolated fonts and
    /// `RasterOptions`.
    #[cfg(feature = "webp")]
    #[cfg_attr(docsrs, doc(cfg(feature = "webp")))]
    pub fn svg_to_webp_with(
        &self,
        svg: &str,
        options: &super::encoder::RasterOptions,
    ) -> Result<Vec<u8>> {
        self.check_export_svg(svg)?;
        self.scope(|| super::encoder::svg_to_webp_with(svg, options))
    }

    /// Encodes `svg` as WebP using this environment's isolated fonts.
    #[cfg(feature = "webp")]
    #[cfg_attr(docsrs, doc(cfg(feature = "webp")))]
    pub fn svg_to_webp(&self, svg: &str) -> Result<Vec<u8>> {
        self.svg_to_webp_with_size(svg, None, None)
    }

    /// Encodes `svg` as WebP scaled to `width`/`height` using this environment's
    /// isolated fonts.
    #[cfg(feature = "webp")]
    #[cfg_attr(docsrs, doc(cfg(feature = "webp")))]
    pub fn svg_to_webp_with_size(
        &self,
        svg: &str,
        width: Option<u32>,
        height: Option<u32>,
    ) -> Result<Vec<u8>> {
        let options = self.export_raster_options(width, height);
        self.svg_to_webp_with(svg, &options)
    }

    /// Encodes `svg` as AVIF using this environment's isolated fonts and
    /// `RasterOptions`.
    #[cfg(feature = "avif")]
    #[cfg_attr(docsrs, doc(cfg(feature = "avif")))]
    pub fn svg_to_avif_with(
        &self,
        svg: &str,
        options: &super::encoder::RasterOptions,
    ) -> Result<Vec<u8>> {
        self.check_export_svg(svg)?;
        self.scope(|| super::encoder::svg_to_avif_with(svg, options))
    }

    /// Encodes `svg` as AVIF using this environment's isolated fonts.
    #[cfg(feature = "avif")]
    #[cfg_attr(docsrs, doc(cfg(feature = "avif")))]
    pub fn svg_to_avif(&self, svg: &str) -> Result<Vec<u8>> {
        self.svg_to_avif_with_size(svg, None, None)
    }

    /// Encodes `svg` as AVIF scaled to `width`/`height` using this environment's
    /// isolated fonts.
    #[cfg(feature = "avif")]
    #[cfg_attr(docsrs, doc(cfg(feature = "avif")))]
    pub fn svg_to_avif_with_size(
        &self,
        svg: &str,
        width: Option<u32>,
        height: Option<u32>,
    ) -> Result<Vec<u8>> {
        let options = self.export_raster_options(width, height);
        self.svg_to_avif_with(svg, &options)
    }

    /// Converts `svg` to a vector PDF document using this environment's
    /// isolated fonts and `PdfOptions`.
    #[cfg(feature = "pdf")]
    #[cfg_attr(docsrs, doc(cfg(feature = "pdf")))]
    pub fn svg_to_pdf_with(&self, svg: &str, options: &super::pdf::PdfOptions) -> Result<Vec<u8>> {
        self.check_export_svg(svg)?;
        self.scope(|| super::pdf::svg_to_pdf_with(svg, options))
    }

    /// Converts `svg` to a vector PDF document using this environment's
    /// isolated fonts.
    #[cfg(feature = "pdf")]
    #[cfg_attr(docsrs, doc(cfg(feature = "pdf")))]
    pub fn svg_to_pdf(&self, svg: &str) -> Result<Vec<u8>> {
        self.svg_to_pdf_with(svg, &super::pdf::PdfOptions::default())
    }

    /// Converts `svg` to a vector PDF document scaled to `width`/`height`
    /// points using this environment's isolated fonts.
    #[cfg(feature = "pdf")]
    #[cfg_attr(docsrs, doc(cfg(feature = "pdf")))]
    pub fn svg_to_pdf_with_size(
        &self,
        svg: &str,
        width: Option<u32>,
        height: Option<u32>,
    ) -> Result<Vec<u8>> {
        self.check_export_svg(svg)?;
        self.scope(|| super::pdf::svg_to_pdf_with_size(svg, width, height))
    }

    /// Runs `f` on the current thread with this environment's isolated
    /// resources and optional default [`RenderLimits`] active.
    pub fn scope<R>(&self, f: impl FnOnce() -> R) -> R {
        let _guard = EnvScopeGuard::enter(self, self.limits.as_ref().map(Arc::clone));
        f()
    }

    #[cfg(test)]
    pub(crate) fn debug_font_data_weak(
        &self,
        family: &str,
    ) -> Option<std::sync::Weak<dyn AsRef<[u8]> + Send + Sync>> {
        self.fonts.font_data_weak(family)
    }
}
