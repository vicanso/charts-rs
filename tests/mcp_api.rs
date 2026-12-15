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

use charts_rs::{
    Error, THEME_ANT, THEME_CHALK, THEME_DARK, THEME_GRAFANA, THEME_LIGHT, THEME_SHADCN,
    THEME_SHINE, THEME_VINTAGE, THEME_WALDEN, THEME_WESTEROS, chart_json_schema, get_theme,
    list_chart_types, list_themes, render_chart_from_json,
};
use std::collections::HashSet;

#[test]
fn list_chart_types_is_complete_sorted_and_unique() {
    let types = list_chart_types();
    let expected_len = 33
        + usize::from(cfg!(feature = "mermaid"))
        + usize::from(cfg!(feature = "dot"))
        + usize::from(cfg!(feature = "wavedrom"))
        + usize::from(cfg!(feature = "svgbob"))
        + usize::from(cfg!(feature = "c4"))
        + usize::from(cfg!(feature = "dbml"))
        + usize::from(cfg!(feature = "plantuml"))
        + usize::from(cfg!(feature = "d2"));
    assert_eq!(types.len(), expected_len, "chart types: {types:?}");

    let unique: HashSet<&str> = types.iter().copied().collect();
    assert_eq!(unique.len(), types.len(), "duplicate chart type in list");

    let mut sorted = types.to_vec();
    sorted.sort_unstable();
    assert_eq!(types, sorted.as_slice(), "chart types should be sorted");

    assert!(types.contains(&"bar"));
    assert!(types.contains(&"multi"));
    assert_eq!(types.contains(&"mermaid"), cfg!(feature = "mermaid"));
    assert_eq!(types.contains(&"dot"), cfg!(feature = "dot"));
    assert_eq!(types.contains(&"wavedrom"), cfg!(feature = "wavedrom"));
    assert_eq!(types.contains(&"svgbob"), cfg!(feature = "svgbob"));
    assert_eq!(types.contains(&"c4"), cfg!(feature = "c4"));
    assert_eq!(types.contains(&"dbml"), cfg!(feature = "dbml"));
    assert_eq!(types.contains(&"plantuml"), cfg!(feature = "plantuml"));
    assert_eq!(types.contains(&"d2"), cfg!(feature = "d2"));
}

#[test]
fn list_themes_matches_all_builtin_constants() {
    let themes = list_themes();
    let expected = [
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
    assert_eq!(themes.len(), expected.len());
    for name in expected {
        assert!(
            themes.contains(&name),
            "missing built-in theme `{name}` in list_themes()"
        );
        // Ensure get_theme resolves without falling back unexpectedly.
        let _ = get_theme(name);
    }
}

#[test]
fn chart_json_schema_is_valid_draft_2020_12_for_every_chart_type() {
    let themes: Vec<serde_json::Value> = list_themes()
        .iter()
        .map(|t| serde_json::Value::String((*t).to_string()))
        .collect();

    for &chart_type in list_chart_types() {
        let schema = chart_json_schema(chart_type)
            .unwrap_or_else(|e| panic!("chart_json_schema({chart_type}) failed: {e}"));

        assert_eq!(
            schema["$schema"], "https://json-schema.org/draft/2020-12/schema",
            "{chart_type}: missing Draft 2020-12 $schema"
        );
        assert_eq!(schema["type"], "object", "{chart_type}: root type");
        assert_eq!(
            schema["additionalProperties"], false,
            "{chart_type}: additionalProperties"
        );
        assert!(
            schema["description"]
                .as_str()
                .is_some_and(|s| !s.is_empty()),
            "{chart_type}: missing description"
        );
        let props = schema["properties"]
            .as_object()
            .unwrap_or_else(|| panic!("{chart_type}: properties must be an object"));
        assert!(!props.is_empty(), "{chart_type}: empty properties");

        // Every chart accepts `theme`, either a registered theme name or an inline theme object.
        let theme_prop = props
            .get("theme")
            .unwrap_or_else(|| panic!("{chart_type}: missing `theme` property"));
        let one_of = theme_prop["oneOf"]
            .as_array()
            .unwrap_or_else(|| panic!("{chart_type}: `theme` schema must use oneOf: {theme_prop}"));
        assert_eq!(one_of.len(), 2, "{chart_type}: theme oneOf len");
        assert_eq!(
            one_of[0]["enum"].as_array(),
            Some(&themes),
            "{chart_type}: theme enum should match list_themes()"
        );
        assert_eq!(one_of[1]["type"], "object", "{chart_type}: theme object");
        assert!(
            one_of[1]["properties"]["background_color"].is_object(),
            "{chart_type}: inline theme object should list theme fields"
        );
    }

    // Recursive tree schemas expose `$defs.tree_node`.
    for tree_type in ["sunburst", "tree", "treemap"] {
        let schema = chart_json_schema(tree_type).unwrap();
        assert!(
            schema["$defs"]["tree_node"]["properties"]["children"]["items"]["$ref"]
                == "#/$defs/tree_node",
            "{tree_type}: missing recursive tree_node $ref"
        );
    }

    // MultiChart child_charts carries enum of child chart types.
    let multi = chart_json_schema("multi").unwrap();
    let child_types = multi["properties"]["child_charts"]["items"]["properties"]["type"]["enum"]
        .as_array()
        .expect("multi.child_charts.items.properties.type.enum");
    assert!(child_types.iter().any(|v| v == "bar"));
    assert!(!child_types.iter().any(|v| v == "multi"));

    #[cfg(feature = "mermaid")]
    {
        let mermaid = chart_json_schema("mermaid").unwrap();
        assert_eq!(mermaid["required"], serde_json::json!(["source"]));
        assert_eq!(mermaid["properties"]["allow_links"]["type"], "boolean");
    }

    #[cfg(feature = "dot")]
    {
        let dot = chart_json_schema("dot").unwrap();
        assert_eq!(dot["required"], serde_json::json!(["source"]));
        assert_eq!(dot["properties"]["allow_links"]["type"], "boolean");
    }

    #[cfg(feature = "wavedrom")]
    {
        let wd = chart_json_schema("wavedrom").unwrap();
        assert_eq!(wd["required"], serde_json::json!(["source"]));
        assert_eq!(wd["properties"]["allow_links"]["type"], "boolean");
    }

    #[cfg(feature = "svgbob")]
    {
        let bob = chart_json_schema("svgbob").unwrap();
        assert_eq!(bob["required"], serde_json::json!(["source"]));
        assert_eq!(bob["properties"]["allow_links"]["type"], "boolean");
    }

    #[cfg(feature = "c4")]
    {
        let c4 = chart_json_schema("c4").unwrap();
        assert_eq!(c4["required"], serde_json::json!(["source"]));
        assert_eq!(c4["properties"]["allow_links"]["type"], "boolean");
    }

    #[cfg(feature = "dbml")]
    {
        let dbml = chart_json_schema("dbml").unwrap();
        assert_eq!(dbml["required"], serde_json::json!(["source"]));
        assert_eq!(dbml["properties"]["allow_links"]["type"], "boolean");
    }

    #[cfg(feature = "plantuml")]
    {
        let puml = chart_json_schema("plantuml").unwrap();
        assert_eq!(puml["required"], serde_json::json!(["source"]));
        assert_eq!(puml["properties"]["allow_links"]["type"], "boolean");
    }

    #[cfg(feature = "d2")]
    {
        let d2 = chart_json_schema("d2").unwrap();
        assert_eq!(d2["required"], serde_json::json!(["source"]));
        assert_eq!(d2["properties"]["allow_links"]["type"], "boolean");
    }
}

#[test]
fn unknown_chart_type_returns_params_error_listing_valid_types() {
    for err in [
        chart_json_schema("not_a_chart").unwrap_err(),
        render_chart_from_json("not_a_chart", "{}").unwrap_err(),
    ] {
        match err {
            Error::Params { message } => {
                assert!(message.contains("not_a_chart"), "{message}");
                assert!(message.contains("bar"), "{message}");
                assert!(message.contains("waterfall"), "{message}");
            }
            other => panic!("expected Error::Params, got {other:?}"),
        }
    }
}

#[test]
fn render_chart_from_json_works_for_every_chart_type() {
    let manifest_dir = env!("CARGO_MANIFEST_DIR");

    let fixture_for = |chart_type: &str| -> String {
        let asset_path = match chart_type {
            "bar" => Some("asset/bar_chart/stack_percent.json"),
            "bullet" => Some("asset/bullet_chart/basic.json"),
            "chord" => Some("asset/chord_chart/basic.json"),
            #[cfg(feature = "dot")]
            "dot" => Some("asset/dot_chart/digraph_architecture.json"),
            "gantt" => Some("asset/gantt_chart/basic.json"),
            "gauge" => Some("asset/gauge_chart/segments.json"),
            "graph" => Some("asset/graph_chart/integration.json"),
            "heatmap" => Some("asset/heatmap_chart/scale.json"),
            "histogram" => Some("asset/histogram_chart/basic.json"),
            "line" => Some("asset/line_chart/step.json"),
            "lines" => Some("asset/lines_chart/flows.json"),
            "map" => Some("asset/map_chart/basic.json"),
            #[cfg(feature = "mermaid")]
            "mermaid" => Some("asset/mermaid_chart/flowchart.json"),
            "multi" => Some("asset/multi_chart/aligned.json"),
            "parallel" => Some("asset/parallel_chart/integration.json"),
            "pie" => Some("asset/pie_chart/half.json"),
            "polar_bar" => Some("asset/polar_bar_chart/basic.json"),
            "sankey" => Some("asset/sankey_chart/integration.json"),
            "scatter" => Some("asset/scatter_chart/bubble.json"),
            "stat" => Some("asset/stat_chart/basic.json"),
            "table" => Some("asset/table_chart/sparkline.json"),
            "theme_river" => Some("asset/theme_river_chart/integration.json"),
            "timeline" => Some("asset/timeline_chart/basic.json"),
            "venn" => Some("asset/venn_chart/basic.json"),
            "word_cloud" => Some("asset/word_cloud_chart/basic.json"),
            "tree" => Some("asset/tree_chart/integration.json"),
            _ => None,
        };
        if let Some(rel) = asset_path {
            return std::fs::read_to_string(format!("{manifest_dir}/{rel}"))
                .unwrap_or_else(|e| panic!("failed to read {rel}: {e}"));
        }
        match chart_type {
            "box_plot" => r#"{"x_axis_data":["A","B"],"box_series":[{"name":"S","data":[[1,2,3,4,5],[2,4,6,8,10]]}]}"#.to_string(),
            "calendar" => r#"{"start_date":"2024-01-01","end_date":"2024-03-31","data":[["2024-01-10",5],["2024-02-14",12]]}"#.to_string(),
            "candlestick" => r#"{"x_axis_data":["D1","D2"],"series_list":[{"name":"K","data":[10,15,8,18,15,12,11,17]}]}"#.to_string(),
            "funnel" => r#"{"series_list":[{"name":"Visit","data":[100]},{"name":"Buy","data":[30]}]}"#.to_string(),
            "horizontal_bar" => r#"{"x_axis_data":["A","B"],"series_list":[{"name":"S","data":[10,25]}]}"#.to_string(),
            "radar" => r#"{"indicators":[{"name":"A","max":100},{"name":"B","max":100},{"name":"C","max":100}],"series_list":[{"name":"S","data":[80,60,90]}]}"#.to_string(),
            "sunburst" => r#"{"series_data":[{"name":"Root","children":[{"name":"A","value":3},{"name":"B","value":2}]}]}"#.to_string(),
            "treemap" => r#"{"series_data":[{"name":"A","value":60},{"name":"B","value":40}]}"#.to_string(),
            "waterfall" => r#"{"x_axis_data":["Start","Up","Down","End"],"data":[[100,false],[40,false],[-20,false],[120,true]]}"#.to_string(),
            #[cfg(feature = "wavedrom")]
            "wavedrom" => r#"{"source":"{ \"signal\": [{ \"name\": \"clk\", \"wave\": \"p..\" }] }"}"#.to_string(),
            #[cfg(feature = "svgbob")]
            "svgbob" => r#"{"source":"+---+\n| A |\n+---+"}"#.to_string(),
            #[cfg(feature = "c4")]
            "c4" => r#"{"source":"C4Context\n  Person(u, \"User\")\n  System(s, \"App\")\n  Rel(u, s, \"Uses\")"}"#.to_string(),
            #[cfg(feature = "dbml")]
            "dbml" => r#"{"source":"Table users { id int [pk] }"}"#.to_string(),
            #[cfg(feature = "plantuml")]
            "plantuml" => r#"{"source":"@startuml\nAlice -> Bob : Hi\n@enduml"}"#.to_string(),
            #[cfg(feature = "d2")]
            "d2" => r#"{"source":"a -> b: hello"}"#.to_string(),
            other => panic!("missing fixture for chart type `{other}`"),
        }
    };

    for &chart_type in list_chart_types() {
        let json = fixture_for(chart_type);
        let svg = render_chart_from_json(chart_type, &json)
            .unwrap_or_else(|e| panic!("render_chart_from_json({chart_type}) failed: {e}"));
        assert!(
            svg.starts_with("<svg"),
            "{chart_type}: output did not start with <svg"
        );
        assert!(
            svg.ends_with("</svg>"),
            "{chart_type}: output did not end with </svg>"
        );
    }
}

#[cfg(feature = "mermaid")]
#[test]
fn mermaid_capabilities_matches_renderer_and_serializes_to_json() {
    use charts_rs::{mermaid_capabilities, mermaid_validate};

    let caps = mermaid_capabilities();
    let json = serde_json::to_value(&caps).expect("MermaidCapabilities must serialize to JSON");
    let expected_diagrams = if cfg!(feature = "c4") { 26 } else { 21 };
    assert_eq!(caps.supported_diagrams.len(), expected_diagrams);
    assert_eq!(caps.diagram_aliases.len(), 10);
    assert!(
        json["supported_diagrams"]
            .as_array()
            .is_some_and(|a| a.len() == expected_diagrams)
    );
    assert!(
        json["diagram_aliases"]
            .as_array()
            .is_some_and(|a| a.len() == 10)
    );
    assert!(
        json["unsupported_diagrams"]
            .as_array()
            .is_some_and(|a| !a.is_empty())
    );
    assert!(json["v11_shapes"].as_array().is_some_and(|a| !a.is_empty()));
    assert!(
        json["init_config_keys"]
            .as_array()
            .is_some_and(|a| !a.is_empty())
    );
    assert!(json["features"].as_array().is_some_and(|a| !a.is_empty()));
    assert!(
        json["limitations"]
            .as_array()
            .is_some_and(|a| !a.is_empty())
    );

    for &(_, canonical) in caps.diagram_aliases {
        assert!(
            caps.supported_diagrams.contains(&canonical),
            "alias canonical target `{canonical}` not in supported_diagrams"
        );
    }

    // Every advertised canonical diagram keyword and alias must validate on a minimal diagram.
    for &kw in caps
        .supported_diagrams
        .iter()
        .chain(caps.diagram_aliases.iter().map(|(alias, _)| alias))
    {
        let src = match kw {
            "flowchart" | "graph" => format!("{kw} LR\n  A --> B"),
            "sequenceDiagram" => "sequenceDiagram\n  Alice->>Bob: Hi".to_string(),
            "stateDiagram" | "stateDiagram-v2" => format!("{kw}\n  [*] --> Active"),
            "classDiagram" | "classDiagram-v2" => format!("{kw}\n  class Foo"),
            "erDiagram" => "erDiagram\n  A ||--o{ B : has".to_string(),
            "mindmap" => "mindmap\n  root((R))\n    Child".to_string(),
            "quadrantChart" => {
                "quadrantChart\n  x-axis Low --> High\n  y-axis Low --> High\n  A: [0.3, 0.7]"
                    .to_string()
            }
            "pie" => "pie\n  \"A\" : 60\n  \"B\" : 40".to_string(),
            "gantt" => {
                "gantt\n  dateFormat YYYY-MM-DD\n  section S\n  T1 :a1, 2024-01-01, 5d".to_string()
            }
            "sankey-beta" | "sankey" => format!("{kw}\nA,B,10"),
            "xychart-beta" | "xychart" => {
                format!("{kw}\n  x-axis [a, b]\n  bar [1, 2]")
            }
            "radar-beta" | "radar" => {
                format!("{kw}\n  axis a, b, c\n  curve s{{1, 2, 3}}")
            }
            "treemap-beta" | "treemap" => format!("{kw}\n\"Root\"\n  \"A\": 10"),
            "timeline" => "timeline\n  2024 : Launch".to_string(),
            "packet-beta" | "packet" => {
                format!("{kw}\n  0-15: \"Source Port\"\n  16-31: \"Destination Port\"")
            }
            "kanban" => "kanban\n  Todo\n    [Write docs]".to_string(),
            "gitGraph" => {
                "gitGraph\n  commit\n  branch dev\n  commit\n  checkout main\n  merge dev"
                    .to_string()
            }
            "block-beta" | "block" => {
                format!("{kw}\n  columns 2\n  A[\"App\"] B[\"DB\"]\n  A --> B")
            }
            "architecture-beta" | "architecture" => {
                format!("{kw}\n  service a(server)[API]\n  service b(database)[DB]\n  a:R --> L:b")
            }
            "journey" => "journey\n  title Trip\n  section Day\n    Pack: 5: Me".to_string(),
            "requirementDiagram" => {
                "requirementDiagram\n  requirement r1 {\n    id: 1\n    text: must work\n    risk: low\n    verifymethod: test\n  }"
                    .to_string()
            }
            "C4Context" | "C4Container" | "C4Component" | "C4Dynamic" | "C4Deployment" => {
                format!("{kw}\n  Person(u, \"User\")\n  System(s, \"App\")\n  Rel(u, s, \"Uses\")")
            }
            other => panic!("missing sample for supported Mermaid keyword `{other}`"),
        };
        mermaid_validate(&src)
            .unwrap_or_else(|e| panic!("supported Mermaid keyword `{kw}` failed validation: {e}"));
    }

    // Every advertised unsupported diagram keyword must be rejected with Error::Mermaid.
    for &kw in caps.unsupported_diagrams {
        let err = mermaid_validate(&format!("{kw}\n  foo")).unwrap_err();
        assert!(
            matches!(err, Error::Mermaid { .. }),
            "unsupported keyword `{kw}` should return Error::Mermaid, got {err:?}"
        );
    }

    // Every advertised v11 shape name/alias must validate in a flowchart.
    for &shape in caps.v11_shapes {
        let src = format!("flowchart LR\n  A@{{ shape: {shape}, label: \"X\" }}");
        mermaid_validate(&src)
            .unwrap_or_else(|e| panic!("v11 shape `{shape}` failed validation: {e}"));
    }
}

fn walk_properties(
    schema: &serde_json::Value,
    path: &str,
    visit: &mut dyn FnMut(&str, &serde_json::Value),
) {
    if let Some(props) = schema.get("properties").and_then(|p| p.as_object()) {
        for (key, prop) in props {
            let path = if path.is_empty() {
                key.clone()
            } else {
                format!("{path}.{key}")
            };
            visit(&path, prop);
            walk_properties(prop, &path, visit);
        }
    }
    if let Some(items) = schema.get("items") {
        walk_properties(items, path, visit);
    }
    for key in ["anyOf", "oneOf", "prefixItems"] {
        if let Some(arr) = schema.get(key).and_then(|v| v.as_array()) {
            for item in arr {
                walk_properties(item, path, visit);
            }
        }
    }
    if let Some(defs) = schema.get("$defs").and_then(|d| d.as_object()) {
        for (name, def) in defs {
            walk_properties(def, &format!("$defs.{name}"), visit);
        }
    }
}

#[test]
fn full_schema_documents_every_property_from_the_reference() {
    for &chart_type in list_chart_types() {
        let schema = chart_json_schema(chart_type).unwrap();
        let mut missing = vec![];
        walk_properties(&schema, "", &mut |path, prop| {
            if !prop["description"].as_str().is_some_and(|d| !d.is_empty()) {
                missing.push(path.to_string());
            }
        });
        assert!(
            missing.is_empty(),
            "{chart_type}: properties without description: {missing:?}"
        );
        assert!(
            schema["examples"].as_array().is_some_and(|e| e.len() == 1),
            "{chart_type}: missing examples"
        );
    }
    // Defaults come from the reference, typed as JSON.
    let bar = chart_json_schema("bar").unwrap();
    assert_eq!(bar["properties"]["width"]["default"], 600);
    assert_eq!(bar["properties"]["title_align"]["default"], "center");
    assert!(
        bar["properties"]["title_font_color"]["description"]
            .as_str()
            .unwrap()
            .contains("Default: from the theme")
    );
}

#[test]
fn schema_examples_and_defaults_render() {
    use charts_rs::chart_example;
    for &chart_type in list_chart_types() {
        let example = chart_example(chart_type).unwrap().expect("example");
        let schema = chart_json_schema(chart_type).unwrap();
        assert_eq!(schema["examples"][0], example, "{chart_type}");
        // Every top-level default, set explicitly on the example, is accepted.
        let mut with_defaults = example.clone();
        for (key, prop) in schema["properties"].as_object().unwrap() {
            if let Some(default) = prop.get("default") {
                with_defaults[key] = default.clone();
            }
        }
        render_chart_from_json(chart_type, &with_defaults.to_string())
            .unwrap_or_else(|e| panic!("{chart_type}: defaults rejected: {e}"));
    }
    assert!(chart_example("nope").is_err());
}

#[test]
fn essential_schema_is_a_small_open_subset_of_the_full_one() {
    use charts_rs::{SchemaLevel, chart_json_schema_with};
    for &chart_type in list_chart_types() {
        let full = chart_json_schema_with(chart_type, SchemaLevel::Full).unwrap();
        let essential = chart_json_schema_with(chart_type, SchemaLevel::Essential).unwrap();
        assert_eq!(full, chart_json_schema(chart_type).unwrap());
        assert_eq!(essential["additionalProperties"], true, "{chart_type}");
        assert_eq!(essential["required"], full["required"], "{chart_type}");
        let props = essential["properties"].as_object().unwrap();
        assert!(props.len() >= 2, "{chart_type}: {:?}", props.keys());
        // Every essential property is a property of the full schema.
        let mut full_paths = vec![];
        walk_properties(&full, "", &mut |path, _| full_paths.push(path.to_string()));
        walk_properties(&essential, "", &mut |path, prop| {
            assert!(
                full_paths.iter().any(|p| p == path),
                "{chart_type}: {path} is not in the full schema"
            );
            assert!(prop["description"].is_string(), "{chart_type}: {path}");
        });
        let (e, f) = (essential.to_string().len(), full.to_string().len());
        assert!(e * 2 < f, "{chart_type}: essential {e} bytes vs full {f}");
        // The example is valid under the essential schema's keys + open objects
        // and renders.
        render_chart_from_json(chart_type, &essential["examples"][0].to_string())
            .unwrap_or_else(|err| panic!("{chart_type}: {err}"));
    }
    let pie = chart_json_schema_with("pie", SchemaLevel::Essential).unwrap();
    assert!(pie["properties"].get("y_axis_configs").is_none());
    assert!(pie["properties"].get("x_axis_data").is_none());
    let calendar = chart_json_schema_with("calendar", SchemaLevel::Essential).unwrap();
    assert!(calendar["properties"].get("width").is_none());
    let bar = chart_json_schema_with("bar", SchemaLevel::Essential).unwrap();
    let series = &bar["properties"]["series_list"]["items"];
    assert_eq!(series["additionalProperties"], true);
    assert!(series["properties"]["stack"].is_object());
    assert!(series["properties"].get("mark_lines").is_none());
}

#[test]
fn typed_array_schemas_have_element_constraints() {
    let cal = chart_json_schema("calendar").unwrap();
    let prefix = cal["properties"]["data"]["items"]["prefixItems"]
        .as_array()
        .unwrap();
    assert_eq!(prefix.len(), 2);
    assert_eq!(prefix[0]["format"], "date");
    assert_eq!(prefix[1]["type"], "number");

    let map = chart_json_schema("map").unwrap();
    let map_prefix = map["properties"]["data"]["items"]["prefixItems"]
        .as_array()
        .unwrap();
    assert_eq!(map_prefix.len(), 2);
    assert_eq!(map_prefix[0]["type"], "string");
    assert_eq!(map_prefix[1]["type"], "number");

    let box_plot = chart_json_schema("box_plot").unwrap();
    let box_prefix =
        box_plot["properties"]["box_series"]["items"]["properties"]["data"]["items"]["prefixItems"]
            .as_array()
            .unwrap();
    assert_eq!(box_prefix.len(), 5);

    let table = chart_json_schema("table").unwrap();
    let idx_prefix =
        table["properties"]["cell_styles"]["items"]["properties"]["indexes"]["prefixItems"]
            .as_array()
            .unwrap();
    assert_eq!(idx_prefix.len(), 2);
}

#[test]
fn all_asset_json_fixtures_render_under_validation() {
    const OPTIONAL_DIAGRAMS: &[(&str, bool, usize)] = &[
        ("mermaid", cfg!(feature = "mermaid"), 20),
        ("dot", cfg!(feature = "dot"), 1),
        ("dbml", cfg!(feature = "dbml"), 1),
        ("wavedrom", cfg!(feature = "wavedrom"), 1),
        ("svgbob", cfg!(feature = "svgbob"), 1),
        ("plantuml", cfg!(feature = "plantuml"), 1),
        ("c4", cfg!(feature = "c4"), 1),
        ("d2", cfg!(feature = "d2"), 1),
    ];

    let asset_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("asset");
    let mut tested = 0usize;
    for entry in std::fs::read_dir(&asset_dir).unwrap() {
        let dir = entry.unwrap().path();
        if !dir.is_dir() {
            continue;
        }
        let Some(dir_name) = dir.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let Some(chart_type) = dir_name.strip_suffix("_chart") else {
            continue;
        };
        if OPTIONAL_DIAGRAMS
            .iter()
            .any(|&(name, enabled, _)| name == chart_type && !enabled)
        {
            continue;
        }
        for file_entry in std::fs::read_dir(&dir).unwrap() {
            let path = file_entry.unwrap().path();
            let Some(fname) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if !fname.ends_with(".json") || fname.ends_with(".geo.json") {
                continue;
            }
            let json = std::fs::read_to_string(&path).unwrap();
            let svg = render_chart_from_json(chart_type, &json)
                .unwrap_or_else(|e| panic!("{}: render failed: {e}", path.display()));
            assert!(svg.starts_with("<svg"), "{}", path.display());
            tested += 1;
        }
    }
    let min_expected: usize = 40
        + OPTIONAL_DIAGRAMS
            .iter()
            .filter_map(|&(_, enabled, min)| enabled.then_some(min))
            .sum::<usize>();
    assert!(
        tested >= min_expected,
        "expected >={min_expected} fixtures, tested {tested}"
    );
}

#[test]
fn validate_chart_json_collects_all_issues_and_error_codes() {
    use charts_rs::validate_chart_json;

    // Unknown chart_type returns Err(Error::Params) with stable code.
    let err = validate_chart_json("nope", &serde_json::json!({})).unwrap_err();
    assert_eq!(err.code(), "params");
    assert_eq!(
        Error::Json {
            source: serde_json::from_str::<serde_json::Value>("{").unwrap_err()
        }
        .code(),
        "json"
    );
    assert_eq!(
        Error::FontNotFound { name: "x".into() }.code(),
        "font_not_found"
    );
    assert_eq!(
        Error::ParseFont {
            message: "x".into()
        }
        .code(),
        "parse_font"
    );
    #[cfg(feature = "raster")]
    {
        assert_eq!(
            Error::Size {
                width: 0,
                height: 0
            }
            .code(),
            "image_size"
        );
        assert_eq!(Error::Raw { size: 0 }.code(), "image_raw");
    }
    #[cfg(feature = "mermaid")]
    assert_eq!(
        Error::Mermaid {
            line: Some(1),
            message: "bad".into()
        }
        .code(),
        "mermaid"
    );
    #[cfg(feature = "dot")]
    assert_eq!(
        Error::Dot {
            line: Some(1),
            message: "bad".into()
        }
        .code(),
        "dot"
    );

    // Every valid chart_example passes validation cleanly.
    for &chart_type in list_chart_types() {
        let ex = charts_rs::chart_example(chart_type).unwrap().unwrap();
        let issues = validate_chart_json(chart_type, &ex).unwrap();
        assert!(issues.is_empty(), "{chart_type}: {issues:?}");
    }

    // Multiple simultaneous issues are all reported with structured metadata.
    let doc = serde_json::json!({
        "theme": "nope",
        "title_font_color": "red",
        "series_list": [{"name": "a", "lable_show": true}]
    });
    let issues = validate_chart_json("bar", &doc).unwrap();
    assert_eq!(issues.len(), 3, "{issues:?}");
    // serde_json::Map iterates keys in sorted order (`series_list`, `theme`, `title_font_color`).
    assert_eq!(issues[0].code, "unknown_field");
    assert_eq!(issues[0].path, "series_list[0].lable_show");
    assert_eq!(
        issues[0].suggestion.as_deref(),
        Some("series_list[0].label_show")
    );
    assert_eq!(issues[1].code, "unknown_theme");
    assert_eq!(issues[1].path, "theme");
    assert!(
        issues[1]
            .expected
            .as_ref()
            .is_some_and(|e| e.contains("dark"))
    );
    assert_eq!(issues[2].code, "invalid_color");
    assert_eq!(issues[2].path, "title_font_color");
    let serialized = serde_json::to_value(&issues).unwrap();
    assert_eq!(serialized.as_array().unwrap().len(), 3);

    // Unknown theme message is deterministic across repeated calls.
    let m1 = charts_rs::BarChart::from_json(r#"{"theme":"nope"}"#)
        .unwrap_err()
        .to_string();
    let m2 = charts_rs::BarChart::from_json(r#"{"theme":"nope"}"#)
        .unwrap_err()
        .to_string();
    assert_eq!(m1, m2);

    // Multi child validation reports paths under child_charts[i].
    let multi_issues = validate_chart_json(
        "multi",
        &serde_json::json!({
            "child_charts": [
                {"type": "bar", "width": -5},
                {"type": "unknown_kind"}
            ]
        }),
    )
    .unwrap();
    assert_eq!(multi_issues.len(), 2, "{multi_issues:?}");
    assert_eq!(multi_issues[0].code, "out_of_range");
    assert_eq!(multi_issues[0].path, "child_charts[0].width");
    assert_eq!(multi_issues[1].code, "invalid_enum");
    assert_eq!(multi_issues[1].path, "child_charts[1].type");
}

#[cfg(feature = "mermaid")]
#[test]
fn validate_chart_json_checks_mermaid_required_and_syntax() {
    use charts_rs::validate_chart_json;

    let missing = validate_chart_json("mermaid", &serde_json::json!({})).unwrap();
    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0].code, "missing_required");
    assert_eq!(missing[0].path, "source");

    let syntax = validate_chart_json(
        "mermaid",
        &serde_json::json!({"source": "zenuml\n  A->B: hi"}),
    )
    .unwrap();
    assert_eq!(syntax.len(), 1);
    assert_eq!(syntax[0].code, "mermaid_syntax");
    assert_eq!(syntax[0].path, "source");
    assert!(syntax[0].line.is_some());
}

#[cfg(feature = "dot")]
#[test]
fn validate_chart_json_checks_dot_required_and_syntax() {
    use charts_rs::validate_chart_json;

    let missing = validate_chart_json("dot", &serde_json::json!({})).unwrap();
    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0].code, "missing_required");
    assert_eq!(missing[0].path, "source");

    let syntax = validate_chart_json(
        "dot",
        &serde_json::json!({"source": "digraph {\n  A -- B\n}"}),
    )
    .unwrap();
    assert_eq!(syntax.len(), 1);
    assert_eq!(syntax[0].code, "dot_syntax");
    assert_eq!(syntax[0].path, "source");
    assert_eq!(syntax[0].line, Some(2));
}

#[cfg(feature = "wavedrom")]
#[test]
fn validate_chart_json_checks_wavedrom_required_and_syntax() {
    use charts_rs::validate_chart_json;

    let missing = validate_chart_json("wavedrom", &serde_json::json!({})).unwrap();
    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0].code, "missing_required");
    assert_eq!(missing[0].path, "source");

    let syntax = validate_chart_json(
        "wavedrom",
        &serde_json::json!({"source": "{\n  \"signal\": [{ \"wave\": \"0?1\" }]\n}"}),
    )
    .unwrap();
    assert_eq!(syntax.len(), 1);
    assert_eq!(syntax[0].code, "wavedrom_syntax");
    assert_eq!(syntax[0].path, "source");
    assert_eq!(syntax[0].line, Some(2));
    assert!(syntax[0].suggestion.is_some());
}

#[cfg(feature = "svgbob")]
#[test]
fn validate_chart_json_checks_svgbob_required_and_syntax() {
    use charts_rs::validate_chart_json;

    let missing = validate_chart_json("svgbob", &serde_json::json!({})).unwrap();
    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0].code, "missing_required");
    assert_eq!(missing[0].path, "source");

    let syntax = validate_chart_json(
        "svgbob",
        &serde_json::json!({"source": "flowchart LR\n  A --> B"}),
    )
    .unwrap();
    assert_eq!(syntax.len(), 1);
    assert_eq!(syntax[0].code, "svgbob_syntax");
    assert_eq!(syntax[0].path, "source");
    assert_eq!(syntax[0].line, Some(1));
    assert!(syntax[0].suggestion.is_some());
}

#[cfg(feature = "c4")]
#[test]
fn validate_chart_json_checks_c4_required_and_syntax() {
    use charts_rs::validate_chart_json;

    let missing = validate_chart_json("c4", &serde_json::json!({})).unwrap();
    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0].code, "missing_required");
    assert_eq!(missing[0].path, "source");

    let syntax = validate_chart_json(
        "c4",
        &serde_json::json!({"source": "C4Context\n  Rel(u, missing, \"Uses\")"}),
    )
    .unwrap();
    assert_eq!(syntax.len(), 1);
    assert_eq!(syntax[0].code, "c4_syntax");
    assert_eq!(syntax[0].path, "source");
    assert_eq!(syntax[0].line, Some(2));
    assert!(syntax[0].suggestion.is_some());
}

#[cfg(feature = "dbml")]
#[test]
fn validate_chart_json_checks_dbml_required_and_syntax() {
    use charts_rs::validate_chart_json;

    let missing = validate_chart_json("dbml", &serde_json::json!({})).unwrap();
    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0].code, "missing_required");
    assert_eq!(missing[0].path, "source");

    let syntax = validate_chart_json("dbml", &serde_json::json!({"source": "Table {\n}"})).unwrap();
    assert_eq!(syntax.len(), 1);
    assert_eq!(syntax[0].code, "dbml_syntax");
    assert_eq!(syntax[0].path, "source");
    assert!(syntax[0].line.is_some());
    assert!(syntax[0].suggestion.is_some());
}

#[cfg(feature = "plantuml")]
#[test]
fn validate_chart_json_checks_plantuml_required_and_syntax() {
    use charts_rs::validate_chart_json;

    let missing = validate_chart_json("plantuml", &serde_json::json!({})).unwrap();
    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0].code, "missing_required");
    assert_eq!(missing[0].path, "source");

    let syntax = validate_chart_json(
        "plantuml",
        &serde_json::json!({"source": "@startuml\n!include /etc/passwd\n@enduml"}),
    )
    .unwrap();
    assert_eq!(syntax.len(), 1);
    assert_eq!(syntax[0].code, "plantuml_syntax");
    assert_eq!(syntax[0].path, "source");
    assert_eq!(syntax[0].line, Some(2));
    assert!(syntax[0].suggestion.is_some());
}

#[cfg(feature = "d2")]
#[test]
fn validate_chart_json_checks_d2_required_and_syntax() {
    use charts_rs::validate_chart_json;

    let missing = validate_chart_json("d2", &serde_json::json!({})).unwrap();
    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0].code, "missing_required");
    assert_eq!(missing[0].path, "source");

    let syntax = validate_chart_json(
        "d2",
        &serde_json::json!({"source": "...@secret.d2\na -> b"}),
    )
    .unwrap();
    assert_eq!(syntax.len(), 1);
    assert_eq!(syntax[0].code, "d2_syntax");
    assert_eq!(syntax[0].path, "source");
    assert_eq!(syntax[0].line, Some(1));
    assert!(syntax[0].suggestion.is_some());
}

#[test]
fn chart_catalog_and_render_chart_from_value() {
    use charts_rs::{chart_catalog, render_chart_from_value};

    let catalog = chart_catalog();
    let types = list_chart_types();
    assert_eq!(catalog.len(), types.len());

    let serialized = serde_json::to_value(&catalog).unwrap();
    assert_eq!(serialized.as_array().unwrap().len(), types.len());

    for (info, &expected_name) in catalog.iter().zip(types.iter()) {
        assert_eq!(info.name, expected_name);
        assert!(!info.title.is_empty(), "{expected_name}");
        assert!(!info.description.is_empty(), "{expected_name}");
        let example = info
            .example
            .as_ref()
            .unwrap_or_else(|| panic!("{expected_name}: missing example"));
        let svg_from_value = render_chart_from_value(info.name, example).unwrap();
        let svg_from_json = render_chart_from_json(info.name, &example.to_string()).unwrap();
        assert_eq!(svg_from_value, svg_from_json, "{expected_name}");
        assert!(svg_from_value.starts_with("<svg"), "{expected_name}");
    }

    assert!(render_chart_from_value("nope", &serde_json::json!({})).is_err());
}

#[test]
fn chart_catalog_guides_and_disambiguation_rules() {
    use charts_rs::{chart_catalog, chart_disambiguation_rules, list_chart_types};

    let enabled = list_chart_types();
    let catalog = chart_catalog();
    assert_eq!(catalog.len(), enabled.len());

    let expected_diagrams = [
        "mermaid", "dot", "wavedrom", "svgbob", "c4", "dbml", "plantuml", "d2",
    ];
    for info in &catalog {
        let expected_category = if expected_diagrams.contains(&info.name) {
            "diagram"
        } else {
            "core"
        };
        assert_eq!(info.category, expected_category, "{}", info.name);
        assert!(!info.best_for.is_empty(), "{}", info.name);
        assert!(!info.avoid_when.is_empty(), "{}", info.name);
        assert!(!info.primary_keys.is_empty(), "{}", info.name);
        assert!(!info.note.is_empty(), "{}", info.name);
        for alt in &info.alternatives {
            assert!(
                enabled.contains(alt),
                "{} lists non-enabled alternative `{alt}`",
                info.name
            );
        }
        let serialized = serde_json::to_value(info).expect("ChartInfo serializes");
        assert!(serialized["best_for"].is_string());
        assert!(serialized["avoid_when"].is_string());
        assert!(serialized["primary_keys"].is_array());
        assert!(serialized["key_options"].is_array());
    }

    let multi = catalog.iter().find(|c| c.name == "multi").unwrap();
    assert!(multi.alternatives.is_empty());

    let rules = chart_disambiguation_rules();
    assert!(rules.len() >= 5);
    #[cfg(feature = "mermaid")]
    assert!(
        rules
            .iter()
            .any(|r| r.topic == "Core JSON charts vs mermaid chart adapters")
    );
    #[cfg(all(
        feature = "mermaid",
        feature = "dot",
        feature = "wavedrom",
        feature = "svgbob",
        feature = "c4",
        feature = "dbml",
        feature = "plantuml",
        feature = "d2"
    ))]
    assert_eq!(rules.len(), 7);
    for rule in &rules {
        assert!(!rule.topic.is_empty());
        assert!(!rule.rule.is_empty());
        assert!(rule.chart_types.len() >= 2);
        for ct in &rule.chart_types {
            assert!(enabled.contains(ct));
        }
        let serialized = serde_json::to_value(rule).expect("DisambiguationRule serializes");
        assert!(serialized["topic"].is_string());
        assert!(serialized["chart_types"].is_array());
        assert!(serialized["rule"].is_string());
    }
}

#[test]
fn render_limits_enforce_json_canvas_points_and_mermaid_bounds() {
    use charts_rs::{
        RenderLimits, render_chart_from_json_with_limits, render_chart_from_value_with_limits,
        validate_chart_json_with_limits,
    };

    let mut limits = RenderLimits::default();
    assert_eq!(limits.max_json_bytes, 1024 * 1024);
    assert_eq!(limits.max_canvas_side, 8192.0);
    assert_eq!(limits.max_data_points, 100_000);
    assert_eq!(limits.max_mermaid_source, 64 * 1024);

    // 1. max_json_bytes
    limits.max_json_bytes = 20;
    let bar = serde_json::json!({
        "x_axis_data": ["A", "B"],
        "series_list": [{"name": "S", "data": [1, 2]}]
    });
    let err = render_chart_from_json_with_limits("bar", &bar.to_string(), &limits).unwrap_err();
    assert!(matches!(err, Error::Params { .. }), "{err:?}");
    assert!(err.to_string().contains("max_json_bytes"), "{err}");
    let err_v = render_chart_from_value_with_limits("bar", &bar, &limits).unwrap_err();
    assert!(err_v.to_string().contains("max_json_bytes"), "{err_v}");

    // 2. max_canvas_side (root and multi child)
    let mut side_limits = RenderLimits::default();
    side_limits.max_canvas_side = 500.0;
    let wide = serde_json::json!({
        "width": 600,
        "x_axis_data": ["A"],
        "series_list": [{"name": "S", "data": [1]}]
    });
    let issues = validate_chart_json_with_limits("bar", &wide, &side_limits).unwrap();
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].code, "limit_exceeded");
    assert_eq!(issues[0].path, "width");
    assert!(render_chart_from_value_with_limits("bar", &wide, &side_limits).is_err());

    let multi_wide = serde_json::json!({
        "child_charts": [
            {"type": "bar", "height": 900, "x_axis_data": ["A"], "series_list": [{"name": "S", "data": [1]}]}
        ]
    });
    let multi_issues = validate_chart_json_with_limits("multi", &multi_wide, &side_limits).unwrap();
    assert_eq!(multi_issues.len(), 1);
    assert_eq!(multi_issues[0].code, "limit_exceeded");
    assert_eq!(multi_issues[0].path, "child_charts[0].height");
    assert!(render_chart_from_value_with_limits("multi", &multi_wide, &side_limits).is_err());

    // 3. max_data_points
    let mut point_limits = RenderLimits::default();
    point_limits.max_data_points = 3;
    let many = serde_json::json!({
        "x_axis_data": ["A", "B", "C"],
        "series_list": [{"name": "S", "data": [1, 2, 3]}]
    });
    let point_issues = validate_chart_json_with_limits("bar", &many, &point_limits).unwrap();
    assert_eq!(point_issues.len(), 1);
    assert_eq!(point_issues[0].code, "limit_exceeded");
    assert!(render_chart_from_value_with_limits("bar", &many, &point_limits).is_err());

    // Within limits succeeds.
    assert!(render_chart_from_value_with_limits("bar", &bar, &RenderLimits::default()).is_ok());

    // 4. max_mermaid_source
    #[cfg(feature = "mermaid")]
    {
        let mut mermaid_limits = RenderLimits::default();
        mermaid_limits.max_mermaid_source = 16;
        let doc = serde_json::json!({"source": "flowchart LR\n  A --> B --> C"});
        let m_issues = validate_chart_json_with_limits("mermaid", &doc, &mermaid_limits).unwrap();
        assert_eq!(m_issues.len(), 1);
        assert_eq!(m_issues[0].code, "limit_exceeded");
        assert_eq!(m_issues[0].path, "source");
        assert!(render_chart_from_value_with_limits("mermaid", &doc, &mermaid_limits).is_err());

        let multi_doc = serde_json::json!({
            "child_charts": [{"type": "mermaid", "source": "flowchart LR\n  A --> B --> C"}]
        });
        let mm_issues =
            validate_chart_json_with_limits("multi", &multi_doc, &mermaid_limits).unwrap();
        assert_eq!(mm_issues.len(), 1);
        assert_eq!(mm_issues[0].code, "limit_exceeded");
        assert_eq!(mm_issues[0].path, "child_charts[0].source");
    }

    // 5. max_dot_source
    #[cfg(feature = "dot")]
    {
        let mut dot_limits = RenderLimits::default();
        dot_limits.max_dot_source = 16;
        let doc = serde_json::json!({"source": "digraph G {\n  A -> B -> C\n}"});
        let d_issues = validate_chart_json_with_limits("dot", &doc, &dot_limits).unwrap();
        assert_eq!(d_issues.len(), 1);
        assert_eq!(d_issues[0].code, "limit_exceeded");
        assert_eq!(d_issues[0].path, "source");
        assert!(render_chart_from_value_with_limits("dot", &doc, &dot_limits).is_err());

        let multi_doc = serde_json::json!({
            "child_charts": [{"type": "dot", "source": "digraph G {\n  A -> B -> C\n}"}]
        });
        let md_issues = validate_chart_json_with_limits("multi", &multi_doc, &dot_limits).unwrap();
        assert_eq!(md_issues.len(), 1);
        assert_eq!(md_issues[0].code, "limit_exceeded");
        assert_eq!(md_issues[0].path, "child_charts[0].source");
    }

    // 6. max_wavedrom_source
    #[cfg(feature = "wavedrom")]
    {
        let mut wd_limits = RenderLimits::default();
        wd_limits.max_wavedrom_source = 16;
        let doc = serde_json::json!({"source": "{ \"signal\": [{ \"name\": \"clk\", \"wave\": \"p..\" }] }"});
        let w_issues = validate_chart_json_with_limits("wavedrom", &doc, &wd_limits).unwrap();
        assert_eq!(w_issues.len(), 1);
        assert_eq!(w_issues[0].code, "limit_exceeded");
        assert_eq!(w_issues[0].path, "source");
        assert!(render_chart_from_value_with_limits("wavedrom", &doc, &wd_limits).is_err());

        let multi_doc = serde_json::json!({
            "child_charts": [{"type": "wavedrom", "source": "{ \"signal\": [{ \"name\": \"clk\", \"wave\": \"p..\" }] }"}]
        });
        let mw_issues = validate_chart_json_with_limits("multi", &multi_doc, &wd_limits).unwrap();
        assert_eq!(mw_issues.len(), 1);
        assert_eq!(mw_issues[0].code, "limit_exceeded");
        assert_eq!(mw_issues[0].path, "child_charts[0].source");
    }

    // 7. max_svgbob_source
    #[cfg(feature = "svgbob")]
    {
        let mut bob_limits = RenderLimits::default();
        bob_limits.max_svgbob_source = 12;
        let doc = serde_json::json!({"source": "+---+   +---+\n| A |-->| B |\n+---+   +---+"});
        let b_issues = validate_chart_json_with_limits("svgbob", &doc, &bob_limits).unwrap();
        assert_eq!(b_issues.len(), 1);
        assert_eq!(b_issues[0].code, "limit_exceeded");
        assert_eq!(b_issues[0].path, "source");
        assert!(render_chart_from_value_with_limits("svgbob", &doc, &bob_limits).is_err());

        let multi_doc = serde_json::json!({
            "child_charts": [{"type": "svgbob", "source": "+---+   +---+\n| A |-->| B |\n+---+   +---+"}]
        });
        let mb_issues = validate_chart_json_with_limits("multi", &multi_doc, &bob_limits).unwrap();
        assert_eq!(mb_issues.len(), 1);
        assert_eq!(mb_issues[0].code, "limit_exceeded");
        assert_eq!(mb_issues[0].path, "child_charts[0].source");
    }

    // 8. max_c4_source
    #[cfg(feature = "c4")]
    {
        let mut c4_limits = RenderLimits::default();
        c4_limits.max_c4_source = 16;
        let doc = serde_json::json!({"source": "C4Context\n  Person(u, \"User\")\n  System(s, \"App\")\n  Rel(u, s, \"Uses\")"});
        let c_issues = validate_chart_json_with_limits("c4", &doc, &c4_limits).unwrap();
        assert_eq!(c_issues.len(), 1);
        assert_eq!(c_issues[0].code, "limit_exceeded");
        assert_eq!(c_issues[0].path, "source");
        assert!(render_chart_from_value_with_limits("c4", &doc, &c4_limits).is_err());

        let multi_doc = serde_json::json!({
            "child_charts": [{"type": "c4", "source": "C4Context\n  Person(u, \"User\")\n  System(s, \"App\")\n  Rel(u, s, \"Uses\")"}]
        });
        let mc_issues = validate_chart_json_with_limits("multi", &multi_doc, &c4_limits).unwrap();
        assert_eq!(mc_issues.len(), 1);
        assert_eq!(mc_issues[0].code, "limit_exceeded");
        assert_eq!(mc_issues[0].path, "child_charts[0].source");
    }

    // 9. max_dbml_source
    #[cfg(feature = "dbml")]
    {
        let mut dbml_limits = RenderLimits::default();
        dbml_limits.max_dbml_source = 12;
        let doc = serde_json::json!({"source": "Table users {\n  id int [pk]\n}"});
        let issues = validate_chart_json_with_limits("dbml", &doc, &dbml_limits).unwrap();
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].code, "limit_exceeded");
        assert_eq!(issues[0].path, "source");
        assert!(render_chart_from_value_with_limits("dbml", &doc, &dbml_limits).is_err());

        let multi_doc = serde_json::json!({
            "child_charts": [{"type": "dbml", "source": "Table users {\n  id int [pk]\n}"}]
        });
        let m_issues = validate_chart_json_with_limits("multi", &multi_doc, &dbml_limits).unwrap();
        assert_eq!(m_issues.len(), 1);
        assert_eq!(m_issues[0].code, "limit_exceeded");
        assert_eq!(m_issues[0].path, "child_charts[0].source");
    }

    // 10. max_plantuml_source
    #[cfg(feature = "plantuml")]
    {
        let mut puml_limits = RenderLimits::default();
        puml_limits.max_plantuml_source = 12;
        let doc = serde_json::json!({"source": "@startuml\nAlice -> Bob\n@enduml"});
        let issues = validate_chart_json_with_limits("plantuml", &doc, &puml_limits).unwrap();
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].code, "limit_exceeded");
        assert_eq!(issues[0].path, "source");
        assert!(render_chart_from_value_with_limits("plantuml", &doc, &puml_limits).is_err());

        let multi_doc = serde_json::json!({
            "child_charts": [{"type": "plantuml", "source": "@startuml\nAlice -> Bob\n@enduml"}]
        });
        let m_issues = validate_chart_json_with_limits("multi", &multi_doc, &puml_limits).unwrap();
        assert_eq!(m_issues.len(), 1);
        assert_eq!(m_issues[0].code, "limit_exceeded");
        assert_eq!(m_issues[0].path, "child_charts[0].source");
    }

    // 11. max_d2_source
    #[cfg(feature = "d2")]
    {
        let mut d2_limits = RenderLimits::default();
        d2_limits.max_d2_source = 12;
        let doc = serde_json::json!({"source": "client -> server: HTTPS"});
        let issues = validate_chart_json_with_limits("d2", &doc, &d2_limits).unwrap();
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].code, "limit_exceeded");
        assert_eq!(issues[0].path, "source");
        assert!(render_chart_from_value_with_limits("d2", &doc, &d2_limits).is_err());

        let multi_doc = serde_json::json!({
            "child_charts": [{"type": "d2", "source": "client -> server: HTTPS"}]
        });
        let m_issues = validate_chart_json_with_limits("multi", &multi_doc, &d2_limits).unwrap();
        assert_eq!(m_issues.len(), 1);
        assert_eq!(m_issues[0].code, "limit_exceeded");
        assert_eq!(m_issues[0].path, "child_charts[0].source");
    }
}

#[test]
fn geo_json_registry_supports_named_maps_in_map_and_lines() {
    use charts_rs::{list_geo_json, register_geo_json, validate_chart_json};

    assert!(register_geo_json("   ", serde_json::json!({})).is_err());
    assert!(register_geo_json("bad_value", serde_json::json!([])).is_err());

    let geo = serde_json::json!({
        "type": "FeatureCollection",
        "features": [{
            "type": "Feature",
            "properties": {"name": "Island"},
            "geometry": {
                "type": "Polygon",
                "coordinates": [[[100, 20], [105, 20], [105, 25], [100, 25], [100, 20]]]
            }
        }]
    });
    register_geo_json("mcp_test_island", geo).unwrap();
    assert!(list_geo_json().contains(&"mcp_test_island".to_string()));

    let map_doc = serde_json::json!({
        "geo_json": "mcp_test_island",
        "data": [["Island", 42]]
    });
    assert!(validate_chart_json("map", &map_doc).unwrap().is_empty());
    let map_svg = render_chart_from_json("map", &map_doc.to_string()).unwrap();
    assert!(map_svg.contains("Island"));

    let lines_doc = serde_json::json!({
        "geo_json": "mcp_test_island",
        "lines": [{"from": [101, 21], "to": [104, 24], "value": 5}]
    });
    assert!(validate_chart_json("lines", &lines_doc).unwrap().is_empty());
    let lines_svg = render_chart_from_json("lines", &lines_doc.to_string()).unwrap();
    assert!(lines_svg.contains("<path"));

    let unknown_doc = serde_json::json!({
        "geo_json": "mcp_unregistered_map_xyz",
        "data": [["Island", 42]]
    });
    let issues = validate_chart_json("map", &unknown_doc).unwrap();
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].code, "unknown_map");
    assert_eq!(issues[0].path, "geo_json");
    assert!(render_chart_from_json("map", &unknown_doc.to_string()).is_err());
}

#[test]
fn llms_full_txt_is_in_sync() {
    let expected = format!(
        "{}\n---\n\n{}\n---\n\n{}",
        include_str!("../llms.txt"),
        include_str!("../docs/guide.md"),
        include_str!("../docs/json.md"),
    );
    let actual = include_str!("../llms-full.txt");
    assert!(
        actual == expected,
        "llms-full.txt is out of date; run `make llms` to regenerate it"
    );
}

#[test]
fn llms_txt_minimal_examples_validate_and_render() {
    use charts_rs::{render_chart_from_value, validate_chart_json};

    let llms = include_str!("../llms.txt");
    let section = llms
        .split("## Minimal JSON Examples\n")
        .nth(1)
        .expect("missing Minimal JSON Examples section in llms.txt")
        .split("\n## ")
        .next()
        .unwrap();

    let mut parsed = Vec::new();
    for line in section.lines() {
        if let Some(rest) = line.strip_prefix("- `")
            && let Some((chart_type, after)) = rest.split_once("`: `")
            && let Some(json_str) = after.strip_suffix('`')
        {
            let value: serde_json::Value = serde_json::from_str(json_str)
                .unwrap_or_else(|e| panic!("{chart_type}: invalid JSON in llms.txt: {e}"));
            parsed.push(chart_type);
            #[cfg(not(feature = "mermaid"))]
            if chart_type == "mermaid" {
                continue;
            }
            #[cfg(not(feature = "dot"))]
            if chart_type == "dot" {
                continue;
            }
            #[cfg(not(feature = "wavedrom"))]
            if chart_type == "wavedrom" {
                continue;
            }
            #[cfg(not(feature = "svgbob"))]
            if chart_type == "svgbob" {
                continue;
            }
            #[cfg(not(feature = "c4"))]
            if chart_type == "c4" {
                continue;
            }
            #[cfg(not(feature = "dbml"))]
            if chart_type == "dbml" {
                continue;
            }
            #[cfg(not(feature = "plantuml"))]
            if chart_type == "plantuml" {
                continue;
            }
            #[cfg(not(feature = "d2"))]
            if chart_type == "d2" {
                continue;
            }
            let issues = validate_chart_json(chart_type, &value).unwrap();
            assert!(issues.is_empty(), "{chart_type}: {issues:?}");
            let svg = render_chart_from_value(chart_type, &value)
                .unwrap_or_else(|e| panic!("{chart_type}: render failed: {e}"));
            assert!(svg.starts_with("<svg"), "{chart_type}");
        }
    }

    assert_eq!(parsed.len(), 41, "expected 41 minimal examples in llms.txt");
    for &t in list_chart_types() {
        assert!(parsed.contains(&t), "missing minimal example for `{t}`");
    }
}

#[test]
fn multi_and_map_schema_fixes() {
    use charts_rs::{SchemaLevel, chart_json_schema, chart_json_schema_with, validate_chart_json};

    let ess = chart_json_schema_with("multi", SchemaLevel::Essential).unwrap();
    let ess_props = ess["properties"].as_object().unwrap();
    for key in ["columns", "row_gap", "column_gap"] {
        assert!(ess_props.contains_key(key), "missing essential `{key}`");
    }
    let ess_child = ess_props["child_charts"]["items"]["properties"]
        .as_object()
        .unwrap();
    for span in ["col_span", "row_span"] {
        assert_eq!(ess_child[span]["type"], "integer", "{ess_child:?}");
        assert_eq!(ess_child[span]["minimum"], 0, "{ess_child:?}");
        assert_eq!(ess_child[span]["maximum"], 1000, "{ess_child:?}");
    }

    let full = chart_json_schema("multi").unwrap();
    assert_eq!(full["properties"]["width"]["type"], "number", "{full:?}");
    assert_eq!(
        full["properties"]["width"]["exclusiveMinimum"], 0,
        "{full:?}"
    );
    let full_child = full["properties"]["child_charts"]["items"]["properties"]
        .as_object()
        .unwrap();
    for key in ["type", "col_span", "row_span", "x", "y"] {
        assert!(full_child.contains_key(key), "missing full child `{key}`");
    }
    for span in ["col_span", "row_span"] {
        assert_eq!(full_child[span]["type"], "integer", "{full_child:?}");
        assert_eq!(full_child[span]["minimum"], 0, "{full_child:?}");
        assert_eq!(full_child[span]["maximum"], 1000, "{full_child:?}");
    }

    // Span validation bounds match the schema (0..=1000).
    for ok_span in [0, 1000] {
        let issues = validate_chart_json(
            "multi",
            &serde_json::json!({
                "columns": 2,
                "child_charts": [{
                    "type": "bar",
                    "col_span": ok_span,
                    "row_span": ok_span,
                    "x_axis_data": ["A"],
                    "series_list": [{"name": "S", "data": [1]}]
                }]
            }),
        )
        .unwrap();
        assert!(issues.is_empty(), "span={ok_span}: {issues:?}");
    }
    for bad_span in [-1, 1001] {
        let issues = validate_chart_json(
            "multi",
            &serde_json::json!({
                "columns": 2,
                "child_charts": [{
                    "type": "bar",
                    "col_span": bad_span,
                    "row_span": bad_span,
                    "x_axis_data": ["A"],
                    "series_list": [{"name": "S", "data": [1]}]
                }]
            }),
        )
        .unwrap();
        for span in ["col_span", "row_span"] {
            let expected_path = format!("child_charts[0].{span}");
            assert!(
                issues
                    .iter()
                    .any(|i| i.path == expected_path && i.code == "out_of_range"),
                "bad_span={bad_span} {span}: {issues:?}"
            );
        }
    }

    for bad_w in [0, -50] {
        let issues = validate_chart_json(
            "multi",
            &serde_json::json!({"width": bad_w, "child_charts": []}),
        )
        .unwrap();
        assert!(
            issues
                .iter()
                .any(|i| i.path == "width" && i.code == "out_of_range"),
            "{bad_w}: {issues:?}"
        );
    }
    assert!(
        validate_chart_json(
            "multi",
            &serde_json::json!({"width": 600, "child_charts": []})
        )
        .unwrap()
        .is_empty()
    );

    for bad_coord in [serde_json::json!([200, 10]), serde_json::json!([10, -95])] {
        let issues = validate_chart_json(
            "map",
            &serde_json::json!({"points": [{"name": "Bad", "coord": bad_coord}]}),
        )
        .unwrap();
        assert!(
            issues
                .iter()
                .any(|i| i.path.starts_with("points[0].coord") && i.code == "out_of_range"),
            "{bad_coord}: {issues:?}"
        );
    }
    assert!(
        validate_chart_json(
            "map",
            &serde_json::json!({"points": [{"name": "BJ", "coord": [116.4, 39.9]}]})
        )
        .unwrap()
        .is_empty()
    );
}

#[test]
fn render_limits_structural_svg_bytes_nesting_and_layout_work() {
    use charts_rs::{
        RenderLimits, render_chart_from_value_with_limits, validate_chart_json_with_limits,
    };

    let def = RenderLimits::default();
    assert_eq!(def.max_nodes, 2_000);
    assert_eq!(def.max_edges, 8_000);
    assert_eq!(def.max_nesting_depth, 64);
    assert_eq!(def.max_layout_work, 2_000_000);
    assert_eq!(def.max_svg_bytes, 16 * 1024 * 1024);

    // 1. MultiChart cumulative max_nodes overflow across children (each child alone <= 10).
    let make_graph = |prefix: &str| {
        serde_json::json!({
            "type": "graph",
            "nodes": [
                {"name": format!("{prefix}1")},
                {"name": format!("{prefix}2")},
                {"name": format!("{prefix}3")},
                {"name": format!("{prefix}4")}
            ],
            "links": [
                {"source": format!("{prefix}1"), "target": format!("{prefix}2")}
            ]
        })
    };
    let single = make_graph("A");
    let mut multi_limits = RenderLimits::default();
    multi_limits.max_nodes = 10;
    assert!(
        validate_chart_json_with_limits("graph", &single, &multi_limits)
            .unwrap()
            .is_empty()
    );
    assert!(render_chart_from_value_with_limits("graph", &single, &multi_limits).is_ok());

    let multi_over = serde_json::json!({
        "child_charts": [make_graph("A"), make_graph("B"), make_graph("C")]
    });
    let multi_issues =
        validate_chart_json_with_limits("multi", &multi_over, &multi_limits).unwrap();
    assert!(
        multi_issues
            .iter()
            .any(|i| i.code == "limit_exceeded" && i.feature == Some("limit.max_nodes")),
        "{multi_issues:?}"
    );
    let err = render_chart_from_value_with_limits("multi", &multi_over, &multi_limits).unwrap_err();
    assert_eq!(err.code(), "limit_exceeded", "{err:?}");

    // Grid MultiChart measurement passes must not double-count total_nodes == max_nodes.
    let mut exact_limits = RenderLimits::default();
    exact_limits.max_nodes = 8;
    let multi_exact_grid = serde_json::json!({
        "columns": 2,
        "child_charts": [make_graph("A"), make_graph("B")]
    });
    assert!(
        validate_chart_json_with_limits("multi", &multi_exact_grid, &exact_limits)
            .unwrap()
            .is_empty()
    );
    assert!(render_chart_from_value_with_limits("multi", &multi_exact_grid, &exact_limits).is_ok());

    // 2. max_svg_bytes
    let mut svg_limits = RenderLimits::default();
    svg_limits.max_svg_bytes = 128;
    let bar = serde_json::json!({
        "x_axis_data": ["A", "B"],
        "series_list": [{"name": "S", "data": [10, 20]}]
    });
    let svg_err = render_chart_from_value_with_limits("bar", &bar, &svg_limits).unwrap_err();
    assert_eq!(svg_err.code(), "limit_exceeded", "{svg_err:?}");
    assert!(svg_err.to_string().contains("max_svg_bytes"), "{svg_err}");

    // 3. Deep tree / sunburst nesting depth (both moderate custom cap and 300-deep stack guard).
    fn build_tree(depth: usize) -> serde_json::Value {
        let mut node = serde_json::json!({"name": format!("leaf_{depth}"), "value": 10});
        for d in (0..depth).rev() {
            node = serde_json::json!({
                "name": format!("n_{d}"),
                "value": 10,
                "children": [node]
            });
        }
        serde_json::json!({"series_data": [node]})
    }

    let mut depth_limits = RenderLimits::default();
    depth_limits.max_nesting_depth = 8;
    let ok_tree = build_tree(8);
    assert!(
        validate_chart_json_with_limits("tree", &ok_tree, &depth_limits)
            .unwrap()
            .is_empty()
    );
    assert!(render_chart_from_value_with_limits("tree", &ok_tree, &depth_limits).is_ok());

    let deep_tree = build_tree(12);
    let tree_issues = validate_chart_json_with_limits("tree", &deep_tree, &depth_limits).unwrap();
    assert!(
        tree_issues
            .iter()
            .any(|i| i.code == "limit_exceeded" && i.feature == Some("limit.max_nesting_depth")),
        "{tree_issues:?}"
    );
    let tree_err =
        render_chart_from_value_with_limits("tree", &deep_tree, &depth_limits).unwrap_err();
    assert_eq!(tree_err.code(), "limit_exceeded", "{tree_err:?}");

    // Iterative 300-deep tree value must reject cleanly without overflowing the stack.
    let extreme_tree = build_tree(300);
    let extreme_issues =
        validate_chart_json_with_limits("sunburst", &extreme_tree, &RenderLimits::default())
            .unwrap();
    assert!(
        extreme_issues
            .iter()
            .any(|i| i.code == "limit_exceeded" && i.feature == Some("limit.max_nesting_depth")),
        "{extreme_issues:?}"
    );
    let extreme_err =
        render_chart_from_value_with_limits("sunburst", &extreme_tree, &RenderLimits::default())
            .unwrap_err();
    assert_eq!(extreme_err.code(), "limit_exceeded", "{extreme_err:?}");

    // 4. T6 Optimization determinism under tiny max_layout_work = 500 (never errors, byte-identical).
    let mut opt_limits = RenderLimits::default();
    opt_limits.max_layout_work = 500;

    let graph_doc = serde_json::json!({
        "nodes": (0..18).map(|i| serde_json::json!({"name": format!("N{i}"), "value": 10 + i})).collect::<Vec<_>>(),
        "links": (0..30).map(|i| serde_json::json!({"source": format!("N{}", i % 18), "target": format!("N{}", (i * 5 + 3) % 18), "value": 1})).collect::<Vec<_>>()
    });
    let g1 = render_chart_from_value_with_limits("graph", &graph_doc, &opt_limits).unwrap();
    let g2 = render_chart_from_value_with_limits("graph", &graph_doc, &opt_limits).unwrap();
    assert_eq!(g1, g2);
    assert!(!g1.contains("NaN") && !g1.contains("inf"));

    let sankey_doc = serde_json::json!({
        "nodes": [{"name": "A"}, {"name": "B"}, {"name": "C"}, {"name": "D"}, {"name": "E"}],
        "links": [
            {"source": "A", "target": "C", "value": 10},
            {"source": "B", "target": "C", "value": 8},
            {"source": "C", "target": "D", "value": 9},
            {"source": "C", "target": "E", "value": 9}
        ]
    });
    let s1 = render_chart_from_value_with_limits("sankey", &sankey_doc, &opt_limits).unwrap();
    let s2 = render_chart_from_value_with_limits("sankey", &sankey_doc, &opt_limits).unwrap();
    assert_eq!(s1, s2);
    assert!(!s1.contains("NaN") && !s1.contains("inf"));

    let wc_doc = serde_json::json!({
        "words": (0..25).map(|i| serde_json::json!({"name": format!("word_{i}_label"), "value": 100 - i})).collect::<Vec<_>>()
    });
    let w1 = render_chart_from_value_with_limits("word_cloud", &wc_doc, &opt_limits).unwrap();
    let w2 = render_chart_from_value_with_limits("word_cloud", &wc_doc, &opt_limits).unwrap();
    assert_eq!(w1, w2);
    assert!(!w1.contains("NaN") && !w1.contains("inf"));

    // 5. T6 Constructive calculations abort with limit_exceeded / limit.max_layout_work.
    let mut work_limits = RenderLimits::default();
    work_limits.max_layout_work = 200;

    let scatter_coords: Vec<f64> = (0..20).flat_map(|i| [i as f64, (i * 2) as f64]).collect();
    let scatter_doc = serde_json::json!({
        "contour": {"grid_size": 32, "levels": 4},
        "series_list": [{"name": "Pts", "data": scatter_coords}]
    });
    let sc_issues = validate_chart_json_with_limits("scatter", &scatter_doc, &work_limits).unwrap();
    assert!(
        sc_issues
            .iter()
            .any(|i| i.code == "limit_exceeded" && i.feature == Some("limit.max_layout_work")),
        "{sc_issues:?}"
    );
    let sc_err =
        render_chart_from_value_with_limits("scatter", &scatter_doc, &work_limits).unwrap_err();
    assert_eq!(sc_err.code(), "limit_exceeded", "{sc_err:?}");

    let violin_vals: Vec<f64> = (0..30).map(|i| i as f64).collect();
    let violin_doc = serde_json::json!({
        "x_axis_data": ["G1"],
        "violin_series": [{"name": "V", "data": [violin_vals]}]
    });
    let bp_issues = validate_chart_json_with_limits("box_plot", &violin_doc, &work_limits).unwrap();
    assert!(
        bp_issues
            .iter()
            .any(|i| i.code == "limit_exceeded" && i.feature == Some("limit.max_layout_work")),
        "{bp_issues:?}"
    );
    let bp_err =
        render_chart_from_value_with_limits("box_plot", &violin_doc, &work_limits).unwrap_err();
    assert_eq!(bp_err.code(), "limit_exceeded", "{bp_err:?}");

    let chord_nodes: Vec<_> = (0..12)
        .map(|i| serde_json::json!({"name": format!("C{i}")}))
        .collect();
    let chord_links: Vec<_> = (0..18)
        .map(|i| serde_json::json!({"source": format!("C{}", i % 12), "target": format!("C{}", (i + 3) % 12), "value": 10}))
        .collect();
    let chord_doc = serde_json::json!({
        "nodes": chord_nodes,
        "links": chord_links
    });
    let ch_issues = validate_chart_json_with_limits("chord", &chord_doc, &work_limits).unwrap();
    assert!(
        ch_issues
            .iter()
            .any(|i| i.code == "limit_exceeded" && i.feature == Some("limit.max_layout_work")),
        "{ch_issues:?}"
    );
    let ch_err =
        render_chart_from_value_with_limits("chord", &chord_doc, &work_limits).unwrap_err();
    assert_eq!(ch_err.code(), "limit_exceeded", "{ch_err:?}");
}

#[test]
fn inline_theme_object_applies_across_core_multi_and_diagrams_without_mutating_registry() {
    use charts_rs::{
        list_theme_name, render_chart_from_json, render_chart_from_value, render_fingerprint,
        resolve_theme_value, validate_chart_json,
    };

    let fp_before = render_fingerprint();
    let themes_before = list_theme_name();

    // 1. Direct resolver helper merges `extends` and flat overrides and syncs `is_light`.
    let custom = resolve_theme_value(&serde_json::json!({
        "extends": "dark",
        "background_color": "#09111f",
        "series_colors": ["#11aabb", "#ee6622"]
    }))
    .unwrap();
    assert!(!custom.is_light);
    assert_eq!(custom.background_color, "#09111f".into());
    assert_eq!(custom.series.colors[0], "#11aabb".into());

    let flipped_light = resolve_theme_value(&serde_json::json!({
        "extends": "dark",
        "background_color": "#ffffff"
    }))
    .unwrap();
    assert!(flipped_light.is_light);

    // 2. Typo inside inline theme object returns `unknown_field` with nested path and suggestion.
    let bad_issues = validate_chart_json(
        "bar",
        &serde_json::json!({
            "theme": { "extends": "light", "backgrond_color": "#112233" },
            "x_axis_data": ["A"],
            "series_list": [{"name": "S", "data": [1]}]
        }),
    )
    .unwrap();
    assert_eq!(bad_issues.len(), 1, "{bad_issues:?}");
    assert_eq!(bad_issues[0].code, "unknown_field");
    assert_eq!(bad_issues[0].path, "theme.backgrond_color");
    assert_eq!(
        bad_issues[0].suggestion.as_deref(),
        Some("theme.background_color")
    );

    // Nested object inside `extends` is rejected cleanly.
    let bad_extends = validate_chart_json(
        "bar",
        &serde_json::json!({
            "theme": { "extends": {} }
        }),
    )
    .unwrap();
    assert_eq!(bad_extends[0].code, "invalid_type");
    assert_eq!(bad_extends[0].path, "theme.extends");

    // 3. Standard core chart + all previously theme-string-only core charts honor inline theme.
    let bar_svg = render_chart_from_value(
        "bar",
        &serde_json::json!({
            "theme": {
                "extends": "light",
                "background_color": "#131722",
                "title_font_color": "#fef08a",
                "series_colors": ["#00d1b2"]
            },
            "title_text": "Inline Bar",
            "x_axis_data": ["A", "B"],
            "series_list": [{"name": "S", "data": [3, 5]}]
        }),
    )
    .unwrap();
    assert!(
        bar_svg.contains("#131722") && bar_svg.contains("#00D1B2"),
        "{bar_svg}"
    );

    let table_svg = render_chart_from_value(
        "table",
        &serde_json::json!({
            "theme": {
                "extends": "dark",
                "table_header_color": "#1a2b3c",
                "table_border_color": "#456"
            },
            "data": [["Name", "Val"], ["A", "1"]]
        }),
    )
    .unwrap();
    assert!(
        table_svg.contains("#1A2B3C") && table_svg.contains("#456"),
        "{table_svg}"
    );

    let stat_svg = render_chart_from_value(
        "stat",
        &serde_json::json!({
            "theme": { "table_border_color": "#ab12cd", "background_color": "#fefefe" },
            "items": [{"label": "RPS", "value": 99.0}]
        }),
    )
    .unwrap();
    assert!(
        stat_svg.contains("#AB12CD") && stat_svg.contains("#FEFEFE"),
        "{stat_svg}"
    );

    let timeline_svg = render_chart_from_value(
        "timeline",
        &serde_json::json!({
            "theme": {
                "x_axis_stroke_color": "#cd34ef",
                "series_colors": ["#119988"],
                "background_color": "#fafafa"
            },
            "periods": [{"label": "Q1", "events": ["Launch"]}]
        }),
    )
    .unwrap();
    assert!(
        timeline_svg.contains("#CD34EF")
            && timeline_svg.contains("#198")
            && timeline_svg.contains("#FAFAFA"),
        "{timeline_svg}"
    );

    let radar_svg = render_chart_from_value(
        "radar",
        &serde_json::json!({
            "theme": { "background_color": "#102030", "series_colors": ["#ff5500"] },
            "indicators": [{"name": "A", "max": 10}, {"name": "B", "max": 10}, {"name": "C", "max": 10}],
            "series_list": [{"name": "R", "data": [5, 7, 8]}]
        }),
    )
    .unwrap();
    assert!(
        radar_svg.contains("#102030") && radar_svg.contains("#F50"),
        "{radar_svg}"
    );

    let scatter_svg = render_chart_from_value(
        "scatter",
        &serde_json::json!({
            "theme": { "y_axis_font_color": "#019876", "series_colors": ["#aa3377"] },
            "x_axis_config": {},
            "series_list": [{"name": "P", "data": [1, 2, 3, 4]}]
        }),
    )
    .unwrap();
    assert!(
        scatter_svg.contains("#019876") && scatter_svg.contains("#A37"),
        "{scatter_svg}"
    );

    // 4. MultiChart inherits inline theme object to heterogeneous children (grid bg + texts).
    let multi_svg = render_chart_from_json(
        "multi",
        &serde_json::json!({
            "columns": 2,
            "theme": {
                "extends": "dark",
                "background_color": "#121826",
                "sub_title_font_color": "#94a3b8",
                "series_colors": ["#38bdf8"]
            },
            "texts": [{"text": "Footer", "left": 8, "bottom": 6, "reserve": true}],
            "child_charts": [
                {
                    "type": "bar",
                    "x_axis_data": ["X"],
                    "series_list": [{"name": "B", "data": [10]}]
                },
                {
                    "type": "table",
                    "data": [["K", "V"], ["a", "1"]]
                }
            ]
        })
        .to_string(),
    )
    .unwrap();
    assert!(
        multi_svg.contains("#121826") && multi_svg.contains("#38BDF8"),
        "{multi_svg}"
    );

    // 5. Compiled diagram chart JSONs accept inline theme objects (including Mermaid adapters).
    #[cfg(feature = "mermaid")]
    {
        let pie_svg = render_chart_from_value(
            "mermaid",
            &serde_json::json!({
                "theme": { "background_color": "#18181b", "series_colors": ["#22c55e", "#eab308"] },
                "source": "pie\n  \"Pass\" : 70\n  \"Fail\" : 30"
            }),
        )
        .unwrap();
        assert!(
            pie_svg.contains("#18181B") && pie_svg.contains("#22C55E"),
            "{pie_svg}"
        );

        let fc_svg = render_chart_from_value(
            "mermaid",
            &serde_json::json!({
                "theme": { "background_color": "#1e1b4b", "series_colors": ["#f43f5e"] },
                "source": "flowchart LR\n  A --> B"
            }),
        )
        .unwrap();
        assert!(fc_svg.contains("#1E1B4B"), "{fc_svg}");
    }

    // Global theme registry & render_fingerprint remain untouched.
    assert_eq!(themes_before, list_theme_name());
    assert_eq!(fp_before, render_fingerprint());
}

#[test]
fn venn_stroke_width_allows_zero_and_schema_uses_minimum_zero() {
    use charts_rs::{SchemaLevel, chart_json_schema_with, validate_chart_json};

    let full = chart_json_schema_with("venn", SchemaLevel::Full).unwrap();
    let sw_schema = &full["properties"]["stroke_width"];
    assert_eq!(sw_schema["type"], "number");
    assert_eq!(sw_schema["minimum"], 0);
    assert!(sw_schema.get("exclusiveMinimum").is_none());

    let valid_zero = serde_json::json!({
        "data": [
            {"sets": ["A"], "value": 10},
            {"sets": ["B"], "value": 10},
            {"sets": ["A", "B"], "value": 3}
        ],
        "stroke_width": 0
    });
    assert!(
        validate_chart_json("venn", &valid_zero).unwrap().is_empty(),
        "venn.stroke_width = 0 should be accepted"
    );
    let svg = charts_rs::render_chart_from_value("venn", &valid_zero).unwrap();
    assert!(svg.starts_with("<svg"));
    assert!(!svg.contains("NaN") && !svg.contains("inf"));

    let invalid_neg = serde_json::json!({
        "data": [{"sets": ["A"], "value": 10}],
        "stroke_width": -0.5
    });
    let issues = validate_chart_json("venn", &invalid_neg).unwrap();
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].path, "stroke_width");
    assert_eq!(issues[0].code, "out_of_range");
}
