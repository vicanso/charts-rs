//! Horizontal milestone timelines with section bands and event cards.
mod common;

use charts_rs::{TimelineChart, TimelinePeriod};

#[test]
fn timeline_chart_basic_json() {
    let chart =
        TimelineChart::from_json(include_str!("../asset/timeline_chart/basic.json")).unwrap();
    assert_eq!(5, chart.periods.len());
    common::assert_snapshot!("timeline_chart/basic_json.svg", chart.svg().unwrap());
}

#[test]
fn timeline_chart_dark_json() {
    let dark_json = include_str!("../asset/timeline_chart/basic.json").replacen(
        '{',
        "{\n  \"theme\": \"dark\",",
        1,
    );
    let chart = TimelineChart::from_json(&dark_json).unwrap();
    common::assert_snapshot!("timeline_chart/dark_json.svg", chart.svg().unwrap());
}

#[test]
fn timeline_chart_natural_height() {
    let two_events = TimelineChart::from_json(
        r#"{"periods":[{"label":"Q1","events":["Alpha","Beta"]},{"label":"Q2","events":["GA"]}]}"#,
    )
    .unwrap();
    assert_eq!(two_events.height, two_events.natural_height());

    let three_events = TimelineChart::from_json(
        r#"{"periods":[{"label":"Q1","events":["Alpha","Beta","Launch"]},{"label":"Q2","events":["GA"]}]}"#,
    )
    .unwrap();
    assert!(three_events.natural_height() > two_events.natural_height());

    let fixed =
        TimelineChart::from_json(r#"{"height":320,"periods":[{"label":"Q1","events":["Alpha"]}]}"#)
            .unwrap();
    assert_eq!(fixed.height, 320.0);
}

#[test]
fn timeline_chart_sections_share_color() {
    let chart = TimelineChart::new(vec![
        TimelinePeriod {
            label: "P1".to_string(),
            events: vec!["E1".to_string()],
            section: Some("A".to_string()),
            ..Default::default()
        },
        TimelinePeriod {
            label: "P2".to_string(),
            events: vec!["E2".to_string()],
            section: Some("A".to_string()),
            ..Default::default()
        },
        TimelinePeriod::from(("P3", vec!["E3"])),
    ]);
    let svg = chart.svg().unwrap();
    let c0 = chart.series.colors[0].hex();
    let c1 = chart.series.colors[1].hex();
    assert!(svg.contains(&c0) && svg.contains(&c1), "{c0} / {c1}");
    let c0_boxes = svg
        .split("<rect")
        .skip(1)
        .filter(|tag| {
            let head = &tag[..tag.find('>').unwrap()];
            head.contains(&format!("fill=\"{c0}\"")) && !head.contains("fill-opacity=")
        })
        .count();
    assert_eq!(2, c0_boxes);
}

#[test]
fn timeline_chart_wraps_and_ellipsizes() {
    let mut chart = TimelineChart::new(vec![(
        "Q1",
        vec![
            "Ship an exceedingly long milestone description that cannot possibly fit inside two wrapped lines of text on a narrow column",
        ],
    )
        .into()]);
    chart.width = 240.0;
    chart.event_max_lines = 2;
    chart.height = chart.natural_height();
    let svg = chart.svg().unwrap();
    assert!(svg.contains('…'));
    let event_lines = svg
        .split("<text")
        .skip(1)
        .filter(|tag| {
            let head = &tag[..tag.find('>').unwrap()];
            head.contains("font-size=\"12\"")
        })
        .count();
    assert!(event_lines <= 2, "expected <= 2 lines, got {event_lines}");
}

#[test]
fn timeline_chart_tooltip() {
    let mut chart = TimelineChart::new(vec![("Jan", vec!["Kickoff"]).into()]);
    chart.tooltip.show = true;
    let svg = chart.svg().unwrap();
    assert!(svg.contains("<title>Jan: Kickoff</title>"));
}

#[test]
fn timeline_chart_dark_and_chalk_pill_contrast() {
    for theme in ["dark", "chalk"] {
        let json = serde_json::json!({
            "theme": theme,
            "periods": [
                {"label": "Jan", "color": "#5470C6", "events": ["Kickoff"]},
                {"label": "Aug", "color": "#91CC75", "events": ["Launch"]}
            ]
        })
        .to_string();
        let svg = TimelineChart::from_json(&json).unwrap().svg().unwrap();
        // Parse <text ...>Jan / Aug tags directly.
        let mut jan_fill = None;
        let mut aug_fill = None;
        for part in svg.split("<text").skip(1) {
            let head_end = part.find('>').unwrap();
            let close = part.find("</text>").unwrap();
            let body = part[head_end + 1..close].trim();
            let head = &part[..head_end];
            if let Some(i) = head.find("fill=\"") {
                let rest = &head[i + 6..];
                let fill = &rest[..rest.find('"').unwrap()];
                if body == "Jan" {
                    jan_fill = Some(fill.to_string());
                } else if body == "Aug" {
                    aug_fill = Some(fill.to_string());
                }
            }
        }
        assert_eq!(jan_fill.as_deref(), Some("#FFFFFF"), "theme {theme}: {svg}");
        assert_eq!(aug_fill.as_deref(), Some("#1E293B"), "theme {theme}: {svg}");
    }
}

#[test]
fn timeline_chart_transparent_title_font_color_fallback() {
    // Dark canvas + transparent title_font_color falls back to crisp white ink.
    let mut dark = TimelineChart::from_json(
        r###"{
            "background_color": "#100C2A",
            "periods": [{"label": "Q1", "section": "Plan", "events": ["Ship"]}]
        }"###,
    )
    .unwrap();
    dark.title.font.color.a = 0;
    let dark_svg = dark.svg().unwrap();
    assert!(dark_svg.contains("fill=\"#FFFFFF\""), "{dark_svg}");
    assert!(!dark_svg.contains("fill-opacity=\"0\""), "{dark_svg}");

    // Light canvas + transparent title_font_color falls back to dark ink (#464646).
    let mut light = TimelineChart::from_json(
        r###"{
            "background_color": "#FFFFFF",
            "periods": [{"label": "Q1", "section": "Plan", "events": ["Ship"]}]
        }"###,
    )
    .unwrap();
    light.title.font.color.a = 0;
    let light_svg = light.svg().unwrap();
    assert!(light_svg.contains("fill=\"#1E293B\""), "{light_svg}");
    assert!(!light_svg.contains("fill-opacity=\"0\""), "{light_svg}");
}

#[test]
fn timeline_chart_subtitle_margin_in_natural_height() {
    let mut chart = TimelineChart::from_json(
        r#"{
            "title_text": "Roadmap",
            "sub_title_text": "Fiscal 2026",
            "periods": [
                {"label": "Q1", "events": ["Item 1", "Item 2", "Item 3"]}
            ]
        }"#,
    )
    .unwrap();
    let base_h = chart.natural_height();
    chart.sub_title.margin = Some(charts_rs::Margin {
        bottom: 36.0,
        ..Default::default()
    });
    let with_margin_h = chart.natural_height();
    assert!(
        (with_margin_h - base_h - 36.0).abs() < 0.5,
        "base={base_h}, with_margin={with_margin_h}"
    );
    chart.height = with_margin_h;
    let svg = chart.svg().unwrap();
    for part in svg.split("<rect").skip(1) {
        let head = &part[..part.find('>').unwrap()];
        if let (Some(yi), Some(hi)) = (head.find(" y=\""), head.find(" height=\"")) {
            let y: f32 = head[yi + 4..][..head[yi + 4..].find('"').unwrap()]
                .parse()
                .unwrap();
            let h: f32 = head[hi + 9..][..head[hi + 9..].find('"').unwrap()]
                .parse()
                .unwrap();
            assert!(
                y + h <= chart.height + 0.1,
                "rect bottom {} exceeds svg height {}",
                y + h,
                chart.height
            );
        }
    }
}
