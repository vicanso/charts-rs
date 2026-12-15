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

//! Pure-Rust Mermaid diagram parser and SVG renderer.

mod adapters;
mod architecture;
mod block;
mod class;
mod er;
mod flowchart;
mod git_graph;
mod journey;
mod kanban;
mod mindmap;
mod packet;
mod preprocess;
mod quadrant;
mod requirement;
mod sequence;
mod state;

pub(crate) use super::diagram::{ClickLink, DiagramRenderContext, draw, layout, style, text};

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use super::base::{
    ChartBase, apply_title_json, check_theme_name, compute_diagram_header_height,
    create_scaled_diagram_canvas, draw_diagram_header,
};
use super::canvas::Canvas;
use super::error::{Error, Result};
use super::font::DEFAULT_FONT_FAMILY;
use super::params::{
    get_bool_from_value, get_color_from_value, get_f32_from_value, get_margin_from_value,
    get_sketch_from_value, get_string_from_value, get_texts_from_value,
};
use super::theme::{THEME_DARK, THEME_LIGHT, Theme, get_default_theme_name, get_theme};
use preprocess::{DiagramKind, preprocess};

/// A Mermaid diagram rendered into pure SVG (and optionally raster images).
///
/// Supports `flowchart` / `graph`, `sequenceDiagram`, `stateDiagram` /
/// `stateDiagram-v2`, `classDiagram` / `classDiagram-v2`, `erDiagram`,
/// `mindmap`, `quadrantChart`, `pie`, `gantt`, `sankey-beta`, `xychart-beta`,
/// `radar-beta` / `radar`, `treemap-beta` / `treemap`, `timeline`,
/// `packet-beta` / `packet`, `kanban`, `gitGraph`, `block-beta` / `block`,
/// `architecture-beta` / `architecture`, `journey`, and `requirementDiagram`,
/// inheriting styling from the active `charts-rs` [`Theme`](crate::Theme).
///
/// By default (`width == 0.0` and `height == 0.0`), graph/diagram engines
/// (`flowchart`, `sequenceDiagram`, `stateDiagram`, `classDiagram`,
/// `erDiagram`, `mindmap`, `packet-beta`, `kanban`, `gitGraph`, `block-beta`,
/// `architecture-beta`, `journey`, `requirementDiagram`)
/// size their SVG canvas automatically to fit the
/// laid-out diagram; setting `width` and/or `height` scales the diagram
/// proportionally via `viewBox`.
#[derive(Clone, Debug, PartialEq)]
pub struct MermaidChart {
    /// Shared chart options (`margin`, `font_family`, `title`, `sub_title`,
    /// `background_color`, `compact`, `texts`); exposed directly via `Deref`.
    pub base: ChartBase,
    /// Mermaid diagram source text.
    pub source: String,
    /// When `true` (the default), safe `click` link directives wrap nodes in
    /// SVG `<a href="...">` elements. Set to `false` to disable all emitted
    /// hyperlinks when rendering untrusted input.
    pub allow_links: bool,
    /// Custom Mermaid `themeVariables` color and palette overrides (applied on top
    /// of frontmatter / `%%{init}%%` `themeVariables`).
    pub theme_variables: HashMap<String, String>,
    theme_name: Option<String>,
    custom_theme: Option<Arc<Theme>>,
    explicit_background: bool,
    explicit_font_family: bool,
    explicit_sketch: bool,
    effective_theme_variables: BTreeMap<String, String>,
    effective_theme_is_base: bool,
}

impl Default for MermaidChart {
    fn default() -> Self {
        Self {
            base: ChartBase::default(),
            source: String::new(),
            allow_links: true,
            theme_name: None,
            custom_theme: None,
            theme_variables: HashMap::new(),
            explicit_background: false,
            explicit_font_family: false,
            explicit_sketch: false,
            effective_theme_variables: BTreeMap::new(),
            effective_theme_is_base: false,
        }
    }
}

impl std::ops::Deref for MermaidChart {
    type Target = ChartBase;
    fn deref(&self) -> &ChartBase {
        &self.base
    }
}

impl std::ops::DerefMut for MermaidChart {
    fn deref_mut(&mut self) -> &mut ChartBase {
        &mut self.base
    }
}

impl MermaidChart {
    /// Creates a Mermaid chart with the default theme and automatic sizing.
    pub fn new(source: impl Into<String>) -> Self {
        Self::new_with_theme(source, &get_default_theme_name())
    }

    /// Creates a Mermaid chart with a specific theme and automatic sizing.
    pub fn new_with_theme(source: impl Into<String>, theme: &str) -> Self {
        let mut chart = Self {
            base: ChartBase::default(),
            source: source.into(),
            allow_links: true,
            theme_name: (!theme.is_empty()).then(|| theme.to_string()),
            custom_theme: None,
            theme_variables: HashMap::new(),
            explicit_background: false,
            explicit_font_family: false,
            explicit_sketch: false,
            effective_theme_variables: BTreeMap::new(),
            effective_theme_is_base: false,
        };
        let mut y_axis_configs = vec![];
        chart.base.fill_theme(get_theme(theme), &mut y_axis_configs);
        // `0.0` signals auto-size to the Mermaid layout engines.
        chart.base.width = 0.0;
        chart.base.height = 0.0;
        chart
    }

    pub(crate) fn new_with_resolved_theme(source: impl Into<String>, theme: Arc<Theme>) -> Self {
        let mut chart = Self {
            base: ChartBase::default(),
            source: source.into(),
            allow_links: true,
            theme_name: None,
            custom_theme: Some(Arc::clone(&theme)),
            theme_variables: HashMap::new(),
            explicit_background: false,
            explicit_font_family: false,
            explicit_sketch: false,
            effective_theme_variables: BTreeMap::new(),
            effective_theme_is_base: false,
        };
        let mut y_axis_configs = vec![];
        chart.base.fill_theme(theme, &mut y_axis_configs);
        chart.base.width = 0.0;
        chart.base.height = 0.0;
        chart
    }

    /// Creates a Mermaid chart from a JSON options document.
    pub fn from_json(data: &str) -> Result<Self> {
        let value: serde_json::Value = serde_json::from_str(data)?;
        super::schema::validate(&value, &[super::schema::MERMAID_FIELDS])?;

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
            chart.explicit_sketch = true;
        }
        chart.base.apply_diagram_interaction_json(&value);
        if let Some(tv) = value.get("theme_variables").and_then(|v| v.as_object()) {
            for (k, v) in tv {
                let val = match v {
                    serde_json::Value::String(s) => s.trim().to_string(),
                    serde_json::Value::Bool(b) => b.to_string(),
                    serde_json::Value::Number(n) if n.as_f64().is_some_and(f64::is_finite) => {
                        n.to_string()
                    }
                    _ => continue,
                };
                if !val.is_empty() {
                    chart.theme_variables.insert(k.clone(), val);
                }
            }
        }

        apply_title_json(&value, "title", &mut chart.title);
        apply_title_json(&value, "sub_title", &mut chart.sub_title);

        if let Some(texts) = get_texts_from_value(&value, "texts") {
            chart.texts = texts;
        }
        let light_for_dark = chart.initial_theme();
        chart.base.dark_theme = super::theme::resolve_option_dark_theme(&value, &light_for_dark)?;

        Ok(chart)
    }

    /// Renders the Mermaid diagram to an SVG string.
    pub fn svg(&self) -> Result<String> {
        let (svg, _, _) = self.render()?;
        Ok(svg)
    }

    fn has_custom_sketch(&self) -> bool {
        self.explicit_sketch || self.base.explicit_sketch || self.base.sketch.is_some()
    }

    pub(crate) fn to_dark_pass(&self, dark: &std::sync::Arc<Theme>) -> Self {
        let light = self.initial_theme();
        let custom_bg = self.has_custom_background();
        let mut dc = self.clone();
        dc.custom_theme = Some(std::sync::Arc::clone(dark));
        dc.theme_name = None;
        super::adaptive::apply_diagram_dark_theme_delta(&mut dc.base, &light, dark, custom_bg);
        dc
    }

    /// Renders the diagram and returns `(svg, actual_width, actual_height)`.
    pub(crate) fn render(&self) -> Result<(String, f32, f32)> {
        super::adaptive::render_diagram_svg(
            self,
            |c| &c.base,
            |c| &mut c.base,
            Self::initial_theme,
            Self::to_dark_pass,
            Self::render_single,
        )
    }

    fn render_single(&self) -> Result<(String, f32, f32)> {
        if self.source.trim().is_empty() {
            return Err(Error::Mermaid {
                line: None,
                message: "empty Mermaid diagram".to_string(),
            });
        }
        let prep = preprocess(&self.source)?;
        let mut merged_vars = prep.init_config.theme_variables.clone();
        for (k, v) in &self.theme_variables {
            merged_vars.insert(k.clone(), v.clone());
        }

        let mut effective_theme = match &self.theme_name {
            Some(name) if !name.is_empty() => name.clone(),
            _ => prep
                .init_theme
                .clone()
                .unwrap_or_else(get_default_theme_name),
        };
        if self.custom_theme.is_none()
            && (self.theme_name.as_deref().unwrap_or("").is_empty()
                || prep.init_config.theme_is_base)
        {
            if let Some(dm) = style::lookup_theme_var(&merged_vars, "darkMode") {
                if dm.trim().eq_ignore_ascii_case("true") {
                    effective_theme = THEME_DARK.to_string();
                } else if dm.trim().eq_ignore_ascii_case("false") {
                    effective_theme = THEME_LIGHT.to_string();
                }
            } else if !self.has_custom_background()
                && let Some(bg) = style::lookup_theme_color(&merged_vars, "background")
                && !bg.is_transparent()
            {
                effective_theme = if bg.is_light() {
                    THEME_LIGHT.to_string()
                } else {
                    THEME_DARK.to_string()
                };
            }
        }
        if self.custom_theme.is_none() {
            check_theme_name(&effective_theme)?;
        }

        let mut effective_chart = self.clone();
        if !self.has_custom_font_family() {
            if let Some(ff) =
                style::lookup_theme_var(&merged_vars, "fontFamily").filter(|s| !s.trim().is_empty())
            {
                effective_chart.base.font_family = ff.trim().to_string();
            } else if let Some(ref ff) = prep.init_config.font_family {
                effective_chart.base.font_family = ff.clone();
            }
        }
        let orig_theme = self.initial_theme();
        if !merged_vars.is_empty() {
            if effective_chart.base.title.font.color == orig_theme.title.font.color {
                effective_chart.base.title.font.color = super::color::Color::default();
            }
            if effective_chart.base.sub_title.font.color == orig_theme.sub_title.font.color {
                effective_chart.base.sub_title.font.color = super::color::Color::default();
            }
        }
        if !self.has_custom_sketch()
            && let Some(ref look) = prep.init_config.look
            && look.eq_ignore_ascii_case("handdrawn")
        {
            effective_chart.base.sketch = Some(super::common::SketchConfig {
                seed: prep.init_config.hand_drawn_seed.unwrap_or(42),
                ..Default::default()
            });
        } else if let Some(ref mut sk) = effective_chart.base.sketch
            && !self.explicit_sketch
            && let Some(seed) = prep.init_config.hand_drawn_seed
        {
            sk.seed = seed;
        }
        effective_chart.effective_theme_variables = merged_vars;
        effective_chart.effective_theme_is_base = prep.init_config.theme_is_base;

        let mut effective_init = prep.init_config.clone();
        if let Some(fs_str) =
            style::lookup_theme_var(&effective_chart.effective_theme_variables, "fontSize")
            && let Ok(fs) = fs_str.trim().trim_end_matches("px").parse::<f32>()
            && fs.is_finite()
        {
            effective_init.font_size = Some(fs.clamp(6.0, 72.0));
        }

        let chart_ref = &effective_chart;

        let (svg, w, h) = match prep.kind {
            DiagramKind::Flowchart(dir) => flowchart::render(
                chart_ref,
                &effective_theme,
                prep.title.as_deref(),
                dir,
                &effective_init,
                &prep.lines,
            ),
            DiagramKind::Sequence => sequence::render(
                chart_ref,
                &effective_theme,
                prep.title.as_deref(),
                &effective_init,
                &prep.lines,
            ),
            DiagramKind::State => state::render(
                chart_ref,
                &effective_theme,
                prep.title.as_deref(),
                &prep.lines,
            ),
            DiagramKind::Class => class::render(
                chart_ref,
                &effective_theme,
                prep.title.as_deref(),
                &prep.lines,
            ),
            DiagramKind::Er => er::render(
                chart_ref,
                &effective_theme,
                prep.title.as_deref(),
                &prep.lines,
            ),
            DiagramKind::Mindmap => mindmap::render(
                chart_ref,
                &effective_theme,
                prep.title.as_deref(),
                &prep.lines,
            ),
            DiagramKind::Quadrant => quadrant::render(
                chart_ref,
                &effective_theme,
                prep.title.as_deref(),
                &prep.lines,
            ),
            DiagramKind::Radar => adapters::radar::render(
                chart_ref,
                &effective_theme,
                prep.title.as_deref(),
                &prep.lines,
            ),
            DiagramKind::Treemap => adapters::treemap::render(
                chart_ref,
                &effective_theme,
                prep.title.as_deref(),
                &prep.lines,
            ),
            DiagramKind::Pie {
                show_data,
                inline_title,
            } => adapters::pie::render(
                chart_ref,
                &effective_theme,
                prep.title.as_deref(),
                show_data,
                inline_title.as_deref(),
                &prep.lines,
            ),
            DiagramKind::Gantt => adapters::gantt::render(
                chart_ref,
                &effective_theme,
                prep.title.as_deref(),
                &prep.lines,
            ),
            DiagramKind::Sankey => adapters::sankey::render(
                chart_ref,
                &effective_theme,
                prep.title.as_deref(),
                &prep.lines,
            ),
            DiagramKind::Timeline => adapters::timeline::render(
                chart_ref,
                &effective_theme,
                prep.title.as_deref(),
                &prep.lines,
            ),
            DiagramKind::Packet => packet::render(
                chart_ref,
                &effective_theme,
                prep.title.as_deref(),
                &prep.lines,
            ),
            DiagramKind::Kanban => kanban::render(
                chart_ref,
                &effective_theme,
                prep.title.as_deref(),
                &prep.lines,
            ),
            DiagramKind::GitGraph => git_graph::render(
                chart_ref,
                &effective_theme,
                prep.title.as_deref(),
                &prep.lines,
            ),
            DiagramKind::Block => block::render(
                chart_ref,
                &effective_theme,
                prep.title.as_deref(),
                &effective_init,
                &prep.lines,
            ),
            DiagramKind::Architecture => architecture::render(
                chart_ref,
                &effective_theme,
                prep.title.as_deref(),
                &effective_init,
                &prep.lines,
            ),
            DiagramKind::XyChart { horizontal } => adapters::xychart::render(
                chart_ref,
                &effective_theme,
                prep.title.as_deref(),
                horizontal,
                effective_init.xychart_show_legend,
                &prep.lines,
            ),
            DiagramKind::Journey => journey::render(
                chart_ref,
                &effective_theme,
                prep.title.as_deref(),
                &prep.lines,
            ),
            DiagramKind::Requirement => requirement::render(
                chart_ref,
                &effective_theme,
                prep.title.as_deref(),
                &prep.lines,
            ),
            #[cfg(feature = "c4")]
            DiagramKind::C4 => {
                let parsed =
                    super::c4::parse_mermaid_c4(&self.source).map_err(retag_c4_err_as_mermaid)?;
                let (resolved_theme, palette) =
                    chart_ref.resolve_theme_and_palette(&effective_theme);
                let font_family = chart_ref.resolved_font_family(&resolved_theme);
                let mut base_owned;
                let base_ref = if chart_ref.base.sub_title.text.is_empty()
                    && let Some(ref sub) = parsed.subtitle
                    && !sub.is_empty()
                {
                    base_owned = chart_ref.base.clone();
                    base_owned.sub_title.text = sub.clone();
                    &base_owned
                } else {
                    &chart_ref.base
                };
                let ctx = DiagramRenderContext {
                    base: base_ref,
                    theme: &resolved_theme,
                    palette: &palette,
                    font_family: &font_family,
                    allow_links: chart_ref.allow_links,
                };
                super::diagram::c4::render(&ctx, &parsed).map_err(retag_c4_err_as_mermaid)
            }
        }?;
        let svg =
            inject_svg_accessibility(svg, prep.acc_title.as_deref(), prep.acc_descr.as_deref());
        Ok((svg, w, h))
    }

    pub(crate) fn base_theme(&self, theme_name: &str) -> Arc<Theme> {
        self.custom_theme
            .as_ref()
            .map(Arc::clone)
            .unwrap_or_else(|| get_theme(theme_name))
    }

    fn initial_theme(&self) -> Arc<Theme> {
        self.custom_theme
            .as_ref()
            .map(Arc::clone)
            .unwrap_or_else(|| {
                self.theme_name
                    .as_deref()
                    .map(get_theme)
                    .unwrap_or_else(|| get_theme(&get_default_theme_name()))
            })
    }

    pub(crate) fn has_custom_background(&self) -> bool {
        if self.explicit_background {
            return true;
        }
        // Detect builder overrides (`chart.background_color = ...`) against the
        // theme filled at construction time.
        let orig_theme = self.initial_theme();
        self.base.background_color != orig_theme.background_color
    }

    pub(crate) fn has_custom_font_family(&self) -> bool {
        if self.explicit_font_family {
            return true;
        }
        let orig_theme = self.initial_theme();
        !self.base.font_family.is_empty() && self.base.font_family != orig_theme.font_family
    }

    pub(crate) fn set_explicit_background_color(&mut self, color: super::color::Color) {
        self.base.background_color = color;
        self.explicit_background = true;
    }

    pub(crate) fn set_explicit_font_family(&mut self, font_family: String) {
        self.base.font_family = font_family;
        self.explicit_font_family = true;
    }

    pub(crate) fn set_explicit_sketch(&mut self, sketch: Option<super::common::SketchConfig>) {
        self.base.sketch = sketch;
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

    pub(crate) fn theme_var(&self, key: &str) -> Option<&str> {
        style::lookup_theme_var(&self.effective_theme_variables, key)
    }

    pub(crate) fn theme_var_color(&self, key: &str) -> Option<super::color::Color> {
        style::lookup_theme_color(&self.effective_theme_variables, key)
    }

    pub(crate) fn diagram_context<'a>(
        &'a self,
        theme: &'a Theme,
        palette: &'a style::DiagramPalette,
        font_family: &'a str,
    ) -> DiagramRenderContext<'a> {
        DiagramRenderContext {
            base: &self.base,
            theme,
            palette,
            font_family,
            allow_links: self.allow_links,
        }
    }

    pub(crate) fn resolve_theme_and_palette(
        &self,
        theme_name: &str,
    ) -> (Arc<Theme>, style::DiagramPalette) {
        let base_theme = self.base_theme(theme_name);
        let bg_override = self
            .has_custom_background()
            .then_some(self.base.background_color);
        if self.effective_theme_variables.is_empty() {
            return (
                base_theme.clone(),
                style::DiagramPalette::from_theme(&base_theme, bg_override),
            );
        }

        let mut resolved = (*base_theme).clone();
        let mut explicit_dark_mode: Option<bool> = None;
        if let Some(dm) = self.theme_var("darkMode") {
            let trimmed = dm.trim();
            if trimmed.eq_ignore_ascii_case("true") {
                resolved.is_light = false;
                explicit_dark_mode = Some(true);
            } else if trimmed.eq_ignore_ascii_case("false") {
                resolved.is_light = true;
                explicit_dark_mode = Some(false);
            }
        }
        if !self.has_custom_background()
            && let Some(bg) = self.theme_var_color("background")
        {
            resolved.background_color = bg;
            if explicit_dark_mode.is_none() && !bg.is_transparent() {
                resolved.is_light = bg.is_light();
            }
        } else if let Some(bg) = bg_override
            && explicit_dark_mode.is_none()
            && !bg.is_transparent()
        {
            resolved.is_light = bg.is_light();
        }
        if resolved.is_light != base_theme.is_light {
            let polar_theme = get_theme(if resolved.is_light {
                THEME_LIGHT
            } else {
                THEME_DARK
            });
            resolved.title.font.color = polar_theme.title.font.color;
            resolved.sub_title.font.color = polar_theme.sub_title.font.color;
            resolved.legend.font.color = polar_theme.legend.font.color;
            resolved.x_axis.font.color = polar_theme.x_axis.font.color;
            resolved.y_axis.font.color = polar_theme.y_axis.font.color;
            resolved.series.label.font.color = polar_theme.series.label.font.color;
            resolved.x_axis.stroke_color = polar_theme.x_axis.stroke_color;
            resolved.grid.stroke_color = polar_theme.grid.stroke_color;
        }
        if let Some(tc) = self
            .theme_var_color("textColor")
            .or_else(|| self.theme_var_color("signalTextColor"))
        {
            resolved.title.font.color = tc;
            resolved.sub_title.font.color = tc;
            resolved.legend.font.color = tc;
            resolved.x_axis.font.color = tc;
            resolved.y_axis.font.color = tc;
            resolved.series.label.font.color = tc;
        }
        if let Some(title_c) = self.theme_var_color("titleColor") {
            resolved.title.font.color = title_c;
        }
        if let Some(lc) = self
            .theme_var_color("lineColor")
            .or_else(|| self.theme_var_color("signalColor"))
        {
            resolved.x_axis.stroke_color = lc;
            resolved.grid.stroke_color = lc.with_alpha(96);
        }

        let mut custom_colors: Vec<_> = (0..12)
            .filter_map(|i| self.theme_var_color(&format!("cScale{i}")))
            .collect();
        if custom_colors.is_empty() {
            custom_colors = ["primaryColor", "secondaryColor", "tertiaryColor"]
                .into_iter()
                .filter_map(|k| self.theme_var_color(k))
                .collect();
        }
        if !custom_colors.is_empty() {
            for c in &base_theme.series.colors {
                if !custom_colors.contains(c) {
                    custom_colors.push(*c);
                }
            }
            resolved.series.colors = custom_colors;
        }

        let mut palette = style::DiagramPalette::from_theme(&resolved, bg_override);
        palette.apply_theme_variables(
            &self.effective_theme_variables,
            self.effective_theme_is_base,
            self.has_custom_background(),
        );
        (Arc::new(resolved), palette)
    }
}

#[cfg(feature = "c4")]
fn retag_c4_err_as_mermaid(err: Error) -> Error {
    match err {
        Error::Diagram {
            language: "c4",
            line,
            code,
            message,
            suggestion,
        } => Error::Diagram {
            language: "mermaid",
            line,
            code,
            message,
            suggestion,
        },
        other => other,
    }
}

/// Tokenizes a `click` directive argument list into `(is_quoted, value)` tokens.
fn tokenize_click_args(mut s: &str) -> Vec<(bool, String)> {
    let mut out = Vec::new();
    while !s.is_empty() {
        s = s.trim_start();
        if s.is_empty() {
            break;
        }
        let bytes = s.as_bytes();
        if bytes[0] == b'"' || bytes[0] == b'\'' {
            let quote = bytes[0];
            let mut val = String::new();
            let mut i = 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    let ch = s[i + 1..].chars().next().unwrap();
                    val.push(ch);
                    i += 1 + ch.len_utf8();
                    continue;
                }
                if bytes[i] == quote {
                    i += 1;
                    break;
                }
                let ch = s[i..].chars().next().unwrap();
                val.push(ch);
                i += ch.len_utf8();
            }
            out.push((true, val));
            s = &s[i..];
        } else {
            let end = s.find(char::is_whitespace).unwrap_or(s.len());
            out.push((false, s[..end].to_string()));
            s = &s[end..];
        }
    }
    out
}

/// Parses a `click <id> [href] "<url>" ["<tooltip>"] [_blank|_self|_parent|_top]`
/// directive (pass the substring after `click ` or `link `).
/// Returns `None` for JS callback syntax (e.g. `click A callback`).
pub(crate) fn parse_click_link(rest: &str) -> Option<(String, ClickLink)> {
    let tokens = tokenize_click_args(rest);
    if tokens.len() < 2 {
        return None;
    }
    let id = tokens[0].1.clone();
    let mut idx = 1usize;
    let url = if !tokens[idx].0 && tokens[idx].1.eq_ignore_ascii_case("href") {
        idx += 1;
        let tok = tokens.get(idx)?;
        idx += 1;
        tok.1.clone()
    } else if tokens[idx].0 {
        let u = tokens[idx].1.clone();
        idx += 1;
        u
    } else {
        // JS callback form (`click A callback` / `click A call fn()`) — safely ignored.
        return None;
    };

    let mut tooltip = None;
    let mut target = None;
    for (quoted, val) in &tokens[idx..] {
        if *quoted {
            if tooltip.is_none() && !val.is_empty() {
                tooltip = Some(val.clone());
            }
        } else if matches!(val.as_str(), "_blank" | "_self" | "_parent" | "_top") {
            target = Some(val.clone());
        }
    }

    Some((
        id,
        ClickLink {
            href: url,
            tooltip,
            target,
        },
    ))
}

/// Opens an SVG `<a>` link on `canvas` if `chart.allow_links` is true and
/// `link` has an allowlisted URL. Returns `true` when `push_link_close` must
/// be called after drawing the node.
#[allow(dead_code)]
pub(crate) fn maybe_open_link(
    canvas: &mut Canvas,
    chart: &MermaidChart,
    link: Option<&ClickLink>,
) -> bool {
    super::diagram::maybe_open_link(canvas, chart.allow_links, link)
}

fn escape_xml_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn inject_svg_accessibility(
    svg: String,
    acc_title: Option<&str>,
    acc_descr: Option<&str>,
) -> String {
    let title = acc_title.filter(|s| !s.is_empty());
    let descr = acc_descr.filter(|s| !s.is_empty());
    if title.is_none() && descr.is_none() {
        return svg;
    }
    let Some(svg_start) = svg.find("<svg") else {
        return svg;
    };
    let Some(rel_end) = svg[svg_start..].find('>') else {
        return svg;
    };
    let tag_end = svg_start + rel_end;

    let mut attrs = String::from(" role=\"img\"");
    if title.is_some() {
        attrs.push_str(" aria-labelledby=\"mermaid-title\"");
    }
    if descr.is_some() {
        attrs.push_str(" aria-describedby=\"mermaid-desc\"");
    }

    let mut children = String::new();
    if let Some(t) = title {
        children.push_str("<title id=\"mermaid-title\">");
        children.push_str(&escape_xml_text(t));
        children.push_str("</title>");
    }
    if let Some(d) = descr {
        children.push_str("<desc id=\"mermaid-desc\">");
        children.push_str(&escape_xml_text(d));
        children.push_str("</desc>");
    }

    let mut out = String::with_capacity(svg.len() + attrs.len() + children.len());
    out.push_str(&svg[..tag_end]);
    out.push_str(&attrs);
    out.push('>');
    out.push_str(&children);
    out.push_str(&svg[tag_end + 1..]);
    out
}

/// Validates a Mermaid diagram source string without returning the SVG output.
///
/// Runs preprocessing, syntax parsing, and semantic checks (such as cycle
/// detection in Sankey diagrams or all-zero Pie charts) for all 21 supported
/// diagram types, returning a line-numbered [`Error::Mermaid`] on failure.
#[cfg_attr(docsrs, doc(cfg(feature = "mermaid")))]
pub fn mermaid_validate(source: &str) -> Result<()> {
    MermaidChart::new(source).render().map(|_| ())
}

/// Renders a Mermaid diagram source string directly to SVG using the default theme.
#[cfg_attr(docsrs, doc(cfg(feature = "mermaid")))]
pub fn mermaid_to_svg(source: &str) -> Result<String> {
    MermaidChart::new(source).svg()
}

/// Renders a Mermaid diagram source string directly to SVG using the specified theme.
#[cfg_attr(docsrs, doc(cfg(feature = "mermaid")))]
pub fn mermaid_to_svg_with_theme(source: &str, theme: &str) -> Result<String> {
    check_theme_name(theme)?;
    MermaidChart::new_with_theme(source, theme).svg()
}

/// Machine-readable summary of `charts-rs`'s built-in Mermaid renderer
/// capabilities, supported syntax, and known limitations.
///
/// Returned by [`mermaid_capabilities`] and serializable to JSON for MCP
/// servers, editors, and LLM prompts.
#[cfg_attr(docsrs, doc(cfg(feature = "mermaid")))]
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[non_exhaustive]
pub struct MermaidCapabilities {
    /// Canonical diagram header keywords for the 21 implemented Mermaid
    /// diagram types (plus 5 Mermaid C4 diagram types when the `c4` feature is
    /// enabled).
    pub supported_diagrams: &'static [&'static str],
    /// Supported alias -> canonical diagram header keyword pairs.
    pub diagram_aliases: &'static [(&'static str, &'static str)],
    /// Common Mermaid diagram types that are not implemented, listed explicitly
    /// so callers and LLMs do not attempt to generate them.
    pub unsupported_diagrams: &'static [&'static str],
    /// All supported Mermaid v11 `@{ shape: ... }` node shape names and aliases
    /// for flowcharts.
    pub v11_shapes: &'static [&'static str],
    /// Configuration keys honored in YAML frontmatter (`config:`) and
    /// `%%{init: {...}}%%` directives.
    pub init_config_keys: &'static [&'static str],
    /// High-level features supported by the pure-Rust Mermaid renderer.
    pub features: &'static [&'static str],
    /// Known limitations and unsupported Mermaid behaviors.
    pub limitations: &'static [&'static str],
}

/// Returns the static capability metadata for the built-in Mermaid renderer.
#[cfg_attr(docsrs, doc(cfg(feature = "mermaid")))]
pub fn mermaid_capabilities() -> MermaidCapabilities {
    MermaidCapabilities {
        supported_diagrams: if cfg!(feature = "c4") {
            &[
                "flowchart",
                "sequenceDiagram",
                "stateDiagram-v2",
                "classDiagram",
                "erDiagram",
                "mindmap",
                "quadrantChart",
                "pie",
                "gantt",
                "sankey-beta",
                "xychart-beta",
                "radar-beta",
                "treemap-beta",
                "timeline",
                "packet-beta",
                "kanban",
                "gitGraph",
                "block-beta",
                "architecture-beta",
                "journey",
                "requirementDiagram",
                "C4Context",
                "C4Container",
                "C4Component",
                "C4Dynamic",
                "C4Deployment",
            ]
        } else {
            &[
                "flowchart",
                "sequenceDiagram",
                "stateDiagram-v2",
                "classDiagram",
                "erDiagram",
                "mindmap",
                "quadrantChart",
                "pie",
                "gantt",
                "sankey-beta",
                "xychart-beta",
                "radar-beta",
                "treemap-beta",
                "timeline",
                "packet-beta",
                "kanban",
                "gitGraph",
                "block-beta",
                "architecture-beta",
                "journey",
                "requirementDiagram",
            ]
        },
        diagram_aliases: &[
            ("graph", "flowchart"),
            ("stateDiagram", "stateDiagram-v2"),
            ("classDiagram-v2", "classDiagram"),
            ("sankey", "sankey-beta"),
            ("xychart", "xychart-beta"),
            ("radar", "radar-beta"),
            ("treemap", "treemap-beta"),
            ("packet", "packet-beta"),
            ("block", "block-beta"),
            ("architecture", "architecture-beta"),
        ],
        unsupported_diagrams: if cfg!(feature = "c4") {
            &["zenuml"]
        } else {
            &[
                "C4Context",
                "C4Container",
                "C4Component",
                "C4Dynamic",
                "C4Deployment",
                "zenuml",
            ]
        },
        v11_shapes: &[
            "rect",
            "process",
            "rectangle",
            "rounded",
            "event",
            "stadium",
            "terminal",
            "pill",
            "subproc",
            "fr-rect",
            "subprocess",
            "cyl",
            "cylinder",
            "database",
            "db",
            "circle",
            "circ",
            "dbl-circ",
            "double-circle",
            "doublecircle",
            "diam",
            "diamond",
            "decision",
            "hex",
            "hexagon",
            "prepare",
            "lean-r",
            "in-out",
            "lean-l",
            "out-in",
            "trap-b",
            "priority",
            "trap-t",
            "manual",
            "odd",
            "asym",
            "asymmetric",
            "doc",
            "document",
            "docs",
            "documents",
            "delay",
            "half-rounded-rectangle",
            "tri",
            "triangle",
            "extract",
            "flag",
            "notch-pent",
            "sm-circ",
            "start",
            "f-circ",
            "junction",
            "text",
        ],
        init_config_keys: &[
            "theme",
            "themeVariables",
            "fontFamily",
            "fontSize",
            "flowchart.curve",
            "flowchart.nodeSpacing",
            "flowchart.rankSpacing",
            "sequence.mirrorActors",
            "sequence.showSequenceNumbers",
            "xyChart.showLegend",
            "look",
            "handDrawnSeed",
        ],
        features: &[
            "YAML frontmatter and %%{init}%% configuration passthrough",
            "themeVariables color & palette customization (with base theme auto-derivation)",
            "accTitle and accDescr SVG accessibility metadata (<title>/<desc> + ARIA)",
            "click hyperlinks with protocol allowlist (http, https, mailto, relative; toggleable via allow_links)",
            "v11 @{ shape, label } node syntax in flowcharts",
            "multiline Markdown strings (`\"...\"`)",
            "flowchart nested subgraphs with per-subgraph direction, classDef/class/style, and orthogonal (default)/basis/linear/step edge routing",
            "sequence participant lifecycle (create/destroy), boxes, autonumber, and mirrorActors",
            "gantt excludes/includes workdays and vert milestone markers",
            "hand-drawn sketch look mode (look: handDrawn / handDrawnSeed)",
            "pure-Rust zero-dependency SVG rendering inheriting charts-rs themes",
        ],
        limitations: &[
            "subgraph-level direction inside flowcharts is ignored when an edge directly connects an inner node to the outside (matching Mermaid)",
            "no HTML <foreignObject> rendering; HTML tags are converted/stripped to pure SVG text",
            "Font Awesome icons (fa:fa-*) are stripped",
            "JavaScript click callbacks are ignored; only allowlisted URL links are emitted",
            "per-shape sketch fill patterns (hachure/cross-hatch) are not yet supported",
            "timeline: the TD direction is accepted but rendered horizontally",
            "packet: bitsPerRow / bitWidth / rowHeight config is not supported (fixed 32 bits per row)",
            "kanban: ticketBaseUrl config and card links are not supported",
            "gitGraph: only left-to-right layout (TB/BT are accepted but rendered left-to-right); mainBranchName, showBranches, showCommitLabel, rotateCommitLabel and parallelCommits config are not supported; auto-generated commit ids are not labeled",
        ],
    }
}

pub(crate) fn compute_header_min_width(
    font_family: &str,
    title: &super::common::TitleConfig,
    title_text: Option<&str>,
    sub_title: &super::common::TitleConfig,
    default_title_size: f32,
    default_sub_title_size: f32,
) -> f32 {
    super::diagram::compute_header_min_width(
        font_family,
        title,
        title_text,
        sub_title,
        default_title_size,
        default_sub_title_size,
    )
}

pub(crate) fn compute_canvas_width(
    chart: &MermaidChart,
    title_text: Option<&str>,
    theme: &Arc<Theme>,
    diagram_w: f32,
) -> (f32, f32) {
    let font_family = chart.resolved_font_family(theme);
    super::diagram::compute_diagram_canvas_width(
        &chart.base,
        &font_family,
        title_text,
        theme,
        diagram_w,
    )
}

pub(crate) fn compute_header_height(
    chart: &MermaidChart,
    title_text: Option<&str>,
    theme: &Arc<Theme>,
) -> f32 {
    compute_diagram_header_height(&chart.base, title_text, theme)
}

pub(crate) fn draw_header(
    canvas: &mut Canvas,
    chart: &MermaidChart,
    title_text: Option<&str>,
    theme: &Arc<Theme>,
    content_w: f32,
) {
    let font_family = chart.resolved_font_family(theme);
    draw_diagram_header(
        canvas,
        &chart.base,
        &font_family,
        title_text,
        theme,
        content_w,
    );
}

pub(crate) fn create_scaled_canvas(
    chart: &MermaidChart,
    content_w: f32,
    content_h: f32,
) -> (Canvas, f32, f32) {
    create_scaled_diagram_canvas(&chart.base, content_w, content_h)
}
