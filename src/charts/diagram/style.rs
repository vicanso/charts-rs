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

//! Theme-derived diagram palette and inline CSS style (`style` / `classDef` /
//! `linkStyle`) resolution.

#[cfg(feature = "mermaid")]
use std::collections::BTreeMap;
#[cfg(any(feature = "mermaid", feature = "plantuml", feature = "dbml"))]
use std::collections::HashMap;

#[cfg(any(
    feature = "mermaid",
    feature = "plantuml",
    feature = "dbml",
    feature = "d2"
))]
pub(crate) use super::super::color::ensure_readable_text;
#[cfg(feature = "mermaid")]
pub(crate) use super::super::color::parse_css_color;
pub(crate) use super::super::color::{Color, mix_color};
use super::super::theme::Theme;
#[cfg(any(feature = "mermaid", feature = "plantuml"))]
use super::chrome::PolarityDefaults;
use super::chrome::ThemePolarity;

/// Shared visual constants for the native diagram engines (flat, thin-stroke
/// style). Inline `style` / `classDef` overrides still take precedence.
#[cfg(any(
    feature = "mermaid",
    feature = "dbml",
    feature = "plantuml",
    feature = "d2"
))]
pub(crate) const NODE_STROKE_WIDTH: f32 = 1.0;
#[cfg(any(
    feature = "mermaid",
    feature = "dbml",
    feature = "plantuml",
    feature = "d2"
))]
pub(crate) const EDGE_STROKE_WIDTH: f32 = 1.25;
#[cfg(any(feature = "mermaid", feature = "plantuml"))]
pub(crate) const EDGE_THICK_STROKE_WIDTH: f32 = 2.2;
#[cfg(any(feature = "mermaid", feature = "plantuml"))]
pub(crate) const NODE_RADIUS: f32 = 6.0;
#[cfg(any(feature = "mermaid", feature = "plantuml", feature = "d2"))]
pub(crate) const SUBGRAPH_RADIUS: f32 = 8.0;
#[cfg(any(feature = "mermaid", feature = "plantuml", feature = "d2"))]
pub(crate) const SUBGRAPH_STROKE_WIDTH: f32 = 1.0;

/// Whether nodes are tinted with the theme accent (otherwise neutral fg mix).
#[cfg(any(
    feature = "mermaid",
    feature = "dbml",
    feature = "plantuml",
    feature = "d2"
))]
const USE_ACCENT_NODES: bool = true;

/// Harmonious colors derived from a `charts-rs` [`Theme`].
///
/// Built from a two-color foundation: every UI color is a ratio mix between
/// the opaque background (`bg`) and the foreground text color (`fg`), with an
/// optional accent tint used only for node fills / strokes.
#[derive(Clone, Debug)]
pub(crate) struct DiagramPalette {
    pub(crate) is_light: bool,
    pub(crate) bg: Color,
    pub(crate) opaque_bg: Color,
    #[cfg(any(
        feature = "mermaid",
        feature = "plantuml",
        feature = "c4",
        feature = "d2"
    ))]
    pub(crate) fg: Color,
    #[cfg(any(
        feature = "mermaid",
        feature = "dbml",
        feature = "plantuml",
        feature = "d2"
    ))]
    pub(crate) node_fill: Color,
    #[cfg(any(
        feature = "mermaid",
        feature = "dbml",
        feature = "plantuml",
        feature = "d2"
    ))]
    pub(crate) node_stroke: Color,
    pub(crate) edge_stroke: Color,
    pub(crate) text_color: Color,
    #[cfg(any(
        feature = "mermaid",
        feature = "dbml",
        feature = "plantuml",
        feature = "d2"
    ))]
    pub(crate) node_text_color: Color,
    #[cfg(any(
        feature = "mermaid",
        feature = "dbml",
        feature = "plantuml",
        feature = "d2"
    ))]
    pub(crate) muted_text: Color,
    pub(crate) edge_label_bg: Color,
    pub(crate) edge_label_stroke: Color,
    #[cfg(any(
        feature = "mermaid",
        feature = "dbml",
        feature = "plantuml",
        feature = "d2"
    ))]
    pub(crate) header_fill: Color,
    #[cfg(any(
        feature = "mermaid",
        feature = "plantuml",
        feature = "c4",
        feature = "d2"
    ))]
    pub(crate) subgraph_stroke: Color,
    #[cfg(any(feature = "mermaid", feature = "dbml", feature = "plantuml"))]
    pub(crate) note_fill: Color,
    #[cfg(any(feature = "mermaid", feature = "dbml", feature = "plantuml"))]
    pub(crate) note_stroke: Color,
    #[cfg(any(feature = "mermaid", feature = "dbml", feature = "plantuml"))]
    pub(crate) note_text_color: Color,
    #[cfg(any(feature = "mermaid", feature = "plantuml"))]
    pub(crate) activation_fill: Color,
    #[cfg(any(feature = "mermaid", feature = "plantuml"))]
    pub(crate) secondary_fill: Color,
    #[cfg(any(feature = "mermaid", feature = "plantuml"))]
    pub(crate) tertiary_fill: Color,
    #[cfg(any(feature = "mermaid", feature = "plantuml"))]
    pub(crate) subgraph_fill_override: Option<Color>,
    #[cfg(any(
        feature = "mermaid",
        feature = "dbml",
        feature = "plantuml",
        feature = "d2"
    ))]
    pub(crate) accent: Color,
    #[cfg(feature = "mermaid")]
    pub(crate) has_primary_override: bool,
    #[cfg(any(feature = "mermaid", feature = "plantuml"))]
    pub(crate) actor_line_color: Option<Color>,
    #[cfg(any(feature = "mermaid", feature = "plantuml"))]
    pub(crate) activation_bkg_color: Option<Color>,
    #[cfg(any(feature = "mermaid", feature = "plantuml"))]
    pub(crate) activation_border_color: Option<Color>,
    #[cfg(any(feature = "mermaid", feature = "plantuml"))]
    pub(crate) actor_bkg_color: Option<Color>,
    #[cfg(any(feature = "mermaid", feature = "plantuml"))]
    pub(crate) actor_border_color: Option<Color>,
    #[cfg(any(feature = "mermaid", feature = "plantuml"))]
    pub(crate) actor_text_color: Option<Color>,
}

#[cfg(feature = "mermaid")]
pub(crate) fn lookup_theme_var<'a>(
    vars: &'a BTreeMap<String, String>,
    key: &str,
) -> Option<&'a str> {
    vars.get(key).map(String::as_str).or_else(|| {
        vars.iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.as_str())
    })
}

#[cfg(feature = "mermaid")]
pub(crate) fn lookup_theme_color(vars: &BTreeMap<String, String>, key: &str) -> Option<Color> {
    lookup_theme_var(vars, key).and_then(parse_css_color)
}

impl DiagramPalette {
    pub(crate) fn from_polarity(_theme: &Theme, polarity: ThemePolarity) -> Self {
        let is_light = polarity.is_light;
        let bg = polarity.bg;
        let opaque_bg = polarity.opaque_bg;
        let fg = polarity.fg;
        let ui_fg = if !is_light {
            let fg_luma = 0.299 * fg.r as f32 + 0.587 * fg.g as f32 + 0.114 * fg.b as f32;
            if fg_luma < 190.0 {
                mix_color(fg, (235, 238, 245).into(), 0.45)
            } else {
                fg
            }
        } else {
            fg
        };
        let m = |t: f32| mix_color(opaque_bg, fg, t);
        let mui = |t: f32| mix_color(opaque_bg, ui_fg, t);

        #[cfg(not(any(
            feature = "mermaid",
            feature = "dbml",
            feature = "plantuml",
            feature = "d2"
        )))]
        let _ = polarity.accent;

        let edge_stroke = mui(0.55);
        let edge_label_stroke = if is_light { m(0.12) } else { m(0.18) };
        #[cfg(any(
            feature = "mermaid",
            feature = "plantuml",
            feature = "c4",
            feature = "d2"
        ))]
        let subgraph_stroke = if is_light { mui(0.18) } else { mui(0.22) };

        #[cfg(any(
            feature = "mermaid",
            feature = "dbml",
            feature = "plantuml",
            feature = "d2"
        ))]
        let (accent, node_fill, node_stroke, muted_text, header_fill) = {
            let accent = polarity.accent;
            let (node_fill, node_stroke) = if USE_ACCENT_NODES {
                if is_light {
                    (
                        mix_color(opaque_bg, accent, 0.08),
                        mix_color(mix_color(opaque_bg, accent, 0.62), fg, 0.12),
                    )
                } else {
                    (
                        mix_color(opaque_bg, accent, 0.16),
                        mix_color(mix_color(opaque_bg, accent, 0.70), fg, 0.15),
                    )
                }
            } else if is_light {
                (m(0.04), m(0.38))
            } else {
                (m(0.07), m(0.40))
            };
            let muted_text = if is_light { mui(0.60) } else { mui(0.62) };
            let header_fill = if USE_ACCENT_NODES {
                if is_light {
                    mix_color(opaque_bg, accent, 0.14)
                } else {
                    mix_color(opaque_bg, accent, 0.26)
                }
            } else if is_light {
                m(0.07)
            } else {
                m(0.11)
            };
            (accent, node_fill, node_stroke, muted_text, header_fill)
        };

        #[cfg(any(feature = "mermaid", feature = "dbml", feature = "plantuml"))]
        let (note_fill, note_stroke) = {
            let note_base: Color = (250, 204, 21).into();
            let note_fill = if is_light {
                mix_color(opaque_bg, note_base, 0.14)
            } else {
                mix_color(opaque_bg, (180, 140, 30).into(), 0.20)
            };
            let note_stroke = mix_color(mix_color(opaque_bg, (202, 138, 4).into(), 0.70), fg, 0.10);
            (note_fill, note_stroke)
        };

        #[cfg(any(feature = "mermaid", feature = "plantuml"))]
        let (activation_fill, secondary_fill, tertiary_fill) = (
            if is_light {
                mix_color(opaque_bg, accent, 0.18)
            } else {
                mix_color(opaque_bg, accent, 0.28)
            },
            if is_light {
                mix_color(opaque_bg, accent, 0.14)
            } else {
                mix_color(opaque_bg, accent, 0.22)
            },
            if is_light { m(0.04) } else { m(0.07) },
        );

        Self {
            is_light,
            bg,
            opaque_bg,
            #[cfg(any(
                feature = "mermaid",
                feature = "plantuml",
                feature = "c4",
                feature = "d2"
            ))]
            fg,
            #[cfg(any(
                feature = "mermaid",
                feature = "dbml",
                feature = "plantuml",
                feature = "d2"
            ))]
            node_fill,
            #[cfg(any(
                feature = "mermaid",
                feature = "dbml",
                feature = "plantuml",
                feature = "d2"
            ))]
            node_stroke,
            edge_stroke,
            text_color: fg,
            #[cfg(any(
                feature = "mermaid",
                feature = "dbml",
                feature = "plantuml",
                feature = "d2"
            ))]
            node_text_color: fg,
            #[cfg(any(
                feature = "mermaid",
                feature = "dbml",
                feature = "plantuml",
                feature = "d2"
            ))]
            muted_text,
            edge_label_bg: opaque_bg,
            edge_label_stroke,
            #[cfg(any(
                feature = "mermaid",
                feature = "dbml",
                feature = "plantuml",
                feature = "d2"
            ))]
            header_fill,
            #[cfg(any(
                feature = "mermaid",
                feature = "plantuml",
                feature = "c4",
                feature = "d2"
            ))]
            subgraph_stroke,
            #[cfg(any(feature = "mermaid", feature = "dbml", feature = "plantuml"))]
            note_fill,
            #[cfg(any(feature = "mermaid", feature = "dbml", feature = "plantuml"))]
            note_stroke,
            #[cfg(any(feature = "mermaid", feature = "dbml", feature = "plantuml"))]
            note_text_color: fg,
            #[cfg(any(feature = "mermaid", feature = "plantuml"))]
            activation_fill,
            #[cfg(any(feature = "mermaid", feature = "plantuml"))]
            secondary_fill,
            #[cfg(any(feature = "mermaid", feature = "plantuml"))]
            tertiary_fill,
            #[cfg(any(feature = "mermaid", feature = "plantuml"))]
            subgraph_fill_override: None,
            #[cfg(any(
                feature = "mermaid",
                feature = "dbml",
                feature = "plantuml",
                feature = "d2"
            ))]
            accent,
            #[cfg(feature = "mermaid")]
            has_primary_override: false,
            #[cfg(any(feature = "mermaid", feature = "plantuml"))]
            actor_line_color: None,
            #[cfg(any(feature = "mermaid", feature = "plantuml"))]
            activation_bkg_color: None,
            #[cfg(any(feature = "mermaid", feature = "plantuml"))]
            activation_border_color: None,
            #[cfg(any(feature = "mermaid", feature = "plantuml"))]
            actor_bkg_color: None,
            #[cfg(any(feature = "mermaid", feature = "plantuml"))]
            actor_border_color: None,
            #[cfg(any(feature = "mermaid", feature = "plantuml"))]
            actor_text_color: None,
        }
    }

    #[cfg(any(feature = "mermaid", feature = "plantuml"))]
    pub(crate) fn from_theme(theme: &Theme, bg_override: Option<Color>) -> Self {
        let polarity =
            ThemePolarity::resolve_with(theme, bg_override, None, PolarityDefaults::ENGINE);
        Self::from_polarity(theme, polarity)
    }

    #[cfg(feature = "mermaid")]
    pub(crate) fn apply_theme_variables(
        &mut self,
        vars: &BTreeMap<String, String>,
        theme_is_base: bool,
        keep_explicit_bg: bool,
    ) {
        if vars.is_empty() {
            return;
        }
        let old_is_light = self.is_light;
        if let Some(dm) = lookup_theme_var(vars, "darkMode") {
            let trimmed = dm.trim();
            if trimmed.eq_ignore_ascii_case("true") {
                self.is_light = false;
            } else if trimmed.eq_ignore_ascii_case("false") {
                self.is_light = true;
            }
        }
        let mut bg_changed = false;
        if !keep_explicit_bg && let Some(bg) = lookup_theme_color(vars, "background") {
            self.bg = bg;
            if !bg.is_transparent() {
                let opaque = if bg.a < 255 {
                    super::super::color::composite_over(self.opaque_bg, bg)
                } else {
                    bg.with_alpha(255)
                };
                self.opaque_bg = opaque;
                self.is_light = opaque.is_light();
                self.edge_label_bg = opaque;
                bg_changed = true;
            }
        }

        let explicit_text = lookup_theme_color(vars, "textColor")
            .or_else(|| lookup_theme_color(vars, "signalTextColor"));
        if let Some(tc) = explicit_text {
            self.fg = tc;
            self.text_color = tc;
            self.node_text_color = tc;
            self.note_text_color = tc;
            self.muted_text = mix_color(self.opaque_bg, tc, 0.65);
        } else if self.is_light != old_is_light || bg_changed {
            let base_fg: Color = if self.is_light != old_is_light {
                if self.is_light {
                    (32, 37, 46).into()
                } else {
                    (235, 240, 248).into()
                }
            } else {
                self.fg
            };
            let fg = ensure_readable_text(self.opaque_bg, base_fg);
            if self.is_light != old_is_light || fg != self.fg {
                self.fg = fg;
                self.text_color = fg;
                self.node_text_color = fg;
                self.note_text_color = fg;
                self.muted_text = if self.is_light {
                    mix_color(self.opaque_bg, fg, 0.60)
                } else {
                    mix_color(self.opaque_bg, fg, 0.62)
                };
                self.edge_stroke = mix_color(self.opaque_bg, fg, 0.55);
                self.subgraph_stroke = if self.is_light {
                    mix_color(self.opaque_bg, fg, 0.18)
                } else {
                    mix_color(self.opaque_bg, fg, 0.22)
                };
                self.edge_label_stroke = if self.is_light {
                    mix_color(self.opaque_bg, fg, 0.12)
                } else {
                    mix_color(self.opaque_bg, fg, 0.18)
                };
            }
        }

        let primary = lookup_theme_color(vars, "primaryColor")
            .or_else(|| lookup_theme_color(vars, "mainBkg"));
        let explicit_border = lookup_theme_color(vars, "primaryBorderColor")
            .or_else(|| lookup_theme_color(vars, "nodeBorder"));

        if let Some(p) = primary {
            self.has_primary_override = true;
            self.node_fill = p;
            self.accent = p;
            if theme_is_base || explicit_border.is_none() {
                self.node_stroke = if self.is_light {
                    mix_color(p, (20, 24, 31).into(), 0.28)
                } else {
                    mix_color(p, (240, 244, 250).into(), 0.28)
                };
            }
            self.header_fill = mix_color(self.opaque_bg, p, 0.22);
            self.activation_fill = mix_color(self.opaque_bg, p, 0.24);
            self.subgraph_fill_override = Some(mix_color(self.opaque_bg, p, 0.10));
            self.subgraph_stroke = mix_color(self.opaque_bg, self.node_stroke, 0.55);
        }

        if let Some(sc) = lookup_theme_color(vars, "secondaryColor") {
            self.secondary_fill = sc;
        }
        if let Some(tc) = lookup_theme_color(vars, "tertiaryColor") {
            self.tertiary_fill = tc;
            if theme_is_base && primary.is_some() {
                self.subgraph_fill_override = Some(tc);
            }
        }
        if let Some(border) = explicit_border {
            self.node_stroke = border;
        }
        if let Some(line) = lookup_theme_color(vars, "lineColor")
            .or_else(|| lookup_theme_color(vars, "signalColor"))
        {
            self.edge_stroke = line;
        }
        if let Some(cb) = lookup_theme_color(vars, "clusterBkg") {
            self.subgraph_fill_override = Some(cb);
        }
        if let Some(cb_border) = lookup_theme_color(vars, "clusterBorder") {
            self.subgraph_stroke = cb_border;
        }
        if let Some(elb) = lookup_theme_color(vars, "edgeLabelBackground") {
            self.edge_label_bg = elb;
        }
        let explicit_nb = lookup_theme_color(vars, "noteBkgColor");
        if let Some(nb) = explicit_nb {
            self.note_fill = nb;
        }
        if let Some(nb_border) = lookup_theme_color(vars, "noteBorderColor") {
            self.note_stroke = nb_border;
        }
        let explicit_note_text = lookup_theme_color(vars, "noteTextColor");
        if let Some(ntc) = explicit_note_text {
            self.note_text_color = ntc;
        } else if explicit_nb.is_some() {
            self.note_text_color = ensure_readable_text(self.note_fill, self.note_text_color);
        }
        if let Some(ptc) = lookup_theme_color(vars, "primaryTextColor") {
            self.node_text_color = ptc;
        } else if primary.is_some() {
            self.node_text_color = ensure_readable_text(self.node_fill, self.node_text_color);
        }

        self.actor_line_color = lookup_theme_color(vars, "actorLineColor");
        self.activation_bkg_color = lookup_theme_color(vars, "activationBkgColor");
        self.activation_border_color = lookup_theme_color(vars, "activationBorderColor");
        self.actor_bkg_color = lookup_theme_color(vars, "actorBkg");
        self.actor_border_color = lookup_theme_color(vars, "actorBorder");
        self.actor_text_color = lookup_theme_color(vars, "actorTextColor");
    }
}

#[cfg(any(
    feature = "mermaid",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
impl DiagramPalette {
    pub(crate) fn subgraph_fill(&self, depth: usize) -> Color {
        let d = depth.min(4) as f32;
        #[cfg(any(feature = "mermaid", feature = "plantuml"))]
        if let Some(base) = self.subgraph_fill_override {
            return if depth == 0 {
                base
            } else {
                mix_color(base, self.fg, 0.02 * d)
            };
        }
        if self.is_light {
            mix_color(self.opaque_bg, self.fg, 0.02 + 0.015 * d)
        } else {
            mix_color(self.opaque_bg, self.fg, 0.03 + 0.02 * d)
        }
    }

    #[cfg(any(feature = "mermaid", feature = "plantuml"))]
    pub(crate) fn box_fill(&self) -> Color {
        if self.is_light {
            mix_color(self.opaque_bg, self.fg, 0.035)
        } else {
            mix_color(self.opaque_bg, self.fg, 0.05)
        }
    }

    #[cfg(any(feature = "mermaid", feature = "plantuml"))]
    pub(crate) fn has_subgraph_fill_override(&self) -> bool {
        self.subgraph_fill_override.is_some()
    }
}

#[cfg(any(
    feature = "mermaid",
    feature = "plantuml",
    feature = "dbml",
    feature = "d2"
))]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct StyleProps {
    pub(crate) fill: Option<Color>,
    pub(crate) stroke: Option<Color>,
    pub(crate) stroke_width: Option<f32>,
    pub(crate) stroke_dasharray: Option<String>,
    pub(crate) color: Option<Color>,
}

#[cfg(any(feature = "mermaid", feature = "plantuml", feature = "dbml"))]
impl StyleProps {
    pub(crate) fn merge_from(&mut self, other: &StyleProps) {
        if other.fill.is_some() {
            self.fill = other.fill;
        }
        if other.stroke.is_some() {
            self.stroke = other.stroke;
        }
        if other.stroke_width.is_some() {
            self.stroke_width = other.stroke_width;
        }
        if other.stroke_dasharray.is_some() {
            self.stroke_dasharray = other.stroke_dasharray.clone();
        }
        if other.color.is_some() {
            self.color = other.color;
        }
    }
}

#[cfg(feature = "mermaid")]
pub(crate) fn parse_style_props(raw: &str) -> StyleProps {
    let mut props = StyleProps::default();
    let mut decls = Vec::new();
    let mut start = 0;
    let mut paren_depth = 0usize;
    for (i, ch) in raw.char_indices() {
        match ch {
            '(' => paren_depth += 1,
            ')' => paren_depth = paren_depth.saturating_sub(1),
            ',' | ';' if paren_depth == 0 => {
                decls.push(&raw[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    decls.push(&raw[start..]);

    for decl in decls {
        let Some((key, val)) = decl.split_once(':') else {
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        let val = val.trim();
        match key.as_str() {
            "fill" => {
                if let Some(c) = parse_css_color(val) {
                    props.fill = Some(c);
                }
            }
            "stroke" => {
                if let Some(c) = parse_css_color(val) {
                    props.stroke = Some(c);
                }
            }
            "color" => {
                if let Some(c) = parse_css_color(val) {
                    props.color = Some(c);
                }
            }
            "stroke-width" => {
                let num = val.strip_suffix("px").unwrap_or(val).trim();
                if let Ok(w) = num.parse::<f32>()
                    && w.is_finite()
                    && w >= 0.0
                {
                    props.stroke_width = Some(w);
                }
            }
            "stroke-dasharray" if !val.is_empty() => {
                let normalized: Vec<&str> = val.split_whitespace().collect();
                props.stroke_dasharray = Some(normalized.join(","));
            }
            _ => {}
        }
    }
    props
}

/// Strips matching double or single surrounding quotes and unescapes `\"`.
#[cfg(any(feature = "mermaid", feature = "dbml"))]
pub(crate) fn unquote_text(raw: &str) -> String {
    let t = raw.trim();
    if t.len() >= 2
        && ((t.starts_with('"') && t.ends_with('"')) || (t.starts_with('\'') && t.ends_with('\'')))
    {
        t[1..t.len() - 1].replace("\\\"", "\"")
    } else {
        t.to_string()
    }
}

/// Splits optional inline `:::cls1,cls2` class suffix from an identifier token.
#[cfg(any(feature = "mermaid", feature = "dbml"))]
pub(crate) fn split_inline_classes(token: &str) -> (&str, Vec<String>) {
    if let Some((head, cls)) = token.split_once(":::") {
        let classes = cls
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        (head.trim(), classes)
    } else {
        (token.trim(), Vec::new())
    }
}

#[cfg(any(feature = "mermaid", feature = "plantuml", feature = "dbml"))]
pub(crate) fn resolve_style(
    classes: &[String],
    inline: &StyleProps,
    defs: &HashMap<String, StyleProps>,
) -> StyleProps {
    let mut out = StyleProps::default();
    for cls in classes {
        if let Some(def) = defs.get(cls) {
            out.merge_from(def);
        }
    }
    out.merge_from(inline);
    out
}

#[cfg(all(test, feature = "mermaid"))]
mod tests {
    use super::*;

    #[test]
    fn parses_inline_css_properties() {
        let p = parse_style_props(
            "fill:#f9f,stroke:rgb(51, 51, 51),stroke-width:3px,stroke-dasharray: 5 5,color:navy,unknown:1",
        );
        assert_eq!(Some((255, 153, 255, 255).into()), p.fill);
        assert_eq!(Some((51, 51, 51, 255).into()), p.stroke);
        assert_eq!(Some(3.0), p.stroke_width);
        assert_eq!(Some("5,5".to_string()), p.stroke_dasharray);
        assert_eq!(Some((0, 0, 128, 255).into()), p.color);
    }
}
