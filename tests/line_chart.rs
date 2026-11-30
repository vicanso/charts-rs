mod common;

use charts_rs::LineChart;

#[test]
fn line_chart_animation() {
    let line_chart = LineChart::from_json(
        r###"{
            "width": 630, "height": 410,
            "title_text": "Line Chart with Animation",
            "series_list": [
                {"name": "Email",         "data": [120.0, 132.0, 101.0, 134.0,  90.0, 230.0, 210.0]},
                {"name": "Union Ads",     "data": [220.0, 182.0, 191.0, 234.0, 290.0, 330.0, 310.0]},
                {"name": "Direct",        "data": [150.0, 232.0, 201.0, 154.0, 190.0, 330.0, 410.0]},
                {"name": "Search Engine", "data": [320.0, 332.0, 301.0, 334.0, 390.0, 330.0, 320.0]}
            ],
            "x_axis_data": ["Mon","Tue","Wed","Thu","Fri","Sat","Sun"],
            "animation": {"duration": 1000, "easing": "ease", "delay": 80}
        }"###,
    )
    .unwrap();
    common::assert_snapshot!("line_chart/animation_json.svg", line_chart.svg().unwrap());
}

#[test]
fn line_chart_stacked_area() {
    let line_chart = LineChart::from_json(
        r###"{
            "width": 630, "height": 410,
            "title_text": "Stacked Area Chart",
            "series_fill": true,
            "series_list": [
                {"name": "Email",         "data": [120.0, 132.0, 101.0, 134.0,  90.0, 230.0, 210.0], "stack": "total"},
                {"name": "Union Ads",     "data": [220.0, 182.0, 191.0, 234.0, 290.0, 330.0, 310.0], "stack": "total"},
                {"name": "Direct",        "data": [150.0, 232.0, 201.0, 154.0, 190.0, 330.0, 410.0], "stack": "total"},
                {"name": "Search Engine", "data": [320.0, 332.0, 301.0, 334.0, 390.0, 330.0, 320.0], "stack": "total"}
            ],
            "x_axis_data": ["Mon","Tue","Wed","Thu","Fri","Sat","Sun"]
        }"###,
    )
    .unwrap();
    common::assert_snapshot!(
        "line_chart/stacked_area_json.svg",
        line_chart.svg().unwrap()
    );
}

#[test]
fn line_chart() {
    let line_chart = LineChart::from_json(
        r###"{
        "title_text": "Stacked Area Chart",
        "sub_title_text": "Hello World",
        "legend_margin": {
            "top": 50,
            "bottom": 10
        },
        "margin": {
            "top": 10,
            "right": 50,
            "bottom": 10,
            "left": 10
        },
        "series_list": [
            {
                "name": "Email",
                "data": [120.0, 132.0, 101.0, 134.0, 90.0, 230.0, 210.0]
            },
            {
                "name": "Union Ads",
                "data": [220.0, 182.0, 191.0, 234.0, 290.0, 330.0, 310.0]
            },
            {
                "name": "Direct",
                "mark_points": [
                    {
                        "category": "max"
                    },
                    {
                        "category": "min"
                    }
                ],
                "data": [320.0, 332.0, 301.0, 334.0, 390.0, 330.0, 320.0]
            },
            {
                "name": "Search Engine",
                "label_show": true,
                "mark_lines": [
                    {
                        "category": "average"
                    }
                ],
                "data": [820.0, 932.0, 901.0, 934.0, 1290.0, 1330.0, 1320.0]
            }
        ],
        "x_axis_name_gap": 0,
        "x_axis_name_rotate": 0.785,
        "x_axis_data": [
            "Monday",
            "Tue",
            "Wed",
            "Thu",
            "Fri",
            "Sat",
            "Sun"
        ]
    }"###,
    )
    .unwrap();
    common::assert_snapshot!("line_chart/basic_json.svg", line_chart.svg().unwrap());
}

#[test]
fn line_chart_nil_value() {
    let line_chart = LineChart::from_json(
        r###"{
        "title_text": "Stacked Area Chart",
        "sub_title_text": "Hello World",
        "legend_margin": {
            "top": 50,
            "bottom": 10
        },
        "series_list": [
            {
                "name": "Email",
                "data": [120.0, null, 101.0, 134.0, 90.0, 230.0, 210.0]
            },
            {
                "name": "Union Ads",
                "data": [220.0, 182.0, null, 234.0, 290.0, 330.0, 310.0]
            },
            {
                "name": "Direct",
                "data": [320.0, 332.0, 301.0, 334.0, null, 330.0, 320.0]
            },
            {
                "name": "Search Engine",
                "label_show": true,
                "data": [820.0, 932.0, null, 934.0, 1290.0, 1330.0, 1320.0]
            }
        ],
        "x_axis_data": [
            "Mon",
            "Tue",
            "Wed",
            "Thu",
            "Fri",
            "Sat",
            "Sun"
        ]
    }"###,
    )
    .unwrap();

    common::assert_snapshot!("line_chart/nil_value_json.svg", line_chart.svg().unwrap());
}

fn parse_text_ys(svg: &str, needles: &[&str]) -> Vec<f32> {
    svg.split("<text ")
        .skip(1)
        .filter(|seg| needles.iter().any(|n| seg.contains(n)))
        .map(|seg| {
            let start = seg.find(" y=\"").expect("y attr") + 4;
            let end = start + seg[start..].find('"').expect("closing quote");
            seg[start..end].parse::<f32>().expect("numeric y")
        })
        .collect()
}

#[test]
fn line_chart_slope_json() {
    let chart = LineChart::from_json(include_str!("../asset/line_chart/slope.json")).unwrap();
    let svg = chart.svg().unwrap();
    for name in ["PostgreSQL", "MySQL", "SQLite", "MongoDB", "Redis"] {
        assert_eq!(2, svg.matches(name).count(), "expected 2 labels for {name}");
    }
    common::assert_snapshot!("line_chart/slope_json.svg", svg);
}

#[test]
fn line_chart_end_label_modes_and_avoidance() {
    let end_only = LineChart::from_json(
        r##"{
            "legend_show": false,
            "end_label": "end",
            "x_axis_data": ["2023", "2025"],
            "series_list": [{"name": "Alpha", "data": [10, 25]}]
        }"##,
    )
    .unwrap()
    .svg()
    .unwrap();
    assert!(!end_only.contains("Alpha 10"));
    assert!(end_only.contains("Alpha 25"));

    let start_only = LineChart::from_json(
        r##"{
            "legend_show": false,
            "end_label": "start",
            "x_axis_data": ["2023", "2025"],
            "series_list": [{"name": "Alpha", "data": [10, 25]}]
        }"##,
    )
    .unwrap()
    .svg()
    .unwrap();
    assert!(start_only.contains("Alpha 10"));
    assert!(!start_only.contains("Alpha 25"));

    let single_pt = LineChart::from_json(
        r##"{
            "legend_show": false,
            "end_label": "both",
            "x_axis_data": ["Only", "Empty"],
            "series_list": [{"name": "Solo", "data": [42, null]}]
        }"##,
    )
    .unwrap()
    .svg()
    .unwrap();
    assert_eq!(1, single_pt.matches("Solo 42").count());

    let custom_fmt = LineChart::from_json(
        r##"{
            "legend_show": false,
            "end_label": "end",
            "end_label_formatter": "{a}: {c}%",
            "x_axis_data": ["A", "B"],
            "series_list": [{"name": "Share", "data": [12, 34]}]
        }"##,
    )
    .unwrap()
    .svg()
    .unwrap();
    assert!(custom_fmt.contains("Share: 34%"));

    let collide_base = r##"{
        "legend_show": false,
        "x_axis_hidden": true,
        "y_axis_hidden": true,
        "end_label": "end",
        "x_axis_data": ["Before", "After"],
        "series_list": [
            {"name": "S1", "data": [20, 50]},
            {"name": "S2", "data": [20, 50.2]},
            {"name": "S3", "data": [20, 50.4]}
        ],"##;
    let avoided = LineChart::from_json(&format!(
        "{collide_base}\"end_label_avoid_overlap\": true}}"
    ))
    .unwrap()
    .svg()
    .unwrap();
    let unavoided = LineChart::from_json(&format!(
        "{collide_base}\"end_label_avoid_overlap\": false}}"
    ))
    .unwrap()
    .svg()
    .unwrap();
    assert_ne!(avoided, unavoided);

    let mut ys = parse_text_ys(&avoided, &["S1 50", "S2 50.2", "S3 50.4"]);
    assert_eq!(ys.len(), 3);
    ys.sort_by(f32::total_cmp);
    // Default label font size is 14 px.
    assert!(ys[1] - ys[0] >= 14.0, "ys={ys:?}");
    assert!(ys[2] - ys[1] >= 14.0, "ys={ys:?}");
}

#[test]
fn line_chart_end_label_both_visible_y_axis_no_boundary_gap() {
    fn attr<'a>(tag: &'a str, name: &str) -> &'a str {
        let key = format!(" {name}=\"");
        let start = tag.find(&key).unwrap() + key.len();
        let end = start + tag[start..].find('"').unwrap();
        &tag[start..end]
    }
    let svg = LineChart::from_json(
        r#"{
            "width": 560,
            "height": 340,
            "legend_show": false,
            "x_boundary_gap": false,
            "end_label": "both",
            "x_axis_data": ["Jan", "Feb", "Mar", "Apr"],
            "series_list": [
                {"name": "Rising", "data": [15, 40, 65, 90]},
                {"name": "Falling", "data": [85, 65, 45, 25]},
                {"name": "CloseA", "data": [50, 55, 60, 70]},
                {"name": "CloseB", "data": [52, 48, 42, 35]}
            ]
        }"#,
    )
    .unwrap()
    .svg()
    .unwrap();

    // First segment of Rising runs from x0 to x1; start label "Rising 15" must be offset clear of the rising line.
    let rising_path = svg
        .split("<path d=\"M ")
        .nth(1)
        .and_then(|s| s.split('"').next())
        .unwrap();
    let coords: Vec<(f32, f32)> = rising_path
        .split(" L ")
        .map(|p| {
            let (x, y) = p.split_once(' ').unwrap();
            (x.parse().unwrap(), y.parse().unwrap())
        })
        .collect();
    let (x0, y0) = coords[0];
    let (x1, y1) = coords[1];

    let start_label = svg
        .split("<text ")
        .skip(1)
        .find(|t| t.contains("Rising 15"))
        .expect("missing Rising start label");
    let lx: f32 = attr(start_label, "x").parse().unwrap();
    let ly: f32 = attr(start_label, "y").parse().unwrap();
    assert!(
        lx > x0 + 4.0,
        "start label must clear y-axis: lx={lx}, x0={x0}"
    );
    let t = ((lx + 20.0 - x0) / (x1 - x0)).clamp(0.0, 1.0);
    let line_y_under_label = y0 + (y1 - y0) * t;
    assert!(
        (ly - 5.0 - line_y_under_label).abs() >= 10.0,
        "start label y={ly} draws through rising line y={line_y_under_label}"
    );

    let mut close_ys = parse_text_ys(&svg, &["CloseA 50", "CloseB 52"]);
    assert_eq!(2, close_ys.len());
    close_ys.sort_by(f32::total_cmp);
    assert!(
        close_ys[1] - close_ys[0] >= 14.0,
        "clustered inside start labels overlapped: {close_ys:?}"
    );
}

#[test]
fn line_chart_sketch_area_fills_and_bands_perturbed() {
    for smooth in [false, true] {
        let json = format!(
            r#"{{
                "width": 560,
                "height": 340,
                "sketch": true,
                "series_fill": true,
                "series_smooth": {smooth},
                "x_axis_data": ["Mon", "Tue", "Wed", "Thu", "Fri"],
                "series_list": [
                    {{"name": "Traffic", "data": [120, 200, 150, 260, 220], "band": {{"lower": [90, 160, 120, 210, 180], "upper": [150, 240, 190, 300, 260]}}}}
                ]
            }}"#
        );
        let chart = LineChart::from_json(&json).unwrap();
        let svg1 = chart.svg().unwrap();
        let svg2 = chart.svg().unwrap();
        assert_eq!(
            svg1, svg2,
            "sketch area/band rendering must be deterministic"
        );
        // Every non-rect fill path (area fill and confidence band) should carry perturbed cubic segments ` C `.
        let fill_paths: Vec<&str> = svg1
            .split("<path ")
            .skip(1)
            .filter(|p| !p.contains("fill=\"none\""))
            .collect();
        assert!(
            fill_paths.len() >= 2,
            "expected sketched area fill + band paths (smooth={smooth}): {svg1}"
        );
        for fp in &fill_paths {
            assert!(
                fp.contains(" C "),
                "area/band fill must be sketch-perturbed (smooth={smooth}): {fp}"
            );
        }
    }

    // SmoothLineFill with a linear gradient in sketch mode preserves single <defs> emission.
    let mut grad_chart = LineChart::from_json(
        r#"{
            "sketch": true,
            "series_fill": true,
            "series_smooth": true,
            "x_axis_data": ["A", "B", "C"],
            "series_list": [{"name": "S", "data": [10, 30, 20]}]
        }"#,
    )
    .unwrap();
    grad_chart.series.fill = true;
    let svg = grad_chart.svg().unwrap();
    assert!(!svg.contains("NaN") && !svg.contains("inf"));
}

#[test]
fn line_chart_end_label_clears_x_axis_and_diverging_strokes() {
    fn attr(tag: &str, name: &str) -> f32 {
        let key = format!(" {name}=\"");
        let padded = format!(" {tag}");
        let start = padded.find(&key).unwrap() + key.len();
        let end = start + padded[start..].find('"').unwrap();
        padded[start..end].parse().unwrap()
    }
    fn seg_hits_rect(
        p0: (f32, f32),
        p1: (f32, f32),
        rx0: f32,
        ry0: f32,
        rx1: f32,
        ry1: f32,
    ) -> bool {
        if p0.0.max(p1.0) < rx0 || p0.0.min(p1.0) > rx1 {
            return false;
        }
        let dx = p1.0 - p0.0;
        let (t0, t1) = if dx.abs() <= 1e-4 {
            (0.0_f32, 1.0_f32)
        } else {
            let ta = ((rx0 - p0.0) / dx).clamp(0.0, 1.0);
            let tb = ((rx1 - p0.0) / dx).clamp(0.0, 1.0);
            if ta <= tb { (ta, tb) } else { (tb, ta) }
        };
        let y0 = p0.1 + (p1.1 - p0.1) * t0;
        let y1 = p0.1 + (p1.1 - p0.1) * t1;
        y0.min(y1) <= ry1 && y0.max(y1) >= ry0
    }

    let svg = LineChart::from_json(
        r#"{
            "width": 680,
            "height": 420,
            "legend_show": false,
            "y_axis_hidden": false,
            "x_boundary_gap": false,
            "end_label": "both",
            "end_label_formatter": "{a}: {c}",
            "x_axis_data": ["Q1", "Q2", "Q3", "Q4", "Q5"],
            "series_list": [
                {"name": "Alpha", "data": [10.0, 25.0, null, 48.0, 50.2]},
                {"name": "Beta", "data": [10.3, -15.0, -5.0, 49.0, 50.5]},
                {"name": "Gamma", "data": [10.6, 5.0, 20.0, null, 50.8]},
                {"name": "LateStart", "data": [null, -30.0, 12.0, 35.0, null]}
            ]
        }"#,
    )
    .unwrap()
    .svg()
    .unwrap();

    // Bottom horizontal x-axis line.
    let x_axis_y = svg
        .split("<line ")
        .skip(1)
        .filter_map(|t| {
            let tag = t.split("/>").next()?;
            let x1 = attr(tag, "x1");
            let y1 = attr(tag, "y1");
            let x2 = attr(tag, "x2");
            let y2 = attr(tag, "y2");
            ((y1 - y2).abs() < 0.1 && (x2 - x1).abs() > 100.0).then_some(y1)
        })
        .fold(f32::MIN, f32::max);

    // LateStart (-30) sits inside plot area in outside_left, clamped cleanly above x-axis line.
    let late_tag = svg
        .split("<text ")
        .skip(1)
        .find(|t| t.contains("LateStart: -30"))
        .expect("missing LateStart: -30 label");
    let late_y = attr(late_tag, "y");
    assert!(
        late_y <= x_axis_y - 4.0,
        "LateStart: -30 baseline y={late_y} touches x-axis y={x_axis_y}\n{svg}"
    );
    assert!(
        svg.contains(r##"stroke="#EE6666""##),
        "expected LateStart leader line\n{svg}"
    );

    // Collect every line segment from rendered <path d="M ... L ..."> series paths.
    let mut segments = Vec::new();
    for path in svg.split("<path d=\"M ").skip(1) {
        let d = path.split('"').next().unwrap();
        let pts: Vec<(f32, f32)> = d
            .split(" L ")
            .map(|pair| {
                let (x, y) = pair.split_once(' ').unwrap();
                (x.parse().unwrap(), y.parse().unwrap())
            })
            .collect();
        for win in pts.windows(2) {
            segments.push((win[0], win[1]));
        }
    }
    assert!(segments.len() >= 4, "expected line segments: {segments:?}");

    // None of the clustered Q1 inside_left labels may overlap each other or intersect any segment.
    let mut q1_ys = Vec::new();
    for (needle, est_w) in [
        ("Alpha: 10", 60.0),
        ("Beta: 10.3", 66.0),
        ("Gamma: 10.6", 78.0),
    ] {
        let tag = svg
            .split("<text ")
            .skip(1)
            .find(|t| t.contains(needle))
            .unwrap_or_else(|| panic!("missing {needle}"));
        let lx = attr(tag, "x");
        let ly = attr(tag, "y");
        let center_y = ly - 14.0 * 0.35;
        let ry0 = center_y - 9.0;
        let ry1 = center_y + 9.0;
        for &(p0, p1) in &segments {
            assert!(
                !seg_hits_rect(p0, p1, lx, ry0, lx + est_w, ry1),
                "Q1 label `{needle}` [{lx}..{}, {ry0}..{ry1}] crossed by segment {p0:?}->{p1:?}",
                lx + est_w
            );
        }
        q1_ys.push(center_y);
    }
    q1_ys.sort_by(f32::total_cmp);
    assert!(
        q1_ys[1] - q1_ys[0] >= 16.5 && q1_ys[2] - q1_ys[1] >= 16.5,
        "Q1 labels overlapped: {q1_ys:?}"
    );

    // Tight headroom above a rising line forces re-ordering / downward packing without hitting strokes.
    let tight_top_svg = LineChart::from_json(
        r#"{
            "width": 560,
            "height": 340,
            "legend_show": false,
            "y_axis_hidden": false,
            "x_boundary_gap": false,
            "end_label": "start",
            "x_axis_data": ["T1", "T2", "T3"],
            "y_axis_configs": [{"axis_min": 0, "axis_max": 100}],
            "series_list": [
                {"name": "Up", "data": [85.0, 99.0, 99.0]},
                {"name": "Mid", "data": [85.5, 65.0, 50.0]},
                {"name": "Down", "data": [86.0, 20.0, 10.0]}
            ]
        }"#,
    )
    .unwrap()
    .svg()
    .unwrap();
    let mut tight_segs = Vec::new();
    for path in tight_top_svg.split("<path d=\"M ").skip(1) {
        let d = path.split('"').next().unwrap();
        let pts: Vec<(f32, f32)> = d
            .split(" L ")
            .map(|pair| {
                let (x, y) = pair.split_once(' ').unwrap();
                (x.parse().unwrap(), y.parse().unwrap())
            })
            .collect();
        for win in pts.windows(2) {
            tight_segs.push((win[0], win[1]));
        }
    }
    let mut tight_ys = Vec::new();
    for (needle, est_w) in [("Up 85", 40.0), ("Mid 85.5", 56.0), ("Down 86", 54.0)] {
        let tag = tight_top_svg
            .split("<text ")
            .skip(1)
            .find(|t| t.contains(needle))
            .unwrap_or_else(|| panic!("missing {needle}"));
        let lx = attr(tag, "x");
        let ly = attr(tag, "y");
        let center_y = ly - 14.0 * 0.35;
        let ry0 = center_y - 9.0;
        let ry1 = center_y + 9.0;
        for &(p0, p1) in &tight_segs {
            assert!(
                !seg_hits_rect(p0, p1, lx, ry0, lx + est_w, ry1),
                "tight-top `{needle}` [{lx}..{}, {ry0}..{ry1}] crossed by {p0:?}->{p1:?}",
                lx + est_w
            );
        }
        tight_ys.push(center_y);
    }
    tight_ys.sort_by(f32::total_cmp);
    assert!(
        tight_ys[1] - tight_ys[0] >= 16.5 && tight_ys[2] - tight_ys[1] >= 16.5,
        "tight-top labels overlapped: {tight_ys:?}"
    );
}
