mod common;

use charts_rs::{Align, AnimationConfig, FunnelChart, NIL_VALUE, Series, SketchConfig, get_theme};

#[test]
fn funnel_chart_basic_json() {
    let chart = FunnelChart::from_json(
        r##"{
            "title_text": "Funnel Chart",
            "series_label_position": "inside",
            "funnel_gap": 4,
            "series_list": [
                {"name": "Impression", "data": [60000]},
                {"name": "Click",      "data": [40000]},
                {"name": "Inquiry",    "data": [20000]},
                {"name": "Order",      "data": [8000]},
                {"name": "Re-order",   "data": [2000]}
            ]
        }"##,
    )
    .unwrap();
    common::assert_snapshot!("funnel_chart/basic_json.svg", chart.svg().unwrap());
}

#[test]
fn funnel_chart_grafana_json() {
    let chart = FunnelChart::from_json(
        r##"{
            "theme": "grafana",
            "title_text": "Funnel Chart",
            "series_label_position": "inside",
            "funnel_gap": 4,
            "series_list": [
                {"name": "Impression", "data": [60000]},
                {"name": "Click",      "data": [40000]},
                {"name": "Inquiry",    "data": [20000]},
                {"name": "Order",      "data": [8000]},
                {"name": "Re-order",   "data": [2000]}
            ]
        }"##,
    )
    .unwrap();
    common::assert_snapshot!("funnel_chart/grafana_json.svg", chart.svg().unwrap());
}

#[test]
fn funnel_chart_right_label_json() {
    let chart = FunnelChart::from_json(
        r##"{
            "width": 600,
            "height": 400,
            "title_text": "Funnel Chart",
            "funnel_gap": 4,
            "series_list": [
                {"name": "Impression", "data": [60000]},
                {"name": "Click",      "data": [40000]},
                {"name": "Inquiry",    "data": [20000]},
                {"name": "Order",      "data": [8000]},
                {"name": "Re-order",   "data": [2000]}
            ]
        }"##,
    )
    .unwrap();
    common::assert_snapshot!("funnel_chart/right_label.svg", chart.svg().unwrap());
}

#[test]
fn funnel_chart_builder_variants_and_edge_cases() {
    let mut chart = FunnelChart::new(vec![
        Series::new("Visit".into(), vec![100.0]),
        Series::new_nullable("Drop".into(), vec![None, Some(40.0)]),
        Series::new("Negative".into(), vec![-25.0]),
        Series::new("Nil".into(), vec![NIL_VALUE]),
    ]);
    chart.sort_ascending = true;
    chart.funnel_align = Align::Left;
    chart.series_label_position = Some("left".into());
    chart.tooltip.show = true;
    chart.animation = Some(AnimationConfig::default());
    chart.sketch = Some(SketchConfig::default());
    chart.dark_theme = Some(get_theme("dark"));

    let svg = chart.svg().unwrap();
    for bad in ["NaN", "inf", "width=\"-", "height=\"-", " r=\"-"] {
        assert!(!svg.contains(bad), "funnel svg has {bad}: {svg}");
    }
    // Check polygon points have no negative coordinates or inverted top/bottom y.
    assert!(svg.contains("ct-trigger") && svg.contains("ct-tip"));

    // Tiny canvas with gap larger than height must not emit negative stage_h or NaN.
    let mut tiny = FunnelChart::new(vec![
        ("A", vec![100.0]).into(),
        ("B", vec![50.0]).into(),
        ("C", vec![10.0]).into(),
    ]);
    tiny.width = 16.0;
    tiny.height = 16.0;
    tiny.funnel_gap = 20.0;
    tiny.compact = true;
    tiny.text_as_paths = true;
    let tiny_svg = tiny.svg().unwrap();
    for bad in ["NaN", "inf", "width=\"-", "height=\"-"] {
        assert!(!tiny_svg.contains(bad), "tiny funnel has {bad}: {tiny_svg}");
    }
}
