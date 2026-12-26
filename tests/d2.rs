#![cfg(feature = "d2")]

use charts_rs::{
    Chart, Color, D2Chart, Error, SketchConfig, THEME_ANT, THEME_CHALK, THEME_DARK, THEME_GRAFANA,
    THEME_LIGHT, THEME_SHADCN, THEME_SHINE, THEME_VINTAGE, THEME_WALDEN, THEME_WESTEROS, d2_to_svg,
    d2_to_svg_with_theme, d2_validate,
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

fn assert_d2_snapshot(filename: &str, actual: &str) {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/asset/d2_chart");
    let path = format!("{dir}/{filename}");
    if std::env::var_os("UPDATE_SNAPSHOTS").is_some() {
        std::fs::create_dir_all(dir).expect("create asset/d2_chart");
        std::fs::write(&path, actual).expect("write snapshot");
    } else {
        let expected = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("missing snapshot `{path}`: {e}"));
        pretty_assertions::assert_eq!(expected, actual);
    }
}

#[test]
fn all_ten_builtin_themes_and_contrast_work() {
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
    let src = r##"
direction: right
vpc: Production VPC {
  api: API Gateway { shape: hexagon }
  db: Primary DB { shape: cylinder }
  api -> db: SQL
}
users: {
  shape: sql_table
  id: int { constraint: primary_key }
  email: varchar(255) { constraint: unique }
}
vpc.api -> users.id: Lookup
"##;

    for theme in themes {
        let svg1 = d2_to_svg_with_theme(src, theme).unwrap();
        let svg2 = d2_to_svg_with_theme(src, theme).unwrap();
        assert_valid_svg(&svg1);
        assert_eq!(svg1, svg2, "theme `{theme}` must render deterministically");
        assert!(svg1.contains("API Gateway"));
        assert!(svg1.contains("Primary DB"));
        assert!(svg1.contains("PK"));
        assert!(svg1.contains("UNQ"));
    }

    // Custom dark & bright fills trigger contrast-safe readable text automatically.
    let contrast_src = r##"
dark_box: Dark Node {
  style.fill: "#0f172a"
}
light_box: Bright Node {
  style.fill: #fef08a
}
dark_box -> light_box: Check
"##;
    let svg = d2_to_svg(contrast_src).unwrap();
    assert_valid_svg(&svg);
    assert!(svg.contains("Dark Node"));
    assert!(svg.contains("Bright Node"));
    assert!(svg.contains("#FFFFFF") || svg.contains("#ffffff") || svg.contains("#FFF"));
}

#[test]
fn all_twenty_one_shapes_and_style_properties_render() {
    let src = r##"
direction: right
s_rect: Rect { shape: rectangle; style.border-radius: 8; style.shadow: true }
s_sq: Square { shape: square; style.3d: true }
s_page: Page { shape: page }
s_para: Para { shape: parallelogram }
s_doc: Doc { shape: document; style.multiple: true }
s_cyl: DB { shape: cylinder }
s_queue: Queue { shape: queue }
s_pkg: Pkg { shape: package }
s_step: Step { shape: step }
s_call: Callout { shape: callout }
s_stored: Tape { shape: stored_data }
s_person: User { shape: person }
s_diam: Decide { shape: diamond }
s_oval: Oval { shape: oval }
s_circ: Circle { shape: circle }
s_hex: Hex { shape: hexagon }
s_cloud: Cloud { shape: cloud }
s_text: Just Text { shape: text; style.bold: true; style.italic: true; style.font-size: 16 }
s_code: |go
  func main() {
    println("ok")
  }
| { shape: code }
s_img: Logo { shape: image; icon: https://example.com/icon.svg }

s_rect -> s_sq -> s_page -> s_para -> s_doc
s_cyl -> s_queue -> s_pkg -> s_step -> s_call
s_stored -> s_person -> s_diam -> s_oval -> s_circ
s_hex -> s_cloud -> s_text -> s_code -> s_img
"##;

    let svg = d2_to_svg(src).unwrap();
    assert_valid_svg(&svg);
    for label in [
        "Rect",
        "Square",
        "Page",
        "Para",
        "Doc",
        "DB",
        "Queue",
        "Pkg",
        "Step",
        "Callout",
        "Tape",
        "User",
        "Decide",
        "Oval",
        "Circle",
        "Hex",
        "Cloud",
        "Just Text",
        "Logo",
    ] {
        assert!(svg.contains(label), "missing shape label `{label}`");
    }
    assert!(svg.contains("font-weight=\"bold\""));
    assert!(svg.contains("font-style=\"italic\""));
}

#[test]
fn directions_containers_classes_edges_and_overrides() {
    for dir in ["right", "left", "down", "up"] {
        let src = format!(
            "direction: {dir}\n\
             classes: {{\n\
               svc: {{ shape: hexagon; style.fill: \"#dbeafe\"; style.stroke: \"#1d4ed8\" }}\n\
               dashed: {{ style.stroke-dash: 4; style.stroke: \"#64748b\" }}\n\
             }}\n\
             edge: Edge Layer {{\n\
               direction: down\n\
               gw: Gateway {{ class: svc }}\n\
               waf: WAF\n\
               gw -> waf: inspect\n\
             }}\n\
             core.auth: Auth Service {{ class: svc }}\n\
             core.cache: Cache {{ shape: cylinder }}\n\
             core.auth <-> core.cache: sync\n\
             edge.gw -> core.auth: forward\n\
             edge.gw -> core.auth: fallback {{ class: dashed }}\n\
             (edge.gw -> core.auth)[1].style.stroke-width: 2.5\n\
             (edge.gw -> core.auth)[0]: primary route\n\
             core.cache -- audit: mirror\n\
             client <- edge.gw: response\n"
        );
        let svg = d2_to_svg(&src).unwrap();
        assert_valid_svg(&svg);
        assert!(svg.contains("primary route"), "{dir} missing edge override");
        assert!(svg.contains("fallback"), "{dir} missing second edge");
        assert!(svg.contains("stroke-dasharray=\"4,4\""));
    }

    // Dotted parent `_` scope + empty container + self-loop + near banners
    let scoped = r##"
banner: System Overview { near: top-center; shape: text; style.bold: true }
footer: v1.0 Architecture { near: bottom-right; shape: text }
external: External Client
empty_zone: Planned Region {}
vpc: Cloud VPC {
  sub: Private Subnet {
    app: App Server
    app -> _.gateway: egress
    app -> _._.external: webhook
  }
  gateway: NAT Gateway
  sub.app -> sub.app: heartbeat
}
external -> empty_zone: future
"##;
    let svg = d2_to_svg(scoped).unwrap();
    assert_valid_svg(&svg);
    for text in [
        "System Overview",
        "v1.0 Architecture",
        "Planned Region",
        "App Server",
        "NAT Gateway",
        "heartbeat",
    ] {
        assert!(svg.contains(text), "missing `{text}`");
    }
}

#[test]
fn sql_table_class_markdown_and_snapshots() {
    let arch_svg = D2Chart::from_json(include_str!("../asset/d2_chart/architecture.json"))
        .unwrap()
        .svg()
        .unwrap();
    assert_valid_svg(&arch_svg);
    assert_d2_snapshot("architecture.svg", &arch_svg);

    let sql_svg = D2Chart::from_json(include_str!("../asset/d2_chart/sql_schema.json"))
        .unwrap()
        .svg()
        .unwrap();
    assert_valid_svg(&sql_svg);
    assert_d2_snapshot("sql_schema.svg", &sql_svg);

    let class_svg = D2Chart::from_json(include_str!("../asset/d2_chart/class_diagram.json"))
        .unwrap()
        .svg()
        .unwrap();
    assert_valid_svg(&class_svg);
    assert!(class_svg.contains("# created_at: Instant"));
    assert_d2_snapshot("class_diagram.svg", &class_svg);

    // Markdown `|md` and `||md` pipe blocks
    let md_src = r##"
notes: |md
  # Release Notes
  - **Zero** external dependencies
  - *Pure* Rust SVG layout
|
code: ||ts
  const ok = a | b;
||
notes -> code
"##;
    let md_svg = d2_to_svg(md_src).unwrap();
    assert_valid_svg(&md_svg);
    assert!(md_svg.contains("Release Notes"));
    assert!(md_svg.contains("const ok = a | b;"));
}

#[test]
fn allow_links_security_json_sketch_compact_and_chart_trait() {
    let raw = r##"
a: Public Docs {
  link: https://example.com/docs
  tooltip: Open Documentation
  style.opacity: 0.85
}
b: Unsafe Node {
  link: javascript:alert(1)
}
c: Data Link {
  link: data:text/html,<script>alert(1)</script>
}
a -> b -> c
"##;

    // Default `allow_links == false` suppresses all hyperlinks.
    let chart_default = D2Chart::new(raw);
    assert!(!chart_default.allow_links);
    let svg_default = chart_default.svg().unwrap();
    assert_valid_svg(&svg_default);
    assert!(!svg_default.contains("<a "), "links must be off by default");
    assert!(!svg_default.contains("https://example.com/docs"));
    assert!(svg_default.contains("<title>Open Documentation</title>"));

    // Opt-in `allow_links = true` emits safe links and rejects dangerous protocols.
    let mut chart_linked = D2Chart::new(raw);
    chart_linked.allow_links = true;
    let svg_linked = chart_linked.svg().unwrap();
    assert_valid_svg(&svg_linked);
    assert!(svg_linked.contains("href=\"https://example.com/docs\""));
    assert!(!svg_linked.contains("javascript:"));
    assert!(!svg_linked.contains("data:text/html"));

    // `from_json`, `Chart` trait, `sketch`, `compact`
    let json = r#"{
        "source": "direction: right\nclient -> server: RPC",
        "theme": "dark",
        "width": 640,
        "height": 320,
        "title_text": "Service Topology",
        "compact": true,
        "allow_links": false,
        "sketch": { "roughness": 1.2, "seed": 7 }
    }"#;
    let mut from_json = D2Chart::from_json(json).unwrap();
    from_json.background_color = Color::from("#0b1120");
    let boxed: Box<dyn Chart> = Box::new(from_json);
    let svg1 = boxed.svg().unwrap();
    let svg2 = boxed.svg().unwrap();
    assert_valid_svg(&svg1);
    assert_eq!(
        svg1, svg2,
        "sketch + compact rendering must be deterministic"
    );
    assert!(svg1.contains("Service Topology"));
    assert!(svg1.contains("viewBox=\"0 0 "));
    assert!(svg1.to_ascii_lowercase().contains("#0b1120"));

    // Builder `sketch` setting produces deterministic hand-drawn SVG differing from non-sketch.
    let mut builder_sketch = D2Chart::new("a -> b: sketch");
    builder_sketch.sketch = Some(SketchConfig::default());
    let sk1 = builder_sketch.svg().unwrap();
    let sk2 = builder_sketch.svg().unwrap();
    assert_valid_svg(&sk1);
    assert_eq!(sk1, sk2);

    #[cfg(feature = "png")]
    {
        let png = charts_rs::svg_to_png(&svg_linked).unwrap();
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
    }
}

#[test]
fn fifty_plus_realistic_llm_d2_fixtures_render() {
    let fixtures: &[(&str, &str)] = &[
        ("01_basic_chain", "client -> gateway -> service -> db"),
        (
            "02_reverse_bidir",
            "browser <- cdn <-> origin -- origin_backup",
        ),
        (
            "03_direction_right",
            "direction: right\na: Input -> b: Process -> c: Output",
        ),
        (
            "04_direction_left",
            "direction: left\na -> b -> c: backflow",
        ),
        (
            "05_direction_up",
            "direction: up\ndb -> cache -> api -> client",
        ),
        (
            "06_microservices",
            "direction: right\napi_gw: API Gateway { shape: hexagon }\nauth: Auth Service\norders: Order Service\npay: Payment Service\nkafka: Event Bus { shape: queue }\napi_gw -> auth; api_gw -> orders; orders -> kafka -> pay",
        ),
        (
            "07_cloud_vpc",
            "aws: AWS us-east-1 {\n  alb: Load Balancer { shape: diamond }\n  ecs: ECS Cluster {\n    web1: Web Task 1\n    web2: Web Task 2\n  }\n  rds: Aurora { shape: cylinder }\n  alb -> ecs.web1\n  alb -> ecs.web2\n  ecs.web1 -> rds\n  ecs.web2 -> rds\n}",
        ),
        (
            "08_sql_ecommerce",
            "customers: {\n  shape: sql_table\n  id: uuid { constraint: primary_key }\n  email: text { constraint: unique }\n}\norders: {\n  shape: sql_table\n  id: uuid { constraint: primary_key }\n  customer_id: uuid { constraint: foreign_key }\n  status: varchar(32)\n}\norders.customer_id -> customers.id",
        ),
        (
            "09_sql_composite_constraints",
            "memberships: {\n  shape: sql_table\n  tenant_id: int { constraint: [primary_key; foreign_key] }\n  user_id: int { constraint: [primary_key; foreign_key] }\n  role: varchar(20) { constraint: not_null }\n}\ntenants: { shape: sql_table; id: int { constraint: primary_key } }\nmemberships.tenant_id -> tenants.id",
        ),
        (
            "10_uml_class_hierarchy",
            "Animal: { shape: class; +name: string; +speak(): void }\nDog: { shape: class; -breed: string; +fetch(): bool }\nCat: { shape: class; -indoor: bool; +purr(): void }\nDog -> Animal: inherits\nCat -> Animal: inherits",
        ),
        (
            "11_uml_fields_methods_blocks",
            "Repository: {\n  shape: class\n  fields: {\n    -pool: DbPool\n    +timeoutMs: int\n  }\n  methods: {\n    +findById(id: string): Record\n    +save(rec: Record): void\n  }\n}\nService -> Repository: uses",
        ),
        (
            "12_oauth_flow",
            "direction: right\nuser: User { shape: person }\napp: SPA\nidp: OAuth IdP { shape: cloud }\napi: Resource API\nuser -> app: login\napp -> idp: /authorize\nidp -> app: auth code\napp -> api: Bearer JWT",
        ),
        (
            "13_cicd_pipeline",
            "direction: right\npr: Pull Request { shape: page }\nlint: Lint & Fmt { shape: step }\ntest: Unit Tests { shape: step }\nbuild: Docker Build { shape: package }\nprod: Production { shape: cloud }\npr -> lint -> test -> build -> prod",
        ),
        (
            "14_rag_llm_pipeline",
            "direction: right\ndocs: PDF Corpus { shape: document; style.multiple: true }\nchunk: Chunker\nembed: Embeddings\nvec: Vector DB { shape: cylinder }\nllm: LLM { shape: hexagon }\ndocs -> chunk -> embed -> vec\nquery -> vec: top-k\nvec -> llm: context -> answer",
        ),
        (
            "15_kubernetes_cluster",
            "k8s: K8s Cluster {\n  ing: Ingress\n  ns_app: app namespace {\n    svc: Service\n    p1: Pod A { style.multiple: true }\n    svc -> p1\n  }\n  ing -> ns_app.svc\n}",
        ),
        (
            "16_classes_reuse",
            "classes: {\n  critical: { style.fill: \"#fee2e2\"; style.stroke: \"#dc2626\"; style.bold: true }\n  async_link: { style.stroke-dash: 5; style.stroke: \"#6366f1\" }\n}\nsrc: Producer\ndlQ: Dead Letter Queue { class: critical; shape: queue }\nsrc -> dlQ: failed msg { class: async_link }",
        ),
        (
            "17_edge_overrides",
            "a -> b: initial\na -> b: secondary\n(a -> b)[0]: primary path\n(a -> b)[1].style.stroke-dash: 3\n(a -> b)[*].style.stroke-width: 2",
        ),
        (
            "18_bidirectional_sync",
            "primary: Primary Region { shape: cloud }\nreplica: DR Region { shape: cloud }\nprimary <-> replica: async replication { style.stroke-dash: 3 }",
        ),
        (
            "19_callout_annotations",
            "svc: Payment API\nnote: Idempotency key required { shape: callout; near: svc }\nsvc -> ledger: record",
        ),
        (
            "20_markdown_explainer",
            "title: |md\n  # Event Sourcing\n  - Append-only log\n  - **Replayable** projections\n| { near: top-center; shape: text }\ncmd -> event_store: append\nevent_store -> projection: subscribe",
        ),
        (
            "21_code_snippet",
            "handler: |rust\n  fn handle(req: Request) -> Response {\n      Response::ok()\n  }\n| { shape: code }\nrouter -> handler",
        ),
        (
            "22_styled_opacity_radius",
            "a: Glass Card { style.fill: \"#38bdf8\"; style.opacity: 0.75; style.border-radius: 14 }\nb: Sharp Card { style.border-radius: 0; style.stroke-width: 3 }\na -> b",
        ),
        (
            "23_shadow_3d_multiple",
            "a: 3D Storage { shape: rectangle; style.3d: true }\nb: Shaded Worker { style.shadow: true }\nc: Replicated Pods { style.multiple: true }\na -> b -> c",
        ),
        (
            "24_semicolons_single_line",
            "direction: right; a: Start; b: Middle; c: End; a -> b -> c: next",
        ),
        (
            "25_quoted_identifiers",
            "\"service.v1\": \"API (v1.0)\"\n\"service.v2\": \"API (v2.0)\"\n\"service.v1\" -> \"service.v2\": \"migrate: step #1\"",
        ),
        (
            "26_single_quoted_raw",
            "'raw -> key': 'literal #1 {not brace}'\n'raw -> key' -> target: 'ok'",
        ),
        (
            "27_unquoted_hex_colors",
            "a: Alpha { style.fill: #dbeafe; style.stroke: #1d4ed8 }\nb: Beta { style.fill: #dcfce7; style.font-color: #14532d }\na -> b { style.stroke: #64748b }",
        ),
        (
            "28_iot_telemetry",
            "sensors: Edge Devices { style.multiple: true }\nmqtt: MQTT Broker { shape: queue }\nstream: Flink Stream\ntsdb: TimescaleDB { shape: cylinder }\ndash: Grafana { shape: page }\nsensors -> mqtt -> stream -> tsdb -> dash",
        ),
        (
            "29_zero_trust_mesh",
            "client: Laptop { shape: person }\nztna: Policy Engine { shape: diamond }\nmesh: Service Mesh {\n  proxy: Envoy\n  app: App\n  proxy -> app: mTLS\n}\nclient -> ztna -> mesh.proxy",
        ),
        (
            "30_cdn_caching",
            "direction: right\nbrowser -> edge_cache: GET /assets\nedge_cache -> origin: cache miss { style.stroke-dash: 4 }\nedge_cache -> browser: cache hit",
        ),
        (
            "31_stored_data_tape",
            "ingest -> staging: batch\nstaging: Cold Archive { shape: stored_data }\nstaging -> lake: parquet",
        ),
        (
            "32_package_modules",
            "direction: right\nui: UI Package { shape: package }\ndomain: Domain { shape: package }\ninfra: Infra { shape: package }\nui -> domain\ninfra -> domain",
        ),
        (
            "33_square_and_oval",
            "start: Init { shape: oval }\nproc: Worker { shape: square }\nend: Done { shape: circle }\nstart -> proc -> end",
        ),
        (
            "34_parallelogram_io",
            "inp: Read CSV { shape: parallelogram }\ntx: Transform\nout: Write Parquet { shape: parallelogram }\ninp -> tx -> out",
        ),
        (
            "35_crows_foot_er",
            "dept: { shape: sql_table; id: int { constraint: primary_key } }\nemp: { shape: sql_table; id: int { constraint: primary_key }; dept_id: int { constraint: foreign_key } }\ndept.id -> emp.dept_id {\n  source-arrowhead.shape: cf-one-required\n  target-arrowhead.shape: cf-many\n}",
        ),
        (
            "36_diamond_arrowheads",
            "Whole -> Part {\n  source-arrowhead.shape: filled-diamond\n  target-arrowhead.shape: arrow\n}\nInterface -> Impl {\n  source-arrowhead.shape: diamond\n  target-arrowhead.shape: triangle\n}",
        ),
        (
            "37_nested_three_levels",
            "org: Acme Corp {\n  region: US-West {\n    az: AZ-1 {\n      node1: Host A\n      node2: Host B\n      node1 -> node2\n    }\n  }\n}",
        ),
        (
            "38_parent_scope_dot_underscore",
            "outer: {\n  inner: {\n    worker -> _.broker: publish\n    worker -> _._.monitor: metrics\n  }\n  broker: Broker { shape: queue }\n}\nmonitor: Prometheus",
        ),
        (
            "39_graphql_federation",
            "client -> router: GraphQL\nrouter: Apollo Router { shape: hexagon }\nsub_users: Users Subgraph\nsub_billing: Billing Subgraph\nrouter -> sub_users\nrouter -> sub_billing",
        ),
        (
            "40_payment_ledger",
            "checkout -> auth_hold -> capture -> settlement -> ledger\nledger: Immutable Ledger { shape: cylinder; style.double-border: true }",
        ),
        (
            "41_state_machine_d2",
            "draft: Draft { shape: oval }\nreview: In Review\napproved: Approved { style.fill: \"#bbf7d0\" }\nrejected: Rejected { style.fill: \"#fecaca\" }\ndraft -> review: submit\nreview -> approved: approve\nreview -> rejected: reject\nrejected -> draft: revise",
        ),
        (
            "42_search_indexing",
            "db: Postgres { shape: cylinder }\ncdc: Debezium\nkafka: Topic { shape: queue }\nidx: Indexer\nes: OpenSearch { shape: cylinder }\ndb -> cdc -> kafka -> idx -> es",
        ),
        (
            "43_multi_edge_parallel",
            "client -> server: HTTP/2\nclient -> server: WebSocket\nclient -> server: gRPC",
        ),
        (
            "44_block_comments_and_hash",
            "\"\"\"\nMulti-line comment\nwith -> fake arrows\n\"\"\"\n# Line comment\nalpha -> beta # inline comment",
        ),
        (
            "45_hsl_and_named_colors",
            "a: Teal Box { style.fill: teal; style.font-color: white }\nb: HSL Box { style.fill: \"hsl(210, 80%, 90%)\"; style.stroke: navy }\na -> b",
        ),
        (
            "46_explicit_dimensions",
            "wide: Wide Gateway { width: 220; height: 70 }\ntall: Tall Store { width: 120; height: 110; shape: cylinder }\nwide -> tall",
        ),
        (
            "47_line_continuation",
            "service_a \\\n  -> service_b \\\n  -> service_c: continued",
        ),
        (
            "48_text_transform_styles",
            "a: uppercase title { style.text-transform: uppercase; style.bold: true }\nb: LOWERCASE { style.text-transform: lowercase }\na -> b",
        ),
        (
            "49_self_loop_retry",
            "worker: Retry Worker\nworker -> worker: exponential backoff\nworker -> dlq: max attempts exceeded",
        ),
        (
            "50_isolated_container_dir",
            "direction: right\ningress: Ingress\npipeline: Processing {\n  direction: down\n  parse -> validate -> enrich\n}\nsink: Warehouse { shape: cylinder }\ningress -> pipeline.parse\npipeline.enrich -> sink",
        ),
        (
            "51_data_lakehouse",
            "bronze: Bronze { shape: cylinder }\nsilver: Silver { shape: cylinder }\ngold: Gold { shape: cylinder }\nbi: BI Dashboard { shape: page }\nbronze -> silver: clean -> gold: aggregate -> bi",
        ),
        (
            "52_dns_resolution",
            "user -> resolver: query\nresolver -> root: .\nroot -> tld: .com\ntld -> auth: example.com\nauth -> resolver: 93.184.216.34",
        ),
        (
            "53_distributed_cache",
            "app -> l1: In-Memory\nl1 -> l2: Redis { shape: cylinder }\nl2 -> db: Postgres { shape: cylinder }",
        ),
        (
            "54_observability_stack",
            "app -> otel: OTLP\notel -> prom: metrics\notel -> tempo: traces\notel -> loki: logs\nprom -> grafana\ntempo -> grafana\nloki -> grafana",
        ),
        (
            "55_sql_table_special_col_names",
            "pages: {\n  shape: sql_table\n  id: int { constraint: primary_key }\n  label: varchar(128)\n  style: jsonb\n  width: int\n}\nblocks -> pages.id",
        ),
        (
            "56_unicode_cjk_labels",
            "direction: right\n用户: 用户端 { shape: person }\n网关: API 网关 { shape: hexagon }\n数据库: 主数据库 { shape: cylinder }\n用户 -> 网关: 请求\n网关 -> 数据库: 查询",
        ),
    ];

    assert!(fixtures.len() >= 50, "expected >= 50 fixtures");
    let mut passed = 0usize;
    let mut failures = Vec::new();
    for (name, src) in fixtures {
        match d2_validate(src).and_then(|()| d2_to_svg(src)) {
            Ok(svg) => {
                assert_valid_svg(&svg);
                passed += 1;
            }
            Err(err) => failures.push(format!("{name}: {err}")),
        }
    }
    assert!(
        failures.is_empty(),
        "passed {passed}/{} fixtures; failures:\n{}",
        fixtures.len(),
        failures.join("\n")
    );
}

#[test]
fn negative_out_of_subset_and_security_fixtures_return_structured_errors() {
    let cases: &[(&str, &str, &str, Option<usize>)] = &[
        ("empty_whitespace", "   \n  \t ", "syntax_error", None),
        (
            "comments_only",
            "# just a comment\n\"\"\" block \"\"\"\n",
            "syntax_error",
            None,
        ),
        (
            "at_import",
            "@import \"secrets.d2\"\na -> b",
            "unsafe_import",
            Some(1),
        ),
        (
            "spread_file_import",
            "a -> b\n...@./other.d2\n",
            "unsafe_import",
            Some(2),
        ),
        ("colon_at_file", "x: @/etc/passwd", "unsafe_import", Some(1)),
        (
            "vars_block",
            "vars: {\n  primary: \"#3b82f6\"\n}\na -> b",
            "unsupported_syntax",
            Some(1),
        ),
        (
            "vars_dotted",
            "vars.color: red\na -> b",
            "unsupported_syntax",
            Some(1),
        ),
        (
            "var_substitution_unquoted",
            "a.style.fill: ${primary}",
            "unsupported_syntax",
            Some(1),
        ),
        (
            "var_substitution_quoted",
            "a: \"Hello ${user}\"",
            "unsupported_syntax",
            Some(1),
        ),
        (
            "scenarios_multiboard",
            "a -> b\nscenarios: {\n  failover: { a -> c }\n}",
            "unsupported_syntax",
            Some(2),
        ),
        (
            "layers_multiboard",
            "layers: {\n  physical: { a -> b }\n}",
            "unsupported_syntax",
            Some(1),
        ),
        (
            "steps_multiboard",
            "steps: {\n  s1: { a -> b }\n}",
            "unsupported_syntax",
            Some(1),
        ),
        (
            "glob_selector",
            "*.style.fill: red\na -> b",
            "unsupported_syntax",
            Some(1),
        ),
        (
            "nested_glob_selector",
            "vpc.*.style.stroke: blue",
            "unsupported_syntax",
            Some(1),
        ),
        (
            "spread_non_file",
            "...classes.base",
            "unsupported_syntax",
            Some(1),
        ),
        (
            "unclosed_brace",
            "vpc: {\n  a -> b\n",
            "syntax_error",
            Some(1),
        ),
        ("unexpected_rbrace", "a -> b\n}", "syntax_error", Some(2)),
        (
            "unterminated_double_quote",
            "a: \"hello",
            "syntax_error",
            Some(1),
        ),
        (
            "unterminated_single_quote",
            "a: 'hello",
            "syntax_error",
            Some(1),
        ),
        (
            "unterminated_triple_comment",
            "\"\"\"\nunclosed",
            "syntax_error",
            Some(1),
        ),
        (
            "unterminated_pipe_block",
            "a: |md\n  hello\n",
            "syntax_error",
            Some(1),
        ),
        (
            "unclosed_array",
            "t: { shape: sql_table; id: int { constraint: [primary_key } }",
            "syntax_error",
            Some(1),
        ),
        ("invalid_mermaid_arrow", "a --> b", "syntax_error", Some(1)),
        ("missing_edge_target", "a ->\nb", "syntax_error", Some(1)),
        (
            "unknown_edge_override",
            "a -> b\n(a -> b)[3]: bad",
            "unknown_edge",
            Some(2),
        ),
        (
            "invalid_direction",
            "direction: diagonal\na -> b",
            "invalid_direction",
            Some(1),
        ),
        (
            "invalid_shape",
            "a: { shape: dodecahedron }",
            "invalid_shape",
            Some(1),
        ),
        (
            "invalid_style_color",
            "a: { style.fill: not_a_real_color }",
            "invalid_style",
            Some(1),
        ),
        (
            "invalid_style_opacity",
            "a: { style.opacity: 2.5 }",
            "invalid_style",
            Some(1),
        ),
        (
            "invalid_sql_constraint",
            "users: {\n  shape: sql_table\n  id: int { constraint: bogus_key }\n}",
            "invalid_constraint",
            Some(3),
        ),
    ];

    for (name, src, expected_code, expected_line) in cases {
        let val_err = d2_validate(src).unwrap_err();
        let ren_err = d2_to_svg(src).unwrap_err();
        for (phase, err) in [("validate", val_err), ("render", ren_err)] {
            match err {
                Error::Diagram {
                    language,
                    line,
                    code,
                    message,
                    suggestion,
                } => {
                    assert_eq!(language, "d2", "{name}/{phase}");
                    assert_eq!(code, *expected_code, "{name}/{phase}: msg={message}");
                    assert_eq!(line, *expected_line, "{name}/{phase}: msg={message}");
                    assert!(!message.is_empty(), "{name}/{phase}");
                    assert!(suggestion.is_some(), "{name}/{phase} missing suggestion");
                }
                other => panic!("{name}/{phase}: expected Error::Diagram, got {other:?}"),
            }
        }
    }
}

#[test]
fn d2_validate_and_render_limits_exact_parity() {
    use charts_rs::{
        DiagramLanguage, DiagramRenderOptions, RenderLimits, render_diagram_with_limits,
        validate_diagram_with_limits,
    };

    // Container `vpc` (1) + nodes `a`, `b`, `c` (3) = 4 nodes; 2 edges.
    let src = "vpc: {\n  a -> b -> c\n}\n";

    let mut exact_nodes = RenderLimits::default();
    exact_nodes.max_nodes = 4;
    assert!(validate_diagram_with_limits(DiagramLanguage::D2, src, &exact_nodes).valid);
    assert!(
        render_diagram_with_limits(
            DiagramLanguage::D2,
            src,
            &DiagramRenderOptions::default(),
            &exact_nodes
        )
        .is_ok()
    );

    let mut over_nodes = RenderLimits::default();
    over_nodes.max_nodes = 3;
    let node_val = validate_diagram_with_limits(DiagramLanguage::D2, src, &over_nodes);
    assert!(!node_val.valid);
    assert!(
        node_val
            .issues
            .iter()
            .any(|i| i.code == "limit_exceeded" && i.feature == Some("limit.max_nodes")),
        "{:?}",
        node_val.issues
    );
    let node_err = render_diagram_with_limits(
        DiagramLanguage::D2,
        src,
        &DiagramRenderOptions::default(),
        &over_nodes,
    )
    .unwrap_err();
    assert_eq!(node_err.code(), "limit_exceeded");

    let mut exact_edges = RenderLimits::default();
    exact_edges.max_edges = 2;
    assert!(validate_diagram_with_limits(DiagramLanguage::D2, src, &exact_edges).valid);
    assert!(
        render_diagram_with_limits(
            DiagramLanguage::D2,
            src,
            &DiagramRenderOptions::default(),
            &exact_edges
        )
        .is_ok()
    );

    let mut over_edges = RenderLimits::default();
    over_edges.max_edges = 1;
    let edge_val = validate_diagram_with_limits(DiagramLanguage::D2, src, &over_edges);
    assert!(!edge_val.valid);
    assert!(
        edge_val
            .issues
            .iter()
            .any(|i| i.code == "limit_exceeded" && i.feature == Some("limit.max_edges")),
        "{:?}",
        edge_val.issues
    );
    let edge_err = render_diagram_with_limits(
        DiagramLanguage::D2,
        src,
        &DiagramRenderOptions::default(),
        &over_edges,
    )
    .unwrap_err();
    assert_eq!(edge_err.code(), "limit_exceeded");
}

#[test]
fn d2_mixed_compound_container_shapes_sql_table_class_and_member_edge() {
    let src = r#"
vpc: Production VPC {
  gw: API Gateway { shape: hexagon }
  cache: Redis { shape: cylinder }
  users: {
    shape: sql_table
    id: int { constraint: primary_key }
    email: varchar { constraint: unique }
  }
  UserRepo: {
    shape: class
    +find: "User"
  }
  gw -> UserRepo: routes
  UserRepo -> users.id: queries
  UserRepo -> cache: caches
}
"#;
    assert!(d2_validate(src).is_ok());
    let svg = d2_to_svg(src).unwrap();
    assert_valid_svg(&svg);
    for expected in [
        "Production VPC",
        "API Gateway",
        "Redis",
        "users",
        "PK",
        "UNQ",
        "+ find: User",
        "queries",
    ] {
        assert!(
            svg.contains(expected),
            "missing `{expected}` in mixed compound SVG:\n{svg}"
        );
    }
}

fn parse_svg_viewbox(svg: &str) -> (f32, f32, f32, f32) {
    let key = "viewBox=\"";
    let start = svg.find(key).expect("missing viewBox") + key.len();
    let end = start + svg[start..].find('"').unwrap();
    let nums: Vec<f32> = svg[start..end]
        .split_whitespace()
        .filter_map(|s| s.parse::<f32>().ok())
        .collect();
    assert_eq!(nums.len(), 4, "bad viewBox: {}", &svg[start..end]);
    (nums[0], nums[1], nums[2], nums[3])
}

fn parse_attr_f32(tag: &str, key: &str) -> Option<f32> {
    let pat = format!("{key}=\"");
    let mut from = 0;
    while let Some(rel) = tag[from..].find(&pat) {
        let abs = from + rel;
        if abs == 0 || tag.as_bytes()[abs - 1].is_ascii_whitespace() {
            let s = abs + pat.len();
            let e = s + tag[s..].find('"')?;
            return tag[s..e].parse::<f32>().ok();
        }
        from = abs + pat.len();
    }
    None
}

fn extract_pill_rect_before_label(svg: &str, label: &str) -> (f32, f32, f32, f32) {
    let marker = format!(">{label}</text>");
    let t_pos = svg
        .find(&marker)
        .unwrap_or_else(|| panic!("missing label `{label}` in SVG:\n{svg}"));
    let r_start = svg[..t_pos].rfind("<rect").expect("missing pill <rect");
    let r_end = r_start + svg[r_start..].find('>').unwrap();
    let tag = &svg[r_start..r_end];
    (
        parse_attr_f32(tag, "x").unwrap(),
        parse_attr_f32(tag, "y").unwrap(),
        parse_attr_f32(tag, "width").unwrap(),
        parse_attr_f32(tag, "height").unwrap(),
    )
}

#[test]
fn styled_container_outer_dotted_edge_and_container_edges_render_cleanly() {
    use charts_rs::{DiagramLanguage, RenderLimits, validate_diagram_with_limits};

    // Styled container `a` followed by outer `a.b -> c`: 1 container `a` (#e0f2fe),
    // 1 node `b`, 1 node `c` (exact 3 nodes, no orphan node `a`).
    let container_src = "a: \"Container A\" { style.fill: \"#e0f2fe\" }\na.b -> c\n";
    let mut exact = RenderLimits::default();
    exact.max_nodes = 3;
    assert!(validate_diagram_with_limits(DiagramLanguage::D2, container_src, &exact).valid);
    let svg = d2_to_svg(container_src).unwrap();
    assert_valid_svg(&svg);
    assert!(svg.to_ascii_lowercase().contains("#e0f2fe"));
    assert_eq!(
        svg.matches(">Container A</text>").count(),
        1,
        "expected single container header without orphan duplicate:\n{svg}"
    );

    // Container-to-member edge (`vpc -> vpc.subnet`) and container self-loop (`cluster -> cluster`).
    let enclosing_src = r#"
vpc: VPC Core {
  subnet: App Subnet
}
vpc -> vpc.subnet: "contains"
cluster: Worker Cluster {
  pod1: Pod 1
  pod2: Pod 2
  pod1 -> pod2
}
cluster -> cluster: "reconcile"
"#;
    let enc_svg = d2_to_svg(enclosing_src).unwrap();
    assert_valid_svg(&enc_svg);
    assert!(enc_svg.contains(">contains</text>"), "{enc_svg}");
    assert!(enc_svg.contains(">reconcile</text>"), "{enc_svg}");
    let (vx, vy, vw, vh) = parse_svg_viewbox(&enc_svg);
    for lbl in ["contains", "reconcile"] {
        let (rx, ry, rw, rh) = extract_pill_rect_before_label(&enc_svg, lbl);
        assert!(
            rx >= vx && ry >= vy && rx + rw <= vx + vw && ry + rh <= vy + vh,
            "pill `{lbl}` ({rx},{ry},{rw},{rh}) clipped outside viewBox ({vx},{vy},{vw},{vh})"
        );
    }
    // Verify `cluster -> cluster` attaches to `Worker Cluster` container right border, not `Pod 1`.
    let pod1_rect_start = enc_svg.find("Worker Cluster").unwrap();
    let _ = pod1_rect_start;
    let cluster_rect_tag = {
        let text_pos = enc_svg.find(">Worker Cluster</text>").unwrap();
        let r_start = enc_svg[..text_pos].rfind("<rect").unwrap();
        &enc_svg[r_start..r_start + enc_svg[r_start..].find('>').unwrap()]
    };
    let cluster_x = parse_attr_f32(cluster_rect_tag, "x").unwrap();
    let cluster_w = parse_attr_f32(cluster_rect_tag, "width").unwrap();
    let cluster_right = (cluster_x + cluster_w - 5.0).round();
    assert!(
        enc_svg.contains(&format!("M{cluster_right} "))
            || enc_svg.contains(&format!("M{} ", (cluster_x + cluster_w - 5.0))),
        "expected container self-loop path starting on container right border ({cluster_right}) in:\n{enc_svg}"
    );
}

#[test]
fn member_snapping_self_fk_and_override_key_work_in_both_directions() {
    for dir in ["right", "down"] {
        let src = format!(
            "direction: {dir}\n\
             orders: {{\n\
               shape: sql_table\n\
               id: int {{ constraint: primary_key }}\n\
               user_id: int {{ constraint: foreign_key }}\n\
               reviewer_id: int {{ constraint: foreign_key }}\n\
             }}\n\
             users: {{\n\
               shape: sql_table\n\
               id: int {{ constraint: primary_key }}\n\
               manager_id: int {{ constraint: foreign_key }}\n\
             }}\n\
             Repo: {{\n\
               shape: class\n\
               -pool: DbPool\n\
               +findUser(id: int): User\n\
             }}\n\
             orders.user_id -> users.id: owner\n\
             orders.reviewer_id -> users.id: reviewer\n\
             (orders.reviewer_id -> users.id)[0].style.stroke: \"#ef4444\"\n\
             Repo.findUser -> users.id: queries\n\
             users.manager_id -> users.id: reports\n"
        );
        let svg = d2_to_svg(&src).unwrap();
        assert_valid_svg(&svg);
        assert!(
            svg.to_ascii_lowercase().contains("#ef4444"),
            "{dir}: expected (orders.reviewer_id -> users.id)[0] stroke override:\n{svg}"
        );
        for lbl in ["owner", "reviewer", "queries", "reports"] {
            assert!(svg.contains(lbl), "{dir}: missing edge label `{lbl}`");
        }
        // Only one edge should be red (`#ef4444`), proving `reviewer_id` did not collide with `user_id`.
        let red_paths = svg.match_indices("stroke=\"#EF4444\"").count()
            + svg.match_indices("stroke=\"#ef4444\"").count();
        assert!(
            (1..=3).contains(&red_paths),
            "{dir}: expected single overridden edge + its markers to be #EF4444, found {red_paths}"
        );
    }

    // Verify horizontal port stubs on multi-waypoint `direction: right` SQL edge (`pts.len() >= 3`).
    let multi_way = r#"
direction: right
orders: {
  shape: sql_table
  id: int { constraint: primary_key }
  user_id: int { constraint: foreign_key }
  audit_id: int { constraint: foreign_key }
}
users: { shape: sql_table; id: int { constraint: primary_key } }
audit: { shape: sql_table; id: int { constraint: primary_key } }
orders.user_id -> users.id
orders.audit_id -> audit.id
"#;
    let svg = d2_to_svg(multi_way).unwrap();
    assert_valid_svg(&svg);
    // Extract each edge `<path d="...">` and verify initial and final segments are horizontal (`y0 == y1`).
    for seg in svg.split("<path ").skip(1) {
        let d_start = seg.find("d=\"").unwrap() + 3;
        let d_end = d_start + seg[d_start..].find('"').unwrap();
        let d = &seg[d_start..d_end];
        if !d.contains(" Q") {
            continue;
        }
        let coords: Vec<(f32, f32)> = d
            .split(['M', 'L', 'Q', ','])
            .filter_map(|part| {
                let mut it = part.split_whitespace();
                let x = it.next()?.parse::<f32>().ok()?;
                let y = it.next()?.parse::<f32>().ok()?;
                Some((x, y))
            })
            .collect();
        if coords.len() >= 4 {
            assert!(
                (coords[0].1 - coords[1].1).abs() < 0.2,
                "start stub not horizontal in `{d}`"
            );
            let n = coords.len();
            assert!(
                (coords[n - 2].1 - coords[n - 1].1).abs() < 0.2,
                "end stub not horizontal in `{d}`"
            );
        }
    }
}

#[test]
fn code_block_label_syntax_and_markdown_backticks_preserve_formatting() {
    let src = r#"
snippet: {
  label: |go
    func greet() string {
      return "hi"
    }
  |
}
notes: |md
  Call `__init__` and inspect `*ptr` before **commit**.
|
snippet -> notes
"#;
    let svg = d2_to_svg(src).unwrap();
    assert_valid_svg(&svg);
    let mono_pos = svg
        .find("font-family=\"monospace\"")
        .expect("expected CodeBlock monospace font");
    let g_end = mono_pos + svg[mono_pos..].find("</g>").unwrap();
    let code_group = &svg[mono_pos..g_end];
    assert!(
        !code_group.contains("text-anchor=\"middle\""),
        "expected left-aligned code block text (no middle anchor):\n{code_group}"
    );
    let xs: Vec<&str> = code_group
        .match_indices("<text x=\"")
        .map(|(i, _)| {
            let s = i + "<text x=\"".len();
            &code_group[s..s + code_group[s..].find('"').unwrap()]
        })
        .collect();
    assert_eq!(
        xs.len(),
        3,
        "expected 3 left-aligned code lines: {code_group}"
    );
    assert!(
        xs.windows(2).all(|w| w[0] == w[1]),
        "code lines must share left x: {xs:?}"
    );
    assert!(
        svg.contains("__init__"),
        "expected literal underscores inside `` `__init__` ``:\n{svg}"
    );
    assert!(
        svg.contains("*ptr"),
        "expected literal asterisk inside `` `*ptr` ``:\n{svg}"
    );
    assert!(
        svg.contains("<tspan font-weight=\"bold\">commit</tspan>"),
        "expected bold **commit** alongside code spans:\n{svg}"
    );
    assert!(
        !svg.contains("font-weight=\"bold\">init"),
        "backticked `__init__` must not turn into bold `init`:\n{svg}"
    );
}

#[test]
fn grid_layout_root_icon_and_root_style_return_unsupported_syntax_while_column_names_work() {
    let bad_cases = [
        ("root_grid_rows", "grid-rows: 2\na -> b"),
        ("root_grid_columns", "grid-columns: 3\na -> b"),
        ("root_grid_gap", "grid-gap: 10\na -> b"),
        ("container_grid_rows", "box: {\n  grid-rows: 2\n  a -> b\n}"),
        ("root_icon", "icon: https://example.com/logo.svg\na -> b"),
        ("root_style_fill", "style.fill: \"#f8fafc\"\na -> b"),
    ];
    for (name, src) in bad_cases {
        for (phase, err) in [
            ("validate", d2_validate(src).unwrap_err()),
            ("render", d2_to_svg(src).unwrap_err()),
        ] {
            match err {
                Error::Diagram {
                    language,
                    code,
                    message,
                    ..
                } => {
                    assert_eq!(language, "d2", "{name}/{phase}");
                    assert_eq!(code, "unsupported_syntax", "{name}/{phase}: {message}");
                }
                other => panic!("{name}/{phase}: expected Error::Diagram, got {other:?}"),
            }
        }
    }

    // Column/member named `grid-rows` inside `sql_table` remains valid.
    let col_src = "cfg: { shape: sql_table; grid-rows: int; icon: varchar }\ncfg -> app";
    assert!(d2_validate(col_src).is_ok());
    assert_valid_svg(&d2_to_svg(col_src).unwrap());
}

#[test]
fn empty_container_animation_and_multiple_right_dir_self_loops_render_cleanly() {
    let anim_json = r#"{
        "animation": { "delay": 100 },
        "source": "a: Start\nempty_zone: Planned {}\na -> empty_zone"
    }"#;
    let anim_svg = D2Chart::from_json(anim_json).unwrap().svg().unwrap();
    assert_valid_svg(&anim_svg);
    assert!(anim_svg.contains("Planned"));
    let zone_pos = anim_svg.find("Planned").unwrap();
    let g_pos = anim_svg[..zone_pos]
        .rfind("<g class=\"diag-anim\"")
        .unwrap();
    let g_tag = &anim_svg[g_pos..zone_pos];
    assert!(
        g_tag.contains("animation-delay:100ms") || g_tag.contains("animation-delay:200ms"),
        "expected non-zero animation delay on downstream empty container:\n{anim_svg}"
    );

    let loops_src = r#"
direction: right
worker: Retry Worker
dlq: Dead Letter Queue
worker -> worker: "exponential backoff with jitter"
worker -> worker: "circuit breaker cool-down period"
worker -> dlq: "exhausted"
"#;
    let loops_svg = d2_to_svg(loops_src).unwrap();
    assert_valid_svg(&loops_svg);
    let (vx, vy, vw, vh) = parse_svg_viewbox(&loops_svg);

    let lbl1 = "exponential backoff with jitter";
    let lbl2 = "circuit breaker cool-down period";
    let p1 = extract_pill_rect_before_label(&loops_svg, lbl1);
    let p2 = extract_pill_rect_before_label(&loops_svg, lbl2);
    let p3 = extract_pill_rect_before_label(&loops_svg, "exhausted");
    for (lbl, p) in [(lbl1, p1), (lbl2, p2), ("exhausted", p3)] {
        assert!(
            p.0 >= vx + 1.0
                && p.1 >= vy + 1.0
                && p.0 + p.2 <= vx + vw - 1.0
                && p.1 + p.3 <= vy + vh - 1.0,
            "pill `{lbl}` {p:?} clipped outside viewBox ({vx},{vy},{vw},{vh}) in:\n{loops_svg}"
        );
    }
    let overlap_y = p1.1 < p2.1 + p2.3 && p2.1 < p1.1 + p1.3;
    let overlap_x = p1.0 < p2.0 + p2.2 && p2.0 < p1.0 + p1.2;
    assert!(
        !(overlap_x && overlap_y),
        "multiple self-loop pills must not overlap: p1={p1:?}, p2={p2:?}"
    );

    let paths: Vec<&str> = loops_svg
        .match_indices("<path d=\"")
        .map(|(idx, _)| {
            let s = idx + "<path d=\"".len();
            let e = s + loops_svg[s..].find('"').unwrap();
            &loops_svg[s..e]
        })
        .collect();
    assert!(
        paths.len() >= 3,
        "expected 3 distinct edge paths: {paths:?}"
    );
    assert_ne!(paths[0], paths[1], "self-loop paths must be distinct");
}
