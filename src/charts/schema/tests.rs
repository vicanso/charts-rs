use std::collections::HashSet;

use super::*;
use crate::charts::codec::{
    self, ActiveRegistryLookup, ChartId, DecodeMode, DefaultMeta, EvalCtx, FieldMeta, ObjectMeta,
    ValueShape,
};
use crate::charts::error::Error;

const BASE_METAS: &[&ObjectMeta] = &[&codec::shared::BASE_SPEC.meta];
const THEME_METAS: &[&ObjectMeta] = &[&codec::shared::THEME_OBJECT_SPEC.meta];
const DARK_THEME_METAS: &[&ObjectMeta] = &[&codec::shared::DARK_THEME_OBJECT_SPEC.meta];
const ENVELOPE_METAS: &[&ObjectMeta] = &[&codec::shared::ENVELOPE_META];
const CHILD_CHART_METAS: &[&ObjectMeta] = &[&codec::shared::CHILD_CHART_EXTRA_META];

fn check(json: &str, metas: &[&ObjectMeta]) -> std::result::Result<(), String> {
    let value: serde_json::Value = serde_json::from_str(json).unwrap();
    let registry = ActiveRegistryLookup;
    let mut ctx = EvalCtx::new(DecodeMode::FailFast, &registry);
    codec::engine::validate_meta_only(&value, metas, &mut ctx);
    ctx.take_first_error().map_err(|e| e.to_string())
}

#[test]
fn unknown_key_with_suggestion() {
    let err = check(r#"{"tittle_text": "x"}"#, BASE_METAS).unwrap_err();
    assert!(err.contains("unknown field `tittle_text`"), "{err}");
    assert!(err.contains("did you mean `title_text`"), "{err}");

    let err = check(
        r#"{"series_list": [{"name": "a", "lable_show": true}]}"#,
        BASE_METAS,
    )
    .unwrap_err();
    assert!(err.contains("`series_list[0].lable_show`"), "{err}");
    assert!(err.contains("`series_list[0].label_show`"), "{err}");

    let err = check(r#"{"zzz": 1}"#, BASE_METAS).unwrap_err();
    assert!(!err.contains("did you mean"), "{err}");
}

#[test]
fn value_kinds() {
    assert!(
        check(r#"{"width": "600"}"#, BASE_METAS)
            .unwrap_err()
            .contains("positive number")
    );
    assert!(check(r#"{"width": 0}"#, BASE_METAS).is_err());
    assert!(check(r#"{"width": -1}"#, BASE_METAS).is_err());
    assert!(check(r#"{"width": null}"#, BASE_METAS).is_ok());
    assert!(
        check(r#"{"title_align": "lefft"}"#, BASE_METAS)
            .unwrap_err()
            .contains("left, center, right")
    );
    assert!(check(r#"{"title_align": "LEFT"}"#, BASE_METAS).is_ok());
    assert!(
        check(r#"{"title_font_color": "red"}"#, BASE_METAS)
            .unwrap_err()
            .contains("color")
    );
    assert!(check(r##"{"series_colors": ["#f00", 5]}"##, BASE_METAS).is_err());
    assert!(check(r##"{"series_colors": ["#f00", null]}"##, BASE_METAS).is_ok());
    assert!(
        check(
            r#"{"y_axis_configs": [{"axis_split_number": 2000000}]}"#,
            BASE_METAS
        )
        .is_err()
    );
    assert!(check(r#"{"y_axis_configs": [{"axis_scale": "log2"}, {"axis_scale": {"type": "log", "base": 3}}]}"#, BASE_METAS).is_ok());
    assert!(
        check(
            r#"{"y_axis_configs": [{"axis_scale": "sqrt"}]}"#,
            BASE_METAS
        )
        .is_err()
    );
    assert!(check(r#"{"margin": 10, "title_margin": {"top": 5}}"#, BASE_METAS).is_ok());
    assert!(check(r#"{"margin": "10"}"#, BASE_METAS).is_err());
    assert!(
        check(
            r#"{"series_list": [{"name": "a", "data": [1, null, "x"]}]}"#,
            BASE_METAS
        )
        .is_err()
    );
    assert!(
        check(
            r#"{"series_list": [{"name": "a", "start_index": 4000000000000000000}]}"#,
            BASE_METAS
        )
        .is_err()
    );
    assert!(
        check(r#"[1]"#, BASE_METAS)
            .unwrap_err()
            .contains("JSON object")
    );
    // Chart specific fields extend the base ones.
    assert!(check(r#"{"radius": 3}"#, BASE_METAS).is_err());
    assert!(check(r#"{"radius": 3}"#, ChartId::Bar.metas()).is_ok());
    // Recursive trees.
    assert!(check(
        r#"{"series_data": [{"name": "r", "children": [{"name": "c", "children": [{"name": "g", "valeu": 1}]}]}]}"#,
        ChartId::Tree.metas()
    )
    .unwrap_err()
    .contains("series_data[0].children[0].children[0].valeu"));
}

#[test]
fn distance() {
    assert_eq!(0, codec::edit_distance("abc", "abc"));
    assert_eq!(1, codec::edit_distance("title_text", "tittle_text"));
    assert_eq!(3, codec::edit_distance("kitten", "sitting"));
}

// ── Every key does something ────────────────────────────────────────────

use serde_json::{Value, json};

type Parse = fn(&str) -> Option<String>;

fn parsed<C: std::fmt::Debug>(chart: std::result::Result<C, Error>) -> Option<String> {
    chart.ok().map(|c| format!("{c:?}"))
}

fn chart_parser(id: ChartId) -> Option<Parse> {
    use crate::*;
    match id {
        ChartId::Bar => Some(|s| parsed(BarChart::from_json(s))),
        ChartId::BoxPlot => Some(|s| parsed(BoxPlotChart::from_json(s))),
        ChartId::Bullet => Some(|s| parsed(BulletChart::from_json(s))),
        ChartId::Calendar => Some(|s| parsed(CalendarChart::from_json(s))),
        ChartId::Candlestick => Some(|s| parsed(CandlestickChart::from_json(s))),
        ChartId::Chord => Some(|s| parsed(ChordChart::from_json(s))),
        ChartId::Funnel => Some(|s| parsed(FunnelChart::from_json(s))),
        ChartId::Gantt => Some(|s| parsed(GanttChart::from_json(s))),
        ChartId::Gauge => Some(|s| parsed(GaugeChart::from_json(s))),
        ChartId::Graph => Some(|s| parsed(GraphChart::from_json(s))),
        ChartId::Heatmap => Some(|s| parsed(HeatmapChart::from_json(s))),
        ChartId::Histogram => Some(|s| parsed(HistogramChart::from_json(s))),
        ChartId::HorizontalBar => Some(|s| parsed(HorizontalBarChart::from_json(s))),
        ChartId::Line => Some(|s| parsed(LineChart::from_json(s))),
        ChartId::Lines => Some(|s| parsed(LinesChart::from_json(s))),
        ChartId::Map => Some(|s| parsed(MapChart::from_json(s))),
        ChartId::Parallel => Some(|s| parsed(ParallelChart::from_json(s))),
        ChartId::Pie => Some(|s| parsed(PieChart::from_json(s))),
        ChartId::PolarBar => Some(|s| parsed(PolarBarChart::from_json(s))),
        ChartId::Radar => Some(|s| parsed(RadarChart::from_json(s))),
        ChartId::Sankey => Some(|s| parsed(SankeyChart::from_json(s))),
        ChartId::Scatter => Some(|s| parsed(ScatterChart::from_json(s))),
        ChartId::Stat => Some(|s| parsed(StatChart::from_json(s))),
        ChartId::Sunburst => Some(|s| parsed(SunburstChart::from_json(s))),
        ChartId::Table => Some(|s| parsed(TableChart::from_json(s))),
        ChartId::ThemeRiver => Some(|s| parsed(ThemeRiverChart::from_json(s))),
        ChartId::Timeline => Some(|s| parsed(TimelineChart::from_json(s))),
        ChartId::Tree => Some(|s| parsed(TreeChart::from_json(s))),
        ChartId::Treemap => Some(|s| parsed(TreemapChart::from_json(s))),
        ChartId::Venn => Some(|s| parsed(VennChart::from_json(s))),
        ChartId::Waterfall => Some(|s| parsed(WaterfallChart::from_json(s))),
        ChartId::WordCloud => Some(|s| parsed(WordCloudChart::from_json(s))),
        // `multi` owns child charts rather than flat key overrides on one chart struct.
        ChartId::Multi => None,
        #[cfg(feature = "mermaid")]
        ChartId::Mermaid => Some(|s| parsed(MermaidChart::from_json(s))),
        #[cfg(not(feature = "mermaid"))]
        ChartId::Mermaid => None,
        #[cfg(feature = "dot")]
        ChartId::Dot => Some(|s| parsed(DotChart::from_json(s))),
        #[cfg(not(feature = "dot"))]
        ChartId::Dot => None,
        #[cfg(feature = "wavedrom")]
        ChartId::WaveDrom => Some(|s| parsed(WaveDromChart::from_json(s))),
        #[cfg(not(feature = "wavedrom"))]
        ChartId::WaveDrom => None,
        #[cfg(feature = "svgbob")]
        ChartId::Svgbob => Some(|s| parsed(SvgbobChart::from_json(s))),
        #[cfg(not(feature = "svgbob"))]
        ChartId::Svgbob => None,
        #[cfg(feature = "c4")]
        ChartId::C4 => Some(|s| parsed(C4Chart::from_json(s))),
        #[cfg(not(feature = "c4"))]
        ChartId::C4 => None,
        #[cfg(feature = "dbml")]
        ChartId::Dbml => Some(|s| parsed(DbmlChart::from_json(s))),
        #[cfg(not(feature = "dbml"))]
        ChartId::Dbml => None,
        #[cfg(feature = "plantuml")]
        ChartId::PlantUml => Some(|s| parsed(PlantUmlChart::from_json(s))),
        #[cfg(not(feature = "plantuml"))]
        ChartId::PlantUml => None,
        #[cfg(feature = "d2")]
        ChartId::D2 => Some(|s| parsed(D2Chart::from_json(s))),
        #[cfg(not(feature = "d2"))]
        ChartId::D2 => None,
    }
}

/// Values to try for a key: at least one of them is not its default.
fn samples(chart: &str, path: &str, shape: ValueShape) -> Vec<Value> {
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
    match shape {
        ValueShape::Number => vec![json!(7.25), json!(0.75)],
        ValueShape::Size => vec![json!(123.5), json!(77.5)],
        ValueShape::NonNegative => vec![json!(0.0), json!(2.5)],
        ValueShape::Uint | ValueShape::Count | ValueShape::Index => vec![json!(3), json!(7)],
        ValueShape::IntRange(min, max) => vec![json!(min), json!(max)],
        ValueShape::NumberRange(min, max) => vec![json!(min), json!(max)],
        ValueShape::Bool => vec![json!(true), json!(false)],
        ValueShape::Null => vec![Value::Null],
        ValueShape::String => vec![json!("zz"), json!("bold")],
        ValueShape::Theme | ValueShape::DarkTheme | ValueShape::ThemeName => {
            vec![json!("dark"), json!("grafana")]
        }
        ValueShape::Date => vec![json!("2024-01-15"), json!("2024-02-20")],
        ValueShape::Color => vec![json!("#123456"), json!("#654321")],
        ValueShape::Enum(values) => values.iter().map(|v| json!(v)).collect(),
        ValueShape::Margin => vec![json!(9), json!(4)],
        ValueShape::Scale => vec![json!("log"), json!("linear")],
        ValueShape::MarkValue => vec![json!(3.5), json!("max")],
        ValueShape::XValue => vec![json!(12.5), json!(2.5)],
        ValueShape::XValues | ValueShape::NumberArray => vec![json!([1.5, 2.5])],
        ValueShape::StringArray => vec![json!(["p", "q"])],
        ValueShape::ColorArray => vec![json!(["#123456"])],
        ValueShape::Items(item) => samples(chart, path, *item)
            .into_iter()
            .map(|v| json!([v]))
            .collect(),
        ValueShape::Tuple(items) => vec![Value::Array(
            items
                .iter()
                .map(|k| samples(chart, path, *k).into_iter().next().unwrap())
                .collect(),
        )],
        ValueShape::AnyOf(variants) => variants
            .iter()
            .flat_map(|k| samples(chart, path, *k))
            .collect(),
        ValueShape::ScalarMap => vec![json!({"primaryColor": "#4f46e5"})],
        ValueShape::GeoJson
        | ValueShape::Array
        | ValueShape::ChildCharts
        | ValueShape::Object(_)
        | ValueShape::ArrayOf(_)
        | ValueShape::SelfArray => {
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

fn nested_object(shape: ValueShape) -> Option<&'static ObjectMeta> {
    match shape {
        ValueShape::Object(nested) | ValueShape::ArrayOf(nested) => Some(nested),
        ValueShape::AnyOf(variants) => variants.iter().find_map(|k| match k {
            ValueShape::Object(nested) | ValueShape::ArrayOf(nested) => Some(*nested),
            _ => None,
        }),
        _ => None,
    }
}

/// Collects the keys of `metas` that make no difference to the parsed
/// chart. Each key is tried inside every one of `inside`; `wrap` puts
/// such an item in its place in the options of the chart.
fn inert(
    (chart, parse): (&str, Parse),
    metas: &[&ObjectMeta],
    path: &str,
    inside: &[Value],
    wrap: &dyn Fn(Value) -> Value,
    out: &mut Vec<String>,
) {
    for field in metas.iter().flat_map(|m| m.fields.iter()) {
        let name = codec::join_path(path, field.name);
        let (nested, values) = match field.shape {
            ValueShape::Object(nested) => (Some(nested), items(&name)),
            ValueShape::ArrayOf(nested) => (
                Some(nested),
                items(&name).into_iter().map(|i| json!([i])).collect(),
            ),
            ValueShape::SelfArray => (None, items(path).into_iter().map(|i| json!([i])).collect()),
            shape => (nested_object(shape), samples(chart, &name, shape)),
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
                with[field.name] = match field.shape {
                    ValueShape::ArrayOf(_) => json!([nested_item]),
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
    for id in ChartId::ALL {
        let Some(parse) = chart_parser(id) else {
            continue;
        };
        inert(
            (id.slug(), parse),
            id.metas(),
            "",
            &[json!({})],
            &|v| v,
            &mut out,
        );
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

struct DocRow {
    key: String,
    default: String,
}

/// What a page of the JSON reference documents: the keys in the tables
/// below each `<!-- keys: path -->` marker, and the paths that share the
/// tables of another one (`<!-- keys: path = other -->`).
#[derive(Default)]
struct Reference {
    keys: Vec<(String, Vec<DocRow>)>,
    aliases: Vec<(String, String)>,
}

fn reference(page_name: &str, page: &'static str, errors: &mut Vec<String>) -> Reference {
    let mut reference = Reference::default();
    let mut current_section: Option<String> = None;
    for line in page.lines() {
        if let Some(marker) = line
            .strip_prefix("<!-- keys: ")
            .and_then(|l| l.strip_suffix(" -->"))
        {
            match marker.split_once(" = ") {
                Some((path, other)) => reference
                    .aliases
                    .push((path.to_string(), other.to_string())),
                None => {
                    current_section = Some(marker.to_string());
                    reference.keys.push((marker.to_string(), vec![]));
                }
            }
        } else if line.starts_with("<!-- example:") || line.starts_with("<!-- guide:") {
            current_section = None;
        } else if line.starts_with("| `")
            && let Some(section_name) = current_section.as_deref()
        {
            let cells = crate::charts::schema_doc::split_markdown_cells(line);
            if cells.len() != 4 {
                errors.push(format!(
                    "{page_name} ({section_name}): row did not split into 4 cells: {line}"
                ));
                continue;
            }
            let Some(key) = cells[0].strip_prefix('`').and_then(|s| s.strip_suffix('`')) else {
                errors.push(format!(
                    "{page_name} ({section_name}): malformed key cell `{}`",
                    cells[0]
                ));
                continue;
            };
            if cells[1].is_empty() || cells[3].is_empty() {
                errors.push(format!(
                    "{page_name} ({section_name}): key `{key}` has empty type or description cell"
                ));
            }
            if let Some((_, rows)) = reference.keys.last_mut() {
                rows.push(DocRow {
                    key: key.to_string(),
                    default: cells[2].to_string(),
                });
            }
        }
    }
    reference
}

fn default_matches(field: &FieldMeta, doc_default: &str, is_zh: bool) -> bool {
    fn strip_bt(s: &str) -> &str {
        s.strip_prefix('`')
            .and_then(|r| r.strip_suffix('`'))
            .unwrap_or(s)
    }
    match field.default {
        DefaultMeta::None => doc_default.is_empty(),
        DefaultMeta::Theme => doc_default == if is_zh { "主题" } else { "theme" },
        DefaultMeta::Auto => doc_default == if is_zh { "自动" } else { "auto" },
        DefaultMeta::Bool(b) => {
            doc_default.starts_with('`')
                && doc_default.ends_with('`')
                && serde_json::from_str::<Value>(strip_bt(doc_default)).ok() == Some(json!(b))
        }
        DefaultMeta::Int(i) => {
            doc_default.starts_with('`')
                && doc_default.ends_with('`')
                && serde_json::from_str::<Value>(strip_bt(doc_default))
                    .ok()
                    .and_then(|v| v.as_i64())
                    == Some(i)
        }
        DefaultMeta::Float(f) => {
            doc_default.starts_with('`')
                && doc_default.ends_with('`')
                && serde_json::from_str::<Value>(strip_bt(doc_default))
                    .ok()
                    .and_then(|v| v.as_f64())
                    .is_some_and(|v| (v - f).abs() < 1e-5)
        }
        DefaultMeta::Str(s) => {
            if !(doc_default.starts_with('`') && doc_default.ends_with('`')) {
                return false;
            }
            let inner = strip_bt(doc_default);
            serde_json::from_str::<String>(inner).is_ok_and(|p| p == s) || inner == s
        }
        DefaultMeta::Json(raw) => {
            if !(doc_default.starts_with('`') && doc_default.ends_with('`')) {
                return false;
            }
            let inner = strip_bt(doc_default);
            match (
                serde_json::from_str::<Value>(inner),
                serde_json::from_str::<Value>(raw),
            ) {
                (Ok(a), Ok(b)) => a == b,
                _ => false,
            }
        }
    }
}

/// Checks the table of `path` against `fields`, and goes on with the
/// tables of the nested keys.
fn check_reference(
    reference: &Reference,
    is_zh: bool,
    path: &str,
    fields: &[FieldMeta],
    seen: &mut Vec<String>,
    errors: &mut Vec<String>,
) {
    seen.push(path.to_string());
    let alias = reference.aliases.iter().find(|(p, _)| p == path);
    let section = alias.map(|(_, other)| other.as_str()).unwrap_or(path);
    let Some((_, rows)) = reference.keys.iter().find(|(p, _)| p == section) else {
        errors.push(format!("no `<!-- keys: {section} -->` section for {path}"));
        return;
    };
    for field in fields {
        let Some(row) = rows.iter().find(|r| r.key == field.name) else {
            errors.push(format!("{path}: `{}` is not documented", field.name));
            continue;
        };
        if alias.is_none() && !default_matches(field, &row.default, is_zh) {
            errors.push(format!(
                "{path}.{}: DefaultMeta {:?} disagrees with doc cell {:?}",
                field.name, field.default, row.default
            ));
        }
    }
    for row in rows {
        if !fields.iter().any(|f| f.name == row.key) {
            errors.push(format!(
                "{path}: `{}` is documented, but not a key",
                row.key
            ));
        }
    }
    // The nested keys of a shared table are checked where it is written.
    if alias.is_some() {
        return;
    }
    for field in fields {
        if let Some(nested) = nested_object(field.shape) {
            let nested_path = format!("{path}.{}", field.name);
            check_reference(reference, is_zh, &nested_path, nested.fields, seen, errors);
        }
    }
}

#[test]
fn reference_documents_every_key_and_default_in_all_41_charts() {
    // docs/json.md and docs/json-zh.md list every key and default of all 41
    // charts: a new key needs a row in both, a removed one loses its row.
    for (name, is_zh, page) in [
        ("docs/json.md", false, include_str!("../../../docs/json.md")),
        (
            "docs/json-zh.md",
            true,
            include_str!("../../../docs/json-zh.md"),
        ),
    ] {
        let mut errors = vec![];
        let reference = reference(name, page, &mut errors);
        let mut seen = vec![];
        check_reference(
            &reference,
            is_zh,
            "base",
            codec::shared::BASE_SPEC.meta.fields,
            &mut seen,
            &mut errors,
        );
        for id in ChartId::ALL {
            let own: Vec<FieldMeta> = id
                .metas()
                .iter()
                .filter(|m| !std::ptr::eq(**m, &codec::shared::BASE_SPEC.meta))
                .flat_map(|m| m.fields.iter().copied())
                .collect();
            if !own.is_empty() {
                check_reference(&reference, is_zh, id.slug(), &own, &mut seen, &mut errors);
            }
        }
        check_reference(
            &reference,
            is_zh,
            "multi.child_charts",
            codec::shared::CHILD_CHART_EXTRA_META.fields,
            &mut seen,
            &mut errors,
        );
        check_reference(
            &reference,
            is_zh,
            "base.theme",
            codec::shared::THEME_OBJECT_SPEC.meta.fields,
            &mut seen,
            &mut errors,
        );
        check_reference(
            &reference,
            is_zh,
            "base.dark_theme",
            codec::shared::DARK_THEME_OBJECT_SPEC.meta.fields,
            &mut seen,
            &mut errors,
        );
        check_reference(
            &reference,
            is_zh,
            "envelope",
            codec::shared::ENVELOPE_META.fields,
            &mut seen,
            &mut errors,
        );
        // A section nothing led to documents keys that do not exist.
        for (path, _) in &reference.keys {
            if !seen.contains(path) {
                errors.push(format!("`<!-- keys: {path} -->` is not a set of keys"));
            }
        }
        for (path, _) in &reference.aliases {
            if !seen.contains(path) {
                errors.push(format!("`<!-- keys: {path} = … -->` is not a set of keys"));
            }
        }
        assert!(errors.is_empty(), "{name}:\n{}", errors.join("\n"));
    }
}

#[test]
fn every_chart_spec_has_unique_fields() {
    assert_eq!(ChartId::ALL.len(), 41);
    fn check_unique(scope: &str, metas: &[&ObjectMeta]) {
        let mut names = HashSet::new();
        for meta in metas {
            for f in meta.fields {
                assert!(
                    names.insert(f.name),
                    "{scope}: duplicate field name `{}`",
                    f.name
                );
                if let Some(nested) = nested_object(f.shape) {
                    check_unique(&format!("{scope}.{}", f.name), &[nested]);
                }
            }
        }
    }
    for id in ChartId::ALL {
        check_unique(id.slug(), id.metas());
    }
    check_unique("base.theme", THEME_METAS);
    check_unique("base.dark_theme", DARK_THEME_METAS);
    check_unique("envelope", ENVELOPE_METAS);
    check_unique("multi.child_charts", CHILD_CHART_METAS);
}

#[test]
fn every_essential_field_is_valid_across_all_41_charts() {
    fn has_essential(metas: &[&ObjectMeta], id: ChartId) -> bool {
        metas.iter().any(|m| {
            m.fields.iter().any(|f| {
                f.essential.has(id)
                    || nested_object(f.shape).is_some_and(|n| has_essential(&[n], id))
            })
        })
    }
    for id in ChartId::ALL {
        assert!(
            has_essential(id.metas(), id),
            "{}: no essential keys declared",
            id.slug()
        );
    }
    for &chart_name in list_chart_types() {
        let id = ChartId::from_slug(chart_name)
            .unwrap_or_else(|| panic!("unknown slug `{chart_name}` in list_chart_types()"));
        let schema = chart_json_schema_with(chart_name, SchemaLevel::Essential).unwrap();
        let props = schema["properties"].as_object().unwrap();
        assert!(!props.is_empty(), "{chart_name}: essential schema empty");
        for key in props.keys() {
            assert!(
                id.metas()
                    .iter()
                    .any(|m| m.fields.iter().any(|f| f.name == key)),
                "{chart_name}: essential property `{key}` is not in metas"
            );
        }
    }
}

#[test]
fn typed_arrays_reject_invalid_elements_with_path() {
    let cases: &[(&[&ObjectMeta], &str, &str)] = &[
        (
            ChartId::Calendar.metas(),
            r#"{"data": [["x", "y"]]}"#,
            "data[0][0]",
        ),
        (
            ChartId::Calendar.metas(),
            r#"{"data": [["2024-13-01", 1]]}"#,
            "data[0][0]",
        ),
        (
            ChartId::Calendar.metas(),
            r#"{"show_dow_labels": [7]}"#,
            "show_dow_labels[0]",
        ),
        (
            ChartId::Waterfall.metas(),
            r#"{"data": [[10, "yes"]]}"#,
            "data[0][1]",
        ),
        (ChartId::Map.metas(), r#"{"data": [[7, 1]]}"#, "data[0][0]"),
        (
            ChartId::Map.metas(),
            r#"{"points": [{"coord": [1]}]}"#,
            "points[0].coord",
        ),
        (
            ChartId::WordCloud.metas(),
            r#"{"words": [{"name": "a", "value": "bad"}]}"#,
            "words[0].value",
        ),
        (
            ChartId::Heatmap.metas(),
            r#"{"series": {"data": [[-1, 5]]}}"#,
            "series.data[0][0]",
        ),
        (
            ChartId::BoxPlot.metas(),
            r#"{"box_series": [{"name": "a", "data": [[1, 2, 3]]}]}"#,
            "box_series[0].data[0]",
        ),
        (
            ChartId::BoxPlot.metas(),
            r#"{"violin_series": [{"name": "a", "data": [["bad"]]}]}"#,
            "violin_series[0].data[0]",
        ),
        (
            ChartId::Lines.metas(),
            r#"{"lines": [{"from": [1], "to": [0, 0]}]}"#,
            "lines[0].from",
        ),
        (
            ChartId::Table.metas(),
            r#"{"data": [[{"bad": 1}]]}"#,
            "data[0][0]",
        ),
        (
            ChartId::Table.metas(),
            r#"{"cell_styles": [{"indexes": [1]}]}"#,
            "cell_styles[0].indexes",
        ),
        (
            ChartId::Scatter.metas(),
            r#"{"series_symbols": ["star"]}"#,
            "series_symbols[0]",
        ),
        (
            ChartId::Scatter.metas(),
            r#"{"series_symbols": [{"tpye": "circle"}]}"#,
            "series_symbols[0].tpye",
        ),
    ];
    for (metas, json, expected_path) in cases {
        let err = check(json, metas).expect_err(&format!("expected validation failure for {json}"));
        assert!(
            err.contains(expected_path),
            "for {json}: expected `{expected_path}` in `{err}`"
        );
    }
}

#[test]
fn any_of_scalar_map_and_multi_error_paths() {
    // Valid AnyOf variants (object after bool, tuple after number, mixed table cells).
    assert!(check(r#"{"sketch": {"roughness": 1.2, "seed": 7}}"#, BASE_METAS).is_ok());
    assert!(
        check(
            r#"{"series_symbols": ["circle", {"type": "diamond", "size": 4}]}"#,
            ChartId::Scatter.metas()
        )
        .is_ok()
    );
    assert!(
        check(
            r#"{"data": [["name", 42, true, null]]}"#,
            ChartId::Table.metas()
        )
        .is_ok()
    );
    assert!(check(r#"{"data": [10, [20, true]]}"#, ChartId::Waterfall.metas()).is_ok());

    // ScalarMap error path materialization.
    let err = check(
        r#"{"theme_variables": {"primaryColor": {"nested": 1}}}"#,
        ChartId::Mermaid.metas(),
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
    for field in codec::shared::THEME_OBJECT_SPEC.meta.fields {
        let candidates = match field.shape {
            ValueShape::Object(_) if field.name == "series_symbol" => {
                vec![json!({"type": "diamond", "size": 5})]
            }
            ValueShape::ArrayOf(_) if field.name == "texts" => {
                vec![json!([{"text": "Copyright", "left": 10}])]
            }
            other => samples("bar", field.name, other),
        };
        let mut changed = false;
        for sample in candidates {
            let mut obj = serde_json::Map::new();
            obj.insert(field.name.to_string(), sample.clone());
            let val = Value::Object(obj);
            check(&val.to_string(), THEME_METAS).unwrap_or_else(|e| {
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
    for field in codec::shared::DARK_THEME_OBJECT_SPEC.meta.fields {
        let candidates = samples("bar", field.name, field.shape);
        let mut changed = false;
        for sample in candidates {
            let mut obj = serde_json::Map::new();
            obj.insert(field.name.to_string(), sample.clone());
            let val = Value::Object(obj);
            check(&val.to_string(), DARK_THEME_METAS).unwrap_or_else(|e| {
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

fn key_path_exists(metas: &[&ObjectMeta], path: &str) -> bool {
    let mut parts = path.split('.');
    let Some(head) = parts.next() else {
        return false;
    };
    let rest: Vec<&str> = parts.collect();
    metas.iter().any(|meta| {
        meta.fields.iter().any(|field| {
            if field.name != head {
                return false;
            }
            if rest.is_empty() {
                return true;
            }
            let sub = rest.join(".");
            match field.shape {
                ValueShape::Object(sub_meta) | ValueShape::ArrayOf(sub_meta) => {
                    key_path_exists(&[sub_meta], &sub)
                }
                ValueShape::ChildCharts => key_path_exists(CHILD_CHART_METAS, &sub),
                _ => false,
            }
        })
    })
}

#[test]
fn guides_and_disambiguation_cover_all_41_charts_and_valid_keys() {
    assert_eq!(ChartId::ALL.len(), 41);

    let reference = crate::charts::schema_doc::reference();
    assert_eq!(
        reference.guides().len(),
        ChartId::ALL.len(),
        "docs/json.md must define one <!-- guide: chart --> per chart type"
    );

    let all_names: Vec<&str> = ChartId::ALL.iter().map(|id| id.slug()).collect();
    for id in ChartId::ALL {
        let chart = id.slug();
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
                key_path_exists(id.metas(), key),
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

#[test]
fn all_documented_examples_validate_and_render() {
    fn extract_examples(page: &str) -> Vec<(&str, &str)> {
        let mut out = Vec::new();
        let mut lines = page.lines().peekable();
        while let Some(line) = lines.next() {
            if let Some(chart) = line
                .strip_prefix("<!-- example: ")
                .and_then(|l| l.strip_suffix(" -->"))
            {
                let mut start = None;
                let mut end = None;
                for inner in lines.by_ref() {
                    let offset = inner.as_ptr() as usize - page.as_ptr() as usize;
                    if start.is_none() {
                        if inner.starts_with("```json") {
                            start = Some(offset + inner.len());
                        }
                    } else if inner.starts_with("```") {
                        end = Some(offset);
                        break;
                    }
                }
                if let (Some(s), Some(e)) = (start, end) {
                    out.push((chart, page[s..e].trim()));
                }
            }
        }
        out
    }

    let enabled: HashSet<&str> = list_chart_types().iter().copied().collect();
    for (doc_name, page) in [
        ("docs/json.md", include_str!("../../../docs/json.md")),
        ("docs/json-zh.md", include_str!("../../../docs/json-zh.md")),
    ] {
        let examples = extract_examples(page);
        let example_map: std::collections::HashMap<&str, &str> = examples.iter().copied().collect();
        assert_eq!(
            example_map.len(),
            ChartId::ALL.len(),
            "{doc_name}: expected one example per chart across all 41 charts"
        );
        for id in ChartId::ALL {
            let chart = id.slug();
            let raw = example_map
                .get(chart)
                .unwrap_or_else(|| panic!("{doc_name}: missing example for `{chart}`"));
            let val: Value = serde_json::from_str(raw)
                .unwrap_or_else(|e| panic!("{doc_name} ({chart}): invalid example JSON: {e}"));
            if enabled.contains(chart) {
                let issues = validate_chart_json(chart, &val).unwrap();
                assert!(
                    issues.is_empty(),
                    "{doc_name} ({chart}) example failed validation: {issues:?}"
                );
                let svg = render_chart_from_value(chart, &val)
                    .unwrap_or_else(|e| panic!("{doc_name} ({chart}) example failed render: {e}"));
                assert!(svg.contains("<svg"), "{doc_name} ({chart}): missing <svg");
            }
        }
    }
}

#[test]
fn pie_avoid_label_overlap_json_schema_and_render() {
    let default_pie = crate::PieChart::from_json("{}").unwrap();
    assert!(!default_pie.avoid_label_overlap);

    let pie_json = r#"{
        "avoid_label_overlap": true,
        "series_list": [
            {"name": "alpha", "data": [45]},
            {"name": "beta", "data": [35]},
            {"name": "gamma", "data": [20]}
        ]
    }"#;
    let pie = crate::PieChart::from_json(pie_json).unwrap();
    assert!(pie.avoid_label_overlap);
    let svg = pie.svg().unwrap();
    assert!(svg.contains("<svg"));

    let schema = chart_json_schema("pie").unwrap();
    assert_eq!(
        schema["properties"]["avoid_label_overlap"]["default"],
        json!(false)
    );
    assert_eq!(
        schema["properties"]["avoid_label_overlap"]["type"],
        json!("boolean")
    );
}

#[test]
fn venn_and_sunburst_validate_decode_parity() {
    // Venn: empty object succeeds in both; malformed sets fail in both.
    assert!(validate_chart_json("venn", &json!({})).unwrap().is_empty());
    assert!(crate::VennChart::from_json("{}").is_ok());

    for invalid_venn in [
        json!({"data": [{"sets": [], "value": 10}]}),
        json!({"data": [{"sets": [""], "value": 10}]}),
        json!({"data": [{"sets": ["A", "B", "C", "D"], "value": 10}]}),
        json!({"data": [
            {"sets": ["A"], "value": 10},
            {"sets": ["B"], "value": 10},
            {"sets": ["C"], "value": 10},
            {"sets": ["D"], "value": 10}
        ]}),
    ] {
        let issues = validate_chart_json("venn", &invalid_venn).unwrap();
        assert!(
            !issues.is_empty(),
            "expected validation error for venn {invalid_venn}"
        );
        assert!(
            crate::VennChart::from_json(&invalid_venn.to_string()).is_err(),
            "expected decode error for venn {invalid_venn}"
        );
    }

    // Sunburst: empty object succeeds in both; mutual exclusion and bad folded fail in both.
    assert!(
        validate_chart_json("sunburst", &json!({}))
            .unwrap()
            .is_empty()
    );
    assert!(crate::SunburstChart::from_json("{}").is_ok());

    for invalid_sunburst in [
        json!({
            "folded": "main;work 10",
            "series_data": [{"name": "main", "value": 10}]
        }),
        json!({"folded": "main;work not_a_number"}),
        json!({"folded": "main;work -5"}),
    ] {
        let issues = validate_chart_json("sunburst", &invalid_sunburst).unwrap();
        assert!(
            !issues.is_empty(),
            "expected validation error for sunburst {invalid_sunburst}"
        );
        assert!(
            crate::SunburstChart::from_json(&invalid_sunburst.to_string()).is_err(),
            "expected decode error for sunburst {invalid_sunburst}"
        );
    }
}

#[test]
fn box_plot_stretched_violin_work_budget_parity_and_single_charge() {
    let outlier_data = [[10.0, 10.1, 10.2, 10.3, 100.0]];
    for val in [
        json!({"violin_series": [{"name": "v", "data": outlier_data}]}),
        json!({"box_style": "violin", "violin_series": [{"name": "v", "data": outlier_data}]}),
        json!({"box_style": "ridgeline", "violin_series": [{"name": "v", "data": outlier_data}]}),
        json!({"dark_theme": "dark", "violin_series": [{"name": "v", "data": outlier_data}]}),
    ] {
        let measured_work = {
            let probe = RenderLimits {
                max_layout_work: u64::MAX / 2,
                ..Default::default()
            };
            let _guard = crate::charts::limits::LimitsGuard::enter(&probe);
            let svg = render_chart_from_value("box_plot", &val).unwrap();
            assert!(svg.contains("<svg"));
            crate::charts::limits::current_usage().2
        };
        assert!(
            measured_work > 64 * 5,
            "expected stretched violin KDE steps > 64 (got work={measured_work}) for {val}"
        );

        let exact_limits = RenderLimits {
            max_layout_work: measured_work,
            ..Default::default()
        };
        let issues_ok = validate_chart_json_with_limits("box_plot", &val, &exact_limits).unwrap();
        assert!(
            issues_ok.is_empty(),
            "exact work limit {measured_work} should validate cleanly: {issues_ok:?}"
        );
        let svg_ok = render_chart_from_value_with_limits("box_plot", &val, &exact_limits)
            .unwrap_or_else(|e| {
                panic!("exact work limit {measured_work} should render (1x charge): {e}")
            });
        assert!(svg_ok.contains("<svg"));

        let tight_limits = RenderLimits {
            max_layout_work: measured_work - 1,
            ..Default::default()
        };
        let issues_err = validate_chart_json_with_limits("box_plot", &val, &tight_limits).unwrap();
        assert!(
            issues_err
                .iter()
                .any(|i| i.feature == Some("limit.max_layout_work")),
            "expected limit.max_layout_work validation issue for {val}: {issues_err:?}"
        );
        let render_err =
            render_chart_from_value_with_limits("box_plot", &val, &tight_limits).unwrap_err();
        assert!(
            matches!(
                render_err,
                Error::LimitExceeded {
                    limit: "max_layout_work",
                    ..
                }
            ),
            "expected LimitExceeded max_layout_work, got {render_err:?}"
        );
    }
}

#[test]
fn json_key_order_permutations_produce_identical_svg() {
    let cases = [
        (
            "line",
            r##"{"theme":"dark","background_color":"#112233","series_symbol":{"type":"circle"},"series_list":[{"name":"s","data":[1,2]}]}"##,
            r##"{"series_list":[{"data":[1,2],"name":"s"}],"series_symbol":{"type":"circle"},"background_color":"#112233","theme":"dark"}"##,
        ),
        (
            "box_plot",
            r#"{"violin_series":[{"name":"v","data":[[1,2,3,4,5]]}],"box_series":[{"name":"b","data":[[1,2,3,4,5]]}]}"#,
            r#"{"box_series":[{"data":[[1,2,3,4,5]],"name":"b"}],"violin_series":[{"data":[[1,2,3,4,5]],"name":"v"}]}"#,
        ),
        (
            "line",
            r#"{"x_axis_type":"category","x_axis_values":["2024-01-01","2024-01-02"],"series_list":[{"name":"s","data":[3,4]}]}"#,
            r#"{"series_list":[{"name":"s","data":[3,4]}],"x_axis_values":["2024-01-01","2024-01-02"],"x_axis_type":"category"}"#,
        ),
    ];
    for (chart_type, fwd, rev) in cases {
        let s1 = render_chart_from_json(chart_type, fwd).unwrap();
        let s2 = render_chart_from_json(chart_type, rev).unwrap();
        assert_eq!(
            s1, s2,
            "{chart_type}: key-order permutation changed SVG output:\nfwd={fwd}\nrev={rev}"
        );
    }
}

#[test]
fn chart_env_isolates_themes_and_geojson_without_global_mutation() {
    let before_themes = crate::list_registered_themes();
    let before_geo = crate::list_geo_json();

    let mut env_a = crate::ChartEnv::new();
    let base = env_a.get_theme(crate::THEME_LIGHT);
    env_a.add_theme("scoped_alpha_theme", (*base).clone());
    env_a
        .register_geo_json(
            "scoped_island_a",
            json!({
                "type": "FeatureCollection",
                "features": [{
                    "type": "Feature",
                    "properties": {"name": "IsleA"},
                    "geometry": {"type": "Polygon", "coordinates": [[[0,0],[1,0],[1,1],[0,0]]]}
                }]
            }),
        )
        .unwrap();

    let mut env_b = crate::ChartEnv::new();
    env_b.add_theme("scoped_beta_theme", (*base).clone());
    env_b
        .register_geo_json(
            "scoped_island_b",
            json!({
                "type": "FeatureCollection",
                "features": [{
                    "type": "Feature",
                    "properties": {"name": "IsleB"},
                    "geometry": {"type": "Polygon", "coordinates": [[[0,0],[2,0],[2,2],[0,0]]]}
                }]
            }),
        )
        .unwrap();

    let theme_a_doc = json!({
        "theme": "scoped_alpha_theme",
        "series_list": [{"name": "s", "data": [1, 2]}]
    });
    assert!(
        env_a
            .validate_chart_json("bar", &theme_a_doc)
            .unwrap()
            .is_empty()
    );
    let issues_b = env_b.validate_chart_json("bar", &theme_a_doc).unwrap();
    assert_eq!(issues_b.len(), 1);
    assert_eq!(issues_b[0].code, "unknown_theme");

    let map_a_doc = json!({
        "geo_json": "scoped_island_a",
        "data": [["IsleA", 10]]
    });
    assert!(
        env_a
            .validate_chart_json("map", &map_a_doc)
            .unwrap()
            .is_empty()
    );
    let map_issues_b = env_b.validate_chart_json("map", &map_a_doc).unwrap();
    assert_eq!(map_issues_b.len(), 1);
    assert_eq!(map_issues_b[0].code, "unknown_map");

    assert_eq!(crate::list_registered_themes(), before_themes);
    assert_eq!(crate::list_geo_json(), before_geo);
}

#[test]
fn feature_tag_enum_bijects_active_registry() {
    use crate::charts::error_codes::{ErrorCode, FeatureTag};

    let active_tags: Vec<&'static str> = crate::feature_tags()
        .iter()
        .filter(|t| t.retired_in.is_none())
        .map(|t| t.tag)
        .collect();
    let enum_tags: Vec<&'static str> = FeatureTag::ALL.iter().map(|t| t.as_str()).collect();
    assert_eq!(enum_tags, active_tags);

    for info in crate::error_codes() {
        let parsed = ErrorCode::try_from_str(info.code)
            .unwrap_or_else(|| panic!("missing ErrorCode variant for `{}`", info.code));
        assert_eq!(parsed.as_str(), info.code);
    }
}

#[test]
fn empty_and_invalid_y_axis_configs_do_not_panic() {
    use crate::charts::codec::CoreChartCodec;
    use crate::{HeatmapChart, ScatterChart, WaterfallChart, WaterfallData};

    let fixtures = [
        (
            "heatmap",
            json!({
                "x_axis_data": ["12a", "6a"],
                "y_axis_data": ["Sat", "Sun"],
                "series": {"data": [[0, 1], [1, 2]]}
            }),
        ),
        (
            "scatter",
            json!({
                "series_list": [{"name": "S", "data": [1, 2, 3, 4]}]
            }),
        ),
        (
            "waterfall",
            json!({
                "x_axis_data": ["A", "B"],
                "data": [[10, false], [0, true]]
            }),
        ),
    ];

    for (chart_type, base_doc) in fixtures {
        let mut empty_doc = base_doc.clone();
        empty_doc["y_axis_configs"] = json!([]);
        assert!(
            validate_chart_json(chart_type, &empty_doc)
                .unwrap()
                .is_empty(),
            "{chart_type}: empty y_axis_configs should validate cleanly"
        );
        let repaired_empty = repair_chart_json(chart_type, &empty_doc).unwrap();
        assert!(repaired_empty.remaining.is_empty(), "{chart_type}");
        let svg = render_chart_from_value(chart_type, &empty_doc).unwrap();
        assert!(svg.contains("<svg"), "{chart_type}");

        let mut typo_doc = base_doc;
        typo_doc["y_axis_configs"] = json!([{"typo": 1}]);
        let issues = validate_chart_json(chart_type, &typo_doc).unwrap();
        assert_eq!(issues.len(), 1, "{chart_type}: {issues:?}");
        assert_eq!(issues[0].code, "unknown_field");
        assert_eq!(issues[0].path, "y_axis_configs[0].typo");
        let repaired_typo = repair_chart_json(chart_type, &typo_doc).unwrap();
        assert_eq!(repaired_typo.remaining.len(), 1, "{chart_type}");
        assert!(render_chart_from_value(chart_type, &typo_doc).is_err());
    }

    let mut hm = HeatmapChart::new(
        vec![(0, 1.0), (1, 2.0)],
        vec!["12a".into(), "6a".into()],
        vec!["Sat".into()],
    );
    CoreChartCodec::base_and_y_axis_mut(&mut hm).1.clear();
    assert!(hm.svg().unwrap().contains("<svg"));

    let mut sc = ScatterChart::new(vec![("S", vec![1.0, 2.0, 3.0, 4.0]).into()]);
    sc.y_axis_configs.clear();
    assert!(sc.svg().unwrap().contains("<svg"));

    let mut wf = WaterfallChart::new(
        vec![
            WaterfallData {
                value: 10.0,
                is_total: false,
            },
            WaterfallData {
                value: 0.0,
                is_total: true,
            },
        ],
        vec!["A".into(), "B".into()],
    );
    CoreChartCodec::base_and_y_axis_mut(&mut wf).1.clear();
    assert!(wf.svg().unwrap().contains("<svg"));
}

#[test]
fn map_from_json_derives_colors_from_series_colors_and_background_color() {
    use crate::charts::color::Color;

    let geo = json!({
        "type": "Feature",
        "properties": {"name": "A"},
        "geometry": {"type": "Polygon", "coordinates": [[[0, 0], [1, 0], [1, 1], [0, 0]]]}
    });
    let doc = json!({
        "series_colors": ["#ff0000"],
        "background_color": "#112233",
        "geo_json": geo,
        "data": [["A", 5]]
    });
    let map = crate::MapChart::from_json(&doc.to_string()).unwrap();
    assert_eq!(map.max_color, Color::from((255, 0, 0)));
    assert_eq!(map.border_color, Color::from((0x11, 0x22, 0x33)));
    let tint = |a: u8, b: u8| (b as f32 + (a as f32 - b as f32) * 0.15).round() as u8;
    assert_eq!(
        map.min_color,
        Color {
            r: tint(255, 0x11),
            g: tint(0, 0x22),
            b: tint(0, 0x33),
            a: 255,
        }
    );

    let explicit_doc = json!({
        "series_colors": ["#ff0000"],
        "background_color": "#112233",
        "max_color": "#00ff00",
        "min_color": "#0000ff",
        "border_color": "#abcdef",
        "geo_json": geo,
        "data": [["A", 5]]
    });
    let explicit_map = crate::MapChart::from_json(&explicit_doc.to_string()).unwrap();
    assert_eq!(explicit_map.max_color, Color::from((0, 255, 0)));
    assert_eq!(explicit_map.min_color, Color::from((0, 0, 255)));
    assert_eq!(explicit_map.border_color, Color::from((0xab, 0xcd, 0xef)));
}

#[test]
fn map_points_invalid_coord_emits_single_diagnostic() {
    let invalid = validate_chart_json(
        "map",
        &json!({"points": [{"name": "Bad", "coord": [999, 0]}]}),
    )
    .unwrap();
    assert_eq!(invalid.len(), 1, "{invalid:?}");
    assert_eq!(invalid[0].code, "out_of_range");
    assert_eq!(invalid[0].path, "points[0].coord[0]");

    for doc in [
        json!({"points": [{"name": "Missing"}]}),
        json!({"points": [{"name": "Null", "coord": null}]}),
    ] {
        let missing = validate_chart_json("map", &doc).unwrap();
        assert_eq!(missing.len(), 1, "{doc}: {missing:?}");
        assert_eq!(missing[0].code, "invalid_type");
        assert_eq!(missing[0].path, "points[0].coord");
    }
}

#[test]
fn stat_columns_enforces_count_range() {
    let too_many = validate_chart_json(
        "stat",
        &json!({"columns": 1001, "items": [{"label": "A", "value": 1}]}),
    )
    .unwrap();
    assert_eq!(too_many.len(), 1, "{too_many:?}");
    assert_eq!(too_many[0].code, "out_of_range");
    assert_eq!(too_many[0].path, "columns");
    assert!(
        crate::StatChart::from_json(r#"{"columns": 1001, "items": [{"label": "A", "value": 1}]}"#)
            .is_err()
    );

    let max_ok = json!({"columns": 1000, "items": [{"label": "A", "value": 1}]});
    assert!(validate_chart_json("stat", &max_ok).unwrap().is_empty());
    assert!(crate::StatChart::from_json(&max_ok.to_string()).is_ok());
}

#[test]
fn validate_chart_json_reports_dark_theme_incompatible() {
    let mut env = crate::ChartEnv::new();
    let mut incompat = (*env.get_theme(crate::THEME_DARK)).clone();
    incompat.title.font.size = 28.0;
    env.add_theme("incompat_dark", incompat);

    for dark_val in [json!("incompat_dark"), json!({"extends": "incompat_dark"})] {
        let doc = json!({
            "theme": "light",
            "dark_theme": dark_val,
            "x_axis_data": ["A", "B"],
            "series_list": [{"name": "S", "data": [1, 2]}]
        });
        let issues = env.validate_chart_json("bar", &doc).unwrap();
        assert_eq!(issues.len(), 1, "{doc}: {issues:?}");
        assert_eq!(issues[0].code, "dark_theme_incompatible");
        assert_eq!(issues[0].path, "dark_theme");

        let err = env
            .scope(|| crate::BarChart::from_json(&doc.to_string()))
            .unwrap_err();
        assert!(
            matches!(err, Error::DarkThemeIncompatible { .. }),
            "{err:?}"
        );
    }

    let bad_extends_doc = json!({
        "theme": "incompat_dark",
        "dark_theme": {"extends": "missing_dark"},
        "x_axis_data": ["A", "B"],
        "series_list": [{"name": "S", "data": [1, 2]}]
    });
    let extends_issues = env.validate_chart_json("bar", &bad_extends_doc).unwrap();
    assert!(!extends_issues.is_empty(), "{extends_issues:?}");
    assert!(
        extends_issues
            .iter()
            .all(|i| i.code == "unknown_theme" && i.path == "dark_theme.extends"),
        "{extends_issues:?}"
    );

    let incompat_light_doc = json!({
        "theme": "incompat_dark",
        "dark_theme": "dark",
        "x_axis_data": ["A", "B"],
        "series_list": [{"name": "S", "data": [1, 2]}]
    });
    let light_issues = env.validate_chart_json("bar", &incompat_light_doc).unwrap();
    assert_eq!(light_issues.len(), 1, "{light_issues:?}");
    assert_eq!(light_issues[0].code, "dark_theme_incompatible");
    assert_eq!(light_issues[0].path, "dark_theme");
}

#[test]
fn calendar_explicit_width_and_huge_range_does_not_duplicate_width_issue() {
    let doc = json!({
        "width": 20000,
        "start_date": "0001-01-01",
        "end_date": "9999-12-31"
    });
    let issues =
        validate_chart_json_with_limits("calendar", &doc, &RenderLimits::default()).unwrap();
    let width_issues: Vec<_> = issues
        .iter()
        .filter(|i| i.path == "width" && i.feature == Some("limit.max_canvas_side"))
        .collect();
    assert_eq!(width_issues.len(), 1, "{issues:?}");
    assert!(
        issues
            .iter()
            .any(|i| i.path == "end_date" && i.feature == Some("limit.max_nodes")),
        "{issues:?}"
    );
}
