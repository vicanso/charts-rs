//! KPI / stat cards showing big figures, period-over-period deltas, and
//! optional sparklines.
mod common;

use charts_rs::{NIL_VALUE, StatChart, StatItem};

fn texts(svg: &str) -> Vec<String> {
    svg.split("<text")
        .skip(1)
        .map(|tag| {
            let start = tag.find('>').unwrap() + 1;
            let end = tag.find("</text>").unwrap();
            tag[start..end].trim().to_string()
        })
        .collect()
}

#[test]
fn stat_chart_basic_json() {
    let chart = StatChart::from_json(include_str!("../asset/stat_chart/basic.json")).unwrap();
    assert_eq!(4, chart.items.len());
    common::assert_snapshot!("stat_chart/basic_json.svg", chart.svg().unwrap());
}

#[test]
fn stat_chart_dark_json() {
    let dark_json = include_str!("../asset/stat_chart/basic.json").replacen(
        '{',
        "{\n  \"theme\": \"dark\",",
        1,
    );
    let chart = StatChart::from_json(&dark_json).unwrap();
    common::assert_snapshot!("stat_chart/dark_json.svg", chart.svg().unwrap());
}

#[test]
fn stat_chart_columns_wrap() {
    let items: Vec<StatItem> = vec![
        ("A", 10.0).into(),
        ("B", 20.0).into(),
        ("C", 30.0).into(),
        ("D", 40.0).into(),
    ];
    let one_row = StatChart::new(items.clone());
    let mut two_cols = StatChart::new(items);
    two_cols.columns = 2;

    assert!(two_cols.natural_height() > one_row.natural_height());
    two_cols.height = two_cols.natural_height();
    let svg = two_cols.svg().unwrap();
    assert!(svg.contains("A") && svg.contains("D"));
}

#[test]
fn stat_chart_natural_height() {
    let auto = StatChart::from_json(
        r#"{"items":[{"label":"Orders","value":120},{"label":"Revenue","value":990}]}"#,
    )
    .unwrap();
    assert_eq!(auto.height, auto.natural_height());

    let fixed = StatChart::from_json(
        r#"{"height":260,"items":[{"label":"Orders","value":120},{"label":"Revenue","value":990}]}"#,
    )
    .unwrap();
    assert_eq!(fixed.height, 260.0);
}

#[test]
fn stat_chart_delta_colors_and_nil() {
    let chart = StatChart::new(vec![
        StatItem {
            label: "Up".to_string(),
            value: 100.0,
            delta: Some(5.2),
            ..Default::default()
        },
        StatItem {
            label: "Down".to_string(),
            value: 80.0,
            delta: Some(-3.1),
            ..Default::default()
        },
        StatItem::from(("Missing", NIL_VALUE)),
    ]);
    let svg = chart.svg().unwrap();
    assert!(svg.contains(&chart.up_color.hex()));
    assert!(svg.contains(&chart.down_color.hex()));
    assert!(texts(&svg).iter().any(|t| t == "-"));
}

#[test]
fn stat_chart_tooltip() {
    let mut chart = StatChart::new(vec![StatItem {
        label: "Orders".to_string(),
        value: 3204.0,
        delta: Some(12.5),
        ..Default::default()
    }]);
    chart.tooltip.show = true;
    let svg = chart.svg().unwrap();
    assert!(svg.contains("<title>"));
}
