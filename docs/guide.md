# Guide

[中文](./guide-zh.md)

How to build charts with `charts-rs`: the two ways in, the options that take
a word of explanation, fonts and output. Every JSON key is listed in the
[JSON reference](./json.md), and the charts are shown in the
[gallery](./gallery.md).

- [Building a chart](#building-a-chart): [in Rust](#in-rust),
  [from JSON](#from-json), [the same options on both paths](#options-in-rust-and-in-json),
  [runnable examples](#runnable-examples)
- [Output](#output): [images](#images), [vector PDF](#vector-pdf), [compact SVG](#compact-svg), [request-scoped inline themes](#request-scoped-inline-themes), [glyph outlines (`text_as_paths`)](#self-contained-glyph-paths-text_as_paths), [adaptive light/dark SVGs (`dark_theme`)](#adaptive-lightdark-svgs-dark_theme), [hover tooltips (`tooltip_show`)](#hover-tooltips-tooltip_show), [entrance animations (`animation`)](#entrance-animations-animation), [custom rendering backends](#custom-rendering-backends)
- [Data and labels](#data-and-labels): [null points](#null-data-points),
  [label formatters](#label-formatters), [overlapping labels](#overlapping-data-labels),
  [copyright lines and watermarks](#copyright-lines-and-watermarks)
- [Axes](#axes): [value and time x axes](#value-and-time-x-axes), [titles](#axis-titles)
- [Charts](#charts): [band around a line](#band-around-a-line),
  [bubble](#bubble-chart), [marginal histograms](#marginal-histograms),
  [density contours](#density-contours),
  [histogram](#histogram), [polar bar](#polar-bar-chart),
  [chord](#chord-chart), [gantt](#gantt-chart), [map](#map-chart),
  [lines](#lines-chart), [bullet](#bullet-chart), [stat](#stat-chart),
  [timeline](#timeline-chart), [violin](#violin-plot),
  [ridgeline](#ridgeline-plot), [icicle and flame graph](#icicle-and-flame-graph),
  [slope chart](#slope-chart-and-endpoint-labels),
  [venn diagram](#venn-diagram), [word cloud](#word-cloud),
  [sparklines in a table](#sparklines-in-a-table),
  [charts one above the other](#charts-one-above-the-other),
  [grid layout](#grid-layout),
  [hand-drawn sketch mode](#hand-drawn-sketch-mode),
  [Mermaid diagrams](#mermaid-diagrams),
  [Graphviz DOT diagrams](#graphviz-dot-diagrams),
  [Unified diagram language API](#unified-diagram-language-api),
  [DBML ER diagrams](#dbml-er-diagrams),
  [WaveDrom waveforms &amp; bitfields](#wavedrom-waveforms--bitfields),
  [svgbob ASCII diagrams](#svgbob-ascii-diagrams),
  [PlantUML subset diagrams](#plantuml-subset-diagrams),
  [C4 architecture diagrams](#c4-architecture-diagrams),
  [D2 diagrams](#d2-diagrams),
  [Source-format transpilers](#source-format-transpilers)
- [Command line](#command-line): [Markdown documents](#markdown-documents)
- [Fonts](#fonts)
- [Resource limits](#resource-limits)
- [Error codes and feature tags](#error-codes-and-feature-tags)
- [Deterministic input repair](#deterministic-input-repair)
- [Development](#development)

## Building a chart

### In Rust

```rust,no_run
use charts_rs::{
    BarChart, Margin, SeriesCategory, THEME_GRAFANA, svg_to_png
};
let mut bar_chart = BarChart::new_with_theme(
    vec![
        ("Evaporation", vec![2.0, 4.9, 7.0, 23.2, 25.6, 76.7, 135.6]).into(),
        (
            "Precipitation",
            vec![2.6, 5.9, 9.0, 26.4, 28.7, 70.7, 175.6],
        )
            .into(),
        ("Temperature", vec![2.0, 2.2, 3.3, 4.5, 6.3, 10.2, 20.3]).into(),
    ],
    vec![
        "Mon".to_string(),
        "Tue".to_string(),
        "Wed".to_string(),
        "Thu".to_string(),
        "Fri".to_string(),
        "Sat".to_string(),
        "Sun".to_string(),
    ],
    THEME_GRAFANA,
);
bar_chart.title.text = "Mixed Line and Bar".to_string();
bar_chart.legend.margin = Some(Margin {
    top: bar_chart.title.height,
    bottom: 5.0,
    ..Default::default()
});
bar_chart.series_list[2].category = Some(SeriesCategory::Line);
bar_chart.series_list[2].y_axis_index = 1;
bar_chart.series_list[2].label_show = true;

bar_chart
    .y_axis_configs
    .push(bar_chart.y_axis_configs[0].clone());
bar_chart.y_axis_configs[0].formatter = Some("{c} ml".to_string());
bar_chart.y_axis_configs[1].formatter = Some("{c} °C".to_string());

println!("{}", &bar_chart.svg().unwrap());
svg_to_png(&bar_chart.svg().unwrap()).unwrap();
```

### From JSON

Every key such a JSON document may have, for every chart — with its type,
its default and what it does — is listed in the
[JSON options reference](./json.md).

```rust,no_run
use charts_rs::{BarChart, svg_to_png};
let bar_chart = BarChart::from_json(
    r###"{
        "width": 630,
        "height": 410,
        "margin": {
            "left": 10,
            "top": 5,
            "right": 10
        },
        "title_text": "Bar Chart",
        "title_font_color": "#345",
        "title_align": "right",
        "sub_title_text": "demo",
        "legend_align": "left",
        "series_list": [
            {
                "name": "Email",
                "label_show": true,
                "data": [120.0, 132.0, 101.0, 134.0, 90.0, 230.0, 210.0]
            },
            {
                "name": "Union Ads",
                "data": [220.0, 182.0, 191.0, 234.0, 290.0, 330.0, 310.0]
            }
        ],
        "x_axis_data": [
            "Mon",
            "Tue",
            "Wed",
            "Thu",
            "Fri",
            "Sat",
            "Sun"
        ]
    }"###,
).unwrap();
println!("{}", bar_chart.svg().unwrap());
svg_to_png(&bar_chart.svg().unwrap()).unwrap();
```

### Options in Rust and in JSON

The options are the same on both paths, and this guide names them by their
JSON key. In Rust the shared ones are grouped by what they belong to —
`title`, `sub_title`, `legend`, `x_axis`, `grid`, `series`, `tooltip` — and a
JSON key is the path of the field joined with `_`:

| JSON | Rust |
|------|------|
| `"title_font_size": 18` | `chart.title.font.size = 18.0` |
| `"legend_position": "bottom"` | `chart.legend.position = Some(Position::Bottom)` |
| `"x_axis_data": [...]` | `chart.x_axis.data = vec![...]` |
| `"series_label_font_color": "#333"` | `chart.series.label.font.color = "#333".into()` |
| `"tooltip_show": true` | `chart.tooltip.show = true` |

The exceptions: `x_boundary_gap` is `x_axis.boundary_gap`, `x_axis_type` is
`x_axis.kind`, the `axis_` of the keys of a y axis is left out (`"axis_min"`
is `y_axis_configs[0].min`), and the `series` object of a heatmap is
`heatmap_series` (`series` being the options of the series, on every chart).
Every JSON key is described in the [JSON reference](./json.md).

### Runnable examples

Runnable examples live in [`examples/`](../examples); each writes an `svg` file:

```bash
cargo run --example bar       # basic bar chart
cargo run --example line      # smooth line with area fill and mark line / points
cargo run --example pie       # nightingale (rose) chart
cargo run --example sunburst  # sunburst with label formatter, ring thickness, animation
cargo run --example sankey     # sankey flow diagram (nodes auto-derived from links)
cargo run --example tree       # node-link tree with curved links (LR layout)
cargo run --example histogram  # distribution of a sample over equal-width bins
cargo run --example polar_bar  # polar bars: stacked around the circle, and rings with round caps
cargo run --example chord      # chord diagram of the flows between nodes (gradient ribbons)
cargo run --example gantt      # gantt chart: a project plan with progress, milestones and today
cargo run --example map        # map of regions (GeoJSON) colored by value, in classes
cargo run --example mermaid --features mermaid  # Mermaid diagrams (flowchart, sequenceDiagram)
```

## Output

### Images

SVG output works with the default build. Raster export is opt-in, one
feature per format: `png`, `jpeg`, `webp` and `avif` enable `svg_to_png`,
`svg_to_jpeg`, … (and their `_with_size` variants). Pick only what you need —
`avif` in particular pulls in the heavyweight `rav1e` encoder. Built-in encoders
already support 8-bit quantized PNG and JPEG/AVIF quality via
[`RasterOptions`](https://docs.rs/charts-rs) (`svg_to_*_with`); enable only
`raster` when feeding straight 8-bit RGBA pixels (`svg_to_rgba` /
`svg_to_rgba_with`) into your own external image encoder or GPU texture while
sharing the library's font database without pulling in `image`:

```toml
[dependencies]
charts-rs = { version = "2", features = ["png"] }
```

`image-encoder` is the umbrella feature that turns on all four formats.

An image is as large as its chart, or as large as asked for:

```rust,no_run
use charts_rs::{BarChart, svg_to_png_with_size, svg_to_rgba};
let chart = BarChart::from_json(
    r###"{"series_list": [{"name": "Email", "data": [120, 132, 101]}], "x_axis_data": ["Mon", "Tue", "Wed"]}"###,
).unwrap();
let svg = chart.svg().unwrap();

// Scale to exactly 800×400
let png = svg_to_png_with_size(&svg, Some(800), Some(400)).unwrap();

// Scale to width 800, preserve aspect ratio
let png = svg_to_png_with_size(&svg, Some(800), None).unwrap();

// Or get straight (width, height, rgba8) pixels for a custom encoder
let (w, h, rgba) = svg_to_rgba(&svg, Some(800), None).unwrap();
```

For multi-tenant services or bounded exports (`raster` feature), pass
[`RasterOptions`](https://docs.rs/charts-rs) to `svg_to_rgba_with`,
`svg_to_png_with`, `svg_to_jpeg_with`, `svg_to_webp_with`, or `svg_to_avif_with`
(the legacy `svg_to_rgba` / `svg_to_*` / `svg_to_*_with_size` helpers stay
unbounded on `max_pixels` for backward compatibility):

| `RasterOptions` field | Default | Meaning |
|---|---|---|
| `scale` | `1.0` | HiDPI multiplier applied after resolving `width`/`height` (`(0.0, 4.0]`) |
| `width` | `None` | Optional base width in pixels before `scale` (preserves aspect if `height` is `None`) |
| `height` | `None` | Optional base height in pixels before `scale` (preserves aspect if `width` is `None`) |
| `max_pixels` | `16_777_216` (`DEFAULT_MAX_RASTER_PIXELS`) | Pre-allocation `out_width * out_height` ceiling (`limit_exceeded` / `limit.max_pixels`) |
| `background` | `None` | Optional [`Color`](https://docs.rs/charts-rs) painted behind the SVG before rasterizing |
| `quality` | `None` | Optional quality in `0..=100` (`None` / `Some(0)`: lossless PNG, JPEG `92`, AVIF `90`, lossless WebP; `Some(1..=100)`: 8-bit palette PNG, lossy JPEG/AVIF; WebP is always lossless) |
| `avif_speed` | `None` | Optional AVIF encoder speed in `1..=10` (`1` = slowest/smallest, `10` = fastest; defaults to `9`) |

### Vector PDF

Enable the `pdf` feature (independent of `raster` and `image-encoder`) to convert any chart or diagram SVG into a pure-vector PDF document via `krilla` + `krilla-svg`:

```toml
[dependencies]
charts-rs = { version = "2", features = ["pdf"] }
```

```rust
# #[cfg(feature = "pdf")]
# {
use charts_rs::{BarChart, PdfOptions, svg_to_pdf, svg_to_pdf_with};

let chart = BarChart::from_json(
    r###"{"series_list": [{"name": "Email", "data": [120, 132, 101]}], "x_axis_data": ["Mon", "Tue", "Wed"]}"###,
)
.unwrap();
let svg = chart.svg().unwrap();

let pdf = svg_to_pdf(&svg).unwrap();
assert!(pdf.starts_with(b"%PDF-1."));

let mut opts = PdfOptions::default();
opts.scale = 0.75;
let scaled = svg_to_pdf_with(&svg, &opts).unwrap();
assert!(scaled.starts_with(b"%PDF-1."));
# }
```

`svg_to_pdf_with_size(&svg, width, height)` scales by integer point dimensions while preserving aspect ratio if only one side is given, and `svg_to_pdf_with(&svg, &PdfOptions)` exposes full page and serialization controls:

| `PdfOptions` field | Default | Meaning |
|---|---|---|
| `width` | `None` | Optional base page width in points before `scale` (preserves aspect if `height` is `None`) |
| `height` | `None` | Optional base page height in points before `scale` (preserves aspect if `width` is `None`) |
| `scale` | `1.0` | Positive finite scale multiplier applied after resolving `width`/`height` |
| `max_page_size` | `14_400.0` (`DEFAULT_MAX_PDF_PAGE_SIZE`) | Maximum allowed page width or height in points (`limit_exceeded` / `limit.max_page_size`) |
| `background` | `None` | Optional [`Color`](https://docs.rs/charts-rs) painted across the page before drawing the SVG |
| `embed_text` | `true` | Embed text as selectable PDF fonts (`true`) or outline glyphs as vector paths (`false`) |
| `filter_scale` | `4.0` | Bitmap scale multiplier used when SVG filters require rasterization |
| `compress` | `true` | Deflate-compress PDF content streams |

### Compact SVG

`chart.compact = true` (JSON `"compact": true`) writes the SVG the way an
optimizer would: no whitespace, relative path data with `h`/`v` shorthands,
grid lines and ticks merged into single paths, shared attributes hoisted onto
groups, defaults and long hex colors dropped. The picture is the same and the
file is typically 20–30% smaller. The same rewrite is available as
`charts_rs::compact_svg(&svg)` for output you already have.

### Request-scoped inline themes

For multi-tenant servers or one-off brand palettes where you must not mutate the
process-global [`add_theme`](https://docs.rs/charts-rs) registry, `"theme"` in JSON accepts an inline object with optional `"extends"` plus any [`Theme`](https://docs.rs/charts-rs) override fields. In Rust, use `resolve_theme_value` (and `resolve_dark_theme_value` for adaptive light/dark output) to populate `DiagramRenderOptions.custom_theme` and `DiagramRenderOptions.custom_dark_theme` (`Arc<Theme>`):

```rust
use std::sync::Arc;
use charts_rs::{
    DiagramLanguage, DiagramRenderOptions, render_chart_from_value, render_diagram,
    resolve_dark_theme_value, resolve_theme_value,
};

let bar_svg = render_chart_from_value(
    "bar",
    &serde_json::json!({
        "theme": { "extends": "dark", "background_color": "#0f172a" },
        "x_axis_data": ["A"],
        "series_list": [{ "name": "S", "data": [10] }]
    }),
)
.unwrap();
assert!(bar_svg.contains("#0F172A") || bar_svg.contains("#0f172a"));

let theme = Arc::new(resolve_theme_value(&serde_json::json!({
    "extends": "dark",
    "background_color": "#0f172a",
    "series_colors": ["#38bdf8", "#a855f7"]
})).unwrap());
let dark = Arc::new(resolve_dark_theme_value(&serde_json::json!({
    "extends": "dark",
    "background_color": "#020617"
})).unwrap());
let mut opts = DiagramRenderOptions::default();
opts.custom_theme = Some(theme);
opts.custom_dark_theme = Some(dark);
if cfg!(feature = "dot") {
    let svg = render_diagram(DiagramLanguage::Dot, "digraph { A -> B }", &opts).unwrap();
    assert!(svg.contains("#0F172A") || svg.contains("#0f172a"));
    assert!(svg.contains("@media (prefers-color-scheme: dark)"));
}
```

### Self-contained glyph paths (`text_as_paths`)

Set `"text_as_paths": true` in JSON (or `chart.text_as_paths = true` / `DiagramRenderOptions.text_as_paths = true`) across any core chart, `MultiChart`, or diagram language to convert every `<text>` / `<tspan>` into self-contained `<path>` outlines using the registered TTF/OTF/TTC fonts wrapped in `<g aria-label="...">` for accessibility while preserving `transform`, hover tooltip classes (`.ct-trigger` / `.ct-tip`), `role="img"`, and `<title>`. Root `font-family` attributes are omitted so clients without matching fonts render identically without fallback metrics drift.

```rust
use charts_rs::render_chart_from_value;

let svg = render_chart_from_value(
    "bar",
    &serde_json::json!({
        "text_as_paths": true,
        "title_text": "Revenue & Growth",
        "x_axis_data": ["Q1", "Q2"],
        "series_list": [{ "name": "Sales", "data": [120, 180] }]
    }),
)
.unwrap();
assert!(!svg.contains("<text"));
assert!(svg.contains(r#"aria-label="Revenue &amp; Growth""#));
```

### Adaptive light/dark SVGs (`dark_theme`)

Pass `"dark_theme": "dark"` or a color-only override object (`{"extends": "dark", "background_color": "#0b1120", ...}`) alongside your light `theme` (or `DiagramRenderOptions.dark_theme` / `resolve_dark_theme_value`) to emit a single SVG containing `@media (prefers-color-scheme: dark)` CSS classes across all 32 data charts, `MultiChart`, and all 8 diagram languages. Both light and dark themes must share identical non-color geometry and layout so SVG DOM structures align 1:1 (non-color keys inside `"dark_theme"` fail validation; incompatible registered themes return `dark_theme_incompatible`). Note that raster export (`svg_to_png` / `svg_to_jpeg` / `svg_to_webp` / `svg_to_avif`) uses `resvg`'s light-mode CSS evaluation and renders in light mode, and `@media (prefers-color-scheme: dark)` responds to OS/browser preference rather than manual webpage switches.

```rust
use charts_rs::render_chart_from_value;

let svg = render_chart_from_value(
    "bar",
    &serde_json::json!({
        "theme": "light",
        "dark_theme": { "extends": "dark", "background_color": "#0f172a" },
        "x_axis_data": ["A", "B"],
        "series_list": [{ "name": "S", "data": [10, 20] }]
    }),
)
.unwrap();
assert!(svg.contains("@media (prefers-color-scheme: dark)"));
```

### Hover tooltips (`tooltip_show`)

Set `"tooltip_show": true` in JSON (or `chart.tooltip.show = true` / `DiagramRenderOptions.tooltip_show = true`) to attach native `<title>` metadata across every chart and diagram:

- On 30 of the **32 core chart types** (including `lines`), `"tooltip_show": true` emits pure-CSS hover triggers (`.ct-trigger`), native `<title>` accessibility elements, and adjacent `.ct-tip` readout labels without requiring JavaScript (style the hover readout with `tooltip_font_size`, `tooltip_font_color`, and `tooltip_font_weight`; named `lines` flows also retain arrowhead `<title>` metadata when `tooltip_show` is `false`). Among the remaining two core charts, `stat` emits native `<title>` elements on cards when `tooltip_show` is `true` (no `.ct-tip`), and `table` does not support `tooltip_show`.
- Across all **8 diagram languages** (`mermaid`, `dot`, `dbml`, `wavedrom`, `svgbob`, `plantuml`, `c4`, `d2`), `"tooltip_show": true` emits native `<title>` tags on nodes, containers, and labeled edges (without floating `.ct-tip` text overlays and deduplicated against `<a href>` link tooltips).

### Entrance animations (`animation`)

Set `"animation": true` (or an object `{ "duration_ms": 600, "stagger_ms": 30, "easing": "ease-out" }`; legacy keys `duration` and `delay` remain supported) on any core chart, `MultiChart` (inherited by children that do not explicitly set or disable `animation`), or diagram language (`DiagramRenderOptions.animation`):

- Animations use pure CSS `@keyframes` (line series stroke-draw by precomputed arc length, bar/waterfall/bullet growth from baseline, and staggered topological/depth/chronological fade-ins with total stagger capped at `1200` ms).
- `@media (prefers-reduced-motion:reduce){*{animation:none!important}}` is automatically injected whenever animation styles are emitted.
- Because base SVG attributes represent the final resting frame (no static `opacity: 0` or `stroke-dashoffset` outside `@keyframes`), rasterizing animated SVGs with `svg_to_png` / `svg_to_rgba` yields **0-pixel difference** vs. static renders.

```rust
use charts_rs::render_chart_from_value;

let svg = render_chart_from_value(
    "bar",
    &serde_json::json!({
        "animation": { "duration_ms": 500, "stagger_ms": 40, "easing": "ease-out" },
        "tooltip_show": true,
        "x_axis_data": ["Q1", "Q2"],
        "series_list": [{ "name": "Revenue", "data": [120, 180] }]
    }),
)
.unwrap();
assert!(svg.contains("@keyframes"));
assert!(svg.contains("prefers-reduced-motion:reduce"));
assert!(svg.contains("ct-trigger"));
assert!(svg.contains("<title>"));
```

### Custom rendering backends

Every single-canvas chart exposes `chart.canvas()`, returning the laid-out
`Canvas` that `chart.svg()` serializes. A non-SVG backend (such as a native
GPU UI or HTML Canvas renderer) can draw the exact layout directly without
recomputing geometry or parsing SVG:

- `canvas.view_box()` returns the `(width, height)` coordinate space of all
  component coordinates.
- `canvas.to_components()` returns the full `Vec<Component>` in paint order,
  including top-level overlay texts (titles, subtitles, and `texts`, which
  the raw `canvas.components` field omits).
- `canvas.to_primitive_components()` expands all composite `Component::Axis`,
  `Component::Grid`, and `Component::Legend` entries in place via `.primitives()`
  into basic `Component::Line`, `Component::Rect`, `Component::Circle`, and
  `Component::Text` (carrying `Vec<TextSpan>` when inline styled runs are
  present) — call `.primitives()` directly when you only want to expand
  selected composites.
- `Component` is `#[non_exhaustive]`, so always include a wildcard `_ => {}`
  arm when matching. Multi-chart compositions (`MultiChart`), the 8 text
  diagram languages, `sketch` hand-drawn jitter, and `dark_theme` CSS
  dual-pass output operate at the SVG level rather than on a single `Canvas`.

```rust
use charts_rs::{BarChart, Component, TextSpan};

let mut chart = BarChart::new(
    vec![("Revenue", vec![120.0, 180.0, 150.0]).into()],
    vec!["Q1".into(), "Q2".into(), "Q3".into()],
);
chart.title.text = "Quarterly Revenue".to_string();

let canvas = chart.canvas().unwrap();
let (vw, vh) = canvas.view_box();
assert!(vw > 0.0 && vh > 0.0);

let flat = canvas.to_primitive_components().unwrap();
assert!(flat.iter().any(|c| matches!(c, Component::Rect(_))));
assert!(flat.iter().any(|c| {
    matches!(c, Component::Text(t) if t.text == "Quarterly Revenue" || !t.spans.is_empty() && t.spans.iter().all(|s: &TextSpan| !s.text.is_empty()))
}));
```

## Data and labels

### Null data points

Use `null` in JSON arrays to represent missing data; the chart skips rendering for those positions.

```json
{
  "series_list": [{
    "name": "Sales",
    "data": [120.0, null, 101.0, null, 90.0]
  }]
}
```

In Rust, build the series with `Option<f32>` values (`None` is a missing point):

```rust
use charts_rs::Series;
let series = Series::new_nullable(
    "Sales".to_string(),
    vec![Some(120.0), None, Some(101.0), None, Some(90.0)],
);
// or via the tuple conversion
let series: Series = ("Sales", vec![Some(120.0), None, Some(101.0)]).into();
```

The legacy `NIL_VALUE` sentinel (`Series::new` / `Vec<f32>`) still works and is treated as `None`.

### Label formatters

Formatters are supported in `series_label_formatter`, `axis_formatter`, and `value_formatter` (GaugeChart).

| Placeholder | Meaning |
|-------------|---------|
| `{c}` | Data value |
| `{a}` | Series name |
| `{b}` | Category (x-axis label) |
| `{d}` | Percentage (pie / funnel) |
| `{t}` | Thousands notation (1.2K, 5.6M) |

### Overlapping data labels

`"series_label_hide_overlap": true` drops a data label that would be printed
over another one.

### Copyright lines and watermarks

Every chart takes `texts`: lines of text written over it, wherever they are
asked for.

<p align="center">
  <img src="../asset/image/texts.png" width="60%" alt="A chart with a source, a copyright line and a watermark">
</p>

```json
{
  "texts": [
    { "text": "Source: web analytics", "left": 10, "bottom": 6, "reserve": true },
    { "text": "© 2026 Example Inc.", "right": 10, "bottom": 6, "reserve": true },
    { "text": "DRAFT", "font_size": 72, "font_color": "#00000014", "font_weight": "bold", "rotate": -25 }
  ]
}
```

- A text is placed by its distances from the edges of the chart, in pixels:
  with a `left` it starts there, with a `right` it ends there, and with
  neither it is centered; `top` and `bottom` do the same from above and from
  below. Without any of them it is in the very middle, where a watermark
  goes.
- `font_size` (12 by default), `font_color` (that of the sub-title) and
  `font_weight` are its font, and `rotate` turns it by so many degrees. A
  watermark wants a color with an alpha, such as `"#00000014"`.
- The texts are written last, over everything else, and a chart leaves no
  room for them: a watermark is meant to be over the plot. A line that is to
  be below the axis, or above the title, says `"reserve": true`, and the
  chart is drawn in what is left: a text with a `top` or a `bottom` takes a
  band across there, one with a `left` or a `right` only a band down that
  side. A table, a calendar and a multi chart are larger by that room
  instead.
- In a `MultiChart` the `texts` at the top are over the whole picture, and
  those of a child over that child.
- A theme can have `texts` too: register one with your copyright line and
  every chart of that theme carries it. The `texts` of a chart stand in for
  those of its theme (`"texts": []` for none).

```rust
use charts_rs::{BarChart, TextConfig};

let mut chart = BarChart::new(
    vec![("Email", vec![120.0, 132.0, 101.0]).into()],
    ["Mon", "Tue", "Wed"].map(String::from).to_vec(),
);
chart.texts.push(TextConfig {
    text: "© 2026 Example Inc.".to_string(),
    right: Some(10.0),
    bottom: Some(6.0),
    // below the axis, not over its labels
    reserve: true,
    ..Default::default()
});
let svg = chart.svg().unwrap();
```

## Axes

### Value and time x axes

A line or bar chart spaces its points evenly by default (a category axis).
Give the points x values and the axis becomes continuous: every point sits at
its value, so irregular samples keep their real spacing.

```json
{
  "x_axis_title": "Time (UTC)",
  "y_axis_configs": [{ "axis_title": "Temperature (°C)" }],
  "x_axis_values": ["2024-03-01 00:00", "2024-03-01 00:20", "2024-03-01 04:00", "2024-03-01 12:00"],
  "series_list": [
    { "name": "Indoor", "data": [21.5, 21.8, 20.1, 24.6] },
    { "name": "Outdoor", "x_values": ["2024-03-01 02:00", "2024-03-01 11:00"], "data": [8.2, 14.9] }
  ]
}
```

- `x_axis_values` are shared by every series; a series sampled at other
  moments carries its own `x_values`.
- Date strings (`2024-03-01`, `2024-03-01 08:30`, `2024-03-01T08:30:00+08:00`)
  make it a time axis. Numbers are plain values, or unix seconds with
  `"x_axis_type": "time"`.
- Ticks fall on round values and round times. `x_axis_min` / `x_axis_max` fix
  the range, `x_axis_formatter` formats the labels (`"{c} km"`, or a pattern
  such as `"%m-%d %H:%M"` on a time axis) and `x_axis_time_offset` (minutes
  east of UTC) shows timestamps in local time.

In Rust, set `chart.x_axis.values` (`Vec<f64>`) and, for timestamps,
`chart.x_axis.kind = AxisType::Time`.

### Axis titles

`x_axis_title` is written below the x axis; `axis_title` in a y axis config
is written along that axis.

## Charts

What takes a word of explanation; the options of every chart are in the
[JSON reference](./json.md).

### Band around a line

A line series can carry a `band`: a lower and an upper bound for each point,
with the area between them filled in the color of the series — a confidence
interval, a forecast range, a daily minimum and maximum.

```json
{
  "x_axis_data": ["Mon", "Tue", "Wed", "Thu"],
  "series_list": [{
    "name": "Forecast",
    "data": [120, 132, 128, 141],
    "band": { "lower": [116, 126, 119, 129], "upper": [124, 138, 137, 153] }
  }]
}
```

```rust
use charts_rs::{Series, SeriesBand};
let mut series: Series = ("Forecast", vec![120.0, 132.0, 128.0, 141.0]).into();
series.band = Some(SeriesBand::new(
    vec![116.0, 126.0, 119.0, 129.0],
    vec![124.0, 138.0, 137.0, 153.0],
));
```

- The band follows its line: smooth when the series is smooth, on a category,
  value or time x axis, also for the line series of a bar chart. The y axis
  makes room for the bounds.
- A `null` bound leaves a gap in the band.
- A series with a band and no `data` draws the band alone (a min–max range).
- With `tooltip_show` the tooltip of a point tells its bounds, and the points
  carry `data-lower` / `data-upper`.
- The bounds are absolute values: a band is not stacked with its series.

### Bubble chart

A scatter chart with `"bubble": true` reads its series data as `[x, y, size]`
triples and scales each circle by its size (`bubble_min_size` /
`bubble_max_size` set the radius range):

```json
{
  "bubble": true,
  "series_list": [{ "name": "Asia", "data": [12, 77, 1400, 40, 84, 125] }]
}
```

### Marginal histograms

`"marginal": {}` on a scatter chart draws the distribution of its own points:
above the plot, how the x values fall, and to the right, how the y values
fall. The bins run from the axis minimum to its maximum, so each bar is
exactly over the points it counts. The histograms use this chart's axes
and its points.

```rust
use charts_rs::{MarginalHistogram, ScatterChart};

let mut chart = ScatterChart::new(vec![
    ("Female", vec![161.2, 51.6, 167.5, 59.0, 159.5, 49.2]).into(),
    ("Male", vec![174.0, 65.6, 175.3, 71.8, 193.5, 80.7]).into(),
]);
chart.marginal = Some(MarginalHistogram {
    bin_count: 8,
    ..Default::default()
});
let _svg = chart.svg().unwrap();
```

```json
{
  "marginal": { "bin_count": 8, "size": 70 },
  "series_list": [
    {"name": "Female", "data": [161.2, 51.6, 167.5, 59, 159.5, 49.2]},
    {"name": "Male", "data": [174, 65.6, 175.3, 71.8, 193.5, 80.7]}
  ]
}
```

- `size` is the height of the top histogram and the width of the right one,
  in pixels (default 64). The plot keeps at least 40 pixels.
- `bin_count` of `0` chooses the number of bins; it is never more than 40.
- Several series share the bins and are drawn over each other, in the color
  of the series. Each side is scaled to its own tallest bar.
- A bubble is one point: its size is not a value on either axis. A missing
  coordinate is left out, and so is a point that falls outside the axis.

### Density contours

`"contour": {}` on a scatter chart draws unfilled density lines of its own
points. Each series is estimated with a Gaussian kernel, and the lines are
traced under the points in the color of the series. The contours use this
chart's axes and its points.

```rust
use charts_rs::{DensityContour, ScatterChart};

let mut chart = ScatterChart::new(vec![(
    "A",
    vec![
        1.0, 2.1, 1.4, 1.8, 0.8, 2.4, 1.6, 2.0, 1.1, 1.7, 0.9, 2.2, 1.3, 2.5, 1.2, 1.9,
    ],
)
.into()]);
chart.contour = Some(DensityContour::default());
let _svg = chart.svg().unwrap();
```

```json
{
  "contour": { "levels": 4, "grid_size": 48 },
  "series_list": [
    {"name": "A", "data": [1, 2.1, 1.4, 1.8, 0.8, 2.4, 1.6, 2, 1.1, 1.7, 0.9, 2.2, 1.3, 2.5, 1.2, 1.9]}
  ]
}
```

- `levels` of `4` (the default) draws the lines at 20%, 40%, 60% and 80% of
  the highest density. `0` is those four, and there are never more than 8.
- `grid_size` is the number of cells along each axis of the density grid
  (default 64, from 16 to 128).
- The bandwidth follows the spread of the points on each axis (Scott's
  rule). A series with fewer than 8 points on the axes draws no line.
- A bubble is one point: its size is not a coordinate. A missing coordinate
  is left out, and so is a point that falls outside the axis. On a
  logarithmic axis the density is estimated in the log of the values, so
  the lines stay over the points.

### Histogram

A `HistogramChart` takes the raw sample as the series data and counts it
into equal-width bins:

```json
{
  "x_axis_title": "Height (cm)",
  "series_list": [{ "name": "Adults", "data": [162.4, 171.0, 168.3, 175.9, 158.2, 169.7] }]
}
```

- The bins are chosen from the sample (with round edges) by default;
  `bin_width` or `bin_count` set them, and `x_axis_min` / `x_axis_max` fix
  the range.
- `"percent": true` shows the share of each sample instead of a count.
- Several series share the bins and are drawn over each other; give them
  the same `stack` name to pile them up instead.

### Polar bar chart

A `PolarBarChart` draws the bars of a bar chart on polar axes. The categories
are `x_axis_data`; series sit side by side within a category, or pile up when
they share a `stack` name.

```json
{
  "inner_radius": 30,
  "x_axis_data": ["Jan", "Feb", "Mar", "Apr"],
  "series_list": [
    { "name": "North", "stack": "total", "data": [42, 38, 51, 64] },
    { "name": "South", "stack": "total", "data": [30, 34, 40, 58] }
  ]
}
```

- By default the categories go around the circle and the bars grow outwards.
  `"category_axis": "radius"` gives every category a ring instead, and the
  bars run around the circle: by default over three quarters of it for the
  largest value on the axis (`end_angle` changes that), with `"round_cap":
  true` for rounded ends.
- `start_angle` (degrees clockwise from 12 o'clock) turns the chart,
  `inner_radius` leaves a hole in the center, `radius` limits the size and
  `category_gap` (0 to 0.9, default 0.2) sets the space between categories.
- The value axis is the first of `y_axis_configs` (`axis_min`, `axis_max`,
  `axis_split_number`, `axis_formatter`); `x_axis_hidden` / `y_axis_hidden`
  hide the category and the value labels.
- `label_show`, `colors` (a color per bar), `tooltip_show` and `animation`
  work as in a bar chart.

In Rust: `PolarBarChart::new(series_list, x_axis_data)`, then
`chart.category_axis = PolarAxis::Radius`.

### Chord chart

A `ChordChart` shows who exchanges how much with whom: the nodes are arcs of
a circle, as long as the flows through them, and every link is a ribbon
across the circle, as wide at both ends as its value.

```json
{
  "link_gradient": true,
  "links": [
    { "source": "Asia", "target": "Europe", "value": 60 },
    { "source": "Asia", "target": "Americas", "value": 45 },
    { "source": "Europe", "target": "Americas", "value": 50 }
  ]
}
```

- The nodes are derived from the names in `links`, in first-seen order;
  list them in `nodes` (`{"name": ..., "color": ...}`) to fix their order or
  their colors. A link from a node to itself is allowed.
- A ribbon takes the color of its source node, or fades to the color of its
  target with `"link_gradient": true`; `link_opacity` (default 0.5) lets the
  ribbons show through each other.
- `node_width` (default 12) is the thickness of the ring, `node_gap`
  (default 3) the gap between nodes in degrees, `start_angle` turns the
  chart and `radius` limits its size.
- The labels are the node names; `series_label_formatter` can add the flow
  (`{c}`) or the share (`{d}`), e.g. `"{b} ({d})"`. `tooltip_show` and
  `animation` work as in the other charts.

In Rust: `ChordChart::new(vec![], vec![("Asia", "Europe", 60.0).into()])`.

### Gantt chart

A `GanttChart` draws tasks as bars along a time axis:

```json
{
  "now": "2024-03-19",
  "tasks": [
    { "name": "Research", "category": "Plan", "start": "2024-03-04", "end": "2024-03-08", "progress": 1 },
    { "name": "Design", "category": "Build", "start": "2024-03-07", "end": "2024-03-22", "progress": 0.6 },
    { "name": "Sign-off", "category": "Build", "start": "2024-03-22" }
  ]
}
```

- Every task has a row of its own, named after it; tasks with the same `row`
  share one (the bookings of a room, the flights at a gate) and are named on
  their bars.
- `category` colors the tasks and makes the legend, `progress` (0 to 1) shows
  how much is done, a task without an `end` is a milestone, and `now` marks
  a moment across the chart.
- The x axis is the time axis of the line chart: `x_axis_min` /
  `x_axis_max`, `x_axis_formatter` and `x_axis_time_offset` apply, and
  `"x_axis_type": "value"` makes it an axis of plain numbers.

In Rust: `GanttChart::new(vec![("Research", start, end).into()])`, with the
times as unix seconds.

### Map chart

A `MapChart` colors the regions of a map by their values. The regions are
GeoJSON that comes with the options — the library has no map data of its own:

```json
{
  "label_show": true,
  "thresholds": [100, 300],
  "colors": ["#deebf7", "#9ecae1", "#3182bd"],
  "data": [["West", 80], ["East", 420]],
  "geo_json": { "type": "FeatureCollection", "features": [] }
}
```

- `geo_json` is a `FeatureCollection` of `Polygon` and `MultiPolygon`
  geometries (holes and islands included); `data` gives the value of a
  region by its name, the property `name` of its feature (or another one,
  with `name_property`).
- The scale is the one of the heatmap: from `min_color` to `max_color`,
  through several `colors`, or in classes (`steps`, `thresholds`); it is
  shown beside the map. A region without a value is drawn in `empty_color`.
- `projection` is `mercator` (the default) or `equirectangular`.

In Rust: `MapChart::new(MapRegion::from_geo_json(text, "name")?, data)`.

**Geo scatter and bubble overlay.** Add `points` (`MapPoint`) to plot
`(longitude, latitude)` markers over the map regions (or on their own without
`geo_json`). Point `value` scales bubble area between `point_min_size` and
`point_max_size`, `category` groups points in the top legend using the theme
palette, and `point_label_show` draws non-overlapping labels:

<p align="center">
  <img src="../asset/image/map-bubble.png" width="75%" alt="Geo bubble overlay on a choropleth map">
</p>

```rust
use charts_rs::{MapChart, MapPoint};

let mut chart = MapChart::new(vec![], vec![]);
chart.point_label_show = true;
chart.points = vec![
    MapPoint::new("Core A", 110.2, 29.7, 760.0),
    MapPoint::new("Edge B", 102.2, 25.5, 210.0),
];
let svg = chart.svg().unwrap();
assert!(svg.contains("<circle"));
assert!(svg.contains("Core A"));
```

**Named map registry (HTTP / MCP servers).** Instead of sending large GeoJSON
documents on every JSON request, preload them once at startup with
`register_geo_json` and reference them by name (`list_geo_json()` lists
registered names). Note that the files under `asset/geo/china` are in the
repository only and are not bundled into the published crate:

```rust,no_run
use charts_rs::{list_geo_json, register_geo_json, render_chart_from_json};

let geo: serde_json::Value = serde_json::from_str(
    &std::fs::read_to_string("asset/geo/china/100000_full.json").unwrap(),
)
.unwrap();
register_geo_json("china", geo).unwrap();
assert!(list_geo_json().contains(&"china".to_string()));
let svg = render_chart_from_json(
    "map",
    r#"{"geo_json": "china", "data": [["北京市", 100]]}"#,
)
.unwrap();
```

**Where to get the regions.** A real map needs a GeoJSON file of its
regions, which the library does not come with. Some places that have them:

| Source | What it has | Terms |
|---|---|---|
| [Natural Earth](https://www.naturalearthdata.com/) | The countries of the world and their states and provinces, at three levels of detail (1:10m, 1:50m, 1:110m); as GeoJSON in the `geojson` folder of [its repository](https://github.com/nvkelso/natural-earth-vector). | Public domain. |
| [geoBoundaries](https://www.geoboundaries.org/) | The administrative divisions of every country, level by level; as GeoJSON, simplified as well. | CC BY 4.0: say where the boundaries are from. |
| [GADM](https://gadm.org/) | The administrative areas of every country, several levels deep; in GeoJSON among other formats. | Free for academic and other non-commercial use; redistribution and commercial use need permission. |
| [DataV.GeoAtlas](https://datav.aliyun.com/portal/school/atlas/area_selector) | The provinces, cities and districts of China, as GeoJSON. The provinces and the cities of each are in this repository as downloaded, in [`asset/geo/china`](../asset/geo/china/README.md), with how they were got. | See the terms of the site. |

Before a file is used, it is worth a look:

- **Format.** What is read is GeoJSON with longitudes and latitudes in
  degrees, as its standard has them. A Shapefile or a TopoJSON file has to be
  converted, and coordinates in the metres of a projection turned back into
  degrees; [mapshaper](https://mapshaper.org/) does both.
- **Size.** Every point of every border is written into the SVG, so a file
  of several megabytes makes a picture of several megabytes. Simplify it to
  what a chart of a few hundred pixels can show:

  ```bash
  mapshaper provinces.shp -simplify 10% -o precision=0.001 provinces.geojson
  ```

- **Names.** `data` finds a region by its name, written exactly as in the
  file. Which property of a feature holds the name differs from source to
  source — `name`, `NAME`, `NAME_1`, `shapeName` — so look at the
  `properties` of a feature and give that key as `name_property`.
- **Terms.** The sources have terms of their own, as the table says. One
  that asks to be named can be, in a line of
  [`texts`](#copyright-lines-and-watermarks).
- **Borders.** Sources draw disputed borders differently, and some countries
  have rules for the maps that are published in them: in China a map for the
  public has to pass an official review. Check what applies before a map is
  published.

### Lines chart

A `LinesChart` draws flows from one point to another. The width of a line
is its value, between `min_width` and `max_width`. `curveness` bends each
line (`0` is straight); an arrow at the end shows the direction.

Without `geo_json` the points are on a plane. With it they are longitude
and latitude, projected like a map, and the regions are drawn underneath.

```json
{
  "curveness": 0.3,
  "lines": [
    {"name": "North", "value": 80, "from": [0, 0], "to": [40, 30]}
  ]
}
```

In Rust: `LinesChart::new(vec![((0.0, 0.0), (40.0, 30.0), 80.0).into()])`.
A fuller picture, sixteen flows over the sample country, is
`asset/lines_chart/flows.json`.

### Bullet chart

A `BulletChart` puts measures against their targets, a row each: a bar for
the value, a line across it for the target, and bands behind them for what
is poor, fair and good. Five of them take the room of one gauge, which makes
them the chart for a report of KPIs.

<p align="center">
  <img src="../asset/image/bullet.png" width="60%" alt="A bullet chart of five measures">
</p>

```json
{
  "label_show": true,
  "bullets": [
    {"name": "Done in time (%)", "value": 92, "target": 95, "ranges": [80, 90, 100], "max": 100},
    {"name": "Wait (min)", "value": 12, "target": 10, "ranges": [10, 20, 30]}
  ]
}
```

- Every row has a scale of its own, from 0 (or from below it, where a value
  is) to the first round number past its largest value, unless `min` and
  `max` say otherwise. Its ticks are round numbers.
- The bands are shades of the text color, the first one the darkest;
  `range_colors` gives them colors of their own. A measure for which less is
  better, a waiting time, wants them the other way round.
- `label_show` writes the value to the right of each row, in the format of
  `series_label_formatter`; the scales take the format of the first of
  `y_axis_configs` (`axis_formatter`), and `x_axis_hidden` leaves them out.

In Rust: `BulletChart::new(vec![("CPU", 72.0, 80.0).into()])` — a name, a
value and a target; a `Bullet` has the bands, the scale and a color as well.

### Stat chart

A `StatChart` shows headline KPIs as a row or grid of cards, each pairing a
label and large formatted figure with a directional change badge and an optional
sparkline. Leave `height` out and the chart sizes itself vertically to fit its
card rows; swap `up_color` and `down_color` for red-up / green-down
conventions.

<p align="center">
  <img src="../asset/image/stat.png" width="80%" alt="Four KPI cards">
</p>

```json
{
  "items": [
    {"label": "Revenue", "value_text": "$128.4K", "delta": 6.2, "delta_label": "vs yesterday", "sparkline": [92, 98, 105, 101, 114, 121, 128]},
    {"label": "Orders", "value": 3204, "delta": 12.5, "sparkline": [2400, 2650, 2520, 2890, 3010, 3120, 3204]}
  ]
}
```

In Rust: `StatChart::new(vec![("Orders", 3204.0).into()])` builds a chart from
labels and values; set `delta`, `unit`, `value_text`, or `sparkline` on each
`StatItem`.

### Timeline chart

A `TimelineChart` arranges time periods horizontally with colored section
bands and vertically stacked event cards beneath the axis. Long event labels
wrap automatically up to `event_max_lines` and ellipsize, and omitting
`height` sizes the canvas vertically to fit all cards.

<p align="center">
  <img src="../asset/image/timeline.png" width="80%" alt="Product roadmap timeline">
</p>

```json
{
  "periods": [
    {"label": "2024 Q1", "section": "Launch", "events": ["Beta"]},
    {"label": "2024 Q2", "section": "Launch", "events": ["GA", "1k users"]}
  ]
}
```

In Rust: `TimelineChart::new(vec![("2024", vec!["Beta"]).into()])` creates a
timeline from period labels and events; set `section` or `color` on each
`TimelinePeriod` to group milestones visually.

### Violin plot

`BoxPlotChart` draws mirrored 1D Gaussian kernel density violins when given
raw per-category samples via `violin_series` (`ViolinSeries`), or when
`"box_style": "violin"` is set on `box_series`:

<p align="center">
  <img src="../asset/image/box-plot-violin.png" width="75%" alt="API latency violin plot">
</p>

```rust
use charts_rs::{BoxPlotChart, ViolinSeries};

let chart = BoxPlotChart::new_violin(
    vec![ViolinSeries::new(
        "Latency",
        vec![vec![12.0, 14.0, 15.0, 18.0, 40.0, 42.0]],
    )],
    vec!["Search".to_string()],
);
let svg = chart.svg().unwrap();
assert!(svg.contains("<polygon"));
```

Set `"inner_box_show": false` to hide the inner IQR bar and median dot, or
`"bandwidth"` (in axis units) to override Silverman's rule of thumb.

### Ridgeline plot

Set `"box_style": "ridgeline"` (or `chart.box_style = BoxPlotStyle::Ridgeline`)
to stack smooth 1D KDE curves horizontally across categories or series, with
`"ridgeline_overlap"` (`0.0..=1.0`, default `0.5`) controlling peak overlap:

<p align="center">
  <img src="../asset/image/box-plot-ridgeline.png" width="75%" alt="Service latency ridgeline plot">
</p>

```rust
use charts_rs::{BoxPlotChart, BoxPlotStyle, ViolinSeries};

let mut chart = BoxPlotChart::new_violin(
    vec![
        ViolinSeries::new("Gateway", vec![vec![10.0, 12.0, 14.0, 16.0, 19.0]]),
        ViolinSeries::new("Checkout", vec![vec![24.0, 28.0, 31.0, 35.0, 42.0]]),
    ],
    vec!["Latency".to_string()],
);
chart.box_style = BoxPlotStyle::Ridgeline;
chart.ridgeline_overlap = 0.55;
let svg = chart.svg().unwrap();
assert!(svg.contains("<polygon"));
```

### Icicle and flame graph

Set `"layout": "icicle"` on `SunburstChart` to switch from concentric polar
rings to rectangular hierarchy bands (`"icicle_orient": "top_down"` default, or
`"bottom_up"` for flame graphs). You can pass either structured `series_data`
or `perf` / `inferno` `folded` stacks directly:

<p align="center">
  <img src="../asset/image/sunburst-icicle.png" width="49%" alt="Top-down icicle hierarchy">
  <img src="../asset/image/sunburst-flame.png" width="49%" alt="Bottom-up CPU flame graph from folded stacks">
</p>

```rust
use charts_rs::{IcicleOrient, SunburstChart, SunburstLayout};

let chart = SunburstChart::from_json(
    r#"{
        "layout": "icicle",
        "icicle_orient": "bottom_up",
        "folded": "main;parse_json 120\nmain;render_svg 180"
    }"#,
)
.unwrap();
assert_eq!(chart.layout, SunburstLayout::Icicle);
assert_eq!(chart.icicle_orient, IcicleOrient::BottomUp);
let svg = chart.svg().unwrap();
assert!(svg.contains("<rect"));
```

### Slope chart and endpoint labels

Setting `"end_label": "both"` (or `"end"` / `"start"`) on a `LineChart` labels
series directly next to their first and/or last points, turning a two-column
line chart into a slope chart with automatic vertical overlap avoidance:

<p align="center">
  <img src="../asset/image/line-slope.png" width="75%" alt="Cloud database share slope chart">
</p>

```rust
use charts_rs::{EndLabelPosition, LineChart};

let mut chart = LineChart::new(
    vec![
        ("PostgreSQL", vec![38.0, 49.0]).into(),
        ("MySQL", vec![34.0, 26.0]).into(),
    ],
    vec!["2023".to_string(), "2025".to_string()],
);
chart.end_label = EndLabelPosition::Both;
chart.end_label_formatter = Some("{a} {c}%".to_string());
chart.y_axis_hidden = true;
chart.legend.show = Some(false);
let svg = chart.svg().unwrap();
assert!(svg.contains("PostgreSQL 49%"));
```

### Venn diagram

A Venn diagram renders 1 to 3 overlapping sets and their intersection counts using
proportional (default) or equal-radius circles in the `venn.js` `{sets, value}`
format:

<p align="center">
  <img src="../asset/image/venn.png" width="60%" alt="Venn diagram of active users by platform">
</p>

```rust
use charts_rs::{VennChart, VennData};

let mut chart = VennChart::new(vec![
    VennData::from((vec!["Web"], 48.0)),
    (vec!["Mobile"], 38.0).into(),
    (vec!["CLI"], 24.0).into(),
    (vec!["Web", "Mobile"], 16.0).into(),
    (vec!["Web", "CLI"], 9.0).into(),
    (vec!["Mobile", "CLI"], 6.0).into(),
    (vec!["Web", "Mobile", "CLI"], 3.0).into(),
]);
chart.title.text = "Active Users by Platform (k)".to_string();
let svg = chart.svg().unwrap();
assert!(svg.contains("<circle"));
```

- Set `"proportional": false` to draw classic equal-radius circles instead of
  area-proportional overlaps.
- Customize fill opacity and outlines with `fill_opacity` (`0.0..=1.0`),
  `stroke_width`, `label_show`, per-region `label`, `color`, and
  `value_formatter` (`{c}` / `{t}`).
- Inputs naming 4 or more distinct sets are rejected with `out_of_range` and a
  suggestion to switch to `"table"` or `"heatmap"`.

### Word cloud

`WordCloudChart` places weighted terms along a deterministic Archimedean spiral
without overlaps (`seed` pins layout repeatability, `rotation_angles` mixes
horizontal and rotated labels, and mixed CJK + Latin strings share the same
collision solver):

<p align="center">
  <img src="../asset/image/word-cloud.png" width="75%" alt="Rust and AI systems word cloud">
</p>

```rust
use charts_rs::{WordCloudChart, WordCloudItem};

let mut chart = WordCloudChart::new(vec![
    WordCloudItem::new("Rust", 100.0),
    WordCloudItem::new("SVG", 78.0),
    WordCloudItem::new("Mermaid", 64.0),
    WordCloudItem::new("Schema", 48.0),
]);
chart.rotation_angles = vec![0.0, -90.0];
let svg = chart.svg().unwrap();
assert!(svg.contains("Rust"));
```

### Sparklines in a table

A cell of a `TableChart` that is an array of numbers is a sparkline: a
small line of the values, drawn in place of text, from the lowest at the
bottom of the cell to the highest at the top, with a dot on the last one.

<p align="center">
  <img src="../asset/image/table-sparkline.png" width="60%" alt="A table of servers with the trend of each">
</p>

```json
{
  "data": [
    ["Server", "CPU", "Last 24 hours"],
    ["api-1", "72%", [42, 45, 51, 48, 60, 66, 63, 71, 69, 74, 70, 72]],
    ["api-2", "38%", [30, 34, 31, 29, 35, 41, null, null, 37, 38]]
  ]
}
```

- Every sparkline has a scale of its own: it shows the shape of its values,
  not how they compare with those of the other rows.
- A `null` leaves a gap. `"sparkline_type": "bar"` draws a bar for each
  value instead, from 0; `sparkline_color` colors them.
- A number in a cell is written as it is, and `null` is an empty cell.

In Rust: `table.sparklines.push(TableSparkline { indexes: vec![1, 2],
values: vec![42.0, 45.0, 51.0] })`, `indexes` being the row and the column.

### Charts one above the other

A `MultiChart` stacks its children; each draws its own axes, and the plot
of each starts after the labels of its y axis — wider for the volumes of a
stock than for its prices. With `align_plots` the plots line up: they start
where the one that starts furthest in starts and end where the one that
ends furthest in ends, so that a day is in the same place in each.

<p align="center">
  <img src="../asset/image/multi-aligned.png" width="60%" alt="Prices, volumes and MACD of a month, lined up">
</p>

```json
{
  "align_plots": true,
  "child_charts": [
    {"type": "candlestick", "height": 300, "x_axis_hidden": true, "x_axis_data": ["10-01", "10-02"],
     "series_list": [{"name": "Day", "data": [100, 101.5, 99.2, 102.1, 101.5, 99.8, 99.1, 102.4]}]},
    {"type": "bar", "height": 120, "legend_show": false, "x_axis_data": ["10-01", "10-02"],
     "series_list": [{"name": "Volume", "data": [1830000, 2240000]}]}
  ]
}
```

- It works on the bar, line, candlestick, histogram, scatter, box plot and
  waterfall children that stack; one placed by `x` and `y` keeps its plot
  where its axes put it.
- It is done with `grid_left` and `grid_right`, which every one of those
  charts takes: how far in its plot starts and ends at the least. They line
  up charts that are drawn apart, too — two SVGs on one page.
- A child that wants its plot further in (its own `grid_left`) has it
  there, and the others line up with it.

The example of the gallery is `asset/multi_chart/aligned.json`: a month of
prices with their moving averages, the volumes below them and the MACD
below those. The bars of the volumes and of the MACD are red or green with
the day (`colors` of a series, a color for each bar), and the first color
of the palette, that of the candles and the bars in the legend, is a grey.

### Grid layout

Set `columns` on a `MultiChart` to arrange its children in a declarative grid
with optional `width`, `row_gap`, and `column_gap`, while each child can span
multiple columns or rows via `col_span` and `row_span`. Grid cells override each
child's `width`, `align_plots` is ignored, children with explicit `x` or `y` stay
at their fixed positions, and Mermaid diagrams wider than their cells overflow
without scaling.

<p align="center">
  <img src="../asset/image/multi-grid.png" width="75%" alt="Multi chart arranged in a two-column grid">
</p>

```json
{
  "columns": 2,
  "width": 900,
  "gap": 12,
  "child_charts": [
    {"type": "line", "col_span": 2, "height": 260, "x_axis_data": ["Mon", "Tue", "Wed"],
     "series_list": [{"name": "Web", "data": [120, 182, 191]}]},
    {"type": "pie", "height": 280, "series_list": [{"name": "Search", "data": [45]}, {"name": "Direct", "data": [28]}]},
    {"type": "bar", "height": 280, "x_axis_data": ["N", "S"], "series_list": [{"name": "Orders", "data": [180, 240]}]}
  ]
}
```

### Hand-drawn sketch mode

Set `"sketch": true` (or `{"roughness": 1.1, "seed": 7}`) in JSON, or assign
`chart.sketch = Some(SketchConfig::default())` in Rust, to render charts,
tables, `MultiChart` compositions, and Mermaid diagrams with deterministic
hand-drawn strokes and subtly sketched outlines:

<p align="center">
  <img src="../asset/image/bar-sketch.png" width="60%" alt="Hand-drawn mixed bar and line chart">
</p>

```rust
use charts_rs::{BarChart, SketchConfig};

let mut chart = BarChart::new(
    vec![("Visits", vec![120.0, 185.0, 160.0]).into()],
    vec!["Mon".into(), "Tue".into(), "Wed".into()],
);
chart.sketch = Some(SketchConfig {
    roughness: 1.1,
    seed: 7,
    font_family: None,
});
let svg = chart.svg().unwrap();
assert!(svg.starts_with("<svg"));
```

- **Inheritance & opt-out**: `MultiChart` propagates its `sketch` setting to
  children that do not explicitly configure or disable (`"sketch": false`) it.
- **Mermaid `look: handDrawn`**: inside Mermaid YAML frontmatter or
  `%%{init}%%`, set `look: handDrawn` (with optional `handDrawnSeed`); an
  explicit `"sketch": false` in JSON opts back out to crisp geometry.

### Mermaid diagrams

Enable the optional `mermaid` feature in `Cargo.toml` to render all 21 canonical Mermaid diagram types
(`flowchart` / `graph`, `sequenceDiagram`, `stateDiagram-v2` / `stateDiagram`,
`classDiagram` / `classDiagram-v2`, `erDiagram`, `mindmap`, `quadrantChart`,
`pie`, `gantt`, `sankey-beta` / `sankey`, `xychart-beta` / `xychart`,
`radar-beta` / `radar`, `treemap-beta` / `treemap`, `timeline`,
`packet-beta` / `packet`, `kanban`, `gitGraph`, `block-beta` / `block`,
`architecture-beta` / `architecture`, `journey`, and `requirementDiagram` — plus
`C4Context`..`C4Deployment` when the `c4` feature is also enabled) to pure SVG without a browser:

```toml
[dependencies]
charts-rs = { version = "2", features = ["mermaid"] }
```

```rust
# #[cfg(feature = "mermaid")]
# {
use charts_rs::{MermaidChart, THEME_DARK, mermaid_to_svg, mermaid_validate};

let flow = r#"
---
title: Checkout Pipeline
config:
  flowchart:
    curve: linear
    nodeSpacing: 60
---
flowchart LR
  accTitle: Checkout Pipeline
  accDescr: Validates cart and writes to the database
  A["`**Client** _app_`"] --> B@{ shape: diam, label: "Gateway" }
  B -->|OK| C@{ shape: doc, label: "Receipt" }
  click A href "https://example.com/docs" "Open docs" _blank
"#;

// Validate syntax and semantics (with line numbers and typo hints) before rendering.
mermaid_validate(flow).unwrap();
let svg = mermaid_to_svg(flow).unwrap();
assert!(svg.starts_with("<svg"));

// Disable emitted <a> links when rendering untrusted input (also supported in JSON via `"allow_links": false`).
let mut safe_chart = MermaidChart::new(flow);
safe_chart.allow_links = false;
assert!(!safe_chart.svg().unwrap().contains("<a href="));

let mut chart = MermaidChart::new_with_theme(
    "sequenceDiagram\n  Alice->>Bob: Hello!\n  Bob-->>Alice: Hi!",
    THEME_DARK,
);
chart.width = 720.0;
let _themed_svg = chart.svg().unwrap();
# }
```

- **Auto-sizing & scaling**: `flowchart`, `sequenceDiagram`, `stateDiagram`,
  `classDiagram`, `erDiagram`, `mindmap`, `packet-beta`, `kanban`, `gitGraph`, `block-beta`, `architecture-beta`, `journey`, and `requirementDiagram` size automatically to fit the
  diagram when `width` and `height` are `0.0`; setting either scales
  proportionally via `viewBox`.
- **Validation & diagnostics**: `mermaid_validate(source)` runs preprocessing,
  syntax parsing, and semantic checks (such as Sankey cycle detection and
  all-zero Pie validation) across all 21 diagram types, returning line-numbered
  `Error::Mermaid` diagnostics with typo suggestions (e.g. `stateDiagram-v3` ->
  `stateDiagram-v2`, or `->>` inside a flowchart).
- **Frontmatter & `%%{init}%%` config passthrough**: supports `title`,
  `config.theme` (`base` / `default` / `neutral` / `dark` / `forest`),
  `config.themeVariables` (`primaryColor`, `primaryTextColor`,
  `primaryBorderColor`, `secondaryColor`, `tertiaryColor`, `lineColor`,
  `textColor`, `titleColor`, `background`, `darkMode`, `clusterBkg`,
  `clusterBorder`, `edgeLabelBackground`, `noteBkgColor`, `noteBorderColor`,
  `noteTextColor`, plus `pie1`–`pie12`, `git0`–`git7`, `cScale0`–`cScale11`,
  `actor*`, `quadrant*`), `config.fontFamily`, `config.fontSize`, `config.look`
  (`handDrawn` / `classic`), `config.handDrawnSeed`,
  `config.flowchart.{curve, nodeSpacing, rankSpacing}` (`basis` / `linear` /
  `step`), `config.sequence.{mirrorActors, showSequenceNumbers}`, and
  `config.xyChart.showLegend`. When `theme: base` is used or only `primaryColor`
  is set, borders, headers, cluster fills, and WCAG contrast-safe node text are
  derived automatically; explicit Rust (`chart.theme_variables`) and JSON
  (`"theme_variables"`) options take precedence over frontmatter and `%%{init}%%`.
- **Edge routing**: flowchart, state, class and ER edges default to orthogonal
  routes with rounded corners. Edges leave and enter nodes through the sides
  facing the layout direction and are spread evenly along flat sides.
  `curve: basis` switches flowcharts to smooth splines (still leaving nodes
  perpendicularly); `curve: linear` keeps straight center-to-center lines;
  `curve: step` is the same as the orthogonal default.
- **Subgraph direction**: `direction TB|BT|LR|RL` inside a flowchart
  `subgraph` lays that subgraph out in its own direction as a composite block
  (nesting supported). As in Mermaid, it is ignored when an edge links one of
  the subgraph's inner nodes to the outside; edges to the subgraph itself are
  fine.
- **Accessibility & safe links**: `accTitle:` and `accDescr:` / `accDescr { ... }`
  emit `role="img"`, `aria-labelledby`, `aria-describedby`, `<title>`, and
  `<desc>` on the root `<svg>`. `click` / `link` directives in `flowchart`,
  `classDiagram`, and `stateDiagram` wrap nodes in `<a href="...">` using a
  strict protocol allowlist (`http://`, `https://`, `mailto:`, and relative
  URLs; `javascript:` / `data:` are blocked), and can be disabled globally via
  `chart.allow_links = false` or JSON `"allow_links": false`.
- **Rich syntax**: styling inherits from the active `charts-rs` theme
  (`THEME_DARK`, `THEME_SHADCN`, …) and supports `style`, `classDef`, `class`,
  `:::`, `linkStyle`, v11 `A@{ shape: doc, label: "..." }` node shapes,
  multiline Markdown strings (`` "`...`" `` with `**bold**` and `*italic*`),
  and `gantt` `excludes` / `includes` / `weekday` / `tickInterval` / `vert`
  markers.
- **Composition**: `MermaidChart` implements [`Chart`](https://docs.rs/charts-rs)
  and can be composed inside `MultiChart` (`"type": "mermaid"`).

### Graphviz DOT diagrams

Enable the optional `dot` feature in `Cargo.toml` to validate and render Graphviz DOT diagrams (`digraph` via layered Sugiyama layout and `graph` / `layout=neato|circo` via force-directed or circular layout) with zero external binaries:

```toml
[dependencies]
charts-rs = { version = "2", features = ["dot"] }
```

```rust
# #[cfg(feature = "dot")]
# {
use charts_rs::{DotChart, dot_to_svg, dot_to_svg_with_theme, dot_validate};

let src = r##"
digraph Architecture {
  rankdir=LR;
  node [shape=box, style="rounded,filled", fillcolor="#eef2ff"];
  Client -> Gateway [label="HTTPS"];
  Gateway -> Database [label="SQL"];
}
"##;

dot_validate(src).unwrap();
let svg = dot_to_svg(src).unwrap();
assert!(svg.starts_with("<svg"));

let dark_svg = dot_to_svg_with_theme(src, "dark").unwrap();
assert!(dark_svg.starts_with("<svg"));

let mut chart = DotChart::new(src);
chart.allow_links = true; // opt in if emitting safe URL/href links
assert!(chart.svg().unwrap().starts_with("<svg"));
# }
```

- **DOT coverage**: supports `strict`, `digraph` (`->`) and `graph` (`--`), scoped `graph`/`node`/`edge` default attributes, nested `subgraph cluster_*`, `rank=same|min|max|source|sink`, `record`/`Mrecord` and HTML `<table ...>` port anchors (`node:port[:compass]`), CSS/X11/HSV colors, contrast-safe labels, and `splines=ortho|spline|polyline|line|none`.
- **Safe links**: unlike Mermaid `click` links, DOT `URL`/`href` hyperlinks default to disabled (`allow_links = false`); set `allow_links = true` to wrap nodes/clusters in allowlisted `<a href="...">` links.

### Unified diagram language API

Regardless of which optional diagram features are compiled in, [`DiagramLanguage`](https://docs.rs/charts-rs), [`list_diagram_languages`](https://docs.rs/charts-rs), [`validate_diagram`](https://docs.rs/charts-rs), [`render_diagram`](https://docs.rs/charts-rs), [`render_diagram_with_limits`](https://docs.rs/charts-rs), [`diagram_to_svg`](https://docs.rs/charts-rs), and [`diagram_to_svg_with_theme`](https://docs.rs/charts-rs) are always available:

```rust
use charts_rs::{
    DiagramLanguage, DiagramRenderOptions, RenderLimits, list_diagram_languages,
    render_diagram_with_limits, validate_diagram,
};

let enabled = list_diagram_languages();
assert!(enabled.len() <= 8);
assert_eq!(DiagramLanguage::parse("puml"), Some(DiagramLanguage::PlantUml));

let src = "Table users {\n  id int [pk]\n}";
let validation = validate_diagram(DiagramLanguage::Dbml, src);
if cfg!(feature = "dbml") {
    assert!(validation.valid);
    let mut opts = DiagramRenderOptions::default();
    opts.compact = true;
    let svg = render_diagram_with_limits(
        DiagramLanguage::Dbml,
        src,
        &opts,
        &RenderLimits::default(),
    )
    .unwrap();
    assert!(svg.starts_with("<svg"));
} else {
    assert!(!validation.valid);
    assert_eq!(validation.issues[0].code, "feature_disabled");
}
```

- **Explicit language & mismatch diagnostics**: `validate_diagram` and `render_diagram` never silently switch languages; passing Mermaid input to `DiagramLanguage::Dot` or `DiagramLanguage::Dbml` returns `code: "language_mismatch"` with a `suggestion` naming the detected language.
- **Safe links by default**: `DiagramRenderOptions::default()` sets `allow_links = false` across all diagram languages so untrusted inputs never emit clickable `<a href>` tags unless opted in.
- **Recommended entrypoints for new & multi-language callers**: prefer `DiagramLanguage` + `validate_diagram` / `render_diagram_with_limits` over per-language helpers (`mermaid_to_svg`, `dot_to_svg`, etc.), as the unified API normalizes errors onto `Error::Diagram` (`code` + `suggestion`), returns structured `DiagramValidation`, and consistently defaults `allow_links` to `false`.

### DBML ER diagrams

Enable the optional `dbml` feature (`features = ["dbml"]`) to render DBML schemas (`Table`, `Ref`, `Enum`, `TableGroup`, `Project`, `Note`, `indexes`) through the shared ER diagram engine:

<p align="center">
  <img src="../asset/image/dbml-ecommerce.png" width="70%" alt="DBML e-commerce ER schema">
</p>

```rust
# #[cfg(feature = "dbml")]
# {
use charts_rs::{DbmlChart, dbml_to_svg, dbml_validate};

let src = r#"
Table users {
  id int [pk, increment]
  email varchar [unique, not null]
}
Table orders {
  id int [pk]
  user_id int [ref: > users.id]
}
"#;
dbml_validate(src).unwrap();
let svg = dbml_to_svg(src).unwrap();
assert!(svg.starts_with("<svg"));

let chart = DbmlChart::new(src);
assert!(chart.svg().unwrap().contains("orders"));
# }
```

### WaveDrom waveforms &amp; bitfields

Enable the optional `wavedrom` feature (`features = ["wavedrom"]`) to render JSON/JSON5 hardware timing waveforms (`signal`) and register bitfields (`reg`):

<p align="center">
  <img src="../asset/image/wavedrom-timing.png" width="46%" alt="WaveDrom timing waveform">
  <img src="../asset/image/wavedrom-bitfield.png" width="52%" alt="WaveDrom register bitfield">
</p>

```rust
# #[cfg(feature = "wavedrom")]
# {
use charts_rs::{WaveDromChart, wavedrom_to_svg, wavedrom_validate};

let src = r#"{
  signal: [
    { name: 'clk', wave: 'p....' },
    { name: 'req', wave: '01..0' },
    { name: 'data', wave: 'x3.x.', data: ['0x42'] }
  ]
}"#;
wavedrom_validate(src).unwrap();
let svg = wavedrom_to_svg(src).unwrap();
assert!(svg.starts_with("<svg"));

let chart = WaveDromChart::new(src);
assert!(chart.svg().unwrap().contains("0x42"));
# }
```

### svgbob ASCII diagrams

Enable the optional `svgbob` feature (`features = ["svgbob"]`) to convert ASCII and Unicode box-and-arrow diagrams directly into crisp vector SVG:

<p align="center">
  <img src="../asset/image/svgbob-architecture.png" width="65%" alt="svgbob ASCII architecture diagram">
</p>

```rust
# #[cfg(feature = "svgbob")]
# {
use charts_rs::{SvgbobChart, svgbob_to_svg, svgbob_validate};

let src = "+--------+     +--------+\n| Client | --> | Server |\n+--------+     +--------+";
svgbob_validate(src).unwrap();
let svg = svgbob_to_svg(src).unwrap();
assert!(svg.starts_with("<svg"));

let mut chart = SvgbobChart::new(src);
chart.allow_links = false;
assert!(chart.svg().unwrap().contains("Server"));
# }
```

### PlantUML subset diagrams

Enable the optional `plantuml` feature (`features = ["plantuml"]`) to validate and render PlantUML sequence, class/object, modern activity (`start`, `:action;`, `if/else/endif`, `fork`, `|swimlane|`), state, component/deployment/usecase, `@startmindmap`, `@startwbs`, and `@startgantt` diagrams:

<p align="center">
  <img src="../asset/image/plantuml-sequence.png" width="51%" alt="PlantUML sequence diagram">
  <img src="../asset/image/plantuml-class.png" width="47%" alt="PlantUML class diagram">
</p>

```rust
# #[cfg(feature = "plantuml")]
# {
use charts_rs::{
    DiagramSeverity, PlantUmlChart, plantuml_to_svg, plantuml_validate,
    plantuml_validate_with_warnings,
};

let src = "@startuml\nskinparam sequenceArrowThickness 2\nAlice -> Bob : Hello\nBob --> Alice : Hi\n@enduml";
plantuml_validate(src).unwrap();
let diag = plantuml_validate_with_warnings(src);
assert!(diag.valid);
assert!(diag.issues.iter().any(|i| i.severity == DiagramSeverity::Warning));

let svg = plantuml_to_svg(src).unwrap();
assert!(svg.starts_with("<svg"));
assert!(PlantUmlChart::new(src).svg().unwrap().contains("Alice"));
# }
```

- **Security & subset boundary**: local-file and URL `!include` directives and general preprocessor macros (`!define`, `!procedure`, `!if`, `!foreach`) are rejected with line-numbered `Error::Diagram`. Non-allowlisted `skinparam` directives emit `DiagramSeverity::Warning` while keeping `valid: true`.
- **PlantUML C4 integration**: when both `plantuml` and `c4` features are enabled, `!include <C4/C4_*>` and C4 stdlib macros (`Person`, `System`, `Container`, `Rel`, etc.) inside `@startuml` route automatically through the shared C4 engine.

### C4 architecture diagrams

Enable the optional `c4` feature (`features = ["c4"]`) to render C4 context, container, component, dynamic, and deployment diagrams from **Structurizr DSL**, **Mermaid C4** (`C4Context`..`C4Deployment`), or **PlantUML C4**:

<p align="center">
  <img src="../asset/image/c4-structurizr.png" width="75%" alt="C4 container diagram from Structurizr DSL">
</p>

```rust
# #[cfg(feature = "c4")]
# {
use charts_rs::{C4Chart, c4_to_svg, c4_validate};

let src = r#"
workspace {
  model {
    user = person "Customer"
    api = softwareSystem "Order API"
    user -> api "Places orders" "HTTPS"
  }
  views {
    systemContext api {
      include *
      autoLayout lr
    }
  }
}
"#;
c4_validate(src).unwrap();
let svg = c4_to_svg(src).unwrap();
assert!(svg.starts_with("<svg"));
assert!(C4Chart::new(src).svg().unwrap().contains("Order API"));
# }
```

### D2 diagrams

Enable the optional `d2` feature (`features = ["d2"]`) to render declarative D2 architecture diagrams, nested containers, 21 node shapes, `sql_table`, `class` boxes, and `style.*` customization:

<p align="center">
  <img src="../asset/image/d2-architecture.png" width="85%" alt="D2 nested container architecture diagram">
</p>

```rust
# #[cfg(feature = "d2")]
# {
use charts_rs::{D2Chart, d2_to_svg, d2_validate};

let src = "direction: right\nweb: Web App\napi: API Gateway\ndb: Postgres { shape: cylinder }\nweb -> api: HTTPS\napi -> db: SQL";
d2_validate(src).unwrap();
let svg = d2_to_svg(src).unwrap();
assert!(svg.starts_with("<svg"));

let mut chart = D2Chart::new(src);
chart.allow_links = false;
assert!(chart.svg().unwrap().contains("Postgres"));
# }
```

### Source-format transpilers

Enable the optional `sources` feature (`features = ["sources"]`) to deterministically convert 10 structured engineering artifacts into Mermaid or Graphviz DOT source text (`convert_source` and `convert_source_with_limits` never emit SVG directly; `convert_and_render_source` and `convert_and_render_source_with_limits` also require the target diagram backend feature `mermaid` or `dot`, e.g. `features = ["sources", "mermaid"]`):

| Format (`SourceFormat`) | Slug | Target Language &amp; Diagram |
|---|---|---|
| `SqlDdl` | `sql_ddl` | Mermaid `erDiagram` |
| `MarkdownOutline` | `markdown_outline` | Mermaid `mindmap` |
| `Json` | `json` | Mermaid `mindmap` |
| `OpenApi` | `open_api` | Mermaid `classDiagram` |
| `JsonSchema` | `json_schema` | Mermaid `classDiagram` |
| `GraphqlSdl` | `graphql_sdl` | Mermaid `classDiagram` |
| `Protobuf` | `protobuf` | Mermaid `classDiagram` |
| `CargoMetadata` | `cargo_metadata` | Graphviz DOT `digraph` |
| `GoModGraph` | `go_mod_graph` | Graphviz DOT `digraph` |
| `PackageLock` | `package_lock` | Graphviz DOT `digraph` |

```rust
# #[cfg(feature = "sources")]
# {
use charts_rs::{
    DiagramLanguage, DiagramRenderOptions, SourceFormat, convert_and_render_source,
    convert_source, list_source_formats,
};

assert_eq!(list_source_formats().len(), 10);
let ddl = "CREATE TABLE users (id INT PRIMARY KEY);\nCREATE TABLE posts (id INT PRIMARY KEY, user_id INT REFERENCES users(id));";
let converted = convert_source(SourceFormat::SqlDdl, ddl).unwrap();
assert_eq!(converted.language, DiagramLanguage::Mermaid);
assert!(converted.source.contains("erDiagram"));

if cfg!(feature = "mermaid") {
    let (_conv, svg) = convert_and_render_source(
        SourceFormat::SqlDdl,
        ddl,
        &DiagramRenderOptions::default(),
    )
    .unwrap();
    assert!(svg.starts_with("<svg"));
}
# }
```

## Command line

Install the standalone `charts-rs` binary (requires no Node.js or headless browser; `--features cli` enables all 8 diagram languages, `sources`, `image-encoder`, and `pdf`, while minimal builds such as `--no-default-features --features mermaid` or `--features "mermaid,png"` are also supported):

```sh
cargo install charts-rs --features cli
```

Common tasks — rendering Mermaid diagrams, JSON charts, piping over stdin/stdout, and validating in CI:

```sh
# Render a Mermaid file to a 2x scaled PNG with the dark theme
charts-rs -i flow.mmd -o flow.png -t dark -s 2

# Render a JSON chart document ("type": "bar", etc.) to SVG
charts-rs -i chart.json -o chart.svg

# JSON document without a top-level "type" key
charts-rs -i metrics.json --type line -o metrics.png

# Stream Mermaid or JSON from stdin to stdout
cat a.mmd | charts-rs -i - -o - > a.svg

# Validate one or more inputs without writing files (prints line numbers on error)
charts-rs --check docs/*.mmd
```

Run `charts-rs --help` for the full flag list (`-i`/`--input`, `-o`/`--output`, `-e`/`--outputFormat`, `--type`, `--language`, `--source-format`, `--check`, `-t`/`--theme`, `-w`/`--width`, `-H`/`--height`, `-b`/`--backgroundColor`, `-s`/`--scale`, `--quality`, `-c`/`--configFile`, `--font`, `--font-family`, `-q`/`--quiet`, `--list-types`, `--list-languages`, `--list-themes`).

- **Input & output detection**: `.mmd`/`.mermaid` files are treated as Mermaid; `.dot`/`.gv` as Graphviz DOT; `.dbml` as DBML; `.wavedrom` as WaveDrom; `.puml`/`.plantuml`/`.iuml`/`.pu` as PlantUML; `.dsl`/`.c4` as C4; `.d2` as D2; `.bob`/`.svgbob` as svgbob; `.json` as JSON (`--type` sets the chart type when the document has no `"type"` key; pass `--language wavedrom` for WaveDrom `.json` files); `--source-format <fmt>` transpiles structured input (`sql_ddl`, `markdown_outline`, `json`, `open_api`, `json_schema`, `graphql_sdl`, `protobuf`, `cargo_metadata`, `go_mod_graph`, `package_lock`) before rendering; `-` (stdin) and unknown extensions parse as JSON when trimmed text starts with `{`, as DOT when the first non-comment statement matches `[strict] digraph` or `[strict] graph [id]? {`, and otherwise as Mermaid (unless `--language` is passed). Without `-o`, files write to `<input>.<ext>` (such as `flow.mmd.svg`), while stdin writes to stdout. Output format comes from `-e` first, then the extension of `-o` (`.svg`, `.pdf`, `.png`, `.jpg`/`.jpeg`, `.webp`, `.avif`).
- **Option precedence**: `-c` config object < input document < CLI flags. Top-level CLI overrides (`-t`, `-w`, `-H`, `-b`/`--backgroundColor`, `--font-family`) work for every `charts-rs` chart type as well as all 8 diagram languages.
- **Exit status**: `0` on success, `1` on invalid input, validation failure, render error or IO error, and `2` on CLI usage errors.
- **Differences from `mmdc`**: `-t`/`--theme` selects `charts-rs` themes (`--list-themes`), with `default` mapped to `light`; `-c` merges `charts-rs` JSON chart options rather than Mermaid JS config (use YAML frontmatter or `%%{init}%%` inside `.mmd` files for Mermaid settings); `--watch`, prebuilt binaries / Homebrew / Docker, `-C` CSS, and `-p` puppeteer config are not included. Passing `-o out.pdf` or `-e pdf` exports vector PDF (`-s` scales the PDF page dimensions), and Markdown mode supports `-e pdf` for external PDF assets.

### Markdown documents

Passing a `.md` or `.markdown` input scans fenced code blocks tagged with `mermaid` (`mermaid`), `dot` / `graphviz` (`dot`), `dbml` (`dbml`), `wavedrom` (`wavedrom`), `svgbob` / `bob` (`svgbob`), `plantuml` / `puml` (`plantuml`), `c4` / `structurizr` (`c4`), `d2` (`d2`), `charts-rs`, or `chart` (JSON documents with a top-level `"type"` key) whenever the corresponding feature is enabled. Other languages and outer nested fences (such as a four-backtick block containing a triple-backtick example) are left untouched:

```sh
# Render chart blocks to content-hashed SVG files next to out/README.md
charts-rs -i README.md -o out/

# Put raster PNG images in out/img/ (relative to the output Markdown file)
charts-rs -i README.md -o out/ -a img -e png

# Embed rendered SVGs inline in the output Markdown, or write inline SVG to stdout
charts-rs -i README.md --inline -o README.rendered.md
charts-rs -i README.md -o - > README.rendered.md

# Validate every chart block in Markdown files with absolute line numbers
charts-rs --check docs/*.md
```

- **Caching & output**: external filenames are `<chart_type>-<hash>.<ext>`, hashed from the chart type, resolved options, library version, and any non-default `MarkdownOptions` `scale`, `quality`, or `font_salt`. If an image file already exists at the destination path, rendering is skipped (`cached`). To avoid accidental data loss, `-o` refuses to overwrite the input Markdown file.
- **Per-block limits & error handling**: pass `MarkdownOptions::limits` (`Option<RenderLimits>`) to bound every block against untrusted inputs. Invalid blocks do not abort processing; each failing block is kept verbatim preceded by an HTML diagnostic comment (`<!-- charts-rs: line N: ... -->`) and reported with its 1-based line number in the Markdown file, exiting with status `1`.

From Rust without performing filesystem IO, call [`render_markdown`](https://docs.rs/charts-rs):

```rust
use charts_rs::{MarkdownOptions, render_markdown};

let md = r#"
# Report

~~~charts-rs
{"type": "bar", "series_list": [{"name": "A", "data": [10, 20]}], "x_axis_data": ["X", "Y"]}
~~~
"#;

let out = render_markdown(md, &MarkdownOptions::default());
assert!(out.issues.is_empty());
assert!(out.markdown.contains("<svg"));
```

## Fonts

```rust,no_run
use charts_rs::{DEFAULT_FONT_DATA, add_font_buffers, add_font_files, add_fonts};

// From files on disk (moves Vec<u8> buffers directly, zero extra copy):
add_font_files(["path/to/Regular.otf", "path/to/Bold.otf"]).unwrap();

// Or move owned buffers you already hold:
let buf = std::fs::read("path/to/font.ttf").unwrap();
add_font_buffers([buf]).unwrap();

// Or borrow static/embedded slices:
add_fonts(&[DEFAULT_FONT_DATA]).unwrap();
```

A font is known by the names of its family, in every language it gives them
in: `"font_family": "PingFang SC"` and `"苹方-简"` are the same font. Every
face of a collection (`.ttc`) is registered, and text is measured with the
regular face of a family. `get_font_families()` lists the names. Duplicate font
buffers are deduplicated by content so repeated calls do not keep extra copies
in memory, and both the raster (`raster` feature / `svg_to_rgba`) and PDF (`pdf` feature / `svg_to_pdf`) pipelines share
the same underlying font bytes via `Arc`.

A `font_family` that is not registered is still written to the SVG (the
viewer resolves it), but text is measured with the default font.

A font is kept as its bytes and its glyphs are read as text is measured with
them, so a large CJK font costs no more memory than its file.

**Server / HTTP deployment.** When serving charts with CJK text, preload fonts
once at startup via `add_font_files` / `add_font_buffers` (or use `svg_to_rgba`
if your service runs its own encoder so it shares the same font database) and
expose `get_font_families()` to clients or MCP tools. Without loaded CJK fonts,
text width measurement falls back to `Roboto` (producing inaccurate label
spacing) and raster export (`png`, etc.) may render missing glyphs.

## Resource limits

When rendering untrusted JSON, diagram DSLs, or structured source inputs in a multi-tenant service or MCP server, pass a [`RenderLimits`](https://docs.rs/charts-rs) to the bounded APIs (`validate_chart_json_with_limits`, `render_chart_from_json_with_limits`, `render_chart_from_value_with_limits`, `validate_diagram_with_limits`, `render_diagram_with_limits`, `convert_source_with_limits`, `convert_and_render_source_with_limits`, and `MarkdownOptions::limits`), [`RasterOptions`](https://docs.rs/charts-rs) to `svg_to_*_with`, and [`PdfOptions`](https://docs.rs/charts-rs) to `svg_to_pdf_with`.

Un-limited entry points (`render_chart_from_json`, `render_diagram`, `convert_source`, `<Chart>::svg`, and `svg_to_png`) intentionally retain each backend's legacy bounds so existing callers are never tightened.

```rust
use charts_rs::{
    DiagramLanguage, RenderLimits, render_chart_from_value_with_limits,
    validate_chart_json_with_limits, validate_diagram_with_limits,
};

let mut limits = RenderLimits::default();
limits.max_nodes = 2;
limits.max_svg_bytes = 256 * 1024;

let doc = serde_json::json!({
    "nodes": [{"name": "A"}, {"name": "B"}, {"name": "C"}],
    "links": [{"source": "A", "target": "B"}]
});
let issues = validate_chart_json_with_limits("graph", &doc, &limits).unwrap();
assert_eq!(issues[0].code, "limit_exceeded");
assert_eq!(issues[0].feature, Some("limit.max_nodes"));

assert!(render_chart_from_value_with_limits("graph", &doc, &limits).is_err());

if cfg!(feature = "dot") {
    let val = validate_diagram_with_limits(
        DiagramLanguage::Dot,
        "digraph G { A -> B; B -> C; }",
        &limits,
    );
    assert!(!val.valid);
    assert_eq!(val.issues[0].code, "limit_exceeded");
    assert_eq!(val.issues[0].feature, Some("limit.max_nodes"));
}
```

### Default `RenderLimits` & field mapping

| Field | Default | What it bounds |
|---|---|---|
| `max_json_bytes` | `1 MiB` (`1_048_576`) | JSON chart payloads & JSON `sources` (`json`, `open_api`, `json_schema`, `cargo_metadata`, `package_lock`) |
| `max_canvas_side` | `8192.0` | Chart or diagram `width` and `height` in pixels |
| `max_data_points` | `100_000` | Total elements across all JSON arrays (also caps `apply_stack_percent` index vector length) |
| `max_*_source` | `64 KiB` (`65_536`) | Embedded `source` string inside JSON `mermaid` / `dot` / `dbml` / `wavedrom` / `svgbob` / `c4` / `plantuml` / `d2` charts |
| `max_diagram_source` | `64 KiB` (`65_536`) | Standalone diagram source (`validate_diagram_with_limits` / `render_diagram_with_limits`) and non-JSON `sources` (`sql_ddl`, `markdown_outline`, `graphql_sdl`, `protobuf`, `go_mod_graph`) |
| `max_nodes` | `2_000` | Nodes / participants / entities / blocks / tasks / tree nodes / words / bins / pixels-per-cell budget (accumulated across `multi` child charts) |
| `max_edges` | `8_000` | Edges / transitions / relations / refs / non-border svgbob connectors / DBML columns + refs (accumulated across `multi` child charts) |
| `max_nesting_depth` | `64` | Hierarchical container, subgraph, composite state, boundary, signal group, JSON5/JSON tree, and DDL/SDL/Proto nesting |
| `max_layout_work` | `2_000_000` | Deterministic integer step budget (never wall-clock): early-stop on iterative layout/placement, `limit_exceeded` on constructive KDE/chord/svgbob work |
| `max_svg_bytes` | `16 MiB` (`16_777_216`) | Final emitted SVG string byte length across `*_with_limits` renderers |

Backend-specific resource mappings:

| Domain / Language | `max_nodes` | `max_edges` | `max_nesting_depth` | `max_layout_work` behavior |
|---|---|---|---|---|
| **Data charts & `MultiChart`** | `graph` / `sankey` / `chord` nodes, `tree` / `treemap` / `sunburst` (`series_data` & `folded` lines/trie nodes), `word_cloud` valid words, `venn` entries/sets, `histogram` bins (summed across `multi` children; measurement passes do not double-count) | `graph` / `sankey` / `chord` links (summed across `multi`) | Recursive JSON, `series_data` tree & `folded` stack depth | Iterative force (`graph`) / relaxation (`sankey`, `venn`) / spiral (`word_cloud`) stop early and render; constructive `scatter` 2D KDE, `box_plot` violin/ridgeline 1D KDE, and `chord` abort with `limit_exceeded` |
| **`sources` (10 formats)** | Unique packages / tables / types / classes / modules / outline items / JSON values (`cargo_metadata`, `package_lock`, `go_mod_graph`, `sql_ddl`, `open_api`, `json_schema`, `graphql_sdl`, `protobuf`, `markdown_outline`, `json`) | Deduplicated FKs / dependencies / associations / outline links | JSON depth, bracketed types, nested Protobuf messages, outline hierarchy | Deterministic O(V + E) transpilation |
| **`mermaid` (21 types)** | Nodes, participants, boxes, states, classes, entities, commits (`gitGraph` capped at `min(max_nodes, 2000)`), blocks, services/groups, points, slices, tasks, journey steps/actors, requirements/elements | Edges, messages, transitions, relations, links, `after` dependencies, requirement relationships | `subgraph`, frame (`alt`/`loop`/etc.), composite state, `namespace`, nested `block`, `architecture` group chain, `mindmap` / `treemap` depth, `journey` sections, `requirementDiagram` elements | Sugiyama (`flowchart`/`state`/`class`/`er`/`requirementDiagram`) & port/Hanan routers (`architecture`/`block`) stop early and render cleanly with deterministic L/Z fallbacks |
| **`dot`** | Declared/referenced graph nodes | Directed/undirected edges | Nested `subgraph` scope depth & HTML `<...>` label nesting | Sugiyama (`digraph`) & force boxes (`graph` / `neato`) stop optimization early and render deterministically |
| **`plantuml`** | Participants, boxes, classes, notes, namespaces, states, activity/component nodes, mindmap/WBS nodes, Gantt tasks | Messages, relations, transitions, activity edges, mindmap links, Gantt dependencies | Frames (`alt`/`loop`/box), packages/namespaces, composite states, activity control blocks (`if`/`while`/`repeat`/`fork`), mindmap depth | Sugiyama & deterministic layout passes stop optimization early and render |
| **`dbml`** | `Table`, `Enum`, `TableGroup`, top-level `Note`, plus undeclared stub tables | Table columns + inline `[ref: ...]` and standalone `Ref` relationships | `{ ... }` block depth (`Table`/`indexes`/`Note`) and type/setting delimiters | Sugiyama ER layout stops optimization early and renders |
| **`c4`** | Elements + boundaries across Structurizr DSL, Mermaid C4, and PlantUML C4 | Relationships (including deployment instance lifting cap) | Boundary / Structurizr model block nesting depth | Sugiyama C4 layout stops optimization early and renders |
| **`d2`** | Nodes + containers | Edges (expanded chains count each hop) | Combined `{ ... }` block & dotted-path (`a.b.c`) container depth | Sugiyama container layout stops optimization early and renders |
| **`wavedrom`** | Signal lanes (also `MAX_SIGNAL_LANES = 512`), `reg` fields, and `lanes * max_eff_cycles <= max_nodes * 16` | Signal `edge` arrows | Signal group nesting depth & JSON5 container nesting | Deterministic single-pass waveform/register layout |
| **`svgbob`** | Shapes (`boxes + polygons + markers`) and `rows * cols <= max_nodes * 40` | Non-box-border line segments + arcs | Flat grid | Constructive cell classification and geometry extraction abort with `limit_exceeded` (`limit.max_layout_work`) |

## Error codes and feature tags

`charts-rs` treats machine-readable error codes (`ValidationIssue::code`, `DiagramIssue::code`, `Error::code()`) and construct/limit `feature` tags (`ValidationIssue::feature`, `DiagramIssue::feature`) as a semver-governed contract for hosted APIs and MCP servers:

- Adding a new code or feature tag is a **minor** change.
- Deleting or renaming an existing code or feature tag is a **major** breaking change.
- When an unsupported diagram construct is implemented in a later release, its tag stays in [`feature_tags()`](https://docs.rs/charts-rs) with `retired_in` set so historical telemetry and parsers never break.

```rust
use charts_rs::{error_codes, feature_tags, validate_chart_json};

assert!(error_codes().iter().any(|c| c.code == "limit_exceeded"));
assert!(feature_tags().iter().any(|t| t.tag == "mermaid.journey"));

let doc = serde_json::json!({ "width": -10 });
let issues = validate_chart_json("bar", &doc).unwrap();
assert_eq!(issues[0].code, "out_of_range");
```

### Error codes

| Code | Category | Description |
|---|---|---|
| `ambiguous_diagram` | diagram | WaveDrom input contains both `signal` and `reg` root keys or ambiguous mode. |
| `c4_syntax` | validation | C4 diagram `source` failed syntax validation inside chart JSON validation. |
| `d2_syntax` | validation | D2 diagram `source` failed syntax validation inside chart JSON validation. |
| `dark_theme_incompatible` | core | Light and dark passes produced incompatible geometry or SVG DOM trees for `dark_theme`. |
| `dbml_syntax` | validation | DBML diagram `source` failed syntax validation inside chart JSON validation. |
| `dot` | diagram | Graphviz DOT parser or renderer error returned from `Error::Dot`. |
| `dot_syntax` | validation | Graphviz DOT `source` failed syntax validation inside chart JSON validation. |
| `duplicate_id` | diagram | Duplicate element or boundary identifier in a C4 diagram. |
| `empty_diagram` | diagram | Diagram parsed cleanly into zero renderable elements or lanes. |
| `empty_input` | diagram | Input string is empty or contains only whitespace/comments. |
| `feature_disabled` | diagram | Requested diagram language or integration requires an uncompiled Cargo feature. |
| `font_not_found` | core | Requested font family is missing from the font registry. |
| `grid_too_large` | diagram | svgbob ASCII grid dimensions or byte size exceed bounds. |
| `ignored_skinparam` | diagram | Non-allowlisted PlantUML `skinparam` directive was ignored with a warning. |
| `image_encode` | raster | Raster image encoder (`png`/`jpeg`/`webp`/`avif`) failed. |
| `image_raw` | raster | RGBA pixel buffer length does not match target image dimensions. |
| `image_size` | raster | Raster target width or height is zero or invalid. |
| `invalid_bitfield` | diagram | WaveDrom register `reg` field definition or bit width is invalid. |
| `invalid_cargo_metadata` | source | `cargo metadata` JSON is missing required workspace or package fields. |
| `invalid_character` | diagram | svgbob input contains disallowed control characters. |
| `invalid_color` | validation | Color value is not a valid hex string, CSS `rgb()`/`rgba()`, or named color. |
| `invalid_config` | diagram | WaveDrom `config` object contains invalid properties or values. |
| `invalid_constraint` | diagram | D2 `sql_table` or `class` member constraint is not supported. |
| `invalid_data` | diagram | WaveDrom `data` array or wave data mapping is malformed. |
| `invalid_dimensions` | diagram | svgbob computed SVG canvas dimensions are zero or non-finite. |
| `invalid_direction` | diagram | D2 `direction` value is not one of `up`, `down`, `left`, `right`. |
| `invalid_edge` | diagram | WaveDrom `edge` specification has an invalid operator or node label. |
| `invalid_enum` | validation | JSON string value is outside the allowed enumeration for that field. |
| `invalid_group` | diagram | WaveDrom signal group nesting or array structure is invalid. |
| `invalid_json` | source | JSON-based source-format input failed `serde_json` parsing. |
| `invalid_openapi` | source | OpenAPI JSON document is missing expected version or schema objects. |
| `invalid_option` | diagram | Diagram render option (such as `width` or `height`) is non-finite or negative. |
| `invalid_package_lock` | source | npm `package-lock.json` is malformed or missing dependency metadata. |
| `invalid_root` | diagram | WaveDrom root JSON5 value is not an object. |
| `invalid_schema` | source | JSON Schema root document is not a valid schema object. |
| `invalid_shape` | diagram | D2 `shape` property value is outside the supported shape set. |
| `invalid_style` | diagram | D2 `style.*` property key or value is invalid or unsupported. |
| `invalid_type` | validation | JSON or WaveDrom field has an unexpected value type. |
| `invalid_wave_token` | diagram | WaveDrom `wave` waveform string contains an unrecognized cycle character. |
| `io` | core | Underlying filesystem I/O error (for example reading a font file). |
| `json` | core | Malformed JSON syntax (`serde_json::Error`). |
| `language_mismatch` | diagram | Input syntax clearly belongs to a different `DiagramLanguage` than requested. |
| `legacy_activity_unsupported` | diagram | PlantUML legacy `(*) -->` activity syntax is outside the supported subset. |
| `limit_exceeded` | validation | Input, structural, layout, output, or raster pixel bound was exceeded. |
| `mermaid` | diagram | Mermaid parser or renderer error returned from `Error::Mermaid`. |
| `mermaid_syntax` | validation | Mermaid `source` failed syntax validation inside chart JSON validation. |
| `missing_diagram_body` | diagram | WaveDrom root object contains neither `signal` nor `reg`. |
| `missing_required` | validation | Required JSON field is missing or null. |
| `nesting_limit` | diagram | Input nesting depth (such as WaveDrom JSON5 nesting) exceeded limit. |
| `no_definitions` | source | Schema input (`graphql_sdl`/`json_schema`/`protobuf`) defines no types. |
| `no_outline_items` | source | Markdown outline contains no headings or list items to transpile. |
| `no_packages` | source | Dependency graph input contains no packages. |
| `no_schemas` | source | OpenAPI document contains no `components.schemas` or `definitions`. |
| `no_tables` | source | SQL DDL input contains no `CREATE TABLE` statements. |
| `out_of_range` | validation | Numeric JSON field is outside its valid bounds. |
| `params` | core | Invalid chart parameter, unknown chart type, or JSON limit error. |
| `parse_font` | core | Font binary failed `ttf-parser` header/table parsing. |
| `pdf_encode` | pdf | Vector PDF export (`svg_to_pdf*`) failed while parsing SVG or serializing PDF. |
| `plantuml_syntax` | validation | PlantUML `source` failed syntax validation inside chart JSON validation. |
| `svg_parse` | raster | SVG markup failed `usvg` parsing prior to rasterization. |
| `svgbob_syntax` | validation | svgbob `source` failed syntax validation inside chart JSON validation. |
| `syntax_error` | diagram | Diagram or source input failed syntactic parsing. |
| `unbalanced_brace` | diagram | C4 Structurizr or macro input has unmatched `{` or `}` delimiters. |
| `undefined_node` | diagram | WaveDrom `edge` references an undeclared node glyph. |
| `unknown_edge` | diagram | D2 edge declaration references an invalid or malformed endpoint. |
| `unknown_element` | diagram | C4 relationship or view references an undeclared element identifier. |
| `unknown_field` | validation | JSON or WaveDrom object contains an unrecognized field key. |
| `unknown_map` | validation | `geo_json` string names a map not registered with `register_geo_json`. |
| `unknown_theme` | validation | `theme` names a theme not built in or registered with `add_theme`. |
| `unrenderable_grid` | diagram | svgbob input produced no renderable geometric elements. |
| `unsafe_import` | diagram | D2 external `@import` or `@file` directive was rejected for sandbox safety. |
| `unsafe_include` | diagram | Local filesystem or URL `!include` / `extends` directive was rejected. |
| `unsupported_preprocessor` | diagram | General PlantUML preprocessor directive (`!define`, `!if`, etc.) is unsupported. |
| `unsupported_skin` | diagram | WaveDrom `config.skin` value is not in the supported skin set. |
| `unsupported_syntax` | diagram | Valid diagram construct lies outside the declared supported subset. |
| `wavedrom_syntax` | validation | WaveDrom `source` failed syntax validation inside chart JSON validation. |
| `yaml_unsupported` | source | YAML OpenAPI input was rejected because `open_api` accepts JSON only. |

### Feature tags

| Tag | Domain | Description |
|---|---|---|
| `c4.unsafe_include` | c4 | External C4 `!include` or Structurizr `workspace extends` reference rejected. |
| `c4.unsupported_syntax` | c4 | C4 Structurizr or macro directive outside the supported static subset. |
| `c4.unsupported_view` | c4 | Structurizr view statement outside the supported view types. |
| `chart.feature_disabled` | chart | Chart or diagram language requires an optional Cargo feature not enabled in this build. |
| `chart.unknown_type` | chart | `MultiChart` child specifies an unrecognized chart type. |
| `d2.layers` | d2 | D2 multi-board `layers` block rejected (outside supported subset). |
| `d2.scenarios` | d2 | D2 multi-board `scenarios` block rejected (outside supported subset). |
| `d2.steps` | d2 | D2 multi-board `steps` block rejected (outside supported subset). |
| `d2.unsafe_import` | d2 | D2 `@import` or `@file` external file reference rejected. |
| `d2.unsupported_constraint` | d2 | D2 `sql_table` or `class` constraint outside supported subset. |
| `d2.unsupported_shape` | d2 | D2 `shape` value outside the supported shape list. |
| `d2.unsupported_style` | d2 | D2 `style.*` property or value outside supported subset. |
| `d2.unsupported_syntax` | d2 | D2 spread (`...`), glob selector (`*`/`&`), or other unsupported construct. |
| `d2.vars` | d2 | D2 `vars` block or `${...}` variable substitution rejected. |
| `dbml.records` | dbml | DBML `Records` data block rejected (schema definitions only). |
| `dbml.table_partial` | dbml | DBML `TablePartial` or `~partial` reuse rejected. |
| `dbml.unsupported_syntax` | dbml | Other DBML construct or setting outside the supported subset. |
| `dot.unsupported_syntax` | dot | Graphviz DOT construct outside the supported pure-Rust subset. |
| `graphql_sdl.unsupported_syntax` | graphql_sdl | GraphQL SDL statement outside supported schema definitions. |
| `limit.max_canvas_side` | limit | Canvas `width` or `height` exceeds `RenderLimits::max_canvas_side`. |
| `limit.max_data_points` | limit | Total JSON array elements exceed `RenderLimits::max_data_points`. |
| `limit.max_edges` | limit | Diagram or chart edge/link count exceeds `RenderLimits::max_edges`. |
| `limit.max_json_bytes` | limit | Input JSON byte length exceeds `RenderLimits::max_json_bytes`. |
| `limit.max_layout_work` | limit | Constructive layout or density computation exceeds `RenderLimits::max_layout_work`. |
| `limit.max_nesting_depth` | limit | Input or container nesting depth exceeds `RenderLimits::max_nesting_depth`. |
| `limit.max_nodes` | limit | Diagram or chart node/item count exceeds `RenderLimits::max_nodes`. |
| `limit.max_page_size` | limit | PDF page width or height exceeds `PdfOptions::max_page_size`. |
| `limit.max_pixels` | limit | Raster pixel output exceeds `RasterOptions::max_pixels`. |
| `limit.max_source_bytes` | limit | Diagram source byte length exceeds `RenderLimits::max_*_source`. |
| `limit.max_svg_bytes` | limit | Rendered SVG byte size exceeds `RenderLimits::max_svg_bytes`. |
| `mermaid.c4_disabled` | mermaid | Mermaid `C4*` header used when the `c4` feature is disabled. |
| `mermaid.journey` | mermaid | Historical tag for Mermaid `journey` rejections; supported since v2.8.0. |
| `mermaid.requirement_diagram` | mermaid | Historical tag for Mermaid `requirementDiagram` rejections; supported since v2.8.0. |
| `mermaid.unsupported_syntax` | mermaid | Other Mermaid diagram type or syntax outside the supported subset. |
| `mermaid.zenuml` | mermaid | Mermaid `zenuml` diagram type rejected (non-goal). |
| `open_api.yaml_input` | open_api | YAML OpenAPI specification rejected (`open_api` requires JSON). |
| `plantuml.archimate` | plantuml | PlantUML `archimate` or `@startarchimate` diagram rejected. |
| `plantuml.ditaa_dot` | plantuml | PlantUML `ditaa` or `@startditaa` diagram rejected (use `svgbob`). |
| `plantuml.ebnf_regex` | plantuml | PlantUML `regex`/`ebnf` or `@startregex`/`@startebnf` diagram rejected. |
| `plantuml.ignored_skinparam` | plantuml | Non-allowlisted PlantUML `skinparam` key ignored with warning. |
| `plantuml.json_yaml` | plantuml | PlantUML `@startjson` or `@startyaml` diagram rejected (use `sources`). |
| `plantuml.legacy_activity` | plantuml | Legacy PlantUML `(*) -->` activity diagram syntax rejected. |
| `plantuml.nwdiag` | plantuml | PlantUML `nwdiag` or `@startnwdiag` diagram rejected. |
| `plantuml.preprocessor_define` | plantuml | PlantUML `!define`, `!procedure`, `!if`, or `!theme` preprocessor rejected. |
| `plantuml.salt` | plantuml | PlantUML `salt` or `@startsalt` UI wireframe rejected. |
| `plantuml.timing` | plantuml | PlantUML timing keywords (`robust`/`concise`/`clock`/`binary`/`analog`) rejected. |
| `plantuml.unsafe_include` | plantuml | PlantUML local file or URL `!include` directive rejected. |
| `plantuml.unsupported_syntax` | plantuml | Other PlantUML block header, `<style>`, or statement outside subset. |
| `protobuf.unsupported_syntax` | protobuf | Protobuf `.proto` construct outside supported subset. |
| `sql_ddl.unsupported_syntax` | sql_ddl | Non-DDL or unsupported SQL statement rejected by `sql_ddl` transpiler. |
| `svgbob.grid_too_large` | svgbob | svgbob ASCII art grid rows, columns, cells, or bytes exceeded bounds. |
| `wavedrom.assign` | wavedrom | WaveDrom `assign` combinational schematic rejected. |
| `wavedrom.unsupported_skin` | wavedrom | WaveDrom `config.skin` value outside supported skin names. |
| `wavedrom.unsupported_syntax` | wavedrom | WaveDrom JsonML array markup or unsupported syntax rejected. |

## Deterministic input repair

Default render and validation entrypoints never mutate inputs silently. Callers
and hosted MCP servers can opt in explicitly via [`repair_chart_json`](https://docs.rs/charts-rs)
(`repair_chart_json_with_limits`, `repair_chart_json_with_options`) and
[`repair_diagram`](https://docs.rs/charts-rs) (`repair_diagram_with_limits`):

- **JSON repairs**: unique typo rename (`edit_distance <= 2`, skipping ties and
  collisions), strict string-to-number conversion (rejecting commas, `"NaN"`,
  `"inf"`, table string cells, and date strings), `"true"`/`"false"` to
  boolean, case-insensitive enum/theme normalization, `#` prepended onto bare
  3/4/6/8-digit hex colors, recursive `multi` / inline `theme` / tree child
  repair, and optional diagram `"source"` normalization (`AppliedFix` codes:
  `rename_field`, `number_from_string`, `bool_from_string`,
  `normalize_enum_case`, `prepend_color_hash`).
- **Diagram source repairs**: leading UTF-8 BOM removal (`strip_bom`),
  CRLF/CR normalization to LF (`normalize_crlf`), and safe stripping of a single
  enclosing matching Markdown fence (`strip_markdown_fence`).

```rust
use charts_rs::{
    DiagramLanguage, RenderLimits, render_chart_from_value_with_limits,
    render_diagram_with_limits, repair_chart_json_with_limits,
    repair_diagram_with_limits,
};

let limits = RenderLimits::default();
let broken_json = serde_json::json!({
    "theme": "Dark",
    "widht": "480",
    "background_color": "0f172a",
    "title_align": "Left",
    "x_axis_data": ["A", "B"],
    "series_list": [{"name": "S", "lable_show": "true", "data": ["10", "20"]}]
});
let json_outcome = repair_chart_json_with_limits("bar", &broken_json, &limits).unwrap();
assert!(json_outcome.remaining.is_empty());
assert!(!json_outcome.applied_fixes.is_empty());
let svg = render_chart_from_value_with_limits("bar", &json_outcome.value, &limits).unwrap();
assert!(svg.starts_with("<svg"));

let fenced = "\u{feff}```mermaid\r\nflowchart LR\r\n  A --> B\r\n```";
let diag_outcome = repair_diagram_with_limits(DiagramLanguage::Mermaid, fenced, &limits);
if cfg!(feature = "mermaid") {
    assert!(diag_outcome.remaining.is_empty());
    let d_svg = render_diagram_with_limits(
        DiagramLanguage::Mermaid,
        &diag_outcome.source,
        &Default::default(),
        &limits,
    )
    .unwrap();
    assert!(d_svg.starts_with("<svg"));
}
```

## Development

The SVG output is covered by snapshot tests under `asset/`. After an
intentional rendering change, regenerate them and review the diff:

```bash
UPDATE_SNAPSHOTS=1 cargo test --features image-encoder
UPDATE_SNAPSHOTS=1 cargo test --all-features --test mermaid --test dot --test dbml --test wavedrom --test svgbob --test plantuml --test c4 --test d2 --test image
git diff --stat asset/
```
