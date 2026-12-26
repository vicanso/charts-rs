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

//! Dual-pass rendering and CSS `@media (prefers-color-scheme: dark)` extraction
//! for adaptive light/dark SVGs (`dark_theme`).

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::sync::Arc;

use super::base::ChartBase;
use super::canvas::Canvas;
use super::codec::CoreChartCodec;
use super::common::{LegendConfig, Symbol, TextConfig, TitleConfig, XAxisConfig, YAxisConfig};
use super::compact::{self, Element, Node};
use super::error::{Error, Result};
use super::theme::Theme;

#[inline]
fn f32_eq(a: f32, b: f32) -> bool {
    a == b || (a.is_nan() && b.is_nan())
}

#[inline]
fn opt_f32_eq(a: Option<f32>, b: Option<f32>) -> bool {
    match (a, b) {
        (Some(x), Some(y)) => f32_eq(x, y),
        (None, None) => true,
        _ => false,
    }
}

fn titles_geometry_compatible(a: &TitleConfig, b: &TitleConfig, prefix: &str) -> Result<()> {
    if a.text != b.text {
        return Err(Error::DarkThemeIncompatible {
            message: format!("theme `{prefix}_text` differs between light and dark themes"),
        });
    }
    if !f32_eq(a.font.size, b.font.size) {
        return Err(Error::DarkThemeIncompatible {
            message: format!(
                "theme `{prefix}_font_size` differs ({} vs {})",
                a.font.size, b.font.size
            ),
        });
    }
    if a.font.weight != b.font.weight {
        return Err(Error::DarkThemeIncompatible {
            message: format!("theme `{prefix}_font_weight` differs between light and dark themes"),
        });
    }
    if a.margin != b.margin {
        return Err(Error::DarkThemeIncompatible {
            message: format!("theme `{prefix}_margin` differs between light and dark themes"),
        });
    }
    if a.align != b.align {
        return Err(Error::DarkThemeIncompatible {
            message: format!("theme `{prefix}_align` differs between light and dark themes"),
        });
    }
    if !f32_eq(a.height, b.height) {
        return Err(Error::DarkThemeIncompatible {
            message: format!(
                "theme `{prefix}_height` differs ({} vs {})",
                a.height, b.height
            ),
        });
    }
    Ok(())
}

fn legend_geometry_compatible(a: &LegendConfig, b: &LegendConfig) -> Result<()> {
    if !f32_eq(a.font.size, b.font.size) {
        return Err(Error::DarkThemeIncompatible {
            message: format!(
                "theme `legend_font_size` differs ({} vs {})",
                a.font.size, b.font.size
            ),
        });
    }
    if a.font.weight != b.font.weight {
        return Err(Error::DarkThemeIncompatible {
            message: "theme `legend_font_weight` differs between light and dark themes".to_string(),
        });
    }
    if a.align != b.align {
        return Err(Error::DarkThemeIncompatible {
            message: "theme `legend_align` differs between light and dark themes".to_string(),
        });
    }
    if a.margin != b.margin {
        return Err(Error::DarkThemeIncompatible {
            message: "theme `legend_margin` differs between light and dark themes".to_string(),
        });
    }
    if a.category != b.category {
        return Err(Error::DarkThemeIncompatible {
            message: "theme `legend_category` differs between light and dark themes".to_string(),
        });
    }
    if a.show != b.show {
        return Err(Error::DarkThemeIncompatible {
            message: "theme `legend_show` differs between light and dark themes".to_string(),
        });
    }
    if a.position != b.position {
        return Err(Error::DarkThemeIncompatible {
            message: "theme `legend_position` differs between light and dark themes".to_string(),
        });
    }
    Ok(())
}

fn x_axis_geometry_compatible(a: &XAxisConfig, b: &XAxisConfig) -> Result<()> {
    if !f32_eq(a.height, b.height)
        || !opt_f32_eq(a.stroke_width, b.stroke_width)
        || !f32_eq(a.font.size, b.font.size)
        || a.font.weight != b.font.weight
        || !f32_eq(a.name_gap, b.name_gap)
        || !f32_eq(a.name_rotate, b.name_rotate)
        || a.margin != b.margin
        || a.boundary_gap != b.boundary_gap
        || a.label_overflow != b.label_overflow
        || a.kind != b.kind
        || a.min != b.min
        || a.max != b.max
        || a.formatter != b.formatter
        || a.time_offset != b.time_offset
        || a.title != b.title
        || a.hidden != b.hidden
    {
        return Err(Error::DarkThemeIncompatible {
            message: "theme `x_axis_*` layout properties differ between light and dark themes"
                .to_string(),
        });
    }
    Ok(())
}

fn y_axis_geometry_compatible(a: &YAxisConfig, b: &YAxisConfig) -> Result<()> {
    if !f32_eq(a.font.size, b.font.size)
        || a.font.weight != b.font.weight
        || !opt_f32_eq(a.stroke_width, b.stroke_width)
        || !opt_f32_eq(a.width, b.width)
        || a.split_number != b.split_number
        || !f32_eq(a.name_gap, b.name_gap)
        || a.name_align != b.name_align
        || a.margin != b.margin
        || a.formatter != b.formatter
        || a.precision != b.precision
        || !opt_f32_eq(a.min, b.min)
        || !opt_f32_eq(a.max, b.max)
        || a.scale != b.scale
        || a.title != b.title
        || a.inverse != b.inverse
    {
        return Err(Error::DarkThemeIncompatible {
            message: "theme `y_axis_*` layout properties differ between light and dark themes"
                .to_string(),
        });
    }
    Ok(())
}

fn symbols_geometry_compatible(a: &Option<Symbol>, b: &Option<Symbol>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(Symbol::None), Some(Symbol::None)) => true,
        (Some(Symbol::Circle(r1, f1)), Some(Symbol::Circle(r2, f2)))
        | (Some(Symbol::Rect(r1, f1)), Some(Symbol::Rect(r2, f2)))
        | (Some(Symbol::Triangle(r1, f1)), Some(Symbol::Triangle(r2, f2)))
        | (Some(Symbol::Diamond(r1, f1)), Some(Symbol::Diamond(r2, f2))) => {
            f32_eq(*r1, *r2) && f1.is_some() == f2.is_some()
        }
        _ => false,
    }
}

fn text_config_geometry_eq(a: &TextConfig, b: &TextConfig) -> bool {
    a.text == b.text
        && opt_f32_eq(a.left, b.left)
        && opt_f32_eq(a.top, b.top)
        && opt_f32_eq(a.right, b.right)
        && opt_f32_eq(a.bottom, b.bottom)
        && f32_eq(a.font.size, b.font.size)
        && a.font.weight == b.font.weight
        && f32_eq(a.rotate, b.rotate)
        && a.reserve == b.reserve
}

/// Verifies that every non-color layout and typography field of `light` and
/// `dark` matches so dual-pass rendering will produce aligned SVG DOM trees.
pub(crate) fn check_themes_geometry_compatible(light: &Theme, dark: &Theme) -> Result<()> {
    if light.font_family != dark.font_family {
        return Err(Error::DarkThemeIncompatible {
            message: format!(
                "theme `font_family` differs (`{}` vs `{}`)",
                light.font_family, dark.font_family
            ),
        });
    }
    if light.margin != dark.margin {
        return Err(Error::DarkThemeIncompatible {
            message: "theme `margin` differs between light and dark themes".to_string(),
        });
    }
    if !f32_eq(light.width, dark.width) || !f32_eq(light.height, dark.height) {
        return Err(Error::DarkThemeIncompatible {
            message: format!(
                "theme canvas dimensions differ ({}x{} vs {}x{})",
                light.width, light.height, dark.width, dark.height
            ),
        });
    }
    titles_geometry_compatible(&light.title, &dark.title, "title")?;
    titles_geometry_compatible(&light.sub_title, &dark.sub_title, "sub_title")?;
    legend_geometry_compatible(&light.legend, &dark.legend)?;
    x_axis_geometry_compatible(&light.x_axis, &dark.x_axis)?;
    y_axis_geometry_compatible(&light.y_axis, &dark.y_axis)?;
    if !f32_eq(light.grid.stroke_width, dark.grid.stroke_width)
        || light.grid.stroke_dash_array != dark.grid.stroke_dash_array
        || !opt_f32_eq(light.grid.left, dark.grid.left)
        || !opt_f32_eq(light.grid.right, dark.grid.right)
    {
        return Err(Error::DarkThemeIncompatible {
            message: "theme `grid_*` layout properties differ between light and dark themes"
                .to_string(),
        });
    }
    if !f32_eq(light.series.stroke_width, dark.series.stroke_width)
        || !symbols_geometry_compatible(&light.series.symbol, &dark.series.symbol)
        || light.series.smooth != dark.series.smooth
        || light.series.fill != dark.series.fill
        || !opt_f32_eq(light.series.fill_opacity, dark.series.fill_opacity)
        || !f32_eq(light.series.label.font.size, dark.series.label.font.size)
        || light.series.label.font.weight != dark.series.label.font.weight
        || light.series.label.formatter != dark.series.label.formatter
        || light.series.label.hide_overlap != dark.series.label.hide_overlap
    {
        return Err(Error::DarkThemeIncompatible {
            message: "theme `series_*` layout properties differ between light and dark themes"
                .to_string(),
        });
    }
    if light.texts.len() != dark.texts.len()
        || !light
            .texts
            .iter()
            .zip(dark.texts.iter())
            .all(|(a, b)| text_config_geometry_eq(a, b))
    {
        return Err(Error::DarkThemeIncompatible {
            message: "theme `texts` layout properties differ between light and dark themes"
                .to_string(),
        });
    }
    Ok(())
}

/// Host abstraction unifying dual-pass light/dark SVG rendering across core
/// charts (`CoreChartHost`), `TableChart`, diagram charts, and `MultiChart`.
pub(crate) trait AdaptiveSceneHost: Sized {
    /// Additional metadata produced alongside the rendered canvas (e.g. `()`
    /// for core/multi charts, height `f32` for tables, `(f32, f32)` for diagrams).
    type Meta;

    /// Light theme against which `dark_theme` compatibility is validated.
    fn resolved_light_theme(&self) -> Arc<Theme>;

    /// Explicit dark theme override configured on this host, if any.
    fn adaptive_dark_theme(&self) -> Option<&Arc<Theme>>;

    /// Whether any child requires adaptive dual-pass merging (`MultiChart`).
    fn has_adaptive_children(&self) -> bool {
        false
    }

    /// Whether compact SVG output is enabled on the merged SVG.
    fn is_compact(&self) -> bool;

    /// Canonical diagram language slug when this host wraps a diagram frontend.
    fn diagram_language_slug(&self) -> Option<&'static str> {
        None
    }

    /// Total configured data points counted against `max_data_points`.
    fn envelope_data_points(&self, cap: usize) -> usize;

    /// Enforces typed chart envelope bounds (`max_canvas_side`, `max_data_points`,
    /// and diagram source size) prior to layout/rendering.
    fn check_typed_envelope(&self, limits: &super::schema::RenderLimits) -> Result<()>;

    /// Validates theme geometry compatibility before executing both passes.
    fn validate_adaptive_compatibility(&self) -> Result<()> {
        if let Some(dark) = self.adaptive_dark_theme() {
            let light = self.resolved_light_theme();
            check_themes_geometry_compatible(&light, dark)?;
        }
        Ok(())
    }

    /// Clones and configures this host for the light pass.
    fn prepare_light_pass(&self) -> Self;

    /// Clones and configures this host for the dark pass under `dark`.
    fn apply_dark_pass(&self, dark: Option<&Arc<Theme>>) -> Self;

    /// Renders a single pass (`light` or `dark`), paired with its metadata.
    fn render_scene(&self) -> Result<(Canvas, Self::Meta)>;
}

/// Shared host implementation for all 32 [`CoreChartCodec`] chart types.
pub(crate) trait CoreChartHost:
    CoreChartCodec + Clone + std::ops::Deref<Target = ChartBase>
{
    fn render_canvas(&self) -> Result<Canvas>;
    fn before_dark_delta(&mut self, _light: &Theme) {}
    fn apply_extra_dark_delta(&mut self, _light: &Theme, _dark: &Arc<Theme>) {}
    fn extra_data_points(&self, _cap: usize) -> usize {
        0
    }
    fn typed_data_points(&self, cap: usize) -> usize {
        self.base_data_points()
            .saturating_add(self.extra_data_points(cap))
    }
}

impl<T: CoreChartHost> AdaptiveSceneHost for T {
    type Meta = ();

    fn resolved_light_theme(&self) -> Arc<Theme> {
        (**self).resolved_light_theme()
    }

    fn adaptive_dark_theme(&self) -> Option<&Arc<Theme>> {
        self.dark_theme.as_ref()
    }

    fn is_compact(&self) -> bool {
        self.compact
    }

    fn envelope_data_points(&self, cap: usize) -> usize {
        self.typed_data_points(cap)
    }

    fn check_typed_envelope(&self, limits: &super::schema::RenderLimits) -> Result<()> {
        (**self).check_typed_canvas_sides(limits)?;
        let pts = self.typed_data_points(limits.max_data_points);
        if pts > limits.max_data_points {
            return Err(super::limits::fail_typed_limit(
                "max_data_points",
                format!(
                    "total data points ({pts}) exceed max_data_points ({})",
                    limits.max_data_points
                ),
            ));
        }
        Ok(())
    }

    fn prepare_light_pass(&self) -> Self {
        let mut lc = self.clone();
        let (base, _) = lc.base_and_y_axis_mut();
        base.dark_theme = None;
        base.compact = false;
        base.frame.retain_transparent = true;
        lc
    }

    fn apply_dark_pass(&self, dark: Option<&Arc<Theme>>) -> Self {
        let Some(dark) = dark else {
            return self.prepare_light_pass();
        };
        let light = self.resolved_light_theme();
        let mut dc = self.clone();
        dc.before_dark_delta(&light);
        {
            let (base, y_axis) = dc.base_and_y_axis_mut();
            base.apply_dark_theme_delta(y_axis, &light, dark);
            base.dark_theme = None;
            base.compact = false;
            base.frame.retain_transparent = true;
        }
        dc.apply_extra_dark_delta(&light, dark);
        dc
    }

    fn render_scene(&self) -> Result<(Canvas, ())> {
        Ok((self.render_canvas()?, ()))
    }
}

/// Renders `host` in a single pass when no dark theme is active, or via
/// mirrored light/dark passes merged into `@media (prefers-color-scheme: dark)`.
pub(crate) fn render_adaptive<H: AdaptiveSceneHost>(host: &H) -> Result<(String, H::Meta)> {
    let _env_guard = if !super::limits::is_active() {
        super::env::active_default_limits().map(|lim| super::limits::LimitsGuard::enter_typed(&lim))
    } else {
        None
    };
    let check_post_svg = if let Some(ref lim) = super::limits::take_typed_envelope_check() {
        host.check_typed_envelope(lim)?;
        true
    } else {
        false
    };
    let (svg, meta) = {
        let dark = host.adaptive_dark_theme();
        if dark.is_none() && !host.has_adaptive_children() {
            let (canvas, meta) = host.render_scene()?;
            (canvas.svg()?, meta)
        } else {
            host.validate_adaptive_compatibility()?;
            let light_pass = host.prepare_light_pass();
            let dark_pass = host.apply_dark_pass(dark);
            let pre_light = super::limits::snapshot_counters();
            let (light_canvas, meta) = light_pass.render_scene()?;
            let (dark_canvas, _) =
                super::limits::with_mirrored_pass(pre_light, || dark_pass.render_scene())?;
            let merged = merge_adaptive_canvases(&light_canvas, &dark_canvas, host.is_compact())?;
            (merged, meta)
        }
    };
    if check_post_svg {
        match host.diagram_language_slug() {
            Some(lang) => super::limits::check_svg_bytes_diagram(lang, &svg)?,
            None => super::limits::check_svg_bytes(&svg)?,
        }
    }
    Ok((svg, meta))
}

/// Convenience wrapper for [`render_adaptive`] discarding scene metadata.
pub(crate) fn render_adaptive_svg<H: AdaptiveSceneHost>(host: &H) -> Result<String> {
    Ok(render_adaptive(host)?.0)
}

#[derive(Default)]
struct Merger {
    /// Interned `(light_decls, dark_decls)` -> short class index.
    class_map: HashMap<(String, String), String>,
    rules: Vec<(String, String)>,
    /// Canonical gradient signature -> canonical gradient ID (`ag0`, `ag1`, ...).
    grad_signatures: HashMap<String, String>,
    grad_counter: usize,
    light_grad_remap: HashMap<String, String>,
    dark_grad_remap: HashMap<String, String>,
}

impl Merger {
    fn intern_class(&mut self, light_decls: String, dark_decls: String) -> String {
        let key = (light_decls, dark_decls);
        if let Some(cls) = self.class_map.get(&key) {
            return cls.clone();
        }
        let idx = self.rules.len();
        let cls = format!("c{idx}");
        self.rules.push((key.0.clone(), key.1.clone()));
        self.class_map.insert(key, cls.clone());
        cls
    }

    fn merge_element<'a>(
        &mut self,
        light: &mut Element<'a>,
        dark: &mut Element<'a>,
    ) -> Result<bool> {
        if light.name.as_ref() != dark.name.as_ref() {
            return Err(Error::DarkThemeIncompatible {
                message: format!(
                    "light and dark SVG trees diverged at `<{}>` vs `<{}>`",
                    light.name, dark.name
                ),
            });
        }
        if light.children.len() != dark.children.len() {
            return Err(Error::DarkThemeIncompatible {
                message: format!(
                    "light and dark `<{}>` elements have different child counts ({} vs {})",
                    light.name,
                    light.children.len(),
                    dark.children.len()
                ),
            });
        }

        let is_gradient = light.name.as_ref() == "linearGradient";
        let old_light_id = is_gradient
            .then(|| light.attr("id").map(str::to_owned))
            .flatten();
        let old_dark_id = is_gradient
            .then(|| dark.attr("id").map(str::to_owned))
            .flatten();

        let is_stop = light.name.as_ref() == "stop";
        let mut light_decls = String::new();
        let mut dark_decls = String::new();

        // Check/extract paint pairs in deterministic order.
        if is_stop {
            self.extract_paint_pair(
                light,
                dark,
                "stop-color",
                "stop-opacity",
                "#000",
                &mut light_decls,
                &mut dark_decls,
            )?;
        } else {
            self.extract_paint_pair(
                light,
                dark,
                "fill",
                "fill-opacity",
                "#000",
                &mut light_decls,
                &mut dark_decls,
            )?;
            self.extract_paint_pair(
                light,
                dark,
                "stroke",
                "stroke-opacity",
                "none",
                &mut light_decls,
                &mut dark_decls,
            )?;
        }

        // Verify all remaining non-paint attributes match between passes.
        compare_remaining_attrs(light, dark, is_gradient)?;

        if !light_decls.is_empty() {
            let cls = self.intern_class(light_decls, dark_decls);
            append_class(light, &cls);
        }

        // Recurse into children in lockstep, pruning duplicate `<defs><linearGradient>` wrappers.
        let mut keep_children = Vec::with_capacity(light.children.len());
        let mut any_kept = true;
        if light.name.as_ref() == "defs" {
            any_kept = false;
        }
        let light_children = std::mem::take(&mut light.children);
        let dark_children = std::mem::take(&mut dark.children);
        for (mut lc, mut dc) in light_children.into_iter().zip(dark_children) {
            match (&mut lc, &mut dc) {
                (Node::Element(le), Node::Element(de)) => {
                    let keep = self.merge_element(le, de)?;
                    if keep {
                        if light.name.as_ref() == "defs" {
                            any_kept = true;
                        }
                        keep_children.push(lc);
                    }
                }
                (Node::Text(lt), Node::Text(dt)) => {
                    if lt.as_ref() != dt.as_ref() {
                        return Err(Error::DarkThemeIncompatible {
                            message: format!(
                                "text node content differs inside `<{}>` (`{}` vs `{}`)",
                                light.name, lt, dt
                            ),
                        });
                    }
                    keep_children.push(lc);
                }
                _ => {
                    return Err(Error::DarkThemeIncompatible {
                        message: format!(
                            "light and dark `<{}>` children differ between element and text node",
                            light.name
                        ),
                    });
                }
            }
        }
        light.children = keep_children;

        if is_gradient {
            let sig = gradient_signature(light);
            let already_emitted;
            let canonical_id = if let Some(existing) = self.grad_signatures.get(&sig) {
                already_emitted = true;
                existing.clone()
            } else {
                already_emitted = false;
                let id = format!("ag{}", self.grad_counter);
                self.grad_counter += 1;
                self.grad_signatures.insert(sig, id.clone());
                id
            };
            if let Some(lid) = old_light_id {
                self.light_grad_remap.insert(lid, canonical_id.clone());
            }
            if let Some(did) = old_dark_id {
                self.dark_grad_remap.insert(did, canonical_id.clone());
            }
            light.set_attr("id", Cow::Owned(canonical_id));
            return Ok(!already_emitted);
        }

        if light.name.as_ref() == "defs" {
            return Ok(any_kept);
        }

        Ok(true)
    }

    #[allow(clippy::too_many_arguments)]
    fn extract_paint_pair(
        &self,
        light: &mut Element<'_>,
        dark: &mut Element<'_>,
        color_attr: &'static str,
        opacity_attr: &'static str,
        default_color: &str,
        light_decls: &mut String,
        dark_decls: &mut String,
    ) -> Result<()> {
        let l_color = light.attr(color_attr).map(str::to_owned);
        let d_color = dark.attr(color_attr).map(str::to_owned);
        let l_op = light.attr(opacity_attr).map(str::to_owned);
        let d_op = dark.attr(opacity_attr).map(str::to_owned);

        if l_color.is_none() && d_color.is_none() && l_op.is_none() && d_op.is_none() {
            return Ok(());
        }

        // Resolve gradient references `url(#...)` across passes.
        if let (Some(lc), Some(dc)) = (l_color.as_deref(), d_color.as_deref())
            && let (Some(l_id), Some(d_id)) = (extract_url_id(lc), extract_url_id(dc))
        {
            let l_canon = self
                .light_grad_remap
                .get(l_id)
                .map(String::as_str)
                .unwrap_or(l_id);
            let d_canon = self
                .dark_grad_remap
                .get(d_id)
                .map(String::as_str)
                .unwrap_or(d_id);
            if l_canon != d_canon {
                return Err(Error::DarkThemeIncompatible {
                    message: format!(
                        "gradient `{color_attr}` reference diverged (`url(#{l_canon})` vs `url(#{d_canon})`)"
                    ),
                });
            }
            light.set_attr(color_attr, Cow::Owned(format!("url(#{l_canon})")));
            if l_op.as_deref() != d_op.as_deref() {
                let eff_l_op = l_op.as_deref().unwrap_or("1");
                let eff_d_op = d_op.as_deref().unwrap_or("1");
                light.remove_attr(opacity_attr);
                dark.remove_attr(opacity_attr);
                push_decl(light_decls, opacity_attr, eff_l_op);
                push_decl(dark_decls, opacity_attr, eff_d_op);
            }
            return Ok(());
        } else if l_color
            .as_deref()
            .is_some_and(|s| extract_url_id(s).is_some())
            != d_color
                .as_deref()
                .is_some_and(|s| extract_url_id(s).is_some())
        {
            return Err(Error::DarkThemeIncompatible {
                message: format!(
                    "`{color_attr}` cannot mix gradient and non-gradient fill between light and dark themes"
                ),
            });
        }

        let eff_l_color = l_color.as_deref().unwrap_or(default_color);
        let eff_d_color = d_color.as_deref().unwrap_or(default_color);
        let eff_l_op = l_op.as_deref().unwrap_or("1");
        let eff_d_op = d_op.as_deref().unwrap_or("1");

        let color_differs = eff_l_color != eff_d_color;
        let op_differs = eff_l_op != eff_d_op;

        if color_differs || op_differs {
            light.remove_attr(color_attr);
            dark.remove_attr(color_attr);
            push_decl(light_decls, color_attr, eff_l_color);
            push_decl(dark_decls, color_attr, eff_d_color);
            if op_differs {
                light.remove_attr(opacity_attr);
                dark.remove_attr(opacity_attr);
                push_decl(light_decls, opacity_attr, eff_l_op);
                push_decl(dark_decls, opacity_attr, eff_d_op);
            }
        }

        Ok(())
    }

    fn build_stylesheet(&self) -> String {
        let mut css = String::new();
        for (idx, (light_decl, _)) in self.rules.iter().enumerate() {
            let _ = write!(css, ".c{idx}{{{light_decl}}}");
        }
        css.push_str("@media (prefers-color-scheme: dark){");
        for (idx, (_, dark_decl)) in self.rules.iter().enumerate() {
            let _ = write!(css, ".c{idx}{{{dark_decl}}}");
        }
        css.push('}');
        css
    }
}

fn push_decl(out: &mut String, prop: &str, val: &str) {
    if !out.is_empty() {
        out.push(';');
    }
    out.push_str(prop);
    out.push(':');
    out.push_str(val);
}

fn append_class(el: &mut Element<'_>, cls: &str) {
    if let Some(existing) = el.attr("class") {
        let combined = if existing.is_empty() {
            cls.to_string()
        } else {
            format!("{existing} {cls}")
        };
        el.set_attr("class", Cow::Owned(combined));
    } else {
        el.set_attr("class", Cow::Owned(cls.to_string()));
    }
}

fn extract_url_id(val: &str) -> Option<&str> {
    val.strip_prefix("url(#")?.strip_suffix(')')
}

fn is_paint_attr(name: &str, is_stop: bool, is_gradient: bool) -> bool {
    if is_stop {
        matches!(name, "stop-color" | "stop-opacity")
    } else if is_gradient {
        name == "id"
    } else {
        matches!(name, "fill" | "fill-opacity" | "stroke" | "stroke-opacity")
    }
}

fn compare_remaining_attrs(
    light: &Element<'_>,
    dark: &Element<'_>,
    is_gradient: bool,
) -> Result<()> {
    let is_stop = light.name.as_ref() == "stop";
    let mut light_rem: Vec<(&str, &str)> = light
        .attrs
        .iter()
        .filter(|(k, _)| !is_paint_attr(k.as_ref(), is_stop, is_gradient))
        .map(|(k, v)| (k.as_ref(), v.as_ref()))
        .collect();
    let mut dark_rem: Vec<(&str, &str)> = dark
        .attrs
        .iter()
        .filter(|(k, _)| !is_paint_attr(k.as_ref(), is_stop, is_gradient))
        .map(|(k, v)| (k.as_ref(), v.as_ref()))
        .collect();
    light_rem.sort_unstable();
    dark_rem.sort_unstable();
    if light_rem != dark_rem {
        return Err(Error::DarkThemeIncompatible {
            message: format!(
                "light and dark `<{}>` geometry or attributes differ",
                light.name
            ),
        });
    }
    Ok(())
}

fn gradient_signature(el: &Element<'_>) -> String {
    let mut sig = String::new();
    let mut attrs: Vec<(&str, &str)> = el
        .attrs
        .iter()
        .filter(|(k, _)| k.as_ref() != "id")
        .map(|(k, v)| (k.as_ref(), v.as_ref()))
        .collect();
    attrs.sort_unstable();
    for (k, v) in attrs {
        let _ = write!(sig, "{k}={v};");
    }
    for child in el.child_elements() {
        sig.push('|');
        let mut cattrs: Vec<(&str, &str)> = child
            .attrs
            .iter()
            .map(|(k, v)| (k.as_ref(), v.as_ref()))
            .collect();
        cattrs.sort_unstable();
        for (k, v) in cattrs {
            let _ = write!(sig, "{k}={v};");
        }
    }
    sig
}

fn inject_stylesheet<'a>(root: &mut Element<'a>, css: String) {
    if let Some(Node::Element(style_el)) = root
        .children
        .iter_mut()
        .find(|n| matches!(n, Node::Element(e) if e.name.as_ref() == "style"))
    {
        if let Some(Node::Text(existing)) = style_el.children.first_mut() {
            let mut merged = existing.as_ref().to_owned();
            if !merged.is_empty() && !css.is_empty() {
                merged.push(' ');
            }
            merged.push_str(&css);
            *existing = Cow::Owned(merged);
        } else {
            style_el.children.push(Node::Text(Cow::Owned(css)));
        }
        return;
    }

    let style_node = Node::Element(Element {
        name: Cow::Borrowed("style"),
        attrs: Vec::new(),
        children: vec![Node::Text(Cow::Owned(css))],
    });
    // Preserve leading `<title>` / `<desc>` if present.
    let insert_pos = root
        .children
        .iter()
        .take_while(
            |n| matches!(n, Node::Element(e) if matches!(e.name.as_ref(), "title" | "desc")),
        )
        .count();
    root.children.insert(insert_pos, style_node);
}

/// Ensures there are no duplicate gradient `id`s if any custom structure bypassed
/// single-child `<defs>` pruning.
#[allow(dead_code)]
fn has_duplicate_grad_ids(root: &Element<'_>) -> bool {
    fn visit(el: &Element<'_>, seen: &mut HashSet<String>) -> bool {
        if el.name.as_ref() == "linearGradient"
            && let Some(id) = el.attr("id")
            && !seen.insert(id.to_string())
        {
            return true;
        }
        el.child_elements().any(|child| visit(child, seen))
    }
    visit(root, &mut HashSet::new())
}

/// Merges matched light-pass and dark-pass canvases directly via their
/// structured SVG element trees using `@media (prefers-color-scheme: dark)` CSS
/// classes, avoiding intermediate full-document XML string parsing.
pub(crate) fn merge_adaptive_canvases(
    light: &Canvas,
    dark: &Canvas,
    compact: bool,
) -> Result<String> {
    let mut light_root = light.to_element_tree_with_style(None)?;
    let mut dark_root = dark.to_element_tree_with_style(None)?;

    let mut merger = Merger::default();
    let _ = merger.merge_element(&mut light_root, &mut dark_root)?;
    let css = merger.build_stylesheet();
    inject_stylesheet(&mut light_root, css);
    if compact {
        compact::compact_element_tree(&mut light_root);
    } else if light.sub_canvases.iter().any(|c| c.compact) {
        let mut child_idx = 0usize;
        for node in &mut light_root.children {
            if let Node::Element(el) = node
                && el.name.as_ref() == "svg"
            {
                if light.sub_canvases.get(child_idx).is_some_and(|c| c.compact) {
                    compact::compact_element_tree(el);
                }
                child_idx += 1;
            }
        }
    }

    let mut out = String::with_capacity(2048);
    compact::serialize(&light_root, &mut out);
    Ok(out)
}
