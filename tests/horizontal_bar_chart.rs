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

#[test]
fn horizontal_bar_chart_radius_from_json() {
    let chart = HorizontalBarChart::from_json(
        r#"{
            "width": 560,
            "height": 340,
            "radius": 6,
            "x_axis_data": ["A", "B"],
            "series_list": [{"name": "S", "data": [15, 30]}]
        }"#,
    )
    .unwrap();
    let svg = chart.svg().unwrap();
    let rects: Vec<&str> = svg
        .split("<rect")
        .skip(1)
        .map(|part| &part[..part.find('>').unwrap()])
        .filter(|tag| tag.contains("data-series="))
        .collect();
    assert_eq!(2, rects.len(), "expected 2 bar rects:\n{svg}");
    for tag in rects {
        assert!(tag.contains(r#"rx="6""#), "missing rx=6 in {tag}");
    }
}

#[test]
fn horizontal_bar_chart_error_bar_across_styles() {
    for style in ["bar", "lollipop", "dumbbell"] {
        let second_series = if style == "dumbbell" {
            r#", {"name": "B", "data": [32, 42]}"#
        } else {
            ""
        };
        let make_json = |error_clause: &str| {
            format!(
                r#"{{
                    "width": 560,
                    "height": 340,
                    "bar_style": "{style}",
                    "tooltip_show": true,
                    "y_axis_configs": [{{"axis_min": 0, "axis_max": 50}}],
                    "x_axis_data": ["Cat1", "Cat2"],
                    "series_list": [
                        {{"name": "A", "data": [20, 25]{error_clause}}}
                        {second_series}
                    ]
                }}"#
            )
        };
        let svg_without = HorizontalBarChart::from_json(&make_json(""))
            .unwrap()
            .svg()
            .unwrap();
        let svg_with = HorizontalBarChart::from_json(&make_json(
            r#", "error_bar": {"lower": [10, 15], "upper": [30, 35]}"#,
        ))
        .unwrap()
        .svg()
        .unwrap();

        let base_lines = common::lines(&svg_without);
        let mut extra_lines = common::lines(&svg_with);
        for seg in &base_lines {
            if let Some(pos) = extra_lines.iter().position(|l| {
                (l.0 - seg.0).abs() < 0.01
                    && (l.1 - seg.1).abs() < 0.01
                    && (l.2 - seg.2).abs() < 0.01
                    && (l.3 - seg.3).abs() < 0.01
            }) {
                extra_lines.remove(pos);
            }
        }
        assert_eq!(
            6,
            extra_lines.len(),
            "{style}: expected 6 error-bar lines, got {extra_lines:?}\n{svg_with}"
        );
        let stems: Vec<_> = extra_lines
            .iter()
            .filter(|&&(x1, y1, x2, y2)| (y1 - y2).abs() < 0.01 && (x2 - x1).abs() > 10.0)
            .collect();
        let caps: Vec<_> = extra_lines
            .iter()
            .filter(|&&(x1, y1, x2, y2)| (x1 - x2).abs() < 0.01 && (y2 - y1).abs() >= 4.0)
            .collect();
        assert_eq!(2, stems.len(), "{style}: expected 2 horizontal stems");
        assert_eq!(4, caps.len(), "{style}: expected 4 vertical caps");

        assert!(
            svg_with.contains("<title>A: 20 (10 – 30)</title>"),
            "{style}: missing error-bar tooltip:\n{svg_with}"
        );
        assert!(
            svg_with.contains(r#"data-lower="10""#),
            "{style}: missing data-lower=10:\n{svg_with}"
        );
        assert!(
            svg_with.contains(r#"data-upper="30""#),
            "{style}: missing data-upper=30:\n{svg_with}"
        );
    }

    // Without a fixed max, the value axis must expand to include upper bounds.
    let expanded = HorizontalBarChart::from_json(
        r#"{
            "width": 560,
            "height": 340,
            "x_axis_data": ["Cat1"],
            "series_list": [{
                "name": "A",
                "data": [20],
                "error_bar": {"lower": [10], "upper": [95]}
            }]
        }"#,
    )
    .unwrap()
    .svg()
    .unwrap();
    let max_tick = expanded
        .split("<text")
        .skip(1)
        .filter_map(|p| {
            let h = p.find('>').unwrap();
            let c = p.find("</text>").unwrap();
            p[h + 1..c].trim().parse::<f32>().ok()
        })
        .fold(f32::MIN, f32::max);
    assert!(
        max_tick >= 95.0,
        "expected value axis to expand >= 95, got max_tick={max_tick}\n{expanded}"
    );
}

#[test]
fn horizontal_bar_chart_secondary_top_value_axis() {
    fn text_elements(svg: &str) -> Vec<(f32, String)> {
        svg.split("<text")
            .skip(1)
            .map(|part| {
                let head = &part[..part.find('>').unwrap()];
                let close = part.find("</text>").unwrap();
                let label = part[head.len() + 1..close].trim().to_string();
                let y = head
                    .split_whitespace()
                    .find_map(|tok| {
                        tok.strip_prefix("y=\"")?
                            .strip_suffix('"')?
                            .parse::<f32>()
                            .ok()
                    })
                    .unwrap_or(0.0);
                (y, label)
            })
            .collect()
    }

    let dual_svg = HorizontalBarChart::from_json(
        r#"{
            "width": 560,
            "height": 340,
            "y_axis_configs": [
                {"axis_min": 0, "axis_max": 40},
                {"axis_min": 0, "axis_max": 500, "axis_formatter": "{c}%"}
            ],
            "x_axis_data": ["Jan", "Feb"],
            "series_list": [
                {"name": "Primary", "y_axis_index": 0, "data": [10, 20]},
                {"name": "Secondary", "y_axis_index": 1, "data": [200, 400]}
            ]
        }"#,
    )
    .unwrap()
    .svg()
    .unwrap();

    let texts = text_elements(&dual_svg);
    let top_500 = texts
        .iter()
        .find(|(_, label)| label == "500%")
        .unwrap_or_else(|| panic!("expected top axis tick 500%:\n{dual_svg}"));
    let top_0 = texts
        .iter()
        .find(|(_, label)| label == "0%")
        .unwrap_or_else(|| panic!("expected top axis tick 0%:\n{dual_svg}"));
    let bottom_40 = texts
        .iter()
        .find(|(_, label)| label == "40")
        .unwrap_or_else(|| panic!("expected bottom axis tick 40:\n{dual_svg}"));
    assert!(
        top_500.0 < 90.0 && top_0.0 < 90.0,
        "top axis ticks should sit near the top: top_500={top_500:?}, top_0={top_0:?}\n{dual_svg}"
    );
    assert!(
        bottom_40.0 > 250.0,
        "bottom axis tick should sit near the bottom: {bottom_40:?}\n{dual_svg}"
    );

    // Secondary config stays inactive when every series targets axis 0.
    let single_svg = HorizontalBarChart::from_json(
        r#"{
            "width": 560,
            "height": 340,
            "y_axis_configs": [
                {"axis_min": 0, "axis_max": 40},
                {"axis_min": 0, "axis_max": 500, "axis_formatter": "{c}%"}
            ],
            "x_axis_data": ["Jan", "Feb"],
            "series_list": [
                {"name": "Primary", "y_axis_index": 0, "data": [10, 20]}
            ]
        }"#,
    )
    .unwrap()
    .svg()
    .unwrap();
    assert!(
        !single_svg.contains("500%"),
        "secondary axis must stay inactive when no series uses y_axis_index != 0:\n{single_svg}"
    );
}

#[test]
fn horizontal_bar_chart_secondary_inverse_and_negative_bar_labels() {
    fn parse_attr(tag: &str, name: &str) -> Option<f32> {
        let key = format!(" {name}=\"");
        let start = tag.find(&key)? + key.len();
        let end = start + tag[start..].find('"')?;
        tag[start..end].parse().ok()
    }

    fn data_bar_rect(svg: &str, attr_name: &str, attr_val: &str) -> (f32, f32) {
        let needle = format!(r#"{attr_name}="{attr_val}""#);
        let tag = svg
            .split("<rect")
            .skip(1)
            .map(|p| &p[..p.find('>').unwrap()])
            .find(|t| t.contains(&needle))
            .unwrap_or_else(|| panic!("missing rect for {needle}:\n{svg}"));
        let x = parse_attr(tag, "x").unwrap();
        let w = parse_attr(tag, "width").unwrap();
        (x, x + w)
    }

    fn value_label_span(svg: &str, text: &str) -> (f32, f32) {
        let part = svg
            .split("<text")
            .skip(1)
            .find(|p| {
                let h = p.find('>').unwrap();
                let c = p.find("</text>").unwrap();
                p[h + 1..c].trim() == text && !p[..h].contains(r##"fill="#6E7079""##)
            })
            .unwrap_or_else(|| panic!("missing value label `{text}`:\n{svg}"));
        let tag = &part[..part.find('>').unwrap()];
        let lx = parse_attr(tag, "x").unwrap() + parse_attr(tag, "dx").unwrap_or(0.0);
        let font_size = parse_attr(tag, "font-size").unwrap_or(14.0);
        let w = charts_rs::measure_text_width_family("Roboto", font_size, text)
            .unwrap()
            .width();
        (lx, lx + w)
    }

    // 1. Secondary axis inversed while primary axis is normal (and vice versa).
    let mut dual = HorizontalBarChart::from_json(
        r#"{
            "width": 560,
            "height": 340,
            "animation": true,
            "y_axis_configs": [
                {"axis_min": 0, "axis_max": 100},
                {"axis_min": 0, "axis_max": 500}
            ],
            "x_axis_data": ["Jan"],
            "series_list": [
                {"name": "Primary", "y_axis_index": 0, "label_show": true, "data": [40]},
                {"name": "Secondary", "y_axis_index": 1, "label_show": true, "data": [200]}
            ]
        }"#,
    )
    .unwrap();
    dual.y_axis_configs[0].inverse = false;
    dual.y_axis_configs[1].inverse = true;
    let dual_svg = dual.svg().unwrap();

    let (p_left, p_right) = data_bar_rect(&dual_svg, "data-series", "Primary");
    let (s_left, s_right) = data_bar_rect(&dual_svg, "data-series", "Secondary");
    let (pl_left, _pl_right) = value_label_span(&dual_svg, "40");
    let (_sl_left, sl_right) = value_label_span(&dual_svg, "200");
    assert!(
        pl_left >= p_right - 0.1,
        "primary positive label should sit outside right tip [{p_left}..{p_right}], got left={pl_left}\n{dual_svg}"
    );
    assert!(
        sl_right <= s_left + 0.1,
        "inversed secondary label should sit outside left tip [{s_left}..{s_right}], got right={sl_right}\n{dual_svg}"
    );

    let rect_tags: Vec<&str> = dual_svg
        .split("<rect")
        .skip(1)
        .map(|p| &p[..p.find('>').unwrap()])
        .filter(|t| t.contains("data-series="))
        .collect();
    assert!(
        rect_tags[0].contains("transform-origin:left center"),
        "expected left transform-origin on normal positive bar: {}\n{dual_svg}",
        rect_tags[0]
    );
    assert!(
        rect_tags[1].contains("transform-origin:right center"),
        "expected right transform-origin on inversed secondary bar: {}\n{dual_svg}",
        rect_tags[1]
    );

    // 2. Negative horizontal BarStyle::Bar label sits outside left tip, never inside the bar body.
    let neg_svg = HorizontalBarChart::from_json(
        r#"{
            "width": 560,
            "height": 300,
            "animation": true,
            "y_axis_configs": [{"axis_min": -100, "axis_max": 100}],
            "x_axis_data": ["Loss", "Gain"],
            "series_list": [
                {"name": "Delta", "label_show": true, "data": [-60, 40]}
            ]
        }"#,
    )
    .unwrap()
    .svg()
    .unwrap();

    let (neg_bar_left, _neg_bar_right) = data_bar_rect(&neg_svg, "data-value", "-60");
    let (_nl_left, nl_right) = value_label_span(&neg_svg, "-60");
    assert!(
        nl_right <= neg_bar_left + 0.1,
        "negative bar label `-60` must sit outside left tip ({neg_bar_left}), got right={nl_right}\n{neg_svg}"
    );
    let neg_tags: Vec<&str> = neg_svg
        .split("<rect")
        .skip(1)
        .map(|p| &p[..p.find('>').unwrap()])
        .filter(|t| t.contains("data-series="))
        .collect();
    assert!(
        neg_tags[0].contains("transform-origin:right center"),
        "negative bar must grow from right: {}",
        neg_tags[0]
    );
    assert!(
        neg_tags[1].contains("transform-origin:left center"),
        "positive bar must grow from left: {}",
        neg_tags[1]
    );
}
