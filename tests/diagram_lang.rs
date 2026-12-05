// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

#[cfg(any(
    feature = "mermaid",
    feature = "dot",
    feature = "dbml",
    feature = "wavedrom",
    feature = "svgbob",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
use charts_rs::{Color, SketchConfig, THEME_SHADCN, render_diagram, render_diagram_with_limits};
use charts_rs::{
    DiagramLanguage, DiagramRenderOptions, DiagramSeverity, Error, RenderLimits, THEME_DARK,
    diagram_to_svg, diagram_to_svg_with_theme, list_diagram_languages, validate_diagram,
};

#[test]
fn diagram_language_roundtrip_aliases_and_serde() {
    let all = [
        (DiagramLanguage::Mermaid, "mermaid"),
        (DiagramLanguage::Dot, "dot"),
        (DiagramLanguage::Dbml, "dbml"),
        (DiagramLanguage::WaveDrom, "wavedrom"),
        (DiagramLanguage::PlantUml, "plantuml"),
        (DiagramLanguage::C4, "c4"),
        (DiagramLanguage::Svgbob, "svgbob"),
        (DiagramLanguage::D2, "d2"),
    ];

    for (lang, slug) in all {
        assert_eq!(lang.as_str(), slug);
        assert_eq!(lang.to_string(), slug);
        assert_eq!(DiagramLanguage::parse(slug), Some(lang));
        assert_eq!(
            DiagramLanguage::parse(&format!("  {}  ", slug.to_ascii_uppercase())),
            Some(lang)
        );
        let json = serde_json::to_string(&lang).unwrap();
        assert_eq!(json, format!("\"{slug}\""));
        let decoded: DiagramLanguage = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, lang);
    }

    // Aliases (case-insensitive)
    assert_eq!(
        DiagramLanguage::parse("graphviz"),
        Some(DiagramLanguage::Dot)
    );
    assert_eq!(
        DiagramLanguage::parse("GraphViz"),
        Some(DiagramLanguage::Dot)
    );
    assert_eq!(
        DiagramLanguage::parse("puml"),
        Some(DiagramLanguage::PlantUml)
    );
    assert_eq!(
        DiagramLanguage::parse("PUML"),
        Some(DiagramLanguage::PlantUml)
    );
    assert_eq!(
        DiagramLanguage::parse("plant_uml"),
        Some(DiagramLanguage::PlantUml)
    );
    assert_eq!(
        DiagramLanguage::parse("structurizr"),
        Some(DiagramLanguage::C4)
    );
    assert_eq!(DiagramLanguage::parse("bob"), Some(DiagramLanguage::Svgbob));
    assert_eq!(
        DiagramLanguage::parse("wavedrom"),
        Some(DiagramLanguage::WaveDrom)
    );
    assert_eq!(
        DiagramLanguage::parse("wave_drom"),
        Some(DiagramLanguage::WaveDrom)
    );

    // Snake-case serde aliases also deserialize cleanly
    assert_eq!(
        serde_json::from_str::<DiagramLanguage>("\"wave_drom\"").unwrap(),
        DiagramLanguage::WaveDrom
    );
    assert_eq!(
        serde_json::from_str::<DiagramLanguage>("\"plant_uml\"").unwrap(),
        DiagramLanguage::PlantUml
    );

    // Unknown strings
    assert_eq!(DiagramLanguage::parse(""), None);
    assert_eq!(DiagramLanguage::parse("sql"), None);
    assert_eq!(DiagramLanguage::parse("unknown"), None);
}

#[test]
fn list_diagram_languages_matches_compiled_features() {
    let langs = list_diagram_languages();
    assert_eq!(
        langs.iter().any(|l| l.language == DiagramLanguage::Mermaid),
        cfg!(feature = "mermaid")
    );
    assert_eq!(
        langs.iter().any(|l| l.language == DiagramLanguage::Dot),
        cfg!(feature = "dot")
    );
    assert_eq!(
        langs
            .iter()
            .any(|l| l.language == DiagramLanguage::WaveDrom),
        cfg!(feature = "wavedrom")
    );
    assert_eq!(
        langs.iter().any(|l| l.language == DiagramLanguage::Svgbob),
        cfg!(feature = "svgbob")
    );
    assert_eq!(
        langs.iter().any(|l| l.language == DiagramLanguage::C4),
        cfg!(feature = "c4")
    );
    assert_eq!(
        langs.iter().any(|l| l.language == DiagramLanguage::Dbml),
        cfg!(feature = "dbml")
    );
    assert_eq!(
        langs
            .iter()
            .any(|l| l.language == DiagramLanguage::PlantUml),
        cfg!(feature = "plantuml")
    );
    assert_eq!(
        langs.iter().any(|l| l.language == DiagramLanguage::D2),
        cfg!(feature = "d2")
    );

    let json = serde_json::to_value(&langs).unwrap();
    assert!(json.is_array());

    for info in &langs {
        assert_eq!(info.slug, info.language.as_str());
        assert!(!info.supported_diagrams.is_empty());
        assert!(!info.markdown_fences.is_empty());
        assert!(!info.file_extensions.is_empty());
        assert!(!info.minimal_example.is_empty());

        let validation = validate_diagram(info.language, info.minimal_example);
        assert!(
            validation.valid,
            "{}: minimal example failed validation: {:?}",
            info.slug, validation.issues
        );
        let svg = diagram_to_svg(info.language, info.minimal_example).unwrap();
        assert!(svg.starts_with("<svg"));
        assert!(svg.ends_with("</svg>"));
    }
}

#[test]
fn disabled_languages_fail_with_feature_disabled_and_suggestion() {
    #[cfg_attr(
        all(
            feature = "mermaid",
            feature = "dot",
            feature = "dbml",
            feature = "wavedrom",
            feature = "svgbob",
            feature = "plantuml",
            feature = "c4",
            feature = "d2"
        ),
        allow(dead_code)
    )]
    fn assert_disabled(lang: DiagramLanguage, sample: &str) {
        let val = validate_diagram(lang, sample);
        assert!(!val.valid, "{lang:?}");
        assert_eq!(val.issues.len(), 1, "{lang:?}");
        assert_eq!(val.issues[0].severity, DiagramSeverity::Error);
        assert_eq!(val.issues[0].code, "feature_disabled");
        assert!(val.issues[0].suggestion.is_some());

        let err = diagram_to_svg(lang, sample).unwrap_err();
        assert_eq!(err.code(), "feature_disabled");
        match err {
            Error::Diagram {
                language,
                code,
                suggestion,
                ..
            } => {
                assert_eq!(language, lang.as_str());
                assert_eq!(code, "feature_disabled");
                assert!(suggestion.is_some());
            }
            other => panic!("expected Error::Diagram, got {other:?}"),
        }

        let theme_err = diagram_to_svg_with_theme(lang, sample, THEME_DARK).unwrap_err();
        assert_eq!(theme_err.code(), "feature_disabled");
    }

    #[cfg(not(feature = "mermaid"))]
    assert_disabled(DiagramLanguage::Mermaid, "flowchart LR\n  A --> B");

    #[cfg(not(feature = "dot"))]
    assert_disabled(DiagramLanguage::Dot, "digraph G { A -> B; }");

    #[cfg(not(feature = "dbml"))]
    assert_disabled(DiagramLanguage::Dbml, "Table users { id int [pk] }");

    #[cfg(not(feature = "wavedrom"))]
    assert_disabled(
        DiagramLanguage::WaveDrom,
        r#"{"signal": [{"name": "clk", "wave": "p.."}]}"#,
    );

    #[cfg(not(feature = "svgbob"))]
    assert_disabled(DiagramLanguage::Svgbob, "+---+\n| A |\n+---+");

    #[cfg(not(feature = "plantuml"))]
    assert_disabled(
        DiagramLanguage::PlantUml,
        "@startuml\nAlice -> Bob\n@enduml",
    );

    #[cfg(not(feature = "c4"))]
    assert_disabled(
        DiagramLanguage::C4,
        "workspace { model { user = person \"User\" } }",
    );

    #[cfg(not(feature = "d2"))]
    assert_disabled(DiagramLanguage::D2, "a -> b");
}

#[test]
fn diagram_render_options_defaults_disable_links() {
    let opts = DiagramRenderOptions::default();
    assert!(!opts.allow_links);
    assert!(!opts.compact);
    assert!(opts.theme.is_none());
    assert!(opts.width.is_none());
    assert!(opts.height.is_none());
    assert!(opts.background_color.is_none());
    assert!(opts.font_family.is_none());
    assert!(opts.sketch.is_none());

    assert_eq!(RenderLimits::default().max_diagram_source, 64 * 1024);
}

#[test]
fn error_diagram_display_and_code() {
    let err = Error::Diagram {
        language: "plantuml",
        line: Some(4),
        code: "unsupported_syntax",
        message: "salt wireframes are outside the supported subset".to_string(),
        suggestion: Some("use sequence, class, or component syntax instead".to_string()),
    };
    assert_eq!(err.code(), "unsupported_syntax");
    let rendered = err.to_string();
    assert!(rendered.contains("plantuml"));
    assert!(rendered.contains("line 4"));
    assert!(rendered.contains("salt wireframes"));
    assert!(rendered.contains("sequence, class, or component"));

    let no_line = Error::Diagram {
        language: "dbml",
        line: None,
        code: "syntax_error",
        message: "empty input".to_string(),
        suggestion: None,
    };
    assert_eq!(no_line.code(), "syntax_error");
    assert_eq!(no_line.to_string(), "dbml error: empty input");
}

#[cfg(feature = "mermaid")]
#[test]
fn mermaid_render_options_links_compact_sketch_theme_and_sizing() {
    let src = r#"
flowchart LR
  A[Start] --> B[End]
  click A "https://example.com/docs" "Docs"
"#;

    // Default (`allow_links: false`) strips clickable links.
    let svg_default = diagram_to_svg(DiagramLanguage::Mermaid, src).unwrap();
    assert!(svg_default.starts_with("<svg"));
    assert!(!svg_default.contains("https://example.com/docs"));

    // Explicit opt-in enables safe links and applies custom theme/bg/font/sketch/size/compact.
    let mut opts = DiagramRenderOptions::default();
    opts.allow_links = true;
    opts.compact = true;
    opts.theme = Some(THEME_DARK.to_string());
    opts.width = Some(520.0);
    opts.height = Some(300.0);
    opts.background_color = Some(Color::from("#111827"));
    opts.font_family = Some("sans-serif".to_string());
    opts.sketch = Some(SketchConfig::default());

    let svg_custom = render_diagram(DiagramLanguage::Mermaid, src, &opts).unwrap();
    assert!(svg_custom.starts_with("<svg"));
    assert!(svg_custom.contains("https://example.com/docs"));
    assert!(svg_custom.contains("#111827"));

    let themed = diagram_to_svg_with_theme(DiagramLanguage::Mermaid, src, THEME_SHADCN).unwrap();
    assert!(themed.starts_with("<svg"));

    let bad_theme =
        diagram_to_svg_with_theme(DiagramLanguage::Mermaid, src, "does_not_exist").unwrap_err();
    assert_eq!(bad_theme.code(), "params");
}

#[cfg(feature = "mermaid")]
#[test]
fn mermaid_explicit_language_never_auto_switches() {
    let mismatches = [
        ("@startuml\nAlice -> Bob\n@enduml", "plantuml", Some(1)),
        ("digraph G {\n  A -> B;\n}", "dot", Some(1)),
        ("strict graph G {\n  A -- B;\n}", "dot", Some(1)),
        ("Table users {\n  id int [pk]\n}", "dbml", Some(1)),
        (
            r#"{"signal": [{"name": "clk", "wave": "p."}]}"#,
            "wavedrom",
            Some(1),
        ),
        ("workspace {\n  model {\n  }\n}", "c4", Some(1)),
        (
            "---\ntitle: Ignored\n---\n%% leading comment\ndigraph G { A -> B; }",
            "dot",
            Some(5),
        ),
    ];

    for (src, expected_detected, expected_line) in mismatches {
        let val = validate_diagram(DiagramLanguage::Mermaid, src);
        assert!(!val.valid, "should reject mismatch: {src}");
        assert_eq!(val.issues[0].code, "language_mismatch", "src={src}");
        assert_eq!(val.issues[0].line, expected_line, "src={src}");
        let suggestion = val.issues[0].suggestion.as_deref().unwrap_or("");
        assert!(
            suggestion.contains(expected_detected),
            "suggestion `{suggestion}` missing `{expected_detected}`"
        );

        let err = diagram_to_svg(DiagramLanguage::Mermaid, src).unwrap_err();
        assert_eq!(err.code(), "language_mismatch");
    }

    // Valid Mermaid `graph LR` must NOT trigger a DOT mismatch.
    let valid_graph_lr = "graph LR\n  A --> B";
    assert!(validate_diagram(DiagramLanguage::Mermaid, valid_graph_lr).valid);
    assert!(diagram_to_svg(DiagramLanguage::Mermaid, valid_graph_lr).is_ok());
}

#[cfg(feature = "mermaid")]
#[test]
fn mermaid_validation_and_limits() {
    // Unsupported Mermaid diagram type
    let val = validate_diagram(DiagramLanguage::Mermaid, "journey\n  title Workday");
    assert!(!val.valid);
    assert_eq!(val.issues[0].code, "unsupported_syntax");
    assert_eq!(val.issues[0].line, Some(1));
    assert!(val.issues[0].suggestion.is_some());

    // Typo suggestion extracted cleanly
    let typo = validate_diagram(DiagramLanguage::Mermaid, "sequenced\n  A->>B: hi");
    assert!(!typo.valid);
    assert_eq!(typo.issues[0].code, "unsupported_syntax");
    assert!(
        typo.issues[0]
            .suggestion
            .as_deref()
            .is_some_and(|s| s.contains("sequenceDiagram"))
    );

    // Empty source
    let empty_err = diagram_to_svg(DiagramLanguage::Mermaid, "   \n ").unwrap_err();
    assert_eq!(empty_err.code(), "syntax_error");

    // Source limit enforcement
    let mut limits = RenderLimits::default();
    limits.max_diagram_source = 16;
    let over_limit = render_diagram_with_limits(
        DiagramLanguage::Mermaid,
        "flowchart LR\n  A --> B --> C",
        &DiagramRenderOptions::default(),
        &limits,
    )
    .unwrap_err();
    assert_eq!(over_limit.code(), "limit_exceeded");

    // Canvas side enforcement
    let mut wide_opts = DiagramRenderOptions::default();
    wide_opts.width = Some(20_000.0);
    let side_err = render_diagram_with_limits(
        DiagramLanguage::Mermaid,
        "flowchart LR\n  A --> B",
        &wide_opts,
        &RenderLimits::default(),
    )
    .unwrap_err();
    assert_eq!(side_err.code(), "limit_exceeded");

    // Invalid negative width
    let mut neg_opts = DiagramRenderOptions::default();
    neg_opts.width = Some(-10.0);
    let neg_err = render_diagram(
        DiagramLanguage::Mermaid,
        "flowchart LR\n  A --> B",
        &neg_opts,
    )
    .unwrap_err();
    assert_eq!(neg_err.code(), "invalid_option");
}

#[cfg(feature = "dot")]
#[test]
fn dot_render_validate_options_mismatch_and_limits() {
    let dot_src = r#"
digraph G {
  A [label="Node A", URL="https://example.com/a"];
  B [label="Node B"];
  A -> B;
}
"#;

    let val = validate_diagram(DiagramLanguage::Dot, dot_src);
    assert!(val.valid, "{:?}", val.issues);
    assert!(val.issues.is_empty());

    // Default (`allow_links: false`) suppresses hyperlink emission.
    let svg_default = diagram_to_svg(DiagramLanguage::Dot, dot_src).unwrap();
    assert!(svg_default.starts_with("<svg"));
    assert!(!svg_default.contains("https://example.com/a"));

    // Opting into `allow_links: true` emits safe URLs.
    let mut opts = DiagramRenderOptions::default();
    opts.allow_links = true;
    opts.theme = Some(THEME_DARK.to_string());
    opts.compact = true;
    opts.width = Some(480.0);
    opts.height = Some(280.0);
    opts.font_family = Some("sans-serif".to_string());
    opts.sketch = Some(SketchConfig::default());
    opts.background_color = Some(Color::from("#0f172a"));
    let svg_linked = render_diagram(DiagramLanguage::Dot, dot_src, &opts).unwrap();
    assert!(svg_linked.contains("https://example.com/a"));
    assert!(svg_linked.to_ascii_lowercase().contains("#0f172a"));

    let themed = diagram_to_svg_with_theme(DiagramLanguage::Dot, dot_src, THEME_SHADCN).unwrap();
    assert!(themed.starts_with("<svg"));

    // Undirected graph with block comment must NOT trigger Mermaid mismatch.
    let undirected = "/* valid dot */\nstrict graph G {\n  a -- b;\n}";
    assert!(validate_diagram(DiagramLanguage::Dot, undirected).valid);
    assert!(diagram_to_svg(DiagramLanguage::Dot, undirected).is_ok());

    // Clear mismatches never auto-switch.
    let mismatches = [
        ("flowchart LR\n  A --> B", "mermaid", Some(1)),
        ("graph TD\n  A --> B", "mermaid", Some(1)),
        ("sequenceDiagram\n  A->>B: hi", "mermaid", Some(1)),
        (
            "---\ntitle: M\n---\nflowchart LR\n  A --> B",
            "mermaid",
            Some(1),
        ),
        ("@startuml\nAlice -> Bob\n@enduml", "plantuml", Some(1)),
        ("Table orders {\n  id int [pk]\n}", "dbml", Some(1)),
    ];
    for (src, detected, line) in mismatches {
        let v = validate_diagram(DiagramLanguage::Dot, src);
        assert!(!v.valid);
        assert_eq!(v.issues[0].code, "language_mismatch", "src={src}");
        assert_eq!(v.issues[0].line, line, "src={src}");
        assert!(
            v.issues[0]
                .suggestion
                .as_deref()
                .is_some_and(|s| s.contains(detected))
        );
    }

    // Syntax error returns Error::Diagram with code & suggestion
    let bad_dot = diagram_to_svg(DiagramLanguage::Dot, "not_a_graph { A -> B; }").unwrap_err();
    assert_eq!(bad_dot.code(), "syntax_error");
    assert!(matches!(
        bad_dot,
        Error::Diagram {
            language: "dot",
            ..
        }
    ));

    // Limits enforcement
    let mut limits = RenderLimits::default();
    limits.max_diagram_source = 12;
    let limit_err = render_diagram_with_limits(
        DiagramLanguage::Dot,
        dot_src,
        &DiagramRenderOptions::default(),
        &limits,
    )
    .unwrap_err();
    assert_eq!(limit_err.code(), "limit_exceeded");
}

#[cfg(feature = "wavedrom")]
#[test]
fn wavedrom_render_validate_options_mismatch_and_limits() {
    let wd_src = r#"{
  "signal": [
    { "name": "clk", "wave": "p...." },
    { "name": "req", "wave": "0.1.0" }
  ]
}"#;
    let val = validate_diagram(DiagramLanguage::WaveDrom, wd_src);
    assert!(val.valid, "{:?}", val.issues);

    let mut opts = DiagramRenderOptions::default();
    opts.theme = Some(THEME_DARK.to_string());
    opts.compact = true;
    opts.width = Some(540.0);
    opts.height = Some(220.0);
    opts.font_family = Some("sans-serif".to_string());
    opts.sketch = Some(SketchConfig::default());
    opts.background_color = Some(Color::from("#1e293b"));
    let svg = render_diagram(DiagramLanguage::WaveDrom, wd_src, &opts).unwrap();
    assert!(svg.starts_with("<svg"));
    assert!(svg.to_ascii_lowercase().contains("#1e293b"));

    let themed =
        diagram_to_svg_with_theme(DiagramLanguage::WaveDrom, wd_src, THEME_SHADCN).unwrap();
    assert!(themed.starts_with("<svg"));

    // Clear cross-language mismatches never auto-switch
    for (src, detected) in [
        ("flowchart LR\n  A --> B", "mermaid"),
        ("digraph G { A -> B; }", "dot"),
        ("@startuml\nAlice -> Bob\n@enduml", "plantuml"),
        ("Table users { id int [pk] }", "dbml"),
    ] {
        let v = validate_diagram(DiagramLanguage::WaveDrom, src);
        assert!(!v.valid);
        assert_eq!(v.issues[0].code, "language_mismatch", "src={src}");
        assert!(
            v.issues[0]
                .suggestion
                .as_deref()
                .is_some_and(|s| s.contains(detected))
        );
    }

    // Empty / invalid WaveDrom retains WaveDrom's structured Error::Diagram
    let empty = validate_diagram(DiagramLanguage::WaveDrom, "");
    assert!(!empty.valid);
    assert_eq!(empty.issues[0].code, "empty_input");

    let mut limits = RenderLimits::default();
    limits.max_diagram_source = 10;
    let limit_err = render_diagram_with_limits(
        DiagramLanguage::WaveDrom,
        wd_src,
        &DiagramRenderOptions::default(),
        &limits,
    )
    .unwrap_err();
    assert_eq!(limit_err.code(), "limit_exceeded");
}

#[cfg(feature = "svgbob")]
#[test]
fn svgbob_render_validate_options_mismatch_and_limits() {
    let bob_src = r#"
+-------------------------------+     +-------+
| Docs https://example.com/docs | --> |  Out  |
+-------------------------------+     +-------+
"#;
    let val = validate_diagram(DiagramLanguage::Svgbob, bob_src);
    assert!(val.valid, "{:?}", val.issues);

    // Default (`allow_links: false`) must not emit `<a href>`
    let svg_default = diagram_to_svg(DiagramLanguage::Svgbob, bob_src).unwrap();
    assert!(svg_default.starts_with("<svg"));
    assert!(!svg_default.contains("<a "));

    let mut opts = DiagramRenderOptions::default();
    opts.allow_links = true;
    opts.theme = Some(THEME_DARK.to_string());
    opts.compact = true;
    opts.width = Some(560.0);
    opts.height = Some(200.0);
    opts.font_family = Some("monospace".to_string());
    opts.sketch = Some(SketchConfig::default());
    opts.background_color = Some(Color::from("#09090b"));
    let svg_linked = render_diagram(DiagramLanguage::Svgbob, bob_src, &opts).unwrap();
    assert!(svg_linked.contains("https://example.com/docs"));
    assert!(svg_linked.to_ascii_lowercase().contains("#09090b"));

    let themed = diagram_to_svg_with_theme(DiagramLanguage::Svgbob, bob_src, THEME_SHADCN).unwrap();
    assert!(themed.starts_with("<svg"));

    // ASCII box containing Mermaid-like text is STILL svgbob (not false mismatch)
    let boxed_text = "+--------------+\n| flowchart LR |\n+--------------+";
    assert!(validate_diagram(DiagramLanguage::Svgbob, boxed_text).valid);

    // Clear mismatches without box glyphs fail cleanly
    for (src, detected) in [
        ("flowchart LR\n  A --> B", "mermaid"),
        ("digraph G {\n  A -> B;\n}", "dot"),
        ("@startuml\nAlice -> Bob\n@enduml", "plantuml"),
        (
            r#"{"signal": [{"name": "clk", "wave": "p.."}]}"#,
            "wavedrom",
        ),
    ] {
        let v = validate_diagram(DiagramLanguage::Svgbob, src);
        assert!(!v.valid);
        assert_eq!(v.issues[0].code, "language_mismatch", "src={src}");
        assert!(
            v.issues[0]
                .suggestion
                .as_deref()
                .is_some_and(|s| s.contains(detected))
        );
    }

    let mut limits = RenderLimits::default();
    limits.max_diagram_source = 16;
    let limit_err = render_diagram_with_limits(
        DiagramLanguage::Svgbob,
        bob_src,
        &DiagramRenderOptions::default(),
        &limits,
    )
    .unwrap_err();
    assert_eq!(limit_err.code(), "limit_exceeded");
}

#[cfg(feature = "c4")]
#[test]
fn c4_render_validate_options_mismatch_and_limits() {
    let mermaid_c4 = r#"
C4Context
  Person(u, "User", "End user", $link="https://example.com/user")
  System(s, "Backend", "Core API")
  Rel(u, s, "Uses", "HTTPS")
"#;
    let plantuml_c4 = r#"
@startuml
!include <C4/C4_Container>
Person(u, "User")
Container(api, "API", "Rust")
Rel(u, api, "Calls", "JSON")
@enduml
"#;
    let structurizr_c4 = r#"
workspace "Shop" {
  model {
    u = person "Shopper"
    s = softwareSystem "Store" {
      url "https://example.com/store"
    }
    u -> s "Browses" "HTTPS"
  }
  views {
    systemContext s {
      include *
      autoLayout lr
    }
  }
}
"#;

    for src in [mermaid_c4, plantuml_c4, structurizr_c4] {
        let v = validate_diagram(DiagramLanguage::C4, src);
        assert!(v.valid, "expected valid C4: {:?}", v.issues);
        let svg = diagram_to_svg(DiagramLanguage::C4, src).unwrap();
        assert!(svg.starts_with("<svg") && svg.ends_with("</svg>"));
        assert!(!svg.contains("https://example.com/"));
    }

    let mut opts = DiagramRenderOptions::default();
    opts.allow_links = true;
    opts.theme = Some(THEME_DARK.to_string());
    opts.compact = true;
    opts.width = Some(520.0);
    opts.height = Some(300.0);
    opts.font_family = Some("sans-serif".to_string());
    opts.sketch = Some(SketchConfig::default());
    opts.background_color = Some(Color::from("#0f172a"));
    let svg_linked = render_diagram(DiagramLanguage::C4, mermaid_c4, &opts).unwrap();
    assert!(svg_linked.contains("https://example.com/user"));
    assert!(svg_linked.to_ascii_lowercase().contains("#0f172a"));

    let themed =
        diagram_to_svg_with_theme(DiagramLanguage::C4, structurizr_c4, THEME_SHADCN).unwrap();
    assert!(themed.starts_with("<svg"));

    let mismatches = [
        ("flowchart LR\n  A --> B", "mermaid", Some(1)),
        ("digraph G {\n  A -> B;\n}", "dot", Some(1)),
        ("@startuml\nAlice -> Bob\n@enduml", "plantuml", Some(1)),
        ("Table users {\n  id int [pk]\n}", "dbml", Some(1)),
    ];
    for (src, detected, line) in mismatches {
        let v = validate_diagram(DiagramLanguage::C4, src);
        assert!(!v.valid, "should reject mismatch: {src}");
        assert_eq!(v.issues[0].code, "language_mismatch", "src={src}");
        assert_eq!(v.issues[0].line, line, "src={src}");
        assert!(
            v.issues[0]
                .suggestion
                .as_deref()
                .is_some_and(|s| s.contains(detected))
        );
    }

    let unsafe_puml = "@startuml\n!include /etc/passwd\nPerson(u, \"U\")\n@enduml";
    let err = diagram_to_svg(DiagramLanguage::C4, unsafe_puml).unwrap_err();
    assert_eq!(err.code(), "unsafe_include");

    let mut limits = RenderLimits::default();
    limits.max_diagram_source = 16;
    let limit_err = render_diagram_with_limits(
        DiagramLanguage::C4,
        structurizr_c4,
        &DiagramRenderOptions::default(),
        &limits,
    )
    .unwrap_err();
    assert_eq!(limit_err.code(), "limit_exceeded");
}

#[cfg(feature = "dbml")]
#[test]
fn dbml_render_validate_options_mismatch_and_limits() {
    let dbml_src = "Table users {\n  id int [pk]\n  email varchar [unique]\n}\nTable posts {\n  id int [pk]\n  user_id int [ref: > users.id]\n}\n";
    let v = validate_diagram(DiagramLanguage::Dbml, dbml_src);
    assert!(v.valid, "{:?}", v.issues);
    let svg = diagram_to_svg(DiagramLanguage::Dbml, dbml_src).unwrap();
    assert!(svg.starts_with("<svg") && svg.contains("users") && svg.contains("posts"));

    let mut opts = DiagramRenderOptions::default();
    opts.theme = Some(THEME_DARK.to_string());
    opts.compact = true;
    opts.width = Some(520.0);
    opts.height = Some(300.0);
    opts.font_family = Some("sans-serif".to_string());
    opts.sketch = Some(SketchConfig::default());
    opts.background_color = Some(Color::from("#0f172a"));
    let custom = render_diagram(DiagramLanguage::Dbml, dbml_src, &opts).unwrap();
    assert!(custom.to_ascii_lowercase().contains("#0f172a"));

    let themed = diagram_to_svg_with_theme(DiagramLanguage::Dbml, dbml_src, THEME_SHADCN).unwrap();
    assert!(themed.starts_with("<svg"));

    for (src, detected) in [
        ("flowchart LR\n  A --> B", "mermaid"),
        ("digraph G {\n  A -> B;\n}", "dot"),
        ("@startuml\nAlice -> Bob\n@enduml", "plantuml"),
    ] {
        let v = validate_diagram(DiagramLanguage::Dbml, src);
        assert!(!v.valid);
        assert_eq!(v.issues[0].code, "language_mismatch");
        assert!(
            v.issues[0]
                .suggestion
                .as_deref()
                .is_some_and(|s| s.contains(detected))
        );
    }

    let mut limits = RenderLimits::default();
    limits.max_diagram_source = 16;
    let err = render_diagram_with_limits(
        DiagramLanguage::Dbml,
        dbml_src,
        &DiagramRenderOptions::default(),
        &limits,
    )
    .unwrap_err();
    assert_eq!(err.code(), "limit_exceeded");
}

#[cfg(feature = "plantuml")]
#[test]
fn plantuml_render_validate_warnings_mismatch_and_limits() {
    let puml_with_warning =
        "@startuml\nskinparam sequenceArrowThickness 2\nAlice -> Bob : Hi\n@enduml";
    let v = validate_diagram(DiagramLanguage::PlantUml, puml_with_warning);
    assert!(
        v.valid,
        "non-allowlisted skinparam should stay valid with warning: {v:?}"
    );
    assert!(
        v.issues
            .iter()
            .any(|i| i.severity == DiagramSeverity::Warning),
        "expected Warning issue for non-allowlisted skinparam: {v:?}"
    );

    let svg = diagram_to_svg(DiagramLanguage::PlantUml, puml_with_warning).unwrap();
    assert!(svg.starts_with("<svg") && svg.contains("Alice") && svg.contains("Bob"));
    let themed =
        diagram_to_svg_with_theme(DiagramLanguage::PlantUml, puml_with_warning, THEME_SHADCN)
            .unwrap();
    assert!(themed.starts_with("<svg") && themed != svg);

    let mut opts = DiagramRenderOptions::default();
    opts.allow_links = true;
    opts.theme = Some(THEME_DARK.to_string());
    opts.compact = true;
    opts.width = Some(520.0);
    opts.height = Some(300.0);
    opts.font_family = Some("sans-serif".to_string());
    opts.sketch = Some(SketchConfig::default());
    opts.background_color = Some(Color::from("#0f172a"));
    let custom = render_diagram(DiagramLanguage::PlantUml, puml_with_warning, &opts).unwrap();
    assert!(custom.to_ascii_lowercase().contains("#0f172a"));

    for (src, detected) in [
        ("flowchart LR\n  A --> B", "mermaid"),
        ("digraph G {\n  A -> B;\n}", "dot"),
        ("Table users {\n  id int [pk]\n}", "dbml"),
    ] {
        let mv = validate_diagram(DiagramLanguage::PlantUml, src);
        assert!(!mv.valid);
        assert_eq!(mv.issues[0].code, "language_mismatch");
        assert!(
            mv.issues[0]
                .suggestion
                .as_deref()
                .is_some_and(|s| s.contains(detected))
        );
    }

    let mut limits = RenderLimits::default();
    limits.max_diagram_source = 16;
    let err = render_diagram_with_limits(
        DiagramLanguage::PlantUml,
        puml_with_warning,
        &DiagramRenderOptions::default(),
        &limits,
    )
    .unwrap_err();
    assert_eq!(err.code(), "limit_exceeded");
}

#[cfg(feature = "d2")]
#[test]
fn d2_render_validate_options_mismatch_and_limits() {
    let d2_src = r#"
direction: right
api: API Gateway {
  link: https://example.com/api
  tooltip: Public Gateway
}
db: Postgres { shape: cylinder }
api -> db: SQL
"#;

    let val = validate_diagram(DiagramLanguage::D2, d2_src);
    assert!(val.valid, "{:?}", val.issues);
    assert!(val.issues.is_empty());

    let svg_default = diagram_to_svg(DiagramLanguage::D2, d2_src).unwrap();
    assert!(svg_default.starts_with("<svg"));
    assert!(!svg_default.contains("https://example.com/api"));

    let mut opts = DiagramRenderOptions::default();
    opts.allow_links = true;
    opts.theme = Some(THEME_DARK.to_string());
    opts.compact = true;
    opts.width = Some(520.0);
    opts.height = Some(300.0);
    opts.font_family = Some("sans-serif".to_string());
    opts.sketch = Some(SketchConfig::default());
    opts.background_color = Some(Color::from("#0f172a"));
    let svg_linked = render_diagram(DiagramLanguage::D2, d2_src, &opts).unwrap();
    assert!(svg_linked.contains("https://example.com/api"));
    assert!(svg_linked.to_ascii_lowercase().contains("#0f172a"));

    let themed = diagram_to_svg_with_theme(DiagramLanguage::D2, d2_src, THEME_SHADCN).unwrap();
    assert!(themed.starts_with("<svg"));

    for (src, detected, line) in [
        ("flowchart LR\n  A --> B", "mermaid", Some(1)),
        ("digraph G {\n  A -> B;\n}", "dot", Some(1)),
        ("@startuml\nAlice -> Bob\n@enduml", "plantuml", Some(1)),
        ("Table users {\n  id int [pk]\n}", "dbml", Some(1)),
    ] {
        let v = validate_diagram(DiagramLanguage::D2, src);
        assert!(!v.valid);
        assert_eq!(v.issues[0].code, "language_mismatch", "src={src}");
        assert_eq!(v.issues[0].line, line, "src={src}");
        assert!(
            v.issues[0]
                .suggestion
                .as_deref()
                .is_some_and(|s| s.contains(detected))
        );
    }

    let import_err = diagram_to_svg(DiagramLanguage::D2, "...@other.d2\na -> b").unwrap_err();
    assert_eq!(import_err.code(), "unsafe_import");

    let mut limits = RenderLimits::default();
    limits.max_diagram_source = 16;
    let limit_err = render_diagram_with_limits(
        DiagramLanguage::D2,
        d2_src,
        &DiagramRenderOptions::default(),
        &limits,
    )
    .unwrap_err();
    assert_eq!(limit_err.code(), "limit_exceeded");
}
