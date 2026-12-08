use charts_rs::HorizontalBarChart;

mod common;

#[test]
fn horizontal_bar_chart() {
    let horizontal_bar_chart = HorizontalBarChart::from_json(
        r###"{
        "title_text": "World Population",
        "title_align": "left",
        "margin": {
            "left": 10,
            "top": 10,
            "right": 20,
            "bottom": 10
        },
        "series_list": [
            {
                "name": "2011",
                "data": [18203.0, 23489.0, 29034.0, 104970.0, 131744.0, 630230.0]
            },
            {
                "name": "2012",
                "data": [19325.0, 23438.0, 31000.0, 121594.0, 134141.0, 681807.0]
            }
        ],
        "x_axis_data": [
            "Brazil",
            "Indonesia",
            "USA",
            "India",
            "China",
            "World"
        ]
    }"###,
    )
    .unwrap();

    common::assert_snapshot!(
        "horizontal_bar_chart/basic_json.svg",
        horizontal_bar_chart.svg().unwrap()
    );
}

#[test]
fn horizontal_bar_chart_label_inside() {
    let horizontal_bar_chart = HorizontalBarChart::from_json(
        r###"{
        "title_text": "World Population",
        "title_align": "left",
        "margin": {
            "left": 10,
            "top": 10,
            "right": 20,
            "bottom": 10
        },
        "series_label_position": "left",
        "series_list": [
            {
                "name": "2011",
                "label_show": true,
                "data": [18203.0, 23489.0, 29034.0, 104970.0, 131744.0, 630230.0]
            },
            {
                "name": "2012",
                "label_show": true,
                "data": [19325.0, 23438.0, 31000.0, 121594.0, 134141.0, 681807.0]
            }
        ],
        "x_axis_data": [
            "Brazil",
            "Indonesia",
            "USA",
            "India",
            "China",
            "World"
        ]
    }"###,
    )
    .unwrap();

    common::assert_snapshot!(
        "horizontal_bar_chart/basic_json_label_left.svg",
        horizontal_bar_chart.svg().unwrap()
    );
}

#[test]
fn horizontal_bar_chart_nil_value() {
    let horizontal_bar_chart = HorizontalBarChart::from_json(
        r###"{
        "title_text": "World Population",
        "title_align": "left",
        "margin": {
            "left": 10,
            "top": 10,
            "right": 20,
            "bottom": 10
        },
        "series_list": [
            {
                "name": "2011",
                "data": [18203.0, null, 29034.0, 104970.0, 131744.0, 630230.0]
            },
            {
                "name": "2012",
                "data": [19325.0, 23438.0, 31000.0, null, 134141.0, 681807.0]
            }
        ],
        "x_axis_data": [
            "Brazil",
            "Indonesia",
            "USA",
            "India",
            "China",
            "World"
        ]
    }"###,
    )
    .unwrap();

    common::assert_snapshot!(
        "horizontal_bar_chart/nil_value_json.svg",
        horizontal_bar_chart.svg().unwrap()
    );
}

#[test]
fn horizontal_bar_chart_narrow_bands() {
    // 24 categories in a 200px canvas: each band is shorter than the
    // per-band margins plus the inter-series gap.
    let horizontal_bar_chart = HorizontalBarChart::from_json(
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

    let svg = horizontal_bar_chart.svg().unwrap();
    assert!(!svg.contains(r#"height="-"#), "negative bar height");
    common::assert_bars_in_y_bands(&svg, 24);
    common::assert_snapshot!("horizontal_bar_chart/narrow_bands.svg", svg);
}

#[test]
fn horizontal_bar_chart_dense_single_series() {
    // Bands of about 1.9px: narrower than the margins alone.
    let svg = HorizontalBarChart::from_json(&common::dense_json(300, 300, 120, 1))
        .unwrap()
        .svg()
        .unwrap();
    common::assert_bars_in_y_bands(&svg, 120);
}

#[test]
fn horizontal_bar_chart_lollipop_json() {
    let chart =
        HorizontalBarChart::from_json(include_str!("../asset/horizontal_bar_chart/lollipop.json"))
            .unwrap();
    let svg = chart.svg().unwrap();
    let dot_count = svg
        .split("<circle")
        .skip(1)
        .filter(|t| t.contains("data-series="))
        .count();
    assert_eq!(7, dot_count, "expected 7 lollipop circles");
    common::assert_snapshot!("horizontal_bar_chart/lollipop_json.svg", svg);
}

#[test]
fn horizontal_bar_chart_dumbbell_json() {
    let chart =
        HorizontalBarChart::from_json(include_str!("../asset/horizontal_bar_chart/dumbbell.json"))
            .unwrap();
    let svg = chart.svg().unwrap();
    let connector_count = svg
        .split("<line")
        .skip(1)
        .filter(|t| {
            let tag = &t[..t.find('>').unwrap()];
            tag.contains(r#"stroke-width="3""#)
        })
        .count()
        + svg
            .split("<g ")
            .skip(1)
            .filter_map(|g| {
                let head = &g[..g.find('>').unwrap()];
                head.contains(r#"stroke-width="3""#).then(|| {
                    g[head.len()..g.find("</g>").unwrap()]
                        .matches("<line")
                        .count()
                })
            })
            .sum::<usize>();
    assert_eq!(5, connector_count, "expected 5 dumbbell connectors");
    common::assert_snapshot!("horizontal_bar_chart/dumbbell_json.svg", svg);
}

#[test]
fn horizontal_bar_chart_lollipop_negative_and_edge_labels() {
    fn parse_attr(tag: &str, name: &str) -> Option<f32> {
        let key = format!(" {name}=\"");
        let start = tag.find(&key)? + key.len();
        let end = start + tag[start..].find('"')?;
        tag[start..end].parse().ok()
    }

    for inverse in [false, true] {
        let mut chart = HorizontalBarChart::from_json(
            r#"{
                "width": 500,
                "height": 300,
                "bar_style": "lollipop",
                "y_axis_configs": [{"axis_min": -120, "axis_max": 150}],
                "x_axis_data": ["Deep Neg", "Small Neg", "Small Pos", "Peak Pos"],
                "series_list": [{
                    "name": "Delta",
                    "label_show": true,
                    "data": [-120.0, -35.0, 45.0, 150.0]
                }]
            }"#,
        )
        .unwrap();
        chart.y_axis_configs[0].inverse = inverse;
        let svg = chart.svg().unwrap();

        let dots: Vec<(f32, f32, f32)> = svg
            .split("<circle")
            .skip(1)
            .filter_map(|part| {
                let tag = &part[..part.find('>').unwrap()];
                if !tag.contains("data-series=") {
                    return None;
                }
                Some((
                    parse_attr(tag, "cx")?,
                    parse_attr(tag, "cy")?,
                    parse_attr(tag, "r")?,
                ))
            })
            .collect();
        let stems: Vec<(f32, f32, f32)> = svg
            .split("<line")
            .skip(1)
            .filter_map(|part| {
                let tag = &part[..part.find('>').unwrap()];
                if !tag.contains(r#"stroke-width="2""#) {
                    return None;
                }
                let y1 = parse_attr(tag, "y1")?;
                let y2 = parse_attr(tag, "y2")?;
                // Exclude legend line swatch (which sits above the plot area).
                if (y1 - y2).abs() > 0.1 || !dots.iter().any(|&(_, cy, _)| (cy - y1).abs() < 0.2) {
                    return None;
                }
                Some((parse_attr(tag, "x1")?, parse_attr(tag, "x2")?, y1))
            })
            .collect();
        assert_eq!(4, dots.len(), "{svg}");
        assert_eq!(4, stems.len(), "{svg}");

        let wanted = ["-120", "-35", "45", "150"];
        for (idx, label_str) in wanted.iter().enumerate() {
            let text_part = svg
                .split("<text")
                .skip(1)
                .find(|p| {
                    let h = p.find('>').unwrap();
                    let c = p.find("</text>").unwrap();
                    p[h + 1..c].trim() == *label_str && !p[..h].contains(r##"fill="#6E7079""##)
                })
                .unwrap_or_else(|| panic!("missing label {label_str} (inverse={inverse}): {svg}"));
            let tag = &text_part[..text_part.find('>').unwrap()];
            let lx = parse_attr(tag, "x").unwrap() + parse_attr(tag, "dx").unwrap_or(0.0);
            let ly = parse_attr(tag, "y").unwrap() + parse_attr(tag, "dy").unwrap_or(0.0);
            let font_size = parse_attr(tag, "font-size").unwrap_or(14.0);
            let label_w = charts_rs::measure_text_width_family("Roboto", font_size, label_str)
                .unwrap()
                .width();

            // Never clipped off the SVG canvas edges.
            assert!(
                lx >= -0.1 && lx + label_w <= 500.1,
                "label {label_str} clipped: lx={lx}, right={}, inverse={inverse}\n{svg}",
                lx + label_w
            );

            // Must not overlap its horizontal lollipop stem.
            let (sx1, sx2, sy) = stems[idx];
            let stem_min = sx1.min(sx2);
            let stem_max = sx1.max(sx2);
            let (_cx, cy, r) = dots[idx];
            let vertically_in_stem_band =
                (ly - sy).abs() < font_size * 0.45 && (ly - cy).abs() < r + 2.0;
            if vertically_in_stem_band {
                let label_right = lx + label_w;
                let overlaps_stem = lx < stem_max - 0.5 && label_right > stem_min + 0.5;
                assert!(
                    !overlaps_stem,
                    "label {label_str} [{lx}..{label_right}] overlaps stem [{stem_min}..{stem_max}] (inverse={inverse})\n{svg}"
                );
            }
        }
    }
}

#[test]
fn horizontal_bar_chart_lollipop_negative_floor_oscillation_covers_max() {
    fn parse_attr(tag: &str, name: &str) -> Option<f32> {
        let key = format!(" {name}=\"");
        let start = tag.find(&key)? + key.len();
        let end = start + tag[start..].find('"')?;
        tag[start..end].parse().ok()
    }

    for inverse in [false, true] {
        let mut chart = HorizontalBarChart::from_json(
            r#"{
                "width": 560,
                "height": 340,
                "bar_style": "lollipop",
                "x_axis_data": ["Deep Neg", "Small Neg", "Mid Pos", "Peak Pos"],
                "series_list": [{
                    "name": "Delta",
                    "label_show": true,
                    "data": [-120.0, -35.0, 65.0, 180.0]
                }]
            }"#,
        )
        .unwrap();
        chart.y_axis_configs[0].inverse = inverse;
        let svg = chart.svg().unwrap();

        let grid_lines: Vec<(f32, f32, f32, f32)> = common::lines(&svg)
            .into_iter()
            .filter(|&(x1, y1, x2, y2)| (x1 - x2).abs() < 0.1 && (y2 - y1).abs() > 50.0)
            .collect();
        let plot_left = grid_lines.iter().map(|l| l.0).fold(f32::MAX, f32::min);
        let plot_right = grid_lines.iter().map(|l| l.0).fold(f32::MIN, f32::max);
        assert!(plot_right > plot_left + 100.0, "{grid_lines:?}");

        let dots: Vec<(f32, f32, f32)> = svg
            .split("<circle")
            .skip(1)
            .filter_map(|part| {
                let tag = &part[..part.find('>').unwrap()];
                if !tag.contains("data-series=") {
                    return None;
                }
                Some((
                    parse_attr(tag, "cx")?,
                    parse_attr(tag, "cy")?,
                    parse_attr(tag, "r")?,
                ))
            })
            .collect();
        assert_eq!(4, dots.len(), "{svg}");

        for &(cx, _, _) in &dots {
            assert!(
                cx >= plot_left - 0.1 && cx <= plot_right + 0.1,
                "dot cx={cx} outside plot [{plot_left}..{plot_right}] (inverse={inverse})\n{svg}"
            );
            assert!(
                (0.0..=560.0).contains(&cx),
                "dot cx={cx} outside 560px canvas (inverse={inverse})\n{svg}"
            );
        }
        if inverse {
            assert!(
                dots[3].0 < dots[2].0,
                "180 must sit left of 65 when inverse"
            );
        } else {
            assert!(dots[3].0 > dots[2].0, "180 must sit right of 65");
        }

        for label_str in ["-120", "-35", "65", "180"] {
            let text_part = svg
                .split("<text")
                .skip(1)
                .find(|p| {
                    let h = p.find('>').unwrap();
                    let c = p.find("</text>").unwrap();
                    p[h + 1..c].trim() == label_str && !p[..h].contains(r##"fill="#6E7079""##)
                })
                .unwrap_or_else(|| {
                    panic!("missing value label `{label_str}` (inverse={inverse})\n{svg}")
                });
            let tag = &text_part[..text_part.find('>').unwrap()];
            let lx = parse_attr(tag, "x").unwrap() + parse_attr(tag, "dx").unwrap_or(0.0);
            let font_size = parse_attr(tag, "font-size").unwrap_or(14.0);
            let label_w = charts_rs::measure_text_width_family("Roboto", font_size, label_str)
                .unwrap()
                .width();
            assert!(
                lx >= -0.1 && lx + label_w <= 560.1,
                "value label {label_str} clipped: lx={lx}, right={}, inverse={inverse}\n{svg}",
                lx + label_w
            );
        }

        for tick in ["-120", "0", "180", "240"] {
            assert!(
                svg.split("<text").skip(1).any(|p| {
                    let h = p.find('>').unwrap();
                    let c = p.find("</text>").unwrap();
                    p[h + 1..c].trim() == tick
                }),
                "missing tick `{tick}` (inverse={inverse})\n{svg}"
            );
        }
    }
}
