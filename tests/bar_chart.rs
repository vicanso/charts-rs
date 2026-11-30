use charts_rs::BarChart;

mod common;

#[test]
fn bar_chart_stacked() {
    let bar_chart = BarChart::from_json(
        r###"{
            "width": 630, "height": 410,
             "margin": {
                "left": 10,
                "top": 5,
                "right": 10
            },
            "title_text": "Stacked Bar Chart",
            "series_list": [
                {"name": "Direct",        "label_show": true, "data": [320.0, 332.0, 301.0, 334.0, 390.0, 330.0, 320.0], "stack": "total"},
                {"name": "Mail Ad",                           "data": [120.0, 132.0, 101.0, 134.0,  90.0, 230.0, 210.0], "stack": "total"},
                {"name": "Affiliate Ad",                      "data": [220.0, 182.0, 191.0, 234.0, 290.0, 330.0, 310.0], "stack": "total"},
                {"name": "Video Ad",                          "data": [150.0, 232.0, 201.0, 154.0, 190.0, 330.0, 410.0], "stack": "total"},
                {"name": "Search Engine",                     "data": [820.0, 932.0, 901.0, 934.0,1290.0,1330.0,1320.0], "stack": "total"}
            ],
            "x_axis_data": ["Mon","Tue","Wed","Thu","Fri","Sat","Sun"]
        }"###,
    )
    .unwrap();
    common::assert_snapshot!("bar_chart/stacked_json.svg", bar_chart.svg().unwrap());
}

#[test]
fn bar_chart() {
    let bar_chart = BarChart::from_json(
        r###"{
            "width": 630,
            "height": 410,
            "margin": {
                "left": 10,
                "top": 5,
                "right": 10
            },
            "title_text": "Bar Chart",
            "title_font_color": "#345",
            "title_align": "right",
            "sub_title_text": "demo",
            "sub_title_align": "right",
            "sub_title_font_weight": "bold",
            "legend_align": "left",
            "legend_font_weight": "bold",
            "y_axis_configs": [
                {
                    "axis_font_weight": "bold"
                }
            ],
            "series_label_font_weight": "bold",
            "series_list": [
                {
                    "name": "Email",
                    "label_show": true,
                    "data": [120.0, 132.0, 101.0, 134.0, 90.0, 230.0, 210.0]
                },
                {
                    "name": "Union Ads",
                    "data": [220.0, 182.0, 191.0, 234.0, 290.0, 330.0, 310.0]
                },
                {
                    "name": "Direct",
                    "data": [320.0, 332.0, 301.0, 334.0, 390.0, 330.0, 320.0],
                    "colors": [null, "#a90000"]
                },
                {
                    "name": "Search Engine",
                    "data": [820.0, 932.0, 901.0, 934.0, 1290.0, 1330.0, 1320.0]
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
            ],
            "x_axis_margin": {
                "left": 1,
                "top": 0,
                "right": 0,
                "bottom": 0
            },
            "x_axis_font_weight": "bold"
        }"###,
    )
    .unwrap();

    common::assert_snapshot!("bar_chart/basic_json.svg", bar_chart.svg().unwrap());
}

#[test]
fn bar_chart_nil_value() {
    let bar_chart = BarChart::from_json(
        r###"{
            "width": 630,
            "height": 410,
            "margin": {
                "left": 10,
                "top": 5,
                "right": 10
            },
            "title_text": "Bar Chart",
            "title_font_color": "#345",
            "title_align": "right",
            "sub_title_text": "demo",
            "sub_title_align": "right",
            "sub_title_font_weight": "bold",
            "legend_align": "left",
            "legend_font_weight": "bold",
            "y_axis_configs": [
                {
                    "axis_font_weight": "bold"
                }
            ],
            "series_label_font_weight": "bold",
            "series_list": [
                {
                    "name": "Email",
                    "label_show": true,
                    "data": [120.0, null, 101.0, 134.0, 90.0, 230.0, 210.0]
                },
                {
                    "name": "Union Ads",
                    "data": [220.0, 182.0, 191.0, null, 290.0, 330.0, 310.0]
                },
                {
                    "name": "Direct",
                    "data": [320.0, null, 301.0, 334.0, 390.0, 330.0, 320.0]
                },
                {
                    "name": "Search Engine",
                    "data": [820.0, 932.0, 901.0, 934.0, 1290.0, null, 1320.0]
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
            ],
            "x_axis_margin": {
                "left": 1,
                "top": 0,
                "right": 0,
                "bottom": 0
            },
            "x_axis_font_weight": "bold"
        }"###,
    )
    .unwrap();
    common::assert_snapshot!("bar_chart/nil_value_json.svg", bar_chart.svg().unwrap());
}

#[test]
fn bar_chart_mixin() {
    let bar_chart = BarChart::from_json(
        r###"{
            "width": 630,
            "height": 410,
            "margin": {
                "left": 10,
                "top": 5,
                "right": 10
            },
            "title_text": "Bar Chart",
            "title_font_color": "#345",
            "title_align": "right",
            "sub_title_text": "demo",
            "sub_title_align": "right",
            "legend_align": "left",
            "series_list": [
                {
                    "name": "Email",
                    "label_show": true,
                    "data": [120.0, 132.0, 101.0, 134.0, 90.0, 230.0, 210.0]
                },
                {
                    "name": "Union Ads",
                    "data": [220.0, 182.0, 191.0, 234.0, 290.0, 330.0, 310.0]
                },
                {
                    "name": "Direct",
                    "data": [320.0, 332.0, 301.0, 334.0, 390.0, 330.0, 320.0]
                },
                {
                    "name": "Search Engine",
                    "data": [820.0, 932.0, 901.0, 934.0, 1290.0, 1330.0, 1320.0],
                    "category": "line"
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

    common::assert_snapshot!("bar_chart/line_mixin_json.svg", bar_chart.svg().unwrap());
}

#[test]
fn bar_chart_narrow_bands() {
    // 24 categories in a 300px canvas: each band is narrower than the
    // per-band margins plus the inter-series gap.
    let bar_chart = BarChart::from_json(
        r###"{
        "width": 300,
        "height": 200,
        "series_list": [
            {
                "name": "Mon",
                "data": [12.0, 18.0, 9.0, 14.0, 22.0, 31.0, 27.0, 19.0, 24.0, 33.0, 28.0, 21.0,
                         17.0, 25.0, 30.0, 26.0, 20.0, 15.0, 23.0, 29.0, 34.0, 22.0, 16.0, 11.0]
            },
            {
                "name": "Tue",
                "data": [14.0, 20.0, 11.0, 16.0, 25.0, 34.0, 30.0, 22.0, 27.0, 36.0, 31.0, 24.0,
                         19.0, 28.0, 33.0, 29.0, 23.0, 17.0, 26.0, 32.0, 37.0, 25.0, 18.0, 13.0]
            }
        ],
        "x_axis_data": [
            "00", "01", "02", "03", "04", "05", "06", "07",
            "08", "09", "10", "11", "12", "13", "14", "15",
            "16", "17", "18", "19", "20", "21", "22", "23"
        ]
    }"###,
    )
    .unwrap();

    let svg = bar_chart.svg().unwrap();
    assert!(!svg.contains(r#"width="-"#), "negative bar width");
    common::assert_bars_in_x_bands(&svg, 24);
    common::assert_snapshot!("bar_chart/narrow_bands.svg", svg);
}

#[test]
fn bar_chart_dense_single_series() {
    // Bands of 4.7px and 2.1px: narrower than the margins alone, so the bars
    // only stay on their own category if the margins shrink with the band.
    for (width, categories) in [(600, 120), (800, 365)] {
        let svg = BarChart::from_json(&common::dense_json(width, 300, categories, 1))
            .unwrap()
            .svg()
            .unwrap();
        common::assert_bars_in_x_bands(&svg, categories);
    }
}

#[test]
fn bar_chart_lollipop_json() {
    let chart = BarChart::from_json(include_str!("../asset/bar_chart/lollipop.json")).unwrap();
    let svg = chart.svg().unwrap();
    let dot_count = svg
        .split("<circle")
        .skip(1)
        .filter(|t| t.contains("data-series="))
        .count();
    assert_eq!(7, dot_count, "expected 7 lollipop circles");
    common::assert_snapshot!("bar_chart/lollipop_json.svg", svg);
}

#[test]
fn bar_chart_dumbbell_json() {
    let chart = BarChart::from_json(include_str!("../asset/bar_chart/dumbbell.json")).unwrap();
    let svg = chart.svg().unwrap();
    let connector_count = svg
        .split("<line")
        .skip(1)
        .filter(|t| t.contains(r#"stroke-width="3""#))
        .count();
    assert_eq!(5, connector_count, "expected 5 dumbbell connectors");
    common::assert_snapshot!("bar_chart/dumbbell_json.svg", svg);
}

#[test]
fn bar_chart_background_color_from_json() {
    let chart = BarChart::from_json(
        r##"{"background_color": "#123456", "series_list": [{"name": "a", "data": [1.0, 2.0]}], "x_axis_data": ["x", "y"]}"##,
    )
    .unwrap();
    assert_eq!(chart.background_color, charts_rs::Color::from("#123456"));
    let svg = chart.svg().unwrap();
    assert!(svg.to_ascii_lowercase().contains("#123456"));
}

#[test]
fn bar_chart_sketch_json_and_inheritance() {
    let json = include_str!("../asset/bar_chart/sketch.json");
    let chart1 = BarChart::from_json(json).unwrap();
    let chart2 = BarChart::from_json(json).unwrap();
    let svg1 = chart1.svg().unwrap();
    let svg2 = chart2.svg().unwrap();
    assert_eq!(svg1, svg2, "sketch rendering must be deterministic");
    assert!(
        svg1.contains(" C "),
        "sketch bars/lines must emit curved paths"
    );
    common::assert_snapshot!("bar_chart/sketch_json.svg", svg1);

    let mut diff_seed = chart1.clone();
    diff_seed.sketch = Some(charts_rs::SketchConfig {
        seed: 999,
        ..Default::default()
    });
    assert_ne!(svg1, diff_seed.svg().unwrap());

    let mut zero_rough = chart1.clone();
    zero_rough.sketch = Some(charts_rs::SketchConfig {
        roughness: 0.0,
        font_family: Some("Comic Sans MS".to_string()),
        ..Default::default()
    });
    let zero_svg = zero_rough.svg().unwrap();
    assert!(zero_svg.contains("Comic Sans MS"));
    assert!(!zero_svg.contains(" C "));

    let multi = charts_rs::MultiChart::from_json(
        r###"{
            "sketch": true,
            "child_charts": [
                {"type": "bar", "x_axis_data": ["A", "B"], "series_list": [{"name": "S", "data": [10, 20]}]},
                {"type": "bar", "sketch": false, "x_axis_data": ["A", "B"], "series_list": [{"name": "S", "data": [10, 20]}]}
            ]
        }"###,
    )
    .unwrap();
    let multi_svg = multi.svg().unwrap();
    assert!(multi_svg.contains(" C "));
    assert!(multi_svg.contains("<rect"));

    let mut rust_multi = charts_rs::MultiChart::new();
    rust_multi.sketch = Some(charts_rs::SketchConfig::default());
    rust_multi.add(charts_rs::ChildChart::Bar(
        BarChart::new(
            vec![("S", vec![10.0, 20.0]).into()],
            vec!["A".into(), "B".into()],
        ),
        None,
    ));
    assert!(rust_multi.svg().unwrap().contains(" C "));
}

#[test]
fn bar_chart_dumbbell_lower_label_at_axis_min_avoids_x_axis() {
    fn parse_attr(tag: &str, name: &str) -> Option<f32> {
        let key = format!(" {name}=\"");
        let start = tag.find(&key)? + key.len();
        let end = start + tag[start..].find('"')?;
        tag[start..end].parse().ok()
    }

    let chart = BarChart::from_json(
        r#"{
            "width": 500,
            "height": 320,
            "bar_style": "dumbbell",
            "x_axis_data": ["Alpha", "Beta"],
            "y_axis_configs": [{"axis_min": 0, "axis_max": 100}],
            "series_list": [
                {"name": "Before", "label_show": true, "data": [100.0, 40.0]},
                {"name": "After", "label_show": true, "data": [0.0, 20.0]}
            ]
        }"#,
    )
    .unwrap();
    let svg = chart.svg().unwrap();

    let dot = svg
        .split("<circle")
        .skip(1)
        .find(|p| p.contains(r#"data-category="Alpha""#) && p.contains(r#"data-value="0""#))
        .expect("missing zero dumbbell dot");
    let dot_tag = &dot[..dot.find('>').unwrap()];
    let dot_cx = parse_attr(dot_tag, "cx").unwrap();
    let dot_r = parse_attr(dot_tag, "r").unwrap();

    let label = svg
        .split("<text")
        .skip(1)
        .find(|p| {
            let h = p.find('>').unwrap();
            let c = p.find("</text>").unwrap();
            p[h + 1..c].trim() == "0" && !p[..h].contains(r##"fill="#6E7079""##)
        })
        .expect("missing lower dumbbell value label 0");
    let label_tag = &label[..label.find('>').unwrap()];
    let lx = parse_attr(label_tag, "x").unwrap() + parse_attr(label_tag, "dx").unwrap_or(0.0);
    let ly = parse_attr(label_tag, "y").unwrap() + parse_attr(label_tag, "dy").unwrap_or(0.0);

    let alpha = svg
        .split("<text")
        .skip(1)
        .find(|p| {
            let h = p.find('>').unwrap();
            let c = p.find("</text>").unwrap();
            p[h + 1..c].trim() == "Alpha"
        })
        .expect("missing Alpha category label");
    let alpha_y = parse_attr(&alpha[..alpha.find('>').unwrap()], "y").unwrap();

    let x_axis_y = svg
        .split("<line")
        .skip(1)
        .filter_map(|part| {
            let tag = &part[..part.find('>').unwrap()];
            let x1 = parse_attr(tag, "x1")?;
            let y1 = parse_attr(tag, "y1")?;
            let x2 = parse_attr(tag, "x2")?;
            let y2 = parse_attr(tag, "y2")?;
            ((y1 - y2).abs() < 0.1 && (x2 - x1).abs() > 50.0).then_some(y1)
        })
        .fold(f32::MIN, f32::max);

    // Label sits beside the lower dot, cleanly above the x-axis stroke and category label.
    assert!(
        lx >= dot_cx + dot_r - 1.0,
        "expected label beside dot cx={dot_cx} r={dot_r}, got lx={lx}\n{svg}"
    );
    assert!(
        ly <= x_axis_y - 3.5,
        "label baseline y={ly} touches x-axis y={x_axis_y}\n{svg}"
    );
    assert!(
        ly < alpha_y - 14.0,
        "label y={ly} too close to x-axis category Alpha y={alpha_y}\n{svg}"
    );
}

#[test]
fn bar_chart_dumbbell_negative_axis_min_side_label_clears_x_axis() {
    fn parse_attr(tag: &str, name: &str) -> Option<f32> {
        let key = format!(" {name}=\"");
        let start = tag.find(&key)? + key.len();
        let end = start + tag[start..].find('"')?;
        tag[start..end].parse().ok()
    }

    let svg = BarChart::from_json(
        r#"{
            "width": 680,
            "height": 410,
            "bar_style": "dumbbell",
            "x_axis_data": ["Min->Max", "Neg->Pos", "Reversed", "BothNeg", "Zero->Pos"],
            "y_axis_configs": [{"axis_min": -100, "axis_max": 200}],
            "series_list": [
                {"name": "Before", "label_show": true, "data": [-100, -80, 180, -90, 0]},
                {"name": "After", "label_show": true, "data": [200, 95, -40, -20, 200]}
            ]
        }"#,
    )
    .unwrap()
    .svg()
    .unwrap();

    let x_axis_y = svg
        .split("<line")
        .skip(1)
        .filter_map(|part| {
            let tag = &part[..part.find('>').unwrap()];
            let x1 = parse_attr(tag, "x1")?;
            let y1 = parse_attr(tag, "y1")?;
            let x2 = parse_attr(tag, "x2")?;
            let y2 = parse_attr(tag, "y2")?;
            ((y1 - y2).abs() < 0.1 && (x2 - x1).abs() > 100.0).then_some(y1)
        })
        .fold(f32::MIN, f32::max);

    let label = svg
        .split("<text")
        .skip(1)
        .find(|p| {
            let h = p.find('>').unwrap();
            let c = p.find("</text>").unwrap();
            p[h + 1..c].trim() == "-100" && !p[..h].contains(r##"fill="#6E7079""##)
        })
        .expect("missing lower dumbbell -100 value label");
    let label_tag = &label[..label.find('>').unwrap()];
    let baseline_y =
        parse_attr(label_tag, "y").unwrap() + parse_attr(label_tag, "dy").unwrap_or(0.0);
    assert!(
        baseline_y <= x_axis_y - 3.5,
        "-100 label baseline y={baseline_y} touches x-axis y={x_axis_y}\n{svg}"
    );
}

#[test]
fn bar_chart_negative_floor_oscillation_covers_max() {
    fn parse_attr(tag: &str, name: &str) -> Option<f32> {
        let key = format!(" {name}=\"");
        let start = tag.find(&key)? + key.len();
        let end = start + tag[start..].find('"')?;
        tag[start..end].parse().ok()
    }

    let svg = BarChart::from_json(
        r#"{
            "width": 520,
            "height": 340,
            "x_axis_data": ["A", "B", "C", "D"],
            "series_list": [{"name": "Delta", "data": [-120.0, -35.0, 65.0, 180.0]}]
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

    let bars: Vec<(f32, f32)> = svg
        .split("<rect")
        .skip(2)
        .filter_map(|part| {
            let tag = &part[..part.find('>').unwrap()];
            if !tag.contains("data-series=") {
                return None;
            }
            let y = parse_attr(tag, "y")?;
            let h = parse_attr(tag, "height")?;
            Some((y, y + h))
        })
        .collect();
    assert_eq!(4, bars.len(), "{svg}");
    for (top, bottom) in bars {
        assert!(
            top >= grid_top - 0.5 && bottom <= grid_bottom + 0.5,
            "bar [{top}..{bottom}] escaped plot grid [{grid_top}..{grid_bottom}]\n{svg}"
        );
    }

    for tick in ["-120", "0", "180", "240"] {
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
