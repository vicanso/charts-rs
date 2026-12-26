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

//! Pure-Rust PlantUML subset parser and SVG renderer lowering into the shared
//! diagram engines in `charts::diagram` and [`GanttChart`](crate::GanttChart).

mod activity;
mod class;
mod component;
mod gantt;
mod mindmap;
mod preprocess;
mod sequence;
mod state;

use std::sync::Arc;

use super::base::{ChartBase, DiagramState, check_theme_name};
use super::canvas::Canvas;
use super::color::{Color, ensure_readable_text};
use super::common::SketchConfig;
use super::diagram::{DiagramRenderContext, style};
use super::diagram_frontend::impl_diagram_chart;
use super::diagram_lang::{DiagramIssue, DiagramLanguage, DiagramSeverity, DiagramValidation};
use super::error::{Error, Result};
use super::theme::{THEME_DARK, THEME_LIGHT, Theme, get_default_theme_name, get_theme};
use preprocess::{PlantUmlKind, Preprocessed, SkinParamConfig, diagram_err, preprocess};

/// A PlantUML subset diagram rendered into pure SVG (and optionally raster
/// images).
///
/// Supports sequence diagrams, class and object diagrams, modern activity
/// diagrams (`start`, `:action;`, `if/elseif/else/endif`, `while`, `repeat`,
/// `fork`, `|swimlane|`, `partition`), state diagrams, component / deployment /
/// use-case diagrams, `@startmindmap` / `@startwbs`, and `@startgantt`,
/// inheriting styling from the active `charts-rs` [`Theme`](crate::Theme).
///
/// By default (`width == 0.0` and `height == 0.0`), diagram engines auto-size
/// cleanly to fit the laid-out diagram; setting `width` and/or `height` scales
/// the diagram proportionally via `viewBox`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlantUmlChart {
    /// Shared chart options (`margin`, `font_family`, `title`, `sub_title`,
    /// `background_color`, `compact`, `texts`); exposed directly via `Deref`.
    pub base: ChartBase,
    /// PlantUML diagram source text.
    pub source: String,
    /// When `true`, safe URL links may wrap diagram elements in SVG `<a href>`
    /// tags. Defaults to `false`.
    pub allow_links: bool,
    state: DiagramState,
}

impl_diagram_chart!(
    PlantUmlChart,
    DiagramLanguage::PlantUml,
    "plantuml",
    plantuml_to_svg,
    plantuml_to_svg_with_theme
);

impl PlantUmlChart {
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
        skin: &SkinParamConfig,
    ) -> (Arc<Theme>, style::DiagramPalette) {
        let base_theme = self.base_theme(theme_name);
        let bg_override = if self.has_custom_background() {
            Some(self.base.background_color)
        } else {
            skin.background_color
        };

        let mut resolved = (*base_theme).clone();
        if let Some(bg) = bg_override {
            resolved.background_color = bg;
            if !bg.is_transparent() {
                resolved.is_light = bg.is_light();
            }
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
        if let Some(tfs) = skin.title_font_size {
            resolved.title.font.size = tfs;
        }

        let mut palette = style::DiagramPalette::from_theme(&resolved, bg_override);
        if skin.monochrome == Some(true) {
            apply_monochrome_palette(&mut palette);
            apply_monochrome_theme(&mut resolved);
        }
        (Arc::new(resolved), palette)
    }

    fn render_single(&self) -> Result<(Canvas, f32, f32)> {
        if self.source.trim().is_empty() {
            return Err(diagram_err(
                None,
                "syntax_error",
                "PlantUML source is empty",
                Some("wrap diagram statements in `@startuml` ... `@enduml`"),
            ));
        }

        let prep = preprocess(&self.source)?;
        let theme_name = self
            .state
            .theme_name
            .clone()
            .unwrap_or_else(get_default_theme_name);
        if self.state.custom_theme.is_none() {
            check_theme_name(&theme_name)?;
        }

        let orig_theme = self.initial_theme();

        let mut effective_chart = self.clone();
        if !self.has_custom_font_family()
            && let Some(ref font_name) = prep.skinparam.default_font_name
        {
            effective_chart.set_explicit_font_family(font_name.clone());
        }
        if !self.has_custom_sketch() && prep.skinparam.handwritten == Some(true) {
            effective_chart.set_explicit_sketch(Some(SketchConfig {
                seed: 42,
                ..Default::default()
            }));
        }
        if let Some(tfs) = prep.skinparam.title_font_size
            && (effective_chart.base.title.font.size <= 0.0
                || (effective_chart.base.title.font.size - orig_theme.title.font.size).abs() < 1e-3)
        {
            effective_chart.base.title.font.size = tfs;
        }
        if !self.has_custom_background()
            && let Some(bg) = prep.skinparam.background_color
        {
            effective_chart.set_explicit_background_color(bg);
        }
        // Reset theme-filled default title color if background polarity flipped so
        // `draw_diagram_header` chooses readable contrast automatically.
        if let Some(bg) = prep.skinparam.background_color
            && !bg.is_transparent()
            && bg.is_light() != orig_theme.is_light
        {
            if effective_chart.base.title.font.color == orig_theme.title.font.color {
                effective_chart.base.title.font.color = Color::default();
            }
            if effective_chart.base.sub_title.font.color == orig_theme.sub_title.font.color {
                effective_chart.base.sub_title.font.color = Color::default();
            }
        }

        render_preprocessed(&effective_chart, &theme_name, &prep)
    }
}

#[cfg(feature = "c4")]
fn retag_c4_err_as_plantuml(err: Error) -> Error {
    match err {
        Error::Diagram {
            line,
            code,
            message,
            suggestion,
            ..
        } => Error::Diagram {
            language: "plantuml",
            line,
            code,
            message,
            suggestion,
        },
        other => other,
    }
}

fn to_grayscale(c: Color) -> Color {
    if c.is_transparent() || c.is_zero() {
        return c;
    }
    let y = (0.299 * c.r as f32 + 0.587 * c.g as f32 + 0.114 * c.b as f32)
        .round()
        .clamp(0.0, 255.0) as u8;
    Color::from((y, y, y, c.a))
}

fn apply_monochrome_palette(p: &mut style::DiagramPalette) {
    p.bg = to_grayscale(p.bg);
    p.opaque_bg = to_grayscale(p.opaque_bg);
    p.fg = to_grayscale(p.fg);
    p.node_fill = to_grayscale(p.node_fill);
    p.node_stroke = to_grayscale(p.node_stroke);
    p.edge_stroke = to_grayscale(p.edge_stroke);
    p.text_color = ensure_readable_text(p.opaque_bg, to_grayscale(p.text_color));
    p.node_text_color = ensure_readable_text(p.node_fill, to_grayscale(p.node_text_color));
    p.muted_text = to_grayscale(p.muted_text);
    p.edge_label_bg = to_grayscale(p.edge_label_bg);
    p.edge_label_stroke = to_grayscale(p.edge_label_stroke);
    p.header_fill = to_grayscale(p.header_fill);
    p.subgraph_stroke = to_grayscale(p.subgraph_stroke);
    p.note_fill = to_grayscale(p.note_fill);
    p.note_stroke = to_grayscale(p.note_stroke);
    p.note_text_color = ensure_readable_text(p.note_fill, to_grayscale(p.note_text_color));
    p.activation_fill = to_grayscale(p.activation_fill);
    p.secondary_fill = to_grayscale(p.secondary_fill);
    p.tertiary_fill = to_grayscale(p.tertiary_fill);
    p.subgraph_fill_override = p.subgraph_fill_override.map(to_grayscale);
    p.accent = to_grayscale(p.accent);
}

fn apply_monochrome_theme(t: &mut Theme) {
    t.background_color = to_grayscale(t.background_color);
    t.title.font.color = to_grayscale(t.title.font.color);
    t.sub_title.font.color = to_grayscale(t.sub_title.font.color);
    t.legend.font.color = to_grayscale(t.legend.font.color);
    t.x_axis.font.color = to_grayscale(t.x_axis.font.color);
    t.y_axis.font.color = to_grayscale(t.y_axis.font.color);
    t.x_axis.stroke_color = to_grayscale(t.x_axis.stroke_color);
    t.grid.stroke_color = to_grayscale(t.grid.stroke_color);
    for c in &mut t.series.colors {
        *c = to_grayscale(*c);
    }
}

fn validate_preprocessed(
    #[cfg_attr(not(feature = "c4"), allow(unused_variables))] source: &str,
    prep: &Preprocessed,
) -> Result<()> {
    match prep.kind {
        PlantUmlKind::Sequence => sequence::parse(&prep.lines).map(|_| ()),
        PlantUmlKind::Class => class::parse(&prep.lines, prep.skinparam.direction).map(|_| ()),
        PlantUmlKind::Activity => {
            activity::parse(&prep.lines, prep.skinparam.direction).map(|_| ())
        }
        PlantUmlKind::State => state::parse(&prep.lines, prep.skinparam.direction).map(|_| ()),
        PlantUmlKind::Component => {
            component::parse(&prep.lines, prep.skinparam.direction).map(|_| ())
        }
        PlantUmlKind::Mindmap | PlantUmlKind::Wbs => mindmap::parse(&prep.lines).map(|_| ()),
        PlantUmlKind::Gantt => gantt::parse(&prep.lines).map(|_| ()),
        #[cfg(feature = "c4")]
        PlantUmlKind::C4 => super::c4::parse_plantuml_c4(source)
            .map(|_| ())
            .map_err(retag_c4_err_as_plantuml),
    }
}

fn render_preprocessed(
    chart: &PlantUmlChart,
    theme_name: &str,
    prep: &Preprocessed,
) -> Result<(Canvas, f32, f32)> {
    match prep.kind {
        PlantUmlKind::Sequence => sequence::render(chart, theme_name, prep),
        PlantUmlKind::Class => class::render(chart, theme_name, prep),
        PlantUmlKind::Activity => activity::render(chart, theme_name, prep),
        PlantUmlKind::State => state::render(chart, theme_name, prep),
        PlantUmlKind::Component => component::render(chart, theme_name, prep),
        PlantUmlKind::Mindmap | PlantUmlKind::Wbs => mindmap::render(chart, theme_name, prep),
        PlantUmlKind::Gantt => gantt::render(chart, theme_name, prep),
        #[cfg(feature = "c4")]
        PlantUmlKind::C4 => {
            let parsed =
                super::c4::parse_plantuml_c4(&chart.source).map_err(retag_c4_err_as_plantuml)?;
            let (resolved_theme, palette) =
                chart.resolve_theme_and_palette(theme_name, &prep.skinparam);
            let font_family = chart.resolved_font_family(&resolved_theme);
            let mut base_owned;
            let base_ref = if chart.base.sub_title.text.is_empty()
                && let Some(ref sub) = parsed.subtitle
                && !sub.is_empty()
            {
                base_owned = chart.base.clone();
                base_owned.sub_title.text = sub.clone();
                &base_owned
            } else {
                &chart.base
            };
            let ctx = DiagramRenderContext {
                base: base_ref,
                theme: &resolved_theme,
                palette: &palette,
                font_family: &font_family,
                allow_links: chart.allow_links,
            };
            super::diagram::c4::render(&ctx, &parsed).map_err(retag_c4_err_as_plantuml)
        }
    }
}

/// Validates a PlantUML diagram source string without returning the SVG output.
///
/// Rejects empty inputs, unsafe `!include` paths/URLs, unsupported preprocessor
/// directives, and out-of-subset diagram types (legacy activity, timing, `salt`,
/// `ditaa`, `archimate`, `nwdiag`, `@startjson`/`@startyaml`) with structured
/// line-numbered [`Error::Diagram`] errors.
#[cfg_attr(docsrs, doc(cfg(feature = "plantuml")))]
pub fn plantuml_validate(source: &str) -> Result<()> {
    if source.trim().is_empty() {
        return Err(diagram_err(
            None,
            "syntax_error",
            "PlantUML source is empty",
            Some("wrap diagram statements in `@startuml` ... `@enduml`"),
        ));
    }
    let prep = preprocess(source)?;
    validate_preprocessed(source, &prep)
}

/// Validates a PlantUML diagram and returns structured [`DiagramValidation`]
/// diagnostics including non-fatal [`DiagramSeverity::Warning`] issues for
/// ignored non-allowlisted `skinparam` directives.
#[cfg_attr(docsrs, doc(cfg(feature = "plantuml")))]
pub fn plantuml_validate_with_warnings(source: &str) -> DiagramValidation {
    if source.trim().is_empty() {
        return DiagramValidation {
            valid: false,
            issues: vec![DiagramIssue {
                severity: DiagramSeverity::Error,
                code: "syntax_error",
                line: None,
                message: "PlantUML source is empty".to_string(),
                suggestion: Some(
                    "wrap diagram statements in `@startuml` ... `@enduml`".to_string(),
                ),
                feature: None,
            }],
        };
    }
    match preprocess(source) {
        Err(err) => DiagramValidation {
            valid: false,
            issues: vec![issue_from_err(err)],
        },
        Ok(prep) => {
            let mut issues = prep.warnings.clone();
            if let Err(err) = validate_preprocessed(source, &prep) {
                issues.push(issue_from_err(err));
            }
            let valid = !issues.iter().any(|i| i.severity == DiagramSeverity::Error);
            DiagramValidation { valid, issues }
        }
    }
}

fn issue_from_err(err: Error) -> DiagramIssue {
    match err {
        Error::Diagram {
            language,
            line,
            code,
            message,
            suggestion,
        } => {
            let feature = super::error_codes::classify_diagram_feature(language, code, &message);
            DiagramIssue {
                severity: DiagramSeverity::Error,
                code,
                line,
                message,
                suggestion,
                feature,
            }
        }
        other => DiagramIssue {
            severity: DiagramSeverity::Error,
            code: other.code(),
            line: None,
            message: other.to_string(),
            suggestion: None,
            feature: None,
        },
    }
}
