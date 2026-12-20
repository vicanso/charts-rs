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

#[test]
fn raster_options_enforces_max_pixels_scale_and_background() {
    use charts_rs::{Color, RasterOptions, svg_to_rgba_with};

    // 8192x8192 at scale 4.0 (~1.07B pixels) is rejected before allocation.
    let huge_svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="8192" height="8192"></svg>"#;
    let mut huge_opts = RasterOptions::default();
    huge_opts.scale = 4.0;
    let err = svg_to_rgba_with(huge_svg, &huge_opts).unwrap_err();
    assert!(
        matches!(
            err,
            Error::LimitExceeded {
                limit: "max_pixels",
                ..
            }
        ),
        "unexpected {err:?}"
    );
    assert_eq!(err.code(), "limit_exceeded");

    // Exact boundary check on max_pixels.
    let box_svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"></svg>"#;
    let mut exact = RasterOptions::default();
    exact.max_pixels = 100;
    assert!(svg_to_rgba_with(box_svg, &exact).is_ok());

    exact.max_pixels = 99;
    let err = svg_to_rgba_with(box_svg, &exact).unwrap_err();
    assert_eq!(err.code(), "limit_exceeded");

    // Invalid scales are rejected with Error::Params.
    for bad in [0.0, -1.0, 4.01, f32::NAN, f32::INFINITY] {
        let mut opts = RasterOptions::default();
        opts.scale = bad;
        let err = svg_to_rgba_with(box_svg, &opts).unwrap_err();
        assert!(matches!(err, Error::Params { .. }), "scale={bad}: {err:?}");
    }

    // Scale 2.0 doubles dimensions and combines with explicit width while preserving aspect ratio.
    let rect_svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="50"></svg>"#;
    let mut scaled = RasterOptions::default();
    scaled.scale = 2.0;
    let (w, h, _) = svg_to_rgba_with(rect_svg, &scaled).unwrap();
    assert_eq!((w, h), (200, 100));

    scaled.width = Some(300);
    let (w, h, _) = svg_to_rgba_with(rect_svg, &scaled).unwrap();
    assert_eq!((w, h), (600, 300));

    // Background color fills transparent regions before SVG rendering.
    let mut bg_opts = RasterOptions::default();
    bg_opts.background = Some(Color::from((255, 0, 0)));
    let (w, h, rgba) = svg_to_rgba_with(box_svg, &bg_opts).unwrap();
    assert_eq!((w, h), (10, 10));
    assert_eq!(&rgba[0..4], &[255, 0, 0, 255]);
    let last = ((10 * 10) - 1) * 4;
    assert_eq!(&rgba[last..last + 4], &[255, 0, 0, 255]);
}

#[cfg(any(feature = "png", feature = "jpeg", feature = "webp", feature = "avif"))]
#[test]
fn per_format_with_encoders_respect_raster_options() {
    use charts_rs::RasterOptions;

    let svg = sample_bar_svg();
    let mut opts = RasterOptions::default();
    opts.width = Some(320);
    opts.scale = 1.5;

    let (expected_w, expected_h, _) = charts_rs::svg_to_rgba_with(&svg, &opts).unwrap();
    assert_eq!(expected_w, 480);
    assert!(expected_h > 0);

    #[cfg(feature = "png")]
    {
        let png = charts_rs::svg_to_png_with(&svg, &opts).unwrap();
        let decoded = image::load_from_memory_with_format(&png, image::ImageFormat::Png).unwrap();
        assert_eq!(
            (decoded.width(), decoded.height()),
            (expected_w, expected_h)
        );
    }
    #[cfg(feature = "jpeg")]
    {
        let jpg = charts_rs::svg_to_jpeg_with(&svg, &opts).unwrap();
        let decoded = image::load_from_memory_with_format(&jpg, image::ImageFormat::Jpeg).unwrap();
        assert_eq!(
            (decoded.width(), decoded.height()),
            (expected_w, expected_h)
        );
    }
    #[cfg(feature = "webp")]
    {
        let webp = charts_rs::svg_to_webp_with(&svg, &opts).unwrap();
        let decoded = image::load_from_memory_with_format(&webp, image::ImageFormat::WebP).unwrap();
        assert_eq!(
            (decoded.width(), decoded.height()),
            (expected_w, expected_h)
        );
    }
    #[cfg(feature = "avif")]
    {
        let avif = charts_rs::svg_to_avif_with(&svg, &opts).unwrap();
        assert!(avif.len() > 12 && &avif[4..12] == b"ftypavif");
    }

    let mut capped = opts;
    capped.max_pixels = 100;
    #[cfg(feature = "png")]
    assert_eq!(
        charts_rs::svg_to_png_with(&svg, &capped)
            .unwrap_err()
            .code(),
        "limit_exceeded"
    );
    #[cfg(feature = "jpeg")]
    assert_eq!(
        charts_rs::svg_to_jpeg_with(&svg, &capped)
            .unwrap_err()
            .code(),
        "limit_exceeded"
    );
    #[cfg(feature = "webp")]
    assert_eq!(
        charts_rs::svg_to_webp_with(&svg, &capped)
            .unwrap_err()
            .code(),
        "limit_exceeded"
    );
    #[cfg(feature = "avif")]
    assert_eq!(
        charts_rs::svg_to_avif_with(&svg, &capped)
            .unwrap_err()
            .code(),
        "limit_exceeded"
    );
}

#[test]
fn raster_options_validates_quality_and_avif_speed() {
    use charts_rs::{RasterOptions, svg_to_rgba_with};

    let box_svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"></svg>"#;

    let mut bad_q = RasterOptions::default();
    bad_q.quality = Some(101);
    let err = svg_to_rgba_with(box_svg, &bad_q).unwrap_err();
    assert!(matches!(err, Error::Params { .. }), "unexpected {err:?}");
    assert_eq!(err.code(), "params");

    for bad_speed in [0, 11] {
        let mut bad_s = RasterOptions::default();
        bad_s.avif_speed = Some(bad_speed);
        let err = svg_to_rgba_with(box_svg, &bad_s).unwrap_err();
        assert!(
            matches!(err, Error::Params { .. }),
            "speed={bad_speed}: {err:?}"
        );
        assert_eq!(err.code(), "params");
    }

    let mut valid = RasterOptions::default();
    valid.quality = Some(0);
    valid.avif_speed = Some(10);
    assert!(svg_to_rgba_with(box_svg, &valid).is_ok());
}

#[cfg(feature = "png")]
#[test]
fn png_quantization_reduces_size_and_preserves_transparency() {
    use charts_rs::{RasterOptions, svg_to_png_with, svg_to_rgba_with};

    let svg = sample_bar_svg();
    let lossless_none = svg_to_png_with(&svg, &RasterOptions::default()).unwrap();
    assert_eq!(lossless_none[25], 6); // Rgba8

    let mut zero_q = RasterOptions::default();
    zero_q.quality = Some(0);
    let lossless_zero = svg_to_png_with(&svg, &zero_q).unwrap();
    assert_eq!(lossless_zero[25], 6);

    let (w, h, rgba) = svg_to_rgba_with(&svg, &RasterOptions::default()).unwrap();
    let decoded_zero = image::load_from_memory_with_format(&lossless_zero, image::ImageFormat::Png)
        .unwrap()
        .to_rgba8();
    assert_eq!(decoded_zero.as_raw().as_slice(), rgba.as_slice());

    let mut quant_opts = RasterOptions::default();
    quant_opts.quality = Some(80);
    let quant_png = svg_to_png_with(&svg, &quant_opts).unwrap();
    assert_eq!(quant_png[25], 3); // Indexed PLTE
    assert!(
        quant_png.len() * 100 < lossless_none.len() * 55,
        "expected quantized PNG ({} B) < 55% of lossless PNG ({} B)",
        quant_png.len(),
        lossless_none.len()
    );

    let decoded_quant = image::load_from_memory_with_format(&quant_png, image::ImageFormat::Png)
        .unwrap()
        .to_rgba8();
    assert_eq!((decoded_quant.width(), decoded_quant.height()), (w, h));
    assert_eq!(
        decoded_quant.get_pixel(0, 0).0,
        [255, 255, 255, 255],
        "expected exact #FFFFFF top-left corner after snapping"
    );

    // Few-color translucent SVG exercises try_exact_palette + tRNS.
    let exact_alpha_svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><rect x="4" y="4" width="8" height="8" fill="#ff0000" fill-opacity="0.5"/></svg>"##;
    let exact_png = svg_to_png_with(exact_alpha_svg, &quant_opts).unwrap();
    assert_eq!(exact_png[25], 3);
    let exact_decoded = image::load_from_memory_with_format(&exact_png, image::ImageFormat::Png)
        .unwrap()
        .to_rgba8();
    assert_eq!(exact_decoded.get_pixel(0, 0).0[3], 0);
    let exact_center = exact_decoded.get_pixel(8, 8).0;
    assert_eq!(exact_center[0], 255);
    assert!((127..=128).contains(&exact_center[3]), "{exact_center:?}");

    // >256-color gradient SVG with transparent margin exercises NeuQuant + tRNS.
    let grad_alpha_svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><defs><linearGradient id="g" x1="0%" y1="0%" x2="100%" y2="100%"><stop offset="0%" stop-color="#ff0000" stop-opacity="0.2"/><stop offset="50%" stop-color="#00ff00" stop-opacity="0.6"/><stop offset="100%" stop-color="#0000ff" stop-opacity="0.9"/></linearGradient></defs><rect x="8" y="8" width="48" height="48" fill="url(#g)"/></svg>"##;
    let grad_png = svg_to_png_with(grad_alpha_svg, &quant_opts).unwrap();
    assert_eq!(grad_png[25], 3);
    let grad_decoded = image::load_from_memory_with_format(&grad_png, image::ImageFormat::Png)
        .unwrap()
        .to_rgba8();
    assert_eq!(grad_decoded.get_pixel(0, 0).0[3], 0);
    let grad_center = grad_decoded.get_pixel(32, 32).0;
    assert!(
        (1..255).contains(&grad_center[3]),
        "expected translucent center alpha in gradient PNG, got {grad_center:?}"
    );
}

#[cfg(feature = "jpeg")]
#[test]
fn jpeg_composites_alpha_onto_white_and_respects_quality() {
    use charts_rs::{Color, RasterOptions, svg_to_jpeg_with};

    let alpha_svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><rect x="4" y="4" width="8" height="8" fill="#ff0000" fill-opacity="0.5"/></svg>"##;
    for background in [
        None,
        Some(Color {
            r: 0,
            g: 0,
            b: 0,
            a: 0,
        }),
    ] {
        let mut opts = RasterOptions::default();
        opts.background = background;
        let jpg = svg_to_jpeg_with(alpha_svg, &opts).unwrap();
        let decoded = image::load_from_memory_with_format(&jpg, image::ImageFormat::Jpeg)
            .unwrap()
            .to_rgb8();
        let [cr, cg, cb] = decoded.get_pixel(0, 0).0;
        assert!(
            cr > 245 && cg > 245 && cb > 245,
            "expected white corner for bg={background:?}, got [{cr}, {cg}, {cb}]"
        );
        let [mr, mg, mb] = decoded.get_pixel(8, 8).0;
        assert!(
            mr > 240 && (115..=140).contains(&mg) && (115..=140).contains(&mb),
            "expected pink blended center for bg={background:?}, got [{mr}, {mg}, {mb}]"
        );
    }

    let mut dark_bg_opts = RasterOptions::default();
    dark_bg_opts.background = Some(Color::from((15, 23, 42)));
    let dark_jpg = svg_to_jpeg_with(alpha_svg, &dark_bg_opts).unwrap();
    let dark_decoded = image::load_from_memory_with_format(&dark_jpg, image::ImageFormat::Jpeg)
        .unwrap()
        .to_rgb8();
    let [dr, dg, db] = dark_decoded.get_pixel(0, 0).0;
    assert!(
        dr < 25 && dg < 35 && db < 55,
        "expected dark slate corner, got [{dr}, {dg}, {db}]"
    );

    let bar_svg = sample_bar_svg();
    let mut low_q = RasterOptions::default();
    low_q.quality = Some(30);
    let mut high_q = RasterOptions::default();
    high_q.quality = Some(95);
    let low_jpg = svg_to_jpeg_with(&bar_svg, &low_q).unwrap();
    let high_jpg = svg_to_jpeg_with(&bar_svg, &high_q).unwrap();
    assert!(
        high_jpg.len() > low_jpg.len(),
        "expected q=95 ({} B) > q=30 ({} B)",
        high_jpg.len(),
        low_jpg.len()
    );
}

#[cfg(feature = "webp")]
#[test]
fn webp_matches_lossless_rgba_pixels() {
    use charts_rs::{RasterOptions, svg_to_rgba_with, svg_to_webp_with};

    let svg = sample_bar_svg();
    let (w, h, rgba) = svg_to_rgba_with(&svg, &RasterOptions::default()).unwrap();
    let webp = svg_to_webp_with(&svg, &RasterOptions::default()).unwrap();
    let decoded = image::load_from_memory_with_format(&webp, image::ImageFormat::WebP)
        .unwrap()
        .to_rgba8();
    assert_eq!((decoded.width(), decoded.height()), (w, h));
    assert_eq!(decoded.as_raw().as_slice(), rgba.as_slice());
}

#[cfg(feature = "avif")]
#[test]
fn avif_respects_quality_and_speed_options() {
    use charts_rs::{RasterOptions, svg_to_avif_with};

    let svg = sample_bar_svg();
    let mut opts = RasterOptions::default();
    opts.quality = Some(65);
    opts.avif_speed = Some(10);
    let avif = svg_to_avif_with(&svg, &opts).unwrap();
    assert!(avif.len() > 12 && &avif[4..12] == b"ftypavif");
}
