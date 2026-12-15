mod common;

use charts_rs::{AnimationConfig, CalendarChart, Color, SketchConfig, get_theme};
use pretty_assertions::assert_eq;

#[test]
fn calendar_chart_basic_json() {
    let chart = CalendarChart::from_json(
        r##"{
            "start_date": "2024-01-01",
            "end_date": "2024-12-31",
            "title_text": "2024 Contributions",
            "cell_size": 11,
            "cell_gap": 2,
            "max_color": "#216e39",
            "min_color": "#ebedf0",
            "data": [
                ["2024-01-05", 2],
                ["2024-02-14", 8],
                ["2024-06-15", 9],
                ["2024-09-01", 4],
                ["2024-12-25", 10]
            ]
        }"##,
    )
    .unwrap();
    common::assert_snapshot!("calendar_chart/basic_json.svg", chart.svg().unwrap());
}

#[test]
fn calendar_chart_grafana_json() {
    let chart = CalendarChart::from_json(
        r##"{
            "theme": "grafana",
            "start_date": "2024-01-01",
            "end_date": "2024-12-31",
            "title_text": "2024 Contributions",
            "cell_size": 11,
            "cell_gap": 2,
            "max_color": "#216e39",
            "min_color": "#ebedf0",
            "data": [
                ["2024-01-05", 2],
                ["2024-02-14", 8],
                ["2024-06-15", 9],
                ["2024-09-01", 4],
                ["2024-12-25", 10]
            ]
        }"##,
    )
    .unwrap();
    common::assert_snapshot!("calendar_chart/grafana_json.svg", chart.svg().unwrap());
}

#[test]
fn calendar_chart_cell_dataset() {
    let chart = CalendarChart::from_json(
        r##"{
            "width": 300,
            "height": 140,
            "start_date": "2026-01-04",
            "end_date": "2026-01-10",
            "data": [["2026-01-05", 2], ["2026-01-07", 9]]
        }"##,
    )
    .unwrap();
    let svg = chart.svg().unwrap();

    // every day carries its date; only days that have data carry a value
    assert_eq!(7, svg.matches("data-date=").count());
    assert_eq!(2, svg.matches("data-value=").count());
    assert!(svg.contains(r#"data-date="2026-01-05" data-value="2""#));
    assert!(svg.contains(r#"data-date="2026-01-07" data-value="9""#));
    assert!(svg.contains(r#"data-date="2026-01-06"/>"#));
}

#[test]
fn calendar_chart_builder_scales_invalid_dates_and_edge_cases() {
    // Regression: impossible calendar days (e.g. Feb 31, Apr 31) must error cleanly, never panic.
    for bad_date in [
        "2024-02-31",
        "2023-02-29",
        "2024-04-31",
        "2024-13-01",
        "not-a-date",
    ] {
        let mut chart = CalendarChart::new(vec![], 2024);
        chart.start_date = bad_date.into();
        chart.end_date = "2024-03-05".into();
        assert!(chart.svg().is_err(), "{bad_date} must be rejected");
    }

    // Reversed range returns Err instead of panicking.
    let mut rev = CalendarChart::new(vec![], 2024);
    rev.start_date = "2024-05-10".into();
    rev.end_date = "2024-05-01".into();
    assert!(rev.svg().is_err());

    // Builder + stepped/threshold colors + extreme/non-finite values + features.
    let mut chart = CalendarChart::new(
        vec![
            ("2024-02-29".into(), 10.0), // leap day!
            ("2024-03-01".into(), -5.0),
            ("2024-03-02".into(), f32::NAN),
            ("2024-03-03".into(), f32::INFINITY),
        ],
        2024,
    );
    chart.start_date = "2024-02-26".into();
    chart.end_date = "2024-03-04".into();
    chart.colors = vec![Color::from("#e0f2fe"), Color::from("#0369a1")];
    chart.thresholds = vec![0.0, 5.0];
    chart.tooltip.show = true;
    chart.animation = Some(AnimationConfig::default());
    chart.sketch = Some(SketchConfig::default());
    chart.dark_theme = Some(get_theme("dark"));

    let svg = chart.svg().unwrap();
    for bad in ["NaN", "inf", "width=\"-", "height=\"-", " r=\"-"] {
        assert!(!svg.contains(bad), "calendar svg has {bad}: {svg}");
    }
    assert!(svg.contains("ct-trigger") && svg.contains("ct-tip"));
    assert!(svg.contains("@media (prefers-color-scheme: dark)"));
}
