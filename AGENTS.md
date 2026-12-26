# AGENTS.md

This file provides guidance to AI coding agents when working with code in this repository.

## Rules

- **Format before every commit**: Always run `cargo fmt --all` and verify with `cargo fmt --all --check` before every commit (matching CI). Never run bare `rustfmt <file>` without `--edition 2024`, as it applies the wrong edition's import ordering.
- **Verify before committing**: Run `cargo clippy --all-features --all-targets --all -- --deny=warnings` and `cargo test --features "mermaid,image-encoder"` (or the relevant test targets) before creating a commit.

## Commands

```bash
# Build
cargo build

# Run tests (image-encoder feature required for most tests)
cargo test --features "image-encoder"

# Run a single test
cargo test --features "image-encoder" <test_name>

# Lint
cargo clippy --features=image-encoder --all-targets --all -- --deny=warnings

# Run tests and lint with Mermaid enabled
cargo test --features "mermaid,image-encoder"
cargo clippy --all-features --all-targets --all -- --deny=warnings

# Format & check format (run before every commit)
cargo fmt --all
cargo fmt --all --check
```

## Architecture

**charts-rs** is a Rust library that generates SVG charts (optionally exported to vector PDF or raster PNG/JPEG/WebP/AVIF). It supports 32 chart types plus `MultiChart` composition (33 default type names; up to 41 total type names across 8 zero-dependency diagram language features: `mermaid`, `dot`, `dbml`, `wavedrom`, `svgbob`, `plantuml`, `c4`, `d2`), 10 deterministic source-format transpilers (`sources` feature), and 10 built-in themes, with an API inspired by Apache ECharts.

### Chart Types
`BarChart`, `HorizontalBarChart`, `LineChart`, `PieChart`, `RadarChart`, `ScatterChart`, `CandlestickChart`, `TableChart`, `HeatmapChart`, `FunnelChart`, `WaterfallChart`, `MultiChart`, `CalendarChart`, `GaugeChart`, `TreemapChart`, `BoxPlotChart`, `SunburstChart`, `SankeyChart`, `TreeChart`, `GraphChart`, `ParallelChart`, `ThemeRiverChart`, `HistogramChart`, `PolarBarChart`, `ChordChart`, `GanttChart`, `MapChart`, `LinesChart`, `BulletChart`, `StatChart`, `TimelineChart`, `VennChart`, `WordCloudChart`, plus feature-gated `MermaidChart` (`mermaid`), `DotChart` (`dot`), `DbmlChart` (`dbml`), `WaveDromChart` (`wavedrom`), `SvgbobChart` (`svgbob`), `PlantUmlChart` (`plantuml`), `C4Chart` (`c4`), and `D2Chart` (`d2`).

### Two Creation Paths

**Builder API:**
```rust
let mut chart = BarChart::new(series_list, x_axis_data);
chart.title.text = "My Chart".to_string();
chart.svg()?;
```

**JSON API:**
```rust
let chart = BarChart::from_json(r#"{ "width": 630, ... }"#)?;
chart.svg()?;
```

### Rendering Pipeline
```
Chart struct (embeds ChartBase via Deref) → fill_theme() → svg() method
    → Canvas (coordinate system + SVG context)
    → Component primitives (Text, Line, Rect, Circle, etc.)
    → SVG string
    → [optional] svg_to_png() via resvg (feature: image-encoder) or svg_to_pdf() via krilla-svg (feature: pdf)
```

### Key Modules

| Module | Purpose |
|--------|---------|
| `src/charts/component/` | SVG primitive components (`svg`, `shapes`, `polar`, `lines`, `axis_legend`): Text, Line, Rect, Circle, Polygon, Polyline, Grid, Legend, Axis, Pie, Sector, Ribbon, Shape |
| `src/charts/canvas.rs` | Canvas abstraction — coordinate transformations, rendering context, SVG tag building |
| `src/charts/theme.rs` | Theme system: a `Theme` is the canvas defaults plus the same option groups a chart has; global registry via `LazyLock<ArcSwap<HashMap>>`; `get_theme()`, `add_theme()` |
| `src/charts/common.rs` | Shared types: `Series`, `MarkPoint`, `MarkLine`, `Position`, `Align`, `Symbol`, and the option groups `FontConfig`, `TitleConfig`, `LegendConfig`, `XAxisConfig`, `YAxisConfig`, `GridConfig`, `SeriesConfig`, `TooltipConfig` |
| `src/charts/params.rs` | JSON parsing utilities (`get_*_from_value()` functions) used in `from_json()` implementations |
| `src/charts/schema/` | JSON validation (`validate`), two-tier Draft 2020-12 JSON Schema (`json_schema`), field tables (`tables`), `chart_catalog()` (`catalog`), `RenderLimits` (`limits`), deterministic repair (`repair`), and `render_chart_from_*` dispatch |
| `src/charts/schema_doc.rs` | Parses `docs/json.md` at runtime (`include_str!`) so schema descriptions, defaults, chart intros, and examples stay single-sourced |
| `src/charts/markdown.rs` | `render_markdown`: rewrites `mermaid` / `dot` / `graphviz` / `dbml` / `wavedrom` / `svgbob` / `bob` / `plantuml` / `puml` / `c4` / `structurizr` / `d2` / `charts-rs` / `chart` fenced blocks into inline SVG or hash-named image links (no IO; used by the CLI for `.md` input) |
| `src/charts/color.rs` | `Color` type with hex parsing (`"#345"`, `"#ffcc00"`) and opacity |
| `src/charts/font/` | Font registry (`mod.rs`) and glyph outline path builder (`outline.rs`) via `ttf-parser` (glyphs are read lazily from font bytes); custom TTF/OTF loading; default: embedded `Roboto.ttf` |
| `src/charts/encoder.rs` | Raster image encoding via `resvg` + `image` (`raster` / `png` / `jpeg` / `webp` / `avif` / `image-encoder` features; `RasterOptions`, `DEFAULT_MAX_RASTER_PIXELS`) |
| `src/charts/pdf.rs` | Pure-Rust vector PDF export via `krilla` + `krilla-svg` (`pdf` feature; `svg_to_pdf*`, `PdfOptions`, `DEFAULT_MAX_PDF_PAGE_SIZE`) |
| `src/charts/adaptive.rs` | Dual-pass rendering and CSS `@media (prefers-color-scheme: dark)` extraction for adaptive light/dark SVGs (`dark_theme`) |
| `src/charts/compact.rs` | Compact SVG post-processor (`compact_svg`) stripping defaults/whitespace and merging shared path attributes |
| `src/charts/env.rs` | Isolated execution environment (`ChartEnv`) with copy-on-write font/theme/GeoJSON slots, lazy raster/PDF font databases, and optional default `RenderLimits` |
| `src/charts/limits.rs` | Thread-local resource limit and layout work-budget guard (`LimitsGuard`, `RenderLimits`) |
| `src/charts/error.rs` & `error_codes.rs` | Structured `Error` variants plus semver-governed `error_codes()` (`CodeInfo`) and `feature_tags()` (`FeatureTagInfo`) registries |
| `src/charts/fingerprint.rs` | Deterministic `render_fingerprint()` combining crate version with font, theme, and GeoJSON registry digests |
| `src/charts/layout/` | Shared internal graph layout primitives (`force`, `sugiyama`) decoupled from diagram language features |
| `src/charts/diagram/` | Shared language-agnostic diagram chrome & multi-front-end IR/rendering engines (`chrome`, `flowchart`, `sequence`, `state`, `class`, `er`, `mindmap`, `c4`, `draw`, `style`, `text`), gated tightly per submodule |
| `src/charts/diagram_lang.rs` | Always-compiled unified diagram API (`DiagramLanguage`, `list_diagram_languages()`, `validate_diagram()`, `render_diagram()`, `diagram_to_svg()`) |
| `src/charts/mermaid/` | `MermaidChart`, preprocessor, and front-end adapters lowering into `diagram::*` (21 diagram types), gated on `mermaid` feature |
| `src/charts/dot/` | `DotChart`, DOT lexer/parser, and pure-SVG Graphviz DOT renderer (Sugiyama `digraph` + force/circular `graph`), gated on `dot` feature |
| `src/charts/dbml/` | `DbmlChart`, DBML parser & lowering into `diagram::er`, gated on `dbml` feature |
| `src/charts/wavedrom/` | `WaveDromChart`, JSON5 timing waveform (`signal`) and register bitfield (`reg`) renderer, gated on `wavedrom` feature |
| `src/charts/svgbob/` | `SvgbobChart`, ASCII/Unicode grid geometry parser and SVG renderer, gated on `svgbob` feature |
| `src/charts/plantuml/` | `PlantUmlChart`, PlantUML subset preprocessor & parsers lowering into `diagram::*` and `GanttChart` (plus C4 stdlib routing when `c4` is enabled), gated on `plantuml` feature |
| `src/charts/c4/` | `C4Chart`, Structurizr DSL / Mermaid C4 / PlantUML C4 front-ends lowering into `diagram::c4`, gated on `c4` feature |
| `src/charts/d2/` | `D2Chart`, D2 lexer/parser and Sugiyama + nested-container SVG renderer, gated on `d2` feature |
| `src/charts/sources/` | Deterministic source-format transpilers (`SourceFormat`, `list_source_formats()`, `convert_source()`, `convert_and_render_source()` for 10 formats), gated on `sources` feature |
| `src/charts/base/` | `ChartBase` (`frame`, `chrome`, `cartesian`, `bar_plot`, `line`) — shared chart options grouped by element (`title`, `sub_title`, `legend`, `x_axis`, `grid`, `series`, `tooltip`), frame/theme state (`FrameState`), chrome rendering, orthogonal bar/lollipop/dumbbell layout (`render_bar_plot`), and line rendering (`render_line`); every chart embeds it and exposes it via `Deref`/`DerefMut` (`chart.title.text` works directly) |
| `src/charts/scatter_solver.rs` | Pure-data numeric solvers for scatter charts (regression fitting, marginal binning, 2D KDE contour tracing, work estimation, and polyline-box intersection) with zero `Canvas`/`Theme` coupling |
| `src/bin/charts-rs.rs` | Command-line tool (`cli` feature; mmdc-style flags, JSON, 8 diagram languages, `--language`, `--source-format`, Markdown input, `--check`) |

### Important Conventions

- **`NIL_VALUE`**: `f32::MIN` — represents null/missing data points in series
- **Format labels**: `{c}` (value), `{a}` (series name), `{b}` (category), `{d}` (percentage), `{t}` (thousands)
- **Coordinate system**: top-left origin (0,0), x right, y down
- **Colors**: hex strings `"#345"` or `"#ffcc00"`; parsed in `color.rs`
- **Box margins**: `left, top, right, bottom` (CSS-like padding/margin fields)
- **`image-encoder` feature**: optional; enables PNG/JPEG/WebP/AVIF export
- **`pdf` feature**: optional; enables pure-Rust vector PDF export via `krilla` + `krilla-svg` (`svg_to_pdf`, `svg_to_pdf_with_size`, `svg_to_pdf_with`, `PdfOptions`)
- **`mermaid` feature**: optional (zero extra dependencies); enables pure-Rust SVG rendering for 21 Mermaid diagram types via `MermaidChart`, `mermaid_to_svg`, and `mermaid_to_svg_with_theme`
- **`dot` feature**: optional (zero extra dependencies); enables pure-Rust Graphviz DOT (`digraph` / `graph`) SVG rendering via `DotChart`, `dot_to_svg`, `dot_to_svg_with_theme`, and `dot_validate`
- **`dbml` / `wavedrom` / `svgbob` / `plantuml` / `c4` / `d2` features**: optional (zero extra dependencies); enable pure-Rust SVG rendering and validation for DBML, WaveDrom, svgbob, PlantUML subset, C4 (Structurizr / Mermaid C4 / PlantUML C4), and D2, and plug into `DiagramLanguage`, `MultiChart`, `schema`, `render_markdown`, and the CLI
- **`sources` feature**: optional (zero extra dependencies); enables deterministic source-format transpilation (`SourceFormat`, `convert_source`, `list_source_formats`) across 10 formats (`sql_ddl`, `markdown_outline`, `json`, `open_api`, `json_schema`, `graphql_sdl`, `protobuf`, `cargo_metadata`, `go_mod_graph`, `package_lock`)
- **`cli` feature**: equals `mermaid` + `dot` + `dbml` + `wavedrom` + `svgbob` + `plantuml` + `c4` + `d2` + `sources` + `image-encoder` + `pdf`; builds the full `charts-rs` binary (`src/bin/charts-rs.rs`; `[[bin]]` itself only requires `mermaid` for minimal builds), tested by `tests/cli.rs`
- **Docs layout**: `README.md` / `README-zh.md` are the landing pages — six thumbnails (2×3), a full-width Mermaid flowchart banner, a collapsible showcase video, the selling points, a quick start, the benchmark; keep them short. How-to detail goes into `docs/guide.md` (its Rust snippets are compiled as doctests with the README's) and `docs/guide-zh.md`, every picture into `docs/gallery.md`, every JSON key into `docs/json.md` / `docs/json-zh.md`
- **Options in Rust and JSON**: a JSON key is the Rust field path joined with `_` (`title_font_size` ↔ `title.font.size`); the exceptions are `x_boundary_gap` (`x_axis.boundary_gap`), `x_axis_type` (`x_axis.kind`), the `axis_` prefix of y axis keys, which the Rust fields leave out, and the `series` object of a heatmap (`heatmap_series`). JSON keys never change with the Rust structs

### Tests

Integration tests are in `tests/` (one file per chart type). Each test creates a chart from JSON, calls `.svg()`, and compares against a snapshot string. Uses `pretty_assertions` for readable diffs.
