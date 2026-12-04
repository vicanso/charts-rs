//! `axis_precision` sets the decimal places of the y axis labels, keeping
//! the zeros; without it the labels are as before.

use charts_rs::{LineChart, ParallelChart};

fn has(svg: &str, text: &str) -> bool {
    svg.contains(&format!(">\n{text}\n</text>"))
}

const RATE: &str = r#""x_axis_data": ["Mon", "Tue", "Wed"],
    "series_list": [{"name": "rate", "data": [72.25, 72.5, 73.0]}]"#;

fn chart(axis: &str) -> String {
    LineChart::from_json(&format!(
        r#"{{{RATE}, "y_axis_configs": [{{"axis_min": 72, "axis_max": 73, "axis_split_number": 4{axis}}}]}}"#
    ))
    .unwrap()
    .svg()
    .unwrap()
}

#[test]
fn the_y_axis_labels_take_the_precision() {
    let svg = chart("");
    assert!(has(&svg, "72.2"), "{svg}");
    assert!(has(&svg, "73"), "{svg}");

    let svg = chart(r#", "axis_precision": 2"#);
    for label in ["72.00", "72.25", "72.50", "72.75", "73.00"] {
        assert!(has(&svg, label), "{label} is not in {svg}");
    }
    assert!(!has(&svg, "72.2"), "{svg}");
}

#[test]
fn the_precision_applies_before_the_formatter() {
    let svg = chart(r#", "axis_precision": 1, "axis_formatter": "{c} %""#);
    assert!(has(&svg, "72.5 %"), "{svg}");
    assert!(has(&svg, "73.0 %"), "{svg}");
}

#[test]
fn out_of_range_axis_precision_is_rejected() {
    let err = LineChart::from_json(&format!(
        r#"{{{RATE}, "y_axis_configs": [{{"axis_precision": 21}}]}}"#
    ))
    .unwrap_err()
    .to_string();
    assert!(
        err.contains("axis_precision") && err.contains("20"),
        "{err}"
    );
}

#[test]
fn zero_crossing_axis_precision_never_emits_negative_zero() {
    let svg = LineChart::from_json(
        r#"{
            "x_axis_data": ["A", "B", "C"],
            "series_list": [{"name": "delta", "data": [-0.5, 0.0, 0.5]}],
            "y_axis_configs": [{"axis_min": -0.6, "axis_max": 0.6, "axis_split_number": 6, "axis_precision": 2}]
        }"#,
    )
    .unwrap()
    .svg()
    .unwrap();
    assert!(has(&svg, "0.00"), "{svg}");
    assert!(!has(&svg, "-0.00"), "{svg}");
    assert!(!svg.contains("-0.00"), "{svg}");
}

#[test]
fn parallel_chart_y_axis_configs_apply_precision() {
    let svg = ParallelChart::from_json(
        r#"{
            "x_axis_data": ["Price", "Weight", "Volume"],
            "y_axis_configs": [
                {"axis_min": 0, "axis_max": 2000, "axis_formatter": "${c}", "axis_precision": 2},
                {"axis_precision": 1},
                {"axis_formatter": "{t}", "axis_precision": 2}
            ],
            "series_list": [
                {"name": "A", "data": [1200, 1.0, 1500]},
                {"name": "B", "data": [700, 2.5, 2000]}
            ]
        }"#,
    )
    .unwrap()
    .svg()
    .unwrap();
    assert!(has(&svg, "$2000.00"), "{svg}");
    assert!(has(&svg, "$0.00"), "{svg}");
    assert!(has(&svg, "2.5"), "{svg}");
    assert!(has(&svg, "1.0"), "{svg}");
    assert!(!has(&svg, "1"), "{svg}");
    assert!(has(&svg, "2,000"), "{svg}");
    assert!(has(&svg, "1,500"), "{svg}");
}
