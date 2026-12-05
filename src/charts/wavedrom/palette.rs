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

//! Theme-derived color palette for WaveDrom timing and bitfield diagrams.

use super::super::color::{Color, contrast_ratio, ensure_readable_text, mix_color};
use super::super::theme::Theme;
use super::parser::{BitfieldColor, WaveSkin};

#[derive(Clone, Debug)]
pub(crate) struct WaveDromPalette {
    pub(crate) bg: Color,
    pub(crate) opaque_bg: Color,
    pub(crate) fg: Color,
    pub(crate) muted_text: Color,
    pub(crate) wave_stroke: Color,
    pub(crate) signal_name_color: Color,
    pub(crate) grid_stroke: Color,
    pub(crate) group_stroke: Color,
    pub(crate) edge_stroke: Color,
    pub(crate) edge_label_bg: Color,
    pub(crate) edge_label_color: Color,
    pub(crate) x_fill: Color,
    pub(crate) x_hatch_stroke: Color,
    pub(crate) data_neutral_fill: Color,
    pub(crate) data_palette: [Color; 9],
}

impl WaveDromPalette {
    pub(crate) fn from_theme(theme: &Theme, bg_override: Option<Color>, skin: WaveSkin) -> Self {
        let mut bg = bg_override.unwrap_or(theme.background_color);
        let mut is_light = if bg.is_transparent() {
            theme.is_light
        } else {
            bg.is_light()
        };

        if skin == WaveSkin::Dark && bg_override.is_none() && is_light {
            bg = (24, 24, 28).into();
            is_light = false;
        }

        let opaque_bg = if bg.is_transparent() {
            if is_light {
                Color::white()
            } else {
                (24, 24, 28).into()
            }
        } else {
            bg.with_alpha(255)
        };

        let accent = theme
            .series
            .colors
            .iter()
            .copied()
            .find(|c| !c.is_transparent() && !c.is_zero())
            .unwrap_or((59, 130, 246).into())
            .with_alpha(255);

        let preferred_fg = if theme.is_light == is_light
            && !theme.title.font.color.is_zero()
            && !theme.title.font.color.is_transparent()
        {
            theme.title.font.color.with_alpha(255)
        } else if is_light {
            (31, 35, 40).into()
        } else {
            (232, 236, 244).into()
        };
        let fg = ensure_readable_text(opaque_bg, preferred_fg);
        let muted_text = mix_color(opaque_bg, fg, if is_light { 0.58 } else { 0.62 });

        let lowkey = skin == WaveSkin::Lowkey;
        let wave_stroke = if lowkey {
            fg
        } else if is_light {
            mix_color(fg, (15, 23, 42).into(), 0.25)
        } else {
            mix_color(fg, (241, 245, 249).into(), 0.30)
        };

        let signal_name_color = if lowkey {
            fg
        } else {
            let candidate = mix_color(accent, fg, if is_light { 0.35 } else { 0.45 });
            if contrast_ratio(opaque_bg, candidate) >= 4.0 {
                candidate
            } else {
                ensure_readable_text(opaque_bg, candidate)
            }
        };

        let grid_stroke = mix_color(opaque_bg, fg, if is_light { 0.16 } else { 0.20 });
        let group_stroke = mix_color(opaque_bg, fg, if is_light { 0.46 } else { 0.50 });

        let edge_raw = if lowkey {
            mix_color(opaque_bg, fg, 0.72)
        } else {
            let secondary = theme
                .series
                .colors
                .get(1)
                .copied()
                .filter(|c| !c.is_transparent() && !c.is_zero())
                .unwrap_or((37, 99, 235).into())
                .with_alpha(255);
            mix_color(secondary, fg, if is_light { 0.12 } else { 0.28 })
        };
        let edge_stroke = if contrast_ratio(opaque_bg, edge_raw) >= 3.2 {
            edge_raw
        } else {
            fg
        };
        let edge_label_bg = opaque_bg;
        let edge_label_color = ensure_readable_text(edge_label_bg, edge_stroke);

        let x_fill = mix_color(opaque_bg, fg, if is_light { 0.08 } else { 0.12 });
        let x_hatch_stroke = mix_color(opaque_bg, fg, if is_light { 0.32 } else { 0.34 });
        let data_neutral_fill = mix_color(opaque_bg, fg, if is_light { 0.05 } else { 0.11 });

        // Base hues aligned with WaveDrom (`2` amber, `3` green, `4` sky, `5` violet, ...),
        // gently harmonized with the active `charts-rs` theme series palette.
        const BASE_HUES: [(u8, u8, u8); 9] = [
            (239, 68, 68),  // 1 (bitfield type 1)
            (245, 196, 48), // 2 (yellow/amber)
            (34, 197, 94),  // 3 (green)
            (56, 189, 248), // 4 (blue/sky)
            (168, 85, 247), // 5 (purple)
            (249, 115, 22), // 6 (orange)
            (20, 184, 166), // 7 (teal)
            (236, 72, 153), // 8 (rose)
            (99, 102, 241), // 9 (indigo)
        ];

        let mut data_palette = [data_neutral_fill; 9];
        for (i, slot) in data_palette.iter_mut().enumerate() {
            if lowkey {
                let ratio = 0.08 + ((i % 4) as f32) * 0.045;
                *slot = mix_color(opaque_bg, fg, ratio);
            } else {
                let base_hue: Color = BASE_HUES[i].into();
                let themed_hue = if let Some(sc) = theme
                    .series
                    .colors
                    .get(i % theme.series.colors.len().max(1))
                    .copied()
                    .filter(|c| !c.is_transparent() && !c.is_zero())
                {
                    mix_color(base_hue, sc.with_alpha(255), 0.38)
                } else {
                    base_hue
                };
                *slot = mix_color(opaque_bg, themed_hue, if is_light { 0.25 } else { 0.32 });
            }
        }

        Self {
            bg,
            opaque_bg,
            fg,
            muted_text,
            wave_stroke,
            signal_name_color,
            grid_stroke,
            group_stroke,
            edge_stroke,
            edge_label_bg,
            edge_label_color,
            x_fill,
            x_hatch_stroke,
            data_neutral_fill,
            data_palette,
        }
    }

    pub(crate) fn wave_data_fill(&self, color_idx: u8) -> Color {
        if color_idx == 0 {
            self.data_neutral_fill
        } else {
            let slot = (color_idx as usize).saturating_sub(1).min(8);
            self.data_palette[slot]
        }
    }

    pub(crate) fn bitfield_fill(&self, color: BitfieldColor, is_reserved: bool) -> Color {
        match color {
            BitfieldColor::Default => {
                if is_reserved {
                    self.x_fill
                } else {
                    self.data_neutral_fill
                }
            }
            BitfieldColor::Palette(idx) => self.wave_data_fill(idx),
            BitfieldColor::Custom(c) => {
                if c.is_transparent() {
                    self.data_neutral_fill
                } else if c.a < 255 {
                    mix_color(self.opaque_bg, c.with_alpha(255), c.a as f32 / 255.0)
                } else {
                    c
                }
            }
        }
    }

    pub(crate) fn text_on(&self, fill: Color) -> Color {
        ensure_readable_text(fill, self.fg)
    }
}
