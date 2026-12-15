mod common;

use charts_rs::{
    AnimationConfig, NIL_VALUE, SketchConfig, WaterfallChart, WaterfallData, get_theme,
};

#[test]
fn waterfall_chart_basic_json() {
    let chart = WaterfallChart::from_json(
        r#"{
            "title_text": "Waterfall Chart",
            "x_axis_data": ["Initial","Revenue","Services","Purchases","Marketing","Profit"],
            "data": [
                [900, false],
                [345, false],
                [393, false],
                [-108, false],
                [-154, false],
                [0, true]
            ]
        }"#,
    )
    .unwrap();
    common::assert_snapshot!("waterfall_chart/basic_json.svg", chart.svg().unwrap());
}

#[test]
fn waterfall_chart_grafana_json() {
    let chart = WaterfallChart::from_json(
        r#"{
            "theme": "grafana",
            "title_text": "Waterfall Chart",
            "x_axis_data": ["Initial","Revenue","Services","Purchases","Marketing","Profit"],
            "data": [
                [900, false],
                [345, false],
                [393, false],
                [-108, false],
                [-154, false],
                [0, true]
            ]
        }"#,
    )
    .unwrap();
    common::assert_snapshot!("waterfall_chart/grafana_json.svg", chart.svg().unwrap());
}

#[test]
fn waterfall_chart_builder_inverse_and_edge_cases() {
    // Builder + inverse y-axis + non-finite/NIL_VALUE deltas must emit zero negative sizes.
    let mut chart = WaterfallChart::new(
        vec![
            WaterfallData {
                value: 100.0,
                is_total: false,
            },
            WaterfallData {
                value: -40.0,
                is_total: false,
            },
            WaterfallData {
                value: f32::NAN,
                is_total: false,
            },
            WaterfallData {
                value: NIL_VALUE,
                is_total: false,
            },
            WaterfallData {
                value: 0.0,
                is_total: true,
            },
        ],
        vec![
            "Start".into(),
            "Loss".into(),
            "InvalidVal".into(),
            "Nil".into(),
            "Net".into(),
        ],
    );
    chart.tooltip.show = true;
    chart.animation = Some(AnimationConfig::default());
    chart.sketch = Some(SketchConfig::default());
    chart.dark_theme = Some(get_theme("dark"));

    let svg = chart.svg().unwrap();
    for bad in ["NaN", "inf", "width=\"-", "height=\"-", " r=\"-"] {
        assert!(!svg.contains(bad), "builder waterfall has {bad}: {svg}");
    }
    assert!(svg.contains("ct-trigger") && svg.contains("ct-tip"));

    // Inverse y-axis via JSON must produce valid non-negative bar heights.
    let inv = WaterfallChart::from_json(
        r#"{
            "y_axis_configs": [{"axis_inverse": true}],
            "tooltip_show": true,
            "x_axis_data": ["Start", "Loss", "Net"],
            "data": [[100, false], [-40, false], [0, true]]
        }"#,
    )
    .unwrap()
    .svg()
    .unwrap();
    for bad in ["NaN", "inf", "width=\"-", "height=\"-", " r=\"-"] {
        assert!(!inv.contains(bad), "inverse waterfall has {bad}: {inv}");
    }

    // Tiny canvas must not emit negative bar widths or heights.
    let mut tiny = WaterfallChart::new(
        vec![WaterfallData {
            value: 50.0,
            is_total: false,
        }],
        vec!["A".into()],
    );
    tiny.width = 12.0;
    tiny.height = 12.0;
    tiny.compact = true;
    tiny.text_as_paths = true;
    let tiny_svg = tiny.svg().unwrap();
    for bad in ["NaN", "inf", "width=\"-", "height=\"-"] {
        assert!(
            !tiny_svg.contains(bad),
            "tiny waterfall has {bad}: {tiny_svg}"
        );
    }
}
