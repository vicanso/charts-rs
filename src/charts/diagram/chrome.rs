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

//! Shared outer chrome (`ThemePolarity`, header polarity contrast, canvas
//! framing/scaling, animation CSS, safe link wrapping, and `<title>` tooltips)
//! across all 8 optional diagram languages.

use std::borrow::Cow;
use std::sync::Arc;

use super::super::base::{ChartBase, overlay_texts};
use super::super::canvas::Canvas;
use super::super::color::{Color, composite_over, ensure_readable_text};
use super::super::common::{Align, TextConfig, TitleConfig};
use super::super::component::Text;
use super::super::font::{measure_text_width_family, text_ellipsis};
use super::super::theme::Theme;
#[cfg(any(feature = "mermaid", feature = "plantuml"))]
use super::super::theme::{THEME_DARK, THEME_LIGHT, get_theme};
#[cfg(any(
    feature = "mermaid",
    feature = "dbml",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
use super::super::util::Box as MarginBox;

/// Hyperlink attached to a diagram element.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ClickLink {
    pub(crate) href: String,
    pub(crate) tooltip: Option<String>,
    pub(crate) target: Option<String>,
}

/// Palette-specific polarity fallback constants preserving exact visual
/// contrast across engine-backed diagrams, DOT/svgbob slate diagrams, and
/// WaveDrom hardware diagrams.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PolarityDefaults {
    pub(crate) dark_fallback_bg: Color,
    pub(crate) light_fg: Color,
    pub(crate) dark_fg: Color,
    pub(crate) default_accent: Color,
    pub(crate) ensure_contrast_fg: bool,
}

impl PolarityDefaults {
    #[cfg(any(
        feature = "mermaid",
        feature = "dbml",
        feature = "plantuml",
        feature = "c4",
        feature = "d2"
    ))]
    pub(crate) const ENGINE: Self = Self {
        dark_fallback_bg: Color {
            r: 24,
            g: 24,
            b: 27,
            a: 255,
        },
        light_fg: Color {
            r: 32,
            g: 37,
            b: 46,
            a: 255,
        },
        dark_fg: Color {
            r: 235,
            g: 240,
            b: 248,
            a: 255,
        },
        default_accent: Color {
            r: 84,
            g: 112,
            b: 198,
            a: 255,
        },
        ensure_contrast_fg: true,
    };

    #[cfg(any(feature = "dot", feature = "svgbob"))]
    pub(crate) const SLATE: Self = Self {
        dark_fallback_bg: Color {
            r: 24,
            g: 24,
            b: 28,
            a: 255,
        },
        light_fg: Color {
            r: 31,
            g: 35,
            b: 40,
            a: 255,
        },
        dark_fg: Color {
            r: 229,
            g: 231,
            b: 235,
            a: 255,
        },
        default_accent: Color {
            r: 84,
            g: 112,
            b: 198,
            a: 255,
        },
        ensure_contrast_fg: true,
    };

    #[cfg(feature = "wavedrom")]
    pub(crate) const WAVEDROM: Self = Self {
        dark_fallback_bg: Color {
            r: 24,
            g: 24,
            b: 28,
            a: 255,
        },
        light_fg: Color {
            r: 31,
            g: 35,
            b: 40,
            a: 255,
        },
        dark_fg: Color {
            r: 232,
            g: 236,
            b: 244,
            a: 255,
        },
        default_accent: Color {
            r: 59,
            g: 130,
            b: 246,
            a: 255,
        },
        ensure_contrast_fg: true,
    };
}

/// Default fallback dark backdrop used when compositing translucent
/// or transparent backgrounds over a dark theme without a solid background.
#[cfg(any(feature = "mermaid", feature = "plantuml"))]
pub(crate) const DEFAULT_DARK_BACKDROP: Color = Color {
    r: 24,
    g: 24,
    b: 27,
    a: 255,
};

fn theme_opaque_backdrop(theme: &Theme, dark_fallback_bg: Color) -> Color {
    let fallback = if theme.is_light {
        Color::white()
    } else {
        dark_fallback_bg
    };
    if theme.background_color.is_transparent() {
        fallback
    } else {
        composite_over(fallback, theme.background_color)
    }
}

/// Resolves `(opaque_bg, is_light)` for `bg` over `theme`, compositing
/// semi-transparent backgrounds (`0 < bg.a < 255`) over `theme`'s backdrop.
pub(crate) fn resolve_bg_polarity(
    theme: &Theme,
    bg: Color,
    is_override: bool,
    dark_fallback_bg: Color,
) -> (Color, bool) {
    if bg.is_transparent() {
        let fallback = if theme.is_light {
            Color::white()
        } else {
            dark_fallback_bg
        };
        (fallback, theme.is_light)
    } else if bg.a < 255 {
        let backdrop = if is_override {
            theme_opaque_backdrop(theme, dark_fallback_bg)
        } else if theme.is_light {
            Color::white()
        } else {
            dark_fallback_bg
        };
        let opaque = composite_over(backdrop, bg);
        (opaque, opaque.is_light())
    } else {
        let opaque = bg.with_alpha(255);
        (opaque, opaque.is_light())
    }
}

/// Returns whether `bg` resolves to light polarity when composited over `theme`.
#[cfg(any(feature = "mermaid", feature = "plantuml"))]
pub(crate) fn bg_is_light_over(theme: &Theme, bg: Color) -> bool {
    resolve_bg_polarity(theme, bg, true, DEFAULT_DARK_BACKDROP).1
}

/// Resolved background/foreground polarity for a diagram render pass.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ThemePolarity {
    pub(crate) bg: Color,
    pub(crate) opaque_bg: Color,
    pub(crate) is_light: bool,
    pub(crate) polarity_flipped: bool,
    pub(crate) fg: Color,
    pub(crate) accent: Color,
}

impl ThemePolarity {
    pub(crate) fn resolve_with(
        theme: &Theme,
        bg_override: Option<Color>,
        force_dark_bg: Option<Color>,
        defaults: PolarityDefaults,
    ) -> Self {
        let has_override = bg_override.is_some();
        let mut bg = bg_override.unwrap_or(theme.background_color);
        let (mut opaque_bg, mut is_light) =
            resolve_bg_polarity(theme, bg, has_override, defaults.dark_fallback_bg);
        if let Some(dark_bg) = force_dark_bg
            && bg_override.is_none()
            && is_light
        {
            bg = dark_bg;
            (opaque_bg, is_light) = resolve_bg_polarity(theme, bg, true, defaults.dark_fallback_bg);
        }

        let polarity_flipped = is_light != theme.is_light;
        let raw_accent = theme
            .series
            .colors
            .iter()
            .copied()
            .find(|c| !c.is_transparent() && !c.is_zero())
            .unwrap_or(defaults.default_accent);
        let accent = if defaults.ensure_contrast_fg {
            raw_accent.with_alpha(255)
        } else {
            raw_accent
        };

        let preferred_fg = if !polarity_flipped
            && !theme.title.font.color.is_zero()
            && !theme.title.font.color.is_transparent()
        {
            theme.title.font.color.with_alpha(255)
        } else if is_light {
            defaults.light_fg
        } else {
            defaults.dark_fg
        };

        let fg = if defaults.ensure_contrast_fg || has_override || force_dark_bg.is_some() {
            ensure_readable_text(opaque_bg, preferred_fg)
        } else {
            preferred_fg
        };

        Self {
            bg,
            opaque_bg,
            is_light,
            polarity_flipped,
            fg,
            accent,
        }
    }
}

/// Copies light/dark text and axis colors from `THEME_LIGHT` or `THEME_DARK`
/// onto `resolved` after its `is_light` polarity changes.
#[cfg(any(feature = "mermaid", feature = "plantuml"))]
pub(crate) fn flip_theme_text_polarity(resolved: &mut Theme) {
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

/// Returns `true` if `url` uses a safe scheme (`http:`, `https:`, `mailto:`) or
/// is a relative URL without an explicit scheme. Rejects `javascript:`, `data:`,
/// `vbscript:`, control characters, etc.
pub(crate) fn is_safe_link_url(url: &str) -> bool {
    let s = url.trim();
    if s.is_empty() || s.chars().any(char::is_control) {
        return false;
    }
    let lower = s.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:")
    {
        return true;
    }
    if s.starts_with('/') || s.starts_with("./") || s.starts_with("../") || s.starts_with('#') {
        return true;
    }
    // Any `:` before the first `/`, `?`, or `#` denotes a URL scheme.
    let prefix = s.split(['/', '?', '#']).next().unwrap_or(s);
    !prefix.contains(':')
}

fn diagram_title_row_height(cfg: &TitleConfig, theme_cfg: &TitleConfig, min_height: f32) -> f32 {
    if cfg.height > 0.0 {
        cfg.height
    } else {
        theme_cfg.height.max(min_height)
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_diagram_title_row(
    canvas: &mut Canvas,
    text: &str,
    cfg: &TitleConfig,
    theme_cfg: &TitleConfig,
    min_height: f32,
    font_family: &str,
    margin_left: f32,
    inner_w: f32,
    cursor_y: f32,
) -> f32 {
    let m = cfg.margin.unwrap_or_default();
    let size = if cfg.font.size > 0.0 {
        cfg.font.size
    } else {
        theme_cfg.font.size
    };
    let color = if !cfg.font.color.is_zero() {
        cfg.font.color
    } else {
        theme_cfg.font.color
    };
    let weight = cfg
        .font
        .weight
        .clone()
        .or_else(|| theme_cfg.font.weight.clone());
    let row_h = diagram_title_row_height(cfg, theme_cfg, min_height);
    let clipped = text_ellipsis(
        font_family,
        size,
        text,
        (inner_w - m.left - m.right).max(20.0),
    );
    let text_w = measure_text_width_family(font_family, size, &clipped)
        .map(|b| b.width())
        .unwrap_or_default();
    let align_x = match cfg.align {
        Align::Center => (inner_w - text_w) * 0.5,
        Align::Right => (inner_w - text_w).max(0.0),
        Align::Left => 0.0,
    };
    canvas.text_unmeasured(Text {
        text: clipped,
        font_family: Some(font_family.to_string()),
        font_size: Some(size),
        font_color: Some(color),
        font_weight: weight,
        x: Some(margin_left + m.left + align_x),
        y: Some(cursor_y + m.top + row_h * 0.5),
        dominant_baseline: Some("central".to_string()),
        ..Default::default()
    });
    cursor_y + m.top + row_h + m.bottom
}

fn compute_diagram_header_height(base: &ChartBase, title_text: Option<&str>, theme: &Theme) -> f32 {
    let mut h = 0.0_f32;
    if let Some(t) = title_text
        && !t.is_empty()
    {
        let m = base.title.margin.unwrap_or_default();
        h += m.top + diagram_title_row_height(&base.title, &theme.title, 30.0) + m.bottom;
    }
    if !base.sub_title.text.is_empty() {
        let m = base.sub_title.margin.unwrap_or_default();
        h += m.top + diagram_title_row_height(&base.sub_title, &theme.sub_title, 20.0) + m.bottom;
    }
    h
}

fn draw_diagram_header(
    canvas: &mut Canvas,
    base: &ChartBase,
    font_family: &str,
    title_text: Option<&str>,
    theme: &Theme,
    content_w: f32,
) {
    let inner_w = (content_w - base.margin.left - base.margin.right).max(40.0);
    let mut cursor_y = base.margin.top;

    if let Some(t) = title_text
        && !t.is_empty()
    {
        cursor_y = draw_diagram_title_row(
            canvas,
            t,
            &base.title,
            &theme.title,
            30.0,
            font_family,
            base.margin.left,
            inner_w,
            cursor_y,
        );
    }

    if !base.sub_title.text.is_empty() {
        draw_diagram_title_row(
            canvas,
            &base.sub_title.text,
            &base.sub_title,
            &theme.sub_title,
            20.0,
            font_family,
            base.margin.left,
            inner_w,
            cursor_y,
        );
    }
}

fn create_scaled_diagram_canvas(
    base: &ChartBase,
    theme: &Theme,
    font_family: &str,
    content_w: f32,
    content_h: f32,
) -> (Canvas, f32, f32) {
    let cw = content_w.max(1.0);
    let ch = content_h.max(1.0);
    let req_w = base.width;
    let req_h = base.height;

    let (out_w, out_h, view_box) = match (req_w > 0.0, req_h > 0.0) {
        (false, false) => (cw, ch, None),
        (true, false) => (req_w, (ch * (req_w / cw)).max(1.0), Some((cw, ch))),
        (false, true) => ((cw * (req_h / ch)).max(1.0), req_h, Some((cw, ch))),
        (true, true) => (req_w, req_h, Some((cw, ch))),
    };

    let mut canvas = Canvas::new_width_xy(out_w, out_h, base.x, base.y);
    canvas.compact = base.compact;
    canvas.text_as_paths = base.text_as_paths;
    canvas.sketch = base.sketch.clone();
    canvas.explicit_chrome = true;
    canvas.retain_transparent = base.frame.retain_transparent;
    canvas.view_box = view_box;
    if !font_family.is_empty() {
        canvas.default_font_family = Some(std::rc::Rc::from(font_family));
    }
    let texts: &[TextConfig] = &base.texts;
    if !texts.is_empty() {
        let color = if !base.sub_title.font.color.is_zero() {
            base.sub_title.font.color
        } else {
            theme.sub_title.font.color
        };
        canvas.set_texts(overlay_texts(texts, font_family, color));
    }
    (canvas, out_w, out_h)
}

pub(crate) fn compute_header_min_width(
    font_family: &str,
    title: &TitleConfig,
    title_text: Option<&str>,
    sub_title: &TitleConfig,
    default_title_size: f32,
    default_sub_title_size: f32,
) -> f32 {
    let mut min_w = 0.0_f32;
    let mut consider = |text: &str, cfg: &TitleConfig, fallback_size: f32| {
        if text.is_empty() {
            return;
        }
        let size = if cfg.font.size > 0.0 {
            cfg.font.size
        } else {
            fallback_size
        };
        let m = cfg.margin.unwrap_or_default();
        let tw = measure_text_width_family(font_family, size, text)
            .map(|b| b.width())
            .unwrap_or_default();
        min_w = min_w.max(tw + m.left + m.right + 16.0);
    };
    if let Some(t) = title_text {
        consider(t, title, default_title_size);
    }
    consider(&sub_title.text, sub_title, default_sub_title_size);
    min_w
}

/// Optional source-derived overrides passed into [`DiagramChrome::resolve`].
#[derive(Clone, Debug, Default)]
pub(crate) struct DiagramOverrides {
    pub(crate) background_color: Option<Color>,
    pub(crate) force_dark_background: Option<Color>,
    pub(crate) font_family: Option<String>,
    pub(crate) sub_title: Option<String>,
}

/// Specification for framing an outer diagram canvas.
pub(crate) struct FrameSpec<'a> {
    pub(crate) diagram_w: f32,
    pub(crate) diagram_h: f32,
    pub(crate) extra_vertical: f32,
    pub(crate) extra_min_header_w: f32,
    pub(crate) min_outer_size: (f32, f32),
    pub(crate) fallback_title: Option<&'a str>,
    pub(crate) cap_header_to_width: bool,
    pub(crate) background: Option<Color>,
}

impl<'a> FrameSpec<'a> {
    #[cfg(any(
        feature = "mermaid",
        feature = "dbml",
        feature = "plantuml",
        feature = "c4",
        feature = "d2"
    ))]
    pub(crate) fn engine(diagram_w: f32, diagram_h: f32, fallback_title: Option<&'a str>) -> Self {
        Self {
            diagram_w,
            diagram_h,
            extra_vertical: 0.0,
            extra_min_header_w: 0.0,
            min_outer_size: (1.0, 1.0),
            fallback_title,
            cap_header_to_width: true,
            background: None,
        }
    }
}

/// Framed outer canvas and resolved header/centering geometry.
pub(crate) struct FramedCanvas {
    pub(crate) canvas: Canvas,
    pub(crate) out_w: f32,
    pub(crate) out_h: f32,
    #[cfg(feature = "dot")]
    pub(crate) content_w: f32,
    pub(crate) header_h: f32,
    pub(crate) center_shift: f32,
}

impl FramedCanvas {
    #[cfg(any(
        feature = "mermaid",
        feature = "dbml",
        feature = "plantuml",
        feature = "c4",
        feature = "d2"
    ))]
    pub(crate) fn child(&self, base: &ChartBase, extra_left: f32, extra_top: f32) -> Canvas {
        self.canvas.child(MarginBox {
            left: base.margin.left + self.center_shift + extra_left,
            top: base.margin.top + self.header_h + extra_top,
            right: base.margin.right,
            bottom: base.margin.bottom,
        })
    }
}

/// Controls where a diagram item's `<title>` tooltip is emitted when no `<a href>`
/// hyperlink wraps it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum TooltipPlacement {
    /// Emits `<g><title>...</title>...</g>` for any active tooltip.
    #[default]
    GroupWrapper,
    /// Passes `<title>` to the shape callback whenever animation is off.
    #[cfg(feature = "svgbob")]
    InlineWhenUnanimated,
    /// Passes an explicit `<title>` to the shape callback when both animation and
    /// `tooltip.show` are off; when `tooltip.show` or animation is on, opens `<g>`.
    #[cfg(any(feature = "mermaid", feature = "plantuml", feature = "d2"))]
    InlineExplicitOnly,
}

/// Interaction metadata (`step` animation, optional `<a href>` link, and tooltip)
/// for one diagram element passed to [`DiagramChrome::with_item`].
#[derive(Default)]
pub(crate) struct ItemInteraction<'a> {
    pub(crate) step: Option<usize>,
    pub(crate) link: Option<&'a ClickLink>,
    pub(crate) explicit_tooltip: Option<&'a str>,
    pub(crate) fallback_tooltip: Option<&'a str>,
    pub(crate) tooltip_placement: TooltipPlacement,
}

/// Owning diagram outer-chrome context shared by all 8 diagram languages.
pub(crate) struct DiagramChrome<'a> {
    pub(crate) base: Cow<'a, ChartBase>,
    pub(crate) theme: Arc<Theme>,
    pub(crate) polarity: ThemePolarity,
    pub(crate) font_family: String,
    pub(crate) allow_links: bool,
}

fn resolve_header_color(
    base_color: Color,
    orig_color: Color,
    theme_color: Color,
    polarity: ThemePolarity,
    orig_flipped: bool,
    enforce_contrast: bool,
) -> Option<Color> {
    let untouched = base_color.is_zero() || base_color == orig_color;
    if !untouched {
        return None;
    }
    let candidate = if polarity.polarity_flipped {
        polarity.fg
    } else if orig_flipped || theme_color != orig_color || base_color.is_zero() {
        theme_color
    } else {
        base_color
    };
    let resolved = if enforce_contrast && !candidate.is_zero() && !candidate.is_transparent() {
        ensure_readable_text(polarity.opaque_bg, candidate)
    } else {
        candidate
    };
    let natural = if base_color.is_zero() {
        theme_color
    } else {
        base_color
    };
    if resolved == natural {
        return None;
    }
    if resolved == theme_color && !theme_color.is_zero() {
        Some(Color::default())
    } else {
        Some(resolved)
    }
}

impl<'a> DiagramChrome<'a> {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn resolve(
        base: &'a ChartBase,
        orig_theme: &Theme,
        theme: Arc<Theme>,
        overrides: DiagramOverrides,
        defaults: PolarityDefaults,
        allow_links: bool,
    ) -> Self {
        let polarity = ThemePolarity::resolve_with(
            &theme,
            overrides.background_color,
            overrides.force_dark_background,
            defaults,
        );
        let mut font_family = overrides
            .font_family
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| base.resolved_font_family(&theme));
        if font_family.is_empty() {
            font_family = super::super::font::DEFAULT_FONT_FAMILY.to_string();
        }

        let needs_sub = overrides
            .sub_title
            .as_deref()
            .is_some_and(|s| !s.is_empty())
            && base.sub_title.text.is_empty();
        let orig_flipped = polarity.is_light != orig_theme.is_light;
        let enforce_contrast = defaults.ensure_contrast_fg
            || overrides.background_color.is_some()
            || overrides.force_dark_background.is_some()
            || theme.background_color != orig_theme.background_color;

        let title_override = resolve_header_color(
            base.title.font.color,
            orig_theme.title.font.color,
            theme.title.font.color,
            polarity,
            orig_flipped,
            enforce_contrast,
        );
        let sub_override = resolve_header_color(
            base.sub_title.font.color,
            orig_theme.sub_title.font.color,
            theme.sub_title.font.color,
            polarity,
            orig_flipped,
            enforce_contrast,
        );

        let eff_base = if needs_sub || title_override.is_some() || sub_override.is_some() {
            let mut owned = base.clone();
            if needs_sub && let Some(sub) = overrides.sub_title {
                owned.sub_title.text = sub;
            }
            if let Some(c) = title_override {
                owned.title.font.color = c;
            }
            if let Some(c) = sub_override {
                owned.sub_title.font.color = c;
            }
            Cow::Owned(owned)
        } else {
            Cow::Borrowed(base)
        };

        Self {
            base: eff_base,
            theme,
            polarity,
            font_family,
            allow_links,
        }
    }

    pub(crate) fn resolve_title(&self, fallback_title: Option<&str>) -> Option<String> {
        if !self.base.title.text.is_empty() {
            Some(self.base.title.text.clone())
        } else {
            fallback_title.filter(|s| !s.is_empty()).map(str::to_string)
        }
    }

    #[cfg(feature = "mermaid")]
    pub(crate) fn header_height(&self, fallback_title: Option<&str>) -> f32 {
        let title_text = self.resolve_title(fallback_title);
        compute_diagram_header_height(&self.base, title_text.as_deref(), &self.theme)
    }

    #[cfg(feature = "mermaid")]
    pub(crate) fn compute_canvas_width(
        &self,
        title_text: Option<&str>,
        diagram_w: f32,
        extra_min_header_w: f32,
        cap_to_width: bool,
    ) -> (f32, f32) {
        let header_min_w = compute_header_min_width(
            &self.font_family,
            &self.base.title,
            title_text,
            &self.base.sub_title,
            self.theme.title.font.size,
            self.theme.sub_title.font.size,
        )
        .max(extra_min_header_w);
        let margins = self.base.margin.left + self.base.margin.right;
        let min_header_w = if cap_to_width && self.base.width > 0.0 {
            if diagram_w + margins < self.base.width {
                let max_inner = (self.base.width - margins).max(0.0);
                header_min_w.min(max_inner)
            } else {
                0.0
            }
        } else {
            header_min_w
        };
        let inner_w = diagram_w.max(min_header_w);
        let content_w = (inner_w + margins).max(1.0);
        let center_shift = (inner_w - diagram_w).max(0.0) * 0.5;
        (content_w, center_shift)
    }

    pub(crate) fn frame(&self, spec: FrameSpec<'_>) -> FramedCanvas {
        let title_text = self.resolve_title(spec.fallback_title);
        let header_h =
            compute_diagram_header_height(&self.base, title_text.as_deref(), &self.theme);
        let header_min_w = compute_header_min_width(
            &self.font_family,
            &self.base.title,
            title_text.as_deref(),
            &self.base.sub_title,
            self.theme.title.font.size,
            self.theme.sub_title.font.size,
        )
        .max(spec.extra_min_header_w);
        let margins = self.base.margin.left + self.base.margin.right;
        let min_header_w = if spec.cap_header_to_width && self.base.width > 0.0 {
            if spec.diagram_w + margins < self.base.width {
                let max_inner = (self.base.width - margins).max(0.0);
                header_min_w.min(max_inner)
            } else {
                0.0
            }
        } else {
            header_min_w
        };
        let inner_w = spec.diagram_w.max(min_header_w);
        let content_w = (inner_w + margins).max(spec.min_outer_size.0);
        let content_h = (header_h
            + spec.diagram_h
            + spec.extra_vertical
            + self.base.margin.top
            + self.base.margin.bottom)
            .max(spec.min_outer_size.1);
        let center_shift = (inner_w - spec.diagram_w).max(0.0) * 0.5;

        let (mut canvas, out_w, out_h) = create_scaled_diagram_canvas(
            &self.base,
            &self.theme,
            &self.font_family,
            content_w,
            content_h,
        );
        if let Some(ref anim) = self.base.animation {
            canvas = canvas.with_style(&anim.diagram_fade_css());
        }
        canvas.background_rect(
            spec.background.unwrap_or(self.polarity.bg),
            content_w,
            content_h,
        );
        if header_h > 0.0 {
            draw_diagram_header(
                &mut canvas,
                &self.base,
                &self.font_family,
                title_text.as_deref(),
                &self.theme,
                content_w,
            );
        }

        FramedCanvas {
            canvas,
            out_w,
            out_h,
            #[cfg(feature = "dot")]
            content_w,
            header_h,
            center_shift,
        }
    }

    #[cfg(feature = "mermaid")]
    pub(crate) fn frame_fixed(
        &self,
        content_w: f32,
        content_h: f32,
        fallback_title: Option<&str>,
        background: Color,
    ) -> FramedCanvas {
        let title_text = self.resolve_title(fallback_title);
        let header_h =
            compute_diagram_header_height(&self.base, title_text.as_deref(), &self.theme);
        let (mut canvas, out_w, out_h) = create_scaled_diagram_canvas(
            &self.base,
            &self.theme,
            &self.font_family,
            content_w,
            content_h,
        );
        if let Some(ref anim) = self.base.animation {
            canvas = canvas.with_style(&anim.diagram_fade_css());
        }
        canvas.background_rect(background, content_w, content_h);
        if header_h > 0.0 {
            draw_diagram_header(
                &mut canvas,
                &self.base,
                &self.font_family,
                title_text.as_deref(),
                &self.theme,
                content_w,
            );
        }
        FramedCanvas {
            canvas,
            out_w,
            out_h,
            #[cfg(feature = "dot")]
            content_w,
            header_h,
            center_shift: 0.0,
        }
    }

    /// Executes `draw` inside lexical `<g class="diag-anim">` and `<a href>`
    /// wrappers, guaranteeing matched close tags and at most one `<title>`.
    pub(crate) fn with_item<R>(
        &self,
        canvas: &mut Canvas,
        item: ItemInteraction<'_>,
        draw: impl FnOnce(&mut Canvas, Option<&str>) -> R,
    ) -> R {
        let eff_tip = item
            .explicit_tooltip
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                item.fallback_tooltip
                    .filter(|_| self.base.tooltip.show)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            });
        let safe_link = item
            .link
            .filter(|l| self.allow_links && is_safe_link_url(&l.href));
        let anim = self.base.animation.as_ref().zip(item.step);

        if let Some(l) = safe_link {
            let grouped = anim.is_some();
            if let Some((cfg, s)) = anim {
                canvas.push_group_open(
                    Some("diag-anim".to_string()),
                    Some(cfg.delay_style(s)),
                    None,
                );
            }
            let link_tip = l
                .tooltip
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .or(eff_tip)
                .map(str::to_string);
            canvas.push_link_open(l.href.clone(), l.target.clone(), link_tip);
            let out = draw(canvas, None);
            canvas.push_link_close();
            if grouped {
                canvas.push_group_close();
            }
            return out;
        }

        let use_group = match item.tooltip_placement {
            TooltipPlacement::GroupWrapper => anim.is_some() || eff_tip.is_some(),
            #[cfg(feature = "svgbob")]
            TooltipPlacement::InlineWhenUnanimated => anim.is_some(),
            #[cfg(any(feature = "mermaid", feature = "plantuml", feature = "d2"))]
            TooltipPlacement::InlineExplicitOnly => {
                anim.is_some() || (self.base.tooltip.show && eff_tip.is_some())
            }
        };

        if use_group {
            let (cls, sty) = match anim {
                Some((cfg, s)) => (Some("diag-anim".to_string()), Some(cfg.delay_style(s))),
                None => (None, None),
            };
            canvas.push_group_open(cls, sty, eff_tip.map(str::to_string));
            let out = draw(canvas, None);
            canvas.push_group_close();
            out
        } else {
            draw(canvas, eff_tip)
        }
    }

    #[cfg(any(feature = "mermaid", feature = "plantuml"))]
    pub(crate) fn open_group(
        &self,
        canvas: &mut Canvas,
        step: Option<usize>,
        title: Option<&str>,
    ) -> bool {
        let tip = title
            .filter(|_| self.base.tooltip.show)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let anim = self
            .base
            .animation
            .as_ref()
            .zip(step)
            .map(|(cfg, s)| ("diag-anim".to_string(), Some(cfg.delay_style(s))));
        match (anim, tip) {
            (None, None) => false,
            (None, Some(t)) => {
                canvas.push_group_open(None, None, Some(t));
                true
            }
            (Some((cls, sty)), t) => {
                canvas.push_group_open(Some(cls), sty, t);
                true
            }
        }
    }

    #[cfg(any(feature = "mermaid", feature = "plantuml"))]
    pub(crate) fn close_group(&self, canvas: &mut Canvas, opened: bool) {
        if opened {
            canvas.push_group_close();
        }
    }

    #[cfg(any(feature = "mermaid", feature = "plantuml"))]
    pub(crate) fn begin_linked_item(
        &self,
        canvas: &mut Canvas,
        link: Option<&ClickLink>,
        step: Option<usize>,
        fallback_title: Option<&str>,
    ) -> (bool, bool) {
        let safe_link = link.filter(|l| self.allow_links && is_safe_link_url(&l.href));
        if let Some(l) = safe_link {
            let grouped = self.open_group(canvas, step, None);
            let link_tip = l
                .tooltip
                .clone()
                .filter(|s| !s.trim().is_empty())
                .or_else(|| {
                    fallback_title
                        .filter(|_| self.base.tooltip.show)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                });
            canvas.push_link_open(l.href.clone(), l.target.clone(), link_tip);
            (grouped, true)
        } else {
            let grouped = self.open_group(canvas, step, fallback_title);
            (grouped, false)
        }
    }

    #[cfg(any(feature = "mermaid", feature = "plantuml"))]
    pub(crate) fn end_linked_item(&self, canvas: &mut Canvas, state: (bool, bool)) {
        if state.1 {
            canvas.push_link_close();
        }
        if state.0 {
            canvas.push_group_close();
        }
    }
}
