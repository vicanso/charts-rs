//! `value_precision` sets the decimal places of the values a gauge writes,
//! keeping the zeros: the value in the center, the list of values of several
//! pointers, and the min / max labels. Without it they are as before.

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
}

#[test]
fn the_center_value_and_the_labels_take_the_precision() {
    let svg = gauge(r#", "value_precision": 2"#, ONE);
    for text in ["94.30", "0.00", "100.00"] {
        assert!(has(&svg, text), "{text} is not in {svg}");
    }
    assert!(!has(&svg, "94.3"), "{svg}");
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
    assert!(svg.contains("94.30"), "{svg}");
    assert!(svg.contains("61.00"), "{svg}");
}
