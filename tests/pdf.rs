#![cfg(feature = "pdf")]

use charts_rs::{
    BarChart, Color, DEFAULT_FONT_DATA, DEFAULT_MAX_PDF_PAGE_SIZE, Error, PdfOptions,
    add_font_buffers, svg_to_pdf, svg_to_pdf_with, svg_to_pdf_with_size,
};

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
    chart.title.text = "PDF Vector Check".to_string();
    chart.svg().unwrap()
}

fn assert_valid_pdf(bytes: &[u8]) {
    assert!(
        bytes.starts_with(b"%PDF-1."),
        "expected %PDF-1.x header, got {:?}",
        &bytes[..bytes.len().min(16)]
    );
    let tail = &bytes[bytes.len().saturating_sub(32)..];
    assert!(
        tail.windows(5).any(|w| w == b"%%EOF"),
        "expected %%EOF trailer, got {:?}",
        String::from_utf8_lossy(tail)
    );
}

#[test]
fn svg_to_pdf_renders_deterministic_valid_pdf() {
    assert_eq!(DEFAULT_MAX_PDF_PAGE_SIZE, 14_400.0);
    let svg = sample_bar_svg();
    let pdf1 = svg_to_pdf(&svg).unwrap();
    let pdf2 = svg_to_pdf(&svg).unwrap();
    assert_valid_pdf(&pdf1);
    assert_eq!(
        pdf1, pdf2,
        "PDF output should be byte-for-byte deterministic"
    );

    let text = String::from_utf8_lossy(&pdf1);
    assert!(
        text.contains("/MediaBox[0 0 600 400]"),
        "expected 600x400 MediaBox in PDF: {text}"
    );
}

#[test]
fn svg_to_pdf_with_size_scales_proportionally_and_validates_zero() {
    let svg = sample_bar_svg();

    let half_w = svg_to_pdf_with_size(&svg, Some(300), None).unwrap();
    assert_valid_pdf(&half_w);
    assert!(
        String::from_utf8_lossy(&half_w).contains("/MediaBox[0 0 300 200]"),
        "expected 300x200 MediaBox"
    );

    let half_h = svg_to_pdf_with_size(&svg, None, Some(200)).unwrap();
    assert_valid_pdf(&half_h);
    assert!(
        String::from_utf8_lossy(&half_h).contains("/MediaBox[0 0 300 200]"),
        "expected 300x200 MediaBox"
    );

    let custom = svg_to_pdf_with_size(&svg, Some(450), Some(300)).unwrap();
    assert_valid_pdf(&custom);
    assert!(
        String::from_utf8_lossy(&custom).contains("/MediaBox[0 0 450 300]"),
        "expected 450x300 MediaBox"
    );

    for (w, h) in [(Some(0), None), (None, Some(0)), (Some(0), Some(0))] {
        let err = svg_to_pdf_with_size(&svg, w, h).unwrap_err();
        assert!(matches!(err, Error::Params { .. }), "unexpected {err:?}");
        assert_eq!(err.code(), "params");
    }
}

#[test]
fn pdf_options_cover_scale_background_text_compression_and_limits() {
    let svg = sample_bar_svg();

    let mut scaled_opts = PdfOptions::default();
    scaled_opts.scale = 0.75;
    let scaled_pdf = svg_to_pdf_with(&svg, &scaled_opts).unwrap();
    assert_valid_pdf(&scaled_pdf);
    assert!(String::from_utf8_lossy(&scaled_pdf).contains("/MediaBox[0 0 450 300]"));

    let mut uncompressed = PdfOptions::default();
    uncompressed.compress = false;
    let raw_pdf = svg_to_pdf_with(&svg, &uncompressed).unwrap();
    assert_valid_pdf(&raw_pdf);
    let compressed_pdf = svg_to_pdf(&svg).unwrap();
    assert!(
        compressed_pdf.len() < raw_pdf.len(),
        "compressed PDF ({}) should be smaller than uncompressed ({})",
        compressed_pdf.len(),
        raw_pdf.len()
    );

    let mut outlined = PdfOptions::default();
    outlined.embed_text = false;
    outlined.filter_scale = 2.0;
    let outlined_pdf = svg_to_pdf_with(&svg, &outlined).unwrap();
    assert_valid_pdf(&outlined_pdf);
    assert_ne!(outlined_pdf, compressed_pdf);

    let box_svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="40"><rect x="10" y="10" width="20" height="20" fill="#00ff00"/></svg>"##;
    for bg in [Color::from((255, 0, 0)), Color::from((255, 0, 0, 128))] {
        let mut opts = PdfOptions::default();
        opts.background = Some(bg);
        opts.compress = false;
        let pdf = svg_to_pdf_with(box_svg, &opts).unwrap();
        assert_valid_pdf(&pdf);
        assert!(String::from_utf8_lossy(&pdf).contains("80 40"));
    }

    // Exact boundary and exceeded limit on max_page_size.
    let mut exact = PdfOptions::default();
    exact.max_page_size = 600.0;
    assert!(svg_to_pdf_with(&svg, &exact).is_ok());

    exact.max_page_size = 599.9;
    let err = svg_to_pdf_with(&svg, &exact).unwrap_err();
    assert!(
        matches!(
            err,
            Error::LimitExceeded {
                limit: "max_page_size",
                ..
            }
        ),
        "unexpected {err:?}"
    );
    assert_eq!(err.code(), "limit_exceeded");

    // Invalid option values return Error::Params.
    let invalid_cases = [
        {
            let mut o = PdfOptions::default();
            o.scale = 0.0;
            o
        },
        {
            let mut o = PdfOptions::default();
            o.scale = -1.0;
            o
        },
        {
            let mut o = PdfOptions::default();
            o.scale = f32::NAN;
            o
        },
        {
            let mut o = PdfOptions::default();
            o.scale = f32::INFINITY;
            o
        },
        {
            let mut o = PdfOptions::default();
            o.width = Some(0.0);
            o
        },
        {
            let mut o = PdfOptions::default();
            o.width = Some(-10.0);
            o
        },
        {
            let mut o = PdfOptions::default();
            o.height = Some(f32::NAN);
            o
        },
        {
            let mut o = PdfOptions::default();
            o.filter_scale = 0.0;
            o
        },
        {
            let mut o = PdfOptions::default();
            o.max_page_size = -1.0;
            o
        },
    ];
    for opts in invalid_cases {
        let err = svg_to_pdf_with(&svg, &opts).unwrap_err();
        assert!(matches!(err, Error::Params { .. }), "unexpected {err:?}");
        assert_eq!(err.code(), "params");
    }
}

#[test]
fn svg_to_pdf_reports_parse_error_with_pdf_encode_code() {
    let err = svg_to_pdf("not valid svg").unwrap_err();
    assert!(matches!(err, Error::Pdf { .. }), "unexpected {err:?}");
    assert_eq!(err.code(), "pdf_encode");
}

#[test]
fn svg_to_pdf_uses_fonts_added_after_initial_render() {
    // Prime PDF fontdb prior to adding the custom font to confirm late rebuilds.
    assert_valid_pdf(&svg_to_pdf(&sample_bar_svg()).unwrap());

    let utf16 = |text: &str| -> Vec<u8> { text.bytes().flat_map(|b| [0, b]).collect() };
    let (from, to) = (utf16("Roboto"), utf16("PdfFnt"));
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

    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="160" height="48"><rect width="160" height="48" fill="#ffffff"/><text x="12" y="30" font-family="PdfFnt" font-size="20" fill="#111111">VectorText</text></svg>"##;
    let mut embedded = PdfOptions::default();
    embedded.compress = false;
    let pdf_embedded = svg_to_pdf_with(svg, &embedded).unwrap();
    assert_valid_pdf(&pdf_embedded);
    assert!(
        String::from_utf8_lossy(&pdf_embedded).contains("PdfFnt"),
        "expected registered font name in PDF font descriptor"
    );

    let mut outlined = PdfOptions::default();
    outlined.embed_text = false;
    let pdf_outlined = svg_to_pdf_with(svg, &outlined).unwrap();
    assert_valid_pdf(&pdf_outlined);
}

#[test]
fn svg_to_pdf_handles_adaptive_dark_theme_tooltips_animation_and_glyph_paths() {
    let adaptive = BarChart::from_json(
        r#"{
            "width": 420,
            "height": 260,
            "theme": "light",
            "dark_theme": "dark",
            "tooltip_show": true,
            "animation": true,
            "title_text": "PDF Features",
            "x_axis_data": ["A", "B", "C"],
            "series_list": [{"name": "S", "data": [12, 24, 18]}]
        }"#,
    )
    .unwrap()
    .svg()
    .unwrap();
    assert_valid_pdf(&svg_to_pdf(&adaptive).unwrap());

    let glyph_paths = BarChart::from_json(
        r#"{
            "width": 420,
            "height": 260,
            "text_as_paths": true,
            "title_text": "Outlined Paths",
            "x_axis_data": ["A", "B"],
            "series_list": [{"name": "S", "data": [10, 20]}]
        }"#,
    )
    .unwrap()
    .svg()
    .unwrap();
    assert_valid_pdf(&svg_to_pdf(&glyph_paths).unwrap());

    #[cfg(feature = "mermaid")]
    {
        let mmd = charts_rs::mermaid_to_svg("flowchart LR\n  A[Client] --> B[API]\n").unwrap();
        assert_valid_pdf(&svg_to_pdf(&mmd).unwrap());
    }
}
