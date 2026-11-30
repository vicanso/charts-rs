//! Deterministic spiral word cloud charts.
mod common;

use charts_rs::{MultiChart, WordCloudChart, WordCloudItem, measure_text_width_family};

fn parse_attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let key = format!(" {name}=\"");
    let start = tag.find(&key)? + key.len();
    let end = start + tag[start..].find('"')?;
    Some(&tag[start..end])
}

#[test]
fn word_cloud_basic_json() {
    let chart =
        WordCloudChart::from_json(include_str!("../asset/word_cloud_chart/basic.json")).unwrap();
    let svg = chart.svg().unwrap();
    assert!(svg.contains("Rust"), "{svg}");
    assert!(svg.contains("SVG"), "{svg}");
    assert!(svg.contains("rotate(-90 "), "{svg}");
    common::assert_snapshot!("word_cloud_chart/basic_json.svg", svg);
}

#[test]
fn word_cloud_determinism_and_seed() {
    let words: Vec<WordCloudItem> = vec![
        ("Rust", 100.0).into(),
        ("Charts", 80.0).into(),
        ("Spiral", 65.0).into(),
        ("Layout", 50.0).into(),
        ("Server", 40.0).into(),
        ("Vector", 30.0).into(),
    ];
    let mut a = WordCloudChart::new(words.clone());
    a.rotation_angles = vec![0.0, -90.0];
    a.seed = 42;
    let svg_a1 = a.svg().unwrap();
    let svg_a2 = a.svg().unwrap();
    assert_eq!(svg_a1, svg_a2, "same seed must render identically");

    a.seed = 99;
    let svg_b = a.svg().unwrap();
    assert_ne!(svg_a1, svg_b, "changing seed should alter layout");
}

#[test]
fn word_cloud_no_aabb_overlap_and_cjk_mixed() {
    let words: Vec<WordCloudItem> = vec![
        ("人工智能", 100.0).into(),
        ("零浏览器依赖", 85.0).into(),
        ("Rust 异步", 75.0).into(),
        ("火焰图", 64.0).into(),
        ("SVG 渲染", 58.0).into(),
        ("向量检索", 50.0).into(),
        ("可观测性", 42.0).into(),
        ("大模型 MCP", 35.0).into(),
    ];
    let mut chart = WordCloudChart::new(words);
    chart.width = 600.0;
    chart.height = 400.0;
    chart.rotation_angles = vec![0.0];
    chart.word_gap = 4.0;
    let svg = chart.svg().unwrap();

    // Parse placed word <text> elements (no title or subtitle was set).
    let mut boxes: Vec<(String, f32, f32, f32, f32)> = Vec::new();
    for chunk in svg.split("<text").skip(1) {
        let Some((attrs, rest)) = chunk.split_once('>') else {
            continue;
        };
        if attrs.contains("ct-tip") {
            continue;
        }
        let Some(body) = rest.split("</text>").next() else {
            continue;
        };
        let label = body.trim().to_string();
        if label.is_empty() {
            continue;
        }
        let cx: f32 = parse_attr(attrs, "x").unwrap().parse().unwrap();
        let cy: f32 = parse_attr(attrs, "y").unwrap().parse().unwrap();
        let fs: f32 = parse_attr(attrs, "font-size").unwrap().parse().unwrap();
        let is_wide = |c: char| {
            matches!(
                c,
                '\u{2E80}'..='\u{9FFF}'
                    | '\u{AC00}'..='\u{D7AF}'
                    | '\u{F900}'..='\u{FAFF}'
                    | '\u{FE30}'..='\u{FE4F}'
                    | '\u{FF01}'..='\u{FF60}'
                    | '\u{FFE0}'..='\u{FFE6}'
            )
        };
        let measured = measure_text_width_family(&chart.font_family, fs, &label)
            .unwrap()
            .width();
        let wide_count = label.chars().filter(|&c| is_wide(c)).count();
        let narrow: String = label.chars().filter(|&c| !is_wide(c)).collect();
        let narrow_w = if narrow.is_empty() {
            0.0
        } else {
            measure_text_width_family(&chart.font_family, fs, &narrow)
                .unwrap()
                .width()
        };
        let base_w = measured.max(wide_count as f32 * fs * 1.02 + narrow_w);
        let w = if parse_attr(attrs, "font-weight") == Some("bold") {
            base_w * 1.06
        } else {
            base_w
        };
        let h = fs * 1.08;
        let (left, top, right, bottom) = (cx - w * 0.5, cy - h * 0.5, cx + w * 0.5, cy + h * 0.5);
        assert!(
            left >= 0.0 && right <= 600.0 && top >= 0.0 && bottom <= 400.0,
            "word `{label}` out of bounds: ({left}, {top})..({right}, {bottom})"
        );
        boxes.push((label, left, top, right, bottom));
    }

    assert_eq!(8, boxes.len(), "all 8 mixed words should fit: {svg}");
    for i in 0..boxes.len() {
        for j in (i + 1)..boxes.len() {
            let (_, l1, t1, r1, b1) = &boxes[i];
            let (_, l2, t2, r2, b2) = &boxes[j];
            let overlap = l1 < r2 && r1 > l2 && t1 < b2 && b1 > t2;
            assert!(
                !overlap,
                "`{}` ({l1},{t1})..({r1},{b1}) overlaps `{}` ({l2},{t2})..({r2},{b2})",
                boxes[i].0, boxes[j].0
            );
        }
    }
}

#[test]
fn word_cloud_categories_legend_and_tooltips() {
    let mut chart = WordCloudChart::new(vec![
        WordCloudItem {
            name: "Tokio".into(),
            value: 90.0,
            color: None,
            category: "Backend".into(),
        },
        WordCloudItem {
            name: "SVG".into(),
            value: 70.0,
            color: None,
            category: "Frontend".into(),
        },
        WordCloudItem {
            name: "Hyper".into(),
            value: 50.0,
            color: Some("#123456".into()),
            category: "Backend".into(),
        },
    ]);
    chart.tooltip.show = true;
    let svg = chart.svg().unwrap();
    assert!(svg.contains("Backend") && svg.contains("Frontend"), "{svg}");
    assert!(svg.contains("<title>Tokio: 90</title>"), "{svg}");
    assert!(svg.contains("ct-tip"), "{svg}");
    assert!(svg.contains("#123456"), "{svg}");

    // MultiChart child integration.
    let multi = MultiChart::from_json(
        r#"{"child_charts": [{"type": "word_cloud", "words": [{"name": "Rust", "value": 10}]}]}"#,
    )
    .unwrap();
    assert!(multi.svg().unwrap().contains("Rust"));

    // Empty words fallback renders cleanly without NaN or inf.
    let empty = WordCloudChart::from_json(r#"{"empty_text": "No terms"}"#).unwrap();
    let empty_svg = empty.svg().unwrap();
    assert!(empty_svg.contains("No terms"), "{empty_svg}");
    assert!(!empty_svg.contains("NaN") && !empty_svg.contains("inf"));
}

#[test]
fn word_cloud_long_top_word_scales_down_on_small_canvas() {
    let json = r#"{
        "width": 320,
        "height": 220,
        "words": [
            {"name": "Supercalifragilisticexpialidocious", "value": 1000},
            {"name": "tiny", "value": 1}
        ]
    }"#;
    let chart = WordCloudChart::from_json(json).unwrap();
    let svg = chart.svg().unwrap();
    assert!(
        svg.contains("Supercalifragilisticexpialidocious"),
        "top word must not be dropped on 320x220: {svg}"
    );
    assert!(svg.contains("tiny"), "{svg}");

    let long_tag = svg
        .split("<text")
        .find(|t| t.contains("Supercalifragilisticexpialidocious"))
        .unwrap();
    let fs: f32 = parse_attr(long_tag, "font-size").unwrap().parse().unwrap();
    let cx: f32 = parse_attr(long_tag, "x").unwrap().parse().unwrap();
    let w = measure_text_width_family(&chart.font_family, fs, "Supercalifragilisticexpialidocious")
        .unwrap()
        .width()
        * 1.06;
    assert!(
        cx - w * 0.5 >= 0.0 && cx + w * 0.5 <= 320.0,
        "scaled long word out of bounds: cx={cx}, w={w}, fs={fs}"
    );
}
