mod common;

use charts_rs::{AnimationConfig, SketchConfig, SunburstData, TreemapChart, get_theme};

#[test]
fn treemap_chart_basic_json() {
    let chart = TreemapChart::from_json(
        r##"{
            "title_text": "Disk Usage",
            "item_gap": 3,
            "series_list": [
                {"name": "nodeExcel", "data": [600]},
                {"name": "nodePPT",   "data": [500]},
                {"name": "nodeDoc",   "data": [400]},
                {"name": "nodeWeb",   "data": [300]},
                {"name": "nodeWord",  "data": [200]},
                {"name": "nodeOther", "data": [100]}
            ]
        }"##,
    )
    .unwrap();
    common::assert_snapshot!("treemap_chart/basic_json.svg", chart.svg().unwrap());
}

#[test]
fn treemap_chart_grafana_json() {
    let chart = TreemapChart::from_json(
        r##"{
            "theme": "grafana",
            "title_text": "Disk Usage",
            "item_gap": 3,
            "series_list": [
                {"name": "nodeExcel", "data": [600]},
                {"name": "nodePPT",   "data": [500]},
                {"name": "nodeDoc",   "data": [400]},
                {"name": "nodeWeb",   "data": [300]},
                {"name": "nodeWord",  "data": [200]},
                {"name": "nodeOther", "data": [100]}
            ]
        }"##,
    )
    .unwrap();
    common::assert_snapshot!("treemap_chart/grafana_json.svg", chart.svg().unwrap());
}

#[test]
fn treemap_chart_hierarchy_headers_overflow_and_edge_cases() {
    let leaf = |name: &str, value: f32| SunburstData {
        name: name.into(),
        value,
        children: vec![],
        color: None,
    };
    let mut chart = TreemapChart::new(vec![]);
    chart.series_data = vec![
        SunburstData {
            name: "Group A".into(),
            value: 0.0,
            color: None,
            children: vec![
                leaf("Big", 60.0),
                leaf("Small", 25.0),
                leaf("Zero", 0.0),
                leaf("Negative", -10.0),
                leaf("BadNaN", f32::NAN),
            ],
        },
        leaf("Group B", 40.0),
    ];
    chart.show_group_header = true;
    chart.group_header_height = 22.0;
    chart.tooltip.show = true;
    chart.animation = Some(AnimationConfig::default());
    chart.sketch = Some(SketchConfig::default());
    chart.dark_theme = Some(get_theme("dark"));

    let svg = chart.svg().unwrap();
    for bad in ["NaN", "inf", "width=\"-", "height=\"-", " r=\"-"] {
        assert!(!svg.contains(bad), "treemap svg has {bad}: {svg}");
    }
    assert!(svg.contains("Group A"));
    assert!(svg.contains("ct-trigger") && svg.contains("ct-tip"));

    // Overflowing f32::MAX siblings + INFINITY leaf must stay finite.
    let mut overflow = TreemapChart::new(vec![]);
    overflow.series_data = vec![
        leaf("Max1", f32::MAX),
        leaf("Max2", f32::MAX),
        leaf("Inf", f32::INFINITY),
        leaf("NaN", f32::NAN),
    ];
    overflow.compact = true;
    overflow.text_as_paths = true;
    let ov_svg = overflow.svg().unwrap();
    for bad in ["NaN", "inf", "width=\"-", "height=\"-"] {
        assert!(
            !ov_svg.contains(bad),
            "overflow treemap has {bad}: {ov_svg}"
        );
    }
}
