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
