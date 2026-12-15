use charts_rs::{BarChart, MultiChart, TableChart, svg_with_accessibility, validate_chart_json};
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
use charts_rs::{DiagramLanguage, DiagramRenderOptions, render_diagram};

fn root_opening_tag(svg: &str) -> &str {
    let start = svg.find("<svg").expect("expected <svg");
    let end = svg[start..].find('>').expect("expected >");
    &svg[start..start + end + 1]
}

fn assert_no_svg_text(svg: &str, context: &str) {
    assert!(
        !svg.contains("<text") && !svg.contains("<tspan"),
        "{context}: expected zero <text>/<tspan> tags in:\n{svg}"
    );
    let root = root_opening_tag(svg);
    assert!(
        !root.contains("font-family="),
        "{context}: expected root <svg> without font-family, got: {root}"
    );
    assert!(
        svg.contains("<path"),
        "{context}: expected converted glyph <path> elements"
    );
}

#[test]
fn text_as_paths_default_matches_false_byte_for_byte() {
    let default_json = r#"{
        "width": 520,
        "height": 340,
        "title_text": "Monthly Revenue",
        "x_axis_data": ["Jan", "Feb", "Mar"],
        "series_list": [{"name": "Sales", "data": [120, 180, 150]}]
    }"#;
    let explicit_false_json = r#"{
        "width": 520,
        "height": 340,
        "text_as_paths": false,
        "title_text": "Monthly Revenue",
        "x_axis_data": ["Jan", "Feb", "Mar"],
        "series_list": [{"name": "Sales", "data": [120, 180, 150]}]
    }"#;

    let svg_default = BarChart::from_json(default_json).unwrap().svg().unwrap();
    let svg_false = BarChart::from_json(explicit_false_json)
        .unwrap()
        .svg()
        .unwrap();
    assert_eq!(svg_default, svg_false);
    assert!(svg_default.contains("<text"));
    assert!(!svg_default.contains("aria-label="));
}

#[test]
fn core_charts_and_tables_convert_all_text_to_paths() {
    let charts = [
        (
            "bar",
            r#"{
                "text_as_paths": true,
                "title_text": "Quarterly Sales",
                "sub_title_text": "USD (k)",
                "x_axis_data": ["Q1", "Q2", "Q3", "Q4"],
                "x_axis_name_rotate": 35,
                "series_list": [
                    {"name": "North", "label_show": true, "data": [120, 180, 150, 210]},
                    {"name": "South", "data": [90, 130, 140, 175]}
                ],
                "texts": [{"text": "Source: Internal", "right": 8, "bottom": 6}]
            }"#,
        ),
        (
            "line",
            r#"{
                "text_as_paths": true,
                "title_text": "Traffic",
                "x_axis_data": ["Mon", "Tue", "Wed"],
                "series_list": [{"name": "Visits", "data": [45, 72, 68]}]
            }"#,
        ),
        (
            "pie",
            r#"{
                "text_as_paths": true,
                "title_text": "Share",
                "series_list": [
                    {"name": "Direct", "data": [42]},
                    {"name": "Search", "data": [58]}
                ]
            }"#,
        ),
        (
            "scatter",
            r#"{
                "text_as_paths": true,
                "title_text": "Latency vs Throughput",
                "x_axis_values": [10, 20, 30],
                "series_list": [{"name": "API", "data": [120, 240, 180]}]
            }"#,
        ),
    ];

    for (name, json) in charts {
        let value: serde_json::Value = serde_json::from_str(json).unwrap();
        let issues = validate_chart_json(name, &value).unwrap();
        assert!(issues.is_empty(), "{name} schema invalid: {issues:?}");
        let svg = charts_rs::render_chart_from_json(name, json).unwrap();
        assert_no_svg_text(&svg, name);
        assert!(
            svg.contains("<g aria-label="),
            "{name}: missing <g aria-label=...>"
        );
    }

    let table_json = r#"{
        "text_as_paths": true,
        "title_text": "Metrics",
        "data": [
            ["Region", "Q1", "Q2"],
            ["US", "100", "120"],
            ["EU", "85", "95"]
        ]
    }"#;
    let table_svg = TableChart::from_json(table_json).unwrap().svg().unwrap();
    assert_no_svg_text(&table_svg, "table");
    assert!(table_svg.contains("aria-label=\"Metrics\""));
    assert!(table_svg.contains("aria-label=\"Region\""));
}

#[test]
fn text_as_paths_escapes_aria_labels_and_keeps_accessibility() {
    let mut chart = BarChart::new(
        vec![("A & \"B\"", vec![10.0, 20.0]).into()],
        vec!["x < y & z".to_string(), "ok".to_string()],
    );
    chart.title.text = "Q1 <A & \"B\">".to_string();
    chart.text_as_paths = true;

    let svg = chart.svg().unwrap();
    assert_no_svg_text(&svg, "escaped_bar");
    assert!(
        svg.contains(r#"<g aria-label="Q1 &lt;A &amp; &quot;B&quot;&gt;""#),
        "title aria-label not XML-escaped in:\n{svg}"
    );
    assert!(
        svg.contains(r#"aria-label="x &lt; y &amp; z""#),
        "axis aria-label not XML-escaped"
    );

    let accessible = svg_with_accessibility(&svg, "Chart Title & Info", "Summary <1>");
    assert_no_svg_text(&accessible, "accessible");
    assert!(accessible.contains(r#"role="img""#));
    assert!(accessible.contains("<title>Chart Title &amp; Info</title>"));
}

#[test]
fn text_as_paths_preserves_hover_tooltips_and_works_with_sketch() {
    let tooltip_json = r#"{
        "text_as_paths": true,
        "tooltip_show": true,
        "title_text": "Tooltip Path Test",
        "x_axis_data": ["Jan", "Feb", "Mar"],
        "series_list": [{"name": "Orders", "data": [30, 55, 42]}]
    }"#;
    let svg = BarChart::from_json(tooltip_json).unwrap().svg().unwrap();
    assert_no_svg_text(&svg, "tooltip");
    assert!(svg.contains(".ct-trigger"));
    assert!(svg.contains(".ct-tip"));
    assert!(svg.contains("ct-tip"));
    assert!(svg.contains("aria-label=\"Jan: Orders 30\"") || svg.contains("aria-label=\"30\""));

    let sketch_json = r#"{
        "text_as_paths": true,
        "sketch": true,
        "title_text": "Sketch Paths",
        "x_axis_data": ["A", "B"],
        "series_list": [{"name": "S", "data": [10, 20]}]
    }"#;
    let sketch_svg = BarChart::from_json(sketch_json).unwrap().svg().unwrap();
    assert_no_svg_text(&sketch_svg, "sketch");
}

#[test]
fn multichart_inherits_text_as_paths_including_root_texts() {
    let json = r#"{
        "text_as_paths": true,
        "columns": 2,
        "width": 700,
        "texts": [{"text": "Dashboard Footer", "left": 10, "bottom": 6}],
        "child_charts": [
            {
                "type": "bar",
                "title_text": "Left Bar",
                "x_axis_data": ["A", "B"],
                "series_list": [{"name": "S1", "data": [10, 20]}]
            },
            {
                "type": "line",
                "title_text": "Right Line",
                "x_axis_data": ["A", "B"],
                "series_list": [{"name": "S2", "data": [5, 15]}]
            }
        ]
    }"#;
    let svg = MultiChart::from_json(json).unwrap().svg().unwrap();
    assert_no_svg_text(&svg, "multichart");
    assert!(svg.contains("aria-label=\"Dashboard Footer\""));
    assert!(svg.contains("aria-label=\"Left Bar\""));
    assert!(svg.contains("aria-label=\"Right Line\""));
}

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
#[test]
fn diagram_languages_support_text_as_paths() {
    let cases: &[(DiagramLanguage, &str, &str)] = &[
        #[cfg(feature = "mermaid")]
        (
            DiagramLanguage::Mermaid,
            "mermaid",
            "flowchart LR\n  A[Client] --> B[Service]",
        ),
        #[cfg(feature = "dot")]
        (DiagramLanguage::Dot, "dot", "digraph G { API -> DB; }"),
        #[cfg(feature = "dbml")]
        (
            DiagramLanguage::Dbml,
            "dbml",
            "Table users { id int [pk]\n email varchar }",
        ),
        #[cfg(feature = "wavedrom")]
        (
            DiagramLanguage::WaveDrom,
            "wavedrom",
            r#"{ signal: [{ name: "clk", wave: "p..." }, { name: "req", wave: "01.0" }] }"#,
        ),
        #[cfg(feature = "svgbob")]
        (
            DiagramLanguage::Svgbob,
            "svgbob",
            "+-------+     +-------+\n| Alpha | --> | Beta  |\n+-------+     +-------+",
        ),
        #[cfg(feature = "plantuml")]
        (
            DiagramLanguage::PlantUml,
            "plantuml",
            "@startuml\nAlice -> Bob: ping\n@enduml",
        ),
        #[cfg(feature = "c4")]
        (
            DiagramLanguage::C4,
            "c4",
            "C4Context\n  Person(u, \"User\", \"Uses app\")\n  System(s, \"System\", \"Core\")\n  Rel(u, s, \"Calls\")",
        ),
        #[cfg(feature = "d2")]
        (DiagramLanguage::D2, "d2", "client -> server: request"),
    ];

    for &(lang, chart_type, src) in cases {
        let mut opts = DiagramRenderOptions::default();
        opts.text_as_paths = true;
        let svg_opts = render_diagram(lang, src, &opts).unwrap();
        assert_no_svg_text(&svg_opts, &format!("diagram_opts:{chart_type}"));

        let json = serde_json::json!({
            "source": src,
            "text_as_paths": true,
            "title_text": "Diagram Title",
        })
        .to_string();
        let svg_json = charts_rs::render_chart_from_json(chart_type, &json).unwrap();
        assert_no_svg_text(&svg_json, &format!("diagram_json:{chart_type}"));
        assert!(
            svg_json.contains("aria-label=\"Diagram Title\""),
            "{chart_type}: missing diagram title aria-label"
        );
    }
}

#[cfg(feature = "raster")]
fn build_minimal_cjk_ttf(family: &str, codepoint: u32) -> Vec<u8> {
    fn push_u16(buf: &mut Vec<u8>, v: u16) {
        buf.extend_from_slice(&v.to_be_bytes());
    }
    fn push_i16(buf: &mut Vec<u8>, v: i16) {
        buf.extend_from_slice(&v.to_be_bytes());
    }
    fn push_u32(buf: &mut Vec<u8>, v: u32) {
        buf.extend_from_slice(&v.to_be_bytes());
    }

    // 1) glyf: glyph 0 empty (.notdef), glyph 1 solid rectangle (100,0)-(800,700)
    let mut glyf = Vec::new();
    push_i16(&mut glyf, 1); // numberOfContours
    push_i16(&mut glyf, 100); // xMin
    push_i16(&mut glyf, 0); // yMin
    push_i16(&mut glyf, 800); // xMax
    push_i16(&mut glyf, 700); // yMax
    push_u16(&mut glyf, 3); // endPtsOfContours[0]
    push_u16(&mut glyf, 0); // instructionLength
    glyf.extend_from_slice(&[0x01, 0x01, 0x01, 0x01]); // flags: on-curve, 16-bit deltas
    // x deltas: 100, 0, 700, 0
    for dx in [100i16, 0, 700, 0] {
        push_i16(&mut glyf, dx);
    }
    // y deltas: 0, 700, 0, -700
    for dy in [0i16, 700, 0, -700] {
        push_i16(&mut glyf, dy);
    }
    while glyf.len() % 2 != 0 {
        glyf.push(0);
    }
    let glyf_units = (glyf.len() / 2) as u16;

    // 2) loca (short offsets): [0, 0, glyf.len()/2]
    let mut loca = Vec::new();
    push_u16(&mut loca, 0);
    push_u16(&mut loca, 0);
    push_u16(&mut loca, glyf_units);

    // 3) head (54 bytes)
    let mut head = Vec::with_capacity(54);
    push_u32(&mut head, 0x0001_0000); // version
    push_u32(&mut head, 0x0001_0000); // fontRevision
    push_u32(&mut head, 0); // checkSumAdjustment
    push_u32(&mut head, 0x5F0F_3CF5); // magicNumber
    push_u16(&mut head, 0x000B); // flags
    push_u16(&mut head, 1000); // unitsPerEm
    head.extend_from_slice(&[0; 16]); // created / modified
    push_i16(&mut head, 0);
    push_i16(&mut head, 0);
    push_i16(&mut head, 800);
    push_i16(&mut head, 700);
    push_u16(&mut head, 0); // macStyle
    push_u16(&mut head, 8); // lowestRecPPEM
    push_i16(&mut head, 2); // fontDirectionHint
    push_i16(&mut head, 0); // indexToLocFormat = short
    push_i16(&mut head, 0); // glyphDataFormat

    // 4) hhea (36 bytes)
    let mut hhea = Vec::with_capacity(36);
    push_u32(&mut hhea, 0x0001_0000);
    push_i16(&mut hhea, 800); // ascent
    push_i16(&mut hhea, -200); // descent
    push_i16(&mut hhea, 0); // lineGap
    push_u16(&mut hhea, 1000); // advanceWidthMax
    push_i16(&mut hhea, 0);
    push_i16(&mut hhea, 0);
    push_i16(&mut hhea, 800);
    push_i16(&mut hhea, 1);
    push_i16(&mut hhea, 0);
    push_i16(&mut hhea, 0);
    hhea.extend_from_slice(&[0; 8]);
    push_i16(&mut hhea, 0);
    push_u16(&mut hhea, 2); // numberOfHMetrics

    // 5) hmtx (2 entries)
    let mut hmtx = Vec::new();
    push_u16(&mut hmtx, 500);
    push_i16(&mut hmtx, 0);
    push_u16(&mut hmtx, 1000);
    push_i16(&mut hmtx, 100);

    // 6) maxp (32 bytes)
    let mut maxp = Vec::with_capacity(32);
    push_u32(&mut maxp, 0x0001_0000);
    push_u16(&mut maxp, 2); // numGlyphs
    push_u16(&mut maxp, 4); // maxPoints
    push_u16(&mut maxp, 1); // maxContours
    maxp.extend_from_slice(&[0; 22]);

    // 7) cmap (format 4 mapping `codepoint` -> glyph 1)
    let cp = codepoint as u16;
    let delta = 1u16.wrapping_sub(cp) as i16;
    let mut cmap = Vec::new();
    push_u16(&mut cmap, 0); // version
    push_u16(&mut cmap, 1); // numTables
    push_u16(&mut cmap, 3); // platformID = Windows
    push_u16(&mut cmap, 1); // encodingID = Unicode BMP
    push_u32(&mut cmap, 12); // offset
    // format 4 header (14 bytes) + 2 segments * 4 u16 + 1 reservedPad = 32 bytes
    push_u16(&mut cmap, 4); // format
    push_u16(&mut cmap, 32); // length
    push_u16(&mut cmap, 0); // language
    push_u16(&mut cmap, 4); // segCountX2 = 2 * 2
    push_u16(&mut cmap, 4); // searchRange
    push_u16(&mut cmap, 1); // entrySelector
    push_u16(&mut cmap, 0); // rangeShift
    push_u16(&mut cmap, cp); // endCode[0]
    push_u16(&mut cmap, 0xFFFF); // endCode[1]
    push_u16(&mut cmap, 0); // reservedPad
    push_u16(&mut cmap, cp); // startCode[0]
    push_u16(&mut cmap, 0xFFFF); // startCode[1]
    push_i16(&mut cmap, delta); // idDelta[0]
    push_i16(&mut cmap, 1); // idDelta[1]
    push_u16(&mut cmap, 0); // idRangeOffset[0]
    push_u16(&mut cmap, 0); // idRangeOffset[1]

    // 8) OS/2 (78 bytes version 0)
    let mut os2 = Vec::with_capacity(78);
    push_u16(&mut os2, 0); // version
    push_i16(&mut os2, 500); // xAvgCharWidth
    push_u16(&mut os2, 400); // usWeightClass
    push_u16(&mut os2, 5); // usWidthClass
    push_u16(&mut os2, 0); // fsType
    os2.extend_from_slice(&[0; 52]);
    push_u16(&mut os2, 0x0040); // fsSelection (REGULAR)
    push_u16(&mut os2, cp);
    push_u16(&mut os2, cp);
    push_i16(&mut os2, 800); // sTypoAscender
    push_i16(&mut os2, -200); // sTypoDescender
    push_i16(&mut os2, 0);
    push_u16(&mut os2, 800); // usWinAscent
    push_u16(&mut os2, 200); // usWinDescent

    // 9) name (records 1=family, 4=full name, 6=ps name)
    let name_str: Vec<u8> = family
        .encode_utf16()
        .flat_map(|u| u.to_be_bytes())
        .collect();
    let mut name = Vec::new();
    push_u16(&mut name, 0); // format
    push_u16(&mut name, 3); // count
    push_u16(&mut name, 6 + 3 * 12); // stringOffset
    for name_id in [1u16, 4, 6] {
        push_u16(&mut name, 3); // platformID
        push_u16(&mut name, 1); // encodingID
        push_u16(&mut name, 0x0409); // languageID
        push_u16(&mut name, name_id);
        push_u16(&mut name, name_str.len() as u16);
        push_u16(&mut name, 0);
    }
    name.extend_from_slice(&name_str);

    // 10) post (format 3.0, 32 bytes)
    let mut post = Vec::with_capacity(32);
    push_u32(&mut post, 0x0003_0000);
    post.extend_from_slice(&[0; 28]);

    let mut tables: Vec<(&[u8; 4], Vec<u8>)> = vec![
        (b"OS/2", os2),
        (b"cmap", cmap),
        (b"glyf", glyf),
        (b"head", head),
        (b"hhea", hhea),
        (b"hmtx", hmtx),
        (b"loca", loca),
        (b"maxp", maxp),
        (b"name", name),
        (b"post", post),
    ];
    tables.sort_by_key(|(tag, _)| *tag);

    let num_tables = tables.len() as u16;
    let header_len = 12 + tables.len() * 16;
    let mut out = Vec::new();
    push_u32(&mut out, 0x0001_0000);
    push_u16(&mut out, num_tables);
    push_u16(&mut out, 128);
    push_u16(&mut out, 3);
    push_u16(&mut out, 32);

    let mut offset = header_len;
    for (tag, data) in &tables {
        let mut padded = data.clone();
        while padded.len() % 4 != 0 {
            padded.push(0);
        }
        let mut checksum = 0u32;
        for chunk in padded.as_chunks::<4>().0 {
            checksum = checksum.wrapping_add(u32::from_be_bytes(*chunk));
        }
        out.extend_from_slice(*tag);
        push_u32(&mut out, checksum);
        push_u32(&mut out, offset as u32);
        push_u32(&mut out, data.len() as u32);
        offset += padded.len();
    }
    for (_, data) in tables {
        out.extend_from_slice(&data);
        while out.len() % 4 != 0 {
            out.push(0);
        }
    }
    out
}

#[cfg(feature = "raster")]
#[test]
fn pixel_parity_between_svg_text_and_text_as_paths() {
    use charts_rs::{RasterOptions, add_font_buffers, svg_to_rgba_with};

    // Register a minimal CJK fallback face so mixed Latin+CJK paths and raster
    // rendering both find a real outline for U+4E2D ('中').
    let cjk_font = build_minimal_cjk_ttf("MiniCjkPathParity", '中' as u32);
    add_font_buffers([cjk_font]).unwrap();

    // Part A: Pure Roboto chart pixel comparison against resvg.
    let base_json = r#"{
        "width": 560,
        "height": 340,
        "title_text": "Revenue Growth 2026",
        "sub_title_text": "Quarterly Overview",
        "x_axis_data": ["Q1", "Q2", "Q3", "Q4"],
        "series_list": [
            {"name": "Product A", "label_show": true, "data": [120, 185, 140, 220]},
            {"name": "Product B", "data": [95, 110, 165, 190]}
        ]
    }"#;
    let paths_json = base_json.replacen(
        "\"width\": 560,",
        "\"width\": 560, \"text_as_paths\": true,",
        1,
    );
    let svg_text = BarChart::from_json(base_json).unwrap().svg().unwrap();
    let svg_paths = BarChart::from_json(&paths_json).unwrap().svg().unwrap();
    assert_no_svg_text(&svg_paths, "pixel_parity");

    let opts = RasterOptions::default();
    let (w1, h1, px1) = svg_to_rgba_with(&svg_text, &opts).unwrap();
    let (w2, h2, px2) = svg_to_rgba_with(&svg_paths, &opts).unwrap();
    assert_eq!((w1, h1), (w2, h2));

    let total_pixels = (w1 as usize) * (h1 as usize);
    let mut diff_pixels = 0usize;
    let mut abs_sum = 0u64;
    for (p1, p2) in px1
        .as_chunks::<4>()
        .0
        .iter()
        .zip(px2.as_chunks::<4>().0.iter())
    {
        let max_delta = p1
            .iter()
            .zip(p2.iter())
            .map(|(a, b)| a.abs_diff(*b))
            .max()
            .unwrap_or(0);
        if max_delta > 32 {
            diff_pixels += 1;
        }
        abs_sum += p1
            .iter()
            .zip(p2.iter())
            .map(|(a, b)| a.abs_diff(*b) as u64)
            .sum::<u64>();
    }
    let mean_channel_diff = abs_sum as f64 / (total_pixels * 4) as f64;
    let diff_ratio = diff_pixels as f64 / total_pixels as f64;
    assert!(
        diff_ratio < 0.015 && mean_channel_diff < 2.5,
        "text_as_paths raster diverged too much: diff_ratio={diff_ratio:.4}, mean_diff={mean_channel_diff:.3}"
    );

    // Part B: Mixed Latin + CJK fallback path renders ink without <text>.
    let mut cjk_chart = BarChart::new(
        vec![("Sales", vec![10.0, 20.0]).into()],
        vec!["A".to_string(), "B".to_string()],
    );
    cjk_chart.title.text = "Sales 中".to_string();
    let cjk_text_svg = cjk_chart.svg().unwrap();
    cjk_chart.text_as_paths = true;
    let cjk_path_svg = cjk_chart.svg().unwrap();
    assert_no_svg_text(&cjk_path_svg, "cjk_fallback");
    assert!(cjk_path_svg.contains("aria-label=\"Sales 中\""));

    let (cw1, ch1, cpx1) = svg_to_rgba_with(&cjk_text_svg, &opts).unwrap();
    let (cw2, ch2, cpx2) = svg_to_rgba_with(&cjk_path_svg, &opts).unwrap();
    assert_eq!((cw1, ch1), (cw2, ch2));
    // Verify top header band contains dark title ink pixels in both renders.
    let header_rows = (ch1 as usize).min(40) * (cw1 as usize) * 4;
    let has_ink = |buf: &[u8]| {
        buf[..header_rows]
            .as_chunks::<4>()
            .0
            .iter()
            .any(|px| px[0] < 120 && px[1] < 120 && px[2] < 120)
    };
    assert!(has_ink(&cpx1), "expected CJK title ink in rasterized text");
    assert!(
        has_ink(&cpx2),
        "expected CJK title ink in rasterized glyph paths"
    );
}
