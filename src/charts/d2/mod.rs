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

//! Pure-Rust D2 diagram parser, strict subset validator, and SVG renderer.
//!
//! Supports declarative nodes, nested containers, edges (`->`, `<-`, `<->`,
//! `--`, chained edges, and `(a -> b)[idx]` overrides), `direction`,
//! `classes`, `sql_table` / `class` record boxes, 21 built-in shapes,
//! `style.*` customization, multiline `|md` / code blocks, and strict
//! structured `Error::Diagram` rejection of imports (`@import` / `...@file`),
//! unsupported `vars` / `${...}` substitutions, and multi-board `scenarios` /
//! `layers` / `steps`.

mod parser;
mod render;

use super::base::{ChartBase, apply_title_json, check_theme_name};
use super::error::{Error, Result};
use super::font::DEFAULT_FONT_FAMILY;
use super::params::{
    get_bool_from_value, get_color_from_value, get_f32_from_value, get_margin_from_value,
    get_sketch_from_value, get_string_from_value, get_texts_from_value,
};
use super::theme::{Theme, get_default_theme_name, get_theme};

/// A D2 declarative diagram rendered into pure SVG (and optionally raster
/// images).
///
/// Mirrors `DotChart`: by default (`width == 0.0` and
/// `height == 0.0`), the SVG canvas auto-sizes to fit the laid-out diagram;
/// setting `width` and/or `height` scales the diagram proportionally via
/// `viewBox`. Hyperlinks (`link: ...`) are suppressed by default unless
/// [`allow_links`](Self::allow_links) is explicitly set to `true`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct D2Chart {
    /// Shared chart options (`margin`, `font_family`, `title`, `sub_title`,
    /// `background_color`, `compact`, `texts`); exposed directly via `Deref`.
    pub base: ChartBase,
    /// D2 diagram source text.
    pub source: String,
    /// When `true`, safe `link` attributes wrap nodes and containers in SVG
    /// `<a href="...">` elements. Defaults to `false` so untrusted D2 sources
    /// do not emit clickable links unless explicitly opted in.
    pub allow_links: bool,
    theme_name: Option<String>,
    custom_theme: Option<std::sync::Arc<Theme>>,
    explicit_background: bool,
    explicit_font_family: bool,
    explicit_sketch: bool,
}

impl std::ops::Deref for D2Chart {
    type Target = ChartBase;
    fn deref(&self) -> &ChartBase {
        &self.base
    }
}

impl std::ops::DerefMut for D2Chart {
    fn deref_mut(&mut self) -> &mut ChartBase {
        &mut self.base
    }
}

impl D2Chart {
    /// Creates a D2 chart with the default theme and automatic sizing.
    pub fn new(source: impl Into<String>) -> Self {
        Self::new_with_theme(source, &get_default_theme_name())
    }

    /// Creates a D2 chart with a specific theme and automatic sizing.
    pub fn new_with_theme(source: impl Into<String>, theme: &str) -> Self {
        let mut chart = Self {
            base: ChartBase::default(),
            source: source.into(),
            allow_links: false,
            theme_name: (!theme.is_empty()).then(|| theme.to_string()),
            custom_theme: None,
            explicit_background: false,
            explicit_font_family: false,
            explicit_sketch: false,
        };
        let mut y_axis_configs = vec![];
        chart.base.fill_theme(get_theme(theme), &mut y_axis_configs);
        // `0.0` signals auto-size to the D2 layout engine.
        chart.base.width = 0.0;
        chart.base.height = 0.0;
        chart
    }

    pub(crate) fn new_with_resolved_theme(
        source: impl Into<String>,
        theme: std::sync::Arc<Theme>,
    ) -> Self {
        let mut chart = Self {
            base: ChartBase::default(),
            source: source.into(),
            allow_links: false,
            theme_name: None,
            custom_theme: Some(std::sync::Arc::clone(&theme)),
            explicit_background: false,
            explicit_font_family: false,
            explicit_sketch: false,
        };
        let mut y_axis_configs = vec![];
        chart.base.fill_theme(theme, &mut y_axis_configs);
        chart.base.width = 0.0;
        chart.base.height = 0.0;
        chart
    }

    /// Creates a D2 chart from a JSON options document.
    pub fn from_json(data: &str) -> Result<Self> {
        let value: serde_json::Value = serde_json::from_str(data)?;
        super::schema::validate(&value, &[super::schema::D2_FIELDS])?;

        let source = get_string_from_value(&value, "source").unwrap_or_default();
        let mut chart = if value.get("theme").is_some_and(serde_json::Value::is_object) {
            Self::new_with_resolved_theme(source, super::theme::resolve_option_theme(&value)?)
        } else {
            let theme = get_string_from_value(&value, "theme").unwrap_or_default();
            check_theme_name(&theme)?;
            Self::new_with_theme(source, &theme)
        };

        if let Some(width) = get_f32_from_value(&value, "width") {
            chart.width = width;
        }
        if let Some(height) = get_f32_from_value(&value, "height") {
            chart.height = height;
        }
        if let Some(x) = get_f32_from_value(&value, "x") {
            chart.x = x;
        }
        if let Some(y) = get_f32_from_value(&value, "y") {
            chart.y = y;
        }
        if let Some(margin) = get_margin_from_value(&value, "margin") {
            chart.margin = margin;
        }
        if let Some(font_family) = get_string_from_value(&value, "font_family") {
            chart.font_family = font_family;
            chart.explicit_font_family = true;
        }
        if let Some(bg) = get_color_from_value(&value, "background_color") {
            chart.background_color = bg;
            chart.explicit_background = true;
        }
        if let Some(compact) = get_bool_from_value(&value, "compact") {
            chart.compact = compact;
        }
        if let Some(text_as_paths) = get_bool_from_value(&value, "text_as_paths") {
            chart.text_as_paths = text_as_paths;
        }
        if let Some(allow_links) = get_bool_from_value(&value, "allow_links") {
            chart.allow_links = allow_links;
        }
        if let Some(sketch) = get_sketch_from_value(&value, "sketch") {
            chart.base.sketch = sketch;
            chart.base.explicit_sketch = true;
            chart.explicit_sketch = true;
        }
        chart.base.apply_diagram_interaction_json(&value);

        apply_title_json(&value, "title", &mut chart.title);
        apply_title_json(&value, "sub_title", &mut chart.sub_title);

        if let Some(texts) = get_texts_from_value(&value, "texts") {
            chart.texts = texts;
        }
        let light_for_dark = chart.active_theme();
        chart.base.dark_theme = super::theme::resolve_option_dark_theme(&value, &light_for_dark)?;

        Ok(chart)
    }

    /// Renders the D2 diagram to an SVG string.
    pub fn svg(&self) -> Result<String> {
        let (svg, _, _) = self.render()?;
        Ok(svg)
    }

    fn active_theme(&self) -> std::sync::Arc<Theme> {
        if let Some(ref custom) = self.custom_theme {
            return std::sync::Arc::clone(custom);
        }
        let theme_name = self
            .theme_name
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(get_default_theme_name);
        get_theme(&theme_name)
    }

    pub(crate) fn to_dark_pass(&self, dark: &std::sync::Arc<Theme>) -> Self {
        let light = self.active_theme();
        let custom_bg = self.has_custom_background();
        let mut dc = self.clone();
        dc.custom_theme = Some(std::sync::Arc::clone(dark));
        dc.theme_name = None;
        super::adaptive::apply_diagram_dark_theme_delta(&mut dc.base, &light, dark, custom_bg);
        dc
    }

    pub(crate) fn render(&self) -> Result<(String, f32, f32)> {
        super::adaptive::render_diagram_svg(
            self,
            |c| &c.base,
            |c| &mut c.base,
            Self::active_theme,
            Self::to_dark_pass,
            Self::render_single,
        )
    }

    fn render_single(&self) -> Result<(String, f32, f32)> {
        if self.source.trim().is_empty() {
            return Err(Error::Diagram {
                language: "d2",
                line: None,
                code: "syntax_error",
                message: "D2 source is empty".to_string(),
                suggestion: Some("provide D2 declarations such as `a -> b: label`".to_string()),
            });
        }
        let graph = parser::parse_d2(&self.source)?;
        let theme = self.active_theme();
        render::render(self, &graph, &theme)
    }

    pub(crate) fn has_custom_background(&self) -> bool {
        if self.explicit_background {
            return true;
        }
        let orig_theme = self.active_theme();
        self.base.background_color != orig_theme.background_color
    }

    #[allow(dead_code)]
    pub(crate) fn has_custom_font_family(&self) -> bool {
        if self.explicit_font_family {
            return true;
        }
        let orig_theme = self.active_theme();
        !self.base.font_family.is_empty() && self.base.font_family != orig_theme.font_family
    }

    #[allow(dead_code)]
    pub(crate) fn set_explicit_background_color(&mut self, color: super::color::Color) {
        self.base.background_color = color;
        self.explicit_background = true;
    }

    #[allow(dead_code)]
    pub(crate) fn set_explicit_font_family(&mut self, font_family: String) {
        self.base.font_family = font_family;
        self.explicit_font_family = true;
    }

    #[allow(dead_code)]
    pub(crate) fn set_explicit_sketch(&mut self, sketch: Option<super::common::SketchConfig>) {
        self.base.sketch = sketch;
        self.base.explicit_sketch = true;
        self.explicit_sketch = true;
    }

    pub(crate) fn resolved_font_family(&self, theme: &Theme) -> String {
        if !self.base.font_family.is_empty() {
            self.base.font_family.clone()
        } else if !theme.font_family.is_empty() {
            theme.font_family.clone()
        } else {
            DEFAULT_FONT_FAMILY.to_string()
        }
    }
}

/// Validates a D2 diagram source string without rendering SVG.
///
/// Rejects empty diagrams, `@import` / `...@file` imports (`unsafe_import`),
/// unsupported `vars` / `${...}` substitutions or multi-board `scenarios` /
/// `layers` / `steps` (`unsupported_syntax`), and malformed syntax with
/// line-numbered [`Error::Diagram`] diagnostics.
#[cfg_attr(docsrs, doc(cfg(feature = "d2")))]
pub fn d2_validate(source: &str) -> Result<()> {
    if source.trim().is_empty() {
        return Err(Error::Diagram {
            language: "d2",
            line: None,
            code: "syntax_error",
            message: "D2 source is empty".to_string(),
            suggestion: Some("provide D2 declarations such as `a -> b: label`".to_string()),
        });
    }
    parser::parse_d2(source).map(|_| ())
}

/// Renders a D2 diagram source string directly to SVG using the default theme.
#[cfg_attr(docsrs, doc(cfg(feature = "d2")))]
pub fn d2_to_svg(source: &str) -> Result<String> {
    D2Chart::new(source).svg()
}

/// Renders a D2 diagram source string directly to SVG using the specified theme.
#[cfg_attr(docsrs, doc(cfg(feature = "d2")))]
pub fn d2_to_svg_with_theme(source: &str, theme: &str) -> Result<String> {
    check_theme_name(theme)?;
    D2Chart::new_with_theme(source, theme).svg()
}
