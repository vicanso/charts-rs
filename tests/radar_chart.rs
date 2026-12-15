mod common;

use charts_rs::{
    AnimationConfig, NIL_VALUE, RadarChart, RadarIndicator, Series, SketchConfig, get_theme,
};

#[test]
fn radar_chart() {
    let radar_chart = RadarChart::from_json(
        r###"{
        "series_list": [
            {
                "name": "Allocated Budget",
                "data": [4200.0, 3000.0, 20000.0, 35000.0, 50000.0, 18000.0]
            },
            {
                "name": "Actual Spending",
                "data": [5000.0, 14000.0, 28000.0, 26000.0, 42000.0, 21000.0]
            }
        ],
        "indicators": [
            {
                "name": "Sales",
                "max": 6500
            },
            {
                "name": "Administration",
                "max": 16000
            },
            {
                "name": "Information Technology",
                "max": 30000
            },
            {
                "name": "Customer Support",
                "max": 38000
            },
            {
                "name": "Development",
                "max": 52000
            },
            {
                "name": "Marketing",
                "max": 25000
            }
        ]
    }"###,
    )
    .unwrap();

    common::assert_snapshot!("radar_chart/basic_json.svg", radar_chart.svg().unwrap());
}

#[test]
fn radar_chart_builder_circle_features_and_edge_cases() {
    let mut chart = RadarChart::new(
        vec![
            Series::new_nullable(
                "A".into(),
                vec![Some(-f32::MAX), Some(f32::MAX), None, Some(f32::NAN)],
            ),
            Series::new("B".into(), vec![0.0, NIL_VALUE, 50.0, f32::INFINITY]),
        ],
        vec![
            RadarIndicator {
                name: "Extreme".into(),
                min: -f32::MAX,
                max: f32::MAX,
            },
            RadarIndicator {
                name: "Flat".into(),
                min: 10.0,
                max: 10.0,
            },
            RadarIndicator {
                name: "Normal".into(),
                min: 0.0,
                max: 100.0,
            },
            RadarIndicator {
                name: "Zero".into(),
                min: 0.0,
                max: 0.0,
            },
        ],
    );
    chart.visual_center = true;
    chart.tooltip.show = true;
    chart.animation = Some(AnimationConfig::default());
    chart.sketch = Some(SketchConfig::default());
    chart.dark_theme = Some(get_theme("dark"));
    chart.compact = true;

    let svg = chart.svg().unwrap();
    for bad in ["NaN", "inf", "width=\"-", "height=\"-", " r=\"-"] {
        assert!(!svg.contains(bad), "radar svg has {bad}: {svg}");
    }
    assert!(svg.contains("ct-trigger") && svg.contains("ct-tip"));
    assert!(svg.contains("@media (prefers-color-scheme: dark)"));

    // Empty indicators and circle grid via JSON.
    let circle_svg = RadarChart::from_json(
        r#"{"shape":"circle","series_fill":true,"indicators":[{"name":"A","max":10},{"name":"B","max":10},{"name":"C","max":10}],"series_list":[{"name":"S","data":[5,8,3]}]}"#,
    )
    .unwrap()
    .svg()
    .unwrap();
    assert!(circle_svg.contains("<circle"));
}
