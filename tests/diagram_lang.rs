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

#[cfg(all(
    feature = "mermaid",
    feature = "dot",
    feature = "dbml",
    feature = "wavedrom",
    feature = "svgbob",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
use charts_rs::validate_diagram_with_limits;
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
    let val = validate_diagram(DiagramLanguage::Mermaid, "zenuml\n  A->B: hi");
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

#[cfg(all(
    feature = "mermaid",
    feature = "dot",
    feature = "dbml",
    feature = "wavedrom",
    feature = "svgbob",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
#[test]
fn validate_and_render_diagram_with_limits_across_all_eight_languages() {
    fn assert_limit_boundary(
        lang: DiagramLanguage,
        field: &str,
        expected_feature: &'static str,
        ok_src: &str,
        over_src: &str,
        configure: impl Fn(&mut RenderLimits),
    ) {
        let mut limits = RenderLimits::default();
        configure(&mut limits);
        let ok = validate_diagram_with_limits(lang, ok_src, &limits);
        assert!(
            ok.valid,
            "{} {field} compliant case failed: {:?}",
            lang.as_str(),
            ok.issues
        );
        assert!(
            render_diagram_with_limits(lang, ok_src, &DiagramRenderOptions::default(), &limits)
                .is_ok(),
            "{} {field} compliant render failed",
            lang.as_str()
        );

        let over = validate_diagram_with_limits(lang, over_src, &limits);
        assert!(
            !over.valid,
            "{} {field} +1 case unexpectedly succeeded",
            lang.as_str()
        );
        assert!(
            over.issues
                .iter()
                .any(|i| i.code == "limit_exceeded" && i.feature == Some(expected_feature)),
            "{} {field} +1 issues: {:?}",
            lang.as_str(),
            over.issues
        );
        let err =
            render_diagram_with_limits(lang, over_src, &DiagramRenderOptions::default(), &limits)
                .unwrap_err();
        assert_eq!(
            err.code(),
            "limit_exceeded",
            "{} {field}: {err}",
            lang.as_str()
        );
    }

    // 1. Mermaid: max_nodes (3 vs 4), max_edges (2 vs 3), max_nesting_depth (2 vs 3)
    assert_limit_boundary(
        DiagramLanguage::Mermaid,
        "max_nodes",
        "limit.max_nodes",
        "flowchart LR\n  A --> B\n  B --> C",
        "flowchart LR\n  A --> B\n  B --> C\n  C --> D",
        |l| l.max_nodes = 3,
    );
    assert_limit_boundary(
        DiagramLanguage::Mermaid,
        "max_edges",
        "limit.max_edges",
        "flowchart LR\n  A --> B\n  B --> C",
        "flowchart LR\n  A --> B\n  B --> C\n  A --> C",
        |l| l.max_edges = 2,
    );
    assert_limit_boundary(
        DiagramLanguage::Mermaid,
        "max_nesting_depth",
        "limit.max_nesting_depth",
        "flowchart LR\n  subgraph s1\n    subgraph s2\n      A --> B\n    end\n  end",
        "flowchart LR\n  subgraph s1\n    subgraph s2\n      subgraph s3\n        A --> B\n      end\n    end\n  end",
        |l| l.max_nesting_depth = 2,
    );

    // 2. DOT: max_nodes, max_edges, max_nesting_depth
    assert_limit_boundary(
        DiagramLanguage::Dot,
        "max_nodes",
        "limit.max_nodes",
        "digraph G {\n  A -> B;\n  B -> C;\n}",
        "digraph G {\n  A -> B;\n  B -> C;\n  C -> D;\n}",
        |l| l.max_nodes = 3,
    );
    assert_limit_boundary(
        DiagramLanguage::Dot,
        "max_edges",
        "limit.max_edges",
        "digraph G {\n  A -> B;\n  B -> C;\n}",
        "digraph G {\n  A -> B;\n  B -> C;\n  A -> C;\n}",
        |l| l.max_edges = 2,
    );
    assert_limit_boundary(
        DiagramLanguage::Dot,
        "max_nesting_depth",
        "limit.max_nesting_depth",
        "digraph G {\n  subgraph cluster_1 {\n    subgraph cluster_2 {\n      A -> B;\n    }\n  }\n}",
        "digraph G {\n  subgraph cluster_1 {\n    subgraph cluster_2 {\n      subgraph cluster_3 {\n        A -> B;\n      }\n    }\n  }\n}",
        |l| l.max_nesting_depth = 2,
    );

    // 3. PlantUML: max_nodes, max_edges, max_nesting_depth
    assert_limit_boundary(
        DiagramLanguage::PlantUml,
        "max_nodes",
        "limit.max_nodes",
        "@startuml\nAlice -> Bob : 1\nBob -> Carol : 2\n@enduml",
        "@startuml\nAlice -> Bob : 1\nBob -> Carol : 2\nCarol -> Dave : 3\n@enduml",
        |l| l.max_nodes = 3,
    );
    assert_limit_boundary(
        DiagramLanguage::PlantUml,
        "max_edges",
        "limit.max_edges",
        "@startuml\nAlice -> Bob : 1\nBob -> Carol : 2\n@enduml",
        "@startuml\nAlice -> Bob : 1\nBob -> Carol : 2\nCarol -> Alice : 3\n@enduml",
        |l| l.max_edges = 2,
    );
    assert_limit_boundary(
        DiagramLanguage::PlantUml,
        "max_nesting_depth",
        "limit.max_nesting_depth",
        "@startuml\nalt a\n  loop b\n    Alice -> Bob : 1\n  end\nend\n@enduml",
        "@startuml\nalt a\n  loop b\n    opt c\n      Alice -> Bob : 1\n    end\n  end\nend\n@enduml",
        |l| l.max_nesting_depth = 2,
    );

    // 4. DBML: max_nodes (Table+Enum+TableGroup+stub), max_edges (Refs only), max_nesting_depth
    assert_limit_boundary(
        DiagramLanguage::Dbml,
        "max_nodes",
        "limit.max_nodes",
        "Table a {\n  id int [pk]\n}\nTable b {\n  id int [pk]\n}",
        "Table a {\n  id int [pk]\n}\nTable b {\n  id int [pk]\n}\nTable c {\n  id int [pk]\n}",
        |l| l.max_nodes = 2,
    );
    assert_limit_boundary(
        DiagramLanguage::Dbml,
        "max_edges",
        "limit.max_edges",
        "Table a {\n  id int [pk]\n}\nTable b {\n  id int [pk]\n  a_id int [ref: > a.id]\n  a2_id int\n}",
        "Table a {\n  id int [pk]\n}\nTable b {\n  id int [pk]\n  a_id int [ref: > a.id]\n  a2_id int\n}\nRef: b.a2_id > a.id",
        |l| l.max_edges = 1,
    );
    assert_limit_boundary(
        DiagramLanguage::Dbml,
        "max_nesting_depth",
        "limit.max_nesting_depth",
        "Table a {\n  id int [pk]\n  indexes {\n    (id) [pk]\n  }\n}",
        "Table a {\n  id varchar(map(int))\n}",
        |l| l.max_nesting_depth = 2,
    );

    // 5. C4: max_nodes, max_edges, max_nesting_depth
    assert_limit_boundary(
        DiagramLanguage::C4,
        "max_nodes",
        "limit.max_nodes",
        "workspace {\n  model {\n    u = person \"User\"\n    s = softwareSystem \"Sys\"\n    u -> s \"Uses\"\n  }\n  views {\n    systemContext s { include * }\n  }\n}",
        "workspace {\n  model {\n    u = person \"User\"\n    s = softwareSystem \"Sys\"\n    t = softwareSystem \"Extra\"\n    u -> s \"Uses\"\n  }\n  views {\n    systemContext s { include * }\n  }\n}",
        |l| l.max_nodes = 2,
    );
    assert_limit_boundary(
        DiagramLanguage::C4,
        "max_edges",
        "limit.max_edges",
        "C4Context\n  Person(u, \"User\")\n  System(a, \"A\")\n  System(b, \"B\")\n  Rel(u, a, \"1\")\n  Rel(a, b, \"2\")",
        "C4Context\n  Person(u, \"User\")\n  System(a, \"A\")\n  System(b, \"B\")\n  Rel(u, a, \"1\")\n  Rel(a, b, \"2\")\n  Rel(u, b, \"3\")",
        |l| l.max_edges = 2,
    );
    assert_limit_boundary(
        DiagramLanguage::C4,
        "max_nesting_depth",
        "limit.max_nesting_depth",
        "C4Container\n  Boundary(b1, \"B1\") {\n    Boundary(b2, \"B2\") {\n      Container(c1, \"API\", \"Rust\")\n    }\n  }",
        "C4Container\n  Boundary(b1, \"B1\") {\n    Boundary(b2, \"B2\") {\n      Boundary(b3, \"B3\") {\n        Container(c1, \"API\", \"Rust\")\n      }\n    }\n  }",
        |l| l.max_nesting_depth = 2,
    );

    // 6. D2: max_nodes, max_edges, max_nesting_depth
    assert_limit_boundary(
        DiagramLanguage::D2,
        "max_nodes",
        "limit.max_nodes",
        "a -> b -> c",
        "a -> b -> c -> d",
        |l| l.max_nodes = 3,
    );
    assert_limit_boundary(
        DiagramLanguage::D2,
        "max_edges",
        "limit.max_edges",
        "a -> b -> c",
        "a -> b -> c -> d",
        |l| l.max_edges = 2,
    );
    assert_limit_boundary(
        DiagramLanguage::D2,
        "max_nesting_depth",
        "limit.max_nesting_depth",
        "outer: {\n  inner: {\n    node: Leaf\n  }\n}",
        "outer: {\n  mid: {\n    inner: {\n      node: Leaf\n    }\n  }\n}",
        |l| l.max_nesting_depth = 2,
    );

    // 7. WaveDrom: max_nodes, max_edges, max_nesting_depth
    assert_limit_boundary(
        DiagramLanguage::WaveDrom,
        "max_nodes",
        "limit.max_nodes",
        "{\n  signal: [\n    { name: 'clk', wave: 'p...' },\n    { name: 'req', wave: '0.1.' }\n  ]\n}",
        "{\n  signal: [\n    { name: 'clk', wave: 'p...' },\n    { name: 'req', wave: '0.1.' },\n    { name: 'ack', wave: '1.0.' }\n  ]\n}",
        |l| l.max_nodes = 2,
    );
    assert_limit_boundary(
        DiagramLanguage::WaveDrom,
        "max_edges",
        "limit.max_edges",
        "{\n  signal: [\n    { name: 'clk', wave: 'p...', node: '.a..b' },\n    { name: 'req', wave: '0.1.', node: '..c..' }\n  ],\n  edge: ['a~>b']\n}",
        "{\n  signal: [\n    { name: 'clk', wave: 'p...', node: '.a..b' },\n    { name: 'req', wave: '0.1.', node: '..c..' }\n  ],\n  edge: ['a~>b', 'b->c']\n}",
        |l| l.max_edges = 1,
    );
    assert_limit_boundary(
        DiagramLanguage::WaveDrom,
        "max_nesting_depth",
        "limit.max_nesting_depth",
        "{\n  signal: [\n    ['g1', ['g2', { name: 'clk', wave: 'p..' }]]\n  ]\n}",
        "{\n  signal: [\n    ['g1', ['g2', ['g3', { name: 'clk', wave: 'p..' }]]]\n  ]\n}",
        |l| l.max_nesting_depth = 2,
    );

    // 8. svgbob: max_nodes (boxes), max_edges (non-border connector segments), max_svg_bytes
    assert_limit_boundary(
        DiagramLanguage::Svgbob,
        "max_nodes",
        "limit.max_nodes",
        "+---+   +---+\n| A |   | B |\n+---+   +---+",
        "+---+   +---+   +---+\n| A |   | B |   | C |\n+---+   +---+   +---+",
        |l| l.max_nodes = 2,
    );
    assert_limit_boundary(
        DiagramLanguage::Svgbob,
        "max_edges",
        "limit.max_edges",
        "+---+     +---+\n| A | --> | B |\n+---+     +---+",
        "+---+     +---+     +---+\n| A | --> | B | --> | C |\n+---+     +---+     +---+",
        |l| l.max_edges = 1,
    );

    // max_svg_bytes cap on diagram output
    let mut svg_cap = RenderLimits::default();
    svg_cap.max_svg_bytes = 64;
    let svg_err = render_diagram_with_limits(
        DiagramLanguage::Mermaid,
        "flowchart LR\n  A --> B",
        &DiagramRenderOptions::default(),
        &svg_cap,
    )
    .unwrap_err();
    assert_eq!(svg_err.code(), "limit_exceeded", "{svg_err}");

    // Legacy backward compatibility: `render_diagram(Dot, 2500 nodes)` still succeeds
    // under legacy MAX_DOT_NODES=4000, while `render_diagram_with_limits` rejects at 2000.
    let mut dot_2500 = String::from("digraph Big {\n");
    for i in 0..2_500 {
        use std::fmt::Write;
        let _ = writeln!(dot_2500, "  n{i};");
    }
    dot_2500.push_str("  n0 -> n1;\n}\n");
    assert!(dot_2500.len() < 64 * 1024);
    let legacy_svg = render_diagram(
        DiagramLanguage::Dot,
        &dot_2500,
        &DiagramRenderOptions::default(),
    )
    .expect("legacy render_diagram must preserve MAX_DOT_NODES = 4000");
    assert!(legacy_svg.starts_with("<svg"));
    let gated_err = render_diagram_with_limits(
        DiagramLanguage::Dot,
        &dot_2500,
        &DiagramRenderOptions::default(),
        &RenderLimits::default(),
    )
    .unwrap_err();
    assert_eq!(gated_err.code(), "limit_exceeded", "{gated_err}");

    // T6 Diagram layout work budget determinism (max_layout_work = 500 -> byte-identical Ok(svg)).
    let mut work_limits = RenderLimits::default();
    work_limits.max_layout_work = 500;

    let dense_mermaid = "\
flowchart LR
  A --> B & C & D & E
  B --> D & E & F
  C --> E & F & G
  D --> G & H
  E --> H
";
    let m1 = render_diagram_with_limits(
        DiagramLanguage::Mermaid,
        dense_mermaid,
        &DiagramRenderOptions::default(),
        &work_limits,
    )
    .unwrap();
    let m2 = render_diagram_with_limits(
        DiagramLanguage::Mermaid,
        dense_mermaid,
        &DiagramRenderOptions::default(),
        &work_limits,
    )
    .unwrap();
    assert_eq!(m1, m2);
    assert!(!m1.contains("NaN") && !m1.contains("inf"));

    let block_detour = "\
block-beta
  columns 3
  a[\"A\"] b[\"B\"] c[\"C\"]
  d[\"D\"] e[\"E\"] f[\"F\"]
  a --> f
  c --> d
  a --> d
";
    let b1 = render_diagram_with_limits(
        DiagramLanguage::Mermaid,
        block_detour,
        &DiagramRenderOptions::default(),
        &work_limits,
    )
    .unwrap();
    let b2 = render_diagram_with_limits(
        DiagramLanguage::Mermaid,
        block_detour,
        &DiagramRenderOptions::default(),
        &work_limits,
    )
    .unwrap();
    assert_eq!(b1, b2);
    assert!(!b1.contains("NaN") && !b1.contains("inf"));

    let arch_src = "\
architecture-beta
  group api[API]
  service gw(server)[Gateway] in api
  service auth(server)[Auth] in api
  service db(database)[DB]
  service cache(database)[Cache]
  gw:R -- L:auth
  auth:B -- T:db
  gw:B -- T:cache
  cache:R -- L:db
";
    let a1 = render_diagram_with_limits(
        DiagramLanguage::Mermaid,
        arch_src,
        &DiagramRenderOptions::default(),
        &work_limits,
    )
    .unwrap();
    let a2 = render_diagram_with_limits(
        DiagramLanguage::Mermaid,
        arch_src,
        &DiagramRenderOptions::default(),
        &work_limits,
    )
    .unwrap();
    assert_eq!(a1, a2);
    assert!(!a1.contains("NaN") && !a1.contains("inf"));

    let mut dot_force = String::from("graph Force {\n");
    for i in 0..15 {
        use std::fmt::Write;
        let _ = writeln!(dot_force, "  n{i} -- n{};", (i + 3) % 15);
    }
    dot_force.push_str("}\n");
    let df1 = render_diagram_with_limits(
        DiagramLanguage::Dot,
        &dot_force,
        &DiagramRenderOptions::default(),
        &work_limits,
    )
    .unwrap();
    let df2 = render_diagram_with_limits(
        DiagramLanguage::Dot,
        &dot_force,
        &DiagramRenderOptions::default(),
        &work_limits,
    )
    .unwrap();
    assert_eq!(df1, df2);
    assert!(!df1.contains("NaN") && !df1.contains("inf"));

    // T6 svgbob constructive layout work overflow returns limit_exceeded + limit.max_layout_work
    let mut bob_work = RenderLimits::default();
    bob_work.max_layout_work = 50;
    let bob_src = "+-------+     +-------+\n| Input | --> |  Out  |\n+-------+     +-------+";
    let bob_val = validate_diagram_with_limits(DiagramLanguage::Svgbob, bob_src, &bob_work);
    assert!(!bob_val.valid);
    assert_eq!(bob_val.issues[0].code, "limit_exceeded");
    assert_eq!(bob_val.issues[0].feature, Some("limit.max_layout_work"));
    let bob_err = render_diagram_with_limits(
        DiagramLanguage::Svgbob,
        bob_src,
        &DiagramRenderOptions::default(),
        &bob_work,
    )
    .unwrap_err();
    assert_eq!(bob_err.code(), "limit_exceeded");
}

#[test]
fn custom_theme_applies_across_all_diagram_languages_without_registry_mutation() {
    use charts_rs::{
        DiagramLanguage, DiagramRenderOptions, list_diagram_languages, list_theme_name,
        render_diagram, render_fingerprint, resolve_theme_value,
    };
    use std::sync::Arc;

    let fp_before = render_fingerprint();
    let themes_before = list_theme_name();

    let custom = Arc::new(
        resolve_theme_value(&serde_json::json!({
            "extends": "dark",
            "background_color": "#141923",
            "series_colors": ["#10b981", "#f59e0b", "#60a5fa"]
        }))
        .unwrap(),
    );

    let mut opts = DiagramRenderOptions::default();
    opts.theme = Some("nonexistent_when_overridden".to_string());
    opts.custom_theme = Some(Arc::clone(&custom));

    for info in list_diagram_languages() {
        let sample = match info.language {
            DiagramLanguage::Mermaid => "flowchart LR\n  A[Client] --> B[API]",
            DiagramLanguage::Dot => "digraph G {\n  A -> B;\n}",
            DiagramLanguage::Dbml => "Table users {\n  id int [pk]\n}",
            DiagramLanguage::WaveDrom => r#"{ "signal": [{ "name": "clk", "wave": "p.." }] }"#,
            DiagramLanguage::Svgbob => "+---+\n| A |\n+---+",
            DiagramLanguage::PlantUml => "@startuml\nAlice -> Bob: Hi\n@enduml",
            DiagramLanguage::C4 => {
                "workspace {\n  model {\n    u = person \"User\"\n    s = softwareSystem \"App\"\n    u -> s \"Uses\"\n  }\n  views {\n    systemContext s {\n      include *\n    }\n  }\n}"
            }
            DiagramLanguage::D2 => "a -> b: calls",
            other => panic!("unhandled language {other:?}"),
        };
        let svg = render_diagram(info.language, sample, &opts)
            .unwrap_or_else(|e| panic!("custom_theme failed for {}: {e}", info.language));
        assert!(
            svg.contains("#141923"),
            "{}: custom theme background #141923 missing in SVG",
            info.language
        );
    }

    // Mermaid themeVariables still overlay cleanly on top of custom_theme + adapters work too.
    #[cfg(feature = "mermaid")]
    {
        let pie_svg = render_diagram(
            DiagramLanguage::Mermaid,
            "pie\n  \"A\" : 60\n  \"B\" : 40",
            &opts,
        )
        .unwrap();
        assert!(
            pie_svg.contains("#141923") && pie_svg.contains("#10B981"),
            "{pie_svg}"
        );

        let tv_svg = render_diagram(
            DiagramLanguage::Mermaid,
            "%%{init: {'themeVariables': {'primaryColor': '#ec4899'}}}%%\nflowchart LR\n  A --> B",
            &opts,
        )
        .unwrap();
        assert!(tv_svg.contains("#141923"), "{tv_svg}");
    }

    assert_eq!(themes_before, list_theme_name());
    assert_eq!(fp_before, render_fingerprint());

    let custom_dark = Arc::new(
        charts_rs::resolve_dark_theme_value(&serde_json::json!({
            "extends": "dark",
            "background_color": "#0b1120"
        }))
        .unwrap(),
    );
    let mut adaptive_opts = opts;
    adaptive_opts.custom_dark_theme = Some(custom_dark);
    for info in list_diagram_languages() {
        let sample = match info.language {
            DiagramLanguage::Mermaid => "flowchart LR\n  A[Client] --> B[API]",
            DiagramLanguage::Dot => "digraph G {\n  A -> B;\n}",
            DiagramLanguage::Dbml => "Table users {\n  id int [pk]\n}",
            DiagramLanguage::WaveDrom => r#"{ "signal": [{ "name": "clk", "wave": "p.." }] }"#,
            DiagramLanguage::Svgbob => "+---+\n| A |\n+---+",
            DiagramLanguage::PlantUml => "@startuml\nAlice -> Bob: Hi\n@enduml",
            DiagramLanguage::C4 => {
                "workspace {\n  model {\n    u = person \"User\"\n    s = softwareSystem \"App\"\n    u -> s \"Uses\"\n  }\n  views {\n    systemContext s {\n      include *\n    }\n  }\n}"
            }
            DiagramLanguage::D2 => "a -> b: calls",
            other => panic!("unhandled language {other:?}"),
        };
        let svg = render_diagram(info.language, sample, &adaptive_opts)
            .unwrap_or_else(|e| panic!("custom_dark_theme failed for {}: {e}", info.language));
        assert!(
            svg.contains("@media (prefers-color-scheme: dark)")
                && svg.to_ascii_lowercase().contains("#0b1120"),
            "{}: custom dark theme styles missing:\n{svg}",
            info.language
        );
    }
    assert_eq!(themes_before, charts_rs::list_registered_themes());
    assert_eq!(fp_before, render_fingerprint());
}

#[test]
fn repair_diagram_and_with_limits_respect_feature_gates_and_limits() {
    use charts_rs::{repair_diagram, repair_diagram_with_limits};

    let sample_for = |lang: DiagramLanguage| -> &'static str {
        match lang {
            DiagramLanguage::Mermaid => "\u{feff}```mermaid\r\nflowchart LR\r\n  A --> B\r\n```",
            DiagramLanguage::Dot => "\u{feff}```dot\r\ndigraph G {\r\n  A -> B;\r\n}\r\n```",
            DiagramLanguage::Dbml => "\u{feff}```dbml\r\nTable u {\r\n  id int [pk]\r\n}\r\n```",
            DiagramLanguage::WaveDrom => {
                "\u{feff}```json\r\n{\"signal\": [{\"name\": \"clk\", \"wave\": \"p..\"}]}\r\n```"
            }
            DiagramLanguage::Svgbob => "\u{feff}```bob\r\n+---+\r\n| A |\r\n+---+\r\n```",
            DiagramLanguage::PlantUml => {
                "\u{feff}```puml\r\n@startuml\r\nA -> B: hi\r\n@enduml\r\n```"
            }
            DiagramLanguage::C4 => {
                "\u{feff}```structurizr\r\nworkspace {\r\n  model {\r\n    u = person \"User\"\r\n  }\r\n}\r\n```"
            }
            DiagramLanguage::D2 => "\u{feff}```d2\r\nA -> B\r\n```",
            _ => unreachable!("unhandled DiagramLanguage {lang}"),
        }
    };

    let languages = [
        (DiagramLanguage::Mermaid, cfg!(feature = "mermaid")),
        (DiagramLanguage::Dot, cfg!(feature = "dot")),
        (DiagramLanguage::Dbml, cfg!(feature = "dbml")),
        (DiagramLanguage::WaveDrom, cfg!(feature = "wavedrom")),
        (DiagramLanguage::Svgbob, cfg!(feature = "svgbob")),
        (DiagramLanguage::PlantUml, cfg!(feature = "plantuml")),
        (DiagramLanguage::C4, cfg!(feature = "c4")),
        (DiagramLanguage::D2, cfg!(feature = "d2")),
    ];

    for (lang, enabled) in languages {
        let raw = sample_for(lang);
        let outcome = repair_diagram(lang, raw);
        let outcome_limits = repair_diagram_with_limits(lang, raw, &RenderLimits::default());
        assert_eq!(outcome.source, outcome_limits.source);
        assert_eq!(outcome.applied_fixes, outcome_limits.applied_fixes);

        if enabled {
            assert!(
                outcome.applied_fixes.iter().any(|f| f.code == "strip_bom")
                    && outcome
                        .applied_fixes
                        .iter()
                        .any(|f| f.code == "normalize_crlf")
                    && outcome
                        .applied_fixes
                        .iter()
                        .any(|f| f.code == "strip_markdown_fence"),
                "{lang}: expected BOM/CRLF/fence repairs, got {:?}",
                outcome.applied_fixes
            );
            assert!(
                outcome
                    .remaining
                    .iter()
                    .all(|d| d.severity != DiagramSeverity::Error),
                "{lang}: unexpected remaining errors: {:?}",
                outcome.remaining
            );
            // Repaired source should be idempotent and render cleanly.
            let second = repair_diagram(lang, &outcome.source);
            assert!(
                second.applied_fixes.is_empty(),
                "{lang}: repair was not idempotent: {:?}",
                second.applied_fixes
            );
            assert!(
                charts_rs::render_diagram(lang, &outcome.source, &DiagramRenderOptions::default(),)
                    .is_ok()
            );

            let mut tiny_limits = RenderLimits::default();
            tiny_limits.max_diagram_source = 4;
            let limited = repair_diagram_with_limits(lang, raw, &tiny_limits);
            assert!(
                limited
                    .remaining
                    .iter()
                    .any(|d| d.code == "limit_exceeded" || d.code == "input_too_large"),
                "{lang}: expected limit diagnostic, got {:?}",
                limited.remaining
            );
        } else {
            assert!(
                outcome
                    .remaining
                    .iter()
                    .any(|d| d.code == "feature_disabled"),
                "{lang}: expected feature_disabled diagnostic, got {:?}",
                outcome.remaining
            );
        }
    }

    // PlantUML C4 stdlib should succeed via `DiagramLanguage::PlantUml` when
    // `c4` is enabled and return `feature_disabled` when `c4` is disabled.
    #[cfg(feature = "plantuml")]
    {
        let puml_c4 = "@startuml\n!include <C4/C4_Context>\nPerson(u, \"User\")\n@enduml";
        #[cfg(feature = "c4")]
        {
            assert!(validate_diagram(DiagramLanguage::PlantUml, puml_c4).valid);
            let svg = render_diagram(
                DiagramLanguage::PlantUml,
                puml_c4,
                &DiagramRenderOptions::default(),
            )
            .unwrap();
            assert!(svg.starts_with("<svg") && svg.ends_with("</svg>"));
        }
        #[cfg(not(feature = "c4"))]
        {
            let v = validate_diagram(DiagramLanguage::PlantUml, puml_c4);
            assert!(!v.valid);
            assert!(
                v.issues.iter().any(|d| d.code == "feature_disabled"),
                "{:?}",
                v.issues
            );
            let err = render_diagram(
                DiagramLanguage::PlantUml,
                puml_c4,
                &DiagramRenderOptions::default(),
            )
            .unwrap_err();
            assert_eq!(err.code(), "feature_disabled");
            assert!(err.to_string().contains("plantuml"));
        }
    }
}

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
fn parse_rgb(raw: &str) -> Color {
    let trimmed = raw.trim();
    if let Some(inner) = trimmed
        .strip_prefix("rgb(")
        .and_then(|s| s.strip_suffix(')'))
    {
        let parts: Vec<u8> = inner
            .split(',')
            .filter_map(|p| p.trim().parse::<u8>().ok())
            .collect();
        if parts.len() >= 3 {
            return Color::from((parts[0], parts[1], parts[2]));
        }
    }
    Color::from(trimmed)
}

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
fn channel_lum(c: u8) -> f32 {
    let s = c as f32 / 255.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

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
fn wcag_contrast(a: Color, b: Color) -> f32 {
    let la = 0.2126 * channel_lum(a.r) + 0.7152 * channel_lum(a.g) + 0.0722 * channel_lum(a.b);
    let lb = 0.2126 * channel_lum(b.r) + 0.7152 * channel_lum(b.g) + 0.0722 * channel_lum(b.b);
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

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
fn find_attr<'a>(tag: &'a str, key: &str) -> Option<&'a str> {
    let pat = format!("{key}=\"");
    let mut search_from = 0;
    while let Some(rel) = tag[search_from..].find(&pat) {
        let abs = search_from + rel;
        if abs == 0 || tag.as_bytes()[abs - 1].is_ascii_whitespace() {
            let start = abs + pat.len();
            let end = start + tag[start..].find('"')?;
            return Some(&tag[start..end]);
        }
        search_from = abs + pat.len();
    }
    None
}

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
fn extract_text_fill(svg: &str, needle: &str) -> Color {
    let pos = svg
        .find(&format!(">{needle}</text>"))
        .or_else(|| svg.find(&format!(">{needle}</tspan>")))
        .unwrap_or_else(|| panic!("missing `{needle}` in SVG: {svg}"));
    let tag_start = svg[..pos]
        .rfind("<text")
        .unwrap_or_else(|| panic!("missing `<text` before `{needle}`"));
    let text_tag = &svg[tag_start..pos];
    if let Some(raw) = find_attr(text_tag, "fill") {
        return parse_rgb(raw);
    }
    let mut scan = &svg[..tag_start];
    while let Some(g_pos) = scan.rfind("<g") {
        if let Some(g_end) = scan[g_pos..].find('>') {
            let g_tag = &scan[g_pos..g_pos + g_end];
            if let Some(raw) = find_attr(g_tag, "fill") {
                return parse_rgb(raw);
            }
        }
        scan = &scan[..g_pos];
    }
    panic!("missing fill attribute for `{needle}` in SVG: {text_tag}");
}

#[cfg(all(
    feature = "mermaid",
    feature = "dot",
    feature = "dbml",
    feature = "wavedrom",
    feature = "svgbob",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
#[test]
fn all_eight_diagram_languages_flip_header_contrast_on_background_polarity_change() {
    use charts_rs::render_chart_from_value;
    use serde_json::json;

    let cases = [
        ("mermaid", "flowchart LR\n  A --> B"),
        ("dot", "digraph G { A -> B; }"),
        ("dbml", "Table users { id int [pk] }"),
        (
            "wavedrom",
            r#"{ "signal": [{ "name": "clk", "wave": "p.." }] }"#,
        ),
        ("svgbob", "+---+\n| A |\n+---+"),
        ("plantuml", "@startuml\nAlice -> Bob : hi\n@enduml"),
        (
            "c4",
            "C4Context\n  Person(u, \"User\")\n  System(s, \"Sys\")\n  Rel(u, s, \"Uses\")",
        ),
        ("d2", "a -> b"),
    ];

    let dark_bg = Color::from("#0f172a");
    let light_bg = Color::from("#ffffff");

    for (chart_type, src) in cases {
        let dark_svg = render_chart_from_value(
            chart_type,
            &json!({
                "theme": "light",
                "background_color": "#0f172a",
                "title_text": "Header Contrast",
                "sub_title_text": "Sub Contrast",
                "source": src,
            }),
        )
        .unwrap_or_else(|e| panic!("{chart_type} dark-bg render failed: {e}"));
        for label in ["Header Contrast", "Sub Contrast"] {
            let fg = extract_text_fill(&dark_svg, label);
            let ratio = wcag_contrast(fg, dark_bg);
            assert!(
                ratio >= 4.5,
                "{chart_type} `{label}` on dark bg contrast {ratio:.2} < 4.5 (fg={fg:?})"
            );
        }

        let light_svg = render_chart_from_value(
            chart_type,
            &json!({
                "theme": "dark",
                "background_color": "#ffffff",
                "title_text": "Header Contrast",
                "sub_title_text": "Sub Contrast",
                "source": src,
            }),
        )
        .unwrap_or_else(|e| panic!("{chart_type} light-bg render failed: {e}"));
        for label in ["Header Contrast", "Sub Contrast"] {
            let fg = extract_text_fill(&light_svg, label);
            let ratio = wcag_contrast(fg, light_bg);
            assert!(
                ratio >= 4.5,
                "{chart_type} `{label}` on light bg contrast {ratio:.2} < 4.5 (fg={fg:?})"
            );
        }

        let explicit_svg = render_chart_from_value(
            chart_type,
            &json!({
                "theme": "light",
                "background_color": "#0f172a",
                "title_text": "Header Contrast",
                "sub_title_text": "Sub Contrast",
                "title_font_color": "#ff00aa",
                "source": src,
            }),
        )
        .unwrap_or_else(|e| panic!("{chart_type} explicit title color failed: {e}"));
        assert_eq!(
            extract_text_fill(&explicit_svg, "Header Contrast"),
            Color::from("#ff00aa"),
            "{chart_type} must preserve explicit title_font_color"
        );
    }

    // Inline background polarity triggers under `theme: "light"` without JSON background_color.
    let dot_inline_svg = render_chart_from_value(
        "dot",
        &json!({
            "theme": "light",
            "title_text": "Header Contrast",
            "sub_title_text": "Sub Contrast",
            "source": "digraph G { bgcolor=\"#0f172a\"; a -> b; }",
        }),
    )
    .unwrap();
    for label in ["Header Contrast", "Sub Contrast"] {
        let fg = extract_text_fill(&dot_inline_svg, label);
        let ratio = wcag_contrast(fg, dark_bg);
        assert!(
            ratio >= 4.5,
            "DOT inline dark bgcolor `{label}` contrast {ratio:.2} < 4.5 (fg={fg:?})"
        );
    }

    let wd_skin_bg = Color::from((24, 24, 28));
    let wd_inline_svg = render_chart_from_value(
        "wavedrom",
        &json!({
            "theme": "light",
            "title_text": "Header Contrast",
            "sub_title_text": "Sub Contrast",
            "source": r#"{ "signal": [{ "name": "clk", "wave": "p.." }], "config": { "skin": "dark" } }"#,
        }),
    )
    .unwrap();
    for label in ["Header Contrast", "Sub Contrast"] {
        let fg = extract_text_fill(&wd_inline_svg, label);
        let ratio = wcag_contrast(fg, wd_skin_bg);
        assert!(
            ratio >= 4.5,
            "WaveDrom inline dark skin `{label}` contrast {ratio:.2} < 4.5 (fg={fg:?})"
        );
    }
}

#[cfg(feature = "mermaid")]
#[test]
fn mermaid_default_init_directive_honors_dark_and_pinning_light_overrides() {
    let dark_src = "%%{init: {'theme': 'dark'}}%%\ngraph TD\n  A --> B";
    let free_svg = diagram_to_svg(DiagramLanguage::Mermaid, dark_src).unwrap();
    let opt_svg = render_diagram(
        DiagramLanguage::Mermaid,
        dark_src,
        &DiagramRenderOptions::default(),
    )
    .unwrap();
    for svg in [&free_svg, &opt_svg] {
        assert!(
            svg.to_ascii_lowercase().contains("#100c2a"),
            "expected dark theme background from %%{{init}}%% directive:\n{svg}"
        );
    }

    let pinned_light =
        diagram_to_svg_with_theme(DiagramLanguage::Mermaid, dark_src, "light").unwrap();
    let lower_light = pinned_light.to_ascii_lowercase();
    assert!(
        !lower_light.contains("#100c2a")
            && (lower_light.contains("#fff") || lower_light.contains("#ffffff")),
        "explicit \"light\" pinning must override %%{{init}}%% dark theme:\n{pinned_light}"
    );
}

#[cfg(feature = "d2")]
fn find_css_class_fill(css: &str, classes: &str) -> Option<Color> {
    for cls in classes.split_whitespace() {
        let sel = format!(".{cls}{{");
        if let Some(c_pos) = css.find(&sel) {
            let body = &css[c_pos + sel.len()..];
            let end = body.find('}').unwrap_or(body.len());
            for decl in body[..end].split(';') {
                if let Some(val) = decl.trim().strip_prefix("fill:") {
                    return Some(parse_rgb(val.trim()));
                }
            }
        }
    }
    None
}

#[cfg(feature = "d2")]
fn extract_adaptive_text_fills(svg: &str, needle: &str) -> (Color, Color) {
    let media_pos = svg
        .find("@media (prefers-color-scheme: dark)")
        .unwrap_or_else(|| panic!("missing dark media query in SVG:\n{svg}"));
    let style_start = svg[..media_pos].rfind("<style").unwrap_or(0);
    let style_end = svg[media_pos..]
        .find("</style>")
        .map(|o| media_pos + o)
        .unwrap_or(svg.len());
    let light_css = &svg[style_start..media_pos];
    let dark_css = &svg[media_pos..style_end];

    let pos = svg
        .find(&format!(">{needle}</text>"))
        .or_else(|| svg.find(&format!(">{needle}</tspan>")))
        .unwrap_or_else(|| panic!("missing `{needle}` in SVG:\n{svg}"));
    let tag_start = svg[..pos]
        .rfind("<text")
        .unwrap_or_else(|| panic!("missing `<text` before `{needle}`"));
    let text_tag = &svg[tag_start..pos];

    let light_fill = find_attr(text_tag, "fill")
        .map(parse_rgb)
        .or_else(|| {
            find_attr(text_tag, "class").and_then(|cls| find_css_class_fill(light_css, cls))
        })
        .unwrap_or_else(|| extract_text_fill(svg, needle));
    let dark_fill = find_attr(text_tag, "class")
        .and_then(|cls| find_css_class_fill(dark_css, cls))
        .unwrap_or(light_fill);
    (light_fill, dark_fill)
}

#[cfg(feature = "d2")]
#[test]
fn d2_translucent_background_composites_before_polarity_for_light_and_dark_theme() {
    use charts_rs::render_chart_from_value;
    use serde_json::json;

    let tint_svg = render_chart_from_value(
        "d2",
        &json!({
            "background_color": "#00000010",
            "title_text": "Tint Title",
            "source": "alpha -> beta: link"
        }),
    )
    .unwrap();
    let lower = tint_svg.to_ascii_lowercase();
    assert!(
        !lower.contains("#ebf0f8"),
        "light-theme 6% black tint must not flip foreground to near-white:\n{tint_svg}"
    );
    let eff_light_bg = Color::from((239, 239, 239));
    for label in ["Tint Title", "alpha", "link"] {
        let fg = extract_text_fill(&tint_svg, label);
        assert!(
            !fg.is_light(),
            "expected dark ink for `{label}` on #00000010, got {fg:?}"
        );
        let ratio = wcag_contrast(fg, eff_light_bg);
        assert!(
            ratio >= 4.5,
            "`{label}` contrast {ratio:.2} < 4.5 on #EFEFEF (fg={fg:?})"
        );
    }

    let adaptive_svg = render_chart_from_value(
        "d2",
        &json!({
            "background_color": "rgba(255, 255, 255, 0.05)",
            "dark_theme": "dark",
            "title_text": "Adaptive Translucent",
            "source": "alpha -> beta: link"
        }),
    )
    .unwrap();
    let eff_dark_bg = Color::from((28, 24, 53));
    for label in ["Adaptive Translucent", "alpha", "link"] {
        let (light_fg, dark_fg) = extract_adaptive_text_fills(&adaptive_svg, label);
        assert!(
            !light_fg.is_light(),
            "expected dark ink in light pass for `{label}`, got {light_fg:?}"
        );
        assert!(
            dark_fg.is_light(),
            "expected light ink in dark-mode @media for `{label}`, got {dark_fg:?} in:\n{adaptive_svg}"
        );
        let ratio = wcag_contrast(dark_fg, eff_dark_bg);
        assert!(
            ratio >= 4.5,
            "dark-mode `{label}` contrast {ratio:.2} < 4.5 against #1C1835 (fg={dark_fg:?})"
        );
    }
}

#[cfg(feature = "mermaid")]
#[test]
fn mermaid_translucent_background_keeps_dark_readable_ink_across_engines_and_adapters() {
    use charts_rs::render_chart_from_value;
    use serde_json::json;

    let eff_light_bg = Color::from((239, 239, 239));

    let flow_svg = render_chart_from_value(
        "mermaid",
        &json!({
            "background_color": "#00000010",
            "title_text": "Mermaid Tint",
            "source": "flowchart LR\n  A[Alpha] -->|go| B[Beta]"
        }),
    )
    .unwrap();
    assert!(
        !flow_svg.to_ascii_lowercase().contains("#ebf0f8"),
        "Mermaid #00000010 must not flip foreground to #ebf0f8:\n{flow_svg}"
    );
    for label in ["Mermaid Tint", "Alpha", "go"] {
        let fg = extract_text_fill(&flow_svg, label);
        assert!(
            !fg.is_light(),
            "expected dark ink for `{label}`, got {fg:?}"
        );
        let ratio = wcag_contrast(fg, eff_light_bg);
        assert!(ratio >= 4.5, "`{label}` contrast {ratio:.2} < 4.5");
    }

    let init_svg = render_chart_from_value(
        "mermaid",
        &json!({
            "title_text": "Init Tint",
            "source": "%%{init: {'themeVariables': {'background': '#00000010'}}}%%\nflowchart LR\n  A[Alpha] --> B[Beta]"
        }),
    )
    .unwrap();
    for label in ["Init Tint", "Alpha"] {
        let fg = extract_text_fill(&init_svg, label);
        assert!(
            !fg.is_light(),
            "expected dark ink for `{label}` under themeVariables background, got {fg:?}"
        );
    }

    let pie_svg = render_chart_from_value(
        "mermaid",
        &json!({
            "background_color": "#00000010",
            "source": "pie title Tint Pie\n  \"A\" : 60\n  \"B\" : 40"
        }),
    )
    .unwrap();
    let pie_fg = extract_text_fill(&pie_svg, "Tint Pie");
    assert!(
        !pie_fg.is_light() && wcag_contrast(pie_fg, eff_light_bg) >= 4.5,
        "expected readable dark title on Mermaid pie #00000010, got {pie_fg:?}"
    );
}

#[cfg(feature = "d2")]
#[test]
fn d2_midtone_background_enforces_wcag_contrast_and_preserves_explicit_override() {
    use charts_rs::render_chart_from_value;
    use serde_json::json;

    let mid = Color::from("#828282");
    let svg = render_chart_from_value(
        "d2",
        &json!({
            "background_color": "#828282",
            "title_text": "Midtone Title",
            "sub_title_text": "Midtone Sub",
            "source": "plain: Plain Label\nplain.shape: text\na -> b: Edge Label"
        }),
    )
    .unwrap();
    for label in ["Midtone Title", "Midtone Sub", "Plain Label", "Edge Label"] {
        let fg = extract_text_fill(&svg, label);
        let ratio = wcag_contrast(fg, mid);
        assert!(
            ratio >= 3.5,
            "`{label}` contrast {ratio:.2} < 3.5 against #828282 (fg={fg:?})"
        );
    }

    let explicit_svg = render_chart_from_value(
        "d2",
        &json!({
            "background_color": "#828282",
            "title_text": "Explicit Title",
            "sub_title_text": "Auto Sub",
            "title_font_color": "#ff00aa",
            "source": "a -> b: Edge Label"
        }),
    )
    .unwrap();
    assert_eq!(
        extract_text_fill(&explicit_svg, "Explicit Title"),
        Color::from("#ff00aa")
    );
    for label in ["Auto Sub", "Edge Label"] {
        let fg = extract_text_fill(&explicit_svg, label);
        let ratio = wcag_contrast(fg, mid);
        assert!(
            ratio >= 3.5,
            "`{label}` contrast {ratio:.2} < 3.5 against #828282 (fg={fg:?})"
        );
    }
}

#[cfg(feature = "plantuml")]
#[test]
fn plantuml_translucent_and_midtone_backgrounds_preserve_readable_contrast() {
    use charts_rs::render_chart_from_value;
    use serde_json::json;

    let tint_svg = render_chart_from_value(
        "plantuml",
        &json!({
            "background_color": "#00000010",
            "title_text": "Puml Tint",
            "source": "@startuml\nAlice -> Bob : ping\n@enduml"
        }),
    )
    .unwrap();
    let eff_light_bg = Color::from((239, 239, 239));
    for label in ["Puml Tint", "ping"] {
        let fg = extract_text_fill(&tint_svg, label);
        assert!(
            !fg.is_light() && wcag_contrast(fg, eff_light_bg) >= 4.5,
            "expected readable dark ink for `{label}`, got {fg:?}"
        );
    }

    let mid = Color::from("#828282");
    let mid_svg = render_chart_from_value(
        "plantuml",
        &json!({
            "background_color": "#828282",
            "title_text": "Puml Midtone",
            "source": "@startuml\nAlice -> Bob : ping\n@enduml"
        }),
    )
    .unwrap();
    for label in ["Puml Midtone", "ping"] {
        let fg = extract_text_fill(&mid_svg, label);
        let ratio = wcag_contrast(fg, mid);
        assert!(
            ratio >= 3.5,
            "`{label}` contrast {ratio:.2} < 3.5 against #828282 (fg={fg:?})"
        );
    }
}

#[cfg(feature = "mermaid")]
#[test]
fn er_custom_dark_fill_header_contrast_when_node_and_body_text_match() {
    let svg = diagram_to_svg(
        DiagramLanguage::Mermaid,
        "erDiagram\n  USERS {\n    int id PK\n  }\n  style USERS fill:#111827\n",
    )
    .expect("erDiagram with dark fill should render");
    let fg = extract_text_fill(&svg, "USERS");
    let ratio = wcag_contrast(fg, Color::from("#111827"));
    assert!(
        fg.is_light() && ratio >= 3.5,
        "expected readable light header text over #111827 fill, got {fg:?} (contrast={ratio:.2})"
    );
}
