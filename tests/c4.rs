#![cfg(feature = "c4")]
mod common;

use charts_rs::{
    C4Chart, Chart, Color, Error, SketchConfig, c4_to_svg, c4_to_svg_with_theme, c4_validate,
    list_themes,
};

fn assert_valid_svg(svg: &str) {
    assert!(svg.starts_with("<svg"), "expected <svg root: {svg}");
    assert!(svg.ends_with("</svg>"), "expected </svg> end: {svg}");
    assert!(!svg.contains("NaN"), "SVG contains NaN: {svg}");
    assert!(
        !svg.contains("=\"inf")
            && !svg.contains("=\"-inf")
            && !svg.contains(" inf ")
            && !svg.contains(",inf")
            && !svg.contains("Infinity"),
        "SVG contains non-finite coordinate: {svg}"
    );
    assert!(
        !svg.contains("<foreignObject"),
        "pure SVG must not emit foreignObject"
    );
}

#[test]
fn three_dialects_all_element_kinds_and_directions() {
    // 1. Structurizr DSL (hierarchical identifiers, groups, styles, views, autoLayout lr/tb)
    let structurizr = r##"
    workspace "Acme Cloud" "Reference architecture" {
      !identifiers hierarchical
      model {
        customer = person "Customer" "Web and mobile shopper."
        enterprise "Acme Corp" {
          shop = softwareSystem "Shop Platform" "Handles orders." {
            web = container "Web UI" "Browser storefront" "TypeScript"
            api = container "Order API" "Handles checkout" "Rust" {
              auth = component "Auth Guard" "Validates JWT" "Tower"
              svc = component "Order Service" "Creates orders" "Axum"
            }
            db = container "Orders DB" "Persistent state" "PostgreSQL" "Database"
            mq = container "Order Queue" "Async jobs" "RabbitMQ" "Queue"
          }
          erp = softwareSystem "Legacy ERP" "Back-office fulfillment" "Existing System"
        }
        customer -> shop.web "Visits" "HTTPS"
        shop.web -> shop.api "Calls" "JSON/HTTPS"
        shop.api.auth -> shop.api.svc "Forwards"
        shop.api -> shop.db "Queries" "SQL"
        shop.api -> shop.mq "Enqueues" "AMQP"
        shop.api -> erp "Syncs" "REST"
      }
      views {
        container shop "Containers" {
          include *
          autoLayout lr
        }
        styles {
          element "Database" {
            shape Cylinder
          }
          element "Queue" {
            shape Pipe
          }
          element "Existing System" {
            border dashed
            background #e2e8f0
          }
        }
      }
    }
    "##;
    c4_validate(structurizr).unwrap();
    let svg_s = c4_to_svg(structurizr).unwrap();
    assert_valid_svg(&svg_s);
    for expected in [
        "Customer",
        "Shop Platform",
        "Web UI",
        "Order API",
        "Orders DB",
        "Order Queue",
        "Legacy ERP",
        "JSON/HTTPS",
    ] {
        assert!(svg_s.contains(expected), "Structurizr missing `{expected}`");
    }

    // 2. Mermaid C4 (C4Context, C4Container, C4Component, C4Dynamic, C4Deployment)
    let mermaid_ctx = r#"
    ---
    title: Payment Context
    ---
    C4Context
      Person(buyer, "Buyer", "Initiates purchase")
      Person_Ext(auditor, "External Auditor", "Reviews logs")
      Enterprise_Boundary(ent, "FinTech Org") {
        System(core, "Core Ledger", "Double-entry ledger")
        SystemDb(ledger_db, "Ledger Store", "Immutable storage")
        SystemQueue(events, "Settlement Bus", "Kafka topic")
      }
      System_Ext(card_net, "Card Network", "Visa / Mastercard")
      Rel(buyer, core, "Pays", "HTTPS")
      BiRel(core, card_net, "Settles", "ISO 8583")
      Rel_D(core, ledger_db, "Appends", "SQL")
      Rel_R(core, events, "Publishes", "Kafka")
      Rel_Back(auditor, core, "Receives audit feed", "SFTP")
      SHOW_LEGEND()
    "#;
    c4_validate(mermaid_ctx).unwrap();
    let svg_m = c4_to_svg(mermaid_ctx).unwrap();
    assert_valid_svg(&svg_m);
    for expected in [
        "Payment Context",
        "Buyer",
        "External Auditor",
        "FinTech Org",
        "Core Ledger",
        "Ledger Store",
        "Settlement Bus",
        "Card Network",
        "External System",
    ] {
        assert!(svg_m.contains(expected), "Mermaid C4 missing `{expected}`");
    }

    // 3. PlantUML C4 stdlib (Context / Component / Dynamic / Deployment)
    let plantuml_comp = r##"
    @startuml
    !include <C4/C4_Component>
    LAYOUT_LEFT_RIGHT()
    title Auth Container Components
    Container(spa, "SPA", "React", "Browser frontend")
    Container_Boundary(api_b, "Auth Service") {
      Component(ctrl, "Login Controller", "Axum Handler", "Handles /login")
      Component(jwt, "Token Signer", "Ed25519", "Signs JWT access tokens")
      ComponentDb(cache, "Session Cache", "Redis", "Stores refresh tokens")
      ComponentQueue(audit_q, "Security Events", "NATS", "Emits login events")
    }
    System_Ext(idp, "Upstream IdP", "OIDC provider")
    Rel(spa, ctrl, "POST /login", "JSON/HTTPS")
    Rel(ctrl, jwt, "Issues token")
    Rel(ctrl, cache, "Stores session", "RESP")
    Rel_Neighbor(ctrl, audit_q, "Publishes")
    Rel(ctrl, idp, "Verifies SSO", "OIDC")
    SHOW_LEGEND()
    @enduml
    "##;
    c4_validate(plantuml_comp).unwrap();
    let svg_p = c4_to_svg(plantuml_comp).unwrap();
    assert_valid_svg(&svg_p);
    for expected in [
        "Auth Container Components",
        "Login Controller",
        "Token Signer",
        "Session Cache",
        "Security Events",
        "Upstream IdP",
        "Ed25519",
    ] {
        assert!(svg_p.contains(expected), "PlantUML C4 missing `{expected}`");
    }
}

#[test]
fn all_ten_builtin_themes_and_raster_compat() {
    let sample = r#"
    C4Container
      Person(u, "User", "Uses app")
      System_Boundary(sb, "Platform") {
        Container(api, "API Gateway", "Rust", "Routes requests")
        ContainerDb(db, "Database", "PostgreSQL", "Primary store")
      }
      System_Ext(ext, "OAuth Provider", "Identity")
      Rel(u, api, "Requests", "HTTPS")
      Rel(api, db, "Reads/Writes", "SQL")
      Rel(api, ext, "Validates", "OIDC")
      SHOW_LEGEND()
    "#;
    let themes = list_themes();
    assert_eq!(themes.len(), 10);
    for theme in themes {
        let svg = c4_to_svg_with_theme(sample, theme)
            .unwrap_or_else(|e| panic!("theme `{theme}` failed: {e}"));
        assert_valid_svg(&svg);
        assert!(svg.contains("API Gateway"), "theme `{theme}` missing label");
        #[cfg(feature = "image-encoder")]
        {
            let png = charts_rs::svg_to_png(&svg)
                .unwrap_or_else(|e| panic!("svg_to_png failed on theme `{theme}`: {e}"));
            assert!(png.len() > 1000, "empty PNG for theme `{theme}`");
        }
    }
}

#[test]
fn json_builder_trait_links_sketch_and_dynamic_numbering() {
    let json = r#"{
      "width": 720,
      "compact": true,
      "sketch": true,
      "allow_links": false,
      "title_text": "Checkout Flow",
      "source": "C4Dynamic\n  Person(user, \"Shopper\", \"\", $link=\"https://example.com/u\")\n  Container(web, \"Web App\", \"TypeScript\")\n  Container(pay, \"Payment Service\", \"Go\")\n  Rel(user, web, \"Clicks Buy\")\n  Rel(web, pay, \"Authorizes\", \"gRPC\")\n  Rel_Index(9, pay, web, \"Returns receipt\")\n"
    }"#;
    let chart = C4Chart::from_json(json).unwrap();
    assert!(!chart.allow_links);
    let svg_default = chart.svg().unwrap();
    assert_valid_svg(&svg_default);
    assert!(!svg_default.contains("https://example.com/u"));
    assert!(svg_default.contains("1: Clicks Buy"));
    assert!(svg_default.contains("2: Authorizes"));
    assert!(svg_default.contains("9: Returns receipt"));
    assert!(svg_default.contains("viewBox=\"0 0 "));

    // Deterministic output across identical renders (including sketch mode).
    assert_eq!(svg_default, chart.svg().unwrap());

    // Opt-in links emit safe URLs and reject javascript: URLs.
    let link_src = r#"
    C4Context
      Person(u, "User", $link="https://example.com/profile")
      System(bad, "Unsafe", $link="javascript:alert(1)")
      Rel(u, bad, "Opens")
    "#;
    let mut linked = C4Chart::new(link_src);
    linked.allow_links = true;
    linked.sketch = Some(SketchConfig::default());
    linked.background_color = Color::from("#f8fafc");
    let svg_linked = linked.svg().unwrap();
    assert_valid_svg(&svg_linked);
    assert!(svg_linked.contains("href=\"https://example.com/profile\""));
    assert!(!svg_linked.contains("javascript:"));

    // Trait object dispatch (`Box<dyn Chart>`).
    let boxed: Box<dyn Chart> = Box::new(linked);
    assert!(boxed.svg().unwrap().starts_with("<svg"));
}

#[test]
fn nested_deployment_boundaries_and_legend_geometry() {
    let src = r#"
    @startuml
    !include <C4/C4_Deployment>
    Deployment_Node(cloud, "AWS Cloud", "us-east-1") {
      Deployment_Node(az1, "AZ-1", "Subnet A") {
        Container(api1, "API Pod 1", "Rust", "Primary instance")
      }
      Deployment_Node(az2, "AZ-2", "Subnet B") {
        Container(api2, "API Pod 2", "Rust", "Replica instance")
      }
    }
    Rel(api1, api2, "Replicates state", "gRPC")
    @enduml
    "#;
    let svg_no_legend = c4_to_svg(src).unwrap();
    assert_valid_svg(&svg_no_legend);

    let with_legend = format!(
        "{}\nSHOW_LEGEND()\n@enduml",
        src.trim().trim_end_matches("@enduml")
    );
    let svg_legend = c4_to_svg(&with_legend).unwrap();
    assert_valid_svg(&svg_legend);
    assert!(svg_legend.contains("Container"));

    let parse_h = |svg: &str| -> f32 {
        let tag = svg.split('>').next().unwrap();
        let needle = "height=\"";
        let s = tag.find(needle).unwrap() + needle.len();
        let e = tag[s..].find('"').unwrap() + s;
        tag[s..e].parse::<f32>().unwrap()
    };
    assert!(
        parse_h(&svg_legend) > parse_h(&svg_no_legend),
        "legend must expand canvas height rather than overlapping elements"
    );
}

#[test]
fn c4_snapshots() {
    let banking = C4Chart::from_json(include_str!("../asset/c4_chart/structurizr_banking.json"))
        .unwrap()
        .svg()
        .unwrap();
    assert_valid_svg(&banking);
    common::assert_snapshot!("c4_chart/structurizr_banking.svg", banking);

    let mermaid = C4Chart::from_json(include_str!("../asset/c4_chart/mermaid_containers.json"))
        .unwrap()
        .svg()
        .unwrap();
    assert_valid_svg(&mermaid);
    common::assert_snapshot!("c4_chart/mermaid_containers.svg", mermaid);

    let deployment = C4Chart::from_json(include_str!("../asset/c4_chart/plantuml_deployment.json"))
        .unwrap()
        .svg()
        .unwrap();
    assert_valid_svg(&deployment);
    common::assert_snapshot!("c4_chart/plantuml_deployment.svg", deployment);
}

#[test]
fn realistic_llm_c4_corpus_passes_above_95_percent() {
    // 60 realistic LLM-generated C4 fixtures across Structurizr DSL (20),
    // Mermaid C4 (20), and PlantUML C4 stdlib (20).
    let fixtures: &[(&str, &str)] = &[
        // ── 1..20: Structurizr DSL ──
        (
            "structurizr_01_ecommerce_context",
            r#"workspace "E-Commerce" {
              model {
                shopper = person "Shopper" "Buys products online"
                store = softwareSystem "Online Store" "E-commerce storefront"
                stripe = softwareSystem "Stripe" "Card payments" "External"
                shopper -> store "Browses and orders" "HTTPS"
                store -> stripe "Charges card" "REST"
              }
              views {
                systemContext store { include * autoLayout lr }
              }
            }"#,
        ),
        (
            "structurizr_02_ecommerce_container",
            r#"workspace {
              !identifiers hierarchical
              model {
                u = person "Buyer"
                store = softwareSystem "Storefront" {
                  spa = container "Web App" "React SPA" "TypeScript"
                  bff = container "GraphQL BFF" "Aggregates microservices" "Node.js"
                  db = container "Catalog DB" "Product catalog" "PostgreSQL" "Database"
                }
                u -> store.spa "Uses" "HTTPS"
                store.spa -> store.bff "Queries" "GraphQL"
                store.bff -> store.db "Reads" "TCP/5432"
              }
              views {
                container store { include * autoLayout tb }
              }
            }"#,
        ),
        (
            "structurizr_03_rag_pipeline",
            r#"workspace "AI Assistant" {
              model {
                user = person "Engineer" "Asks codebase questions"
                rag = softwareSystem "RAG Platform" {
                  ui = container "Chat UI" "Web interface" "Next.js"
                  orch = container "Agent Orchestrator" "Retrieves context & prompts LLM" "Python / FastAPI"
                  vec = container "Vector Index" "Stores embeddings" "Qdrant" "Database"
                }
                llm = softwareSystem "LLM Inference API" "Generates answers" "External"
                user -> rag.ui "Submits prompt"
                rag.ui -> rag.orch "Streams chat" "SSE"
                rag.orch -> rag.vec "Searches top-k" "gRPC"
                rag.orch -> llm "Requests completion" "HTTPS"
              }
              views {
                container rag { include * autoLayout lr }
              }
            }"#,
        ),
        (
            "structurizr_04_component_view",
            r#"workspace {
              !identifiers hierarchical
              model {
                gw = softwareSystem "API Gateway"
                billing = softwareSystem "Billing System" {
                  api = container "Billing API" "Rust Axum" {
                    ctrl = component "Invoice Controller" "REST endpoints" "Axum"
                    calc = component "Tax Calculator" "Computes VAT/GST" "Rust"
                    repo = component "Ledger Repository" "Persists invoices" "SQLx"
                  }
                  pg = container "Billing DB" "PostgreSQL" "Database"
                }
                gw -> billing.api.ctrl "POST /invoices" "JSON"
                billing.api.ctrl -> billing.api.calc "Calculates tax"
                billing.api.ctrl -> billing.api.repo "Saves invoice"
                billing.api.repo -> billing.pg "INSERT" "SQL"
              }
              views {
                component billing.api { include * autoLayout tb }
              }
            }"#,
        ),
        (
            "structurizr_05_deployment_view",
            r#"workspace {
              model {
                sys = softwareSystem "Telemetry" {
                  ingest = container "Ingestor" "Receives spans" "Go"
                  tsdb = container "Metrics DB" "Stores time-series" "ClickHouse"
                }
                ingest -> tsdb "Writes batches" "HTTP"
                prod = deploymentEnvironment "Production" {
                  deploymentNode "Kubernetes Cluster" "" "EKS 1.30" {
                    deploymentNode "Ingest Pod" "" "Docker" {
                      containerInstance sys.ingest
                    }
                    deploymentNode "ClickHouse Node" "" "StatefulSet" {
                      containerInstance sys.tsdb
                    }
                  }
                }
              }
              views {
                deployment sys "Production" { include * autoLayout lr }
              }
            }"#,
        ),
        (
            "structurizr_06_dynamic_view",
            r#"workspace {
              model {
                user = person "User"
                app = softwareSystem "App" {
                  web = container "Frontend"
                  auth = container "Auth Service"
                  db = container "User DB"
                }
              }
              views {
                dynamic app {
                  user -> app.web "Submits credentials"
                  app.web -> app.auth "POST /oauth/token" "JSON"
                  app.auth -> app.db "Verifies hash" "SQL"
                  app.auth -> app.web "Returns JWT"
                  autoLayout lr
                }
              }
            }"#,
        ),
        (
            "structurizr_07_enterprise_groups",
            r#"workspace "Enterprise Landscape" {
              model {
                customer = person "Customer"
                enterprise "FinCorp" {
                  group "Core Banking" {
                    accounts = softwareSystem "Accounts"
                    payments = softwareSystem "Payments"
                  }
                  group "Analytics" {
                    dwh = softwareSystem "Data Warehouse"
                  }
                }
                customer -> accounts "Checks balance"
                customer -> payments "Transfers funds"
                payments -> accounts "Debits/Credits"
                payments -> dwh "Streams events"
              }
              views {
                systemLandscape { include * autoLayout tb }
              }
            }"#,
        ),
        (
            "structurizr_08_no_views_full_model",
            r#"workspace "Minimal" {
              model {
                dev = person "Developer"
                cli = softwareSystem "CLI Tool" {
                  parser = container "Parser" "Parses DSL" "Rust"
                  renderer = container "SVG Renderer" "Generates SVG" "Rust"
                  parser -> renderer "Passes IR"
                }
                dev -> cli.parser "Invokes"
              }
            }"#,
        ),
        (
            "structurizr_09_implied_relationships_context",
            r#"workspace {
              !impliedRelationships true
              model {
                user = person "Doctor"
                ehr = softwareSystem "EHR Platform" {
                  portal = container "Clinician Portal"
                  fhir = container "FHIR Server"
                }
                lab = softwareSystem "External Lab"
                user -> portal "Views records"
                fhir -> lab "Fetches results" "HL7/FHIR"
              }
              views {
                systemContext ehr { include * autoLayout lr }
              }
            }"#,
        ),
        (
            "structurizr_10_constants_and_this",
            r#"workspace {
              !constant TECH_RUST "Rust 1.88"
              model {
                client = person "Client"
                svc = softwareSystem "Service" {
                  api = container "API" "Core HTTP" "${TECH_RUST}" {
                    this -> db "Reads"
                  }
                  db = container "DB" "Storage" "SQLite" "Database"
                }
                client -> svc.api "Calls"
              }
            }"#,
        ),
        (
            "structurizr_11_iot_telemetry",
            r#"workspace "IoT Fleet" {
              model {
                device = softwareSystem "Edge Sensor" "MQTT publisher" "External"
                platform = softwareSystem "Fleet Cloud" {
                  broker = container "MQTT Broker" "EMQX" "MQTT/TLS" "Queue"
                  stream = container "Stream Processor" "Flink" "Java"
                  store = container "TimeSeries DB" "TimescaleDB" "SQL" "Database"
                }
                device -> platform.broker "Publishes telemetry" "MQTT"
                platform.broker -> platform.stream "Consumes"
                platform.stream -> platform.store "Persists" "JDBC"
              }
              views { container platform { include * autoLayout lr } }
            }"#,
        ),
        (
            "structurizr_12_cicd_pipeline",
            r#"workspace "CI/CD" {
              model {
                eng = person "Developer"
                git = softwareSystem "Git Repo"
                ci = softwareSystem "CI Runner" {
                  build = container "Builder" "Compiles artifacts" "Docker"
                  scan = container "Security Scanner" "SAST/SCA" "Trivy"
                  reg = container "Container Registry" "OCI images" "Harbor"
                }
                eng -> git "Pushes commit" "SSH"
                git -> ci.build "Triggers webhook" "HTTPS"
                ci.build -> ci.scan "Scans image"
                ci.scan -> ci.reg "Pushes signed image" "OCI"
              }
              views { container ci { include * autoLayout tb } }
            }"#,
        ),
        (
            "structurizr_13_multi_region_deployment",
            r#"workspace {
              model {
                app = softwareSystem "Global App" {
                  edge = container "Edge Router" "Cloudflare Workers" "JS"
                  core = container "Core API" "Go"
                }
                prod = deploymentEnvironment "Prod" {
                  deploymentNode "Cloudflare Edge" {
                    containerInstance app.edge
                  }
                  deploymentNode "GCP us-central1" {
                    lb = infrastructureNode "Cloud Load Balancer" "Anycast" "HTTPS"
                    deploymentNode "GKE" {
                      containerInstance app.core
                    }
                    lb -> app.core "Forwards"
                  }
                }
                app.edge -> app.core "Routes" "HTTPS"
              }
              views { deployment * "Prod" { include * autoLayout tb } }
            }"#,
        ),
        (
            "structurizr_14_forward_references",
            r#"workspace {
              model {
                a -> b "Calls before declaration" "gRPC"
                b -> c "Persists" "SQL"
                a = person "Caller"
                b = softwareSystem "Worker"
                c = softwareSystem "Archive"
              }
            }"#,
        ),
        (
            "structurizr_15_exclude_filter",
            r#"workspace {
              model {
                u = person "Admin"
                sys = softwareSystem "Portal" {
                  web = container "Admin UI"
                  api = container "Admin API"
                  legacy = container "Deprecated SOAP"
                }
                u -> web "Uses"
                web -> api "Calls"
                api -> legacy "Migrating"
              }
              views {
                container sys {
                  include *
                  exclude sys.legacy
                  autoLayout lr
                }
              }
            }"#,
        ),
        (
            "structurizr_16_styles_and_urls",
            r##"workspace {
              model {
                u = person "Analyst" {
                  url "https://example.com/analyst"
                }
                bi = softwareSystem "BI Suite" {
                  description "Self-service analytics"
                  tags "Analytics"
                }
                u -> bi "Explores dashboards"
              }
              views {
                systemContext bi { include * autoLayout tb }
                styles {
                  element "Analytics" {
                    background #0f766e
                    color #ffffff
                    stroke #115e59
                    strokeWidth 2
                  }
                  relationship "Relationship" {
                    color #475569
                    dashed true
                  }
                }
              }
            }"##,
        ),
        (
            "structurizr_17_nested_groups_inside_system",
            r#"workspace {
              model {
                u = person "Operator"
                plat = softwareSystem "Observability" {
                  group "Ingestion" {
                    otel = container "OTel Collector" "Traces & metrics" "Go"
                  }
                  group "Storage & Query" {
                    tempo = container "Trace Store" "Tempo" "Go"
                    graf = container "Dashboards" "Grafana" "TypeScript"
                  }
                  otel -> tempo "Exports spans" "OTLP"
                  graf -> tempo "Queries traces" "HTTP"
                }
                u -> graf "Investigates incidents"
              }
              views { container plat { include * autoLayout lr } }
            }"#,
        ),
        (
            "structurizr_18_hyphenated_identifiers",
            r#"workspace {
              model {
                end-user = person "End User"
                web-portal = softwareSystem "Web Portal" {
                  next-app = container "Next.js App"
                  auth-api = container "Auth API"
                  next-app->auth-api "Authenticates" "OIDC"
                }
                end-user->web-portal.next-app "Visits"
              }
            }"#,
        ),
        (
            "structurizr_19_single_arg_deployment_view",
            r#"workspace {
              model {
                s = softwareSystem "Svc" {
                  api = container "API" "Rust"
                }
                staging = deploymentEnvironment "Staging" {
                  deploymentNode "VM" "" "Ubuntu 24.04" {
                    containerInstance s.api
                  }
                }
              }
              views {
                deployment "Staging" { include * autoLayout tb }
              }
            }"#,
        ),
        (
            "structurizr_20_comments_and_multiview_default",
            r#"// Workspace comment
            workspace "MultiView" {
              /* block
                 comment */
              model {
                # hash comment
                u = person "User"
                s = softwareSystem "Core" {
                  c1 = container "Worker"
                }
                u -> c1 "Triggers"
              }
              views {
                systemContext s { include * }
                container s {
                  default
                  include *
                  autoLayout lr
                }
              }
            }"#,
        ),
        // ── 21..40: Mermaid C4 ──
        (
            "mermaid_01_context",
            "C4Context\n  title Internet Banking Context\n  Person(c, \"Customer\", \"Bank customer\")\n  System(ib, \"Internet Banking\", \"Allows account access\")\n  System_Ext(mf, \"Mainframe\", \"Core banking\")\n  Rel(c, ib, \"Uses\", \"HTTPS\")\n  Rel(ib, mf, \"Reads\", \"XML\")",
        ),
        (
            "mermaid_02_container_kwargs",
            "C4Container\n  Person(u, \"User\", $descr=\"Shopper\")\n  System_Boundary(sys, \"Store\") {\n    Container(web, \"Web\", $techn=\"React\", $descr=\"UI\")\n    ContainerDb(db, \"DB\", $techn=\"Postgres\", $descr=\"Orders\")\n  }\n  Rel(u, web, \"Uses\", $techn=\"HTTPS\")\n  Rel(web, db, \"Queries\", $techn=\"SQL\")",
        ),
        (
            "mermaid_03_component",
            "C4Component\n  Container(gw, \"Gateway\", \"Envoy\")\n  Container_Boundary(svc, \"Catalog Service\") {\n    Component(ctrl, \"HTTP Controller\", \"Axum\")\n    Component(cache, \"Cache Layer\", \"Moka\")\n    ComponentDb(pg, \"Store\", \"SQLx\")\n  }\n  Rel(gw, ctrl, \"Forwards\", \"HTTP\")\n  Rel(ctrl, cache, \"Checks\")\n  Rel(cache, pg, \"Fills on miss\", \"SQL\")",
        ),
        (
            "mermaid_04_dynamic",
            "C4Dynamic\n  title Sign-In Sequence\n  Person(u, \"User\")\n  Container(spa, \"SPA\", \"React\")\n  Container(api, \"Auth API\", \"Rust\")\n  ContainerDb(db, \"Users DB\", \"PostgreSQL\")\n  Rel(u, spa, \"Enters password\")\n  Rel(spa, api, \"POST /login\", \"JSON\")\n  Rel(api, db, \"Checks hash\", \"SQL\")\n  Rel_Back(spa, api, \"Issues cookie\")",
        ),
        (
            "mermaid_05_deployment",
            "C4Deployment\n  Deployment_Node(edge, \"CDN\", \"Cloudflare\") {\n    Container(assets, \"Static Assets\", \"HTML/JS\")\n  }\n  Deployment_Node(vpc, \"AWS VPC\", \"eu-west-1\") {\n    Deployment_Node(ecs, \"ECS Fargate\", \"Docker\") {\n      Container(api, \"API Task\", \"Go\")\n    }\n    ContainerDb(rds, \"Aurora\", \"PostgreSQL\")\n  }\n  Rel(assets, api, \"Calls\", \"HTTPS\")\n  Rel(api, rds, \"Connects\", \"TLS\")",
        ),
        (
            "mermaid_06_enterprise_and_system_boundaries",
            "C4Context\n  Enterprise_Boundary(corp, \"Global Corp\") {\n    Person(staff, \"Support Staff\")\n    System_Boundary(crm_b, \"CRM Domain\") {\n      System(crm, \"CRM\", \"Customer tickets\")\n      SystemQueue(q, \"Ticket Queue\", \"SQS\")\n    }\n  }\n  System_Ext(mail, \"SendGrid\", \"Email delivery\")\n  Rel(staff, crm, \"Manages tickets\")\n  Rel(crm, q, \"Enqueues\")\n  Rel(q, mail, \"Sends notifications\", \"REST\")",
        ),
        (
            "mermaid_07_directional_rels",
            "C4Container\n  Person(u, \"Admin\")\n  Container(ui, \"Dashboard\", \"Vue\")\n  Container(api, \"Control Plane\", \"Go\")\n  ContainerDb(db, \"State\", \"etcd\")\n  Container_Ext(prom, \"Prometheus\", \"Metrics\")\n  Rel_D(u, ui, \"Opens\")\n  Rel_R(ui, api, \"Mutates\")\n  Rel_D(api, db, \"Persists\")\n  Rel_U(api, prom, \"Scraped by\")",
        ),
        (
            "mermaid_08_birel_and_update_styles",
            "C4Context\n  Person(a, \"Service A\")\n  System(b, \"Broker\")\n  System_Ext(c, \"Partner\")\n  BiRel(a, b, \"Streams\", \"gRPC\")\n  BiRel_R(b, c, \"Syncs\", \"Webhook\")\n  UpdateElementStyle(b, $bgColor=\"#0f766e\", $fontColor=\"#ffffff\")\n  UpdateRelStyle(a, b, $lineColor=\"#2563eb\", $textColor=\"#1e40af\")",
        ),
        (
            "mermaid_09_multiline_calls_and_comments",
            "%% C4 diagram generated by LLM\nC4Container\n  Person(\n    user,\n    \"Data Scientist\",\n    \"Trains ML models\"\n  )\n  Container(\n    nb,\n    \"Notebook Hub\",\n    \"Jupyter\",\n    \"Interactive Python environment\"\n  )\n  Rel(\n    user,\n    nb,\n    \"Runs experiments\",\n    \"HTTPS\"\n  )",
        ),
        (
            "mermaid_10_frontmatter_and_init",
            "---\ntitle: Observability Stack\n---\n%%{init: {'theme': 'neutral'}}%%\nC4Container\n  Container(app, \"Microservice\", \"Rust\")\n  Container(col, \"Collector\", \"OTel\")\n  ContainerDb(ts, \"Metrics\", \"VictoriaMetrics\")\n  Rel(app, col, \"Exports OTLP\", \"gRPC\")\n  Rel(col, ts, \"Remote writes\", \"HTTP\")",
        ),
        (
            "mermaid_11_generic_boundary_with_type",
            "C4Component\n  Boundary(mod, \"Checkout Module\", \"Bounded Context\") {\n    Component(cart, \"Cart\", \"Domain\")\n    Component(order, \"Order\", \"Domain\")\n    ComponentQueue(outbox, \"Outbox\", \"Transactional\")\n  }\n  Rel(cart, order, \"Converts\")\n  Rel(order, outbox, \"Appends event\")",
        ),
        (
            "mermaid_12_external_db_and_queue",
            "C4Container\n  Container(svc, \"Sync Worker\", \"Rust\")\n  SystemDb_Ext(s3, \"Partner S3\", \"Bulk exports\")\n  SystemQueue_Ext(sns, \"Partner SNS\", \"Webhook topic\")\n  Person_Ext(partner, \"Partner Ops\", \"External admin\")\n  Rel(svc, s3, \"Uploads CSV\", \"S3 API\")\n  Rel(sns, svc, \"Notifies\", \"HTTPS\")\n  Rel(partner, s3, \"Downloads\")",
        ),
        (
            "mermaid_13_next_line_brace_boundaries",
            "C4Container\n  System_Boundary(sb, \"Analytics\")\n  {\n    Container(etl, \"ETL\", \"Spark\")\n    ContainerDb(lake, \"Lakehouse\", \"Iceberg\")\n  }\n  Rel(etl, lake, \"Writes Parquet\")",
        ),
        (
            "mermaid_14_update_layout_config",
            "C4Context\n  UpdateLayoutConfig($c4ShapeInRow=\"2\", $c4BoundaryInRow=\"1\")\n  Person(u1, \"Buyer\")\n  Person(u2, \"Seller\")\n  System(m, \"Marketplace\")\n  System_Ext(pay, \"Escrow\")\n  Rel(u1, m, \"Buys\")\n  Rel(u2, m, \"Lists\")\n  Rel(m, pay, \"Settles\")",
        ),
        (
            "mermaid_15_rel_index_and_legend",
            "C4Dynamic\n  Container(gw, \"Gateway\", \"Nginx\")\n  Container(auth, \"Auth\", \"Keycloak\")\n  Container(api, \"Orders\", \"Java\")\n  Rel_Index(1, gw, auth, \"Introspect token\")\n  Rel_Index(2, gw, api, \"Forward request\")\n  SHOW_LEGEND()",
        ),
        (
            "mermaid_16_semicolon_and_inline_styles",
            "C4Context; Person(u, \"User\"); System(s, \"App\"); Rel(u, s, \"Uses\"); UpdateElementStyle(s, $borderColor=\"#dc2626\")",
        ),
        (
            "mermaid_17_node_l_node_r_deployment",
            "C4Deployment\n  Node_L(client, \"Mobile Device\", \"iOS\") {\n    Container(ios, \"iOS App\", \"Swift\")\n  }\n  Node_R(cloud, \"Azure\", \"West US\") {\n    Container(api, \"Backend\", \".NET\")\n  }\n  Rel(ios, api, \"Calls\", \"HTTPS\")",
        ),
        (
            "mermaid_18_cjk_labels",
            "C4Container\n  Person(user, \"终端用户\", \"通过网页访问平台\")\n  System_Boundary(sys, \"订单中心\") {\n    Container(api, \"交易网关\", \"Rust / Axum\", \"处理高并发下单请求\")\n    ContainerDb(db, \"订单数据库\", \"PostgreSQL\", \"持久化交易流水\")\n  }\n  Rel(user, api, \"发起下单\", \"HTTPS\")\n  Rel(api, db, \"读写订单\", \"SQL\")",
        ),
        (
            "mermaid_19_acc_metadata_and_links",
            "C4Context\n  accTitle: Core Context\n  accDescr: High-level system map\n  Person(u, \"User\", \"Browser\", $link=\"https://example.com\")\n  System(s, \"Portal\", \"Web app\")\n  Rel(u, s, \"Uses\")",
        ),
        (
            "mermaid_20_empty_boundary_and_forward_rel",
            "C4Container\n  Rel(u, api, \"Requests\")\n  Person(u, \"Caller\")\n  System_Boundary(future, \"Future Module\") {}\n  Container(api, \"Core API\", \"Rust\")\n  Rel(api, future, \"Planned integration\")",
        ),
        // ── 41..60: PlantUML C4 stdlib ──
        (
            "plantuml_01_context",
            "@startuml\n!include <C4/C4_Context>\nPerson(u, \"Customer\", \"Buys goods\")\nSystem(s, \"Web Store\", \"Handles catalog and checkout\")\nSystem_Ext(ship, \"Shipping API\", \"UPS / FedEx\")\nRel(u, s, \"Orders\", \"HTTPS\")\nRel(s, ship, \"Books pickup\", \"REST\")\n@enduml",
        ),
        (
            "plantuml_02_container_puml_ext",
            "@startuml\n!include <C4/C4_Container.puml>\nLAYOUT_WITH_LEGEND()\nPerson(u, \"User\")\nSystem_Boundary(b, \"SaaS\") {\n  Container(web, \"Web\", \"Svelte\")\n  Container(api, \"API\", \"Rust\")\n  ContainerDb(db, \"DB\", \"Postgres\")\n}\nRel(u, web, \"Uses\")\nRel(web, api, \"Calls\", \"JSON\")\nRel(api, db, \"Reads\", \"SQL\")\n@enduml",
        ),
        (
            "plantuml_03_component",
            "@startuml\n!include <C4/C4_Component>\nContainer(api, \"Gateway\", \"Kong\")\nContainer_Boundary(ord, \"Order Service\") {\n  Component(h, \"Handler\", \"Axum\")\n  Component(val, \"Validator\", \"Serde\")\n  Component(repo, \"Repo\", \"SQLx\")\n}\nRel(api, h, \"Routes\")\nRel(h, val, \"Validates\")\nRel(h, repo, \"Persists\")\n@enduml",
        ),
        (
            "plantuml_04_dynamic_increment",
            "@startuml\n!include <C4/C4_Dynamic>\nPerson(u, \"User\")\nContainer(fe, \"Frontend\", \"TS\")\nContainer(be, \"Backend\", \"Go\")\nRel(u, fe, \"Clicks Pay\")\nRel(fe, be, \"POST /pay\")\nSetIndex(10)\nRel(be, fe, \"200 OK\")\n@enduml",
        ),
        (
            "plantuml_05_deployment",
            "@startuml\n!include <C4/C4_Deployment>\nDeployment_Node(pc, \"Workstation\", \"macOS\") {\n  Container(cli, \"CLI\", \"Rust\")\n}\nDeployment_Node(srv, \"Cloud\", \"Linux\") {\n  Container(api, \"API\", \"Rust\")\n}\nRel(cli, api, \"Syncs\", \"HTTPS\")\n@enduml",
        ),
        (
            "plantuml_06_tags_and_styles",
            "@startuml\n!include <C4/C4_Container>\nAddElementTag(\"critical\", $bgColor=\"#991b1b\", $fontColor=\"#ffffff\", $borderColor=\"#7f1d1d\", $shadowing=\"true\")\nAddRelTag(\"async\", $textColor=\"#0369a1\", $lineColor=\"#0284c7\", $lineStyle=\"dashed\")\nContainer(a, \"Ingest\", \"Go\")\nContainer(b, \"Risk Engine\", \"Rust\", $tags=\"critical\")\nRel(a, b, \"Publishes\", \"Kafka\", $tags=\"async\")\n@enduml",
        ),
        (
            "plantuml_07_layout_left_right_and_neighbor",
            "@startuml\n!include <C4/C4_Context>\nLAYOUT_LEFT_RIGHT()\nPerson(a, \"Alice\")\nSystem(b, \"Service B\")\nSystem(c, \"Service C\")\nRel(a, b, \"Calls\")\nRel_Neighbor(b, c, \"Notifies\")\n@enduml",
        ),
        (
            "plantuml_08_lay_hints",
            "@startuml\n!include <C4/C4_Container>\nContainer(a, \"A\", \"Go\")\nContainer(b, \"B\", \"Go\")\nContainer(c, \"C\", \"Go\")\nLay_R(a, b)\nLay_D(b, c)\nRel(a, c, \"Calls\")\n@enduml",
        ),
        (
            "plantuml_09_comments_and_multiline_title",
            "@startuml\n' Leading comment\n/' Multi-line\n   comment '/\n!include <C4/C4_Context>\ntitle\n  Healthcare Platform\nend title\nPerson(doc, \"Doctor\")\nSystem(ehr, \"EHR\", \"Patient's chart\")\nRel(doc, ehr, \"Updates\")\n@enduml",
        ),
        (
            "plantuml_10_skinparam_and_hide_stereotype",
            "@startuml\n!include <C4/C4_Container>\nskinparam wrapWidth 200\nskinparam maxMessageSize 150\nHIDE_STEREOTYPE()\nContainer(web, \"Web\", \"React\")\nContainer(api, \"API\", \"Rust\")\nRel(web, api, \"Calls\", \"HTTPS\")\n@enduml",
        ),
        (
            "plantuml_11_enterprise_nested_boundaries",
            "@startuml\n!include <C4/C4_Container>\nEnterprise_Boundary(ent, \"Bank\") {\n  System_Boundary(sys, \"Digital\") {\n    Container(app, \"Mobile App\", \"Kotlin\")\n    Container(api, \"BFF\", \"GraphQL\")\n  }\n}\nRel(app, api, \"Queries\", \"HTTPS\")\n@enduml",
        ),
        (
            "plantuml_12_rel_back_and_birel",
            "@startuml\n!include <C4/C4_Context>\nPerson(user, \"User\")\nSystem(api, \"Stream API\")\nBiRel(user, api, \"WebSocket\")\nRel_Back(user, api, \"Pushes updates\")\n@enduml",
        ),
        (
            "plantuml_13_add_boundary_tag",
            "@startuml\n!include <C4/C4_Container>\nAddBoundaryTag(\"pci\", $bgColor=\"#fef2f2\", $borderColor=\"#ef4444\")\nBoundary(pci, \"PCI Zone\", \"Isolated VPC\", $tags=\"pci\") {\n  Container(vault, \"Token Vault\", \"Rust\")\n}\nPerson(op, \"Operator\")\nRel(op, vault, \"Audits\")\n@enduml",
        ),
        (
            "plantuml_14_multiline_macro_and_kwargs",
            "@startuml\n!include <C4/C4_Container>\nContainer(\n  worker,\n  \"Media Transcoder\",\n  $techn=\"FFmpeg / Rust\",\n  $descr=\"Transcodes uploaded videos to HLS\"\n)\nContainerQueue(q, \"Jobs\", \"RabbitMQ\")\nRel(q, worker, \"Dispatches\", \"AMQP\")\n@enduml",
        ),
        (
            "plantuml_15_include_many_and_c4_base",
            "@startuml\n!include_once <C4/C4>\n!include_many <C4/C4_Container>\nPerson(u, \"Dev\")\nContainer(c, \"CLI\", \"Rust\")\nRel(u, c, \"Runs\")\n@enduml",
        ),
        (
            "plantuml_16_properties_and_portrait",
            "@startuml\n!include <C4/C4_Context>\nSHOW_PERSON_PORTRAIT()\nWITHOUT_PROPERTY_HEADER()\nAddProperty(\"SLA\", \"99.99%\")\nPerson(u, \"Customer\")\nSystem(s, \"Checkout\")\nRel(u, s, \"Pays\")\n@enduml",
        ),
        (
            "plantuml_17_diagram_id_on_startuml",
            "@startuml payment_flow\n!include <C4/C4_Context>\nPerson(u, \"User\")\nSystem(p, \"Pay\")\nRel(u, p, \"Pays\")\n@enduml",
        ),
        (
            "plantuml_18_bare_directives_no_parens",
            "@startuml\n!include <C4/C4_Context>\nLAYOUT_TOP_DOWN\nSHOW_LEGEND\nPerson(u, \"User\")\nSystem(s, \"App\")\nRel(u, s, \"Uses\")\n@enduml",
        ),
        (
            "plantuml_19_update_element_by_stereotype",
            "@startuml\n!include <C4/C4_Context>\nUpdateElementStyle(\"person\", $bgColor=\"#1e3a8a\", $fontColor=\"#ffffff\")\nPerson(u, \"User\")\nSystem(s, \"Core\")\nRel(u, s, \"Calls\")\n@enduml",
        ),
        (
            "plantuml_20_leaf_deployment_nodes",
            "@startuml\n!include <C4/C4_Deployment>\nDeployment_Node(edge, \"Edge PoP\", \"Cloudflare\")\nDeployment_Node(origin, \"Origin\", \"Bare Metal\")\nRel(edge, origin, \"Proxies\", \"mTLS\")\n@enduml",
        ),
    ];

    assert!(fixtures.len() >= 50, "expected >= 50 fixtures");
    let mut passed = 0usize;
    let mut failures = Vec::new();
    for (name, src) in fixtures {
        match c4_validate(src).and_then(|_| c4_to_svg(src)) {
            Ok(svg) => {
                assert_valid_svg(&svg);
                passed += 1;
            }
            Err(err) => {
                failures.push(format!("{name}: {err}"));
            }
        }
    }
    let rate = passed as f32 / fixtures.len() as f32;
    assert!(
        rate >= 0.95,
        "LLM C4 corpus pass rate {passed}/{} ({:.1}%) < 95%; failures: {failures:#?}",
        fixtures.len(),
        rate * 100.0
    );
}

#[test]
fn negative_out_of_subset_and_unsafe_include_errors() {
    let cases: &[(&str, &str, &str, Option<usize>)] = &[
        ("empty_source", "   \n  ", "syntax_error", None),
        (
            "plantuml_local_include",
            "@startuml\n!include ./secrets.puml\nPerson(u, \"User\")\n@enduml",
            "unsafe_include",
            Some(2),
        ),
        (
            "plantuml_url_include",
            "@startuml\n!include https://raw.githubusercontent.com/plantuml-stdlib/C4-PlantUML/master/C4_Container.puml\nPerson(u, \"User\")\n@enduml",
            "unsafe_include",
            Some(2),
        ),
        (
            "plantuml_non_c4_stdlib",
            "@startuml\n!include <awslib/AWSCommon>\nPerson(u, \"User\")\n@enduml",
            "unsafe_include",
            Some(2),
        ),
        (
            "plantuml_preprocessor_define",
            "@startuml\n!include <C4/C4_Context>\n!define MY_MACRO 1\nPerson(u, \"User\")\n@enduml",
            "unsupported_preprocessor",
            Some(3),
        ),
        (
            "plantuml_missing_enduml",
            "@startuml\n!include <C4/C4_Context>\nPerson(u, \"User\")",
            "syntax_error",
            Some(3),
        ),
        (
            "structurizr_unsafe_include",
            "workspace {\n  !include ./other.dsl\n  model {\n    u = person \"User\"\n  }\n}",
            "unsafe_include",
            Some(2),
        ),
        (
            "structurizr_extends",
            "workspace extends https://example.com/base.dsl {\n  model {\n    u = person \"User\"\n  }\n}",
            "unsafe_include",
            Some(1),
        ),
        (
            "structurizr_plugin",
            "workspace {\n  !plugin com.example.CustomPlugin\n  model {\n    u = person \"User\"\n  }\n}",
            "unsupported_syntax",
            Some(2),
        ),
        (
            "structurizr_unknown_target",
            "workspace {\n  model {\n    u = person \"User\"\n    u -> missing_sys \"Calls\"\n  }\n}",
            "unknown_element",
            Some(4),
        ),
        (
            "mermaid_unclosed_boundary",
            "C4Container\nSystem_Boundary(b1, \"App\") {\n  Container(api, \"API\", \"Rust\")\n",
            "unbalanced_brace",
            Some(3),
        ),
        (
            "mermaid_duplicate_id",
            "C4Context\nPerson(u, \"User 1\")\nSystem(u, \"Collision\")\n",
            "duplicate_id",
            Some(3),
        ),
        (
            "mermaid_unknown_rel_endpoint",
            "C4Context\nPerson(u, \"User\")\nRel(u, ghost, \"Uses\")\n",
            "unknown_element",
            Some(3),
        ),
    ];

    for (name, src, expected_code, expected_line) in cases {
        let err = c4_validate(src).unwrap_err();
        match &err {
            Error::Diagram {
                language,
                line,
                code,
                message,
                suggestion,
            } => {
                assert_eq!(*language, "c4", "{name}: wrong language");
                assert_eq!(*code, *expected_code, "{name}: wrong error code ({err})");
                assert_eq!(*line, *expected_line, "{name}: wrong line ({err})");
                assert!(!message.trim().is_empty(), "{name}: empty message");
                assert!(suggestion.is_some(), "{name}: missing suggestion ({err})");
            }
            other => panic!("{name}: expected Error::Diagram, got {other:?}"),
        }
        assert!(c4_to_svg(src).is_err(), "{name}: render should also fail");
    }
}
