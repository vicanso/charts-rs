//! `axis_precision` sets the decimal places of the y axis labels, keeping
//! the zeros; without it the labels are as before.

use charts_rs::LineChart;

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
