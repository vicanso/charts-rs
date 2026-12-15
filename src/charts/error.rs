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

//! The single crate-level error type. It replaces what used to be four
//! separate per-module enums (`canvas`, `font`, `component`, `encoder`), so
//! callers match one type and `?` composes across the whole crate. Each of
//! those modules now re-exports `Error`/`Result` from here, keeping the old
//! `canvas::Error`, `font::Error`, … paths valid.

use std::fmt;

/// The crate-level error type returned by every fallible operation.
#[derive(Debug)]
// Non-exhaustive so future variants (and the `image-encoder`-gated ones that
// appear/disappear with that feature) are not a breaking change for downstream
// `match` arms; callers must include a wildcard arm.
#[non_exhaustive]
pub enum Error {
    /// Invalid chart parameters.
    Params {
        /// What was invalid.
        message: String,
    },
    /// Invalid JSON input.
    Json {
        /// The underlying JSON error.
        source: serde_json::Error,
    },
    /// The requested font family is not registered.
    FontNotFound {
        /// The font family that was requested.
        name: String,
    },
    /// The font data could not be parsed.
    ParseFont {
        /// The parse failure reported by the font parser.
        message: String,
    },
    /// Reading a file (such as a font file) failed.
    Io {
        /// Path of the file that could not be read.
        path: std::path::PathBuf,
        /// The underlying I/O error.
        source: std::io::Error,
    },

    // Raster encoding (image-encoder feature); the source types live behind
    // the optional `resvg` / `image` dependencies, so the variants are gated.
    /// The raster output size is invalid (zero width or height).
    #[cfg(feature = "raster")]
    Size {
        /// Output width.
        width: u32,
        /// Output height.
        height: u32,
    },
    /// The rendered pixel buffer could not be converted to an image.
    #[cfg(feature = "raster")]
    Raw {
        /// Size of the pixel buffer.
        size: usize,
    },
    /// The SVG could not be parsed for rasterization.
    #[cfg(feature = "raster")]
    Parse {
        /// The underlying SVG parse error.
        source: resvg::usvg::Error,
    },
    /// A resource, rasterization, or PDF export limit (such as [`RenderLimits::max_nodes`](crate::RenderLimits::max_nodes),
    /// `RenderLimits::max_svg_bytes`, `RasterOptions::max_pixels`, or `PdfOptions::max_page_size`) was exceeded.
    LimitExceeded {
        /// Name of the exceeded limit (e.g. `"max_nodes"`, `"max_pixels"`).
        limit: &'static str,
        /// Human-readable description of the violation.
        message: String,
    },
    /// The image encoder failed.
    #[cfg(any(feature = "png", feature = "jpeg", feature = "webp", feature = "avif"))]
    Image {
        /// The underlying encoding error.
        source: image::ImageError,
    },
    /// Vector PDF export failed while parsing SVG or serializing PDF.
    #[cfg(feature = "pdf")]
    Pdf {
        /// Human-readable description of the SVG parse or PDF serialization failure.
        message: String,
    },

    /// Light and dark passes produced incompatible geometry or SVG element
    /// structures when rendering with `dark_theme`.
    DarkThemeIncompatible {
        /// Human-readable description of the incompatibility.
        message: String,
    },

    /// Invalid or unsupported Mermaid diagram input.
    #[cfg(feature = "mermaid")]
    Mermaid {
        /// 1-based source line number where the error occurred, if known.
        line: Option<usize>,
        /// What was invalid or unsupported.
        message: String,
    },

    /// Invalid or unsupported Graphviz DOT diagram input.
    #[cfg(feature = "dot")]
    Dot {
        /// 1-based source line number where the error occurred, if known.
        line: Option<usize>,
        /// What was invalid or unsupported.
        message: String,
    },

    /// Invalid or unsupported diagram language or source-format input.
    Diagram {
        /// Diagram language or source format slug (e.g. `"plantuml"`, `"dbml"`, `"sql_ddl"`).
        language: &'static str,
        /// 1-based source line number where the error occurred, if known.
        line: Option<usize>,
        /// Machine-readable error code (e.g. `"unsupported_syntax"`, `"syntax_error"`, `"language_mismatch"`).
        code: &'static str,
        /// Human-readable description of what was invalid or unsupported.
        message: String,
        /// Actionable fix or alternative suggestion for callers and LLMs.
        suggestion: Option<String>,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Params { message } => write!(f, "Params is invalid: {message}"),
            Error::Json { source } => write!(f, "Json is invalid: {source}"),
            Error::FontNotFound { name } => write!(f, "Error font: {name} not found"),
            Error::ParseFont { message } => write!(f, "Error parse font: {message}"),
            Error::Io { path, source } => write!(f, "Error reading {}: {source}", path.display()),
            #[cfg(feature = "raster")]
            Error::Size { width, height } => {
                write!(f, "Image size is invalid, width: {width}, height: {height}")
            }
            #[cfg(feature = "raster")]
            Error::Raw { size } => write!(f, "Image from raw is fail, size:{size}"),
            #[cfg(feature = "raster")]
            Error::Parse { source } => write!(f, "Error to parse: {source}"),
            Error::LimitExceeded { limit, message } => {
                write!(f, "Limit exceeded ({limit}): {message}")
            }
            Error::DarkThemeIncompatible { message } => {
                write!(f, "Incompatible dark_theme: {message}")
            }
            #[cfg(any(feature = "png", feature = "jpeg", feature = "webp", feature = "avif"))]
            Error::Image { source } => write!(f, "Encode fail: {source}"),
            #[cfg(feature = "pdf")]
            Error::Pdf { message } => write!(f, "PDF encode fail: {message}"),
            #[cfg(feature = "mermaid")]
            Error::Mermaid { line, message } => match line {
                Some(line) => write!(f, "Mermaid error at line {line}: {message}"),
                None => write!(f, "Mermaid error: {message}"),
            },
            #[cfg(feature = "dot")]
            Error::Dot { line, message } => match line {
                Some(line) => write!(f, "DOT error at line {line}: {message}"),
                None => write!(f, "DOT error: {message}"),
            },
            Error::Diagram {
                language,
                line,
                code: _,
                message,
                suggestion,
            } => {
                match line {
                    Some(line) => write!(f, "{language} error at line {line}: {message}")?,
                    None => write!(f, "{language} error: {message}")?,
                }
                if let Some(hint) = suggestion {
                    write!(f, " (suggestion: {hint})")?;
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Json { source } => Some(source),
            Error::Io { source, .. } => Some(source),
            #[cfg(feature = "raster")]
            Error::Parse { source } => Some(source),
            #[cfg(any(feature = "png", feature = "jpeg", feature = "webp", feature = "avif"))]
            Error::Image { source } => Some(source),
            _ => None,
        }
    }
}

impl Error {
    /// Returns a short, machine-readable error code for structured callers.
    pub fn code(&self) -> &'static str {
        match self {
            Error::Params { .. } => "params",
            Error::Json { .. } => "json",
            Error::FontNotFound { .. } => "font_not_found",
            Error::ParseFont { .. } => "parse_font",
            Error::Io { .. } => "io",
            #[cfg(feature = "raster")]
            Error::Size { .. } => "image_size",
            #[cfg(feature = "raster")]
            Error::Raw { .. } => "image_raw",
            #[cfg(feature = "raster")]
            Error::Parse { .. } => "svg_parse",
            Error::LimitExceeded { .. } => "limit_exceeded",
            Error::DarkThemeIncompatible { .. } => "dark_theme_incompatible",
            #[cfg(any(feature = "png", feature = "jpeg", feature = "webp", feature = "avif"))]
            Error::Image { .. } => "image_encode",
            #[cfg(feature = "pdf")]
            Error::Pdf { .. } => "pdf_encode",
            #[cfg(feature = "mermaid")]
            Error::Mermaid { .. } => "mermaid",
            #[cfg(feature = "dot")]
            Error::Dot { .. } => "dot",
            Error::Diagram { code, .. } => code,
        }
    }
}

impl From<serde_json::Error> for Error {
    fn from(value: serde_json::Error) -> Self {
        Error::Json { source: value }
    }
}

/// The crate-level result type.
pub type Result<T, E = Error> = std::result::Result<T, E>;
