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

//! Pure-Rust WaveDrom diagram parser and SVG renderer (digital timing
//! waveforms and register bitfields).

mod bitfield;
mod json5;
mod palette;
mod parser;
mod signal;

use super::base::{ChartBase, DiagramState};
use super::canvas::Canvas;
use super::color::Color;
use super::component::{Component, RawPath};
use super::diagram_frontend::impl_diagram_chart;
use super::diagram_lang::DiagramLanguage;
use super::error::Result;
use super::font::{measure_text_width_family, text_ellipsis};
use super::theme::Theme;
use super::util::{Box as RectBox, write_float};

/// A WaveDrom diagram (digital timing `signal` waveform or register `reg`
/// bitfield) rendered into pure SVG (and optionally raster images).
///
/// Accepts standard JSON and relaxed JSON5 (`//` and `/* */` comments, trailing
/// commas, unquoted identifier keys, and single-quoted strings). Inherits
/// styling from the active `charts-rs` [`Theme`](crate::Theme).
///
/// By default (`width == 0.0` and `height == 0.0`), the SVG canvas auto-sizes
/// cleanly to fit the laid-out diagram; setting `width` and/or `height` scales
/// the diagram proportionally via `viewBox`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WaveDromChart {
    /// Shared chart options (`margin`, `font_family`, `title`, `sub_title`,
    /// `background_color`, `compact`, `sketch`, `texts`); exposed directly via
    /// `Deref`.
    pub base: ChartBase,
    /// WaveDrom JSON/JSON5 diagram source text.
    pub source: String,
    /// Hyperlink opt-in flag kept for uniform diagram chart configuration.
    /// WaveDrom diagrams do not emit clickable links; defaults to `false`.
    pub allow_links: bool,
    state: DiagramState,
}

impl_diagram_chart!(
    WaveDromChart,
    DiagramLanguage::WaveDrom,
    "wavedrom",
    wavedrom_to_svg,
    wavedrom_to_svg_with_theme
);

impl WaveDromChart {
    fn render_single(&self) -> Result<(String, f32, f32)> {
        let spec = parser::parse_wavedrom(&self.source)?;
        let theme = self.active_theme();
        match spec {
            parser::WaveDromSpec::Signal(sig) => signal::render(self, &sig, &theme),
            parser::WaveDromSpec::Bitfield(reg) => bitfield::render(self, &reg, &theme),
        }
    }
}

/// Validates a WaveDrom diagram without rendering the SVG string.
///
/// Rejects empty inputs, malformed JSON/JSON5, out-of-subset fields or wave
/// tokens, undefined edge nodes, and invalid bitfield geometries with
/// structured [`Error::Diagram`](crate::Error::Diagram) diagnostics carrying
/// 1-based line numbers, error codes, and repair suggestions.
#[cfg_attr(docsrs, doc(cfg(feature = "wavedrom")))]
pub fn wavedrom_validate(source: &str) -> Result<()> {
    parser::parse_wavedrom(source).map(|_| ())
}

pub(crate) fn measure_text(font_family: &str, size: f32, text: &str) -> f32 {
    measure_text_width_family(font_family, size, text)
        .map(|b| b.width())
        .unwrap_or_else(|_| text.chars().count() as f32 * size * 0.58)
}

pub(crate) fn fit_label_in_width(
    font_family: &str,
    label: &str,
    avail: f32,
    max_size: f32,
    min_size: f32,
) -> (f32, String) {
    let mid_size = ((max_size + min_size) * 0.5).max(min_size);
    for sz in [max_size, mid_size, min_size] {
        if measure_text(font_family, sz, label) <= avail {
            return (sz, label.to_string());
        }
    }
    (min_size, text_ellipsis(font_family, min_size, label, avail))
}

pub(crate) fn compute_chart_header_min_width(
    chart: &WaveDromChart,
    font_family: &str,
    theme: &Theme,
) -> f32 {
    let mut min_w = 0.0_f32;
    for (text, cfg, fallback) in [
        (
            &chart.base.title.text,
            &chart.base.title,
            theme.title.font.size,
        ),
        (
            &chart.base.sub_title.text,
            &chart.base.sub_title,
            theme.sub_title.font.size,
        ),
    ] {
        if text.is_empty() {
            continue;
        }
        let sz = if cfg.font.size > 0.0 {
            cfg.font.size
        } else {
            fallback
        };
        let m = cfg.margin.unwrap_or_default();
        min_w = min_w.max(measure_text(font_family, sz, text) + m.left + m.right + 16.0);
    }
    min_w
}

pub(crate) fn draw_diagonal_hatch(
    canvas: &mut Canvas,
    bounds: RectBox,
    step: f32,
    stroke_width: f32,
    stroke: Color,
) {
    let (x0, x1, y_top, y_bot) = (bounds.left, bounds.right, bounds.top, bounds.bottom);
    if x1 - x0 <= 2.0 || y_bot - y_top <= 2.0 {
        return;
    }
    let h = y_bot - y_top;
    let mut d = String::new();
    let mut s = x0 - h;
    while s < x1 {
        let bx0 = s;
        let bx1 = s + h;
        let t0 = if bx0 < x0 { (x0 - bx0) / h } else { 0.0 };
        let t1 = if bx1 > x1 { (x1 - bx0) / h } else { 1.0 };
        if t1 > t0 {
            let cx0 = bx0 + t0 * h;
            let cy0 = y_bot - t0 * h;
            let cx1 = bx0 + t1 * h;
            let cy1 = y_bot - t1 * h;
            if !d.is_empty() {
                d.push(' ');
            }
            d.push_str("M ");
            write_float(&mut d, cx0);
            d.push(' ');
            write_float(&mut d, cy0);
            d.push_str(" L ");
            write_float(&mut d, cx1);
            d.push(' ');
            write_float(&mut d, cy1);
        }
        s += step;
    }
    if !d.is_empty() {
        canvas.append(Component::RawPath(RawPath {
            d,
            fill: None,
            stroke: Some(stroke),
            stroke_width,
            ..Default::default()
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::json5::{ValueKind, parse_json5};
    use super::parser::{EdgePathKind, WaveDromSpec, parse_wavedrom};

    #[test]
    fn json5_parses_comments_escapes_and_numbers() {
        let src = r#"
        // header comment
        {
          /* block */
          str1: 'hello\u0020\u{1F680}',
          surr: "\uD83D\uDE80",
          hex: 0x10,
          neg_hex: -0x08,
          lead_dot: +.5,
          trail_dot: 4.,
          arr: [1, 2,],
        }
        "#;
        let val = parse_json5(src).unwrap();
        let ValueKind::Object(entries) = val.kind else {
            panic!("expected object");
        };
        assert_eq!(entries.len(), 7);
        assert!(matches!(&entries[0].value.kind, ValueKind::Str(s) if s == "hello 🚀"));
        assert!(matches!(&entries[1].value.kind, ValueKind::Str(s) if s == "🚀"));
        assert_eq!(
            entries[2].value.kind,
            ValueKind::Number(super::json5::JsonNumber::Int(16))
        );
        assert_eq!(
            entries[3].value.kind,
            ValueKind::Number(super::json5::JsonNumber::Int(-8))
        );
    }

    #[test]
    fn parser_extracts_edge_variants_and_bitfield_defaults() {
        let sig = parse_wavedrom(
            "{ signal: [{ name: 'a', wave: '..p.', node: '.a.b' }], edge: ['a<|-|>b x', 'a-~>b y'] }",
        )
        .unwrap();
        let WaveDromSpec::Signal(s) = sig else {
            panic!("expected signal spec");
        };
        assert_eq!(s.edges.len(), 2);
        assert_eq!(s.edges[0].kind, EdgePathKind::OrthoHVH);
        assert!(s.edges[0].start_arrow && s.edges[0].end_arrow);
        assert_eq!(s.edges[1].kind, EdgePathKind::StraightToCurve);
        assert!(!s.edges[1].start_arrow && s.edges[1].end_arrow);

        let reg = parse_wavedrom("{ reg: [{ bits: 4, name: 'F' }] }").unwrap();
        let WaveDromSpec::Bitfield(b) = reg else {
            panic!("expected bitfield spec");
        };
        assert_eq!(b.config.lanes, 1);
        assert!(!b.config.hflip);
        assert!(!b.config.vflip);
    }
}
