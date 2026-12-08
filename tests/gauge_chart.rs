mod common;

use charts_rs::GaugeChart;

#[test]
fn gauge_chart_basic_json() {
    let chart = GaugeChart::from_json(
        r##"{
            "title_text": "Gauge",
            "min": 0,
            "max": 200,
            "series_list": [{"name": "Speed", "data": [120]}]
        }"##,
    )
    .unwrap();
    common::assert_snapshot!("gauge_chart/basic_json.svg", chart.svg().unwrap());
}

#[test]
fn gauge_chart_grafana_json() {
    let chart = GaugeChart::from_json(
        r##"{
            "theme": "grafana",
            "title_text": "Gauge",
            "min": 0,
            "max": 200,
            "series_list": [{"name": "Speed", "data": [120]}]
        }"##,
    )
    .unwrap();
    common::assert_snapshot!("gauge_chart/grafana_json.svg", chart.svg().unwrap());
}

/// The arcs of a gauge as `(color, width, rounded_degrees, top_or_start_y)`.
fn arcs(svg: &str) -> Vec<(String, String, f32, f32)> {
    let mut out = Vec::new();
    let mut pos = 0;
    while let Some(rel) = svg[pos..].find('<') {
        let start = pos + rel;
        let Some(end_rel) = svg[start..].find('>') else {
            break;
        };
        let end = start + end_rel;
        let tag = &svg[start..end];
        pos = end + 1;
        let is_fill_none = common::inherited_attr(svg, start, "fill") == Some("none");
        if tag.starts_with("<circle ") && is_fill_none {
            let color = common::inherited_attr(svg, start, "stroke")
                .unwrap_or("")
                .to_string();
            let width = common::inherited_attr(svg, start, "stroke-width")
                .unwrap_or("1")
                .to_string();
            let cy: f32 = common::attr_str(tag, "cy").unwrap().parse().unwrap();
            let r: f32 = common::attr_str(tag, "r").unwrap().parse().unwrap();
            out.push((color, width, 360.0, cy - r));
        } else if tag.starts_with("<path ") && is_fill_none {
            let Some(d) = common::attr_str(tag, "d") else {
                continue;
            };
            let steps = common::parse_path_steps(d);
            let Some(common::PathStep::MoveTo(x0, y0)) = steps.first().copied() else {
                continue;
            };
            let mut has_arc = false;
            let mut rx = 0.0_f32;
            let mut large = false;
            let (mut x1, mut y1) = (x0, y0);
            for s in &steps {
                if let common::PathStep::ArcTo {
                    rx: ar,
                    large: al,
                    x,
                    y,
                    ..
                } = *s
                {
                    has_arc = true;
                    rx = ar;
                    large = al;
                    x1 = x;
                    y1 = y;
                }
            }
            if !has_arc {
                continue;
            }
            let chord = (x1 - x0).hypot(y1 - y0);
            let base = 2.0 * (chord / (2.0 * rx)).clamp(0.0, 1.0).asin().to_degrees();
            let deg = if large { 360.0 - base } else { base };
            let color = common::inherited_attr(svg, start, "stroke")
                .unwrap_or("")
                .to_string();
            let width = common::inherited_attr(svg, start, "stroke-width")
                .unwrap_or("1")
                .to_string();
            out.push((color, width, deg, y0));
        }
    }
    out
}

/// The fills of the pointers.
fn pointers(svg: &str) -> Vec<String> {
    svg.match_indices("<polygon")
        .filter_map(|(pos, _)| common::inherited_attr(svg, pos, "fill").map(str::to_string))
        .collect()
}

fn texts(svg: &str) -> Vec<&str> {
    common::text_contents(svg)
}

#[test]
fn gauge_segments() {
    let chart = GaugeChart::from_json(include_str!("../asset/gauge_chart/segments.json")).unwrap();
    assert_eq!(vec![80.0, 140.0], chart.thresholds);
    let svg = chart.svg().unwrap();
    common::assert_snapshot!("gauge_chart/segments_json.svg", svg);

    // The scale in three segments, as long as their share of it; no arc of
    // progress over them.
    let arcs_of = arcs(&svg);
    let colors: Vec<&str> = arcs_of.iter().map(|a| a.0.as_str()).collect();
    assert_eq!(vec!["#91CC75", "#FAC858", "#E66"], colors);
    let degrees: Vec<usize> = arcs_of.iter().map(|a| a.2.round() as usize).collect();
    assert_eq!(vec![108, 81, 81], degrees);
    // The pointer is in the color of the segment it points at: 156 is in
    // the last one.
    assert_eq!(vec!["#E66"], pointers(&svg));
    assert!(texts(&svg).contains(&"156 km/h"));

    // Without colors of their own the segments take those of the series;
    // a threshold off the scale, or given twice, makes no segment.
    let json = |value: f32, rest: &str| {
        format!(
            r##"{{"thresholds": [50, 50, -10, 100, 700], "series_list": [{{"name": "a", "data": [{value}]}}]{rest}}}"##
        )
    };
    let svg = GaugeChart::from_json(&json(20.0, ""))
        .unwrap()
        .svg()
        .unwrap();
    let colors: Vec<String> = arcs(&svg).into_iter().map(|a| a.0).collect();
    assert_eq!(vec!["#5470C6", "#91CC75"], colors);
    assert_eq!(vec!["#5470C6"], pointers(&svg));
    let svg = GaugeChart::from_json(&json(50.0, ""))
        .unwrap()
        .svg()
        .unwrap();
    assert_eq!(vec!["#91CC75"], pointers(&svg));
    // A pointer color of one's own is kept.
    let svg = GaugeChart::from_json(&json(50.0, r##", "pointer_color": "#123456""##))
        .unwrap()
        .svg()
        .unwrap();
    assert_eq!(vec!["#123456"], pointers(&svg));
}

#[test]
fn gauge_with_several_pointers() {
    let json = r##"{"value_formatter": "{c}%", "series_list": [
        {"name": "CPU", "data": [72]},
        {"name": "Memory", "data": [48.5]},
        {"name": "Idle", "data": []},
        {"name": "Disk", "data": [230]}
    ]}"##;
    let svg = GaugeChart::from_json(json).unwrap().svg().unwrap();
    // A pointer for every series that has a value, in its color; the arc
    // is the scale alone.
    assert_eq!(vec!["#5470C6", "#91CC75", "#E66"], pointers(&svg));
    assert_eq!(1, arcs(&svg).len());
    // The values are listed, as they were given.
    let texts = texts(&svg);
    for line in ["CPU: 72%", "Memory: 48.5%", "Disk: 230%"] {
        assert!(texts.contains(&line), "{line} in {texts:?}");
    }
    assert!(!texts.iter().any(|t| t.starts_with("Idle:")));

    // One series: the arc of its progress, and its value written large.
    let single = r##"{"series_list": [{"name": "CPU", "data": [72]}]}"##;
    let svg = GaugeChart::from_json(single).unwrap().svg().unwrap();
    assert_eq!(2, arcs(&svg).len());
    assert_eq!(1, pointers(&svg).len());
    assert!(self::texts(&svg).contains(&"72"));
}

#[test]
fn gauge_rings() {
    let chart = GaugeChart::from_json(include_str!("../asset/gauge_chart/rings.json")).unwrap();
    assert!(chart.multi_ring);
    let svg = chart.svg().unwrap();
    common::assert_snapshot!("gauge_chart/rings_json.svg", svg);

    // A track and the progress on it for every series; no pointer.
    let arcs_of = arcs(&svg);
    assert_eq!(6, arcs_of.len());
    assert!(pointers(&svg).is_empty());
    let colors: Vec<&str> = arcs_of.iter().map(|a| a.0.as_str()).collect();
    assert_eq!(
        vec![
            "#E6E6E6", "#5470C6", "#E6E6E6", "#91CC75", "#E6E6E6", "#FAC858"
        ],
        colors
    );
    assert!(arcs_of.iter().all(|a| a.1 == "22"));
    // The progress is as long as the value: 82, 64 and 45% of the turn.
    let degrees: Vec<usize> = arcs_of.iter().map(|a| a.2.round() as usize).collect();
    assert_eq!(vec![360, 295, 360, 230, 360, 162], degrees);
    // The rings lie inside each other, and the values in the middle.
    assert!((arcs_of[2].3 - arcs_of[0].3 - 26.0).abs() < 0.1);
    assert!((arcs_of[4].3 - arcs_of[2].3 - 26.0).abs() < 0.1);
    let texts = texts(&svg);
    for line in ["Move 82%", "Exercise 64%", "Stand 45%"] {
        assert!(texts.contains(&line), "{line} in {texts:?}");
    }

    // Many rings are thinned to leave the middle free.
    let series: Vec<String> = (0..12)
        .map(|i| format!(r#"{{"name": "s{i}", "data": [{}]}}"#, i * 8))
        .collect();
    let json = format!(
        r#"{{"multi_ring": true, "arc_width": 30, "series_list": [{}]}}"#,
        series.join(", ")
    );
    let svg = GaugeChart::from_json(&json).unwrap().svg().unwrap();
    assert!(!svg.contains("NaN"));
    let width: f32 = arcs(&svg)[0].1.parse().unwrap();
    assert!((1.0..15.0).contains(&width), "{width}");

    let message = match GaugeChart::from_json(r#"{"multi_ring": 1}"#) {
        Ok(_) => panic!("accepted"),
        Err(e) => e.to_string(),
    };
    assert!(message.contains("multi_ring"), "{message}");
}
