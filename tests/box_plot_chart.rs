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

#[test]
fn box_plot_violin_extreme_outlier_tapers_and_zero_variance_trigger() {
    let outlier_svg = BoxPlotChart::from_json(
        r#"{
            "width": 460,
            "height": 340,
            "x_axis_data": ["Skewed"],
            "violin_series": [{"name": "Latency", "data": [[10, 11, 12, 13, 14, 15, 16, 17, 250]]}]
        }"#,
    )
    .unwrap()
    .svg()
    .unwrap();
    let poly = outlier_svg
        .split("<polygon")
        .nth(1)
        .expect("expected violin polygon");
    let pts_start = poly.find("points=\"").unwrap() + 8;
    let pts_end = pts_start + poly[pts_start..].find('"').unwrap();
    let pts: Vec<(f32, f32)> = poly[pts_start..pts_end]
        .split_whitespace()
        .map(|pair| {
            let (x, y) = pair.split_once(',').unwrap();
            (x.parse().unwrap(), y.parse().unwrap())
        })
        .collect();
    let min_y = pts.iter().map(|p| p.1).fold(f32::MAX, f32::min);
    let top_xs: Vec<f32> = pts
        .iter()
        .filter(|p| (p.1 - min_y).abs() < 0.2)
        .map(|p| p.0)
        .collect();
    let tip_span = top_xs.iter().copied().fold(f32::MIN, f32::max)
        - top_xs.iter().copied().fold(f32::MAX, f32::min);
    assert!(
        tip_span <= 1.0,
        "extreme outlier tip should taper cleanly instead of flat triangle cap: tip_span={tip_span}, top_xs={top_xs:?}"
    );
    let near_top_xs: Vec<f32> = pts
        .iter()
        .filter(|p| p.1 <= min_y + 18.0)
        .map(|p| p.0)
        .collect();
    let tail_span = near_top_xs.iter().copied().fold(f32::MIN, f32::max)
        - near_top_xs.iter().copied().fold(f32::MAX, f32::min);
    assert!(
        tail_span <= 6.0,
        "extreme outlier tail should be slender: tail_span={tail_span}"
    );

    // Zero-variance and 1-point violins with tooltip_show=true must emit .ct-trigger directly before .ct-tip.
    let zero_var_svg = BoxPlotChart::from_json(
        r#"{
            "tooltip_show": true,
            "x_axis_data": ["Const", "Single"],
            "violin_series": [{"name": "Flat", "data": [[10, 10, 10], [42]]}]
        }"#,
    )
    .unwrap()
    .svg()
    .unwrap();
    assert_eq!(
        2,
        zero_var_svg.matches("class=\"ct-trigger\"").count(),
        "{zero_var_svg}"
    );
    assert_eq!(
        2,
        zero_var_svg.matches("class=\"ct-tip\"").count(),
        "{zero_var_svg}"
    );
    for chunk in zero_var_svg.split("class=\"ct-trigger\"").skip(1) {
        let after_rect = chunk.split("</rect>").nth(1).unwrap_or("").trim_start();
        assert!(
            after_rect.starts_with("<text")
                && after_rect
                    .split('>')
                    .next()
                    .unwrap_or("")
                    .contains("class=\"ct-tip\""),
            "ct-tip must immediately follow ct-trigger for hover CSS: {chunk}"
        );
    }
}

#[test]
fn box_plot_violin_negative_floor_oscillation_covers_outliers() {
    fn parse_attr(tag: &str, name: &str) -> Option<f32> {
        let key = format!(" {name}=\"");
        let start = tag.find(&key)? + key.len();
        let end = start + tag[start..].find('"')?;
        tag[start..end].parse().ok()
    }

    let svg = BoxPlotChart::from_json(
        r#"{
            "width": 520,
            "height": 340,
            "x_axis_data": ["Low Outlier", "High Outlier"],
            "violin_series": [{
                "name": "Latency",
                "data": [
                    [-160, 10, 11, 12, 13, 14, 15, 16],
                    [10, 11, 12, 13, 14, 15, 16, 250]
                ]
            }]
        }"#,
    )
    .unwrap()
    .svg()
    .unwrap();

    let h_lines: Vec<f32> = svg
        .split("<line")
        .skip(1)
        .filter_map(|part| {
            let tag = &part[..part.find('>').unwrap()];
            let x1 = parse_attr(tag, "x1")?;
            let y1 = parse_attr(tag, "y1")?;
            let x2 = parse_attr(tag, "x2")?;
            let y2 = parse_attr(tag, "y2")?;
            if (y1 - y2).abs() < 0.1 && (x2 - x1).abs() > 50.0 {
                Some(y1)
            } else {
                None
            }
        })
        .collect();
    let grid_top = h_lines.iter().copied().fold(f32::MAX, f32::min);
    let grid_bottom = h_lines.iter().copied().fold(f32::MIN, f32::max);
    assert!(grid_bottom > grid_top + 50.0, "{h_lines:?}");

    let polys: Vec<_> = svg.split("<polygon").skip(1).collect();
    assert_eq!(2, polys.len(), "{svg}");
    for poly in polys {
        let pts_start = poly.find("points=\"").unwrap() + 8;
        let pts_end = pts_start + poly[pts_start..].find('"').unwrap();
        for pair in poly[pts_start..pts_end].split_whitespace() {
            let (_, y_str) = pair.split_once(',').unwrap();
            let y: f32 = y_str.parse().unwrap();
            assert!(
                y >= grid_top - 0.5 && y <= grid_bottom + 0.5,
                "violin vertex y={y} outside plot grid [{grid_top}..{grid_bottom}]\n{svg}"
            );
        }
    }

    for tick in ["-160", "0", "320"] {
        assert!(
            svg.split("<text").skip(1).any(|p| {
                let h = p.find('>').unwrap();
                let c = p.find("</text>").unwrap();
                p[h + 1..c].trim() == tick
            }),
            "missing tick `{tick}`\n{svg}"
        );
    }
}
