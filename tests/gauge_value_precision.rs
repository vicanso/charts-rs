//! `value_precision` sets the decimal places of the series values a gauge
//! writes, keeping the zeros: the value in the center, the list of values of
//! several pointers, and the list inside `multi_ring`. Outer scale tick labels
//! stay compact. Without it series values are formatted with at most one
//! decimal and no trailing zero.

use charts_rs::GaugeChart;

fn has(svg: &str, text: &str) -> bool {
    svg.contains(&format!(">\n{text}\n</text>"))
}

fn gauge(extra: &str, data: &str) -> String {
    GaugeChart::from_json(&format!(
        r#"{{"min": 0, "max": 100, "series_list": [{data}]{extra}}}"#
    ))
    .unwrap()
    .svg()
    .unwrap()
}

const ONE: &str = r#"{"name": "cpu", "data": [94.3]}"#;

#[test]
fn without_a_precision_the_values_are_as_before() {
    let svg = gauge("", ONE);
    assert!(has(&svg, "94.3"), "{svg}");
    assert!(has(&svg, "0"), "{svg}");
    assert!(has(&svg, "100"), "{svg}");

    let svg = gauge("", r#"{"name": "cpu", "data": [94.04]}"#);
    assert!(has(&svg, "94"), "{svg}");
    assert!(!has(&svg, "94.0"), "{svg}");
}

#[test]
fn the_center_value_takes_the_precision_while_scale_labels_stay_compact() {
    let svg = gauge(r#", "value_precision": 2"#, ONE);
    assert!(has(&svg, "94.30"), "{svg}");
    assert!(!has(&svg, "94.3"), "{svg}");
    for scale in ["0", "20", "100"] {
        assert!(has(&svg, scale), "{scale} is not in {svg}");
    }
    assert!(!svg.contains("0.00"), "{svg}");
    assert!(!svg.contains("100.00"), "{svg}");
}

#[test]
fn a_precision_of_zero_writes_whole_numbers() {
    let svg = gauge(r#", "value_precision": 0"#, ONE);
    assert!(has(&svg, "94"), "{svg}");
}

#[test]
fn the_precision_applies_before_the_formatter() {
    let svg = gauge(r#", "value_precision": 1, "value_formatter": "{c} %""#, ONE);
    assert!(has(&svg, "94.3 %"), "{svg}");
    let svg = gauge(
        r#", "value_precision": 1, "value_formatter": "{c} %""#,
        r#"{"name": "cpu", "data": [94]}"#,
    );
    assert!(has(&svg, "94.0 %"), "{svg}");
}

#[test]
fn every_pointer_in_the_list_takes_the_precision() {
    let svg = gauge(
        r#", "value_precision": 2"#,
        r#"{"name": "cpu", "data": [94.3]}, {"name": "mem", "data": [61]}"#,
    );
    assert!(has(&svg, "cpu: 94.30"), "{svg}");
    assert!(has(&svg, "mem: 61.00"), "{svg}");
}

#[test]
fn out_of_range_value_precision_is_rejected() {
    let err = GaugeChart::from_json(&format!(
        r#"{{"min": 0, "max": 100, "value_precision": 21, "series_list": [{ONE}]}}"#
    ))
    .unwrap_err()
    .to_string();
    assert!(
        err.contains("value_precision") && err.contains("20"),
        "{err}"
    );
}

#[test]
fn negative_zero_never_emits_minus_sign() {
    let svg = GaugeChart::from_json(
        r#"{"min": -10, "max": 10, "value_precision": 2, "series_list": [{"name": "delta", "data": [-0.001]}]}"#,
    )
    .unwrap()
    .svg()
    .unwrap();
    assert!(has(&svg, "0.00"), "{svg}");
    assert!(!svg.contains("-0.00"), "{svg}");

    let svg = GaugeChart::from_json(
        r#"{"min": -10, "max": 10, "series_list": [{"name": "delta", "data": [-0.04]}]}"#,
    )
    .unwrap()
    .svg()
    .unwrap();
    assert!(has(&svg, "0"), "{svg}");
    assert!(!has(&svg, "-0"), "{svg}");
    assert!(!svg.contains("-0"), "{svg}");
}

#[test]
fn multi_ring_values_take_the_precision() {
    let svg = gauge(
        r#", "multi_ring": true, "value_precision": 2, "value_formatter": "{c}%""#,
        r#"{"name": "cpu", "data": [94.3]}, {"name": "mem", "data": [61]}"#,
    );
    assert!(has(&svg, "cpu 94.30%"), "{svg}");
    assert!(has(&svg, "mem 61.00%"), "{svg}");
}
