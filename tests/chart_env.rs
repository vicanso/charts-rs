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

#[cfg(any(feature = "dot", all(feature = "sources", feature = "mermaid")))]
use charts_rs::DiagramRenderOptions;
#[cfg(all(feature = "sources", any(feature = "mermaid", feature = "dot")))]
use charts_rs::convert_and_render_source;
use charts_rs::{
    BarChart, CalendarChart, Chart, ChartEnv, ChildChart, ChordChart, ChordLink, ChordNode,
    DEFAULT_FONT_DATA, Error, FlowLine, GraphChart, GraphLink, GraphNode, LinesChart, MapChart,
    MapRegion, MarkdownOptions, MultiChart, RenderLimits, RepairOptions, Series, SunburstData,
    THEME_DARK, TableChart, TreeChart, TreemapChart, add_theme, get_theme, list_geo_json,
    list_registered_themes, list_themes, register_geo_json, render_chart_from_json,
    render_chart_from_json_with_limits, render_chart_from_value,
    render_chart_from_value_with_limits, render_chart_with_limits, render_fingerprint,
    render_markdown, repair_chart_json, repair_chart_json_with_options, validate_chart_json,
    validate_chart_json_with_limits,
};
#[cfg(feature = "dot")]
use charts_rs::{
    Color, DiagramLanguage, DotChart, render_diagram, repair_diagram, validate_diagram,
};
#[cfg(feature = "sources")]
use charts_rs::{SourceFormat, convert_source};

fn limits_with(f: impl FnOnce(&mut RenderLimits)) -> RenderLimits {
    let mut l = RenderLimits::default();
    f(&mut l);
    l
}

fn renamed_roboto_with_advance_scale(
    target_name_6: &str,
    advance_num: u16,
    advance_den: u16,
    tag: u64,
) -> Vec<u8> {
    assert_eq!(target_name_6.len(), "Roboto".len());
    let mut bytes = DEFAULT_FONT_DATA.to_vec();
    let u32_at =
        |data: &[u8], at: usize| u32::from_be_bytes(data[at..at + 4].try_into().unwrap()) as usize;
    let count = u16::from_be_bytes([bytes[4], bytes[5]]) as usize;
    let find_table = |data: &[u8], name: &[u8; 4]| -> (usize, usize) {
        (0..count)
            .map(|i| 12 + i * 16)
            .find(|&rec| &data[rec..rec + 4] == name)
            .map(|rec| (u32_at(data, rec + 8), u32_at(data, rec + 12)))
            .unwrap()
    };

    // Mutate `head.modified` so the binary hash is distinct per tenant.
    let (head_off, _) = find_table(&bytes, b"head");
    bytes[head_off + 28..head_off + 36].copy_from_slice(&tag.to_be_bytes());

    // Rewrite family name strings from UTF-16BE "Roboto" to `target_name_6`.
    let utf16 = |text: &str| -> Vec<u8> { text.bytes().flat_map(|b| [0, b]).collect() };
    let (from, to) = (utf16("Roboto"), utf16(target_name_6));
    let (name_off, name_len) = find_table(&bytes, b"name");
    let mut at = name_off;
    while at + from.len() <= name_off + name_len {
        if bytes[at..at + from.len()] == from[..] {
            bytes[at..at + to.len()].copy_from_slice(&to);
            at += from.len();
        } else {
            at += 1;
        }
    }

    // Scale `hmtx` horizontal advance widths so font shapers and resvg/krilla
    // measure genuinely different text widths for the same family name.
    let (hhea_off, _) = find_table(&bytes, b"hhea");
    let num_hmetrics = u16::from_be_bytes([bytes[hhea_off + 34], bytes[hhea_off + 35]]) as usize;
    let (hmtx_off, _) = find_table(&bytes, b"hmtx");
    for i in 0..num_hmetrics {
        let entry = hmtx_off + i * 4;
        let adv = u16::from_be_bytes([bytes[entry], bytes[entry + 1]]);
        let scaled = ((u32::from(adv) * u32::from(advance_num)) / u32::from(advance_den))
            .clamp(if adv == 0 { 0 } else { 1 }, 30_000) as u16;
        bytes[entry..entry + 2].copy_from_slice(&scaled.to_be_bytes());
    }

    bytes
}

#[test]
fn chart_env_hermetic_baseline_from_global_cow_and_fingerprint() {
    fn assert_send_sync_clone_default<T: Send + Sync + Clone + Default>() {}
    assert_send_sync_clone_default::<ChartEnv>();

    let hermetic_before = ChartEnv::new();
    let mut expected_themes: Vec<String> = list_themes().iter().map(|s| (*s).to_string()).collect();
    expected_themes.sort_unstable();
    assert_eq!(hermetic_before.get_font_families().unwrap(), vec!["Roboto"]);
    assert_eq!(hermetic_before.list_registered_themes(), expected_themes);
    assert!(hermetic_before.list_geo_json().is_empty());

    let baseline_fp = hermetic_before.render_fingerprint();
    assert_eq!(baseline_fp, ChartEnv::default().render_fingerprint());

    // Mutate the process-global registries with unique test-only names.
    add_theme("env_global_only_theme", (*get_theme(THEME_DARK)).clone());
    register_geo_json(
        "env_global_only_map",
        serde_json::json!({
            "type": "FeatureCollection",
            "features": [{
                "type": "Feature",
                "properties": {"name": "GlobalIsle"},
                "geometry": {"type": "Polygon", "coordinates": [[[0,0],[1,0],[1,1],[0,0]]]}
            }]
        }),
    )
    .unwrap();
    assert!(
        list_registered_themes()
            .iter()
            .any(|t| t == "env_global_only_theme")
    );
    assert!(list_geo_json().iter().any(|g| g == "env_global_only_map"));

    // Neither existing nor fresh `ChartEnv::new()` absorbs global mutations.
    assert_eq!(hermetic_before.list_registered_themes(), expected_themes);
    assert!(hermetic_before.list_geo_json().is_empty());
    assert_eq!(hermetic_before.render_fingerprint(), baseline_fp);

    let hermetic_after = ChartEnv::new();
    assert_eq!(hermetic_after.list_registered_themes(), expected_themes);
    assert!(hermetic_after.list_geo_json().is_empty());
    assert_eq!(hermetic_after.render_fingerprint(), baseline_fp);

    // `ChartEnv::from_global()` captures global state and clones CoW until mutated.
    let snap = ChartEnv::from_global();
    assert!(
        snap.list_registered_themes()
            .iter()
            .any(|t| t == "env_global_only_theme")
    );
    assert!(
        snap.list_geo_json()
            .iter()
            .any(|g| g == "env_global_only_map")
    );
    assert_ne!(snap.render_fingerprint(), baseline_fp);

    let mut forked = snap.clone();
    assert_eq!(forked.render_fingerprint(), snap.render_fingerprint());
    forked.add_theme("env_fork_only_theme", (*get_theme(THEME_DARK)).clone());
    assert!(
        forked
            .list_registered_themes()
            .iter()
            .any(|t| t == "env_fork_only_theme")
    );
    assert!(
        !snap
            .list_registered_themes()
            .iter()
            .any(|t| t == "env_fork_only_theme")
    );
    assert_ne!(forked.render_fingerprint(), snap.render_fingerprint());
}

#[test]
fn chart_env_same_thread_multi_tenant_same_family_font_isolation() {
    let narrow_bytes = renamed_roboto_with_advance_scale("TenFnt", 1, 2, 0xA1A1_0001);
    let wide_bytes = renamed_roboto_with_advance_scale("TenFnt", 2, 1, 0xB2B2_0002);

    let mut env_narrow = ChartEnv::new();
    env_narrow.add_font_buffers([narrow_bytes]).unwrap();

    let mut env_wide = ChartEnv::new();
    env_wide.add_font_buffers([wide_bytes]).unwrap();

    // Interleave measurements back-to-back on the same thread to exercise
    // `(registry_id, generation)` TLS cache keying.
    let w_narrow_1 = env_narrow
        .measure_text_width_family("TenFnt", 16.0, "Hello World")
        .unwrap()
        .width();
    let w_wide_1 = env_wide
        .measure_text_width_family("TenFnt", 16.0, "Hello World")
        .unwrap()
        .width();
    let w_narrow_2 = env_narrow
        .measure_text_width_family("TenFnt", 16.0, "Hello World")
        .unwrap()
        .width();
    assert_eq!(w_narrow_1, w_narrow_2);
    assert!(
        w_wide_1 > w_narrow_1 * 2.5,
        "expected wide ({w_wide_1}) >> narrow ({w_narrow_1})"
    );

    // Build a chart with `font_family = "TenFnt"` and verify outline path output differs.
    let mut bar = BarChart::new(
        vec![Series {
            name: "TenFntSeries".to_string(),
            data: vec![Some(10.0), Some(20.0)],
            ..Default::default()
        }],
        vec!["Alpha".to_string(), "Beta".to_string()],
    );
    bar.font_family = "TenFnt".to_string();
    bar.title.text = "TenantMetrics".to_string();
    bar.text_as_paths = true;

    let path_svg_narrow = env_narrow.render_chart(&bar).unwrap();
    let path_svg_wide = env_wide.render_chart(&bar).unwrap();
    assert!(path_svg_narrow.contains("<path "));
    assert!(!path_svg_narrow.contains("<text "));
    assert_ne!(path_svg_narrow, path_svg_wide);

    // Also exercise isolated lazy raster and PDF font databases when enabled.
    #[cfg(any(feature = "png", feature = "pdf"))]
    let text_svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="320" height="60"><text x="10" y="38" font-family="TenFnt" font-size="24" fill="#111">TenantExport</text></svg>"##;

    #[cfg(feature = "png")]
    {
        let png_narrow = env_narrow.svg_to_png(text_svg).unwrap();
        let png_wide = env_wide.svg_to_png(text_svg).unwrap();
        assert!(png_narrow.starts_with(b"\x89PNG"));
        assert!(png_wide.starts_with(b"\x89PNG"));
        assert_ne!(png_narrow, png_wide);
    }

    #[cfg(feature = "pdf")]
    {
        let pdf_narrow = env_narrow.svg_to_pdf(text_svg).unwrap();
        let pdf_wide = env_wide.svg_to_pdf(text_svg).unwrap();
        assert!(pdf_narrow.starts_with(b"%PDF-"));
        assert!(pdf_wide.starts_with(b"%PDF-"));
        assert_ne!(pdf_narrow, pdf_wide);
    }
}

#[test]
fn typed_chart_and_dyn_chart_enforce_all_render_limits_while_bare_svg_is_unbounded() {
    // 1. Bare `.svg()` remains unbounded (2.x compatibility), while typed limited
    // entry points (`render_chart_with_limits`, `&dyn Chart`, `ChartEnv::render_chart`,
    // and `env.scope(|| chart.svg())`) enforce `max_canvas_side`.
    let mut wide_bar = BarChart::new(
        vec![Series {
            name: "s".to_string(),
            data: vec![Some(10.0), Some(20.0)],
            ..Default::default()
        }],
        vec!["A".to_string(), "B".to_string()],
    );
    wide_bar.width = 4000.0;
    assert!(wide_bar.svg().unwrap().contains("<svg"));

    let tight_side = limits_with(|l| l.max_canvas_side = 1000.0);
    let err = render_chart_with_limits(&wide_bar, &tight_side).unwrap_err();
    assert!(matches!(
        err,
        Error::LimitExceeded {
            limit: "max_canvas_side",
            ..
        }
    ));
    let dyn_bar: &dyn Chart = &wide_bar;
    let err = render_chart_with_limits(dyn_bar, &tight_side).unwrap_err();
    assert!(matches!(
        err,
        Error::LimitExceeded {
            limit: "max_canvas_side",
            ..
        }
    ));
    let side_env = ChartEnv::new().with_limits(tight_side);
    assert!(matches!(
        side_env.render_chart(dyn_bar),
        Err(Error::LimitExceeded {
            limit: "max_canvas_side",
            ..
        })
    ));
    assert!(matches!(
        side_env.scope(|| wide_bar.svg()),
        Err(Error::LimitExceeded {
            limit: "max_canvas_side",
            ..
        })
    ));

    // 2. `max_data_points` across series_list and non-series_list charts + MultiChart.
    let tight_points = limits_with(|l| l.max_data_points = 10);
    let many_pts_bar = BarChart::new(
        vec![Series {
            name: "s".to_string(),
            data: vec![Some(1.0); 12],
            ..Default::default()
        }],
        vec!["X".to_string(); 4],
    );
    assert!(matches!(
        render_chart_with_limits(&many_pts_bar, &tight_points),
        Err(Error::LimitExceeded {
            limit: "max_data_points",
            ..
        })
    ));

    let large_table = TableChart::new(vec![vec!["c".to_string(); 4]; 4]);
    assert!(large_table.svg().is_ok());
    assert!(matches!(
        render_chart_with_limits(&large_table, &tight_points),
        Err(Error::LimitExceeded {
            limit: "max_data_points",
            ..
        })
    ));

    let mut treemap = TreemapChart::new(vec![]);
    treemap.series_data = (0..12)
        .map(|i| SunburstData {
            name: format!("N{i}"),
            value: 10.0,
            children: vec![],
            color: None,
        })
        .collect();
    assert!(matches!(
        render_chart_with_limits(&treemap, &tight_points),
        Err(Error::LimitExceeded {
            limit: "max_data_points",
            ..
        })
    ));

    let small_bar_a = BarChart::new(
        vec![Series {
            name: "a".to_string(),
            data: vec![Some(1.0), Some(2.0), Some(3.0)],
            ..Default::default()
        }],
        vec!["1".to_string(), "2".to_string(), "3".to_string()],
    );
    let small_bar_b = small_bar_a.clone();
    let mut mc = MultiChart::new();
    mc.charts = vec![
        ChildChart::Bar(small_bar_a, None),
        ChildChart::Bar(small_bar_b, None),
    ];
    // Each child has 3 + 3 = 6 points (<= 10), but combined they have 12 (> 10).
    assert!(mc.svg().is_ok());
    assert!(matches!(
        render_chart_with_limits(&mc, &tight_points),
        Err(Error::LimitExceeded {
            limit: "max_data_points",
            ..
        })
    ));

    // 3. `max_nodes` and `max_edges`.
    let nodes: Vec<GraphNode> = (0..8)
        .map(|i| GraphNode {
            name: format!("N{i}"),
            ..Default::default()
        })
        .collect();
    let links: Vec<GraphLink> = (0..7)
        .map(|i| GraphLink::from((format!("N{i}").as_str(), format!("N{}", i + 1).as_str())))
        .collect();
    let graph = GraphChart::new(nodes, links);
    assert!(graph.svg().is_ok());
    assert!(matches!(
        render_chart_with_limits(&graph, &limits_with(|l| l.max_nodes = 5)),
        Err(Error::LimitExceeded {
            limit: "max_nodes",
            ..
        })
    ));
    assert!(matches!(
        render_chart_with_limits(&graph, &limits_with(|l| l.max_edges = 4)),
        Err(Error::LimitExceeded {
            limit: "max_edges",
            ..
        })
    ));

    // 4. `max_nesting_depth`.
    let mut leaf = SunburstData {
        name: "Leaf".to_string(),
        value: 5.0,
        children: vec![],
        color: None,
    };
    for depth in (0..5).rev() {
        leaf = SunburstData {
            name: format!("D{depth}"),
            value: 0.0,
            children: vec![leaf],
            color: None,
        };
    }
    let deep_tree = TreeChart::new(vec![leaf]);
    assert!(deep_tree.svg().is_ok());
    assert!(matches!(
        render_chart_with_limits(&deep_tree, &limits_with(|l| l.max_nesting_depth = 3)),
        Err(Error::LimitExceeded {
            limit: "max_nesting_depth",
            ..
        })
    ));

    // 5. `max_layout_work`.
    let chord_nodes: Vec<ChordNode> = ["A", "B", "C", "D"]
        .into_iter()
        .map(ChordNode::from)
        .collect();
    let chord_links = vec![
        ChordLink::from(("A", "B", 10.0)),
        ChordLink::from(("B", "C", 20.0)),
        ChordLink::from(("C", "D", 15.0)),
        ChordLink::from(("D", "A", 12.0)),
    ];
    let chord = ChordChart::new(chord_nodes, chord_links);
    assert!(chord.svg().is_ok());
    assert!(matches!(
        render_chart_with_limits(&chord, &limits_with(|l| l.max_layout_work = 5)),
        Err(Error::LimitExceeded {
            limit: "max_layout_work",
            ..
        })
    ));

    // 6. `max_svg_bytes`.
    let normal_bar = BarChart::new(
        vec![Series {
            name: "s".to_string(),
            data: vec![Some(5.0), Some(8.0)],
            ..Default::default()
        }],
        vec!["A".to_string(), "B".to_string()],
    );
    assert!(matches!(
        render_chart_with_limits(&normal_bar, &limits_with(|l| l.max_svg_bytes = 64)),
        Err(Error::LimitExceeded {
            limit: "max_svg_bytes",
            ..
        })
    ));

    // 7. `chart_from_json` enforces `max_json_bytes` and `max_data_points`.
    let json_env = ChartEnv::new().with_limits(limits_with(|l| l.max_json_bytes = 64));
    assert!(matches!(
        json_env.chart_from_json::<BarChart>(
            r#"{"series_list":[{"name":"long_series_name","data":[1,2,3,4,5]}],"x_axis_data":["A","B","C","D","E"]}"#
        ),
        Err(Error::LimitExceeded {
            limit: "max_json_bytes",
            ..
        })
    ));

    // 8. `max_dot_source` on typed `DotChart`.
    #[cfg(feature = "dot")]
    {
        let dot = DotChart::new("digraph { Alpha -> Beta; Beta -> Gamma; Gamma -> Delta; }");
        assert!(dot.svg().is_ok());
        assert!(matches!(
            render_chart_with_limits(&dot, &limits_with(|l| l.max_dot_source = 16)),
            Err(Error::Diagram {
                language: "dot",
                code: "limit_exceeded",
                ..
            })
        ));
    }
}

#[cfg(feature = "dot")]
#[test]
fn external_dot_struct_constructed_outside_scope_renders_with_env_theme() {
    let mut tenant_theme = (*get_theme(THEME_DARK)).clone();
    tenant_theme.background_color = Color::from((18, 52, 86));
    tenant_theme.title.font.color = Color::from((250, 200, 10));

    let mut env = ChartEnv::new();
    env.add_theme("tenant_dot_only", tenant_theme);

    // Constructed *outside* `env.scope`: global theme registry does not contain `"tenant_dot_only"`.
    let dot = DotChart::new_with_theme("digraph { label=\"T\"; A -> B }", "tenant_dot_only");

    assert!(dot.svg().is_err());

    let rendered = env.render_chart(&dot).unwrap();
    assert!(
        rendered.contains("#123456"),
        "expected custom bg in {rendered}"
    );
}

#[cfg(feature = "dot")]
#[test]
fn external_dot_tenant_dark_and_default_json_honor_env_themes() {
    // 1. Tenant-themed DotChart with title_text and dark_theme constructed outside `env`
    // must emit light dark-mode title text rather than leaving global #464646 unflipped.
    let mut tenant_light = (*get_theme("light")).clone();
    tenant_light.background_color = Color::from((240, 245, 255));
    tenant_light.title.font.color = Color::from((18, 52, 86));
    tenant_light.sub_title.font.color = Color::from((34, 68, 102));

    let mut env_tenant = ChartEnv::new();
    env_tenant.add_theme("tenant_adaptive_dot", tenant_light);

    let mut dot = DotChart::new_with_theme("digraph { A -> B }", "tenant_adaptive_dot");
    dot.title.text = "Tenant Adaptive Title".to_string();
    dot.sub_title.text = "Tenant Adaptive Sub".to_string();
    dot.dark_theme = Some(get_theme(THEME_DARK));

    let dark_svg = env_tenant.render_chart(&dot).unwrap();
    assert!(
        dark_svg.contains("@media (prefers-color-scheme: dark)"),
        "expected adaptive dark CSS:\n{dark_svg}"
    );
    let lower_dark = dark_svg.to_ascii_lowercase();
    assert!(
        !lower_dark.contains("#464646"),
        "dark-mode title/subtitle must not keep global light #464646:\n{dark_svg}"
    );
    assert!(
        lower_dark.contains("#eef1f8") || lower_dark.contains("#eee"),
        "expected dark theme light title color in adaptive CSS:\n{dark_svg}"
    );

    // 2. DotChart::from_json without `"theme"` constructed outside `ChartEnv` must NOT
    // misclassify global light `#ffffff` / `"Roboto"` / `#464646` as explicit overrides
    // when rendered inside a `ChartEnv` that customized `"light"`.
    let custom_font_bytes = renamed_roboto_with_advance_scale("TenLgt", 3, 2, 0xC3C3_0003);
    let mut env_custom_light = ChartEnv::new();
    env_custom_light
        .add_font_buffers([custom_font_bytes])
        .unwrap();
    let mut light_override = (*get_theme("light")).clone();
    light_override.background_color = Color::from((244, 248, 252));
    light_override.font_family = "TenLgt".to_string();
    light_override.title.font.color = Color::from((17, 34, 51));
    env_custom_light.add_theme("light", light_override);

    let json_dot = DotChart::from_json(
        r#"{"source": "digraph { A -> B }", "title_text": "Default Light Title", "texts": [{"text": "EnvWatermark", "left": 8, "bottom": 8}]}"#,
    )
    .unwrap();
    let rendered_default = env_custom_light.render_chart(&json_dot).unwrap();
    let lower_def = rendered_default.to_ascii_lowercase();
    assert!(
        lower_def.contains("#f4f8fc"),
        "expected customized light background #f4f8fc:\n{rendered_default}"
    );
    assert!(
        lower_def.contains("#123") || lower_def.contains("#112233"),
        "expected customized light title color #112233:\n{rendered_default}"
    );
    assert!(
        rendered_default.contains(r#"font-family="TenLgt""#),
        "expected customized light font TenLgt:\n{rendered_default}"
    );
    assert!(
        rendered_default.contains("EnvWatermark") && !rendered_default.contains("Roboto"),
        "watermark and canvas default font must use TenLgt without Roboto fallback:\n{rendered_default}"
    );
}

#[cfg(all(feature = "sources", feature = "dot"))]
#[test]
fn convert_and_render_source_rolls_back_nodes_once_across_stages() {
    // Two edges define exactly 3 distinct modules (`root`, `child1`, `child2`).
    let go_mod = "root child1\nroot child2\n";
    let env_exact = ChartEnv::new().with_limits(limits_with(|l| l.max_nodes = 3));
    let (converted, svg) = env_exact
        .convert_and_render_source(
            SourceFormat::GoModGraph,
            go_mod,
            &DiagramRenderOptions::default(),
        )
        .unwrap();
    assert!(converted.source.contains("child1"));
    assert!(svg.contains("<svg"));

    // Reducing `max_nodes` to 2 must fail (`1x` budget is 3, never 6).
    let env_too_tight = ChartEnv::new().with_limits(limits_with(|l| l.max_nodes = 2));
    assert!(
        env_too_tight
            .convert_and_render_source(
                SourceFormat::GoModGraph,
                go_mod,
                &DiagramRenderOptions::default()
            )
            .is_err()
    );

    // Deterministic work budget flows through the continuous ledger frame cleanly.
    let env_low_work = ChartEnv::new().with_limits(limits_with(|l| l.max_layout_work = 1));
    let (_, low_work_svg) = env_low_work
        .convert_and_render_source(
            SourceFormat::GoModGraph,
            go_mod,
            &DiagramRenderOptions::default(),
        )
        .unwrap();
    assert!(low_work_svg.contains("<svg"));
}

#[cfg(all(feature = "sources", feature = "mermaid"))]
#[test]
fn convert_and_render_markdown_outline_rolls_back_nodes_once() {
    let outline = "# Root\n## BranchA\n## BranchB\n";
    let env_exact = ChartEnv::new().with_limits(limits_with(|l| l.max_nodes = 3));
    let (_, svg) = env_exact
        .convert_and_render_source(
            SourceFormat::MarkdownOutline,
            outline,
            &DiagramRenderOptions::default(),
        )
        .unwrap();
    assert!(svg.contains("<svg"));

    let env_too_tight = ChartEnv::new().with_limits(limits_with(|l| l.max_nodes = 2));
    assert!(
        env_too_tight
            .convert_and_render_source(
                SourceFormat::MarkdownOutline,
                outline,
                &DiagramRenderOptions::default()
            )
            .is_err()
    );
}

#[test]
fn markdown_options_limits_isolate_or_inherit_outer_env_ledger() {
    let md = "\
First block:

```chart
{\"type\": \"graph\", \"nodes\": [{\"name\": \"A\"}, {\"name\": \"B\"}, {\"name\": \"C\"}], \"links\": [{\"source\": \"A\", \"target\": \"B\"}]}
```

Second block:

```chart
{\"type\": \"graph\", \"nodes\": [{\"name\": \"D\"}, {\"name\": \"E\"}, {\"name\": \"F\"}], \"links\": [{\"source\": \"D\", \"target\": \"E\"}]}
```
";

    let tight_outer = limits_with(|l| l.max_nodes = 4);
    let env = ChartEnv::new().with_limits(tight_outer);

    // When `MarkdownOptions::limits` is `None`, blocks share the outer `ChartEnv`
    // ledger frame: block 1 uses 3 nodes (ok), block 2 accumulates to 6 > 4 (fails).
    let inherited = env.render_markdown(md, &MarkdownOptions::default());
    assert_eq!(inherited.blocks, 2);
    assert_eq!(inherited.markdown.matches("<svg").count(), 1);
    assert_eq!(inherited.issues.len(), 1);
    assert!(
        inherited.issues[0].message.contains("max_nodes"),
        "unexpected issue: {:?}",
        inherited.issues
    );

    // When `MarkdownOptions::limits` is `Some`, each block enters its own
    // independent ledger frame overriding the tighter outer `ChartEnv` budget.
    let loose_block = limits_with(|l| l.max_nodes = 5);
    let mut isolated_opts = MarkdownOptions::default();
    isolated_opts.limits = Some(loose_block);
    let isolated = env.render_markdown(md, &isolated_opts);
    assert!(isolated.issues.is_empty(), "{:?}", isolated.issues);
    assert_eq!(isolated.blocks, 2);
    assert_eq!(isolated.markdown.matches("<svg").count(), 2);
}

#[test]
fn calendar_chart_enforces_days_and_auto_size_limits() {
    let huge_json = r#"{"start_date":"0001-01-01","end_date":"9999-12-31"}"#;
    let huge_val: serde_json::Value = serde_json::from_str(huge_json).unwrap();
    let defaults = RenderLimits::default();

    let issues = validate_chart_json_with_limits("calendar", &huge_val, &defaults).unwrap();
    assert!(
        issues
            .iter()
            .any(|i| i.path == "end_date" && i.feature == Some("limit.max_nodes")),
        "expected max_nodes issue on end_date: {issues:?}"
    );
    assert!(
        issues
            .iter()
            .any(|i| i.path == "width" && i.feature == Some("limit.max_canvas_side")),
        "expected max_canvas_side issue on width: {issues:?}"
    );

    let multi_val = serde_json::json!({"child_charts": [{"type": "calendar", "start_date": "0001-01-01", "end_date": "9999-12-31"}]});
    let multi_issues = validate_chart_json_with_limits("multi", &multi_val, &defaults).unwrap();
    assert!(
        multi_issues
            .iter()
            .any(|i| i.path == "child_charts[0].end_date" && i.feature == Some("limit.max_nodes")),
        "expected child_charts[0].end_date issue: {multi_issues:?}"
    );
    assert!(
        multi_issues.iter().any(
            |i| i.path == "child_charts[0].width" && i.feature == Some("limit.max_canvas_side")
        ),
        "expected child_charts[0].width issue: {multi_issues:?}"
    );

    // Fails immediately before allocating millions of `<rect>` elements.
    let err_json =
        render_chart_from_json_with_limits("calendar", huge_json, &defaults).unwrap_err();
    assert!(
        matches!(err_json, Error::LimitExceeded { .. }),
        "expected LimitExceeded, got {err_json:?}"
    );
    let err_val =
        render_chart_from_value_with_limits("calendar", &huge_val, &defaults).unwrap_err();
    assert!(
        matches!(err_val, Error::LimitExceeded { .. }),
        "expected LimitExceeded, got {err_val:?}"
    );

    // Large node budget still hits auto-computed `max_canvas_side`.
    let high_nodes = limits_with(|l| l.max_nodes = 10_000_000);
    assert!(matches!(
        render_chart_from_json_with_limits("calendar", huge_json, &high_nodes),
        Err(Error::LimitExceeded {
            limit: "max_canvas_side",
            ..
        })
    ));

    // Large canvas budget still hits calendar-day `max_nodes`.
    let high_side = limits_with(|l| l.max_canvas_side = 100_000_000.0);
    assert!(matches!(
        render_chart_from_json_with_limits("calendar", huge_json, &high_side),
        Err(Error::LimitExceeded {
            limit: "max_nodes",
            ..
        })
    ));

    // 1-day range with oversized `cell_size` fails `max_canvas_side` in both validation and render.
    let wide_day = serde_json::json!({
        "start_date": "2024-01-01",
        "end_date": "2024-01-01",
        "cell_size": 20000
    });
    let wide_issues = validate_chart_json_with_limits("calendar", &wide_day, &defaults).unwrap();
    assert!(
        wide_issues
            .iter()
            .any(|i| i.path == "width" && i.feature == Some("limit.max_canvas_side")),
        "{wide_issues:?}"
    );
    assert!(matches!(
        render_chart_from_value_with_limits("calendar", &wide_day, &defaults),
        Err(Error::LimitExceeded {
            limit: "max_canvas_side",
            ..
        })
    ));

    // 2024 (366 days) with `dark_theme` succeeds at exact 1x `max_nodes = 366` and fails at 365.
    let leap_year_dark = serde_json::json!({
        "start_date": "2024-01-01",
        "end_date": "2024-12-31",
        "dark_theme": "dark"
    });
    assert!(
        render_chart_from_value_with_limits(
            "calendar",
            &leap_year_dark,
            &limits_with(|l| l.max_nodes = 366)
        )
        .is_ok()
    );
    assert!(matches!(
        render_chart_from_value_with_limits(
            "calendar",
            &leap_year_dark,
            &limits_with(|l| l.max_nodes = 365)
        ),
        Err(Error::LimitExceeded {
            limit: "max_nodes",
            ..
        })
    ));
}

#[test]
fn multi_chart_and_table_chart_enforce_composed_and_auto_max_canvas_side() {
    let tight_side = limits_with(|l| l.max_canvas_side = 1000.0);

    let make_bar = || {
        let mut b = BarChart::new(
            vec![Series {
                name: "s".to_string(),
                data: vec![Some(10.0), Some(20.0)],
                ..Default::default()
            }],
            vec!["A".to_string(), "B".to_string()],
        );
        b.width = 400.0;
        b.height = 400.0;
        b
    };

    // Stacked children (3 * 400 > 1000) fail `max_canvas_side`.
    let mut stacked = MultiChart::new();
    stacked.charts = vec![
        ChildChart::Bar(make_bar(), None),
        ChildChart::Bar(make_bar(), None),
        ChildChart::Bar(make_bar(), None),
    ];
    assert!(stacked.svg().is_ok());
    assert!(matches!(
        render_chart_with_limits(&stacked, &tight_side),
        Err(Error::LimitExceeded {
            limit: "max_canvas_side",
            ..
        })
    ));

    // Positioned child with large `(x, y)` offset fails `max_canvas_side`.
    let mut offset = MultiChart::new();
    offset.charts = vec![ChildChart::Bar(make_bar(), Some((900.0, 200.0)))];
    assert!(matches!(
        render_chart_with_limits(&offset, &tight_side),
        Err(Error::LimitExceeded {
            limit: "max_canvas_side",
            ..
        })
    ));

    // Grid layout whose rows grow past `max_canvas_side`.
    let mut grid = MultiChart::new();
    grid.columns = 2;
    grid.charts = (0..6).map(|_| ChildChart::Bar(make_bar(), None)).collect();
    assert!(matches!(
        render_chart_with_limits(&grid, &tight_side),
        Err(Error::LimitExceeded {
            limit: "max_canvas_side",
            ..
        })
    ));

    // MultiChart JSON stacked children also fail `max_canvas_side`.
    let multi_json = serde_json::json!({
        "child_charts": [
            {"type": "bar", "width": 400, "height": 400, "x_axis_data": ["A"], "series_list": [{"name": "S", "data": [1]}]},
            {"type": "bar", "width": 400, "height": 400, "x_axis_data": ["A"], "series_list": [{"name": "S", "data": [1]}]},
            {"type": "bar", "width": 400, "height": 400, "x_axis_data": ["A"], "series_list": [{"name": "S", "data": [1]}]}
        ]
    });
    assert!(matches!(
        render_chart_from_value_with_limits("multi", &multi_json, &tight_side),
        Err(Error::LimitExceeded {
            limit: "max_canvas_side",
            ..
        })
    ));

    // Auto-sized `TableChart` whose height grows beyond `max_canvas_side`.
    let mut rows = vec![vec!["Col".to_string()]];
    rows.extend((0..25).map(|i| vec![format!("Row {i}")]));
    let mut table = TableChart::new(rows);
    table.width = 400.0;
    table.height = 200.0;
    table.body.row_height = 50.0;
    assert!(table.svg().is_ok());
    assert!(matches!(
        render_chart_with_limits(&table, &tight_side),
        Err(Error::LimitExceeded {
            limit: "max_canvas_side",
            ..
        })
    ));

    let table_json = serde_json::json!({
        "width": 400,
        "height": 200,
        "body_row_height": 50,
        "data": (0..26).map(|i| vec![format!("R{i}")]).collect::<Vec<_>>()
    });
    assert!(matches!(
        render_chart_from_value_with_limits("table", &table_json, &tight_side),
        Err(Error::LimitExceeded {
            limit: "max_canvas_side",
            ..
        })
    ));
}

#[test]
fn map_and_lines_enforce_max_data_points_on_region_vertices() {
    let ring: Vec<(f64, f64)> = (0..50).map(|i| (f64::from(i), f64::from(i % 2))).collect();
    let region = MapRegion {
        name: "BigPoly".to_string(),
        polygons: vec![vec![ring]],
    };

    // 1 region + 50 vertices = 51 data points.
    let map = MapChart::new(vec![region.clone()], vec![]);
    assert!(map.svg().is_ok());
    assert!(render_chart_with_limits(&map, &limits_with(|l| l.max_data_points = 51)).is_ok());
    assert!(matches!(
        render_chart_with_limits(&map, &limits_with(|l| l.max_data_points = 50)),
        Err(Error::LimitExceeded {
            limit: "max_data_points",
            ..
        })
    ));
    let env_tight = ChartEnv::new().with_limits(limits_with(|l| l.max_data_points = 50));
    assert!(matches!(
        env_tight.render_chart(&map),
        Err(Error::LimitExceeded {
            limit: "max_data_points",
            ..
        })
    ));

    let mut lines = LinesChart::new(vec![FlowLine::from(((0.0, 0.0), (10.0, 10.0), 1.0))]);
    lines.regions = vec![region];
    // 1 flow line + 1 region + 50 vertices = 52 data points.
    assert!(render_chart_with_limits(&lines, &limits_with(|l| l.max_data_points = 52)).is_ok());
    assert!(matches!(
        render_chart_with_limits(&lines, &limits_with(|l| l.max_data_points = 51)),
        Err(Error::LimitExceeded {
            limit: "max_data_points",
            ..
        })
    ));
}

#[test]
fn chart_env_chart_from_json_enforces_canvas_side_and_diagram_source_limits() {
    let env = ChartEnv::new().with_limits(RenderLimits::default());
    assert!(matches!(
        env.chart_from_json::<BarChart>(r#"{"width":1000000}"#),
        Err(Error::LimitExceeded {
            limit: "max_canvas_side",
            ..
        })
    ));
    assert!(matches!(
        env.chart_from_json::<BarChart>(r#"{"height":1000000}"#),
        Err(Error::LimitExceeded {
            limit: "max_canvas_side",
            ..
        })
    ));
    assert!(matches!(
        env.chart_from_json::<CalendarChart>(
            r#"{"start_date":"0001-01-01","end_date":"9999-12-31"}"#
        ),
        Err(Error::LimitExceeded {
            limit: "max_canvas_side",
            ..
        })
    ));
    assert!(matches!(
        env.chart_from_json::<MultiChart>(r#"{"child_charts":[{"type":"bar","width":1000000}]}"#),
        Err(Error::LimitExceeded {
            limit: "max_canvas_side",
            ..
        })
    ));

    // Valid JSON within limits succeeds and renders.
    let ok_bar = env
        .chart_from_json::<BarChart>(
            r#"{"width":400,"series_list":[{"name":"s","data":[1,2]}],"x_axis_data":["A","B"]}"#,
        )
        .unwrap();
    assert!(ok_bar.svg().unwrap().contains("<svg"));

    // Custom external `Chart` implementation stays compatible and still enforces JSON envelope.
    struct CustomChart;
    impl Chart for CustomChart {
        fn svg(&self) -> charts_rs::Result<String> {
            Ok("<svg/>".to_string())
        }
        fn from_json(_json: &str) -> charts_rs::Result<Self> {
            Ok(Self)
        }
    }
    assert!(matches!(
        env.chart_from_json::<CustomChart>(r#"{"width":1000000}"#),
        Err(Error::LimitExceeded {
            limit: "max_canvas_side",
            ..
        })
    ));
    assert!(
        env.chart_from_json::<CustomChart>(r#"{"width":400}"#)
            .is_ok()
    );

    // GeoJSON registered in env with > `max_data_points` vertices fails during `chart_from_json`.
    let ring: Vec<[f64; 2]> = (0..60).map(|i| [f64::from(i), f64::from(i % 2)]).collect();
    let mut map_env = ChartEnv::new().with_limits(limits_with(|l| l.max_data_points = 30));
    map_env
        .register_geo_json(
            "dense_poly",
            serde_json::json!({
                "type": "Feature",
                "properties": {"name": "Dense"},
                "geometry": {"type": "Polygon", "coordinates": [ring]}
            }),
        )
        .unwrap();
    assert!(matches!(
        map_env.chart_from_json::<MapChart>(r#"{"geo_json":"dense_poly"}"#),
        Err(Error::LimitExceeded {
            limit: "max_data_points",
            ..
        })
    ));

    #[cfg(feature = "dot")]
    {
        let dot_env = ChartEnv::new().with_limits(limits_with(|l| l.max_dot_source = 16));
        assert!(matches!(
            dot_env.chart_from_json::<DotChart>(r#"{"source":"digraph { Alpha -> Beta; }"}"#),
            Err(Error::LimitExceeded {
                limit: "max_dot_source",
                ..
            })
        ));
        assert!(matches!(
            dot_env.chart_from_json::<MultiChart>(
                r#"{"child_charts":[{"type":"dot","source":"digraph { Alpha -> Beta; }"}]}"#
            ),
            Err(Error::LimitExceeded {
                limit: "max_dot_source",
                ..
            })
        ));

        let generic_env = ChartEnv::new().with_limits(limits_with(|l| l.max_diagram_source = 16));
        assert!(matches!(
            generic_env.chart_from_json::<DotChart>(r#"{"source":"digraph { Alpha -> Beta; }"}"#),
            Err(Error::LimitExceeded {
                limit: "max_diagram_source",
                ..
            })
        ));
        assert!(matches!(
            generic_env
                .chart_from_json::<DotChart>(r#"{"width":1000000,"source":"digraph{A->B}"}"#),
            Err(Error::LimitExceeded {
                limit: "max_canvas_side",
                ..
            })
        ));
    }
}

fn renamed_roboto_with_weight(
    target_name_6: &str,
    weight: u16,
    is_italic: bool,
    tag: u64,
) -> Vec<u8> {
    assert_eq!(target_name_6.len(), "Roboto".len());
    let mut bytes = DEFAULT_FONT_DATA.to_vec();
    let u32_at =
        |data: &[u8], at: usize| u32::from_be_bytes(data[at..at + 4].try_into().unwrap()) as usize;
    let count = u16::from_be_bytes([bytes[4], bytes[5]]) as usize;
    let find_table = |data: &[u8], name: &[u8; 4]| -> (usize, usize) {
        (0..count)
            .map(|i| 12 + i * 16)
            .find(|&rec| &data[rec..rec + 4] == name)
            .map(|rec| (u32_at(data, rec + 8), u32_at(data, rec + 12)))
            .unwrap()
    };

    let (head_off, _) = find_table(&bytes, b"head");
    bytes[head_off + 28..head_off + 36].copy_from_slice(&tag.to_be_bytes());
    let mac_style = u16::from_be_bytes([bytes[head_off + 44], bytes[head_off + 45]]);
    let new_mac_style = if is_italic {
        mac_style | 0x02
    } else {
        mac_style & !0x02
    };
    bytes[head_off + 44..head_off + 46].copy_from_slice(&new_mac_style.to_be_bytes());

    let (os2_off, _) = find_table(&bytes, b"OS/2");
    bytes[os2_off + 4..os2_off + 6].copy_from_slice(&weight.to_be_bytes());
    let fs_selection = u16::from_be_bytes([bytes[os2_off + 62], bytes[os2_off + 63]]);
    let new_fs_selection = if is_italic {
        fs_selection | 0x01
    } else {
        fs_selection & !0x01
    };
    bytes[os2_off + 62..os2_off + 64].copy_from_slice(&new_fs_selection.to_be_bytes());

    let utf16 = |text: &str| -> Vec<u8> { text.bytes().flat_map(|b| [0, b]).collect() };
    let (from, to) = (utf16("Roboto"), utf16(target_name_6));
    let (name_off, name_len) = find_table(&bytes, b"name");
    let mut at = name_off;
    while at + from.len() <= name_off + name_len {
        if bytes[at..at + from.len()] == from[..] {
            bytes[at..at + to.len()].copy_from_slice(&to);
            at += from.len();
        } else {
            at += 1;
        }
    }
    bytes
}

#[test]
fn font_digest_tracks_additional_weights_styles_and_fallback_registration_order() {
    let regular = renamed_roboto_with_weight("WgtFnt", 400, false, 0x1010_0001);
    let bold = renamed_roboto_with_weight("WgtFnt", 700, false, 0x2020_0002);
    let italic = renamed_roboto_with_weight("WgtFnt", 400, true, 0x3030_0003);

    let mut env = ChartEnv::new();
    env.add_font_buffers([regular]).unwrap();
    let fp_regular = env.render_fingerprint();
    let families_regular = env.get_font_families().unwrap();

    env.add_font_buffers([bold]).unwrap();
    let fp_plus_bold = env.render_fingerprint();
    assert_eq!(env.get_font_families().unwrap(), families_regular);
    assert_ne!(fp_plus_bold, fp_regular);

    env.add_font_buffers([italic]).unwrap();
    let fp_plus_italic = env.render_fingerprint();
    assert_eq!(env.get_font_families().unwrap(), families_regular);
    assert_ne!(fp_plus_italic, fp_plus_bold);
    assert_ne!(fp_plus_italic, fp_regular);

    // Swapping fallback registration order changes `render_fingerprint()`.
    let fall_a = renamed_roboto_with_weight("FallA1", 400, false, 0x4040_0004);
    let fall_b = renamed_roboto_with_weight("FallB1", 400, false, 0x5050_0005);

    let mut env_ab = ChartEnv::new();
    env_ab.add_font_buffers([fall_a.clone()]).unwrap();
    env_ab.add_font_buffers([fall_b.clone()]).unwrap();

    let mut env_ba = ChartEnv::new();
    env_ba.add_font_buffers([fall_b]).unwrap();
    env_ba.add_font_buffers([fall_a]).unwrap();

    assert_eq!(
        env_ab.get_font_families().unwrap(),
        env_ba.get_font_families().unwrap()
    );
    assert_ne!(env_ab.render_fingerprint(), env_ba.render_fingerprint());
}

#[test]
fn chart_env_fingerprint_tracks_max_layout_work_and_invalidates_cache() {
    let base_env = ChartEnv::new();
    // Warm `OnceLock` cache on `base_env` before deriving `with_limits`.
    let baseline = base_env.render_fingerprint();
    assert_eq!(baseline, base_env.scope(render_fingerprint));
    assert_eq!(baseline, ChartEnv::default().render_fingerprint());

    let unbounded_work = base_env.with_limits(limits_with(|l| l.max_layout_work = u64::MAX));
    assert_eq!(unbounded_work.render_fingerprint(), baseline);
    assert_eq!(unbounded_work.scope(render_fingerprint), baseline);

    let env_a = base_env.with_limits(limits_with(|l| l.max_layout_work = 100));
    let env_b = base_env.with_limits(limits_with(|l| l.max_layout_work = 200));
    let fp_a = env_a.render_fingerprint();
    let fp_b = env_b.render_fingerprint();

    assert_ne!(fp_a, baseline);
    assert_ne!(fp_b, baseline);
    assert_ne!(fp_a, fp_b);
    assert_eq!(env_a.scope(render_fingerprint), fp_a);
    assert_eq!(env_b.scope(render_fingerprint), fp_b);

    let (ver, hex) = fp_a.split_once('-').unwrap();
    assert_eq!(ver, env!("CARGO_PKG_VERSION"));
    assert_eq!(hex.len(), 16);
    assert!(hex.bytes().all(|b| b.is_ascii_hexdigit()));

    let cleared = env_a.without_limits();
    assert_eq!(cleared.render_fingerprint(), baseline);
    assert_eq!(cleared.scope(render_fingerprint), baseline);

    let mut mut_env = ChartEnv::new();
    assert_eq!(mut_env.render_fingerprint(), baseline);
    mut_env.set_limits(Some(limits_with(|l| l.max_layout_work = 100)));
    assert_eq!(mut_env.render_fingerprint(), fp_a);
    assert_eq!(mut_env.scope(render_fingerprint), fp_a);
    mut_env.set_limits(None);
    assert_eq!(mut_env.render_fingerprint(), baseline);
}

#[cfg(feature = "png")]
#[test]
fn chart_env_svg_to_png_aligns_max_pixels_with_max_canvas_side() {
    let svg_5000x4000 = r##"<svg xmlns="http://www.w3.org/2000/svg" width="5000" height="4000"><rect width="5000" height="4000" fill="#112233"/></svg>"##;
    let default_env = ChartEnv::new().with_limits(RenderLimits::default());
    let png = default_env.svg_to_png(svg_5000x4000).unwrap();
    assert!(png.starts_with(b"\x89PNG"));

    let tight_env = ChartEnv::new().with_limits(limits_with(|l| l.max_canvas_side = 512.0));
    let svg_1024x1024 = r##"<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024"><rect width="1024" height="1024" fill="#112233"/></svg>"##;
    assert!(matches!(
        tight_env.svg_to_png(svg_1024x1024),
        Err(Error::LimitExceeded {
            limit: "max_pixels",
            ..
        })
    ));

    let svg_512x512 = r##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512"><rect width="512" height="512" fill="#112233"/></svg>"##;
    assert!(
        tight_env
            .svg_to_png(svg_512x512)
            .unwrap()
            .starts_with(b"\x89PNG")
    );
}

#[test]
fn chart_env_scope_honors_limits_across_all_free_entrypoints() {
    let tight_env = ChartEnv::new().with_limits(limits_with(|l| {
        l.max_canvas_side = 500.0;
        l.max_diagram_source = 24;
        l.max_nodes = 3;
    }));

    let wide_bar = serde_json::json!({
        "width": 800,
        "x_axis_data": ["A", "B"],
        "series_list": [{"name": "S", "data": [1, 2]}]
    });
    assert!(validate_chart_json("bar", &wide_bar).unwrap().is_empty());
    let scoped_val = tight_env.scope(|| validate_chart_json("bar", &wide_bar).unwrap());
    assert!(
        scoped_val
            .iter()
            .any(|i| i.feature == Some("limit.max_canvas_side")),
        "{scoped_val:?}"
    );

    let scoped_rep = tight_env.scope(|| repair_chart_json("bar", &wide_bar).unwrap());
    assert!(
        scoped_rep
            .remaining
            .iter()
            .any(|i| i.feature == Some("limit.max_canvas_side")),
        "{scoped_rep:?}"
    );
    let scoped_rep_opts = tight_env
        .scope(|| repair_chart_json_with_options("bar", &wide_bar, &RepairOptions::default(), None))
        .unwrap();
    assert_eq!(scoped_rep_opts.remaining, scoped_rep.remaining);

    assert!(render_chart_from_value("bar", &wide_bar).is_ok());
    assert!(
        tight_env
            .scope(|| render_chart_from_value("bar", &wide_bar))
            .is_err()
    );
    assert!(
        tight_env
            .scope(|| render_chart_from_json("bar", &wide_bar.to_string()))
            .is_err()
    );

    #[cfg(feature = "dot")]
    {
        let dot_src = "digraph { Alpha -> Beta; Beta -> Gamma; }";
        assert!(validate_diagram(DiagramLanguage::Dot, dot_src).valid);
        let val = tight_env.scope(|| validate_diagram(DiagramLanguage::Dot, dot_src));
        assert!(!val.valid);
        assert_eq!(val.issues[0].feature, Some("limit.max_source_bytes"));

        let rep = tight_env.scope(|| repair_diagram(DiagramLanguage::Dot, dot_src));
        assert!(!rep.remaining.is_empty());
        assert_eq!(rep.remaining[0].feature, Some("limit.max_source_bytes"));

        assert!(
            tight_env
                .scope(|| render_diagram(
                    DiagramLanguage::Dot,
                    dot_src,
                    &DiagramRenderOptions::default()
                ))
                .is_err()
        );

        // Looser limits inside `env.scope` allow > 64 KiB sources and > 8192 px canvas sides.
        let mut big_dot = String::from("digraph {\n  A -> B;\n");
        let comment = format!("// {}\n", "x".repeat(120));
        while big_dot.len() <= 68 * 1024 {
            big_dot.push_str(&comment);
        }
        big_dot.push_str("}\n");

        let loose_env = ChartEnv::new().with_limits(limits_with(|l| {
            l.max_diagram_source = 128 * 1024;
            l.max_canvas_side = 16_384.0;
        }));
        assert!(
            render_diagram(
                DiagramLanguage::Dot,
                &big_dot,
                &DiagramRenderOptions::default()
            )
            .is_err()
        );
        let mut wide_opts = DiagramRenderOptions::default();
        wide_opts.width = Some(12_000.0);
        assert!(render_diagram(DiagramLanguage::Dot, "digraph { A -> B; }", &wide_opts).is_err());

        assert!(loose_env.scope(|| validate_diagram(DiagramLanguage::Dot, &big_dot).valid));
        assert!(
            loose_env
                .scope(|| repair_diagram(DiagramLanguage::Dot, &big_dot))
                .remaining
                .is_empty()
        );
        assert!(
            loose_env
                .scope(|| render_diagram(
                    DiagramLanguage::Dot,
                    &big_dot,
                    &DiagramRenderOptions::default()
                ))
                .unwrap()
                .contains("<svg")
        );
        assert!(
            loose_env
                .scope(|| render_diagram(DiagramLanguage::Dot, "digraph { A -> B; }", &wide_opts))
                .unwrap()
                .contains("<svg")
        );
    }

    #[cfg(feature = "sources")]
    {
        let four_node_go_mod = "root child1\nroot child2\nroot child3\n";
        assert!(convert_source(SourceFormat::GoModGraph, four_node_go_mod).is_ok());
        assert!(
            tight_env
                .scope(|| convert_source(SourceFormat::GoModGraph, four_node_go_mod))
                .is_err()
        );
        #[cfg(feature = "dot")]
        assert!(
            tight_env
                .scope(|| convert_and_render_source(
                    SourceFormat::GoModGraph,
                    four_node_go_mod,
                    &DiagramRenderOptions::default()
                ))
                .is_err()
        );
    }

    // `env.scope(|| render_markdown(...))` uses the exact same document-level
    // cross-block ledger semantics as `env.render_markdown(...)`.
    let md = "\
```chart
{\"type\": \"graph\", \"nodes\": [{\"name\": \"A\"}, {\"name\": \"B\"}], \"links\": [{\"source\": \"A\", \"target\": \"B\"}]}
```

```chart
{\"type\": \"graph\", \"nodes\": [{\"name\": \"C\"}, {\"name\": \"D\"}], \"links\": [{\"source\": \"C\", \"target\": \"D\"}]}
```
";
    let direct = tight_env.render_markdown(md, &MarkdownOptions::default());
    let scoped = tight_env.scope(|| render_markdown(md, &MarkdownOptions::default()));
    assert_eq!(direct.blocks, 2);
    assert_eq!(direct.markdown.matches("<svg").count(), 1);
    assert_eq!(direct.issues.len(), 1);
    assert_eq!(scoped, direct);
}

#[test]
fn render_markdown_rolls_back_failed_blocks_without_poisoning_subsequent_blocks() {
    // 1. Mid-diagram `max_nodes` failure in block 1 must not leak partial node count into block 2.
    #[cfg(feature = "dot")]
    {
        let md_nodes = "\
```dot
digraph { A -> B; B -> C; C -> D; D -> E; E -> F; }
```

```chart
{\"type\": \"graph\", \"nodes\": [{\"name\": \"X\"}, {\"name\": \"Y\"}, {\"name\": \"Z\"}], \"links\": [{\"source\": \"X\", \"target\": \"Y\"}]}
```
";
        let env = ChartEnv::new().with_limits(limits_with(|l| l.max_nodes = 4));
        let out = env.render_markdown(md_nodes, &MarkdownOptions::default());
        assert_eq!(out.blocks, 2);
        assert_eq!(out.issues.len(), 1, "{:?}", out.issues);
        assert!(
            out.issues[0].message.contains("max_nodes"),
            "{:?}",
            out.issues
        );
        assert_eq!(
            out.markdown.matches("<svg").count(),
            1,
            "block 2 should render cleanly after block 1 rolled back: {}",
            out.markdown
        );
    }

    // 2. Constructive `max_layout_work` failure in block 1 must not poison `work` or `tripped_feature` for block 2.
    let md_work = "\
```chart
{\"type\": \"box_plot\", \"violin_series\": [{\"name\": \"v\", \"data\": [[10.0, 10.1, 10.2, 10.3, 100.0]]}]}
```

```chart
{\"type\": \"chord\", \"nodes\": [{\"name\": \"A\"}, {\"name\": \"B\"}], \"links\": [{\"source\": \"A\", \"target\": \"B\", \"value\": 10}]}
```
";
    let env = ChartEnv::new().with_limits(limits_with(|l| l.max_layout_work = 50));
    let out = env.render_markdown(md_work, &MarkdownOptions::default());
    assert_eq!(out.blocks, 2);
    assert_eq!(out.issues.len(), 1, "{:?}", out.issues);
    assert!(
        out.issues[0].message.contains("max_layout_work"),
        "{:?}",
        out.issues
    );
    assert_eq!(
        out.markdown.matches("<svg").count(),
        1,
        "block 2 should render cleanly after block 1 rolled back: {}",
        out.markdown
    );
}

fn find_exact_multi_work(doc: &serde_json::Value) -> u64 {
    let mut lo = 1_u64;
    let mut hi = 2_000_000_u64;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let issues = validate_chart_json_with_limits(
            "multi",
            doc,
            &limits_with(|l| l.max_layout_work = mid),
        )
        .unwrap();
        if issues
            .iter()
            .any(|i| i.feature == Some("limit.max_layout_work"))
        {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo
}

#[test]
fn multi_chart_align_plots_and_grid_charge_work_once_in_parity_with_validation() {
    let align_doc = serde_json::json!({
        "align_plots": true,
        "child_charts": [
            {
                "type": "box_plot",
                "violin_series": [{"name": "v", "data": [[10.0, 10.1, 10.2, 10.3, 100.0]]}]
            },
            {
                "type": "scatter",
                "contour": {},
                "series_list": [{
                    "name": "s",
                    "data": [4.6, 5.2, 5.1, 4.7, 5.4, 5.0, 4.8, 5.5, 5.2, 4.4, 4.9, 5.3, 5.5, 4.8, 4.7, 5.1, 5.0, 4.6, 5.3, 5.4]
                }]
            }
        ]
    });
    assert!(
        validate_chart_json("multi", &align_doc).unwrap().is_empty(),
        "align_doc must be valid: {:?}",
        validate_chart_json("multi", &align_doc)
    );
    let exact_align = find_exact_multi_work(&align_doc);
    assert!(exact_align > 100, "unexpected small work: {exact_align}");
    assert!(
        validate_chart_json_with_limits(
            "multi",
            &align_doc,
            &limits_with(|l| l.max_layout_work = exact_align)
        )
        .unwrap()
        .is_empty()
    );
    assert!(
        render_chart_from_value_with_limits(
            "multi",
            &align_doc,
            &limits_with(|l| l.max_layout_work = exact_align)
        )
        .unwrap()
        .contains("<svg")
    );
    assert!(matches!(
        render_chart_from_value_with_limits(
            "multi",
            &align_doc,
            &limits_with(|l| l.max_layout_work = exact_align - 1)
        ),
        Err(Error::LimitExceeded {
            limit: "max_layout_work",
            ..
        })
    ));

    #[cfg(feature = "svgbob")]
    {
        // Grid mode (`columns: 2`) with a wider sibling forces `measure_natural_size`,
        // `measure_height` at the wider column width, and `layout_placed` (3x without rollback).
        let bob_grid_doc = serde_json::json!({
            "columns": 2,
            "child_charts": [
                {
                    "type": "svgbob",
                    "source": "+---+   +---+\n| A |-->| B |\n+---+   +---+"
                },
                {
                    "type": "bar",
                    "width": 600,
                    "x_axis_data": ["Q1", "Q2"],
                    "series_list": [{"name": "S", "data": [10, 20]}]
                }
            ]
        });
        let exact_bob = find_exact_multi_work(&bob_grid_doc);
        assert!(exact_bob > 1, "expected constructive work for svgbob grid");
        assert!(
            validate_chart_json_with_limits(
                "multi",
                &bob_grid_doc,
                &limits_with(|l| l.max_layout_work = exact_bob)
            )
            .unwrap()
            .is_empty()
        );
        assert!(
            render_chart_from_value_with_limits(
                "multi",
                &bob_grid_doc,
                &limits_with(|l| l.max_layout_work = exact_bob)
            )
            .unwrap()
            .contains("<svg")
        );
        assert!(
            render_chart_from_value_with_limits(
                "multi",
                &bob_grid_doc,
                &limits_with(|l| l.max_layout_work = exact_bob - 1)
            )
            .is_err()
        );
    }

    #[cfg(feature = "mermaid")]
    {
        let mermaid_grid_doc = serde_json::json!({
            "columns": 2,
            "child_charts": [
                {
                    "type": "mermaid",
                    "source": "flowchart LR\n  A-->B\n  B-->C"
                },
                {
                    "type": "bar",
                    "width": 600,
                    "x_axis_data": ["Q1", "Q2"],
                    "series_list": [{"name": "S", "data": [10, 20]}]
                }
            ]
        });
        assert!(
            render_chart_from_value_with_limits(
                "multi",
                &mermaid_grid_doc,
                &limits_with(|l| l.max_layout_work = 5)
            )
            .unwrap()
            .contains("<svg")
        );
    }
}

#[cfg(feature = "dot")]
#[test]
fn validate_chart_json_with_limits_multi_attributes_diagram_and_core_child_indices() {
    let graph_3 = serde_json::json!({
        "type": "graph",
        "nodes": [{"name": "A"}, {"name": "B"}, {"name": "C"}],
        "links": [{"source": "A", "target": "B"}]
    });
    let dot_3 = serde_json::json!({
        "type": "dot",
        "source": "digraph { X -> Y; Y -> Z; }"
    });
    let limits = limits_with(|l| l.max_nodes = 5);

    // [graph(3), dot(3)] under `max_nodes = 5` must blame `child_charts[1]` (`dot`).
    let graph_then_dot = serde_json::json!({"child_charts": [graph_3, dot_3]});
    let issues_gd = validate_chart_json_with_limits("multi", &graph_then_dot, &limits).unwrap();
    assert_eq!(issues_gd.len(), 1, "{issues_gd:?}");
    assert_eq!(issues_gd[0].code, "limit_exceeded");
    assert_eq!(issues_gd[0].feature, Some("limit.max_nodes"));
    assert_eq!(issues_gd[0].path, "child_charts[1].source");

    // [dot(3), graph(3)] under `max_nodes = 5` must blame `child_charts[1]` (`graph`).
    let dot_then_graph = serde_json::json!({"child_charts": [dot_3, graph_3]});
    let issues_dg = validate_chart_json_with_limits("multi", &dot_then_graph, &limits).unwrap();
    assert_eq!(issues_dg.len(), 1, "{issues_dg:?}");
    assert_eq!(issues_dg[0].code, "limit_exceeded");
    assert_eq!(issues_dg[0].feature, Some("limit.max_nodes"));
    assert_eq!(issues_dg[0].path, "child_charts[1].nodes");

    // [dot(3), dot(3)] under `max_nodes = 5` must blame `child_charts[1]` (`dot`).
    let dot_then_dot = serde_json::json!({"child_charts": [dot_3, dot_3]});
    let issues_dd = validate_chart_json_with_limits("multi", &dot_then_dot, &limits).unwrap();
    assert_eq!(issues_dd.len(), 1, "{issues_dd:?}");
    assert_eq!(issues_dd[0].code, "limit_exceeded");
    assert_eq!(issues_dd[0].feature, Some("limit.max_nodes"));
    assert_eq!(issues_dd[0].path, "child_charts[1].source");
}
