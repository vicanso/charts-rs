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

//! Adapters that translate data-oriented Mermaid diagrams (`pie`, `gantt`,
//! `sankey-beta`, `xychart-beta`, `radar-beta`, `treemap-beta`, `timeline`)
//! into existing `charts-rs` chart types.

pub(crate) mod gantt;
pub(crate) mod pie;
pub(crate) mod radar;
pub(crate) mod sankey;
pub(crate) mod timeline;
pub(crate) mod treemap;
pub(crate) mod xychart;

use super::super::base::ChartBase;
use super::super::color::ensure_readable_text;
use super::super::common::YAxisConfig;
use super::super::diagram::chrome::{DEFAULT_DARK_BACKDROP, resolve_bg_polarity};
use super::super::theme::{THEME_DARK, THEME_LIGHT, get_theme};
use super::MermaidChart;

/// Copies `MermaidChart`'s shared options (size, position, margins, font,
/// background override, title, sub-title, overlay texts, `compact`,
/// `tooltip` and `animation`) onto a target chart's [`ChartBase`].
pub(crate) fn apply_base_options(
    src: &MermaidChart,
    dst: &mut ChartBase,
    y_axis_configs: &mut [YAxisConfig],
    parsed_title: Option<&str>,
    default_width: f32,
    default_height: f32,
) {
    dst.width = if src.base.width > 0.0 {
        src.base.width
    } else {
        default_width
    };
    dst.height = if src.base.height > 0.0 {
        src.base.height
    } else {
        default_height
    };
    dst.x = src.base.x;
    dst.y = src.base.y;
    dst.margin = src.base.margin;
    dst.compact = src.base.compact;
    dst.text_as_paths = src.base.text_as_paths;
    dst.copy_frame_modifiers_from(&src.base);
    if src.base.tooltip.show {
        dst.tooltip.show = true;
        dst.tooltip.title_only = true;
    }

    let dst_theme = dst.frame.active_theme();
    dst.font_family = src.resolved_font_family(&dst_theme);
    if src.has_custom_background() {
        dst.background_color = src.base.background_color;
    }

    let orig_theme = src.frame.init_theme();
    let title_untouched = src.base.title.font.color.is_transparent()
        || src.base.title.font.color == orig_theme.title.font.color;
    let sub_untouched = src.base.sub_title.font.color.is_transparent()
        || src.base.sub_title.font.color == orig_theme.sub_title.font.color;

    let dst_title_color = dst.title.font.color;
    let dst_sub_title_color = dst.sub_title.font.color;
    if !src.base.title.text.is_empty() {
        dst.title = src.base.title.clone();
        if title_untouched {
            dst.title.font.color = dst_title_color;
        }
    } else if let Some(t) = parsed_title
        && !t.is_empty()
    {
        dst.title.text = t.to_string();
        if src.base.title.font.size > 0.0 {
            dst.title.font = src.base.title.font.clone();
            if title_untouched {
                dst.title.font.color = dst_title_color;
            }
        }
    }

    if !src.base.sub_title.text.is_empty() {
        dst.sub_title = src.base.sub_title.clone();
        if sub_untouched {
            dst.sub_title.font.color = dst_sub_title_color;
        }
    }
    if src.base.width <= 0.0 {
        let eff_title = (!dst.title.text.is_empty()).then_some(dst.title.text.as_str());
        let font_family = if dst.font_family.is_empty() {
            super::super::font::DEFAULT_FONT_FAMILY
        } else {
            dst.font_family.as_str()
        };
        let min_header_w = super::super::diagram::chrome::compute_header_min_width(
            font_family,
            &dst.title,
            eff_title,
            &dst.sub_title,
            dst.title.font.size,
            dst.sub_title.font.size,
        );
        if min_header_w > 0.0 {
            dst.width = dst
                .width
                .max(min_header_w + dst.margin.left + dst.margin.right);
        }
    }
    if !src.base.texts.is_empty() {
        dst.texts = src.base.texts.clone();
    }

    let has_theme_var_bg = !src.has_custom_background()
        && !src.effective_theme_variables.is_empty()
        && src.theme_var_color("background").is_some();
    if has_theme_var_bg && let Some(bg) = src.theme_var_color("background") {
        dst.background_color = bg;
    }

    let bg_overridden = src.has_custom_background() || has_theme_var_bg;
    let (opaque_bg, bg_is_light) = resolve_bg_polarity(
        &dst_theme,
        dst.background_color,
        bg_overridden,
        DEFAULT_DARK_BACKDROP,
    );
    let polarity_flipped = !dst.background_color.is_transparent() && bg_is_light != dst.is_light;
    if polarity_flipped {
        let polar_theme = get_theme(if bg_is_light { THEME_LIGHT } else { THEME_DARK });
        dst.is_light = bg_is_light;
        if title_untouched {
            dst.title.font.color = polar_theme.title.font.color;
        }
        if sub_untouched {
            dst.sub_title.font.color = polar_theme.sub_title.font.color;
        }
        dst.legend.font.color = polar_theme.legend.font.color;
        dst.x_axis.font.color = polar_theme.x_axis.font.color;
        for ax in y_axis_configs.iter_mut() {
            ax.font.color = polar_theme.y_axis.font.color;
        }
        dst.series.label.font.color = polar_theme.series.label.font.color;
        dst.x_axis.stroke_color = polar_theme.x_axis.stroke_color;
        dst.grid.stroke_color = polar_theme.grid.stroke_color;
    }

    if !src.effective_theme_variables.is_empty() || polarity_flipped || bg_overridden {
        let explicit_text = (!src.effective_theme_variables.is_empty())
            .then(|| {
                src.theme_var_color("textColor")
                    .or_else(|| src.theme_var_color("signalTextColor"))
            })
            .flatten();
        if let Some(tc) = explicit_text {
            if title_untouched {
                dst.title.font.color = tc;
            }
            if sub_untouched {
                dst.sub_title.font.color = tc;
            }
            dst.legend.font.color = tc;
            dst.x_axis.font.color = tc;
            dst.series.label.font.color = tc;
            for ax in y_axis_configs.iter_mut() {
                ax.font.color = tc;
            }
        } else if !dst.background_color.is_transparent() {
            if title_untouched {
                dst.title.font.color = ensure_readable_text(opaque_bg, dst.title.font.color);
            }
            if sub_untouched {
                dst.sub_title.font.color =
                    ensure_readable_text(opaque_bg, dst.sub_title.font.color);
            }
            dst.legend.font.color = ensure_readable_text(opaque_bg, dst.legend.font.color);
            dst.x_axis.font.color = ensure_readable_text(opaque_bg, dst.x_axis.font.color);
            dst.series.label.font.color =
                ensure_readable_text(opaque_bg, dst.series.label.font.color);
            for ax in y_axis_configs.iter_mut() {
                ax.font.color = ensure_readable_text(opaque_bg, ax.font.color);
            }
        }
        if !src.effective_theme_variables.is_empty() {
            if let Some(title_c) = src.theme_var_color("titleColor")
                && title_untouched
            {
                dst.title.font.color = title_c;
            }
            if let Some(lc) = src
                .theme_var_color("lineColor")
                .or_else(|| src.theme_var_color("signalColor"))
            {
                dst.x_axis.stroke_color = lc;
                dst.grid.stroke_color = lc.with_alpha(96);
            }

            let mut custom_colors: Vec<_> = (0..12)
                .filter_map(|i| src.theme_var_color(&format!("cScale{i}")))
                .collect();
            if custom_colors.is_empty() {
                custom_colors = ["primaryColor", "secondaryColor", "tertiaryColor"]
                    .into_iter()
                    .filter_map(|k| src.theme_var_color(k))
                    .collect();
            }
            if !custom_colors.is_empty() {
                for c in &dst.series.colors {
                    if !custom_colors.contains(c) {
                        custom_colors.push(*c);
                    }
                }
                dst.series.colors = custom_colors;
            }
        }
    }
}
