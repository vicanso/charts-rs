mod common;

use charts_rs::{BoxPlotChart, ViolinSeries};

#[test]
fn box_plot_chart_basic_json() {
    let chart = BoxPlotChart::from_json(
        r##"{
            "title_text": "Box Plot",
            "x_axis_data": ["Cat A", "Cat B", "Cat C"],
            "box_series": [
                {"name": "Group 1", "data": [[3,10,18,28,40],[5,14,22,32,45],[1,8,15,24,35]]},
                {"name": "Group 2", "data": [[5,13,21,31,43],[2,9,17,26,38],[4,11,19,29,41]]}
            ]
        }"##,
    )
    .unwrap();
    common::assert_snapshot!("box_plot_chart/basic_json.svg", chart.svg().unwrap());
}

#[test]
fn box_plot_chart_grafana_json() {
    let chart = BoxPlotChart::from_json(
        r##"{
            "theme": "grafana",
            "title_text": "Box Plot",
            "x_axis_data": ["Cat A", "Cat B", "Cat C"],
            "box_series": [
                {"name": "Group 1", "data": [[3,10,18,28,40],[5,14,22,32,45],[1,8,15,24,35]]},
                {"name": "Group 2", "data": [[5,13,21,31,43],[2,9,17,26,38],[4,11,19,29,41]]}
            ]
        }"##,
    )
    .unwrap();
    common::assert_snapshot!("box_plot_chart/grafana_json.svg", chart.svg().unwrap());
}

#[test]
fn box_plot_violin_json() {
    let chart =
        BoxPlotChart::from_json(include_str!("../asset/box_plot_chart/violin.json")).unwrap();
    let svg = chart.svg().unwrap();
    assert_eq!(
        8,
        svg.matches("<polygon").count(),
        "expected 8 violin polygons"
    );
    // 2 legend circles + 8 median dots
    assert_eq!(
        10,
        svg.matches("<circle").count(),
        "expected 8 median dots plus 2 legend circles"
    );
    common::assert_snapshot!("box_plot_chart/violin_json.svg", svg);
}

#[test]
fn box_plot_violin_options_and_builder() {
    let built = BoxPlotChart::new_violin(
        vec![ViolinSeries::new(
            "Sample",
            vec![vec![10.0, 12.0, 14.0, 15.0, 22.0, 24.0, 25.0]],
        )],
        vec!["A".to_string()],
    );
    let built_svg = built.svg().unwrap();
    assert_eq!(1, built_svg.matches("<polygon").count());
    assert_eq!(2, built_svg.matches("<circle").count());

    let styled_boxes = BoxPlotChart::from_json(
        r##"{
            "x_axis_data": ["Cat A", "Cat B"],
            "box_style": "violin",
            "box_series": [{"name": "G1", "data": [[3,10,18,28,40],[5,14,22,32,45]]}]
        }"##,
    )
    .unwrap()
    .svg()
    .unwrap();
    assert_eq!(2, styled_boxes.matches("<polygon").count());
    assert_eq!(3, styled_boxes.matches("<circle").count());

    let no_inner = BoxPlotChart::from_json(
        r##"{
            "legend_show": false,
            "x_axis_data": ["Cat A"],
            "inner_box_show": false,
            "violin_series": [{"name": "S", "data": [[10,12,13,14,22,25,28]]}]
        }"##,
    )
    .unwrap()
    .svg()
    .unwrap();
    assert_eq!(1, no_inner.matches("<polygon").count());
    assert!(!no_inner.contains("<circle"));

    let auto_bw = BoxPlotChart::from_json(
        r##"{
            "x_axis_data": ["Cat A"],
            "violin_series": [{"name": "S", "data": [[10,12,13,14,22,25,28,40,42]]}]
        }"##,
    )
    .unwrap()
    .svg()
    .unwrap();
    let custom_bw = BoxPlotChart::from_json(
        r##"{
            "x_axis_data": ["Cat A"],
            "bandwidth": 5.0,
            "violin_series": [{"name": "S", "data": [[10,12,13,14,22,25,28,40,42]]}]
        }"##,
    )
    .unwrap()
    .svg()
    .unwrap();
    assert_ne!(auto_bw, custom_bw);

    let with_tip = BoxPlotChart::from_json(
        r##"{
            "x_axis_data": ["Cat A"],
            "tooltip_show": true,
            "violin_series": [{"name": "S", "data": [[10,12,15,18,22]]}]
        }"##,
    )
    .unwrap()
    .svg()
    .unwrap();
    assert!(with_tip.contains("data-median="));
    assert!(with_tip.contains("ct-tip"));

    let degenerate = BoxPlotChart::new_violin(
        vec![ViolinSeries::new(
            "Edge",
            vec![vec![10.0, 10.0, 10.0], vec![]],
        )],
        vec!["Const".to_string(), "Empty".to_string()],
    )
    .svg()
    .unwrap();
    assert!(!degenerate.contains("NaN"));
    assert!(degenerate.starts_with("<svg"));
}
