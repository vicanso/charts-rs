#![cfg(feature = "raster")]

use charts_rs::{BarChart, DEFAULT_FONT_DATA, Error, add_font_buffers, svg_to_rgba};

fn sample_bar_svg() -> String {
    let mut chart = BarChart::new(
        vec![
            ("Email", vec![120.0, 132.0, 101.0, 134.0]).into(),
            ("Direct", vec![220.0, 182.0, 191.0, 234.0]).into(),
        ],
        vec![
            "Mon".to_string(),
            "Tue".to_string(),
            "Wed".to_string(),
            "Thu".to_string(),
        ],
    );
    chart.title.text = "RGBA Raster Check".to_string();
    chart.svg().unwrap()
}

#[test]
fn svg_to_rgba_renders_and_scales() {
    let svg = sample_bar_svg();
    let (w, h, rgba) = svg_to_rgba(&svg, None, None).unwrap();
    assert!(w > 0 && h > 0);
    assert_eq!(rgba.len(), (w as usize) * (h as usize) * 4);

    // Preserve aspect ratio when only width is specified.
    let (sw, sh, scaled_w_rgba) = svg_to_rgba(&svg, Some(400), None).unwrap();
    assert_eq!(sw, 400);
    assert_eq!(sh, ((h as f32) * (400.0 / w as f32)).round() as u32);
    assert_eq!(scaled_w_rgba.len(), (sw as usize) * (sh as usize) * 4);

    // Preserve aspect ratio when only height is specified.
    let (hw, hh, scaled_h_rgba) = svg_to_rgba(&svg, None, Some(300)).unwrap();
    assert_eq!(hh, 300);
    assert_eq!(hw, ((w as f32) * (300.0 / h as f32)).round() as u32);
    assert_eq!(scaled_h_rgba.len(), (hw as usize) * (hh as usize) * 4);

    // Explicit width and height.
    let (ew, eh, exact_rgba) = svg_to_rgba(&svg, Some(320), Some(240)).unwrap();
    assert_eq!((ew, eh), (320, 240));
    assert_eq!(exact_rgba.len(), 320 * 240 * 4);
}

#[test]
fn svg_to_rgba_returns_straight_unpremultiplied_pixels() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="10" height="10" fill="#ff0000" fill-opacity="0.5"/></svg>"##;
    let (w, h, rgba) = svg_to_rgba(svg, None, None).unwrap();
    assert_eq!((w, h), (10, 10));
    let center = ((5 * 10) + 5) * 4;
    let [r, g, b, a] = [
        rgba[center],
        rgba[center + 1],
        rgba[center + 2],
        rgba[center + 3],
    ];
    // Premultiplied would give r ~ 128; straight RGBA8 preserves full r = 255.
    assert_eq!(r, 255);
    assert_eq!(g, 0);
    assert_eq!(b, 0);
    assert!((127..=128).contains(&a), "unexpected alpha {a}");
}

#[test]
fn svg_to_rgba_reports_parse_and_size_errors() {
    let err = svg_to_rgba("not valid svg", None, None).unwrap_err();
    assert!(matches!(err, Error::Parse { .. }), "unexpected {err:?}");
    assert_eq!(err.code(), "svg_parse");

    let zero_svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="0" height="100"></svg>"#;
    let err = svg_to_rgba(zero_svg, None, None).unwrap_err();
    assert!(
        matches!(err, Error::Size { .. } | Error::Parse { .. }),
        "unexpected {err:?}"
    );
}

#[test]
fn svg_to_rgba_uses_fonts_added_via_add_font_buffers() {
    // Rename embedded Roboto -> "RastFt" (6 chars) so fontdb only resolves
    // that family from the freshly registered buffer.
    let utf16 = |text: &str| -> Vec<u8> { text.bytes().flat_map(|b| [0, b]).collect() };
    let (from, to) = (utf16("Roboto"), utf16("RastFt"));
    let mut font = DEFAULT_FONT_DATA.to_vec();
    let count = u16::from_be_bytes([font[4], font[5]]) as usize;
    let name_record = (0..count)
        .map(|i| 12 + i * 16)
        .find(|&rec| &font[rec..rec + 4] == b"name")
        .unwrap();
    let offset =
        u32::from_be_bytes(font[name_record + 8..name_record + 12].try_into().unwrap()) as usize;
    let length =
        u32::from_be_bytes(font[name_record + 12..name_record + 16].try_into().unwrap()) as usize;
    let mut at = offset;
    while at + from.len() <= offset + length {
        if font[at..at + from.len()] == from[..] {
            font[at..at + to.len()].copy_from_slice(&to);
            at += from.len();
        } else {
            at += 1;
        }
    }

    add_font_buffers([font]).unwrap();

    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="40"><rect width="120" height="40" fill="#ffffff"/><text x="10" y="28" font-family="RastFt" font-size="20" fill="#000000">Hello</text></svg>"##;
    let (_, _, rgba) = svg_to_rgba(svg, None, None).unwrap();
    // At least some non-white ink pixels must be rasterized.
    assert!(
        rgba.as_chunks::<4>()
            .0
            .iter()
            .any(|&[r, g, b, _]| r < 200 && g < 200 && b < 200),
        "expected rendered text pixels from custom font"
    );
}

#[cfg(feature = "png")]
#[test]
fn svg_to_rgba_matches_decoded_svg_to_png() {
    use charts_rs::{svg_to_png, svg_to_png_with_size};

    let svg = sample_bar_svg();
    let (w, h, rgba) = svg_to_rgba(&svg, None, None).unwrap();
    let png = svg_to_png(&svg).unwrap();
    let decoded = image::load_from_memory_with_format(&png, image::ImageFormat::Png)
        .unwrap()
        .to_rgba8();
    assert_eq!((decoded.width(), decoded.height()), (w, h));
    assert_eq!(decoded.as_raw().as_slice(), rgba.as_slice());

    let (sw, sh, scaled_rgba) = svg_to_rgba(&svg, Some(400), None).unwrap();
    let scaled_png = svg_to_png_with_size(&svg, Some(400), None).unwrap();
    let scaled_decoded = image::load_from_memory_with_format(&scaled_png, image::ImageFormat::Png)
        .unwrap()
        .to_rgba8();
    assert_eq!((scaled_decoded.width(), scaled_decoded.height()), (sw, sh));
    assert_eq!(scaled_decoded.as_raw().as_slice(), scaled_rgba.as_slice());
}
