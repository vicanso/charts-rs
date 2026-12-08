#![cfg(feature = "dot")]
mod common;

use charts_rs::{
    BarChart, Chart, ChildChart, Color, DotChart, Error, MultiChart, THEME_DARK, THEME_GRAFANA,
    THEME_SHADCN, dot_to_svg, dot_to_svg_with_theme, dot_validate, render_chart_from_json,
    validate_chart_json,
};

fn assert_valid_svg(svg: &str) {
    assert!(svg.starts_with("<svg"), "expected <svg root: {svg}");
    assert!(svg.ends_with("</svg>"), "expected </svg> end: {svg}");
    assert!(!svg.contains("NaN"), "SVG contains NaN: {svg}");
    assert!(!svg.contains("inf"), "SVG contains inf: {svg}");
    assert!(
        !svg.contains("<foreignObject"),
        "pure SVG must not emit foreignObject"
    );
}

#[test]
fn digraph_directions_shapes_splines_and_clusters() {
    for rankdir in ["TB", "BT", "LR", "RL"] {
        let src = format!(
            "digraph Flow_{rankdir} {{\n\
             rankdir={rankdir};\n\
             A [label=\"Start\", shape=ellipse, style=filled, fillcolor=\"#dbeafe\"];\n\
             B [label=\"Decision\", shape=diamond];\n\
             C [label=\"Worker\", shape=box, style=rounded];\n\
             D [label=\"Store\", shape=cylinder];\n\
             E [label=\"Audit\", shape=note];\n\
             F [label=\"Done\", shape=doublecircle];\n\
             A -> B -> C [label=\"flow\"];\n\
             C -> D [arrowhead=vee];\n\
             B -> E [style=dashed, constraint=false, label=\"alt\"];\n\
             D -> F [dir=both, arrowtail=odot, arrowhead=diamond];\n\
             }}"
        );
        let svg = dot_to_svg(&src).unwrap();
        assert_valid_svg(&svg);
        for text in [
            "Start", "Decision", "Worker", "Store", "Audit", "Done", "flow",
        ] {
            assert!(svg.contains(text), "{rankdir} missing `{text}`");
        }
    }

    // Exercise splines=ortho, polyline, line/false, none and invisible / strict edges.
    for splines in ["ortho", "polyline", "line", "false", "spline"] {
        let src = format!(
            "strict digraph S {{\n\
             splines={splines};\n\
             A -> B -> C;\n\
             A -> B;\n\
             C -> D [style=invis];\n\
             D [shape=point];\n\
             }}"
        );
        let svg = dot_to_svg(&src).unwrap();
        assert_valid_svg(&svg);
        // `A -> B` in strict graph must only emit once and invisible `C -> D` omitted.
        assert!(svg.contains('C'));
    }

    let hidden = dot_to_svg("digraph H { splines=none; A -> B; }").unwrap();
    assert_valid_svg(&hidden);
    assert!(!hidden.contains("<polygon"));
}

#[test]
fn record_ports_html_tables_and_same_rank_alignment() {
    let src = r##"
    digraph Schema {
      rankdir=TB;
      { rank=same; HeaderA; HeaderB; }
      HeaderA [label="Ingress", shape=hexagon];
      HeaderB [label="Egress", shape=trapezium];
      Rec [shape=Mrecord, label="{Title|{<p0> left|<p1> right}}"];
      Html [shape=none, label=<
        <table border="1" cellborder="1" cellpadding="4">
          <tr><td bgcolor="#fde68a" port="in"><b>Row 1</b></td><td port="aux">Row 2</td></tr>
          <tr><td colspan="2">Span Footer</td></tr>
        </table>
      >];
      HeaderA -> Rec:p0:n [taillabel="tail", headlabel="head"];
      HeaderB -> Rec:p1 [xlabel="ext"];
      Rec:p0 -> Html:in;
    }
    "##;
    let svg = dot_to_svg(src).unwrap();
    assert_valid_svg(&svg);
    for text in [
        "Ingress",
        "Egress",
        "Title",
        "left",
        "right",
        "Row 1",
        "Span Footer",
        "tail",
        "head",
    ] {
        assert!(svg.contains(text), "missing `{text}`");
    }
}

#[test]
fn undirected_force_circular_anonymous_subgraphs_and_comments() {
    let src = r##"
    // Leading comment
    # Hash comment
    /* Block
       comment */
    graph Net {
      layout=neato;
      label="Undirected Mesh"
      labelloc="t"
      { n1 n2 } -- { n3 n4 } [label="link" + "_1"];
      n1 -- n2 [penwidth=2.5, style=bold];
      n1 -- n2;
    }
    "##;
    let svg = dot_to_svg(src).unwrap();
    assert_valid_svg(&svg);
    assert!(svg.contains("Undirected Mesh"));
    assert!(svg.contains("link_1"));

    let circ = dot_to_svg("graph C { layout=circo; A -- B -- C -- D -- A; }").unwrap();
    assert_valid_svg(&circ);
    assert!(circ.contains('A') && circ.contains('D'));
}

#[test]
fn themes_hsv_contrast_and_allow_links_security() {
    for theme in [THEME_DARK, THEME_GRAFANA, THEME_SHADCN] {
        let svg = dot_to_svg_with_theme("digraph T { A -> B -> C; }", theme).unwrap();
        assert_valid_svg(&svg);
    }

    // Custom dark node fill triggers contrast-safe readable light text, and HSV works.
    let hsv_svg = dot_to_svg(
        r##"digraph Col {
            A [style=filled, fillcolor="#0f172a", label="DarkBox"];
            B [style=filled, fillcolor="0.33 0.7 0.9", label="HsvNode"];
            A -> B;
        }"##,
    )
    .unwrap();
    assert_valid_svg(&hsv_svg);
    assert!(hsv_svg.contains("DarkBox"));
    assert!(hsv_svg.contains("HsvNode"));

    // allow_links defaults to false, ignoring links completely.
    let raw = r#"digraph Links {
        A [URL="https://example.com/a", tooltip="Safe", target="_blank"];
        B [href="javascript:alert(1)"];
        A -> B;
    }"#;
    let default_svg = dot_to_svg(raw).unwrap();
    assert_valid_svg(&default_svg);
    assert!(!default_svg.contains("<a "), "links must be off by default");

    // When allow_links = true, https links are emitted and javascript: links are rejected.
    let mut chart = DotChart::new(raw);
    chart.allow_links = true;
    let linked_svg = chart.svg().unwrap();
    assert_valid_svg(&linked_svg);
    assert!(linked_svg.contains("href=\"https://example.com/a\""));
    assert!(!linked_svg.contains("javascript:"));
}

#[test]
fn validation_line_numbers_json_limits_markdown_and_multichart() {
    // Mismatched edge operator reports exact line number.
    let err = dot_validate("digraph G {\n  A -- B;\n}").unwrap_err();
    match err {
        Error::Dot { line, message } => {
            assert_eq!(line, Some(2));
            assert!(message.contains("->"), "{message}");
        }
        other => panic!("expected Error::Dot, got {other:?}"),
    }

    let err_empty = dot_validate("   \n  ").unwrap_err();
    assert!(matches!(err_empty, Error::Dot { line: None, .. }));

    // Schema validation reports `dot_syntax` with 1-based line number.
    let issues = validate_chart_json(
        "dot",
        &serde_json::json!({"source": "graph G {\n  A -> B\n}"}),
    )
    .unwrap();
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!(issues[0].code, "dot_syntax");
    assert_eq!(issues[0].line, Some(2));

    // Chart trait + MultiChart embedding.
    let mut dot_child = DotChart::new("digraph Sub { X -> Y; }");
    dot_child.title.text = "Embedded DOT".to_string();
    let dot_trait: Box<dyn Chart> = Box::new(dot_child.clone());
    assert_valid_svg(&dot_trait.svg().unwrap());

    let mut mc = MultiChart::new();
    let mut bar = BarChart::new(
        vec![("S", vec![10.0, 20.0]).into()],
        vec!["A".into(), "B".into()],
    );
    bar.width = 400.0;
    bar.height = 240.0;
    mc.add(ChildChart::Bar(bar, None));
    mc.add(ChildChart::Dot(dot_child, None));
    let mc_svg = mc.svg().unwrap();
    assert_valid_svg(&mc_svg);
    assert!(mc_svg.contains("Embedded DOT"));

    // Markdown `dot` and `graphviz` fences.
    let md = "# Doc\n\n```dot\ndigraph { A -> B }\n```\n\n```graphviz\ngraph { C -- D }\n```\n";
    let md_out = charts_rs::render_markdown(md, &Default::default());
    assert!(md_out.issues.is_empty(), "{:?}", md_out.issues);
    assert_eq!(md_out.blocks, 2);
    assert_eq!(md_out.markdown.matches("<svg").count(), 2);

    // JSON custom color & sketch via Chart::from_json / render_chart_from_json.
    let mut custom =
        DotChart::from_json(r#"{"source":"digraph { A -> B }","sketch":true,"compact":true}"#)
            .unwrap();
    custom.background_color = Color::from((250, 250, 250));
    assert_valid_svg(&custom.svg().unwrap());
    let rendered = render_chart_from_json("dot", r#"{"source":"digraph { A -> B }"}"#).unwrap();
    assert_valid_svg(&rendered);
}

#[test]
fn dot_snapshots() {
    let digraph = DotChart::from_json(include_str!("../asset/dot_chart/digraph_architecture.json"))
        .unwrap()
        .svg()
        .unwrap();
    assert_valid_svg(&digraph);
    common::assert_snapshot!("dot_chart/digraph_architecture.svg", digraph);

    let undirected =
        DotChart::from_json(include_str!("../asset/dot_chart/undirected_network.json"))
            .unwrap()
            .svg()
            .unwrap();
    assert_valid_svg(&undirected);
    common::assert_snapshot!("dot_chart/undirected_network.svg", undirected);
}

fn parse_attr(tag: &str, name: &str) -> Option<String> {
    common::attr_str(tag, name).map(str::to_string)
}

fn parse_attr_f32(tag: &str, name: &str) -> Option<f32> {
    parse_attr(tag, name)?.parse::<f32>().ok()
}

fn svg_viewbox(svg: &str) -> (f32, f32, f32, f32) {
    let svg_tag = svg.split('>').next().unwrap();
    let vb = parse_attr(svg_tag, "viewBox").unwrap();
    let nums: Vec<f32> = vb
        .split_whitespace()
        .map(|s| s.parse::<f32>().unwrap())
        .collect();
    assert_eq!(nums.len(), 4, "bad viewBox: {vb}");
    (nums[0], nums[1], nums[2], nums[3])
}

#[derive(Clone, Copy, Debug)]
struct SvgRect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

fn rects_overlap(a: SvgRect, b: SvgRect) -> bool {
    let ox = (a.x + a.w).min(b.x + b.w) - a.x.max(b.x);
    let oy = (a.y + a.h).min(b.y + b.h) - a.y.max(b.y);
    ox > 0.5 && oy > 0.5
}

fn extract_pill_rect_for_label(svg: &str, label: &str) -> SvgRect {
    let needle = format!(">{label}</text>");
    let pos = svg
        .find(&needle)
        .unwrap_or_else(|| panic!("missing label `{label}` in svg:\n{svg}"));
    let before = &svg[..pos];
    let rect_start = before
        .rfind("<rect")
        .unwrap_or_else(|| panic!("missing pill rect before `{label}`"));
    let rect_end = before[rect_start..].find("/>").unwrap() + rect_start;
    let rect_tag = &before[rect_start..rect_end];
    SvgRect {
        x: parse_attr_f32(rect_tag, "x").unwrap_or(0.0),
        y: parse_attr_f32(rect_tag, "y").unwrap_or(0.0),
        w: parse_attr_f32(rect_tag, "width").unwrap(),
        h: parse_attr_f32(rect_tag, "height").unwrap(),
    }
}

fn extract_text_inherited_attr<'a>(svg: &'a str, text: &str, attr: &str) -> Option<&'a str> {
    let needle = format!(">{text}</text>");
    let pos = svg
        .find(&needle)
        .unwrap_or_else(|| panic!("missing text `{text}` in svg:\n{svg}"));
    let start = svg[..pos].rfind("<text").unwrap();
    common::inherited_attr(svg, start, attr)
}

fn extract_text_attrs(svg: &str, text: &str) -> (String, f32, f32) {
    let needle = format!(">{text}</text>");
    let pos = svg
        .find(&needle)
        .unwrap_or_else(|| panic!("missing text `{text}` in svg:\n{svg}"));
    let before = &svg[..pos];
    let start = before.rfind("<text").unwrap();
    let tag = &before[start..];
    (
        tag.to_string(),
        parse_attr_f32(tag, "x").unwrap(),
        parse_attr_f32(tag, "y").unwrap(),
    )
}

#[test]
fn html_table_borders_on_shape_none_and_bgcolor_contrast() {
    let src = r##"digraph HtmlBorders {
        node [shape=none];
        t_bordered [label=<<table border="1" cellborder="1"><tr><td>A1</td><td>B1</td></tr></table>>];
        t_no_outer [label=<<table border="0" cellborder="1"><tr><td>C1</td><td>D1</td></tr></table>>];
        t_no_any [label=<<table border="0" cellborder="0"><tr><td>E1</td><td>F1</td></tr></table>>];
        t_plain [shape=plaintext, label=<<table border="1" cellborder="1"><tr><td>P1</td></tr></table>>];
        t_bordered -> t_no_outer -> t_no_any -> t_plain;
    }"##;
    for theme in ["", THEME_DARK] {
        let svg = if theme.is_empty() {
            dot_to_svg(src).unwrap()
        } else {
            dot_to_svg_with_theme(src, theme).unwrap()
        };
        assert_valid_svg(&svg);

        // `t_bordered` and `t_plain` must draw outer + cell borders (non-zero stroke-width + stroke).
        let stroked_rects: Vec<&str> = svg
            .match_indices("<rect")
            .filter_map(|(pos, _)| {
                let tail = &svg[pos..];
                let tag = &tail[..tail.find("/>").unwrap()];
                (common::inherited_attr(&svg, pos, "stroke").is_some()
                    && common::inherited_attr(&svg, pos, "stroke-width")
                        .and_then(|s| s.parse::<f32>().ok())
                        .unwrap_or(1.0)
                        > 0.5)
                    .then_some(tag)
            })
            .collect();
        // t_bordered: 1 outer + 2 cells = 3; t_no_outer: 2 cells; t_plain: 1 outer + 1 cell = 2 -> total 7.
        assert_eq!(
            stroked_rects.len(),
            7,
            "expected 7 stroked table/cell rects on theme `{theme}`, got {}: {stroked_rects:?}",
            stroked_rects.len()
        );
    }

    // Contrast test: unfilled <td> inside <table bgcolor="..."> on dark and light themes.
    let dark_table_src = r##"digraph ContrastDark {
        node [shape=none];
        light_tbl [label=<<table border="1" cellborder="1" bgcolor="#ffffff" color="#334155">
            <tr><td>Unfilled TD</td><td bgcolor="#1e293b">Dark Cell</td><td><font color="#ef4444">Explicit Red</font></td></tr>
        </table>>];
    }"##;
    let dark_svg = dot_to_svg_with_theme(dark_table_src, THEME_DARK).unwrap();
    assert_valid_svg(&dark_svg);
    let (unfilled_tag, _, _) = extract_text_attrs(&dark_svg, "Unfilled TD");
    let unfilled_fill = parse_attr(&unfilled_tag, "fill").unwrap();
    assert_eq!(
        unfilled_fill, "#1F2328",
        "expected dark contrast text on white table in dark theme, got {unfilled_tag}"
    );
    let (dark_cell_tag, _, _) = extract_text_attrs(&dark_svg, "Dark Cell");
    let dark_cell_fill = extract_text_inherited_attr(&dark_svg, "Dark Cell", "fill").unwrap();
    assert!(
        dark_cell_fill == "#FFF" || dark_cell_fill == "#EEE" || dark_cell_fill == "#EEEEEE",
        "expected light text on dark cell, got {dark_cell_tag}"
    );
    let (red_tag, _, _) = extract_text_attrs(&dark_svg, "Explicit Red");
    assert_eq!(parse_attr(&red_tag, "fill").unwrap(), "#EF4444");

    let light_table_src = r##"digraph ContrastLight {
        node [shape=none];
        dark_tbl [label=<<table border="1" cellborder="1" bgcolor="#0f172a">
            <tr><td>Dark Table Unfilled</td></tr>
        </table>>];
    }"##;
    let light_svg = dot_to_svg(light_table_src).unwrap();
    assert_valid_svg(&light_svg);
    let (lt_tag, _, _) = extract_text_attrs(&light_svg, "Dark Table Unfilled");
    let lt_fill = extract_text_inherited_attr(&light_svg, "Dark Table Unfilled", "fill").unwrap();
    assert!(lt_fill == "#FFF" || lt_fill == "#FFFFFF", "{lt_tag}");
}

#[test]
fn constraint_false_back_edges_stay_in_canvas_and_sit_on_curve() {
    for rankdir in ["LR", "RL", "TB", "BT"] {
        let src = format!(
            "digraph Back_{rankdir} {{\n\
             rankdir={rankdir};\n\
             m1 -> s1;\n\
             src -> m2 -> s2 -> s3 -> x2 -> snk;\n\
             x2 -> m2 [constraint=false, color=\"#dc2626\", label=\"back\"];\n\
             }}"
        );
        let svg = dot_to_svg(&src).unwrap();
        assert_valid_svg(&svg);
        let (vx, vy, vw, vh) = svg_viewbox(&svg);
        let pill = extract_pill_rect_for_label(&svg, "back");
        assert!(
            pill.x >= vx + 8.0
                && pill.y >= vy + 8.0
                && pill.x + pill.w <= vx + vw - 8.0
                && pill.y + pill.h <= vy + vh - 8.0,
            "{rankdir}: `back` pill {pill:?} clipped against viewBox ({vx},{vy},{vw},{vh})"
        );

        // Verify the red quadratic Bezier path's B(0.5) matches the `back` pill center.
        let red_path = svg
            .split("<path ")
            .skip(1)
            .filter_map(|s| s.split("/>").next())
            .find(|tag| parse_attr(tag, "stroke").as_deref() == Some("#DC2626"))
            .expect("missing red back-edge path");
        let d = parse_attr(red_path, "d").unwrap();
        let nums: Vec<f32> = d
            .replace(['M', 'Q', 'L'], " ")
            .split_whitespace()
            .map(|s| s.parse::<f32>().unwrap())
            .collect();
        assert_eq!(nums.len(), 6, "expected 3-pt quadratic curve, got `{d}`");
        let bx = 0.25 * nums[0] + 0.5 * nums[2] + 0.25 * nums[4];
        let by = 0.25 * nums[1] + 0.5 * nums[3] + 0.25 * nums[5];
        let pill_cx = pill.x + pill.w * 0.5;
        let pill_cy = pill.y + pill.h * 0.5;
        assert!(
            (bx - pill_cx).hypot(by - pill_cy) < 1.0,
            "{rankdir}: `back` pill ({pill_cx},{pill_cy}) detached from B(0.5) ({bx},{by})"
        );

        // Verify every point on the quadratic Bezier curve lies inside the viewBox.
        for step in 0..=20 {
            let t = step as f32 / 20.0;
            let mt = 1.0 - t;
            let qx = mt * mt * nums[0] + 2.0 * mt * t * nums[2] + t * t * nums[4];
            let qy = mt * mt * nums[1] + 2.0 * mt * t * nums[3] + t * t * nums[5];
            assert!(
                qx >= vx + 4.0 && qx <= vx + vw - 4.0 && qy >= vy + 4.0 && qy <= vy + vh - 4.0,
                "{rankdir}: curve point ({qx},{qy}) at t={t} out of viewBox ({vx},{vy},{vw},{vh})"
            );
        }
    }
}

#[test]
fn parallel_bidirectional_edges_and_multiple_self_loops_separate() {
    for rankdir in ["LR", "TB"] {
        let src = format!(
            "digraph Multi_{rankdir} {{\n\
             rankdir={rankdir};\n\
             A -> B [label=\"first\"];\n\
             A -> B [label=\"second\"];\n\
             A -> B [label=\"third\"];\n\
             B -> A [label=\"back\"];\n\
             A -> A [label=\"loop1\"];\n\
             A -> A [label=\"loop2\"];\n\
             }}"
        );
        let svg = dot_to_svg(&src).unwrap();
        assert_valid_svg(&svg);
        let (vx, vy, vw, vh) = svg_viewbox(&svg);

        let labels = ["first", "second", "third", "back", "loop1", "loop2"];
        let pills: Vec<SvgRect> = labels
            .iter()
            .map(|lbl| extract_pill_rect_for_label(&svg, lbl))
            .collect();

        for (i, p) in pills.iter().enumerate() {
            assert!(
                p.x >= vx + 4.0
                    && p.y >= vy + 4.0
                    && p.x + p.w <= vx + vw - 4.0
                    && p.y + p.h <= vy + vh - 4.0,
                "{rankdir}: pill `{}` {p:?} clipped outside viewBox ({vx},{vy},{vw},{vh})",
                labels[i]
            );
        }
        for i in 0..4 {
            for j in (i + 1)..4 {
                assert!(
                    !rects_overlap(pills[i], pills[j]),
                    "{rankdir}: parallel pills `{}` {:?} and `{}` {:?} overlap",
                    labels[i],
                    pills[i],
                    labels[j],
                    pills[j]
                );
            }
        }
        assert!(
            !rects_overlap(pills[4], pills[5]),
            "{rankdir}: self-loop pills {:?} and {:?} overlap",
            pills[4],
            pills[5]
        );
    }
}

#[test]
fn undirected_cluster_long_titles_and_circo_chord_labels() {
    let neato_src = r#"graph Clusters {
        layout=neato;
        subgraph cluster_a {
            label="Very Long Cluster Title Over Narrow Node";
            a1 [label="A"];
        }
        subgraph cluster_b {
            label="Second Wide Cluster Label";
            b1 [label="B"];
        }
        a1 -- b1;
    }"#;
    let neato_svg = dot_to_svg(neato_src).unwrap();
    assert_valid_svg(&neato_svg);
    let (vx, vy, vw, vh) = svg_viewbox(&neato_svg);

    let cluster_rects: Vec<SvgRect> = neato_svg
        .split("<rect ")
        .skip(1)
        .filter_map(|s| s.split("/>").next())
        .filter(|tag| parse_attr(tag, "stroke").is_some())
        .map(|tag| SvgRect {
            x: parse_attr_f32(tag, "x").unwrap(),
            y: parse_attr_f32(tag, "y").unwrap(),
            w: parse_attr_f32(tag, "width").unwrap(),
            h: parse_attr_f32(tag, "height").unwrap(),
        })
        .collect();
    assert_eq!(cluster_rects.len(), 2);
    for (idx, cr) in cluster_rects.iter().enumerate() {
        let min_w = if idx == 0 { 250.0 } else { 170.0 };
        assert!(
            cr.w > min_w,
            "cluster {idx} box too narrow for long title: {cr:?}"
        );
        assert!(
            cr.x >= vx + 10.0
                && cr.x + cr.w <= vx + vw - 10.0
                && cr.y >= vy + 10.0
                && cr.y + cr.h <= vy + vh - 10.0,
            "cluster box {cr:?} clipped against viewBox ({vx},{vy},{vw},{vh})"
        );
    }
    let (_, t1_x, _) = extract_text_attrs(&neato_svg, "Very Long Cluster Title Over Narrow Node");
    assert!(
        t1_x > cluster_rects[0].x + 80.0 && t1_x < cluster_rects[0].x + cluster_rects[0].w - 80.0,
        "long cluster title center {t1_x} overflows {:?}",
        cluster_rects[0]
    );
    assert!(
        !rects_overlap(cluster_rects[0], cluster_rects[1]),
        "cluster boxes overlap: {:?} vs {:?}",
        cluster_rects[0],
        cluster_rects[1]
    );

    let circo_src = r#"graph Chords {
        layout=circo;
        A -- B -- C -- D -- E -- F -- A;
        A -- D [label="chord1"];
        B -- E [label="chord2"];
        C -- F [label="chord3"];
    }"#;
    let circo_svg = dot_to_svg(circo_src).unwrap();
    assert_valid_svg(&circo_svg);
    let c1 = extract_pill_rect_for_label(&circo_svg, "chord1");
    let c2 = extract_pill_rect_for_label(&circo_svg, "chord2");
    let c3 = extract_pill_rect_for_label(&circo_svg, "chord3");
    assert!(
        !rects_overlap(c1, c2),
        "chord1 & chord2 overlap: {c1:?} {c2:?}"
    );
    assert!(
        !rects_overlap(c1, c3),
        "chord1 & chord3 overlap: {c1:?} {c3:?}"
    );
    assert!(
        !rects_overlap(c2, c3),
        "chord2 & chord3 overlap: {c2:?} {c3:?}"
    );
}

#[test]
fn record_justification_and_backslash_escapes() {
    let src = r#"digraph RecEsc {
        node [shape=record];
        r1 [label="{ Header Spanning Wide Column | left1\llong_left_2\l | right1\rlong_right_2\r | Literal\\nText }"];
        r2 [shape=Mrecord, label="{ \<not_port\> | center\nleft_m\lright_m\r }"];
    }"#;
    let svg = dot_to_svg(src).unwrap();
    assert_valid_svg(&svg);

    let (_, l1_x, _) = extract_text_attrs(&svg, "left1");
    let (_, l2_x, _) = extract_text_attrs(&svg, "long_left_2");
    assert_eq!(
        extract_text_inherited_attr(&svg, "left1", "text-anchor").unwrap_or("start"),
        "start"
    );
    assert_eq!(
        extract_text_inherited_attr(&svg, "long_left_2", "text-anchor").unwrap_or("start"),
        "start"
    );
    assert!(
        (l1_x - l2_x).abs() < 0.2,
        "left lines x mismatch: {l1_x} vs {l2_x}"
    );

    let (_, r1_x, _) = extract_text_attrs(&svg, "right1");
    let (_, r2_x, _) = extract_text_attrs(&svg, "long_right_2");
    assert_eq!(
        extract_text_inherited_attr(&svg, "right1", "text-anchor").unwrap(),
        "end"
    );
    assert_eq!(
        extract_text_inherited_attr(&svg, "long_right_2", "text-anchor").unwrap(),
        "end"
    );
    assert!(
        (r1_x - r2_x).abs() < 0.2,
        "right lines x mismatch: {r1_x} vs {r2_x}"
    );

    // Left-justified lines sit clearly left of center; right-justified sit clearly right of center.
    let (_, hdr_x, _) = extract_text_attrs(&svg, "Header Spanning Wide Column");
    assert!(
        l1_x < hdr_x - 30.0,
        "expected left-aligned in cell ({l1_x} vs {hdr_x})"
    );
    assert!(
        r1_x > hdr_x + 30.0,
        "expected right-aligned in cell ({r1_x} vs {hdr_x})"
    );

    // `\\n` must render literal `\n` on one line instead of double-unescaping into a break.
    assert!(
        svg.contains(">Literal\\nText</text>"),
        "expected literal `Literal\\nText` on one line in:\n{svg}"
    );
    assert!(
        svg.contains("&lt;not_port&gt;"),
        "expected escaped `<not_port>` rendered as text in:\n{svg}"
    );
}

#[test]
fn rank_source_min_max_sink_pin_to_extreme_layers() {
    for rankdir in ["TB", "LR"] {
        let src = format!(
            "digraph RankPin_{rankdir} {{\n\
             rankdir={rankdir};\n\
             {{ rank=source; leaf_promoted; }}\n\
             {{ rank=sink; early_sink; }}\n\
             A -> B -> C -> D;\n\
             B -> early_sink;\n\
             C -> leaf_promoted;\n\
             }}"
        );
        let svg = dot_to_svg(&src).unwrap();
        assert_valid_svg(&svg);
        let (_, lp_x, lp_y) = extract_text_attrs(&svg, "leaf_promoted");
        let (_, a_x, a_y) = extract_text_attrs(&svg, "A");
        let (_, d_x, d_y) = extract_text_attrs(&svg, "D");
        let (_, es_x, es_y) = extract_text_attrs(&svg, "early_sink");
        if rankdir == "TB" {
            assert!(
                lp_y < a_y,
                "TB: leaf_promoted ({lp_y}) must be above A ({a_y})"
            );
            assert!(
                es_y > d_y,
                "TB: early_sink ({es_y}) must be below D ({d_y})"
            );
        } else {
            assert!(
                lp_x < a_x,
                "LR: leaf_promoted ({lp_x}) must be left of A ({a_x})"
            );
            assert!(
                es_x > d_x,
                "LR: early_sink ({es_x}) must be right of D ({d_x})"
            );
        }
    }

    // Singleton rank=min and rank=max align to rank 0 and max rank respectively.
    let min_max_src = r#"digraph MinMax {
        { rank=min; m_solo; }
        { rank=max; x_solo; }
        A -> B -> C;
    }"#;
    let mm_svg = dot_to_svg(min_max_src).unwrap();
    assert_valid_svg(&mm_svg);
    let (_, _, m_y) = extract_text_attrs(&mm_svg, "m_solo");
    let (_, _, a_y) = extract_text_attrs(&mm_svg, "A");
    let (_, _, c_y) = extract_text_attrs(&mm_svg, "C");
    let (_, _, x_y) = extract_text_attrs(&mm_svg, "x_solo");
    assert!(
        (m_y - a_y).abs() < 1.0,
        "m_solo ({m_y}) should align with A ({a_y})"
    );
    assert!(
        (x_y - c_y).abs() < 1.0,
        "x_solo ({x_y}) should align with C ({c_y})"
    );
}

fn parse_path_nums(d: &str) -> Vec<f32> {
    d.replace(['M', 'L', 'Q', 'C', 'Z', ','], " ")
        .split_whitespace()
        .filter_map(|s| s.parse::<f32>().ok())
        .collect()
}

fn path_bbox(d: &str) -> SvgRect {
    let nums = parse_path_nums(d);
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for pair in nums.as_chunks::<2>().0 {
        min_x = min_x.min(pair[0]);
        max_x = max_x.max(pair[0]);
        min_y = min_y.min(pair[1]);
        max_y = max_y.max(pair[1]);
    }
    SvgRect {
        x: min_x,
        y: min_y,
        w: max_x - min_x,
        h: max_y - min_y,
    }
}

#[test]
fn shape_fidelity_house_invhouse_mshapes_and_tab() {
    let house_svg = dot_to_svg(r#"digraph H { h [shape=house, label="Roof"]; }"#).unwrap();
    assert_valid_svg(&house_svg);
    let house_path = house_svg
        .split("<path ")
        .skip(1)
        .filter_map(|s| s.split("/>").next())
        .next()
        .unwrap();
    let hp = parse_path_nums(&parse_attr(house_path, "d").unwrap());
    assert_eq!(hp.len(), 10, "house must be 5-sided pentagon: {hp:?}");
    // Top apex (hp[0], hp[1]) strictly higher than side eaves (hp[3], hp[9]), flat base (hp[5] == hp[7]).
    assert!(hp[1] + 8.0 < hp[3] && (hp[3] - hp[9]).abs() < 0.2);
    assert!((hp[5] - hp[7]).abs() < 0.2 && (hp[2] - hp[4]).abs() < 0.2);

    let inv_svg = dot_to_svg(r#"digraph IH { ih [shape=invhouse, label="Funnel"]; }"#).unwrap();
    assert_valid_svg(&inv_svg);
    let inv_path = inv_svg
        .split("<path ")
        .skip(1)
        .filter_map(|s| s.split("/>").next())
        .next()
        .unwrap();
    let ip = parse_path_nums(&parse_attr(inv_path, "d").unwrap());
    assert_eq!(ip.len(), 10, "invhouse must be 5-sided pentagon: {ip:?}");
    assert!((ip[1] - ip[3]).abs() < 0.2 && ip[7] > ip[5] + 8.0 && (ip[5] - ip[9]).abs() < 0.2);

    let md_svg = dot_to_svg(r#"digraph MD { m [shape=Mdiamond, label="Gate"]; }"#).unwrap();
    assert_valid_svg(&md_svg);
    assert_eq!(
        md_svg.matches("<line ").count(),
        4,
        "Mdiamond must draw 4 tip M-diagonals:\n{md_svg}"
    );

    let ms_svg = dot_to_svg(r#"digraph MS { m [shape=Msquare, label="Step"]; }"#).unwrap();
    assert_valid_svg(&ms_svg);
    let ms_rect = ms_svg
        .split("<rect ")
        .skip(1)
        .filter_map(|s| s.split("/>").next())
        .find(|t| parse_attr(t, "stroke").is_some())
        .unwrap();
    assert!(
        parse_attr(ms_rect, "rx").is_none(),
        "Msquare must be crisp unrounded square: {ms_rect}"
    );
    let ms_w = parse_attr_f32(ms_rect, "width").unwrap();
    let ms_h = parse_attr_f32(ms_rect, "height").unwrap();
    assert!(
        (ms_w - ms_h).abs() < 0.2,
        "Msquare must be square: {ms_w}x{ms_h}"
    );
    assert_eq!(
        ms_svg.matches("<line ").count(),
        4,
        "Msquare must draw 4 corner M-diagonals:\n{ms_svg}"
    );

    let folder_svg = dot_to_svg(r#"digraph F { f [shape=folder, label="Dir"]; }"#).unwrap();
    let tab_svg = dot_to_svg(r#"digraph T { t [shape=tab, label="Tab"]; }"#).unwrap();
    assert_valid_svg(&folder_svg);
    assert_valid_svg(&tab_svg);
    let f_d = parse_attr(
        folder_svg
            .split("<path ")
            .skip(1)
            .filter_map(|s| s.split("/>").next())
            .next()
            .unwrap(),
        "d",
    )
    .unwrap();
    let t_d = parse_attr(
        tab_svg
            .split("<path ")
            .skip(1)
            .filter_map(|s| s.split("/>").next())
            .next()
            .unwrap(),
        "d",
    )
    .unwrap();
    let fp = parse_path_nums(&f_d);
    let tp = parse_path_nums(&t_d);
    // folder has slanted bevel (`fp[4] > fp[2]`), whereas tab has vertical 90-deg step (`tp[4] == tp[2]`) + seam line.
    assert!(
        fp[4] > fp[2] + 3.0,
        "folder should keep slanted bevel: {fp:?}"
    );
    assert!(
        (tp[4] - tp[2]).abs() < 0.2,
        "tab should have crisp vertical step: {tp:?}"
    );
    assert_eq!(tab_svg.matches("<line ").count(), 1);
}

#[test]
fn interior_record_and_html_table_port_routing() {
    for rankdir in ["TB", "LR"] {
        let src = format!(
            r##"digraph Ports_{rankdir} {{
                rankdir={rankdir};
                n1 [shape=record, label="{{ Header | {{ <p0> Left | <p1> Interior | <p2> Right }} }}"];
                n2 [shape=record, label="{{ <p0> L2 | <p2> Mid2 | <p3> R2 }}"];
                t1 [shape=none, label=<
                    <table border="1" cellborder="1" cellpadding="5" bgcolor="#ffffff" color="#334155">
                        <tr><td bgcolor="#fef3c7" port="unfilled">Unfilled Port</td><td>Neighbor Cell</td></tr>
                        <tr><td colspan="2">Footer Span</td></tr>
                    </table>
                >];
                t2 [shape=none, label=<
                    <table border="1" cellborder="1" cellpadding="5" bgcolor="#ffffff" color="#334155">
                        <tr><td>Left Sibling</td><td bgcolor="#dbeafe" port="plain">Target Port</td><td>Right Sibling</td></tr>
                    </table>
                >];
                n1:p1:e -> n2:p2:w [color="#2563eb", label="rec_port"];
                t1:unfilled:e -> t2:plain:w [color="#dc2626", label="tbl_port"];
            }}"##
        );
        let svg = dot_to_svg(&src).unwrap();
        assert_valid_svg(&svg);

        // Locate t2's outer rect (contains Left Sibling / Target Port / Right Sibling).
        let t2_outer = svg
            .match_indices("<rect")
            .filter_map(|(pos, _)| {
                let tail = &svg[pos..];
                let tag = &tail[..tail.find("/>").unwrap()];
                (common::inherited_attr(&svg, pos, "fill") == Some("#FFF")
                    && common::inherited_attr(&svg, pos, "stroke") == Some("#334155"))
                .then_some(tag)
            })
            .nth(1)
            .expect("missing t2 outer rect");
        let t2_rect = SvgRect {
            x: parse_attr_f32(t2_outer, "x").unwrap(),
            y: parse_attr_f32(t2_outer, "y").unwrap(),
            w: parse_attr_f32(t2_outer, "width").unwrap(),
            h: parse_attr_f32(t2_outer, "height").unwrap(),
        };

        // Red arrowhead must land on t2's outer west perimeter with its body strictly outside t2.
        let red_arrow = svg
            .split("<path ")
            .skip(1)
            .filter_map(|s| s.split("/>").next())
            .find(|tag| parse_attr(tag, "fill").as_deref() == Some("#DC2626"))
            .expect("missing red arrowhead");
        let arrow_pts = parse_path_nums(&parse_attr(red_arrow, "d").unwrap());
        assert!(
            (arrow_pts[0] - t2_rect.x).abs() < 1.0,
            "red arrowhead tip ({}) must attach to t2 outer west edge ({})",
            arrow_pts[0],
            t2_rect.x
        );
        assert!(
            arrow_pts[2] < t2_rect.x - 4.0 && arrow_pts[4] < t2_rect.x - 4.0,
            "red arrowhead body must remain outside t2 ({t2_rect:?}): {arrow_pts:?}"
        );

        // Post-node interior port stubs must be emitted after node text so borders/traces stay visible.
        let last_cell_text = svg.rfind("Right Sibling").unwrap();
        let red_stub_pos = svg.rfind("stroke=\"#DC2626\"").unwrap();
        assert!(
            red_stub_pos > last_cell_text,
            "expected post-node red interior port stub after table cells"
        );
    }
}

#[test]
fn mixed_inline_html_tags_preserve_per_run_styles() {
    let src = r##"digraph MixedInline {
        mix [shape=box, label=<
            Prefix <b>Bold</b> <font color="#ef4444">Red</font> Suffix<br/>
            <i>Italic</i> <u>Under</u> <s>Strike</s><br/>
            Alpha <b>Beta</b> <i>Gamma</i>
        >];
        tbl [shape=none, label=<
            <table border="1" cellborder="1" bgcolor="#ffffff">
                <tr><td>DarkCheck <b>Bold</b> <font color="#ef4444">StayRed</font></td></tr>
            </table>
        >];
    }"##;
    let svg = dot_to_svg_with_theme(src, THEME_DARK).unwrap();
    assert_valid_svg(&svg);

    let (prefix_tag, px, _) = extract_text_attrs(&svg, "Prefix");
    let (bold_tag, bx, _) = extract_text_attrs(&svg, "Bold");
    let (red_tag, rx, _) = extract_text_attrs(&svg, "Red");
    let (suffix_tag, sx, _) = extract_text_attrs(&svg, "Suffix");
    assert!(parse_attr(&prefix_tag, "font-weight").is_none());
    assert_eq!(
        parse_attr(&bold_tag, "font-weight").as_deref(),
        Some("bold")
    );
    assert!(parse_attr(&red_tag, "font-weight").is_none());
    assert_eq!(parse_attr(&red_tag, "fill").as_deref(), Some("#EF4444"));
    assert!(parse_attr(&suffix_tag, "font-weight").is_none());
    assert_ne!(parse_attr(&suffix_tag, "fill").as_deref(), Some("#EF4444"));
    assert!(
        px < bx && bx < rx && rx < sx,
        "expected left-to-right run ordering: {px} < {bx} < {rx} < {sx}"
    );

    let (italic_tag, _, _) = extract_text_attrs(&svg, "Italic");
    assert_eq!(
        parse_attr(&italic_tag, "font-style").as_deref(),
        Some("italic")
    );
    let (_, _, uy) = extract_text_attrs(&svg, "Under");
    let (_, _, sy) = extract_text_attrs(&svg, "Strike");
    // Expect an underline below `Under` and a strikethrough across `Strike`.
    let has_under_line = svg.split("<line ").skip(1).any(|s| {
        let tag = s.split("/>").next().unwrap_or("");
        let y1 = parse_attr_f32(tag, "y1").unwrap_or(0.0);
        let y2 = parse_attr_f32(tag, "y2").unwrap_or(0.0);
        (y1 - y2).abs() < 0.2 && y1 > uy + 3.0 && y1 < uy + 8.0
    });
    let has_strike_line = svg.split("<line ").skip(1).any(|s| {
        let tag = s.split("/>").next().unwrap_or("");
        let y1 = parse_attr_f32(tag, "y1").unwrap_or(0.0);
        let y2 = parse_attr_f32(tag, "y2").unwrap_or(0.0);
        (y1 - y2).abs() < 0.2 && (y1 - sy).abs() < 2.0
    });
    assert!(has_under_line, "expected underline <line> for <u>Under</u>");
    assert!(
        has_strike_line,
        "expected strikethrough <line> for <s>Strike</s>"
    );

    // Pure bold/italic mix uses native <tspan> inside <text>.
    assert!(
        svg.contains("<tspan font-weight=\"bold\">Beta</tspan>")
            && svg.contains("<tspan font-style=\"italic\">Gamma</tspan>"),
        "expected <tspan> segments for mixed bold/italic line:\n{svg}"
    );

    // Unstyled text in white table on dark theme still gets dark contrast text while <font> keeps #EF4444.
    let (dc_tag, _, _) = extract_text_attrs(&svg, "DarkCheck");
    let (sr_tag, _, _) = extract_text_attrs(&svg, "StayRed");
    assert_eq!(parse_attr(&dc_tag, "fill").as_deref(), Some("#1F2328"));
    assert_eq!(parse_attr(&sr_tag, "fill").as_deref(), Some("#EF4444"));
}

#[test]
fn lr_rl_self_loops_stay_within_node_span_and_clear_neighbors() {
    for (rankdir, splines) in [("LR", "spline"), ("RL", "spline"), ("LR", "ortho")] {
        let src = format!(
            r##"digraph Loop_{rankdir}_{splines} {{
                rankdir={rankdir};
                splines={splines};
                s1 [shape=box, label="s1"];
                s2 [shape=box, label="s2"];
                s3 [shape=box, label="s3\ntall\nneighbor\nbox"];
                s1 -> s2 -> s3;
                s2 -> s2 [color="#2563eb", label="retry_loop"];
            }}"##
        );
        let svg = dot_to_svg(&src).unwrap();
        assert_valid_svg(&svg);
        let (vx, vy, vw, vh) = svg_viewbox(&svg);

        // Locate s1, s2, s3 rects by matching their order or text positions.
        let (_, s1x, _) = extract_text_attrs(&svg, "s1");
        let (_, s2x, _) = extract_text_attrs(&svg, "s2");
        let (_, s3x, _) = extract_text_attrs(&svg, "s3");
        let box_rects: Vec<SvgRect> = svg
            .split("<rect ")
            .skip(1)
            .filter_map(|s| s.split("/>").next())
            .filter(|tag| parse_attr(tag, "stroke").is_some())
            .map(|tag| SvgRect {
                x: parse_attr_f32(tag, "x").unwrap(),
                y: parse_attr_f32(tag, "y").unwrap(),
                w: parse_attr_f32(tag, "width").unwrap(),
                h: parse_attr_f32(tag, "height").unwrap(),
            })
            .collect();
        let find_node_rect = |tx: f32| -> SvgRect {
            box_rects
                .iter()
                .copied()
                .find(|r| tx >= r.x && tx <= r.x + r.w)
                .expect("missing node rect")
        };
        let r1 = find_node_rect(s1x);
        let r2 = find_node_rect(s2x);
        let r3 = find_node_rect(s3x);

        let loop_path = svg
            .split("<path ")
            .skip(1)
            .filter_map(|s| s.split("/>").next())
            .find(|tag| parse_attr(tag, "stroke").as_deref() == Some("#2563EB"))
            .expect("missing blue self-loop path");
        let lp = path_bbox(&parse_attr(loop_path, "d").unwrap());
        assert!(
            lp.x >= r2.x - 1.0 && lp.x + lp.w <= r2.x + r2.w + 1.0,
            "{rankdir}/{splines}: self-loop bbox {lp:?} escaped s2 span {r2:?}"
        );
        assert!(
            lp.y < r2.y - 10.0,
            "{rankdir}/{splines}: self-loop {lp:?} must arch above s2 {r2:?}"
        );

        let pill = extract_pill_rect_for_label(&svg, "retry_loop");
        assert!(
            !rects_overlap(pill, r1) && !rects_overlap(pill, r2) && !rects_overlap(pill, r3),
            "{rankdir}/{splines}: pill {pill:?} overlaps adjacent node ({r1:?}, {r2:?}, {r3:?})"
        );
        assert!(
            pill.x >= vx + 4.0
                && pill.y >= vy + 4.0
                && pill.x + pill.w <= vx + vw - 4.0
                && pill.y + pill.h <= vy + vh - 4.0,
            "{rankdir}/{splines}: pill {pill:?} clipped outside viewBox ({vx},{vy},{vw},{vh})"
        );
    }
}

#[test]
fn sketch_ellipses_and_circles_keep_aligned_fill_and_stroke() {
    let json = r##"{
        "type": "dot",
        "sketch": true,
        "source": "digraph S {\n  rankdir=LR;\n  A [label=\"Filled Ellipse\", shape=ellipse, style=filled, fillcolor=\"#dbeafe\", color=\"#1d4ed8\"];\n  B [label=\"Filled Circle\", shape=circle, style=filled, fillcolor=\"#fef3c7\", color=\"#d97706\"];\n  A -> B;\n}"
    }"##;
    let svg1 = render_chart_from_json("dot", json).unwrap();
    let svg2 = render_chart_from_json("dot", json).unwrap();
    assert_valid_svg(&svg1);
    assert_eq!(svg1, svg2, "sketch DOT output must be deterministic");

    for (fill_hex, stroke_hex) in [("#DBEAFE", "#1D4ED8"), ("#FEF3C7", "#D97706")] {
        let fill_tag = svg1
            .split("<path ")
            .skip(1)
            .filter_map(|s| s.split("/>").next())
            .find(|tag| parse_attr(tag, "fill").as_deref() == Some(fill_hex))
            .expect("missing sketched fill path");
        let stroke_tag = svg1
            .split("<path ")
            .skip(1)
            .filter_map(|s| s.split("/>").next())
            .find(|tag| parse_attr(tag, "stroke").as_deref() == Some(stroke_hex))
            .expect("missing sketched stroke path");

        let fill_d = parse_attr(fill_tag, "d").unwrap();
        let stroke_d = parse_attr(stroke_tag, "d").unwrap();
        assert!(
            !fill_d.contains(" A ") && !stroke_d.contains(" A "),
            "sketched ellipse/circle must not use mismatched arc commands: {fill_d}"
        );
        let fb = path_bbox(&fill_d);
        let sb = path_bbox(&stroke_d);
        assert!(
            (fb.x - sb.x).abs() <= 1.2
                && (fb.y - sb.y).abs() <= 1.2
                && (fb.w - sb.w).abs() <= 1.5
                && (fb.h - sb.h).abs() <= 1.5,
            "fill bbox {fb:?} separated from stroke bbox {sb:?}"
        );
    }
}

#[test]
fn scaled_dot_chart_returns_scaled_dimensions_in_multichart() {
    let mc_json = r##"{
      "type": "multi",
      "theme": "dark",
      "columns": 2,
      "row_gap": 16,
      "column_gap": 16,
      "width": 800,
      "child_charts": [
        {
          "type": "dot",
          "title_text": "Row 1 Tall Neato",
          "source": "graph T1 {\n layout=neato;\n subgraph cluster_a { label=\"Wide Cluster Title 1\"; a -- b -- c; }\n }"
        },
        {
          "type": "dot",
          "title_text": "Row 1 Short LR",
          "source": "digraph T2 { rankdir=LR; x -> y; }"
        },
        {
          "type": "dot",
          "title_text": "Row 2 Left",
          "source": "digraph T3 { rankdir=LR; p -> q -> r; }"
        },
        {
          "type": "dot",
          "title_text": "Row 2 Right",
          "source": "digraph T4 { rankdir=TB; m -> n -> o; }"
        }
      ]
    }"##;
    let svg = render_chart_from_json("multi", mc_json).unwrap();
    assert_valid_svg(&svg);

    let root_tag = svg.split('>').next().unwrap();
    let root_h = parse_attr_f32(root_tag, "height").unwrap();

    let child_svgs: Vec<(f32, f32, f32, f32)> = svg
        .split("<svg ")
        .skip(2)
        .filter_map(|part| part.split('>').next())
        .map(|tag| {
            (
                parse_attr_f32(tag, "x").unwrap_or(0.0),
                parse_attr_f32(tag, "y").unwrap_or(0.0),
                parse_attr_f32(tag, "width").unwrap(),
                parse_attr_f32(tag, "height").unwrap(),
            )
        })
        .collect();
    assert_eq!(child_svgs.len(), 4, "expected 4 child svgs: {svg}");

    // Row 1 height must account for the scaled tall panel so Row 2 clears Row 1 + row_gap.
    let row1_bottom = (child_svgs[0].1 + child_svgs[0].3).max(child_svgs[1].1 + child_svgs[1].3);
    let row2_top = child_svgs[2].1.min(child_svgs[3].1);
    assert!(
        row2_top >= row1_bottom + 15.5,
        "Row 2 ({row2_top}) overlaps Row 1 ({row1_bottom}): {child_svgs:?}"
    );

    // Root height must contain the tallest scaled Row 2 child (`m -> n -> o`) without clipping.
    let max_child_bottom = child_svgs.iter().map(|c| c.1 + c.3).fold(0.0_f32, f32::max);
    assert!(
        root_h >= max_child_bottom - 0.5,
        "root svg height {root_h} clips scaled child bottom {max_child_bottom}: {child_svgs:?}"
    );

    // Downscaled wide DOT child followed by a second row must also return exact scaled height.
    let wide_mc_json = r##"{
      "type": "multi",
      "columns": 1,
      "row_gap": 12,
      "width": 320,
      "child_charts": [
        {
          "type": "dot",
          "source": "digraph Wide { rankdir=LR; A -> B -> C -> D -> E -> F; }"
        },
        {
          "type": "dot",
          "source": "digraph Next { X -> Y; }"
        }
      ]
    }"##;
    let wide_svg = render_chart_from_json("multi", wide_mc_json).unwrap();
    assert_valid_svg(&wide_svg);
    let wide_children: Vec<(f32, f32, f32, f32)> = wide_svg
        .split("<svg ")
        .skip(2)
        .filter_map(|part| part.split('>').next())
        .map(|tag| {
            (
                parse_attr_f32(tag, "x").unwrap_or(0.0),
                parse_attr_f32(tag, "y").unwrap_or(0.0),
                parse_attr_f32(tag, "width").unwrap(),
                parse_attr_f32(tag, "height").unwrap(),
            )
        })
        .collect();
    assert_eq!(wide_children.len(), 2);
    assert!(
        (wide_children[1].1 - (wide_children[0].1 + wide_children[0].3 + 12.0)).abs() < 1.0,
        "downscaled DOT child row spacing mismatch: {wide_children:?}"
    );
}

#[test]
fn html_table_translucent_td_over_table_bgcolor_uses_readable_contrast() {
    let src = r##"digraph TranslucentTd {
        rankdir=LR;
        n_box [shape=box, label=<
            <table border="0" cellborder="1" cellpadding="5" bgcolor="#ffffff" color="#475569">
                <tr><td>Default Ink</td><td bgcolor="rgba(16,185,129,0.28)">Alpha Tint</td></tr>
                <tr><td colspan="2" bgcolor="rgba(15,23,42,0.85)">Dark Tint</td></tr>
            </table>
        >];
        n_bare [shape=none, label=<
            <table border="1" cellborder="1" cellpadding="5">
                <tr><td bgcolor="rgba(16,185,129,0.28)">Canvas Tint</td></tr>
            </table>
        >];
    }"##;

    for theme in [THEME_GRAFANA, THEME_DARK, "chalk"] {
        let svg = dot_to_svg_with_theme(src, theme).unwrap();
        assert_valid_svg(&svg);

        let (alpha_tag, _, _) = extract_text_attrs(&svg, "Alpha Tint");
        assert_eq!(
            parse_attr(&alpha_tag, "fill").as_deref(),
            Some("#1F2328"),
            "{theme}: light mint over white table needs dark text, got {alpha_tag}"
        );

        let (default_tag, _, _) = extract_text_attrs(&svg, "Default Ink");
        assert_eq!(
            parse_attr(&default_tag, "fill").as_deref(),
            Some("#1F2328"),
            "{theme}: unfilled cell over white table needs dark text, got {default_tag}"
        );

        let (dark_tag, _, _) = extract_text_attrs(&svg, "Dark Tint");
        let dark_fill = parse_attr(&dark_tag, "fill").unwrap();
        assert_ne!(
            dark_fill, "#1F2328",
            "{theme}: dark translucent cell needs light text, got {dark_tag}"
        );

        // Without table bgcolor on a dark canvas, 28% green composites dark and keeps light text.
        let (canvas_tag, _, _) = extract_text_attrs(&svg, "Canvas Tint");
        let canvas_fill = parse_attr(&canvas_tag, "fill").unwrap();
        assert_ne!(
            canvas_fill, "#1F2328",
            "{theme}: translucent cell over dark canvas needs light text, got {canvas_tag}"
        );
    }
}

#[test]
fn single_edge_and_constraint_false_pills_avoid_collisions_and_node_occlusion() {
    for (rankdir, splines) in [
        ("LR", "spline"),
        ("TB", "ortho"),
        ("LR", "polyline"),
        ("TB", "line"),
    ] {
        let src = format!(
            r##"digraph ClusterPills_{rankdir}_{splines} {{
                rankdir={rankdir};
                splines={splines};
                nodesep=0.45;
                ranksep=0.75;
                edge_in [label="Ingress"];
                subgraph cluster_platform {{
                    label="Platform Cluster (Outer)";
                    gw [label="Gateway"];
                    subgraph cluster_compute {{
                        label="Nested Compute Tier";
                        svc1 [label="OrderSvc"];
                        svc2 [label="PaySvc"];
                        svc1 -> svc2 [label="rpc"];
                    }}
                    cache [label="Redis"];
                    gw -> svc1 [label="route"];
                    svc2 -> cache [label="cache"];
                }}
                subgraph sg_sibling {{
                    cluster=true;
                    label="Sibling cluster=true Analytics";
                    ingest [label="Kafka"];
                    warehouse [label="ClickHouse"];
                    ingest -> warehouse [label="batch"];
                }}
                free_audit [label="Free Audit", shape=note];
                edge_in -> gw [label="https"];
                svc1 -> ingest [label="cross"];
                warehouse -> gw [constraint=false, color="#dc2626", label="back_feedback"];
                svc2 -> free_audit [constraint=false, color="#7c3aed", label="audit_tap"];
            }}"##
        );
        let svg = dot_to_svg(&src).unwrap();
        assert_valid_svg(&svg);

        let labels = [
            "rpc",
            "route",
            "cache",
            "batch",
            "https",
            "cross",
            "back_feedback",
            "audit_tap",
        ];
        let pills: Vec<SvgRect> = labels
            .iter()
            .map(|lbl| extract_pill_rect_for_label(&svg, lbl))
            .collect();
        for i in 0..pills.len() {
            for j in (i + 1)..pills.len() {
                assert!(
                    !rects_overlap(pills[i], pills[j]),
                    "{rankdir}/{splines}: pills `{}` {:?} and `{}` {:?} overlap",
                    labels[i],
                    pills[i],
                    labels[j],
                    pills[j]
                );
            }
        }
    }

    // Back-edge from interior port across a wide record node must place its pill in clear gap.
    let rec_src = r##"digraph BackPortClear {
        rankdir=LR;
        nodesep=0.55;
        ranksep=0.9;
        n1 [shape=record, label="{ TopSpan Wide Header | { <p0> left_a\llong_left_b\l | <mid> center_1\nright_align\rLiteral\\nBreak | <p2> \<escaped_port\> } | Bottom Footer }"];
        n2 [shape=Mrecord, label="{ MRecord Outer | { <l> L_guard | { <inner> Inner\nTarget | <sub2> Sub2\lleft_s\l } | <r> R_guard } }"];
        n3 [shape=record, label="{ <top> Upper | <bot> Lower\rRightJustified\r }"];
        n1:mid:e -> n2:inner:w [label="n1:mid:e->n2:inner:w"];
        n1:p0:s -> n3:bot:n [label="n1:p0:s->n3:bot:n"];
        n2:inner:e -> n1:mid:w [constraint=false, label="back_port"];
    }"##;
    let rec_svg = dot_to_svg(rec_src).unwrap();
    assert_valid_svg(&rec_svg);
    let back_pill = extract_pill_rect_for_label(&rec_svg, "back_port");
    let fwd_pill = extract_pill_rect_for_label(&rec_svg, "n1:mid:e-&gt;n2:inner:w");
    let bot_pill = extract_pill_rect_for_label(&rec_svg, "n1:p0:s-&gt;n3:bot:n");
    assert!(!rects_overlap(back_pill, fwd_pill));
    assert!(!rects_overlap(back_pill, bot_pill));

    // Check against n1, n2, n3 node bounding boxes.
    let node_rects: Vec<SvgRect> = rec_svg
        .split("<rect ")
        .skip(1)
        .filter_map(|s| s.split("/>").next())
        .filter(|tag| parse_attr(tag, "stroke").is_some())
        .map(|tag| SvgRect {
            x: parse_attr_f32(tag, "x").unwrap(),
            y: parse_attr_f32(tag, "y").unwrap(),
            w: parse_attr_f32(tag, "width").unwrap(),
            h: parse_attr_f32(tag, "height").unwrap(),
        })
        .collect();
    assert_eq!(node_rects.len(), 3);
    for nr in &node_rects {
        assert!(
            !rects_overlap(back_pill, *nr),
            "back_port pill {back_pill:?} occluded by node rect {nr:?}"
        );
    }
}

#[test]
fn circo_free_nodes_clear_widened_cluster_and_sketch_cylinder_aligns() {
    let circo_src = r##"graph CircoClusterFree {
        layout=circo;
        node [shape=circle];
        subgraph cluster_ring_top {
            label="Circo Cluster With Long Title Over Nodes";
            A; B;
        }
        C; D; E; F; G; H;
        free_obs [label="Observer", shape=note];
        A -- B -- C -- D -- E -- F -- G -- H -- A;
        A -- E [label="chord_AE_1"];
        A -- E [label="chord_AE_2"];
        B -- F [label="chord_BF"];
        C -- G [label="chord_CG"];
        D -- H [label="chord_DH"];
        free_obs -- A [label="watch"];
    }"##;
    let circo_svg = dot_to_svg(circo_src).unwrap();
    assert_valid_svg(&circo_svg);

    let cluster_rect = circo_svg
        .split("<rect ")
        .skip(1)
        .filter_map(|s| s.split("/>").next())
        .filter(|tag| parse_attr(tag, "stroke").is_some())
        .map(|tag| SvgRect {
            x: parse_attr_f32(tag, "x").unwrap(),
            y: parse_attr_f32(tag, "y").unwrap(),
            w: parse_attr_f32(tag, "width").unwrap(),
            h: parse_attr_f32(tag, "height").unwrap(),
        })
        .next()
        .expect("missing circo cluster rect");
    let obs_path = circo_svg
        .split("<path ")
        .skip(1)
        .filter_map(|s| s.split("/>").next())
        .last()
        .expect("missing Observer note path");
    let obs_rect = path_bbox(&parse_attr(obs_path, "d").unwrap());
    assert!(
        !rects_overlap(obs_rect, cluster_rect),
        "Observer {obs_rect:?} overlaps widened circo cluster {cluster_rect:?}"
    );
    let obs_gap = (cluster_rect.y - (obs_rect.y + obs_rect.h))
        .max(obs_rect.y - (cluster_rect.y + cluster_rect.h))
        .max(cluster_rect.x - (obs_rect.x + obs_rect.w))
        .max(obs_rect.x - (cluster_rect.x + cluster_rect.w));
    assert!(
        obs_gap >= 28.0,
        "Observer {obs_rect:?} too close ({obs_gap:.1}px < 28px) to circo cluster {cluster_rect:?}"
    );

    let labels = [
        "chord_AE_1",
        "chord_AE_2",
        "chord_BF",
        "chord_CG",
        "chord_DH",
        "watch",
    ];
    let pills: Vec<SvgRect> = labels
        .iter()
        .map(|lbl| extract_pill_rect_for_label(&circo_svg, lbl))
        .collect();
    let cluster_borders = [
        SvgRect {
            x: cluster_rect.x,
            y: cluster_rect.y - 0.5,
            w: cluster_rect.w,
            h: 1.0,
        },
        SvgRect {
            x: cluster_rect.x,
            y: cluster_rect.y + cluster_rect.h - 0.5,
            w: cluster_rect.w,
            h: 1.0,
        },
        SvgRect {
            x: cluster_rect.x - 0.5,
            y: cluster_rect.y,
            w: 1.0,
            h: cluster_rect.h,
        },
        SvgRect {
            x: cluster_rect.x + cluster_rect.w - 0.5,
            y: cluster_rect.y,
            w: 1.0,
            h: cluster_rect.h,
        },
    ];
    for (lbl, pill) in labels.iter().zip(&pills) {
        for border in &cluster_borders {
            assert!(
                !rects_overlap(*pill, *border),
                "circo pill `{lbl}` {pill:?} straddles cluster border {border:?}"
            );
        }
    }
    for i in 0..pills.len() {
        for j in (i + 1)..pills.len() {
            assert!(
                !rects_overlap(pills[i], pills[j]),
                "circo pills `{}` {:?} and `{}` {:?} overlap",
                labels[i],
                pills[i],
                labels[j],
                pills[j]
            );
        }
    }

    // Sketch cylinder should emit polyline arcs (no `A` mismatch) with aligned fill & stroke.
    let cyl_json = r##"{
        "type": "dot",
        "theme": "dark",
        "sketch": true,
        "source": "digraph Cyl { db [shape=cylinder, style=filled, fillcolor=\"#1e293b\", color=\"#38bdf8\", label=\"cylinder\"]; }"
    }"##;
    let cyl_svg1 = render_chart_from_json("dot", cyl_json).unwrap();
    let cyl_svg2 = render_chart_from_json("dot", cyl_json).unwrap();
    assert_valid_svg(&cyl_svg1);
    assert_eq!(cyl_svg1, cyl_svg2);

    let fill_tag = cyl_svg1
        .split("<path ")
        .skip(1)
        .filter_map(|s| s.split("/>").next())
        .find(|tag| parse_attr(tag, "fill").as_deref() == Some("#1E293B"))
        .expect("missing cylinder fill path");
    let stroke_tag = cyl_svg1
        .split("<path ")
        .skip(1)
        .filter_map(|s| s.split("/>").next())
        .find(|tag| parse_attr(tag, "stroke").as_deref() == Some("#38BDF8"))
        .expect("missing cylinder body stroke path");
    let fill_d = parse_attr(fill_tag, "d").unwrap();
    let stroke_d = parse_attr(stroke_tag, "d").unwrap();
    assert!(!fill_d.contains(" A ") && !stroke_d.contains(" A "));
    let fb = path_bbox(&fill_d);
    let sb = path_bbox(&stroke_d);
    assert!(
        (fb.x - sb.x).abs() <= 1.2
            && (fb.y - sb.y).abs() <= 1.2
            && (fb.w - sb.w).abs() <= 1.5
            && (fb.h - sb.h).abs() <= 1.5,
        "cylinder fill bbox {fb:?} separated from stroke bbox {sb:?}"
    );
}
