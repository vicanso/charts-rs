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
