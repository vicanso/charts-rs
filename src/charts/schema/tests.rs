use super::catalog::{CHART_TYPES, chart_schema_meta};
use super::json_schema::{COMMON_ESSENTIAL, essential_paths};
use super::tables::ENVELOPE_FIELDS;
use super::validate::{edit_distance, join, lookup};
use super::*;
use crate::charts::error::Error;

fn check(json: &str, tables: &[&[Field]]) -> std::result::Result<(), String> {
    let value: serde_json::Value = serde_json::from_str(json).unwrap();
    validate(&value, tables).map_err(|e| e.to_string())
}

#[test]
fn unknown_key_with_suggestion() {
    let err = check(r#"{"tittle_text": "x"}"#, &[BASE_FIELDS]).unwrap_err();
    assert!(err.contains("unknown field `tittle_text`"), "{err}");
    assert!(err.contains("did you mean `title_text`"), "{err}");

    let err = check(
        r#"{"series_list": [{"name": "a", "lable_show": true}]}"#,
        &[BASE_FIELDS],
    )
    .unwrap_err();
    assert!(err.contains("`series_list[0].lable_show`"), "{err}");
    assert!(err.contains("`series_list[0].label_show`"), "{err}");

    let err = check(r#"{"zzz": 1}"#, &[BASE_FIELDS]).unwrap_err();
    assert!(!err.contains("did you mean"), "{err}");
}

#[test]
fn value_kinds() {
    assert!(
        check(r#"{"width": "600"}"#, &[BASE_FIELDS])
            .unwrap_err()
            .contains("positive number")
    );
    assert!(check(r#"{"width": 0}"#, &[BASE_FIELDS]).is_err());
    assert!(check(r#"{"width": -1}"#, &[BASE_FIELDS]).is_err());
    assert!(check(r#"{"width": null}"#, &[BASE_FIELDS]).is_ok());
    assert!(
        check(r#"{"title_align": "lefft"}"#, &[BASE_FIELDS])
            .unwrap_err()
            .contains("left, center, right")
    );
    assert!(check(r#"{"title_align": "LEFT"}"#, &[BASE_FIELDS]).is_ok());
    assert!(
        check(r#"{"title_font_color": "red"}"#, &[BASE_FIELDS])
            .unwrap_err()
            .contains("color")
    );
    assert!(check(r##"{"series_colors": ["#f00", 5]}"##, &[BASE_FIELDS]).is_err());
    assert!(check(r##"{"series_colors": ["#f00", null]}"##, &[BASE_FIELDS]).is_ok());
    assert!(
        check(
            r#"{"y_axis_configs": [{"axis_split_number": 2000000}]}"#,
            &[BASE_FIELDS]
        )
        .is_err()
    );
    assert!(check(r#"{"y_axis_configs": [{"axis_scale": "log2"}, {"axis_scale": {"type": "log", "base": 3}}]}"#, &[BASE_FIELDS]).is_ok());
    assert!(
        check(
            r#"{"y_axis_configs": [{"axis_scale": "sqrt"}]}"#,
            &[BASE_FIELDS]
        )
        .is_err()
    );
    assert!(
        check(
            r#"{"margin": 10, "title_margin": {"top": 5}}"#,
            &[BASE_FIELDS]
        )
        .is_ok()
    );
    assert!(check(r#"{"margin": "10"}"#, &[BASE_FIELDS]).is_err());
    assert!(
        check(
            r#"{"series_list": [{"name": "a", "data": [1, null, "x"]}]}"#,
            &[BASE_FIELDS]
        )
        .is_err()
    );
    assert!(
        check(
            r#"{"series_list": [{"name": "a", "start_index": 4000000000000000000}]}"#,
            &[BASE_FIELDS]
        )
        .is_err()
    );
    assert!(
        check(r#"[1]"#, &[BASE_FIELDS])
            .unwrap_err()
            .contains("JSON object")
    );
    // Chart specific fields extend the base ones.
    assert!(check(r#"{"radius": 3}"#, &[BASE_FIELDS]).is_err());
    assert!(check(r#"{"radius": 3}"#, &[BASE_FIELDS, BAR_FIELDS]).is_ok());
    // Recursive trees.
    assert!(check(
        r#"{"series_data": [{"name": "r", "children": [{"name": "c", "children": [{"name": "g", "valeu": 1}]}]}]}"#,
        &[BASE_FIELDS, TREE_FIELDS]
    )
    .unwrap_err()
    .contains("series_data[0].children[0].children[0].valeu"));
}

#[test]
fn distance() {
    assert_eq!(0, edit_distance("abc", "abc"));
    assert_eq!(1, edit_distance("title_text", "tittle_text"));
    assert_eq!(3, edit_distance("kitten", "sitting"));
}

// ── Every key does something ────────────────────────────────────────────

use serde_json::{Value, json};

type Parse = fn(&str) -> Option<String>;

fn parsed<C: std::fmt::Debug>(chart: std::result::Result<C, Error>) -> Option<String> {
    chart.ok().map(|c| format!("{c:?}"))
}

/// Every chart with the tables of its options and its `from_json`; the
/// multi chart, whose options are its children, is not one of them.
fn charts() -> Vec<(&'static str, Vec<&'static [Field]>, Parse)> {
    use crate::*;
    macro_rules! chart {
        ($name:literal, $chart:ty, $($fields:expr),+) => {
            ($name, vec![$($fields),+], |json| parsed(<$chart>::from_json(json)))
        };
    }
    vec![
        chart!("bar", BarChart, BASE_FIELDS, BAR_FIELDS),
        chart!("box_plot", BoxPlotChart, BASE_FIELDS, BOX_PLOT_FIELDS),
        chart!("calendar", CalendarChart, BASE_FIELDS, CALENDAR_FIELDS),
        chart!(
            "candlestick",
            CandlestickChart,
            BASE_FIELDS,
            CANDLESTICK_FIELDS
        ),
        chart!("chord", ChordChart, BASE_FIELDS, CHORD_FIELDS),
        chart!("funnel", FunnelChart, BASE_FIELDS, FUNNEL_FIELDS),
        chart!("gantt", GanttChart, BASE_FIELDS, GANTT_FIELDS),
        chart!("gauge", GaugeChart, BASE_FIELDS, GAUGE_FIELDS),
        chart!("graph", GraphChart, BASE_FIELDS, GRAPH_FIELDS),
        chart!("heatmap", HeatmapChart, BASE_FIELDS, HEATMAP_FIELDS),
        chart!("histogram", HistogramChart, BASE_FIELDS, HISTOGRAM_FIELDS),
        chart!(
            "horizontal_bar",
            HorizontalBarChart,
            BASE_FIELDS,
            HORIZONTAL_BAR_FIELDS
        ),
        chart!("bullet", BulletChart, BASE_FIELDS, BULLET_FIELDS),
        chart!("line", LineChart, BASE_FIELDS, LINE_FIELDS),
        chart!("lines", LinesChart, BASE_FIELDS, LINES_FIELDS),
        chart!("map", MapChart, BASE_FIELDS, MAP_FIELDS),
        chart!("parallel", ParallelChart, BASE_FIELDS),
        chart!("pie", PieChart, BASE_FIELDS, PIE_FIELDS),
        chart!("polar_bar", PolarBarChart, BASE_FIELDS, POLAR_BAR_FIELDS),
        chart!("radar", RadarChart, BASE_FIELDS, RADAR_FIELDS),
        chart!("sankey", SankeyChart, BASE_FIELDS, SANKEY_FIELDS),
        chart!("scatter", ScatterChart, BASE_FIELDS, SCATTER_FIELDS),
        chart!("stat", StatChart, BASE_FIELDS, STAT_FIELDS),
        chart!("sunburst", SunburstChart, BASE_FIELDS, SUNBURST_FIELDS),
        chart!("table", TableChart, TABLE_FIELDS),
        chart!(
            "theme_river",
            ThemeRiverChart,
            BASE_FIELDS,
            THEME_RIVER_FIELDS
        ),
        chart!("timeline", TimelineChart, BASE_FIELDS, TIMELINE_FIELDS),
        chart!("tree", TreeChart, BASE_FIELDS, TREE_FIELDS),
        chart!("treemap", TreemapChart, BASE_FIELDS, TREEMAP_FIELDS),
        chart!("venn", VennChart, BASE_FIELDS, VENN_FIELDS),
        chart!("waterfall", WaterfallChart, BASE_FIELDS, WATERFALL_FIELDS),
        chart!("word_cloud", WordCloudChart, BASE_FIELDS, WORD_CLOUD_FIELDS),
        #[cfg(feature = "mermaid")]
        chart!("mermaid", MermaidChart, MERMAID_FIELDS),
        #[cfg(feature = "dot")]
        chart!("dot", DotChart, DOT_FIELDS),
        #[cfg(feature = "wavedrom")]
        chart!("wavedrom", WaveDromChart, WAVEDROM_FIELDS),
        #[cfg(feature = "svgbob")]
        chart!("svgbob", SvgbobChart, SVGBOB_FIELDS),
        #[cfg(feature = "c4")]
        chart!("c4", C4Chart, C4_FIELDS),
        #[cfg(feature = "dbml")]
        chart!("dbml", DbmlChart, DBML_FIELDS),
        #[cfg(feature = "plantuml")]
        chart!("plantuml", PlantUmlChart, PLANTUML_FIELDS),
        #[cfg(feature = "d2")]
        chart!("d2", D2Chart, D2_FIELDS),
    ]
}

/// Values to try for a key: at least one of them is not its default.
fn samples(chart: &str, path: &str, kind: Kind) -> Vec<Value> {
    // Keys whose values have a shape of their own.
    let special = match (chart, path) {
        (_, "theme") => json!(["dark"]),
        (_, "sketch") => json!([true, false]),
        (_, "animation") => json!([true, false]),
        ("calendar", "start_date") => json!(["2024-02-01"]),
        ("calendar", "end_date") => json!(["2024-03-01"]),
        ("calendar", "data") => json!([[["2024-02-05", 3]]]),
        ("calendar", "show_dow_labels") => json!([[0, 6]]),
        ("table", "data") => json!([[["a", "b"], ["c", "d"]]]),
        ("table", "text_aligns") => json!([["right", "center"]]),
        ("table", "cell_styles.indexes") => json!([[1, 2]]),
        ("waterfall", "data") => json!([[[5, false], [8, true]]]),
        ("sunburst", "folded") => json!(["main;work 10"]),
        ("box_plot", "box_series.data") => json!([[[2, 3, 4, 5, 6]]]),
        ("heatmap", "series.data") => json!([[[0, 1], [1, 5]]]),
        ("scatter", "series_symbols") => json!([["triangle", "diamond"]]),
        ("lines", "lines") => json!([[{"from": [0, 0], "to": [1, 1], "value": 2}]]),
        ("lines", "lines.from") => json!([[2, 3]]),
        ("lines", "lines.to") => json!([[4, 5]]),
        ("lines", "lines.coords") => json!([[[2, 3], [4, 5]]]),
        ("lines", "geo_json") => json!([{"type": "Feature", "properties": {"name": "a"},
            "geometry": {"type": "Polygon", "coordinates": [[[0, 0], [1, 0], [1, 1]]]}}]),
        ("map", "data") => json!([[["a", 3]]]),
        ("map", "geo_json") => json!([{"type": "Feature", "properties": {"name": "a"},
            "geometry": {"type": "Polygon", "coordinates": [[[0, 0], [1, 0], [1, 1]]]}}]),
        _ => Value::Null,
    };
    if let Value::Array(values) = special {
        return values;
    }
    match kind {
        Kind::Number => vec![json!(7.25), json!(0.75)],
        Kind::Size => vec![json!(123.5), json!(77.5)],
        Kind::NonNegative => vec![json!(0.0), json!(2.5)],
        Kind::Uint | Kind::Count | Kind::Index => vec![json!(3), json!(7)],
        Kind::IntRange(min, max) => vec![json!(min), json!(max)],
        Kind::NumberRange(min, max) => vec![json!(min), json!(max)],
        Kind::Bool => vec![json!(true), json!(false)],
        Kind::Null => vec![Value::Null],
        Kind::String => vec![json!("zz"), json!("bold")],
        Kind::Theme | Kind::DarkTheme | Kind::ThemeName => {
            vec![json!("dark"), json!("grafana")]
        }
        Kind::Date => vec![json!("2024-01-15"), json!("2024-02-20")],
        Kind::Color => vec![json!("#123456"), json!("#654321")],
        Kind::Enum(values) => values.iter().map(|v| json!(v)).collect(),
        Kind::Margin => vec![json!(9), json!(4)],
        Kind::Scale => vec![json!("log"), json!("linear")],
        Kind::MarkValue => vec![json!(3.5), json!("max")],
        Kind::XValue => vec![json!(12.5), json!(2.5)],
        Kind::XValues | Kind::NumberArray => vec![json!([1.5, 2.5])],
        Kind::StringArray => vec![json!(["p", "q"])],
        Kind::ColorArray => vec![json!(["#123456"])],
        Kind::Items(item) => samples(chart, path, *item)
            .into_iter()
            .map(|v| json!([v]))
            .collect(),
        Kind::Tuple(items) => vec![Value::Array(
            items
                .iter()
                .map(|k| samples(chart, path, *k).into_iter().next().unwrap())
                .collect(),
        )],
        Kind::AnyOf(variants) => variants
            .iter()
            .flat_map(|k| samples(chart, path, *k))
            .collect(),
        Kind::ScalarMap => vec![json!({"primaryColor": "#4f46e5"})],
        Kind::GeoJson | Kind::Array | Kind::Object(_) | Kind::ArrayOf(_) | Kind::SelfArray => {
            panic!("{chart}: no sample for {path}")
        }
    }
}

/// The items a nested key is tried in: enough of an item for it to be
/// kept, and for its other keys to count.
fn items(path: &str) -> Vec<Value> {
    if path == "data" {
        return vec![json!({"sets": ["A"], "value": 10})];
    }
    match path.rsplit('.').next().unwrap_or_default() {
        "series_list" => vec![json!({"name": "s", "data": [1, 2]})],
        "symbol" | "series_symbol" => {
            vec![json!({"type": "circle"}), json!({"type": "rect"})]
        }
        "mark_lines" => vec![json!({"category": "average"}), json!({"category": "value"})],
        "mark_points" => vec![json!({"category": "max"}), json!({"category": "index"})],
        "texts" => vec![json!({"text": "t"})],
        "bullets" => vec![json!({"name": "b", "value": 1})],
        "items" => vec![json!({"label": "a", "value": 1})],
        "periods" => vec![json!({"label": "2024", "events": ["a"]})],
        "mark_areas" => vec![json!({"from": 1, "to": 2})],
        "band" => vec![json!({"lower": [1, 2], "upper": [3, 4]})],
        "nodes" => vec![json!({"name": "a"})],
        "links" => vec![json!({"source": "a", "target": "b", "value": 1})],
        "box_series" => vec![json!({"name": "b", "data": [[1, 2, 3, 4, 5]]})],
        "violin_series" => vec![json!({"name": "v", "data": [[1, 2, 3, 4, 5]]})],
        "tasks" => vec![json!({"name": "t", "start": 1, "end": 5})],
        "indicators" => vec![json!({"name": "i", "max": 10})],
        "series_data" => vec![json!({"name": "n", "value": 1})],
        "points" => vec![json!({"coord": [0, 0]})],
        "words" => vec![json!({"name": "rust", "value": 10})],
        "lines" => vec![
            json!({"from": [0, 0], "to": [1, 1], "value": 1}),
            json!({"coords": [[0, 0], [1, 1]], "value": 1}),
        ],
        _ => vec![json!({})],
    }
}

fn nested_object(kind: Kind) -> Option<&'static [Field]> {
    match kind {
        Kind::Object(nested) | Kind::ArrayOf(nested) => Some(nested),
        Kind::AnyOf(variants) => variants.iter().find_map(|k| match k {
            Kind::Object(nested) | Kind::ArrayOf(nested) => Some(*nested),
            _ => None,
        }),
        _ => None,
    }
}

/// Collects the keys of `tables` that make no difference to the parsed
/// chart. Each key is tried inside every one of `inside`; `wrap` puts
/// such an item in its place in the options of the chart.
fn inert(
    (chart, parse): (&str, Parse),
    tables: &[&[Field]],
    path: &str,
    inside: &[Value],
    wrap: &dyn Fn(Value) -> Value,
    out: &mut Vec<String>,
) {
    for field in tables.iter().flat_map(|t| t.iter()) {
        let name = join(path, field.name);
        let (nested, values) = match field.kind {
            Kind::Object(nested) => (Some(nested), items(&name)),
            Kind::ArrayOf(nested) => (
                Some(nested),
                items(&name).into_iter().map(|i| json!([i])).collect(),
            ),
            Kind::SelfArray => (None, items(path).into_iter().map(|i| json!([i])).collect()),
            kind => (nested_object(kind), samples(chart, &name, kind)),
        };
        let changes = inside.iter().any(|item| {
            let plain = parse(&wrap(item.clone()).to_string());
            values.iter().any(|value| {
                let mut with = item.clone();
                with[field.name] = value.clone();
                let parsed = parse(&wrap(with).to_string());
                assert!(parsed.is_some(), "{chart}: {name} = {value} is rejected");
                parsed != plain
            })
        });
        // An empty object may well be the default; what counts for a
        // nested key is that the keys inside it are read.
        if !changes && nested.is_none() {
            out.push(format!("{chart}: {name}"));
        }
        if let Some(nested) = nested {
            let inner = |nested_item: Value| {
                let mut with = inside[0].clone();
                with[field.name] = match field.kind {
                    Kind::ArrayOf(_) => json!([nested_item]),
                    _ => nested_item,
                };
                wrap(with)
            };
            inert((chart, parse), &[nested], &name, &items(&name), &inner, out);
        }
    }
}

#[test]
fn every_key_changes_the_chart() {
    // A key that is accepted has to be read as well: setting it to
    // something other than its default must show in the parsed chart.
    let mut out = vec![];
    for (chart, tables, parse) in charts() {
        inert((chart, parse), &tables, "", &[json!({})], &|v| v, &mut out);
    }
    // The exceptions, each of them said so in the JSON reference: a
    // calendar is as large as its cells, a scatter chart always puts
    // its points on the ticks, and the name property of a map only
    // tells how its GeoJSON is read.
    out.retain(|key| {
        ![
            "calendar: width",
            "calendar: height",
            "scatter: x_boundary_gap",
            "map: name_property",
            "lines: name_property",
        ]
        .contains(&key.as_str())
    });
    assert!(
        out.is_empty(),
        "keys without any effect:\n{}",
        out.join("\n")
    );
}

// ── The JSON reference ──────────────────────────────────────────────────

/// What a page of the JSON reference documents: the keys in the tables
/// below each `<!-- keys: path -->` marker, and the paths that share the
/// tables of another one (`<!-- keys: path = other -->`).
#[derive(Default)]
struct Reference {
    keys: Vec<(String, Vec<String>)>,
    aliases: Vec<(String, String)>,
}

fn reference(page: &str) -> Reference {
    let mut reference = Reference::default();
    for line in page.lines() {
        if let Some(marker) = line
            .strip_prefix("<!-- keys: ")
            .and_then(|l| l.strip_suffix(" -->"))
        {
            match marker.split_once(" = ") {
                Some((path, other)) => reference
                    .aliases
                    .push((path.to_string(), other.to_string())),
                None => reference.keys.push((marker.to_string(), vec![])),
            }
        } else if let Some(row) = line.strip_prefix("| `")
            && let Some((key, _)) = row.split_once('`')
            && let Some((_, keys)) = reference.keys.last_mut()
        {
            keys.push(key.to_string());
        }
    }
    reference
}

/// Checks the table of `path` against `fields`, and goes on with the
/// tables of the nested keys.
fn check_reference(
    reference: &Reference,
    path: &str,
    fields: &[Field],
    seen: &mut Vec<String>,
    errors: &mut Vec<String>,
) {
    seen.push(path.to_string());
    let alias = reference.aliases.iter().find(|(p, _)| p == path);
    let section = alias.map(|(_, other)| other.as_str()).unwrap_or(path);
    let Some((_, keys)) = reference.keys.iter().find(|(p, _)| p == section) else {
        errors.push(format!("no `<!-- keys: {section} -->` section for {path}"));
        return;
    };
    for field in fields {
        if !keys.iter().any(|k| k == field.name) {
            errors.push(format!("{path}: `{}` is not documented", field.name));
        }
    }
    for key in keys {
        if !fields.iter().any(|f| f.name == key) {
            errors.push(format!("{path}: `{key}` is documented, but not a key"));
        }
    }
    // The nested keys of a shared table are checked where it is written.
    if alias.is_some() {
        return;
    }
    for field in fields {
        if let Some(nested) = nested_object(field.kind) {
            let path = format!("{path}.{}", field.name);
            check_reference(reference, &path, nested, seen, errors);
        }
    }
}

#[test]
fn reference_documents_every_key() {
    // docs/json.md and docs/json-zh.md list every key of every chart:
    // a new key needs a row in both, a removed one loses its row.
    for (name, page) in [
        ("docs/json.md", include_str!("../../../docs/json.md")),
        ("docs/json-zh.md", include_str!("../../../docs/json-zh.md")),
    ] {
        let reference = reference(page);
        let (mut seen, mut errors) = (vec![], vec![]);
        check_reference(&reference, "base", BASE_FIELDS, &mut seen, &mut errors);
        for (chart, tables, _) in charts() {
            // The keys of the chart itself; the common ones are `base`.
            let own: Vec<Field> = tables
                .iter()
                .filter(|t| !std::ptr::eq(**t, BASE_FIELDS))
                .flat_map(|t| t.iter().copied())
                .collect();
            if !own.is_empty() {
                check_reference(&reference, chart, &own, &mut seen, &mut errors);
            }
        }
        #[cfg(not(feature = "mermaid"))]
        check_reference(
            &reference,
            "mermaid",
            MERMAID_FIELDS,
            &mut seen,
            &mut errors,
        );
        #[cfg(not(feature = "dot"))]
        check_reference(&reference, "dot", DOT_FIELDS, &mut seen, &mut errors);
        #[cfg(not(feature = "wavedrom"))]
        check_reference(
            &reference,
            "wavedrom",
            WAVEDROM_FIELDS,
            &mut seen,
            &mut errors,
        );
        #[cfg(not(feature = "svgbob"))]
        check_reference(&reference, "svgbob", SVGBOB_FIELDS, &mut seen, &mut errors);
        #[cfg(not(feature = "c4"))]
        check_reference(&reference, "c4", C4_FIELDS, &mut seen, &mut errors);
        #[cfg(not(feature = "dbml"))]
        check_reference(&reference, "dbml", DBML_FIELDS, &mut seen, &mut errors);
        #[cfg(not(feature = "plantuml"))]
        check_reference(
            &reference,
            "plantuml",
            PLANTUML_FIELDS,
            &mut seen,
            &mut errors,
        );
        #[cfg(not(feature = "d2"))]
        check_reference(&reference, "d2", D2_FIELDS, &mut seen, &mut errors);
        check_reference(&reference, "multi", MULTI_FIELDS, &mut seen, &mut errors);
        check_reference(
            &reference,
            "multi.child_charts",
            CHILD_CHART_FIELDS,
            &mut seen,
            &mut errors,
        );
        check_reference(
            &reference,
            "base.theme",
            THEME_OBJECT_FIELDS,
            &mut seen,
            &mut errors,
        );
        check_reference(
            &reference,
            "base.dark_theme",
            DARK_THEME_OBJECT_FIELDS,
            &mut seen,
            &mut errors,
        );
        check_reference(
            &reference,
            "envelope",
            ENVELOPE_FIELDS,
            &mut seen,
            &mut errors,
        );
        // A section nothing led to documents keys that do not exist.
        for (path, _) in reference.keys.iter() {
            if !seen.contains(path) {
                errors.push(format!("`<!-- keys: {path} -->` is not a set of keys"));
            }
        }
        for (path, _) in reference.aliases.iter() {
            if !seen.contains(path) {
                errors.push(format!("`<!-- keys: {path} = … -->` is not a set of keys"));
            }
        }
        assert!(errors.is_empty(), "{name}:\n{}", errors.join("\n"));
    }
}

#[test]
fn every_table_is_checked() {
    // The tests above start from the charts listed in `charts()`: a
    // table of a new chart has to be named there (or be nested in one
    // that is) for its keys to be checked at all.
    let tables = include_str!("tables.rs");
    let tests = include_str!("tests.rs");
    // Nested in the common options, or the sides of a margin.
    let nested = ["SERIES_FIELDS", "Y_AXIS_FIELDS", "MARGIN_FIELDS"];
    for line in tables.lines() {
        if let Some(rest) = line.strip_prefix("pub(crate) static ")
            && let Some((name, _)) = rest.split_once(':')
            && name.ends_with("_FIELDS")
        {
            assert!(
                nested.contains(&name) || tests.contains(name),
                "{name} is not part of `charts()`"
            );
        }
    }
}

#[test]
fn every_essential_path_is_a_key() {
    fn resolves(tables: &[&[Field]], path: &str) -> bool {
        let (head, rest) = match path.split_once('.') {
            Some((h, r)) => (h, Some(r)),
            None => (path, None),
        };
        let Some(field) = lookup(tables, head) else {
            return false;
        };
        match (rest, field.kind) {
            (None, _) => true,
            (Some(rest), kind) => match nested_object(kind) {
                Some(nested) => resolves(&[nested], rest),
                None => false,
            },
        }
    }
    let mut charts: Vec<&str> = CHART_TYPES.to_vec();
    charts.push("mermaid");
    charts.push("dot");
    charts.push("wavedrom");
    charts.push("svgbob");
    charts.push("c4");
    charts.push("dbml");
    charts.push("plantuml");
    charts.push("d2");
    for chart in charts {
        let Ok(meta) = chart_schema_meta(chart) else {
            continue;
        };
        let (common, y_axis, own) = essential_paths(chart);
        let common: &[&str] = if common { COMMON_ESSENTIAL } else { &[] };
        assert!(!own.is_empty(), "{chart}: no essential keys");
        for path in common.iter().chain(y_axis).chain(own) {
            assert!(
                resolves(meta.tables(), path),
                "{chart}: `{path}` is not a key"
            );
        }
    }
}

#[test]
fn typed_arrays_reject_invalid_elements_with_path() {
    let cases: &[(&[&[Field]], &str, &str)] = &[
        (
            &[BASE_FIELDS, CALENDAR_FIELDS],
            r#"{"data": [["x", "y"]]}"#,
            "data[0][0]",
        ),
        (
            &[BASE_FIELDS, CALENDAR_FIELDS],
            r#"{"data": [["2024-13-01", 1]]}"#,
            "data[0][0]",
        ),
        (
            &[BASE_FIELDS, CALENDAR_FIELDS],
            r#"{"show_dow_labels": [7]}"#,
            "show_dow_labels[0]",
        ),
        (
            &[BASE_FIELDS, WATERFALL_FIELDS],
            r#"{"data": [[10, "yes"]]}"#,
            "data[0][1]",
        ),
        (
            &[BASE_FIELDS, MAP_FIELDS],
            r#"{"data": [[7, 1]]}"#,
            "data[0][0]",
        ),
        (
            &[BASE_FIELDS, MAP_FIELDS],
            r#"{"points": [{"coord": [1]}]}"#,
            "points[0].coord",
        ),
        (
            &[BASE_FIELDS, WORD_CLOUD_FIELDS],
            r#"{"words": [{"name": "a", "value": "bad"}]}"#,
            "words[0].value",
        ),
        (
            &[BASE_FIELDS, HEATMAP_FIELDS],
            r#"{"series": {"data": [[-1, 5]]}}"#,
            "series.data[0][0]",
        ),
        (
            &[BASE_FIELDS, BOX_PLOT_FIELDS],
            r#"{"box_series": [{"name": "a", "data": [[1, 2, 3]]}]}"#,
            "box_series[0].data[0]",
        ),
        (
            &[BASE_FIELDS, BOX_PLOT_FIELDS],
            r#"{"violin_series": [{"name": "a", "data": [["bad"]]}]}"#,
            "violin_series[0].data[0]",
        ),
        (
            &[BASE_FIELDS, LINES_FIELDS],
            r#"{"lines": [{"from": [1], "to": [0, 0]}]}"#,
            "lines[0].from",
        ),
        (&[TABLE_FIELDS], r#"{"data": [[{"bad": 1}]]}"#, "data[0][0]"),
        (
            &[TABLE_FIELDS],
            r#"{"cell_styles": [{"indexes": [1]}]}"#,
            "cell_styles[0].indexes",
        ),
        (
            &[BASE_FIELDS, SCATTER_FIELDS],
            r#"{"series_symbols": ["star"]}"#,
            "series_symbols[0]",
        ),
        (
            &[BASE_FIELDS, SCATTER_FIELDS],
            r#"{"series_symbols": [{"tpye": "circle"}]}"#,
            "series_symbols[0].tpye",
        ),
    ];
    for (tables, json, expected_path) in cases {
        let err =
            check(json, tables).expect_err(&format!("expected validation failure for {json}"));
        assert!(
            err.contains(expected_path),
            "for {json}: expected `{expected_path}` in `{err}`"
        );
    }
}

#[test]
fn any_of_scalar_map_and_multi_error_paths() {
    // Valid AnyOf variants (object after bool, tuple after number, mixed table cells).
    assert!(
        check(
            r#"{"sketch": {"roughness": 1.2, "seed": 7}}"#,
            &[BASE_FIELDS]
        )
        .is_ok()
    );
    assert!(
        check(
            r#"{"series_symbols": ["circle", {"type": "diamond", "size": 4}]}"#,
            &[BASE_FIELDS, SCATTER_FIELDS]
        )
        .is_ok()
    );
    assert!(check(r#"{"data": [["name", 42, true, null]]}"#, &[TABLE_FIELDS]).is_ok());
    assert!(
        check(
            r#"{"data": [10, [20, true]]}"#,
            &[BASE_FIELDS, WATERFALL_FIELDS]
        )
        .is_ok()
    );

    // ScalarMap error path materialization.
    let err = check(
        r#"{"theme_variables": {"primaryColor": {"nested": 1}}}"#,
        &[MERMAID_FIELDS],
    )
    .unwrap_err();
    assert!(
        err.contains("theme_variables.primaryColor must be a string, number, or boolean"),
        "{err}"
    );

    // Multi non-object child path.
    let issues = validate_chart_json("multi", &json!({"child_charts": [42]})).unwrap();
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].path, "child_charts[0]");
    assert_eq!(issues[0].message, "child_charts[0] must be a JSON object");
}

#[test]
fn every_theme_key_changes_resolved_theme() {
    let base_theme = crate::charts::theme::resolve_theme_value(&json!({})).unwrap();
    for field in THEME_OBJECT_FIELDS {
        let candidates = match field.kind {
            Kind::Object(_) if field.name == "series_symbol" => {
                vec![json!({"type": "diamond", "size": 5})]
            }
            Kind::ArrayOf(_) if field.name == "texts" => {
                vec![json!([{"text": "Copyright", "left": 10}])]
            }
            other => samples("bar", field.name, other),
        };
        let mut changed = false;
        for sample in candidates {
            let mut obj = serde_json::Map::new();
            obj.insert(field.name.to_string(), sample.clone());
            let val = Value::Object(obj);
            validate(&val, &[THEME_OBJECT_FIELDS]).unwrap_or_else(|e| {
                panic!("theme field `{}` rejected sample {sample}: {e}", field.name)
            });
            let resolved = crate::charts::theme::resolve_theme_value(&val).unwrap();
            if resolved != base_theme {
                changed = true;
                break;
            }
        }
        assert!(
            changed,
            "theme field `{}` had no effect in resolve_theme_value",
            field.name
        );
    }
}

#[test]
fn every_dark_theme_key_changes_resolved_dark_theme() {
    let base_theme = crate::charts::theme::resolve_dark_theme_value(&json!({})).unwrap();
    for field in DARK_THEME_OBJECT_FIELDS {
        let candidates = samples("bar", field.name, field.kind);
        let mut changed = false;
        for sample in candidates {
            let mut obj = serde_json::Map::new();
            obj.insert(field.name.to_string(), sample.clone());
            let val = Value::Object(obj);
            validate(&val, &[DARK_THEME_OBJECT_FIELDS]).unwrap_or_else(|e| {
                panic!(
                    "dark_theme field `{}` rejected sample {sample}: {e}",
                    field.name
                )
            });
            let resolved = crate::charts::theme::resolve_dark_theme_value(&val).unwrap();
            if resolved != base_theme {
                changed = true;
                break;
            }
        }
        assert!(
            changed,
            "dark_theme field `{}` had no effect in resolve_dark_theme_value",
            field.name
        );
    }
}

fn key_path_exists(tables: &[&[Field]], path: &str) -> bool {
    let mut parts = path.split('.');
    let Some(head) = parts.next() else {
        return false;
    };
    let rest: Vec<&str> = parts.collect();
    tables.iter().any(|table| {
        table.iter().any(|field| {
            if field.name != head {
                return false;
            }
            if rest.is_empty() {
                return true;
            }
            let sub = rest.join(".");
            match field.kind {
                Kind::Object(sub_fields) | Kind::ArrayOf(sub_fields) => {
                    key_path_exists(&[sub_fields], &sub)
                }
                _ => false,
            }
        })
    })
}

#[test]
fn guides_and_disambiguation_cover_all_41_charts_and_valid_keys() {
    const ALL_CHART_TABLES: &[(&str, &[&[Field]])] = &[
        ("bar", &[BASE_FIELDS, BAR_FIELDS]),
        ("box_plot", &[BASE_FIELDS, BOX_PLOT_FIELDS]),
        ("bullet", &[BASE_FIELDS, BULLET_FIELDS]),
        ("c4", &[C4_FIELDS]),
        ("calendar", &[BASE_FIELDS, CALENDAR_FIELDS]),
        ("candlestick", &[BASE_FIELDS, CANDLESTICK_FIELDS]),
        ("chord", &[BASE_FIELDS, CHORD_FIELDS]),
        ("d2", &[D2_FIELDS]),
        ("dbml", &[DBML_FIELDS]),
        ("dot", &[DOT_FIELDS]),
        ("funnel", &[BASE_FIELDS, FUNNEL_FIELDS]),
        ("gantt", &[BASE_FIELDS, GANTT_FIELDS]),
        ("gauge", &[BASE_FIELDS, GAUGE_FIELDS]),
        ("graph", &[BASE_FIELDS, GRAPH_FIELDS]),
        ("heatmap", &[BASE_FIELDS, HEATMAP_FIELDS]),
        ("histogram", &[BASE_FIELDS, HISTOGRAM_FIELDS]),
        ("horizontal_bar", &[BASE_FIELDS, HORIZONTAL_BAR_FIELDS]),
        ("line", &[BASE_FIELDS, LINE_FIELDS]),
        ("lines", &[BASE_FIELDS, LINES_FIELDS]),
        ("map", &[BASE_FIELDS, MAP_FIELDS]),
        ("mermaid", &[MERMAID_FIELDS]),
        ("multi", &[MULTI_FIELDS]),
        ("parallel", &[BASE_FIELDS]),
        ("pie", &[BASE_FIELDS, PIE_FIELDS]),
        ("plantuml", &[PLANTUML_FIELDS]),
        ("polar_bar", &[BASE_FIELDS, POLAR_BAR_FIELDS]),
        ("radar", &[BASE_FIELDS, RADAR_FIELDS]),
        ("sankey", &[BASE_FIELDS, SANKEY_FIELDS]),
        ("scatter", &[BASE_FIELDS, SCATTER_FIELDS]),
        ("stat", &[BASE_FIELDS, STAT_FIELDS]),
        ("sunburst", &[BASE_FIELDS, SUNBURST_FIELDS]),
        ("svgbob", &[SVGBOB_FIELDS]),
        ("table", &[TABLE_FIELDS]),
        ("theme_river", &[BASE_FIELDS, THEME_RIVER_FIELDS]),
        ("timeline", &[BASE_FIELDS, TIMELINE_FIELDS]),
        ("tree", &[BASE_FIELDS, TREE_FIELDS]),
        ("treemap", &[BASE_FIELDS, TREEMAP_FIELDS]),
        ("venn", &[BASE_FIELDS, VENN_FIELDS]),
        ("waterfall", &[BASE_FIELDS, WATERFALL_FIELDS]),
        ("wavedrom", &[WAVEDROM_FIELDS]),
        ("word_cloud", &[BASE_FIELDS, WORD_CLOUD_FIELDS]),
    ];
    assert_eq!(ALL_CHART_TABLES.len(), 41);

    let reference = crate::charts::schema_doc::reference();
    assert_eq!(
        reference.guides().len(),
        ALL_CHART_TABLES.len(),
        "docs/json.md must define one <!-- guide: chart --> per chart type"
    );

    let all_names: Vec<&str> = ALL_CHART_TABLES.iter().map(|(name, _)| *name).collect();
    for &(chart, tables) in ALL_CHART_TABLES {
        assert!(
            reference.intro(chart).is_some(),
            "missing intro in docs/json.md for `{chart}`"
        );
        let guide = reference
            .guide(chart)
            .unwrap_or_else(|| panic!("missing <!-- guide: {chart} --> in docs/json.md"));
        assert!(
            matches!(guide.category, "core" | "diagram"),
            "`{chart}` guide category `{}` must be core or diagram",
            guide.category
        );
        assert!(
            !guide.best_for.is_empty(),
            "`{chart}` guide best_for must not be empty"
        );
        assert!(
            !guide.avoid_when.is_empty(),
            "`{chart}` guide avoid_when must not be empty"
        );
        assert!(
            !guide.note.is_empty(),
            "`{chart}` guide note must not be empty"
        );
        assert!(
            !guide.primary_keys.is_empty(),
            "`{chart}` guide primary_keys must not be empty"
        );
        for alt in &guide.alternatives {
            assert!(
                all_names.contains(alt),
                "`{chart}` guide references unknown alternative `{alt}`"
            );
            assert_ne!(
                *alt, chart,
                "`{chart}` guide lists itself as an alternative"
            );
        }
        for key in guide.primary_keys.iter().chain(guide.key_options.iter()) {
            assert!(
                key_path_exists(tables, key),
                "`{chart}` guide references unknown field path `{key}`"
            );
        }
    }

    let disambiguations = reference.disambiguations();
    assert_eq!(disambiguations.len(), 7);
    for doc in disambiguations {
        assert!(!doc.topic.is_empty());
        assert!(!doc.rule.is_empty());
        assert!(
            doc.chart_types.len() >= 2,
            "disambiguation `{}` must list at least two chart types",
            doc.topic
        );
        for ct in &doc.chart_types {
            assert!(
                all_names.contains(ct),
                "disambiguation `{}` references unknown chart type `{ct}`",
                doc.topic
            );
        }
    }
}

#[test]
fn effective_diagram_source_limit_precedence_across_entry_points() {
    use crate::charts::{DiagramLanguage, RenderLimits};

    let raised_all = RenderLimits {
        max_diagram_source: 300 * 1024,
        ..Default::default()
    };
    assert_eq!(
        raised_all.effective_diagram_source_limit(DiagramLanguage::Mermaid),
        (300 * 1024, "max_diagram_source")
    );
    assert_eq!(
        raised_all.effective_diagram_source_limit(DiagramLanguage::Svgbob),
        (300 * 1024, "max_diagram_source")
    );
    let tight_per_lang = RenderLimits {
        max_diagram_source: 128 * 1024,
        max_dot_source: 4096,
        ..Default::default()
    };
    assert_eq!(
        tight_per_lang.effective_diagram_source_limit(DiagramLanguage::Dot),
        (4096, "max_dot_source")
    );
    assert_eq!(
        tight_per_lang.effective_diagram_source_limit(DiagramLanguage::D2),
        (128 * 1024, "max_diagram_source")
    );

    // 1. Tightening max_diagram_source (when per-language is at 64 KiB default)
    // enforces across validate_diagram_with_limits, validate_chart_json_with_limits,
    // render_chart_from_value_with_limits, and render_markdown.
    #[cfg(feature = "mermaid")]
    {
        use crate::charts::{
            MarkdownOptions, render_chart_from_value_with_limits, render_markdown,
            validate_diagram_with_limits,
        };

        let src = "flowchart LR\n  A[Start] --> B[End]\n  B --> C[Done]";
        let tight = RenderLimits {
            max_diagram_source: 24,
            ..Default::default()
        };
        let dv = validate_diagram_with_limits(DiagramLanguage::Mermaid, src, &tight);
        assert!(!dv.valid);
        assert_eq!(dv.issues[0].code, "limit_exceeded");
        assert!(
            dv.issues[0].message.contains("max_diagram_source"),
            "{}",
            dv.issues[0].message
        );

        let val = serde_json::json!({"source": src});
        let sv = validate_chart_json_with_limits("mermaid", &val, &tight).unwrap();
        assert_eq!(sv.len(), 1, "{sv:?}");
        assert_eq!(sv[0].code, "limit_exceeded");
        assert!(sv[0].message.contains("max_diagram_source"), "{sv:?}");

        let err = render_chart_from_value_with_limits("mermaid", &val, &tight).unwrap_err();
        assert!(
            err.to_string().contains("max_diagram_source"),
            "{}",
            err.to_string()
        );

        let md = format!("```mermaid\n{src}\n```\n");
        let md_out = render_markdown(
            &md,
            &MarkdownOptions {
                limits: Some(tight),
                ..Default::default()
            },
        );
        assert_eq!(md_out.issues.len(), 1, "{:?}", md_out.issues);
        assert!(
            md_out.issues[0].message.contains("max_diagram_source"),
            "{}",
            md_out.issues[0].message
        );

        // 2. Explicit max_mermaid_source != 64 KiB overrides max_diagram_source (tighter).
        let override_tight = RenderLimits {
            max_diagram_source: 128 * 1024,
            max_mermaid_source: 16,
            ..Default::default()
        };
        let dv2 = validate_diagram_with_limits(DiagramLanguage::Mermaid, src, &override_tight);
        assert!(!dv2.valid);
        assert_eq!(dv2.issues[0].code, "limit_exceeded");
        assert!(
            dv2.issues[0].message.contains("max_mermaid_source"),
            "{}",
            dv2.issues[0].message
        );
        let sv2 = validate_chart_json_with_limits("mermaid", &val, &override_tight).unwrap();
        assert_eq!(sv2[0].code, "limit_exceeded");
        assert!(sv2[0].message.contains("max_mermaid_source"), "{sv2:?}");

        // 3. Explicit max_mermaid_source != 64 KiB overrides tighter max_diagram_source (looser).
        let override_loose = RenderLimits {
            max_diagram_source: 16,
            max_mermaid_source: 128 * 1024,
            ..Default::default()
        };
        let dv3 = validate_diagram_with_limits(DiagramLanguage::Mermaid, src, &override_loose);
        assert!(dv3.valid, "{dv3:?}");
        let sv3 = validate_chart_json_with_limits("mermaid", &val, &override_loose).unwrap();
        assert!(sv3.is_empty(), "{sv3:?}");
        let svg3 = render_chart_from_value_with_limits("mermaid", &val, &override_loose).unwrap();
        assert!(svg3.contains("<svg"));
    }

    // 4. Raising max_diagram_source > 256 KiB lifts svgbob's limit under LimitsGuard.
    #[cfg(feature = "svgbob")]
    {
        use crate::charts::{
            MarkdownOptions, render_chart_from_value_with_limits, render_markdown,
            validate_diagram_with_limits,
        };

        let large_bob = format!("+---+\n| A |\n+---+\n{}", "\n".repeat(270 * 1024));
        assert!(large_bob.len() > 256 * 1024);
        assert!(crate::charts::svgbob_validate(&large_bob).is_err());

        let raised = RenderLimits {
            max_diagram_source: 300 * 1024,
            ..Default::default()
        };
        let dv = validate_diagram_with_limits(DiagramLanguage::Svgbob, &large_bob, &raised);
        assert!(dv.valid, "{dv:?}");

        let val = serde_json::json!({"source": large_bob});
        let sv = validate_chart_json_with_limits("svgbob", &val, &raised).unwrap();
        assert!(sv.is_empty(), "{sv:?}");
        let svg = render_chart_from_value_with_limits("svgbob", &val, &raised).unwrap();
        assert!(svg.contains("<svg"));

        let md = format!("```svgbob\n{large_bob}\n```\n");
        let md_out = render_markdown(
            &md,
            &MarkdownOptions {
                limits: Some(raised),
                ..Default::default()
            },
        );
        assert!(md_out.issues.is_empty(), "{:?}", md_out.issues);
        assert!(md_out.markdown.contains("<svg"));
    }
}

#[test]
fn multi_chart_from_json_validates_child_fields_with_index() {
    use crate::charts::MultiChart;

    let cases = [
        r#"{"child_charts": [123]}"#,
        r#"{"child_charts": [{"type": 123}]}"#,
        r#"{"child_charts": [{"type": "bar", "col_span": "bad"}]}"#,
        r#"{"child_charts": [{"type": "bar", "row_span": 999999}]}"#,
    ];
    for json in cases {
        let err = MultiChart::from_json(json).unwrap_err().to_string();
        assert!(
            err.contains("child_charts[0]"),
            "expected `child_charts[0]` in error for {json}, got: {err}"
        );
    }

    #[cfg(feature = "mermaid")]
    {
        let err = MultiChart::from_json(r#"{"child_charts": [{"type": "mermaid"}]}"#)
            .unwrap_err()
            .to_string();
        assert!(err.contains("child_charts[0]"), "{err}");
        assert!(err.contains("source"), "{err}");
    }
}

#[test]
fn validate_chart_json_inner_seam_mismatch_and_warning_filtering() {
    #[cfg(feature = "mermaid")]
    {
        let issues = validate_chart_json(
            "mermaid",
            &serde_json::json!({"source": "digraph G { A -> B }"}),
        )
        .unwrap();
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert_eq!(issues[0].code, "mermaid_syntax");
        assert!(issues[0].suggestion.is_some(), "{:?}", issues[0]);
    }

    #[cfg(feature = "plantuml")]
    {
        let issues = validate_chart_json(
            "plantuml",
            &serde_json::json!({
                "source": "@startuml\nskinparam shadowColor red\nAlice -> Bob : Hi\n@enduml"
            }),
        )
        .unwrap();
        assert!(issues.is_empty(), "warnings should be filtered: {issues:?}");
    }
}
