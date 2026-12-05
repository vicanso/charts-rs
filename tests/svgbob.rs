#![cfg(feature = "svgbob")]
mod common;

use charts_rs::{
    Chart, Error, SketchConfig, SvgbobChart, THEME_ANT, THEME_CHALK, THEME_DARK, THEME_GRAFANA,
    THEME_LIGHT, THEME_SHADCN, THEME_SHINE, THEME_VINTAGE, THEME_WALDEN, THEME_WESTEROS,
    svgbob_to_svg, svgbob_to_svg_with_theme, svgbob_validate,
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
fn api_builder_json_scaling_compact_and_determinism() {
    let src = "\
+------------+      +------------+
| my-service |----->| auth-v1.0  |
+------------+      +------------+";
    svgbob_validate(src).unwrap();

    let svg1 = svgbob_to_svg(src).unwrap();
    let svg2 = svgbob_to_svg(src).unwrap();
    assert_valid_svg(&svg1);
    assert_eq!(svg1, svg2, "svgbob output must be deterministic");
    assert!(svg1.contains("my-service"));
    assert!(svg1.contains("auth-v1.0"));
    // Closed rectangles + arrowhead polygon emitted
    assert!(svg1.contains("<rect"));
    assert!(svg1.contains("<polygon"));

    // Chart trait + Deref options + viewBox scaling + header
    let mut chart = SvgbobChart::new(src);
    chart.title.text = "Service Topology".to_string();
    chart.sub_title.text = "v1.0".to_string();
    chart.width = 800.0;
    chart.height = 0.0;
    chart.compact = true;

    let chart_trait: Box<dyn Chart> = Box::new(chart.clone());
    let trait_svg = chart_trait.svg().unwrap();
    assert_valid_svg(&trait_svg);
    assert!(trait_svg.contains("width=\"800\""));
    assert!(trait_svg.contains("viewBox="));
    assert!(trait_svg.contains("Service Topology"));
    assert!(trait_svg.contains("v1.0"));

    // JSON creation path
    let json = serde_json::json!({
        "source": src,
        "theme": "dark",
        "width": 640,
        "height": 320,
        "title_text": "JSON Svgbob",
        "background_color": "#0f172a",
        "compact": false,
        "allow_links": false,
        "sketch": { "roughness": 1.1, "seed": 42 }
    })
    .to_string();
    let from_json = <SvgbobChart as Chart>::from_json(&json).unwrap();
    let json_svg = from_json.svg().unwrap();
    assert_valid_svg(&json_svg);
    assert!(json_svg.contains("width=\"640\""));
    assert!(json_svg.contains("height=\"320\""));
    assert!(json_svg.contains("JSON Svgbob"));
    assert!(json_svg.contains("#0F172A"));
}

#[test]
fn all_ten_builtin_themes_and_sketch_mode() {
    let src = "\
╭─────────────╮      ╔═════════════╗
│ API Gateway │─────►║ Core Engine ║
╰─────────────╯      ╚═════════════╝";
    let themes = [
        THEME_LIGHT,
        THEME_DARK,
        THEME_ANT,
        THEME_GRAFANA,
        THEME_VINTAGE,
        THEME_WALDEN,
        THEME_WESTEROS,
        THEME_CHALK,
        THEME_SHINE,
        THEME_SHADCN,
    ];
    let mut rendered = Vec::with_capacity(themes.len());
    for theme in themes {
        let svg = svgbob_to_svg_with_theme(src, theme).unwrap();
        assert_valid_svg(&svg);
        assert!(svg.contains("API Gateway"), "{theme} missing API Gateway");
        assert!(svg.contains("Core Engine"), "{theme} missing Core Engine");
        rendered.push((theme, svg));
    }
    // Light and dark themes must produce distinct palettes.
    assert_ne!(rendered[0].1, rendered[1].1);

    let err = svgbob_to_svg_with_theme(src, "nonexistent_theme").unwrap_err();
    assert!(matches!(err, Error::Params { .. }));

    // Sketch determinism
    let mut sk1 = SvgbobChart::new(src);
    sk1.sketch = Some(SketchConfig {
        roughness: 1.3,
        seed: 99,
        ..Default::default()
    });
    let mut sk2 = sk1.clone();
    sk2.base.sketch = Some(SketchConfig {
        roughness: 1.3,
        seed: 99,
        ..Default::default()
    });
    let out1 = sk1.svg().unwrap();
    let out2 = sk2.svg().unwrap();
    assert_valid_svg(&out1);
    assert_eq!(out1, out2);
    assert!(out1.contains("<path"));
}

#[test]
fn allow_links_security_defaults_and_opt_in() {
    let src = "\
+----------------------------------+
| Docs: https://example.com/guide  |
| XSS:  javascript:alert(1)        |
+----------------------------------+";

    let default_chart = SvgbobChart::new(src);
    assert!(!default_chart.allow_links);
    let default_svg = default_chart.svg().unwrap();
    assert_valid_svg(&default_svg);
    assert!(!default_svg.contains("<a "), "links must be off by default");

    let mut linked = SvgbobChart::new(src);
    linked.allow_links = true;
    let linked_svg = linked.svg().unwrap();
    assert_valid_svg(&linked_svg);
    assert!(linked_svg.contains("href=\"https://example.com/guide\""));
    assert!(!linked_svg.contains("href=\"javascript:"));
}

#[test]
fn text_disambiguation_protects_hyphens_slashes_dots_and_expressions() {
    let src = "\
+--------------------------------------------+
| service: my-service (v1.0)                 |
| proto:   HTTP/2 & https://api.example.com  |
| ops:     read/write  x <= 10  C++  a + b   |
| status:  don't panic, Loading...           |
|          |                                 |
|        server                              |
+--------------------------------------------+";
    let svg = svgbob_to_svg(src).unwrap();
    assert_valid_svg(&svg);
    for expected in [
        "service: my-service (v1.0)",
        "proto:",
        "HTTP/2 &amp; https://api.example.com",
        "ops:",
        "read/write",
        "x &lt;= 10",
        "C++",
        "a + b",
        "status:",
        "don't panic, Loading...",
        "server",
    ] {
        assert!(
            svg.contains(expected),
            "expected preserved text `{expected}` in SVG:\n{svg}"
        );
    }
    // Only the outer box + one inner vertical `|` above `server` — NO arrowhead
    // stolen from `'v'` in `server` or `<` in `<=`!
    assert!(
        !svg.contains("<polygon"),
        "text expressions must not emit bogus arrowheads:\n{svg}"
    );
}

#[test]
fn cjk_double_width_alignment_and_tight_box_scaling() {
    let src = "\
+--------------+      ┌──────────────┐
| 数据库服务   |----->│ 订单中心     │
| 节点 v2.0    |      │ 認証ゲート   │
+--------------+      └──────────────┘";
    let svg = svgbob_to_svg(src).unwrap();
    assert_valid_svg(&svg);
    for text in ["数据库服务", "节点 v2.0", "订单中心", "認証ゲート"] {
        assert!(svg.contains(text), "missing CJK label `{text}`");
    }
    // Both closed boxes must be detected cleanly because column alignment tracks
    // CJK width=2 accurately.
    let rect_count = svg.matches("<rect").count();
    assert!(
        rect_count >= 3,
        "expected bg + 2 closed CJK boxes, found {rect_count} rects:\n{svg}"
    );
}

#[test]
fn bridges_crossings_diagonals_arrows_and_markers() {
    let src = r#"
         ^
         |
    o----+----*
         |
      ---)---
         |
         v
   /----------\
  /  Decision  \
  \   (OK)     /
   \----------/"#;
    let svg = svgbob_to_svg(src).unwrap();
    assert_valid_svg(&svg);
    assert!(svg.contains("<circle"), "expected o/* circle markers");
    assert!(svg.contains("<polygon"), "expected 4-way arrowheads");
    assert!(svg.contains(" A "), "expected bridge hop SVG arc");
    assert!(svg.contains("Decision"));
    assert!(svg.contains("(OK)"));

    let unicode_markers = r#"
  ▲
  │
◄─┼─►  ○───●───◆───◇
  │
  ▼"#;
    let usvg = svgbob_to_svg(unicode_markers).unwrap();
    assert_valid_svg(&usvg);
    assert!(usvg.matches("<polygon").count() >= 6);
    assert!(usvg.matches("<circle").count() >= 2);
}

#[test]
fn snapshot_fixtures() {
    let arch_svg = SvgbobChart::from_json(include_str!("../asset/svgbob_chart/architecture.json"))
        .unwrap()
        .svg()
        .unwrap();
    assert_valid_svg(&arch_svg);
    common::assert_snapshot!("svgbob_chart/architecture.svg", arch_svg);

    let unicode_svg =
        SvgbobChart::from_json(include_str!("../asset/svgbob_chart/unicode_pipeline.json"))
            .unwrap()
            .svg()
            .unwrap();
    assert_valid_svg(&unicode_svg);
    common::assert_snapshot!("svgbob_chart/unicode_pipeline.svg", unicode_svg);

    let cjk_svg = SvgbobChart::from_json(include_str!("../asset/svgbob_chart/cjk_flowchart.json"))
        .unwrap()
        .svg()
        .unwrap();
    assert_valid_svg(&cjk_svg);
    common::assert_snapshot!("svgbob_chart/cjk_flowchart.svg", cjk_svg);

    let ds_svg = SvgbobChart::from_json(include_str!("../asset/svgbob_chart/dark_sketch.json"))
        .unwrap()
        .svg()
        .unwrap();
    assert_valid_svg(&ds_svg);
    common::assert_snapshot!("svgbob_chart/dark_sketch.svg", ds_svg);
}

#[cfg(feature = "image-encoder")]
#[test]
fn rasterize_svgbob_to_png() {
    use charts_rs::svg_to_png;
    let svg = svgbob_to_svg(
        "\
+--------+     +--------+
| Client |---->| Server |
+--------+     +--------+",
    )
    .unwrap();
    let png = svg_to_png(&svg).unwrap();
    assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
    assert!(png.len() > 200);
}

struct FixtureCase {
    name: &'static str,
    source: &'static str,
    must_contain_texts: &'static [&'static str],
    require_rect: bool,
    require_polygon: bool,
    require_circle: bool,
}

#[test]
fn llm_realistic_diagram_corpus_55_fixtures() {
    let fixtures: Vec<FixtureCase> = vec![
        FixtureCase {
            name: "01_basic_box",
            source: "+-----+\n| Box |\n+-----+",
            must_contain_texts: &["Box"],
            require_rect: true,
            require_polygon: false,
            require_circle: false,
        },
        FixtureCase {
            name: "02_rounded_box",
            source: ".---------.\n| Rounded |\n'---------'",
            must_contain_texts: &["Rounded"],
            require_rect: true,
            require_polygon: false,
            require_circle: false,
        },
        FixtureCase {
            name: "03_two_row_pill",
            source: ".-------.\n'-------'",
            must_contain_texts: &[],
            require_rect: true,
            require_polygon: false,
            require_circle: false,
        },
        FixtureCase {
            name: "04_client_server_arrow",
            source: "+--------+     +--------+\n| Client |---->| Server |\n+--------+     +--------+",
            must_contain_texts: &["Client", "Server"],
            require_rect: true,
            require_polygon: true,
            require_circle: false,
        },
        FixtureCase {
            name: "05_bidirectional_arrows",
            source: "+---+         +---+\n| A |<------->| B |\n+---+         +---+",
            must_contain_texts: &["A", "B"],
            require_rect: true,
            require_polygon: true,
            require_circle: false,
        },
        FixtureCase {
            name: "06_vertical_pipeline",
            source: "+------+\n| Step |\n+------+\n   |\n   v\n+------+\n| Next |\n+------+",
            must_contain_texts: &["Step", "Next"],
            require_rect: true,
            require_polygon: true,
            require_circle: false,
        },
        FixtureCase {
            name: "07_up_and_down_arrows",
            source: "+---+\n| A |\n+---+\n ^ |\n | v\n+---+\n| B |\n+---+",
            must_contain_texts: &["A", "B"],
            require_rect: true,
            require_polygon: true,
            require_circle: false,
        },
        FixtureCase {
            name: "08_unicode_light_box",
            source: "┌──────────┐\n│ Gateway  │\n└──────────┘",
            must_contain_texts: &["Gateway"],
            require_rect: true,
            require_polygon: false,
            require_circle: false,
        },
        FixtureCase {
            name: "09_unicode_rounded_box",
            source: "╭──────────╮\n│ Scheduler│\n╰──────────╯",
            must_contain_texts: &["Scheduler"],
            require_rect: true,
            require_polygon: false,
            require_circle: false,
        },
        FixtureCase {
            name: "10_unicode_double_box",
            source: "╔══════════╗\n║ Database ║\n╚══════════╝",
            must_contain_texts: &["Database"],
            require_rect: true,
            require_polygon: false,
            require_circle: false,
        },
        FixtureCase {
            name: "11_unicode_heavy_box",
            source: "┏━━━━━━━━━━┓\n┃ Critical ┃\n┗━━━━━━━━━━┛",
            must_contain_texts: &["Critical"],
            require_rect: true,
            require_polygon: false,
            require_circle: false,
        },
        FixtureCase {
            name: "12_unicode_table_dividers",
            source: "┌─────────┬────────┐\n│ Service │ Status │\n├─────────┼────────┤\n│ auth    │ UP     │\n│ billing │ UP     │\n└─────────┴────────┘",
            must_contain_texts: &["Service", "Status", "auth", "UP", "billing"],
            require_rect: true,
            require_polygon: false,
            require_circle: false,
        },
        FixtureCase {
            name: "13_double_junction_split",
            source: "╔═════════╦═════════╗\n║ Primary ║ Replica ║\n╠═════════╬═════════╣\n║  Write  ║  Read   ║\n╚═════════╩═════════╝",
            must_contain_texts: &["Primary", "Replica", "Write", "Read"],
            require_rect: true,
            require_polygon: false,
            require_circle: false,
        },
        FixtureCase {
            name: "14_ascii_dashed_line",
            source: "+---+ - - - - > +---+\n| A |           | B |\n+---+           +---+",
            must_contain_texts: &["A", "B"],
            require_rect: true,
            require_polygon: true,
            require_circle: false,
        },
        FixtureCase {
            name: "15_ascii_dotted_line",
            source: "+---+..........>+---+\n| X |           | Y |\n+---+           +---+",
            must_contain_texts: &["X", "Y"],
            require_rect: true,
            require_polygon: true,
            require_circle: false,
        },
        FixtureCase {
            name: "16_vertical_colon_dotted",
            source: "+-----+\n| Top |\n+-----+\n   :\n   :\n   v\n+-----+\n| Bot |\n+-----+",
            must_contain_texts: &["Top", "Bot"],
            require_rect: true,
            require_polygon: true,
            require_circle: false,
        },
        FixtureCase {
            name: "17_unicode_dashed_vertical",
            source: "╭─────╮\n│ Req │\n╰─────╯\n   ┆\n   ▼\n╭─────╮\n│ Res │\n╰─────╯",
            must_contain_texts: &["Req", "Res"],
            require_rect: true,
            require_polygon: true,
            require_circle: false,
        },
        FixtureCase {
            name: "18_double_equals_arrow",
            source: "+--------+       +--------+\n| Producer |=====>| Broker |\n+--------+       +--------+",
            must_contain_texts: &["Producer", "Broker"],
            require_rect: true,
            require_polygon: true,
            require_circle: false,
        },
        FixtureCase {
            name: "19_wire_bridge_hop",
            source: "      |\n------+------\n      |\n  ----)----\n      |",
            must_contain_texts: &[],
            require_rect: false,
            require_polygon: false,
            require_circle: false,
        },
        FixtureCase {
            name: "20_wire_bridge_left_paren",
            source: "    |\n----(----\n    |",
            must_contain_texts: &[],
            require_rect: false,
            require_polygon: false,
            require_circle: false,
        },
        FixtureCase {
            name: "21_diamond_decision",
            source: "     /\\\n    /  \\\n   / OK \\\n   \\    /\n    \\  /\n     \\/",
            must_contain_texts: &["OK"],
            require_rect: false,
            require_polygon: true,
            require_circle: false,
        },
        FixtureCase {
            name: "22_hexagon_node",
            source: "   /------\\\n  / Config \\\n  \\        /\n   \\------/",
            must_contain_texts: &["Config"],
            require_rect: false,
            require_polygon: true,
            require_circle: false,
        },
        FixtureCase {
            name: "23_trapezoid_shape",
            source: "   ______\n  / Trap \\\n /________\\",
            must_contain_texts: &["Trap"],
            require_rect: false,
            require_polygon: true,
            require_circle: false,
        },
        FixtureCase {
            name: "24_inverted_trapezoid",
            source: " \\________/\n  \\ Sink /",
            must_contain_texts: &["Sink"],
            require_rect: false,
            require_polygon: false,
            require_circle: false,
        },
        FixtureCase {
            name: "25_rounded_side_arcs",
            source: ".--------.\n(  Pill  )\n'--------'",
            must_contain_texts: &["Pill"],
            require_rect: true,
            require_polygon: false,
            require_circle: false,
        },
        FixtureCase {
            name: "26_binary_tree_branches",
            source: "       Root\n       /  \\\n     Left Right\n     / \\    \\\n    A   B    C",
            must_contain_texts: &["Root", "Left", "Right", "A", "B", "C"],
            require_rect: false,
            require_polygon: false,
            require_circle: false,
        },
        FixtureCase {
            name: "27_diagonal_x_cross",
            source: "\\   /\n \\ /\n  X\n / \\\n/   \\",
            must_contain_texts: &[],
            require_rect: false,
            require_polygon: false,
            require_circle: false,
        },
        FixtureCase {
            name: "28_state_machine_markers",
            source: "*---> (Idle) ---> (Running) ---> o\n         ^            |\n         '--- retry --'",
            must_contain_texts: &["(Idle)", "(Running)", "retry"],
            require_rect: false,
            require_polygon: true,
            require_circle: true,
        },
        FixtureCase {
            name: "29_unicode_markers_chain",
            source: "●────► Init ────► ○ Ready ────► ◆ End",
            must_contain_texts: &["Init", "Ready", "End"],
            require_rect: false,
            require_polygon: true,
            require_circle: true,
        },
        FixtureCase {
            name: "30_sequence_diagram_ascii",
            source: "Client          Gateway          AuthDB\n  |                |               |\n  |--- POST / ---->|               |\n  |                |--- SELECT --->|\n  |                |<-- UserRow ---|\n  |<-- 200 OK -----|               |",
            must_contain_texts: &[
                "Client", "Gateway", "AuthDB", "POST /", "SELECT", "UserRow", "200 OK",
            ],
            require_rect: false,
            require_polygon: true,
            require_circle: false,
        },
        FixtureCase {
            name: "31_nested_kubernetes_cluster",
            source: "+---------------------------------------+\n| Kubernetes Cluster (us-east-1)        |\n|  +---------------+  +---------------+ |\n|  | api-pod-1     |  | api-pod-2     | |\n|  | my-service    |  | my-service    | |\n|  +---------------+  +---------------+ |\n+---------------------------------------+",
            must_contain_texts: &[
                "Kubernetes Cluster (us-east-1)",
                "api-pod-1",
                "api-pod-2",
                "my-service",
            ],
            require_rect: true,
            require_polygon: false,
            require_circle: false,
        },
        FixtureCase {
            name: "32_microservices_fanout",
            source: "               +-------------+\n          +--->| orders-svc  |\n+------+  |    +-------------+\n| Edge |--+\n+------+  |    +-------------+\n          +--->| payment-svc |\n               +-------------+",
            must_contain_texts: &["orders-svc", "Edge", "payment-svc"],
            require_rect: true,
            require_polygon: true,
            require_circle: false,
        },
        FixtureCase {
            name: "33_circuit_breaker_flow",
            source: "+--------+     +--------+     +----------+\n| Closed |---->|  Open  |---->| HalfOpen |\n+--------+     +--------+     +----------+\n    ^                              |\n    '------------------------------'",
            must_contain_texts: &["Closed", "Open", "HalfOpen"],
            require_rect: true,
            require_polygon: true,
            require_circle: false,
        },
        FixtureCase {
            name: "34_tcp_handshake",
            source: "Host A                    Host B\n  |                          |\n  |------ SYN (seq=100) ---->|  \n  |<-- SYN-ACK (ack=101) ----|\n  |------ ACK (ack=201) ---->|  ",
            must_contain_texts: &[
                "Host A",
                "Host B",
                "SYN (seq=100)",
                "SYN-ACK (ack=101)",
                "ACK (ack=201)",
            ],
            require_rect: false,
            require_polygon: true,
            require_circle: false,
        },
        FixtureCase {
            name: "35_network_packet_frame",
            source: "+--------+--------+----------------+\n| Ver=4  | IHL=5  | Total Len      |\n+--------+--------+----------------+\n| Source IP (192.168.1.1)          |\n+----------------------------------+",
            must_contain_texts: &["Ver=4", "IHL=5", "Total Len", "Source IP (192.168.1.1)"],
            require_rect: true,
            require_polygon: false,
            require_circle: false,
        },
        FixtureCase {
            name: "36_memory_stack_layout",
            source: "+------------------+ 0xFFFF\n| Stack (grows dn) |\n|        |         |\n|        v         |\n|                  |\n|        ^         |\n|        |         |\n| Heap (grows up)  |\n+------------------+ 0x0000",
            must_contain_texts: &["0xFFFF", "Stack (grows dn)", "Heap (grows up)", "0x0000"],
            require_rect: true,
            require_polygon: true,
            require_circle: false,
        },
        FixtureCase {
            name: "37_ring_buffer",
            source: "  +---+---+---+---+---+---+\n  | 0 | 1 | 2 | 3 | 4 | 5 |\n  +---+---+---+---+---+---+\n    ^           ^\n   head        tail",
            must_contain_texts: &["0", "1", "2", "3", "4", "5", "head", "tail"],
            require_rect: true,
            require_polygon: true,
            require_circle: false,
        },
        FixtureCase {
            name: "38_linked_list",
            source: "+------+---+   +------+---+   +------+---+\n| val1 | *-|-->| val2 | *-|-->| val3 | / |\n+------+---+   +------+---+   +------+---+",
            must_contain_texts: &["val1", "val2", "val3"],
            require_rect: true,
            require_polygon: true,
            require_circle: true,
        },
        FixtureCase {
            name: "39_git_branch_timeline",
            source: "main:    o---o---o-------o---o\n              \\         /\nfeature:       o---o---o",
            must_contain_texts: &["main:", "feature:"],
            require_rect: false,
            require_polygon: false,
            require_circle: true,
        },
        FixtureCase {
            name: "40_cicd_pipeline",
            source: ".-------.   .-------.   .--------.   .--------.\n| Build |-->| Test  |-->| Stage  |-->| Prod   |\n'-------'   '-------'   '--------'   '--------'",
            must_contain_texts: &["Build", "Test", "Stage", "Prod"],
            require_rect: true,
            require_polygon: false,
            require_circle: false,
        },
        FixtureCase {
            name: "41_event_bus_pubsub",
            source: "                ┌──────────┐\n           ┌───►│ EmailSvc │\n┌────────┐ │    └──────────┘\n│ Kafka  ├─┼───►┌──────────┐\n└────────┘ │    │ AuditLog │\n           └───►└──────────┘",
            must_contain_texts: &["EmailSvc", "Kafka", "AuditLog"],
            require_rect: true,
            require_polygon: true,
            require_circle: false,
        },
        FixtureCase {
            name: "42_cache_aside_pattern",
            source: "┌─────┐   1. get(k)   ┌───────┐\n│ App │──────────────►│ Redis │\n└──┬──┘               └───────┘\n   │ 2. miss -> query\n   ▼\n┌──────────┐\n│ Postgres │\n└──────────┘",
            must_contain_texts: &["1. get(k)", "App", "Redis", "2. miss", "query", "Postgres"],
            require_rect: true,
            require_polygon: true,
            require_circle: false,
        },
        FixtureCase {
            name: "43_load_balancer_weights",
            source: "             ╭───► Worker-1 (w=2)\n             │\nClient ─────►├───► Worker-2 (w=1)\n             │\n             ╰───► Worker-3 (w=1)",
            must_contain_texts: &[
                "Worker-1 (w=2)",
                "Client",
                "Worker-2 (w=1)",
                "Worker-3 (w=1)",
            ],
            require_rect: false,
            require_polygon: true,
            require_circle: false,
        },
        FixtureCase {
            name: "44_er_schema_ascii",
            source: "+----------------+\n| users          |\n+----------------+\n| id: uuid PK    |\n| email: text    |\n+----------------+\n        |\n        v\n+----------------+\n| orders         |\n+----------------+\n| id: uuid PK    |\n| user_id: uuid  |\n+----------------+",
            must_contain_texts: &[
                "users",
                "id: uuid PK",
                "email: text",
                "orders",
                "user_id: uuid",
            ],
            require_rect: true,
            require_polygon: true,
            require_circle: false,
        },
        FixtureCase {
            name: "45_logic_gates_style",
            source: "A ---o---+\n         |----► OUT\nB ---*---+",
            must_contain_texts: &["A", "OUT", "B"],
            require_rect: false,
            require_polygon: true,
            require_circle: true,
        },
        FixtureCase {
            name: "46_cjk_zh_architecture",
            source: "┌────────────┐     gRPC/TLS     ┌────────────┐\n│ 用户前端   │─────────────────►│ 网关服务   │\n└────────────┘                  └─────┬──────┘\n                                      │\n                                      ▼\n                                ┌────────────┐\n                                │ 订单数据库 │\n                                └────────────┘",
            must_contain_texts: &["gRPC/TLS", "用户前端", "网关服务", "订单数据库"],
            require_rect: true,
            require_polygon: true,
            require_circle: false,
        },
        FixtureCase {
            name: "47_cjk_jp_kr_mixed",
            source: "+--------------+    +--------------+\n| 認証サーバー |--->| 결제시스템   |\n+--------------+    +--------------+",
            must_contain_texts: &["認証サーバー", "결제시스템"],
            require_rect: true,
            require_polygon: true,
            require_circle: false,
        },
        FixtureCase {
            name: "48_urls_and_cli_flags",
            source: "+-----------------------------------------+\n| curl https://api.example.com/v2/health  |\n| charts-rs --check --features svgbob     |\n+-----------------------------------------+",
            must_contain_texts: &[
                "curl https://api.example.com/v2/health",
                "charts-rs --check --features svgbob",
            ],
            require_rect: true,
            require_polygon: false,
            require_circle: false,
        },
        FixtureCase {
            name: "49_math_and_types_inside_box",
            source: "+------------------------------------+\n| fn parse(s: &str) -> Result<AST>   |\n| x <= 10 && y >= 0 || z == 1        |\n| ratio = a / b  delta = c - d       |\n+------------------------------------+",
            must_contain_texts: &["fn parse(s:", "Result", "delta = c - d"],
            require_rect: true,
            require_polygon: false,
            require_circle: false,
        },
        FixtureCase {
            name: "50_unicode_diagonal_cross",
            source: "┌───┐\n│ A │╲ ╱\n└───┘ ╳\n     ╱ ╲",
            must_contain_texts: &["A"],
            require_rect: true,
            require_polygon: false,
            require_circle: false,
        },
        FixtureCase {
            name: "51_layered_hexagonal_arch",
            source: "╔══════════════════════════════════════╗\n║          Hexagonal Core              ║\n║  ┌────────────┐    ┌──────────────┐  ║\n║  │ HTTP Port  │───►│ UseCaseImpl  │  ║\n║  └────────────┘    └──────┬───────┘  ║\n║                           ▼          ║\n║                    ┌──────────────┐  ║\n║                    │ Repo Adapter │  ║\n║                    └──────────────┘  ║\n╚══════════════════════════════════════╝",
            must_contain_texts: &["Hexagonal Core", "HTTP Port", "UseCaseImpl", "Repo Adapter"],
            require_rect: true,
            require_polygon: true,
            require_circle: false,
        },
        FixtureCase {
            name: "52_hybrid_rounded_sharp_card",
            source: ".------------.\n| Header     |\n+------------+\n| Body text  |\n+------------+",
            must_contain_texts: &["Header", "Body text"],
            require_rect: true,
            require_polygon: false,
            require_circle: false,
        },
        FixtureCase {
            name: "53_multi_hop_feedback",
            source: "Input ──► [Filter] ──► [Amplifier] ──► Output\n              ▲               │\n              └──── feedback ─┘",
            must_contain_texts: &["Input", "[Filter]", "[Amplifier]", "Output", "feedback"],
            require_rect: false,
            require_polygon: true,
            require_circle: false,
        },
        FixtureCase {
            name: "54_tab_indented_boxes",
            source: "\t+-------+\n\t| Tabbed|\n\t+-------+",
            must_contain_texts: &["Tabbed"],
            require_rect: true,
            require_polygon: false,
            require_circle: false,
        },
        FixtureCase {
            name: "55_right_aligned_numbers_table",
            source: "+----------+--------+\n| Metric   |  Count |\n+----------+--------+\n| Requests |   1024 |\n| Errors   |      0 |\n+----------+--------+",
            must_contain_texts: &["Metric", "Count", "Requests", "1024", "Errors", "0"],
            require_rect: true,
            require_polygon: false,
            require_circle: false,
        },
    ];

    assert!(fixtures.len() >= 50, "expected >= 50 fixtures");

    let mut passed = 0usize;
    for case in &fixtures {
        let res = svgbob_to_svg(case.source);
        match res {
            Ok(svg) => {
                assert_valid_svg(&svg);
                for text in case.must_contain_texts {
                    assert!(
                        svg.contains(text),
                        "fixture `{}` missing text `{text}` in:\n{svg}",
                        case.name
                    );
                }
                if case.require_rect {
                    assert!(
                        svg.contains("<rect"),
                        "fixture `{}` expected <rect>:\n{svg}",
                        case.name
                    );
                }
                if case.require_polygon {
                    assert!(
                        svg.contains("<polygon"),
                        "fixture `{}` expected <polygon>:\n{svg}",
                        case.name
                    );
                }
                if case.require_circle {
                    assert!(
                        svg.contains("<circle"),
                        "fixture `{}` expected <circle>:\n{svg}",
                        case.name
                    );
                }
                passed += 1;
            }
            Err(e) => {
                panic!("fixture `{}` failed unexpectedly: {e}", case.name);
            }
        }
    }
    assert_eq!(
        passed,
        fixtures.len(),
        "all {} fixtures must pass",
        fixtures.len()
    );
}

#[test]
fn negative_error_cases_return_structured_diagram_errors() {
    let oversize_cols = "-".repeat(450);
    let oversize_rows = "+---+\n".repeat(420);
    let oversize_cells = format!("{}\n", "a".repeat(350)).repeat(250);
    let oversize_bytes = "x".repeat(300 * 1024);

    let cases: Vec<(&str, &str, &str, Option<usize>)> = vec![
        ("empty", "", "empty_input", None),
        ("whitespace", "   \n\t  \n ", "empty_input", None),
        ("bom_whitespace", "\u{FEFF}  \n ", "empty_input", None),
        (
            "zero_width_only",
            "\u{200B}\u{0301}",
            "unrenderable_grid",
            None,
        ),
        (
            "nul_byte",
            "+---+\n| \0 |\n+---+",
            "invalid_character",
            Some(2),
        ),
        (
            "ansi_escape",
            "\x1b[31m+---+\x1b[0m",
            "invalid_character",
            Some(1),
        ),
        (
            "c1_control",
            "+---+\n\u{0085}| A |\n+---+",
            "invalid_character",
            Some(2),
        ),
        ("too_wide", &oversize_cols, "grid_too_large", Some(1)),
        ("too_tall", &oversize_rows, "grid_too_large", Some(401)),
        (
            "too_many_cells",
            &oversize_cells,
            "grid_too_large",
            Some(250),
        ),
        ("too_many_bytes", &oversize_bytes, "grid_too_large", None),
        (
            "plantuml_mismatch",
            "@startuml\nAlice -> Bob: hello\n@enduml",
            "language_mismatch",
            Some(1),
        ),
        (
            "dot_mismatch",
            "digraph G {\n  A -> B;\n}",
            "language_mismatch",
            Some(1),
        ),
        (
            "mermaid_mismatch",
            "flowchart LR\n  A --> B",
            "language_mismatch",
            Some(1),
        ),
    ];

    for (name, input, expected_code, expected_line) in cases {
        let err = svgbob_validate(input).unwrap_err();
        match &err {
            Error::Diagram {
                language,
                line,
                code,
                message,
                suggestion,
            } => {
                assert_eq!(*language, "svgbob", "{name}: wrong language");
                assert_eq!(*code, expected_code, "{name}: wrong code: {err}");
                assert_eq!(*line, expected_line, "{name}: wrong line: {err}");
                assert!(!message.is_empty(), "{name}: empty message");
                assert!(
                    suggestion.as_ref().is_some_and(|s| !s.is_empty()),
                    "{name}: missing suggestion"
                );
                assert_eq!(err.code(), expected_code);
                let display = err.to_string();
                assert!(display.contains("svgbob error"), "{name}: {display}");
            }
            other => panic!("{name}: expected Error::Diagram, got {other:?}"),
        }
        // Also ensure render path fails consistently.
        assert!(
            svgbob_to_svg(input).is_err(),
            "{name}: to_svg must also fail"
        );
    }

    // Invalid dimensions on SvgbobChart
    let mut bad_dim = SvgbobChart::new("+---+\n| A |\n+---+");
    bad_dim.width = -5.0;
    let dim_err = bad_dim.svg().unwrap_err();
    assert!(matches!(
        dim_err,
        Error::Diagram {
            language: "svgbob",
            code: "invalid_dimensions",
            suggestion: Some(_),
            ..
        }
    ));

    // JSON error cases
    assert!(matches!(
        SvgbobChart::from_json("{invalid"),
        Err(Error::Json { .. })
    ));
    assert!(matches!(
        SvgbobChart::from_json(r#"{"source": "+-+", "theme": "nope"}"#),
        Err(Error::Params { .. })
    ));
    assert!(matches!(
        SvgbobChart::from_json(r#"{"source": "+-+", "unknown_key": 1}"#),
        Err(Error::Params { .. })
    ));
}

fn parse_polygon_points(svg: &str) -> Vec<Vec<(f32, f32)>> {
    svg.split("<polygon points=\"")
        .skip(1)
        .map(|rest| {
            let pts_str = rest.split('"').next().unwrap();
            pts_str
                .split_whitespace()
                .map(|pair| {
                    let mut nums = pair.split(',');
                    let x: f32 = nums.next().unwrap().parse().unwrap();
                    let y: f32 = nums.next().unwrap().parse().unwrap();
                    (x, y)
                })
                .collect()
        })
        .collect()
}

fn parse_straight_paths(svg: &str) -> Vec<(f32, f32, f32, f32)> {
    svg.split("<path d=\"M ")
        .skip(1)
        .filter_map(|rest| {
            let d = rest.split('"').next()?;
            let parts: Vec<&str> = d.split_whitespace().collect();
            if parts.len() == 5 && parts[2] == "L" {
                Some((
                    parts[0].parse().ok()?,
                    parts[1].parse().ok()?,
                    parts[3].parse().ok()?,
                    parts[4].parse().ok()?,
                ))
            } else {
                None
            }
        })
        .collect()
}

fn parse_text_coords(svg: &str, label: &str) -> (f32, f32) {
    for chunk in svg.split("<text ").skip(1) {
        let body = chunk.split("</text>").next().unwrap();
        if body.contains(label) {
            let x: f32 = chunk
                .split("x=\"")
                .nth(1)
                .unwrap()
                .split('"')
                .next()
                .unwrap()
                .parse()
                .unwrap();
            let y: f32 = chunk
                .split("y=\"")
                .nth(1)
                .unwrap()
                .split('"')
                .next()
                .unwrap()
                .parse()
                .unwrap();
            return (x, y);
        }
    }
    panic!("missing text `{label}` in SVG:\n{svg}");
}

#[test]
fn diamond_apex_vertical_stem_arrow_and_text_alignment() {
    // 1. `\/ -> | -> v` with stem in left apex column `cl` and right apex column `cl+1`
    let stem_cl = r#"
       /\
      /  \
     /判断\
     \    /
      \  /
       \/
       |
       v
+--------------+
| 数据库服务   |
+--------------+"#
        .trim_start_matches('\n');
    let stem_cl_plus_1 = r#"
       /\
      /  \
     /判断\
     \    /
      \  /
       \/
        |
        v
+--------------+
| 数据库服务   |
+--------------+"#
        .trim_start_matches('\n');

    for (label, src) in [("cl", stem_cl), ("cl+1", stem_cl_plus_1)] {
        let svg = svgbob_to_svg(src).unwrap();
        assert_valid_svg(&svg);

        let polys = parse_polygon_points(&svg);
        let diamond = polys
            .iter()
            .find(|pts| pts.len() == 4)
            .unwrap_or_else(|| panic!("{label}: missing diamond polygon:\n{svg}"));
        let arrow_tip = polys
            .iter()
            .find(|pts| pts.len() == 3)
            .unwrap_or_else(|| panic!("{label}: missing arrow polygon:\n{svg}"))[0];

        let top_apex_x = diamond[0].0;
        let bot_apex_x = diamond[2].0;
        let diamond_mid_y = (diamond[0].1 + diamond[2].1) * 0.5;
        assert_eq!(top_apex_x, bot_apex_x, "{label}: diamond not symmetric");

        // Stem is the vertical path starting at the diamond bottom apex (`y1 == diamond[2].1`).
        let stem = parse_straight_paths(&svg)
            .into_iter()
            .find(|&(x1, y1, x2, y2)| {
                (x1 - x2).abs() < 0.01 && (y1 - diamond[2].1).abs() < 0.01 && y2 > y1
            })
            .unwrap_or_else(|| panic!("{label}: missing diamond stem path:\n{svg}"));

        assert_eq!(
            stem.0, bot_apex_x,
            "{label}: vertical stem x should match diamond bottom apex x"
        );
        assert_eq!(
            arrow_tip.0, bot_apex_x,
            "{label}: arrowhead tip x should match diamond bottom apex x"
        );

        let (label_x, label_y) = parse_text_coords(&svg, "判断");
        assert_eq!(label_x, bot_apex_x, "{label}: diamond text x misaligned");
        assert_eq!(
            label_y, diamond_mid_y,
            "{label}: single-line diamond text y should be centered vertically"
        );
    }

    // 2. `| -> v -> /\` with stem in left apex column `cl` and right apex column `cl+1`
    let into_top_cl = r#"
+--------------+
|   Upstream   |
+--------------+
       |
       v
       /\
      /  \
     / OK \
     \    /
      \  /
       \/"#
    .trim_start_matches('\n');
    let into_top_cl_plus_1 = r#"
+--------------+
|   Upstream   |
+--------------+
        |
        v
       /\
      /  \
     /    \
     \ OK /
      \  /
       \/"#
    .trim_start_matches('\n');

    for (label, src) in [("cl", into_top_cl), ("cl+1", into_top_cl_plus_1)] {
        let svg = svgbob_to_svg(src).unwrap();
        assert_valid_svg(&svg);

        let polys = parse_polygon_points(&svg);
        let diamond = polys
            .iter()
            .find(|pts| pts.len() == 4)
            .unwrap_or_else(|| panic!("{label}: missing diamond polygon:\n{svg}"));
        let arrow_tip = polys
            .iter()
            .find(|pts| pts.len() == 3)
            .unwrap_or_else(|| panic!("{label}: missing arrow polygon:\n{svg}"))[0];

        let top_apex_x = diamond[0].0;
        let top_apex_y = diamond[0].1;
        let diamond_mid_y = (diamond[0].1 + diamond[2].1) * 0.5;

        // Vertical stem starts on the box bottom border and ends inside the `v` arrow above `top_apex_y`.
        let stem = parse_straight_paths(&svg)
            .into_iter()
            .find(|&(x1, y1, x2, y2)| {
                (x1 - x2).abs() < 0.01 && y2 < top_apex_y && y2 > y1 && y1 > 50.0
            })
            .unwrap_or_else(|| panic!("{label}: missing incoming vertical stem:\n{svg}"));

        assert_eq!(
            stem.0, top_apex_x,
            "{label}: incoming vertical stem x should match diamond top apex x"
        );
        assert_eq!(
            arrow_tip.0, top_apex_x,
            "{label}: incoming arrowhead tip x should match diamond top apex x"
        );

        let (ok_x, ok_y) = parse_text_coords(&svg, "OK");
        assert_eq!(ok_x, top_apex_x);
        assert_eq!(ok_y, diamond_mid_y);
    }

    // 3. `\/ -> ^ -> |` upward arrow into bottom apex (both `cl` and `cl+1`)
    let up_into_bot_cl = r#"
  /\
 /  \
 \  /
  \/
  ^
  |
+----+"#
        .trim_start_matches('\n');
    let up_into_bot_cl_plus_1 = r#"
  /\
 /  \
 \  /
  \/
   ^
   |
+----+"#
        .trim_start_matches('\n');
    for (label, up_into_bot) in [
        ("up_cl", up_into_bot_cl),
        ("up_cl+1", up_into_bot_cl_plus_1),
    ] {
        let up_svg = svgbob_to_svg(up_into_bot).unwrap();
        assert_valid_svg(&up_svg);
        let up_polys = parse_polygon_points(&up_svg);
        let up_diamond = up_polys.iter().find(|p| p.len() == 4).unwrap();
        let up_tip = up_polys.iter().find(|p| p.len() == 3).unwrap()[0];
        let up_stem = parse_straight_paths(&up_svg)
            .into_iter()
            .find(|&(x1, y1, x2, y2)| (x1 - x2).abs() < 0.01 && y1 > up_diamond[2].1 && y2 > y1)
            .unwrap_or_else(|| panic!("{label}: missing stem:\n{up_svg}"));
        assert_eq!(up_tip.0, up_diamond[2].0, "{label}: tip x mismatch");
        assert_eq!(up_stem.0, up_diamond[2].0, "{label}: stem x mismatch");
    }

    // 3b. Standalone arrow direct abutment (`\/ -> v`, `^ -> /\`, and `| -> v -> /\` without upper box)
    for (label, src) in [
        (
            "direct_v_below_cl",
            "  /\\\n /  \\\n \\  /\n  \\/\n  v\n+----+",
        ),
        (
            "direct_v_below_cl+1",
            "  /\\\n /  \\\n \\  /\n  \\/\n   v\n+----+",
        ),
        ("direct_caret_above", "  ^\n  /\\\n /  \\\n \\  /\n  \\/"),
        ("free_stem_cl", "  |\n  v\n  /\\\n /  \\\n \\  /\n  \\/"),
        ("free_stem_cl+1", "   |\n   v\n  /\\\n /  \\\n \\  /\n  \\/"),
    ] {
        let svg = svgbob_to_svg(src).unwrap();
        assert_valid_svg(&svg);
        let polys = parse_polygon_points(&svg);
        let diamond = polys.iter().find(|p| p.len() == 4).unwrap();
        let tip = polys.iter().find(|p| p.len() == 3).unwrap()[0];
        assert_eq!(tip.0, diamond[0].0, "{label}: arrow tip misaligned");
        if label.starts_with("free_stem") {
            let stem = parse_straight_paths(&svg)
                .into_iter()
                .find(|&(x1, y1, x2, y2)| (x1 - x2).abs() < 0.01 && y2 < diamond[0].1 && y2 > y1)
                .unwrap_or_else(|| panic!("{label}: missing stem:\n{svg}"));
            assert_eq!(stem.0, diamond[0].0, "{label}: stem misaligned");
        }
    }

    // 4. Guards: parallel stems (`||`) and stem hitting box corner wall must NOT align to apex_x,
    //    and two-line text inside a pointed diamond stays unshifted on its two rows.
    let parallel_and_multiline = r#"
   /\
  /  \
 /Top1\
 \Bot2/
  \  /
   \/
   ||
   ▼▼
+------+
| Box  |
+------+"#
        .trim_start_matches('\n');
    let par_svg = svgbob_to_svg(parallel_and_multiline).unwrap();
    assert_valid_svg(&par_svg);
    let par_polys = parse_polygon_points(&par_svg);
    let par_diamond = par_polys.iter().find(|p| p.len() == 4).unwrap();
    let par_arrows: Vec<_> = par_polys
        .iter()
        .filter(|p| p.len() == 3)
        .map(|p| p[0].0)
        .collect();
    assert_eq!(par_arrows.len(), 2);
    assert_ne!(
        par_arrows[0], par_arrows[1],
        "parallel arrows must stay distinct"
    );
    assert_ne!(par_arrows[0], par_diamond[2].0);
    assert_ne!(par_arrows[1], par_diamond[2].0);
    let par_stems: Vec<_> = parse_straight_paths(&par_svg)
        .into_iter()
        .filter(|&(x1, y1, x2, y2)| {
            (x1 - x2).abs() < 0.01 && (y1 - par_diamond[2].1).abs() < 0.01 && y2 > y1
        })
        .map(|(x1, _, _, _)| x1)
        .collect();
    assert_eq!(par_stems.len(), 2);
    assert_ne!(
        par_stems[0], par_stems[1],
        "parallel stems must stay distinct"
    );
    assert_ne!(par_stems[0], par_diamond[2].0);
    assert_ne!(par_stems[1], par_diamond[2].0);

    let (_, y_l1) = parse_text_coords(&par_svg, "Top1");
    let (_, y_l2) = parse_text_coords(&par_svg, "Bot2");
    assert!(y_l1 < y_l2, "multi-line diamond text must stay on two rows");

    let corner_wall_src = r#"
  /\
 /  \
 \  /
  \/
  |
  +----+
  | A  |
  +----+"#
        .trim_start_matches('\n');
    let cw_svg = svgbob_to_svg(corner_wall_src).unwrap();
    assert_valid_svg(&cw_svg);
    let cw_diamond = parse_polygon_points(&cw_svg)
        .into_iter()
        .find(|p| p.len() == 4)
        .unwrap();
    let has_box_left_wall = parse_straight_paths(&cw_svg)
        .into_iter()
        .any(|(x1, _, x2, y2)| (x1 - x2).abs() < 0.01 && x1 < cw_diamond[2].0 && y2 > 100.0);
    assert!(
        has_box_left_wall,
        "box corner wall must not shift off the rect:\n{cw_svg}"
    );
}

fn parse_text_anchor(svg: &str, label: &str) -> String {
    for chunk in svg.split("<text ").skip(1) {
        let body = chunk.split("</text>").next().unwrap();
        if body.contains(label) {
            return chunk
                .split("text-anchor=\"")
                .nth(1)
                .unwrap()
                .split('"')
                .next()
                .unwrap()
                .to_string();
        }
    }
    panic!("missing text `{label}` in SVG:\n{svg}");
}

#[test]
fn single_space_wall_snap_and_guards() {
    // Both right-pointing (`---> | box |`) and left-pointing (`| box | <---`) arrows
    // separated by one space from a vertical BoxShape wall snap flush to that wall,
    // and the horizontal shaft extends by +1 cell to meet the arrowhead with no gap.
    let right_snap_src = r#"
+---+       +-----+
| A | ----> | box |
+---+       +-----+"#
        .trim_start_matches('\n');
    let right_direct_src = r#"
+---+       +-----+
| A | ----->| box |
+---+       +-----+"#
        .trim_start_matches('\n');
    let right_snap_svg = svgbob_to_svg(right_snap_src).unwrap();
    let right_direct_svg = svgbob_to_svg(right_direct_src).unwrap();
    assert_valid_svg(&right_snap_svg);
    assert_eq!(
        right_snap_svg, right_direct_svg,
        "single-space right arrow should snap identically to direct wall touch"
    );

    let right_tip = parse_polygon_points(&right_snap_svg)[0][0];
    let right_box_left_wall_x = parse_straight_paths(&right_snap_svg)
        .into_iter()
        .filter(|&(x1, y1, x2, y2)| (x1 - x2).abs() < 0.01 && (y2 - y1).abs() > 20.0 && x1 > 100.0)
        .map(|(x1, _, _, _)| x1)
        .fold(f32::MAX, f32::min);
    assert!(
        (right_box_left_wall_x - right_tip.0 - 1.0).abs() < 0.01,
        "right arrow tip ({}) should touch box left wall ({})",
        right_tip.0,
        right_box_left_wall_x
    );
    let right_shaft = parse_straight_paths(&right_snap_svg)
        .into_iter()
        .find(|&(x1, y1, x2, y2)| {
            (y1 - y2).abs() < 0.01 && (y1 - right_tip.1).abs() < 0.01 && x2 > x1
        })
        .expect("missing right shaft");
    assert!(
        right_shaft.2 >= parse_polygon_points(&right_snap_svg)[0][1].0,
        "extended shaft end ({}) must reach inside arrowhead base",
        right_shaft.2
    );

    // Symmetric left-pointing single-space wall snap (`| box | <---`).
    let left_snap_src = r#"
+-----+       +---+
| box | <---- | B |
+-----+       +---+"#
        .trim_start_matches('\n');
    let left_direct_src = r#"
+-----+       +---+
| box |<----- | B |
+-----+       +---+"#
        .trim_start_matches('\n');
    let left_snap_svg = svgbob_to_svg(left_snap_src).unwrap();
    let left_direct_svg = svgbob_to_svg(left_direct_src).unwrap();
    assert_valid_svg(&left_snap_svg);
    assert_eq!(
        left_snap_svg, left_direct_svg,
        "single-space left arrow should snap identically to direct wall touch"
    );

    // Guard 1: arrow pointing at text token (`-> [Done]`) must NOT extend or snap.
    let done_src = "---►  [Done]";
    let done_svg = svgbob_to_svg(done_src).unwrap();
    assert_valid_svg(&done_svg);
    let done_arrow = &parse_polygon_points(&done_svg)[0];
    let (done_text_x, _) = parse_text_coords(&done_svg, "[Done]");
    assert!(
        done_arrow[0].0 < done_text_x - 5.0,
        "arrow before `[Done]` must not extend into text (tip={}, text_x={})",
        done_arrow[0].0,
        done_text_x
    );

    // Guard 2: `->` inside a box before its own RIGHT wall (`| fn foo() -> |`)
    // must NOT treat `b.c1` as a target left wall.
    let inside_box_src = r#"
+---------------+
| fn foo() ->   |
+---------------+
+-------------+
| fn bar() -> |
+-------------+"#
        .trim_start_matches('\n');
    let inside_svg = svgbob_to_svg(inside_box_src).unwrap();
    assert_valid_svg(&inside_svg);
    // In `| fn bar() -> |`, the arrow tip must NOT reach the right box wall at x=155.5.
    for poly in parse_polygon_points(&inside_svg) {
        assert!(
            poly[0].0 < 150.0,
            "arrow inside box must not snap to enclosing right wall: {poly:?}"
        );
    }
}

#[test]
fn round_corner_arrow_touch() {
    // Horizontal and vertical arrows directly touching RoundCorner cells (`.---.`, `'---'`, `╭───╮`)
    // must set `touches_wall = true` and reach the box corner boundary.
    let horiz_src = r#"
     .---.
---->| A |
     '---'
     .---.
---->'---'"#
        .trim_start_matches('\n');
    let horiz_svg = svgbob_to_svg(horiz_src).unwrap();
    assert_valid_svg(&horiz_svg);
    let polys = parse_polygon_points(&horiz_svg);
    assert_eq!(polys.len(), 2, "expected 2 horizontal arrows:\n{horiz_svg}");
    assert!(
        (polys[0][0].0 - polys[1][0].0).abs() < 0.01,
        "arrow touching `'---'` round corner ({}) should reach same x as `|` wall ({})",
        polys[1][0].0,
        polys[0][0].0
    );

    let top_touch_src = r#"
.---.
| A |<----
'---'"#
        .trim_start_matches('\n');
    let top_touch_src_direct = r#"
     .---.<----
     | A |
     '---'"#
        .trim_start_matches('\n');
    let svg_wall = svgbob_to_svg(top_touch_src).unwrap();
    let svg_corner = svgbob_to_svg(top_touch_src_direct).unwrap();
    assert_valid_svg(&svg_corner);
    let wall_tip_x = parse_polygon_points(&svg_wall)[0][0].0;
    let corner_tip_x = parse_polygon_points(&svg_corner)[0][0].0;
    assert!(
        (wall_tip_x - corner_tip_x).abs() < 0.01,
        "left arrow touching `.---.` corner ({corner_tip_x}) should align with wall touch ({wall_tip_x})"
    );

    // Direct vertical touch onto `╭` / `.` round corner:
    let vert_corner_src = r#"
|
v
╭───╮
│ B │
╰───╯"#
        .trim_start_matches('\n');
    let vert_svg = svgbob_to_svg(vert_corner_src).unwrap();
    assert_valid_svg(&vert_svg);
    let v_tip = parse_polygon_points(&vert_svg)[0][0];
    let top_border_y = parse_straight_paths(&vert_svg)
        .into_iter()
        .filter(|&(_, y1, _, y2)| (y1 - y2).abs() < 0.01)
        .map(|(_, y1, _, _)| y1)
        .fold(f32::MAX, f32::min);
    assert!(
        (top_border_y - v_tip.1 - 1.0).abs() < 0.01,
        "vertical arrow touching `╭` round corner (tip={}) should reach top border ({})",
        v_tip.1,
        top_border_y
    );
}

#[test]
fn multiline_box_text_alignment_consistency() {
    // Left-padded multi-line box where one line is wide (`pad_r=3`) and another is narrow (`pad_r=6`)
    // must consistently anchor ALL lines at `start` with identical `x`.
    let left_padded = r#"
+-------------+
| my-client   |
| (v1.0)      |
+-------------+"#
        .trim_start_matches('\n');
    let lp_svg = svgbob_to_svg(left_padded).unwrap();
    assert_valid_svg(&lp_svg);
    let (x1, _) = parse_text_coords(&lp_svg, "my-client");
    let (x2, _) = parse_text_coords(&lp_svg, "(v1.0)");
    assert_eq!(parse_text_anchor(&lp_svg, "my-client"), "start");
    assert_eq!(parse_text_anchor(&lp_svg, "(v1.0)"), "start");
    assert!(
        (x1 - x2).abs() < 0.01,
        "lines in left-padded box must share exact start x ({x1} vs {x2})"
    );

    // Centered multi-line box (pad_l > 1) must stay `middle`.
    let centered = r#"
+---------------+
|  api-gateway  |
|    (auth)     |
+---------------+"#
        .trim_start_matches('\n');
    let c_svg = svgbob_to_svg(centered).unwrap();
    assert_valid_svg(&c_svg);
    assert_eq!(parse_text_anchor(&c_svg, "api-gateway"), "middle");
    assert_eq!(parse_text_anchor(&c_svg, "(auth)"), "middle");

    // Snug box with pad_l == 1 on all lines and pad_r <= 3 on all lines must stay `middle`.
    let snug = r#"
+------------+
| API Server |
| (v1.0-rc1) |
+------------+"#
        .trim_start_matches('\n');
    let s_svg = svgbob_to_svg(snug).unwrap();
    assert_valid_svg(&s_svg);
    assert_eq!(parse_text_anchor(&s_svg, "API Server"), "middle");
    assert_eq!(parse_text_anchor(&s_svg, "(v1.0-rc1)"), "middle");
}
