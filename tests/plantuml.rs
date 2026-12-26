#![cfg(feature = "plantuml")]
mod common;

use charts_rs::{
    Chart, Color, DiagramLanguage, DiagramRenderOptions, DiagramSeverity, Error, PlantUmlChart,
    RenderLimits, SketchConfig, THEME_ANT, THEME_CHALK, THEME_DARK, THEME_GRAFANA, THEME_LIGHT,
    THEME_SHADCN, THEME_SHINE, THEME_VINTAGE, THEME_WALDEN, THEME_WESTEROS, diagram_to_svg,
    diagram_to_svg_with_theme, list_diagram_languages, plantuml_to_svg, plantuml_to_svg_with_theme,
    plantuml_validate, plantuml_validate_with_warnings, render_diagram, render_diagram_with_limits,
    validate_diagram,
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
fn supports_all_10_builtin_themes_deterministically() {
    let src = r#"
@startuml
title Theme Matrix Sequence
actor User
participant "API Gateway" as API
database "Primary DB" as DB
User -> API : POST /orders
activate API
API -> DB : INSERT order
DB --> API : row_id
deactivate API
API --> User : 201 Created
@enduml
"#;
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
    let mut distinct_svgs = std::collections::HashSet::new();
    for theme in themes {
        let svg1 = plantuml_to_svg_with_theme(src, theme).unwrap();
        let svg2 = plantuml_to_svg_with_theme(src, theme).unwrap();
        assert_valid_svg(&svg1);
        assert_eq!(svg1, svg2, "output for theme {theme} must be deterministic");
        assert!(svg1.contains("Theme Matrix Sequence"));
        assert!(svg1.contains("API Gateway"));
        distinct_svgs.insert(svg1);
    }
    assert!(
        distinct_svgs.len() >= 8,
        "themes should produce visually distinct SVGs"
    );
}

#[test]
fn builder_json_chart_trait_and_diagram_lang_api() {
    let src = "@startuml\nAlice -> Bob : Hello\nBob --> Alice : Hi\n@enduml";
    plantuml_validate(src).unwrap();
    let svg = plantuml_to_svg(src).unwrap();
    assert_valid_svg(&svg);
    assert!(svg.contains("Alice") && svg.contains("Bob"));

    // JSON creation & Chart trait
    let json = r#"{
        "theme": "dark",
        "width": 520,
        "height": 340,
        "compact": true,
        "title_text": "JSON Title",
        "source": "@startuml\n[*] --> Ready\nReady --> Done : finish\nDone --> [*]\n@enduml"
    }"#;
    let chart = PlantUmlChart::from_json(json).unwrap();
    assert!(!chart.allow_links);
    let dyn_chart: &dyn Chart = &chart;
    let json_svg = dyn_chart.svg().unwrap();
    assert_valid_svg(&json_svg);
    assert!(json_svg.contains("JSON Title"));
    assert!(json_svg.contains("Ready"));

    // Unified diagram_lang entrypoints
    let langs = list_diagram_languages();
    let puml_info = langs
        .iter()
        .find(|l| l.language == DiagramLanguage::PlantUml)
        .expect("PlantUml should be listed when plantuml feature is enabled");
    assert_eq!(puml_info.slug, "plantuml");
    assert!(puml_info.aliases.contains(&"puml"));

    let val = validate_diagram(DiagramLanguage::PlantUml, puml_info.minimal_example);
    assert!(val.valid, "{:?}", val.issues);

    let dl_svg = diagram_to_svg(DiagramLanguage::PlantUml, src).unwrap();
    assert_eq!(dl_svg, svg);

    let themed = diagram_to_svg_with_theme(DiagramLanguage::PlantUml, src, THEME_SHADCN).unwrap();
    assert_valid_svg(&themed);

    let mut opts = DiagramRenderOptions::default();
    opts.theme = Some(THEME_DARK.to_string());
    opts.background_color = Some(Color::from("#0f172a"));
    opts.font_family = Some("sans-serif".to_string());
    opts.sketch = Some(SketchConfig::default());
    opts.compact = true;
    opts.width = Some(480.0);
    opts.height = Some(300.0);
    let custom_svg = render_diagram(DiagramLanguage::PlantUml, src, &opts).unwrap();
    assert_valid_svg(&custom_svg);
    assert!(custom_svg.to_ascii_lowercase().contains("#0f172a"));

    // Enforce source limit
    let mut limits = RenderLimits::default();
    limits.max_diagram_source = 16;
    let limit_err = render_diagram_with_limits(
        DiagramLanguage::PlantUml,
        src,
        &DiagramRenderOptions::default(),
        &limits,
    )
    .unwrap_err();
    assert_eq!(limit_err.code(), "limit_exceeded");
}

#[test]
fn skinparam_allowlist_honored_and_non_allowlisted_emit_warnings() {
    let allowlisted_src = r#"
@startuml
skinparam backgroundColor #1E293B
skinparam handwritten true
skinparam defaultFontName sans-serif
skinparam defaultFontSize 15
skinparam titleFontSize 22
left to right direction
title Allowlisted Skinparam
class Client {
  +send()
}
class Server {
  +handle()
}
Client --> Server : calls
@enduml
"#;
    let val_ok = plantuml_validate_with_warnings(allowlisted_src);
    assert!(val_ok.valid);
    assert!(
        val_ok.issues.is_empty(),
        "allowlisted skinparams should not emit warnings: {:?}",
        val_ok.issues
    );
    let svg_sketch = plantuml_to_svg(allowlisted_src).unwrap();
    assert_valid_svg(&svg_sketch);
    assert!(svg_sketch.to_ascii_lowercase().contains("#1e293b"));
    assert!(svg_sketch.contains("sans-serif"));

    // Monochrome allowlisted skinparam converts background and palette to grayscale
    // without emitting warnings.
    let mono_src = r#"
@startuml
skinparam monochrome true
skinparam backgroundColor #1E293B
Alice -> Bob : Gray
@enduml
"#;
    let mono_val = plantuml_validate_with_warnings(mono_src);
    assert!(mono_val.valid);
    assert!(mono_val.issues.is_empty());
    let mono_svg = plantuml_to_svg(mono_src).unwrap();
    assert_valid_svg(&mono_svg);
    assert!(!mono_svg.to_ascii_lowercase().contains("#1e293b"));

    // Non-allowlisted single-line and block skinparam directives MUST warn,
    // keep `valid: true`, and still render cleanly.
    let warned_src = r#"
@startuml
skinparam shadowing false
skinparam classAttributeIconSize 0
skinparam sequence {
  ArrowColor #2563EB
  ActorBorderColor #1D4ED8
  LifeLineBorderColor #94A3B8
}
Alice -> Bob : Ping
Bob --> Alice : Pong
@enduml
"#;
    let p_val = plantuml_validate_with_warnings(warned_src);
    assert!(p_val.valid);
    assert!(
        p_val.issues.len() >= 5,
        "expected structured warnings for ignored skinparam keys, got {:?}",
        p_val.issues
    );
    for issue in &p_val.issues {
        assert_eq!(issue.severity, DiagramSeverity::Warning);
        assert_eq!(issue.code, "ignored_skinparam");
        assert!(issue.line.is_some());
        assert!(issue.suggestion.is_some());
    }

    let dl_val = validate_diagram(DiagramLanguage::PlantUml, warned_src);
    assert!(dl_val.valid);
    assert_eq!(dl_val.issues.len(), p_val.issues.len());
    assert!(plantuml_to_svg(warned_src).is_ok());
}

#[test]
fn rejects_unsafe_includes_c4_stdlib_and_general_preprocessor() {
    let unsafe_includes = [
        "@startuml\n!include secret.puml\nAlice -> Bob\n@enduml",
        "@startuml\n!include /etc/passwd\nAlice -> Bob\n@enduml",
        "@startuml\n!include ../common/styles.iuml\nAlice -> Bob\n@enduml",
        "@startuml\n!include_once \"./local.puml\"\nAlice -> Bob\n@enduml",
        "@startuml\n!include https://evil.example.com/payload.puml\nAlice -> Bob\n@enduml",
        "@startuml\n!include http://127.0.0.1:8080/internal.puml\nAlice -> Bob\n@enduml",
        "!include file:///etc/hosts\n@startuml\nAlice -> Bob\n@enduml",
        "@startuml\n!includesub other.puml!0\nAlice -> Bob\n@enduml",
    ];
    for src in unsafe_includes {
        let err = plantuml_to_svg(src).unwrap_err();
        match err {
            Error::Diagram {
                language,
                line,
                code,
                suggestion,
                ..
            } => {
                assert_eq!(language, "plantuml", "src={src}");
                assert_eq!(code, "unsafe_include", "src={src}");
                assert!(line.is_some(), "src={src}");
                assert!(suggestion.is_some(), "src={src}");
            }
            other => panic!("expected Error::Diagram, got {other:?}"),
        }
    }

    #[cfg(not(feature = "c4"))]
    {
        let c4_includes = [
            "@startuml\n!include <C4/C4_Context>\nPerson(u, \"User\")\n@enduml",
            "@startuml\n!include <C4/C4_Container>\nContainer(a, \"API\", \"Rust\")\n@enduml",
            "@startuml\n!include <C4/C4_Component>\nComponent(c, \"Auth\", \"Mod\")\n@enduml",
            "@startuml\n!include <C4/C4_Dynamic>\n@enduml",
            "@startuml\n!include <C4/C4_Deployment>\n@enduml",
        ];
        for src in c4_includes {
            let err = plantuml_to_svg(src).unwrap_err();
            match err {
                Error::Diagram {
                    language,
                    line,
                    code,
                    message,
                    suggestion,
                } => {
                    assert_eq!(language, "plantuml");
                    assert_eq!(code, "feature_disabled");
                    assert!(line.is_some());
                    assert!(message.contains("c4"));
                    assert!(
                        suggestion
                            .as_deref()
                            .is_some_and(|s| s.contains("c4") || s.contains("C4"))
                    );
                }
                other => panic!("expected feature_disabled Error::Diagram, got {other:?}"),
            }
        }
    }

    let preproc = [
        "@startuml\n!define FOO bar\nAlice -> Bob\n@enduml",
        "@startuml\n!procedure $msg($a, $b)\n$a -> $b\n!endprocedure\n@enduml",
        "@startuml\n!function $id($x)\n!return $x\n!endfunction\n@enduml",
        "@startuml\n!if %true()\nAlice -> Bob\n!endif\n@enduml",
        "@startuml\n!foreach $item in [1,2]\nAlice -> Bob\n!endfor\n@enduml",
        "@startuml\n!theme cerulean\nAlice -> Bob\n@enduml",
        "@startuml\n!pragma layout smetana\nAlice -> Bob\n@enduml",
    ];
    for src in preproc {
        let err = plantuml_to_svg(src).unwrap_err();
        assert_eq!(err.code(), "unsupported_preprocessor", "src={src}");
        assert!(matches!(
            err,
            Error::Diagram {
                language: "plantuml",
                ..
            }
        ));
    }
}

#[test]
fn rejects_out_of_subset_diagram_types_with_actionable_suggestions() {
    let legacy_cases = [
        "@startuml\n(*) --> \"First Action\"\n\"First Action\" --> (*)\n@enduml",
        "@startuml\n(*) --> Init\nif \"ok?\" then\n  -->[true] Done\nelse\n  -->[false] Fail\nendif\n@enduml",
        "@startuml\n===B1===\n--> TaskA\n@enduml",
    ];
    for src in legacy_cases {
        let err = plantuml_to_svg(src).unwrap_err();
        match err {
            Error::Diagram {
                language,
                line,
                code,
                suggestion,
                ..
            } => {
                assert_eq!(language, "plantuml");
                assert_eq!(code, "legacy_activity_unsupported");
                assert!(line.is_some());
                assert!(
                    suggestion
                        .as_deref()
                        .is_some_and(|s| s.contains(":action;") || s.contains("if"))
                );
            }
            other => panic!("expected legacy_activity_unsupported, got {other:?}"),
        }
    }

    let timing_cases = [
        (
            "@startuml\nrobust \"Web User\" as WU\n@0\nWU is Idle\n@enduml",
            "WaveDrom",
        ),
        (
            "@startuml\nconcise \"Browser\" as B\n@0\nB is Waiting\n@enduml",
            "WaveDrom",
        ),
        (
            "@startuml\nclock \"Clk\" as C with period 1\n@enduml",
            "WaveDrom",
        ),
    ];
    for (src, expected_hint) in timing_cases {
        let err = plantuml_to_svg(src).unwrap_err();
        match err {
            Error::Diagram {
                language,
                code,
                suggestion,
                ..
            } => {
                assert_eq!(language, "plantuml");
                assert_eq!(code, "unsupported_syntax");
                assert!(
                    suggestion
                        .as_deref()
                        .is_some_and(|s| s.contains(expected_hint))
                );
            }
            other => panic!("expected unsupported_syntax, got {other:?}"),
        }
    }

    let rejected = [
        ("@startsalt\n{\n  Login | \"user\"\n}\n@endsalt", None),
        ("@startuml\nsalt\n{\n  [OK]\n}\n@enduml", None),
        (
            "@startditaa\n+---+\n| A |\n+---+\n@endditaa",
            Some("svgbob"),
        ),
        ("@startuml\nditaa\n+---+\n@enduml", Some("svgbob")),
        ("@startjson\n{\"a\": 1}\n@endjson", Some("convert_source")),
        ("@startyaml\nkey: val\n@endyaml", Some("convert_source")),
        (
            "@startuml\narchimate #Technology \"Server\" as S\n@enduml",
            None,
        ),
        (
            "@startuml\nnwdiag {\n  network dmz {\n    web;\n  }\n}\n@enduml",
            None,
        ),
        ("@startregex\n[a-z]+\n@endregex", None),
        ("@startebnf\nexpr = term;\n@endebnf", None),
    ];
    for (src, hint) in rejected {
        let err = plantuml_to_svg(src).unwrap_err();
        match err {
            Error::Diagram {
                language,
                code,
                suggestion,
                ..
            } => {
                assert_eq!(language, "plantuml", "src={src}");
                assert_eq!(code, "unsupported_syntax", "src={src}");
                assert!(suggestion.is_some(), "src={src}");
                if let Some(h) = hint {
                    assert!(
                        suggestion.as_deref().is_some_and(|s| s.contains(h)),
                        "expected `{h}` in suggestion {:?} for src={src}",
                        suggestion
                    );
                }
            }
            other => panic!("expected Error::Diagram, got {other:?}"),
        }
    }
}

#[test]
fn snapshot_core_diagrams() {
    let render = |json: &str| {
        let svg = PlantUmlChart::from_json(json).unwrap().svg().unwrap();
        assert_valid_svg(&svg);
        svg
    };
    common::assert_snapshot!(
        "plantuml_chart/sequence.svg",
        render(include_str!("../asset/plantuml_chart/sequence.json"))
    );
    common::assert_snapshot!(
        "plantuml_chart/class.svg",
        render(include_str!("../asset/plantuml_chart/class.json"))
    );
    common::assert_snapshot!(
        "plantuml_chart/activity.svg",
        render(include_str!("../asset/plantuml_chart/activity.json"))
    );
    common::assert_snapshot!(
        "plantuml_chart/state.svg",
        render(include_str!("../asset/plantuml_chart/state.json"))
    );
    common::assert_snapshot!(
        "plantuml_chart/component.svg",
        render(include_str!("../asset/plantuml_chart/component.json"))
    );
    common::assert_snapshot!(
        "plantuml_chart/mindmap.svg",
        render(include_str!("../asset/plantuml_chart/mindmap.json"))
    );
    common::assert_snapshot!(
        "plantuml_chart/gantt.svg",
        render(include_str!("../asset/plantuml_chart/gantt.json"))
    );
}

#[test]
fn llm_corpus_56_positive_fixtures_render_above_95_percent() {
    let fixtures: &[(&str, &str)] = &[
        // 1..10: Sequence diagrams
        (
            "seq_01_basic_rest",
            "@startuml\nClient -> Server : GET /health\nServer --> Client : 200 OK\n@enduml",
        ),
        (
            "seq_02_oauth_flow",
            "@startuml\nautonumber\nactor User\nparticipant \"Browser\" as B\nparticipant \"Auth Server\" as AS\nparticipant \"Resource API\" as API\nUser -> B : Click Sign In\nB -> AS : GET /authorize\nAS --> B : Login Prompt\nUser -> AS : Submit Credentials\nAS --> B : Auth Code\nB -> AS : POST /token\nAS --> B : Access Token\nB -> API : GET /profile (Bearer)\nAPI --> B : 200 Profile JSON\n@enduml",
        ),
        (
            "seq_03_saga_create_destroy",
            "@startuml\nparticipant Gateway\ncreate participant \"Temp Worker\" as W\nGateway -> W++ : process(job)\nW -> W : validate()\nreturn result\ndestroy W\n@enduml",
        ),
        (
            "seq_04_async_events_and_lost",
            "@startuml\nqueue Kafka\nparticipant Producer\nparticipant Consumer\nProducer ->> Kafka : publish(event)\nKafka -->> Consumer : deliver(event)\nConsumer ->x DeadLetter : drop invalid\n@enduml",
        ),
        (
            "seq_05_fragments_all",
            "@startuml\nAlice -> Bob : Connect\nalt Authenticated\n  loop Every 30s\n    Bob -> DB : Heartbeat\n  end\nelse Unauthenticated\n  opt Guest Allowed\n    Bob --> Alice : Limited Session\n  end\nend\npar Audit\n  Bob -> AuditLog : Write\nelse Metrics\n  Bob -> Metrics : Increment\nend\n@enduml",
        ),
        (
            "seq_06_dividers_delays_notes",
            "@startuml\nhide footbox\nparticipant A\nparticipant B\n== Initialization ==\nA -> B : Handshake\nnote right of B : Timeout = 5s\n... 500ms later ...\nA <-- B : Ack\nnote over A, B\n  Session established\n  safely\nend note\n@enduml",
        ),
        (
            "seq_07_participants_stereotypes_order",
            "@startuml\nboundary \"Web UI\" as ui order 1\ncontrol \"Router\" as rt order 2\nentity \"Order\" as ord order 3\ncollections \"Cache\" as ca order 4\ndatabase \"DB\" as db order 5\nui -> rt : request\nrt -> ord : load\nord -> ca : check\nca --> ord : miss\nord -> db : select\n@enduml",
        ),
        (
            "seq_08_gates_and_bidirectional",
            "@startuml\n[-> Gateway : Incoming Request\nGateway <-> AuthService : Verify Token\nGateway ->] : Forward\n@enduml",
        ),
        (
            "seq_09_break_critical_group",
            "@startuml\ncritical Transaction\n  App -> DB : BEGIN\n  break Error\n    App -> DB : ROLLBACK\n  end\n  group Commit Phase\n    App -> DB : COMMIT\n  end\nend\n@enduml",
        ),
        (
            "seq_10_colored_arrows_multiline_title",
            "@startuml\ntitle\n  Payment Processing\n  Sequence\nend title\nClient -[#2563EB]-> Gateway : Charge\nGateway -[#16A34A]>> Bank : Authorize\nBank --[#DC2626]>> Gateway : Decline\n@enduml",
        ),
        // 11..20: Class & Object diagrams
        (
            "cls_11_inheritance_and_interface",
            "@startuml\ninterface Serializable {\n  +serialize() : String\n}\nabstract class Shape {\n  #color: String\n  +{abstract} area() : float\n}\nclass Circle {\n  -radius: float\n  +area() : float\n}\nShape <|-- Circle\nSerializable <|.. Circle\n@enduml",
        ),
        (
            "cls_12_visibility_static_abstract",
            "@startuml\nclass Account {\n  +id: UUID\n  -balance: Decimal\n  #owner: String\n  ~auditFlag: bool\n  +{static} fromJson(s: String) : Account\n  +{abstract} fee() : Decimal\n}\n@enduml",
        ),
        (
            "cls_13_multiplicities_and_relations",
            "@startuml\nclass Customer\nclass Order\nclass OrderItem\nclass Product\nCustomer \"1\" --> \"0..*\" Order : places\nOrder \"1\" *-- \"1..*\" OrderItem : contains\nOrderItem \"0..*\" o-- \"1\" Product : references\n@enduml",
        ),
        (
            "cls_14_generics_and_packages",
            "@startuml\npackage Domain {\n  class Repository<T> {\n    +findById(id: String) : Option<T>\n    +saveAll(items: List<T>) : void\n  }\n  class UserRepo {\n    +findByEmail(email: String) : Option<User>\n  }\n  Repository <|-- UserRepo\n}\n@enduml",
        ),
        (
            "cls_15_object_diagram",
            "@startuml\nobject alice {\n  id = 101\n  role = \"admin\"\n}\nobject session1 {\n  token = \"xyz\"\n  active = true\n}\nalice --> session1 : owns\n@enduml",
        ),
        (
            "cls_16_enum_struct_annotation",
            "@startuml\nenum Status {\n  OPEN\n  CLOSED\n}\nstruct Point {\n  +x: f64\n  +y: f64\n}\nannotation Deprecated\nStatus .. Point\n@enduml",
        ),
        (
            "cls_17_directional_arrows_reversed",
            "@startuml\nclass Base\nclass SubA\nclass SubB\nSubA --|> Base\nSubB -up-|> Base\nPart --* Base\n@enduml",
        ),
        (
            "cls_18_inline_members_and_notes",
            "@startuml\nclass Logger\nLogger : +level: Level\nLogger : +log(msg: String)\nnote right of Logger : Thread-safe singleton\nnote \"Shared config\" as N1\nN1 .. Logger\n@enduml",
        ),
        (
            "cls_19_hide_modifiers_and_namespaces",
            "@startuml\nhide circle\nhide empty members\nnamespace Auth.Core {\n  class TokenService {\n    +issue()\n  }\n  class KeyStore\n  TokenService --> KeyStore\n}\n@enduml",
        ),
        (
            "cls_20_left_to_right_classes",
            "@startuml\nleft to right direction\nclass Controller\nclass Service\nclass Repository\nController --> Service : calls\nService ..> Repository : queries\n@enduml",
        ),
        // 21..29: Modern Activity diagrams
        (
            "act_21_simple_pipeline",
            "@startuml\nstart\n:Fetch Source;\n:Compile Rust;\n:Run Tests;\nstop\n@enduml",
        ),
        (
            "act_22_if_elseif_else",
            "@startuml\nstart\n:Read Request;\nif (Authorized?) then (yes)\n  if (Cache Hit?) then (yes)\n    :Return Cached;\n  elseif (Rate Limited?) then (yes)\n    :Return 429;\n  else (no)\n    :Query DB;\n  endif\nelse (no)\n  :Return 401;\nendif\nstop\n@enduml",
        ),
        (
            "act_23_while_loop",
            "@startuml\nstart\n:Open Cursor;\nwhile (Has Next Row?) is (yes)\n  :Process Row;\nendwhile (eof)\n:Close Cursor;\nstop\n@enduml",
        ),
        (
            "act_24_repeat_loop",
            "@startuml\nstart\nrepeat\n  :Send Heartbeat;\n  :Wait Interval;\nrepeat while (Connected?) is (yes) not (lost)\n:Reconnect;\nstop\n@enduml",
        ),
        (
            "act_25_fork_join_and_merge",
            "@startuml\nstart\nfork\n  :Lint Code;\nfork again\n  :Run Unit Tests;\nfork again\n  :Audit Deps;\nend fork\n:Publish Artifact;\nstop\n@enduml",
        ),
        (
            "act_26_swimlanes",
            "@startuml\n|User|\nstart\n:Click Checkout;\n|Backend|\n:Reserve Inventory;\n|Payment|\n:Charge Card;\n|User|\n:Show Receipt;\nstop\n@enduml",
        ),
        (
            "act_27_partitions_and_kill_detach",
            "@startuml\nstart\npartition Initialization {\n  :Load Config;\n  if (Config Valid?) then (no)\n    :Log Fatal;\n    kill\n  endif\n}\n:Serve Traffic;\ndetach\n@enduml",
        ),
        (
            "act_28_split_and_multiline_action",
            "@startuml\nstart\nsplit\n  :Multiline\n  Branch A;\nsplit again\n  #LightBlue:Branch B;\nend split\nstop\n@enduml",
        ),
        (
            "act_29_sdl_shapes_and_notes",
            "@startuml\nstart\n:Receive Input<\n:Transform Data;\n:Emit Event>\nnote right : Async dispatch\nstop\n@enduml",
        ),
        // 30..37: State diagrams
        (
            "state_30_basic_lifecycle",
            "@startuml\n[*] --> Draft\nDraft --> Review : submit\nReview --> Published : approve\nReview --> Draft : reject\nPublished --> [*]\n@enduml",
        ),
        (
            "state_31_aliases_and_descriptions",
            "@startuml\nstate \"Idle State\" as Idle\nstate \"Active Session\" as Active\nIdle : entry / clearBuffers\nActive : do / pollEvents\n[*] --> Idle\nIdle --> Active : connect\nActive --> Idle : timeout\n@enduml",
        ),
        (
            "state_32_composite_and_forward_ref",
            "@startuml\n[*] --> Boot\nBoot --> Running : ok\nstate Running {\n  [*] --> Listening\n  Listening --> Handling : accept\n  Handling --> Listening : done\n}\nRunning --> Shutdown : sigterm\nShutdown --> [*]\n@enduml",
        ),
        (
            "state_33_concurrent_regions",
            "@startuml\nstate Active {\n  [*] --> AudioOn\n  AudioOn --> AudioMuted : mute\n  --\n  [*] --> VideoOff\n  VideoOff --> VideoOn : startCam\n}\n[*] --> Active\n@enduml",
        ),
        (
            "state_34_choice_fork_join",
            "@startuml\nstate Fork1 <<fork>>\nstate Join1 <<join>>\nstate Dec <<choice>>\n[*] --> Fork1\nFork1 --> TaskA\nFork1 --> TaskB\nTaskA --> Join1\nTaskB --> Join1\nJoin1 --> Dec\nDec --> Success : valid\nDec --> Retry : invalid\n@enduml",
        ),
        (
            "state_35_notes_and_note_on_link",
            "@startuml\n[*] --> Waiting\nWaiting --> Processing : start\nnote on link : triggered by cron\nnote right of Processing : Max 3 workers\nProcessing --> [*]\n@enduml",
        ),
        (
            "state_36_nested_composite_lr",
            "@startuml\nleft to right direction\nhide empty description\nstate Outer {\n  state Inner {\n    [*] --> Step1\n    Step1 --> Step2\n  }\n}\n[*] --> Outer\nOuter --> [*]\n@enduml",
        ),
        (
            "state_37_history_and_dashed",
            "@startuml\n[*] --> Ready\nReady -[dashed]-> Paused : suspend\nPaused --> [H] : resume\n@enduml",
        ),
        // 38..46: Component / Deployment / UseCase diagrams
        (
            "comp_38_brackets",
            "@startuml\n[Frontend SPA] --> [API Gateway] : REST\n[API Gateway] --> [User Service]\n[API Gateway] --> [Billing Service]\n@enduml",
        ),
        (
            "comp_39_deployment_nodes",
            "@startuml\ncloud \"Public Cloud\" {\n  node \"Load Balancer\" as LB\n  node \"Web Tier\" {\n    component \"Nginx\" as nx\n    component \"App\" as app\n  }\n  database \"RDS\" as db\n}\nLB --> nx\nnx --> app\napp --> db\n@enduml",
        ),
        (
            "comp_40_usecase_actors",
            "@startuml\nleft to right direction\nactor Customer\nactor Admin\nrectangle \"E-Store\" {\n  usecase \"Browse Products\" as UC1\n  usecase \"Checkout\" as UC2\n  usecase \"Manage Catalog\" as UC3\n}\nCustomer --> UC1\nCustomer --> UC2\nAdmin --> UC3\n@enduml",
        ),
        (
            "comp_41_usecase_shorthand",
            "@startuml\n:Guest: --> (Sign Up)\n:Member: --> (Log In)\n(Log In) ..> (Verify 2FA) : <<include>>\n@enduml",
        ),
        (
            "comp_42_lollipop_interfaces",
            "@startuml\n() \"HTTP\" as HTTP\ninterface \"gRPC\" as gRPC\n[Client] --> HTTP\nHTTP - [Gateway]\n[Gateway] -(0- [Worker]\n[Worker] ..> gRPC\n@enduml",
        ),
        (
            "comp_43_deployment_artifacts",
            "@startuml\nfolder \"Config\" {\n  file \"app.toml\" as cfg\n}\nartifact \"server.bin\" as bin\nstorage \"S3 Bucket\" as s3\nqueue \"SQS\" as q\ncard \"Worker\" as w\nbin ..> cfg : reads\nbin --> q : pushes\nq --> w : triggers\nw --> s3 : archives\n@enduml",
        ),
        (
            "comp_44_container_edges_and_notes",
            "@startuml\npackage \"Core Platform\" as core {\n  [Scheduler] --> [Executor]\n}\n[CLI] --> core : submits\nnote right of [CLI] : Local binary\n@enduml",
        ),
        (
            "comp_45_directional_and_hidden",
            "@startuml\n[A] -right-> [B]\n[B] -down-> [C]\n[A] -[hidden]-> [C]\n@enduml",
        ),
        (
            "comp_46_frame_and_hexagon",
            "@startuml\nframe \"Bounded Context\" {\n  hexagon \"Domain Event Bus\" as bus\n  component \"Order Handler\" as oh\n  component \"Invoice Handler\" as ih\n  oh --> bus\n  bus --> ih\n}\n@enduml",
        ),
        // 47..51: Mindmap & WBS
        (
            "mm_47_basic",
            "@startmindmap\n* Engineering\n** Frontend\n*** TypeScript\n*** Accessibility\n** Backend\n*** Rust\n*** SQL\n@endmindmap",
        ),
        (
            "mm_48_bilateral_plus_minus",
            "@startmindmap\n* Product Launch\n+ Marketing\n++ Blog Post\n++ Social\n- Engineering\n-- Load Testing\n-- Rollback Plan\n@endmindmap",
        ),
        (
            "mm_49_colors_boxless_multiline",
            "@startmindmap\n*[#FDE68A] Root Idea\n**[#BFDBFE] Branch A\n***_ Boxless Leaf\n**:Multiline\nDetail;\n@endmindmap",
        ),
        (
            "wbs_50_basic",
            "@startwbs\n* Mobile App v2\n** Discovery\n*** User Interviews\n*** Wireframes\n** Implementation\n*** iOS\n*** Android\n@endwbs",
        ),
        (
            "wbs_51_directions_and_colors",
            "@startwbs\n* Release 2.0\n**< Left Note\n**> Right Note\n**[#DDD6FE] QA\n*** Regression\n@endwbs",
        ),
        // 52..56: Gantt
        (
            "gantt_52_basic_schedule",
            "@startgantt\nProject starts 2026-02-02\n[Kickoff] lasts 2 days\n[Design] starts at [Kickoff]'s end and lasts 5 days\n[Build] starts at [Design]'s end and lasts 8 days\n@endgantt",
        ),
        (
            "gantt_53_aliases_colors_progress",
            "@startgantt\nProject starts 2026-03-01\n[Backend API] as [API] lasts 6 days\n[API] is colored in #3B82F6\n[API] is 75% complete\n[Integration] starts at [API]'s end and lasts 4 days\n[Go Live] happens at [Integration]'s end\n@endgantt",
        ),
        (
            "gantt_54_sections_closed_days_today",
            "@startgantt\nProject starts 2026-04-01\nsaturday are closed\nsunday are closed\ntoday is 2026-04-06\n-- Sprint 1 --\n[Spec] lasts 3 days\n[Code] starts at [Spec]'s end and lasts 5 days\n-- Sprint 2 --\n[Test] starts at [Code]'s end and lasts 4 days\n@endgantt",
        ),
        (
            "gantt_55_arrows_and_then",
            "@startgantt\nProject starts 2026-05-04\nprintscale weekly\n[Alpha] lasts 5 days\n[Alpha] -> [Beta]\n[Beta] lasts 7 days\nthen [Gamma] lasts 4 days\n@endgantt",
        ),
        (
            "gantt_56_relative_without_project_start",
            "@startgantt\n[Phase 1] lasts 5 days\n[Phase 2] starts at [Phase 1]'s end and lasts 5 days\n[Done] happens at [Phase 2]'s end\n@endgantt",
        ),
    ];

    assert!(fixtures.len() >= 50);
    let mut passed = 0usize;
    let mut failures = Vec::new();
    for &(name, src) in fixtures {
        let val = plantuml_validate_with_warnings(src);
        match plantuml_to_svg(src) {
            Ok(svg) if val.valid => {
                assert_valid_svg(&svg);
                passed += 1;
            }
            Ok(_) => failures.push(format!("{name}: validation returned invalid")),
            Err(err) => failures.push(format!("{name}: {err}")),
        }
    }

    let rate = passed as f64 / fixtures.len() as f64;
    assert!(
        rate >= 0.95,
        "LLM corpus pass rate {passed}/{} ({:.1}%) < 95%; failures: {failures:?}",
        fixtures.len(),
        rate * 100.0
    );
    assert_eq!(passed, fixtures.len(), "failures: {failures:?}");
}

#[test]
fn negative_fixtures_100_percent_structured_error_diagram() {
    let negative_fixtures: &[&str] = &[
        "",
        "   \n  ",
        "Alice -> Bob : Missing @startuml",
        "@startuml\nAlice -> Bob : Unclosed",
        "@startuml\nAlice -> Bob\n@endmindmap",
        "@startuml\nAlice -> Bob\n@enduml\n@startuml\nC -> D\n@enduml",
        "@startuml\n!include ./secrets.puml\nAlice -> Bob\n@enduml",
        "@startuml\n!include https://attacker.invalid/a.puml\n@enduml",
        "@startuml\n!include <C4/C4_Container>\n@enduml",
        "@startuml\n!define X 1\nAlice -> Bob\n@enduml",
        "@startuml\n!if 1\nAlice -> Bob\n!endif\n@enduml",
        "@startuml\n(*) --> \"Legacy\"\n@enduml",
        "@startuml\n===SYNC===\n@enduml",
        "@startuml\nrobust \"Signal\" as S\n@enduml",
        "@startsalt\n{ [OK] }\n@endsalt",
        "@startditaa\n+---+\n| X |\n+---+\n@endditaa",
        "@startjson\n{\"a\": 1}\n@endjson",
        "@startyaml\na: 1\n@endyaml",
        "@startuml\narchimate #Technology \"Box\" as B\n@enduml",
        "@startuml\nnwdiag { network lan { a; } }\n@enduml",
        "@startuml\n<style>\nnode { BackGroundColor red }\n</style>\nAlice -> Bob\n@enduml",
        "@startuml\nalt Check\n  Alice -> Bob : hi\n@enduml",
        "@startuml\nclass Unclosed {\n  +id: int\n@enduml",
        "@startuml\nstart\nif (ok?) then (yes)\n  :Do;\nstop\n@enduml",
        "@startgantt\n[A] starts at [B]'s end\n[B] starts at [A]'s end\n@endgantt",
    ];

    for (idx, src) in negative_fixtures.iter().enumerate() {
        let val = plantuml_validate_with_warnings(src);
        assert!(
            !val.valid,
            "negative fixture #{idx} unexpectedly valid: {src:?}"
        );
        assert!(
            val.issues
                .iter()
                .any(|i| i.severity == DiagramSeverity::Error),
            "negative fixture #{idx} missing Error issue"
        );

        let err = plantuml_to_svg(src).expect_err(&format!("fixture #{idx} should fail"));
        match err {
            Error::Diagram {
                language,
                code,
                message,
                suggestion,
                ..
            } => {
                assert_eq!(language, "plantuml", "fixture #{idx}");
                assert!(!code.is_empty(), "fixture #{idx}");
                assert!(!message.is_empty(), "fixture #{idx}");
                assert!(
                    suggestion.is_some(),
                    "negative fixture #{idx} missing suggestion: {message}"
                );
            }
            other => panic!("negative fixture #{idx} returned non-Diagram error: {other:?}"),
        }
    }
}

#[cfg(feature = "c4")]
#[test]
fn plantuml_c4_stdlib_includes_and_macros_route_through_c4_engine() {
    let container_src = r#"@startuml
!include <C4/C4_Container>
title Shop System
Person(user, "Customer", "Places orders")
System_Boundary(shop, "Shop") {
  Container(web, "Web App", "TypeScript", "Frontend SPA")
  ContainerDb(db, "Orders DB", "PostgreSQL", "Stores orders")
}
Rel(user, web, "Browses", "HTTPS")
Rel(web, db, "Queries", "SQL")
@enduml"#;
    assert!(plantuml_validate_with_warnings(container_src).valid);
    let svg = plantuml_to_svg(container_src).unwrap();
    assert!(svg.starts_with("<svg") && svg.ends_with("</svg>"));
    assert!(svg.contains("Customer") && svg.contains("Orders DB"));

    let deployment_src = r#"@startuml
!include <C4/C4_Deployment>
Deployment_Node(aws, "AWS", "us-east-1") {
  Container(api, "Gateway", "Rust")
}
@enduml"#;
    let dep_svg = plantuml_to_svg(deployment_src).unwrap();
    assert!(dep_svg.contains("AWS") && dep_svg.contains("Gateway"));

    // Macro calls without `!include` also render cleanly when `c4` is enabled.
    let no_include = r#"@startuml
Person(u, "Dev")
System(s, "CI")
Rel(u, s, "Triggers")
@enduml"#;
    let no_inc_svg = plantuml_to_svg(no_include).unwrap();
    assert!(no_inc_svg.contains("Dev") && no_inc_svg.contains("CI"));

    // Invalid C4 syntax under PlantUml returns structured `plantuml` Error::Diagram.
    let bad = "@startuml\n!include <C4/C4_Context>\nRel(u, ghost, \"Uses\")\n@enduml";
    let err = plantuml_to_svg(bad).unwrap_err();
    match err {
        Error::Diagram {
            language,
            code,
            line,
            ..
        } => {
            assert_eq!(language, "plantuml");
            assert!(!code.is_empty());
            assert_eq!(line, Some(3));
        }
        other => panic!("expected Error::Diagram, got {other:?}"),
    }

    // Empty C4 errors from diagram::c4::render must also be retagged as `plantuml`.
    let empty_c4 = "@startuml\n!include <C4/C4_Context>\n@enduml";
    let empty_err = plantuml_to_svg(empty_c4).unwrap_err();
    match empty_err {
        Error::Diagram { language, code, .. } => {
            assert_eq!(language, "plantuml");
            assert!(!code.is_empty());
        }
        other => panic!("expected Error::Diagram, got {other:?}"),
    }
}

#[test]
fn gantt_preserves_explicit_title_colors_and_uses_env_resolved_font() {
    use charts_rs::{ChartEnv, FontConfig, TextConfig, get_theme};

    let mut chart = PlantUmlChart::new(
        "@startgantt\nProject starts 2026-01-01\n[Design] lasts 5 days\n@endgantt",
    );
    chart.title.text = "Explicit Title".to_string();
    chart.title.font.color = Color::from((255, 0, 128));
    chart.sub_title.text = "Explicit Sub".to_string();
    chart.sub_title.font.color = Color::from((0, 128, 255));

    let svg = chart.svg().unwrap();
    assert_valid_svg(&svg);
    assert!(
        svg.contains(r##"fill="#FF0080""##),
        "explicit PlantUML gantt title color must not be overwritten:\n{svg}"
    );
    assert!(
        svg.contains(r##"fill="#0080FF""##),
        "explicit PlantUML gantt subtitle color must not be overwritten:\n{svg}"
    );

    // Untouched external PlantUML gantt + Mermaid overlay text honor ChartEnv customized theme font.
    let mut env = ChartEnv::new();
    let mut custom_light = (*get_theme(THEME_LIGHT)).clone();
    custom_light.font_family = "Courier New".to_string();
    custom_light.title.font.color = Color::from((18, 52, 86));
    env.add_theme("light", custom_light);

    let mut env_gantt = PlantUmlChart::new(
        "@startgantt\nProject starts 2026-01-01\n[Build] lasts 3 days\n@endgantt",
    );
    env_gantt.title.text = "Env Gantt Title".to_string();
    env_gantt.texts.push(TextConfig {
        text: "Watermark".to_string(),
        left: Some(10.0),
        top: Some(10.0),
        font: FontConfig {
            size: 12.0,
            ..Default::default()
        },
        ..Default::default()
    });
    let env_svg = env.render_chart(&env_gantt).unwrap();
    assert!(
        env_svg.contains(r#"font-family="Courier New""#),
        "PlantUML Gantt must use resolved ChartEnv font_family:\n{env_svg}"
    );
    assert!(
        env_svg.contains(r##"fill="#123456""##),
        "PlantUML Gantt untouched title must honor ChartEnv theme color:\n{env_svg}"
    );
}
