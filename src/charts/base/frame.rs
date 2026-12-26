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

//! Shared theme binding, explicit override masks, adaptive dark-theme deltas,
//! and parent option inheritance for all chart and diagram frames.

use std::sync::Arc;

use super::ChartBase;
use crate::charts::color::*;
use crate::charts::common::*;
#[cfg(any(
    feature = "mermaid",
    feature = "dot",
    feature = "dbml",
    feature = "wavedrom",
    feature = "svgbob",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
use crate::charts::diagram_lang::DiagramRenderOptions;
use crate::charts::theme::{Theme, get_default_theme_name, get_theme};

/// Bitflags tracking frame options explicitly specified by the caller or JSON
/// input so theme defaults, adaptive dark passes, and parent inheritance never
/// clobber an explicit opt-in or opt-out (such as `"background_color": "#ffffff"`,
/// `"sketch": false`, or `"animation": false`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ExplicitMask(u8);

impl ExplicitMask {
    pub(crate) const BACKGROUND: Self = Self(1 << 0);
    pub(crate) const FONT_FAMILY: Self = Self(1 << 1);
    pub(crate) const SKETCH: Self = Self(1 << 2);
    pub(crate) const ANIMATION: Self = Self(1 << 3);

    #[inline]
    pub(crate) fn contains(self, flag: Self) -> bool {
        (self.0 & flag.0) != 0
    }

    #[inline]
    pub(crate) fn insert(&mut self, flag: Self) {
        self.0 |= flag.0;
    }
}

/// How a frame is bound to its light/active theme.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ThemeBinding {
    /// Follows the global default theme (and allows Mermaid frontmatter/init overrides),
    /// optionally remembering the construction-time `init_theme` defaults.
    Default(Option<Arc<Theme>>),
    /// Pinned named theme snapshot (resolves dynamically from the active registry
    /// by name while remembering the construction-time `init_theme` defaults).
    Named {
        name: Arc<str>,
        init_theme: Arc<Theme>,
    },
    /// Resolved or request-scoped theme instance.
    Inline(Arc<Theme>),
}

impl Default for ThemeBinding {
    fn default() -> Self {
        Self::Default(None)
    }
}

impl ThemeBinding {
    /// Resolves the active theme snapshot for this binding.
    pub(crate) fn active_theme(&self) -> Arc<Theme> {
        match self {
            Self::Inline(theme) => Arc::clone(theme),
            Self::Named { name, .. } if !name.is_empty() => get_theme(name),
            Self::Default(_) | Self::Named { .. } => get_theme(&get_default_theme_name()),
        }
    }

    pub(crate) fn init_theme(&self) -> Arc<Theme> {
        match self {
            Self::Named { init_theme, .. } => Arc::clone(init_theme),
            Self::Default(Some(init_theme)) => Arc::clone(init_theme),
            Self::Default(None) | Self::Inline(_) => self.active_theme(),
        }
    }

    #[cfg_attr(not(any(feature = "mermaid", feature = "plantuml")), allow(dead_code))]
    pub(crate) fn base_theme(&self, fallback_name: &str) -> Arc<Theme> {
        match self {
            Self::Inline(theme) => Arc::clone(theme),
            Self::Default(_) | Self::Named { .. } => get_theme(fallback_name),
        }
    }

    #[cfg_attr(
        not(any(
            feature = "mermaid",
            feature = "dot",
            feature = "dbml",
            feature = "wavedrom",
            feature = "svgbob",
            feature = "plantuml",
            feature = "c4",
            feature = "d2"
        )),
        allow(dead_code)
    )]
    pub(crate) fn pinned_name(&self) -> Option<&str> {
        match self {
            Self::Named { name, .. } if !name.is_empty() => Some(name.as_ref()),
            _ => None,
        }
    }

    #[cfg_attr(
        not(any(
            feature = "mermaid",
            feature = "dot",
            feature = "dbml",
            feature = "wavedrom",
            feature = "svgbob",
            feature = "plantuml",
            feature = "c4",
            feature = "d2"
        )),
        allow(dead_code)
    )]
    pub(crate) fn is_inline(&self) -> bool {
        matches!(self, Self::Inline(_))
    }

    pub(crate) fn bind_named(&mut self, name: &str, init_theme: Arc<Theme>) {
        if name.is_empty() {
            *self = Self::Default(Some(init_theme));
        } else {
            *self = Self::Named {
                name: Arc::from(name),
                init_theme,
            };
        }
    }

    pub(crate) fn bind_inline(&mut self, theme: Arc<Theme>) {
        *self = Self::Inline(theme);
    }

    #[cfg_attr(
        not(any(
            feature = "mermaid",
            feature = "dot",
            feature = "dbml",
            feature = "wavedrom",
            feature = "svgbob",
            feature = "plantuml",
            feature = "c4",
            feature = "d2"
        )),
        allow(dead_code)
    )]
    pub(crate) fn bind_default_with_init(&mut self, init_theme: Arc<Theme>) {
        *self = Self::Default(Some(init_theme));
    }
}

/// Shared non-visual frame metadata stored on [`ChartBase`] and [`crate::MultiChart`].
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct FrameState {
    pub(crate) theme: ThemeBinding,
    pub(crate) explicit: ExplicitMask,
    pub(crate) retain_transparent: bool,
}

impl FrameState {
    #[inline]
    pub(crate) fn has_explicit(&self, flag: ExplicitMask) -> bool {
        self.explicit.contains(flag)
    }

    pub(crate) fn active_theme(&self) -> Arc<Theme> {
        self.theme.active_theme()
    }

    #[cfg_attr(
        not(any(
            feature = "mermaid",
            feature = "dot",
            feature = "dbml",
            feature = "wavedrom",
            feature = "svgbob",
            feature = "plantuml",
            feature = "c4",
            feature = "d2"
        )),
        allow(dead_code)
    )]
    pub(crate) fn init_theme(&self) -> Arc<Theme> {
        self.theme.init_theme()
    }

    pub(crate) fn bind_inline_theme(&mut self, theme: Arc<Theme>) {
        self.theme.bind_inline(theme);
    }

    pub(crate) fn bind_named_theme(&mut self, name: &str, init_theme: Arc<Theme>) {
        self.theme.bind_named(name, init_theme);
    }

    #[cfg_attr(
        not(any(
            feature = "mermaid",
            feature = "dot",
            feature = "dbml",
            feature = "wavedrom",
            feature = "svgbob",
            feature = "plantuml",
            feature = "c4",
            feature = "d2"
        )),
        allow(dead_code)
    )]
    pub(crate) fn bind_default_theme_with_init(&mut self, init_theme: Arc<Theme>) {
        self.theme.bind_default_with_init(init_theme);
    }

    pub(crate) fn mark_explicit(&mut self, flag: ExplicitMask) {
        self.explicit.insert(flag);
    }
}

impl ChartBase {
    /// Fills the default options of current theme.
    ///
    /// `y_axis_configs` stays a per-chart field, so it is threaded in by
    /// reference; callers pass disjoint fields of the same chart, e.g.
    /// `c.base.fill_theme(theme, &mut c.y_axis_configs)`.
    pub(crate) fn fill_theme(&mut self, t: Arc<Theme>, y_axis_configs: &mut Vec<YAxisConfig>) {
        self.frame.bind_inline_theme(Arc::clone(&t));
        self.font_family = t.font_family.clone();
        self.margin = t.margin;
        self.width = t.width;
        self.height = t.height;
        self.background_color = t.background_color;
        self.is_light = t.is_light;

        self.title = t.title.clone();
        self.sub_title = t.sub_title.clone();
        self.legend = t.legend.clone();
        // The labels of the x axis are those the chart was created with.
        let x_axis_data = std::mem::take(&mut self.x_axis.data);
        self.x_axis = XAxisConfig {
            data: x_axis_data,
            ..t.x_axis.clone()
        };
        *y_axis_configs = vec![t.y_axis.clone()];
        self.grid = t.grid.clone();
        self.series = t.series.clone();
        self.texts = t.texts.clone();
        if self.series.symbol.is_none() {
            self.series.symbol = Some(Symbol::Circle(
                self.series.stroke_width,
                Some(self.background_color),
            ));
        }
    }

    /// Returns the chart's light theme (its bound theme, or the current default theme).
    pub(crate) fn resolved_light_theme(&self) -> Arc<Theme> {
        self.frame.active_theme()
    }

    /// Records an explicit background color override so adaptive dark-theme
    /// passes and polarity helpers preserve it.
    pub fn set_explicit_background(&mut self, color: Color) {
        self.background_color = color;
        self.frame.mark_explicit(ExplicitMask::BACKGROUND);
    }

    /// Records an explicit font family override so active theme defaults do not
    /// supersede it.
    pub fn set_explicit_font_family(&mut self, font_family: String) {
        self.font_family = font_family;
        self.frame.mark_explicit(ExplicitMask::FONT_FAMILY);
    }

    /// Records an explicit sketch override (including `None` for `"sketch": false`,
    /// opting out of parent `MultiChart` inheritance).
    pub fn set_explicit_sketch(&mut self, sketch: Option<SketchConfig>) {
        self.sketch = sketch;
        self.frame.mark_explicit(ExplicitMask::SKETCH);
    }

    /// Records an explicit animation override (including `None` for `"animation": false`,
    /// opting out of parent `MultiChart` inheritance).
    pub fn set_explicit_animation(&mut self, animation: Option<AnimationConfig>) {
        self.animation = animation;
        self.frame.mark_explicit(ExplicitMask::ANIMATION);
    }

    /// Inherits optional parent `MultiChart` settings unless this chart opted out
    /// or already supplied its own value.
    pub(crate) fn inherit_from_parent(
        &mut self,
        sketch: Option<&SketchConfig>,
        animation: Option<&AnimationConfig>,
        text_as_paths: bool,
    ) {
        if let Some(sk) = sketch
            && !self.frame.has_explicit(ExplicitMask::SKETCH)
            && self.sketch.is_none()
        {
            self.sketch = Some(sk.clone());
        }
        if let Some(anim) = animation
            && !self.frame.has_explicit(ExplicitMask::ANIMATION)
            && self.animation.is_none()
        {
            self.animation = Some(anim.clone());
        }
        if text_as_paths && !self.text_as_paths {
            self.text_as_paths = true;
        }
    }

    /// Copies modifier flags/configs when lowering a diagram into a core chart
    /// without disturbing the lowered chart's resolved theme binding.
    #[cfg_attr(not(any(feature = "mermaid", feature = "plantuml")), allow(dead_code))]
    pub(crate) fn copy_frame_modifiers_from(&mut self, src: &ChartBase) {
        self.frame.retain_transparent = src.frame.retain_transparent;
        self.sketch = src.sketch.clone();
        self.animation = src.animation.clone();
        if src.frame.has_explicit(ExplicitMask::ANIMATION) {
            self.frame.mark_explicit(ExplicitMask::ANIMATION);
        }
        if src.frame.has_explicit(ExplicitMask::SKETCH) {
            self.frame.mark_explicit(ExplicitMask::SKETCH);
        }
    }

    /// Initializes diagram theme defaults and clears `width`/`height` to `0.0`
    /// so diagram layout engines auto-size.
    #[cfg_attr(
        not(any(
            feature = "mermaid",
            feature = "dot",
            feature = "dbml",
            feature = "wavedrom",
            feature = "svgbob",
            feature = "plantuml",
            feature = "c4",
            feature = "d2"
        )),
        allow(dead_code)
    )]
    pub(crate) fn init_diagram_theme(&mut self, theme: &str) {
        let resolved = get_theme(theme);
        let mut y_axis_configs = vec![];
        self.fill_theme(Arc::clone(&resolved), &mut y_axis_configs);
        self.width = 0.0;
        self.height = 0.0;
        self.frame.bind_named_theme(theme, resolved);
    }

    /// Initializes diagram theme defaults without pinning a named theme, while
    /// preserving construction-time `init_theme` defaults and clearing `width`/`height`
    /// to `0.0` so diagram layout engines auto-size.
    #[cfg_attr(
        not(any(
            feature = "mermaid",
            feature = "dot",
            feature = "dbml",
            feature = "wavedrom",
            feature = "svgbob",
            feature = "plantuml",
            feature = "c4",
            feature = "d2"
        )),
        allow(dead_code)
    )]
    pub(crate) fn init_diagram_default_theme(&mut self) {
        let resolved = get_theme(&get_default_theme_name());
        let mut y_axis_configs = vec![];
        self.fill_theme(Arc::clone(&resolved), &mut y_axis_configs);
        self.width = 0.0;
        self.height = 0.0;
        self.frame.bind_default_theme_with_init(resolved);
    }

    /// Initializes diagram defaults from a resolved theme instance and clears
    /// `width`/`height` to `0.0` so diagram layout engines auto-size.
    pub(crate) fn init_diagram_resolved_theme(&mut self, theme: Arc<Theme>) {
        let mut y_axis_configs = vec![];
        self.fill_theme(theme, &mut y_axis_configs);
        self.width = 0.0;
        self.height = 0.0;
    }

    /// Applies unified `DiagramRenderOptions` onto a diagram frame and returns `allow_links`.
    #[cfg(any(
        feature = "mermaid",
        feature = "dot",
        feature = "dbml",
        feature = "wavedrom",
        feature = "svgbob",
        feature = "plantuml",
        feature = "c4",
        feature = "d2"
    ))]
    pub(crate) fn init_from_diagram_options(&mut self, options: &DiagramRenderOptions) -> bool {
        match (options.custom_theme.as_ref(), options.theme.as_deref()) {
            (Some(custom), _) => self.init_diagram_resolved_theme(Arc::clone(custom)),
            (None, Some(theme)) => self.init_diagram_theme(theme),
            (None, None) => self.init_diagram_default_theme(),
        }
        if let Some(w) = options.width {
            self.width = w;
        }
        if let Some(h) = options.height {
            self.height = h;
        }
        if let Some(bg) = options.background_color {
            self.set_explicit_background(bg);
        }
        if let Some(ref ff) = options.font_family {
            self.set_explicit_font_family(ff.clone());
        }
        if let Some(ref sketch) = options.sketch {
            self.set_explicit_sketch(Some(sketch.clone()));
        }
        if options.tooltip_show {
            self.tooltip.show = true;
        }
        if let Some(ref anim) = options.animation {
            self.set_explicit_animation(Some(anim.clone()));
        }
        self.compact = options.compact;
        self.text_as_paths = options.text_as_paths;
        self.dark_theme = match (
            options.custom_dark_theme.as_ref(),
            options.dark_theme.as_deref(),
        ) {
            (Some(custom), _) => Some(Arc::clone(custom)),
            (None, Some(name)) if !name.is_empty() => Some(get_theme(name)),
            _ => None,
        };
        options.allow_links
    }

    #[cfg_attr(not(any(feature = "mermaid", feature = "plantuml")), allow(dead_code))]
    pub(crate) fn base_theme(&self, theme_name: &str) -> Arc<Theme> {
        self.frame.theme.base_theme(theme_name)
    }

    #[cfg_attr(
        not(any(
            feature = "mermaid",
            feature = "dot",
            feature = "dbml",
            feature = "wavedrom",
            feature = "svgbob",
            feature = "plantuml",
            feature = "c4",
            feature = "d2"
        )),
        allow(dead_code)
    )]
    pub(crate) fn has_custom_background(&self) -> bool {
        if self.frame.has_explicit(ExplicitMask::BACKGROUND) {
            return true;
        }
        let orig_theme = self.frame.init_theme();
        self.background_color != orig_theme.background_color
    }

    #[cfg_attr(
        not(any(feature = "mermaid", feature = "dot", feature = "plantuml")),
        allow(dead_code)
    )]
    pub(crate) fn has_custom_font_family(&self) -> bool {
        if self.frame.has_explicit(ExplicitMask::FONT_FAMILY) {
            return true;
        }
        let orig_theme = self.frame.init_theme();
        !self.font_family.is_empty() && self.font_family != orig_theme.font_family
    }

    #[cfg_attr(not(any(feature = "mermaid", feature = "plantuml")), allow(dead_code))]
    pub(crate) fn has_custom_sketch(&self) -> bool {
        self.frame.has_explicit(ExplicitMask::SKETCH) || self.sketch.is_some()
    }

    #[cfg_attr(
        not(any(
            feature = "mermaid",
            feature = "dot",
            feature = "dbml",
            feature = "wavedrom",
            feature = "svgbob",
            feature = "plantuml",
            feature = "c4",
            feature = "d2"
        )),
        allow(dead_code)
    )]
    pub(crate) fn resolved_font_family(&self, theme: &Theme) -> String {
        let customized = self.frame.has_explicit(ExplicitMask::FONT_FAMILY)
            || (!self.font_family.is_empty()
                && self.font_family != self.frame.init_theme().font_family);
        if customized && !self.font_family.is_empty() {
            self.font_family.clone()
        } else if !theme.font_family.is_empty() {
            theme.font_family.clone()
        } else if !self.font_family.is_empty() {
            self.font_family.clone()
        } else {
            crate::charts::font::DEFAULT_FONT_FAMILY.to_string()
        }
    }

    /// Updates `texts` overlay colors from `light` to `dark` across both theme-defined
    /// texts and custom watermarks initialized with `light.sub_title.font.color`.
    pub(crate) fn apply_dark_texts_delta(texts: &mut [TextConfig], light: &Theme, dark: &Theme) {
        if texts.len() == light.texts.len() && light.texts.len() == dark.texts.len() {
            for (dst, (lt, dt)) in texts
                .iter_mut()
                .zip(light.texts.iter().zip(dark.texts.iter()))
            {
                if dst.font.color == lt.font.color {
                    dst.font.color = dt.font.color;
                }
            }
        } else {
            for dst in texts.iter_mut() {
                if dst.font.color == light.sub_title.font.color {
                    dst.font.color = dark.sub_title.font.color;
                }
            }
        }
    }

    /// Applies color/polarity differences between `light` and `dark` to fields
    /// that have not been customized away from `light` defaults.
    pub(crate) fn apply_dark_theme_delta(
        &mut self,
        y_axis_configs: &mut [YAxisConfig],
        light: &Theme,
        dark: &Arc<Theme>,
    ) {
        self.frame.bind_inline_theme(Arc::clone(dark));
        self.is_light = dark.is_light;
        if !self.frame.has_explicit(ExplicitMask::BACKGROUND)
            && self.background_color == light.background_color
        {
            self.background_color = dark.background_color;
        }
        if self.title.font.color == light.title.font.color {
            self.title.font.color = dark.title.font.color;
        }
        if self.sub_title.font.color == light.sub_title.font.color {
            self.sub_title.font.color = dark.sub_title.font.color;
        }
        if self.legend.font.color == light.legend.font.color {
            self.legend.font.color = dark.legend.font.color;
        }
        if self.x_axis.font.color == light.x_axis.font.color {
            self.x_axis.font.color = dark.x_axis.font.color;
        }
        if self.x_axis.stroke_color == light.x_axis.stroke_color {
            self.x_axis.stroke_color = dark.x_axis.stroke_color;
        }
        for ax in y_axis_configs.iter_mut() {
            if ax.font.color == light.y_axis.font.color {
                ax.font.color = dark.y_axis.font.color;
            }
            if ax.stroke_color == light.y_axis.stroke_color {
                ax.stroke_color = dark.y_axis.stroke_color;
            }
        }
        if self.grid.stroke_color == light.grid.stroke_color {
            self.grid.stroke_color = dark.grid.stroke_color;
        }
        if self.series.colors == light.series.colors {
            self.series.colors = dark.series.colors.clone();
        }
        if self.series.label.font.color == light.series.label.font.color {
            self.series.label.font.color = dark.series.label.font.color;
        }
        let light_sym_fill = match &light.series.symbol {
            Some(
                Symbol::Circle(_, f)
                | Symbol::Rect(_, f)
                | Symbol::Triangle(_, f)
                | Symbol::Diamond(_, f),
            ) => *f,
            None => Some(light.background_color),
            Some(Symbol::None) => None,
        };
        let dark_sym_fill = match &dark.series.symbol {
            Some(
                Symbol::Circle(_, f)
                | Symbol::Rect(_, f)
                | Symbol::Triangle(_, f)
                | Symbol::Diamond(_, f),
            ) => *f,
            None => Some(dark.background_color),
            Some(Symbol::None) => None,
        };
        if let Some(
            Symbol::Circle(_, fill)
            | Symbol::Rect(_, fill)
            | Symbol::Triangle(_, fill)
            | Symbol::Diamond(_, fill),
        ) = self.series.symbol.as_mut()
            && *fill == light_sym_fill
        {
            *fill = dark_sym_fill;
        }
        Self::apply_dark_texts_delta(&mut self.texts, light, dark);
    }

    /// Applies dark-theme color/polarity deltas to a diagram's [`ChartBase`].
    #[cfg_attr(
        not(any(
            feature = "mermaid",
            feature = "dot",
            feature = "dbml",
            feature = "wavedrom",
            feature = "svgbob",
            feature = "plantuml",
            feature = "c4",
            feature = "d2"
        )),
        allow(dead_code)
    )]
    pub(crate) fn apply_diagram_dark_pass(&mut self, dark: &Arc<Theme>) {
        let orig = self.frame.init_theme();
        let light = self.resolved_light_theme();
        let custom_bg = self.has_custom_background();
        self.apply_diagram_dark_theme_delta(&orig, &light, dark, custom_bg);
    }

    #[cfg_attr(
        not(any(
            feature = "mermaid",
            feature = "dot",
            feature = "dbml",
            feature = "wavedrom",
            feature = "svgbob",
            feature = "plantuml",
            feature = "c4",
            feature = "d2"
        )),
        allow(dead_code)
    )]
    pub(crate) fn apply_diagram_dark_theme_delta(
        &mut self,
        orig: &Theme,
        light: &Theme,
        dark: &Arc<Theme>,
        has_custom_background: bool,
    ) {
        self.frame.bind_inline_theme(Arc::clone(dark));
        self.is_light = dark.is_light;
        self.dark_theme = None;
        self.compact = false;
        if !has_custom_background {
            self.background_color = dark.background_color;
        }
        if self.title.font.color == light.title.font.color
            || self.title.font.color == orig.title.font.color
        {
            self.title.font.color = dark.title.font.color;
        }
        if self.sub_title.font.color == light.sub_title.font.color
            || self.sub_title.font.color == orig.sub_title.font.color
        {
            self.sub_title.font.color = dark.sub_title.font.color;
        }
        Self::apply_dark_texts_delta(&mut self.texts, light, dark);
    }

    /// Counts total configured data elements across `series_list`, `x_axis`, and `texts`.
    pub(crate) fn base_data_points(&self) -> usize {
        let mut count = self
            .x_axis
            .data
            .len()
            .saturating_add(self.x_axis.values.len())
            .saturating_add(self.texts.len());
        for s in &self.series_list {
            count = count
                .saturating_add(s.data.len())
                .saturating_add(s.x_values.as_ref().map_or(0, Vec::len))
                .saturating_add(
                    s.band
                        .as_ref()
                        .map_or(0, |b| b.lower.len().saturating_add(b.upper.len())),
                )
                .saturating_add(
                    s.error_bar
                        .as_ref()
                        .map_or(0, |b| b.lower.len().saturating_add(b.upper.len())),
                )
                .saturating_add(s.colors.as_ref().map_or(0, Vec::len))
                .saturating_add(s.mark_lines.len())
                .saturating_add(s.mark_points.len())
                .saturating_add(s.mark_areas.len());
        }
        count
    }

    /// Checks `width` and `height` against `limits.max_canvas_side`.
    pub(crate) fn check_typed_canvas_sides(
        &self,
        limits: &crate::charts::schema::RenderLimits,
    ) -> crate::charts::error::Result<()> {
        for (name, val) in [("width", self.width), ("height", self.height)] {
            if val > limits.max_canvas_side {
                return Err(crate::charts::limits::fail_typed_limit(
                    "max_canvas_side",
                    format!(
                        "field `{name}` ({val}) exceeds max_canvas_side ({})",
                        limits.max_canvas_side
                    ),
                ));
            }
        }
        Ok(())
    }

    /// The alpha of the fill of an area: that of `series.fill_opacity`, or
    /// the one the chart fills with when there is none.
    pub(crate) fn fill_alpha(&self, default: u8) -> u8 {
        self.series.fill_opacity.map_or(default, opacity_alpha)
    }

    /// The size the tooltips are written in: their own, or that of the
    /// labels they stand in for.
    pub(crate) fn tooltip_font_size(&self, label: f32) -> f32 {
        if self.tooltip.font.size > 0.0 {
            self.tooltip.font.size
        } else {
            label
        }
    }

    /// The color the tooltips are written in: their own, or that of the
    /// labels they stand in for.
    pub(crate) fn tooltip_font_color(&self, label: Color) -> Color {
        if self.tooltip.font.color.is_zero() {
            label
        } else {
            self.tooltip.font.color
        }
    }
}
