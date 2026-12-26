# JSON options

[中文](./json-zh.md)

Every chart can be created from a JSON document with its `from_json`, e.g. `BarChart::from_json(json)`. This page lists every key such a document may have.

- A key that is left out, or set to `null`, keeps its default.
- The document is checked before it is used: an unknown key (with a hint when it looks like a typo), a value of the wrong type, an unknown enum value or a size out of range is an error, not silently ignored.
- Enum values are matched without regard to case.
- “theme” as a default means the value comes from the theme.
- The names of the keys are the names of the fields of the chart structs, so the [API documentation](https://docs.rs/charts-rs) tells the same story for the builder API.

## Contents

- [Value types](#value-types)
- [Choosing a chart](#choosing-a-chart)
- [Common options](#common-options)
- Charts: [Bar](#bar), [Horizontal bar](#horizontal-bar), [Line](#line), [Pie](#pie), [Radar](#radar), [Scatter](#scatter), [Candlestick](#candlestick), [Table](#table), [Heatmap](#heatmap), [Funnel](#funnel), [Waterfall](#waterfall), [Calendar](#calendar), [Gauge](#gauge), [Bullet](#bullet), [Stat](#stat), [Timeline](#timeline), [Treemap](#treemap), [Venn](#venn), [Box plot](#box-plot), [Sunburst](#sunburst), [Sankey](#sankey), [Tree](#tree), [Graph](#graph), [Parallel](#parallel), [Theme river](#theme-river), [Histogram](#histogram), [Polar bar](#polar-bar), [Chord](#chord), [Gantt](#gantt), [Lines](#lines), [Map](#map), [Word cloud](#word-cloud), [Mermaid](#mermaid), [Dot](#dot), [WaveDrom](#wavedrom), [Svgbob](#svgbob), [C4](#c4), [DBML](#dbml), [PlantUML](#plantuml), [D2](#d2), [Multi chart](#multi-chart)
- [Keys for tools](#keys-for-tools)

## Value types

| Type | Written as |
|---|---|
| number | Any JSON number. |
| integer | A whole number, not negative. Counts of ticks and splits go up to 1000, indexes up to 1 000 000. |
| color | `"#rgb"`, `"#rgba"`, `"#rrggbb"`, `"#rrggbbaa"`, `"rgb(r, g, b)"`, `"rgba(r, g, b, a)"` or `"transparent"`. |
| margin | A number for all four sides, or `{"left": 5, "top": 5, "right": 5, "bottom": 5}` (sides left out are `0`). |
| scale | `"linear"`, `"log"` (base 10), `"log2"`, `"log10"`, or `{"type": "log", "base": 5}`. |
| x value | A number, or a date as a string: `"2024-03-01"`, `"2024-03-01 08:30"`, `"2024-03-01T08:30:00+08:00"`. Numbers on a time axis are unix seconds. |
| number[] | An array of numbers; `null` is a missing value. |
| color[] | An array of colors; `null` keeps the default of that position. |

## Choosing a chart

Disambiguation rules when several chart or diagram types seem to fit the same data:

### Core JSON charts vs mermaid chart adapters

<!-- disambiguation: Core JSON charts vs mermaid chart adapters -->

- chart_types: `mermaid`, `pie`, `gantt`, `sankey`, `radar`, `treemap`, `timeline`, `bar`, `line`
- rule: `mermaid` supports lightweight `pie`, `gantt`, `sankey-beta`, `radar-beta`, `treemap-beta`, `timeline`, and `xychart-beta` syntax for quick Markdown portability. Prefer the dedicated core JSON charts (`pie`, `gantt`, `sankey`, `radar`, `treemap`, `timeline`, `bar`, `line`) whenever structured JSON validation, dual axes, tooltips, formatters, custom margins, themes, or `MultiChart` alignment are needed.

### KPIs

<!-- disambiguation: KPIs -->

- chart_types: `stat`, `bullet`, `gauge`
- rule: Use `stat` for executive card grids with deltas and sparklines; `bullet` for compact target plus qualitative-band comparisons across many metrics; `gauge` for dial/progress-ring metaphors (1-3 metrics max).

### Hierarchies

<!-- disambiguation: Hierarchies -->

- chart_types: `treemap`, `sunburst`, `tree`
- rule: Use `treemap` for area-proportional leaf comparisons; `sunburst` when ring depth (`layout: "sunburst"`), rectangular icicle levels (`layout: "icicle"`), or bottom-up flame graphs (`icicle_orient: "bottom_up"` + `folded`) matter; `tree` for parent-child link structure without quantitative areas.

### Flows & networks

<!-- disambiguation: Flows & networks -->

- chart_types: `sankey`, `chord`, `graph`, `lines`
- rule: Use `sankey` for left-to-right acyclic staged volumes; `chord` for bidirectional flows between members of one group; `graph` for general undirected/clustered topology; `lines` for spatial (`from` -> `to`) routes.

### Distributions

<!-- disambiguation: Distributions -->

- chart_types: `histogram`, `box_plot`, `scatter`
- rule: Use `histogram` to inspect the shape/bins of a continuous sample; `box_plot` (including `box_style: "violin"` or `"ridgeline"`) to compare summaries across multiple categories; `scatter` (with `regression`, `marginal`, `contour`) for relationships between two continuous variables.

### Bars

<!-- disambiguation: Bars -->

- chart_types: `bar`, `horizontal_bar`, `waterfall`, `polar_bar`
- rule: Use `horizontal_bar` when category names are long or ranked; `waterfall` when bars represent cumulative running sums; `polar_bar` for radial/cyclical data; `bar` (including `lollipop` / `dumbbell` / `stack_percent`) for standard discrete comparisons.

### Diagrams

<!-- disambiguation: Diagrams -->

- chart_types: `mermaid`, `d2`, `c4`, `dot`, `dbml`, `plantuml`, `wavedrom`, `svgbob`
- rule: Prefer `mermaid` as the default diagram language (widest coverage); switch to `d2` for nested infra/cloud containers with `sql_table`, `c4` for Structurizr/C4 architecture views, `dot` for Graphviz rank/port/undirected layout, `dbml` for DBML database schemas, `plantuml` for existing `@startuml` specs, `wavedrom` for hardware waveforms/registers, and `svgbob` for ASCII-art diagrams.

## Common options

These keys are accepted by every chart except the table and the multi chart. A chart uses the ones that mean something for it: a pie chart has no axes, for instance, and ignores the axis keys.

<!-- keys: base -->

### Canvas

| Key | Type | Default | Description |
|---|---|---|---|
| `theme` | string / object | `"light"` | Name of a registered theme (`light`, `dark`, `ant`, `vintage`, `shine`, `walden`, `westeros`, `chalk`, `grafana`, `shadcn`, or added with `add_theme`), or an [inline theme object](#inline-theme-object) (`{"extends": "...", ...}`). An unknown theme name or key is an error. |
| `width` | number > 0 | `600` | Width of the chart in pixels. |
| `height` | number > 0 | `400` | Height of the chart in pixels. |
| `x` | number | `0` | Horizontal offset of the chart inside the SVG. |
| `y` | number | `0` | Vertical offset of the chart inside the SVG. |
| `margin` | margin | `5` | Margin around the whole chart. |
| `font_family` | string | `"Roboto"` | Font family of every text. Unregistered names are not rejected: they stay in the SVG while text width measurement silently falls back to `"Roboto"` (see [Fonts](./guide.md#fonts)). |
| `background_color` | color | theme | Background color of the chart; `"transparent"` draws no background. |
| `compact` | boolean | `false` | Emits compact SVG: the same picture, typically 20–30% smaller. |
| `text_as_paths` | boolean | `false` | Converts every `<text>` element into self-contained glyph `<path>` elements wrapped in `<g aria-label="...">`, eliminating client font-fallback shifts. |
| `dark_theme` | string / object |  | Optional dark-mode theme name or [color-only inline override object](#adaptive-dark-theme-object) (`{"extends": "dark", ...}`). Emits CSS `@media (prefers-color-scheme: dark)` rules when light and dark passes share identical geometry and DOM structure. |
| `empty_text` | string |  | Text shown in the middle of the plot when there is no data to draw. |

### Title

| Key | Type | Default | Description |
|---|---|---|---|
| `title_text` | string |  | Title text; no title is drawn when empty. |
| `title_font_size` | number | `18` | Title font size. |
| `title_font_color` | color | theme | Title font color. |
| `title_font_weight` | string | `"bold"` | Title font weight, e.g. `"bold"`. |
| `title_margin` | margin |  | Margin around the title. |
| `title_align` | `"left"` / `"center"` / `"right"` | `"center"` | Horizontal alignment of the title. |
| `title_height` | number | `30` | Height reserved for the title row. |

### Sub-title

| Key | Type | Default | Description |
|---|---|---|---|
| `sub_title_text` | string |  | Sub-title text, drawn under the title. |
| `sub_title_font_size` | number | `14` | Sub-title font size. |
| `sub_title_font_color` | color | theme | Sub-title font color. |
| `sub_title_font_weight` | string |  | Sub-title font weight, e.g. `"bold"`. |
| `sub_title_margin` | margin |  | Margin around the sub-title. |
| `sub_title_align` | `"left"` / `"center"` / `"right"` | `"center"` | Horizontal alignment of the sub-title. |
| `sub_title_height` | number | `20` | Height reserved for the sub-title row. |

### Legend

| Key | Type | Default | Description |
|---|---|---|---|
| `legend_show` | boolean |  | Shows or hides the legend. It is shown by default, except in pie, theme river, venn and waterfall charts. |
| `legend_position` | `"top"` / `"bottom"` / `"left"` / `"right"` | `"top"` | Where the legend goes: at the top (the default), at the bottom, or stacked vertically on the left or right of the plot. At the top it shares the row of the title where there is room for both — a title on the left and a legend on the right, say — and goes below the title and the sub-title where it would be written over them. |
| `legend_align` | `"left"` / `"center"` / `"right"` | `"center"` | Horizontal alignment of the legend. |
| `legend_category` | `"normal"` / `"rect"` / `"round_rect"` / `"circle"` | `"normal"` | Shape of the legend markers: a line with a dot (`normal`), a rectangle, a rounded rectangle or a circle. |
| `legend_font_size` | number | `14` | Legend font size. |
| `legend_font_color` | color | theme | Legend font color. |
| `legend_font_weight` | string |  | Legend font weight, e.g. `"bold"`. |
| `legend_margin` | margin |  | Margin around the legend. A legend at the top with a `top` margin is placed by it, and is not moved below the title. |

### X axis

| Key | Type | Default | Description |
|---|---|---|---|
| `x_axis_data` | string[] |  | Labels of the x axis: the categories of the chart. |
| `x_axis_type` | `"category"` / `"value"` / `"time"` | `"category"` | How the values of a continuous x axis read: plain numbers (`value`) or timestamps (`time`). The axis is continuous whenever x values are given; date strings select `time` by themselves. |
| `x_axis_values` | x value[] |  | The x value of each data point, shared by every series. Setting them makes the x axis continuous: points sit at their value instead of in evenly spaced slots (line and bar charts). |
| `x_axis_min` | x value |  | Fixed start of a continuous x axis; by default the first value. In a histogram: the start of the first bin. |
| `x_axis_max` | x value |  | Fixed end of a continuous x axis; by default the last value. In a histogram: the end of the last bin. |
| `x_axis_formatter` | string |  | Format of the x axis labels: `{c}` is the label; on a time axis a pattern of `%Y %y %m %d %H %M %S %b`, e.g. `"%m-%d %H:%M"`. |
| `x_axis_time_offset` | number | `0` | Minutes east of UTC a time axis is displayed in (480 for UTC+8). |
| `x_axis_title` | string |  | Title of the x axis, written below its labels. |
| `x_axis_hidden` | boolean | `false` | Hides the x axis. In a polar bar chart: the category labels. |
| `x_axis_height` | number | `30` | Height reserved for the x axis. |
| `x_axis_stroke_color` | color | theme | Color of the x axis line and ticks. |
| `x_axis_stroke_width` | number | `1` | Width of the x axis line and ticks. |
| `x_axis_font_size` | number | `14` | Font size of the x axis labels. |
| `x_axis_font_color` | color | theme | Font color of the x axis labels. |
| `x_axis_font_weight` | string |  | Font weight of the x axis labels, e.g. `"bold"`. |
| `x_axis_name_gap` | number | `5` | Gap between the x axis line and its labels. |
| `x_axis_name_rotate` | number | `0` | Rotation of the x axis labels in radians, e.g. `0.785` for 45°. |
| `x_axis_margin` | margin |  | Margin around the x axis. |
| `x_boundary_gap` | boolean | `true` | Leaves a gap at both ends of the x axis, so points sit in the middle of their category (`true`), or puts the first and last point on the ends of the axis (`false`). |
| `x_axis_label_overflow` | `"thin"` / `"rotate"` / `"ellipsis"` | `"thin"` | What to do with x axis labels that do not fit side by side: leave some out (`thin`), rotate them, or cut them with an ellipsis. |

### Y axis

| Key | Type | Default | Description |
|---|---|---|---|
| `y_axis_hidden` | boolean | `false` | Hides the y axis. In a polar bar chart: the value labels. |
| `y_axis_configs` | object[] |  | The value axes: the first one is the left y axis, a second one the right y axis. |

### Grid

| Key | Type | Default | Description |
|---|---|---|---|
| `grid_stroke_color` | color | theme | Color of the grid lines. |
| `grid_stroke_width` | number | `1` | Width of the grid lines. |
| `grid_stroke_dash_array` | string |  | Dashes of the grid lines, as the `stroke-dasharray` of SVG takes them (e.g. `"4,2"`). Solid lines by default. Applies to the grid of the charts with an x and a y axis, to those of the gantt, radar and polar bar charts, to the lines of a punch card and to the axes of a parallel chart. |
| `grid_left` | number |  | How far from the left edge of the chart the plot starts, at the least: further in than the y axis puts it, so that the plots of charts one above the other line up (see `align_plots` of a multi chart). Where the axis needs more the plot starts where the axis puts it. In bar, line, candlestick, histogram, scatter, box plot and waterfall charts; the histogram to the right of the plot of a scatter chart stays against the plot. |
| `grid_right` | number |  | How far from the right edge of the chart the plot ends, at the least, as `grid_left` does on the other side. |

### Series

| Key | Type | Default | Description |
|---|---|---|---|
| `series_list` | object[] |  | The data series of the chart. |
| `series_colors` | color[] | theme | The color palette: a series takes the color at its position, starting over when the palette runs out. |
| `series_stroke_width` | number | `2` | Stroke width of the series lines. |
| `series_symbol` | object |  | Marker drawn on the data points of every line, and on the vertices of a radar polygon; `null` draws none. On a line the default is a circle as large as `series_stroke_width`, filled with the background color. A radar chart that leaves this and every series `symbol` unset keeps a circle of radius 2 on each vertex. |
| `series_smooth` | boolean | `false` | Draws line series as smooth curves. |
| `series_fill` | boolean | `false` | Fills the area under line series. |
| `series_fill_opacity` | number |  | How opaque the fill of an area is, from 0 to 1. Default: `0.39` under a line, `0.2` in a radar chart. |
| `series_label_formatter` | string |  | Format of the data labels: `{c}` value, `{a}` series name, `{b}` category, `{d}` percentage, `{t}` value in thousands notation. |
| `series_label_font_size` | number | `14` | Font size of the data labels. |
| `series_label_font_color` | color | theme | Font color of the data labels. |
| `series_label_font_weight` | string |  | Font weight of the data labels, e.g. `"bold"`. |
| `series_label_hide_overlap` | boolean | `false` | Leaves out a data label that would overlap one already drawn. |
| `stack_percent` | boolean | `false` | Shows the series of a stack as their shares of it: every stack adds up to 100%, on an axis in percent (bar, horizontal bar, line and polar bar charts). |

### Tooltip and animation

| Key | Type | Default | Description |
|---|---|---|---|
| `tooltip_show` | boolean | `false` | Gives every data shape a tooltip that shows on hover (plain CSS, no script), and a `<title>` for assistive tools. |
| `tooltip_font_size` | number |  | Font size of the tooltips. Default: that of the data labels (`series_label_font_size`). |
| `tooltip_font_color` | color |  | Font color of the tooltips. Default: that of the data labels (`series_label_font_color`). |
| `tooltip_font_weight` | string |  | Font weight of the tooltips, e.g. `"bold"`. None by default. |
| `texts` | object[] |  | Texts written over the chart, each wherever it is asked for: a copyright line, a watermark. See [`texts[]`](#texts). A theme may have texts as well; these stand in for them. |
| `animation` | boolean / object | `false` | Animates elements as the chart appears (`true` or `{}` uses defaults: `duration_ms: 600`, `stagger_ms: 30`, `easing: "ease-out"`, total stagger capped at `1200` ms) across all 32 core chart types and the 8 diagram languages, with automatic `prefers-reduced-motion` support. See [`animation`](#animation). |
| `sketch` | boolean / object | `false` | Draws the chart in a hand-drawn sketch style (`true` uses the defaults, or pass `roughness`, `seed`, `font_family`). See [`sketch`](#sketch). |

### `series_list[]`

<!-- keys: base.series_list -->

| Key | Type | Default | Description |
|---|---|---|---|
| `name` | string |  | Name of the series, shown in the legend and in tooltips. |
| `data` | number[] |  | The values of the series, one per category; `null` is a missing point. Some charts read them differently, as told in their sections. |
| `index` | integer ≥ 0 |  | Position in the color palette; by default the position of the series. |
| `y_axis_index` | integer ≥ 0 | `0` | The y axis the series belongs to: `0` (left) or `1` (right). |
| `label_show` | boolean | `false` | Shows the value of every data point as a label. |
| `category` | `"line"` / `"bar"` |  | In a bar chart: draws this series as a line (`line`) instead of bars. |
| `start_index` | integer ≥ 0 | `0` | Index of the category the first value belongs to. |
| `mark_lines` | object[] |  | Lines across the plot at a statistic of the series or at a fixed value. |
| `mark_points` | object[] |  | Markers on points of the series, each with the value of its point in it: on the smallest, on the largest, or on any one by its index. A series that is drawn as a line has them. |
| `mark_areas` | object[] |  | Shaded bands across the plot between two values. |
| `colors` | color[] |  | A color for each data point (bar, horizontal bar and polar bar charts); `null` keeps the color of the series. |
| `stroke_dash_array` | string |  | Dash pattern of a line series, and of a radar polygon, e.g. `"4 2"`. |
| `stack` | string |  | Name of a stack: series with the same name (and y axis) are piled on top of each other. |
| `smooth` | boolean |  | Overrides `series_smooth` for this series. |
| `fill` | boolean |  | Overrides `series_fill` for this series. |
| `symbol` | object |  | Overrides `series_symbol` for this series; `null` draws no marker. Used by line series and radar polygons. |
| `x_values` | x value[] |  | The x value of each data point, for a series that is not sampled at the chart’s `x_axis_values`. |
| `band` | object |  | A filled band around the line: a lower and an upper bound for each data point. |
| `step` | `"start"` / `"middle"` / `"end"` |  | Draws the line as steps: level between two points, changing to the next value at the point itself (`start`), half way to the next one (`middle`) or at the next point (`end`). Wins over `smooth`. |
| `error_bar` | object |  | Error bars: a lower and an upper bound for each data point, drawn as a line with a cap at both ends over the bar or the point (bar, line and scatter charts). The y axis makes room for them, and tooltips tell the bounds. |
| `ring` | integer ≥ 0 | `0` | In a pie chart: the ring the series is a slice of. The series of a ring share a circle of their own, the lowest ring innermost — nested pies. |

#### `series_list[].mark_lines[]`

<!-- keys: base.series_list.mark_lines -->

| Key | Type | Default | Description |
|---|---|---|---|
| `category` | `"average"` / `"min"` / `"max"` / `"value"` |  | Where the line is drawn: at the average, the minimum or the maximum of the series, or at `value`. |
| `value` | number |  | The value of the line when `category` is `value`. |
| `color` | color |  | Color of the line, its dot and its arrow. Default: the color of the series. |
| `stroke_width` | number | `1` | Width of the line. |
| `stroke_dash_array` | string | `"4,2"` | Dashes of the line, as the `stroke-dasharray` of SVG takes them; `""` draws a solid line. |

#### `series_list[].mark_points[]`

<!-- keys: base.series_list.mark_points -->

| Key | Type | Default | Description |
|---|---|---|---|
| `category` | `"min"` / `"max"` / `"index"` |  | The point that is marked: the smallest value of the series, the largest, or the one whose `index` is given. |
| `index` | integer |  | With the `"index"` category, which point: its place in the `data` of the series, the first one being 0. A point without a value has no marker. |

A marker is above its point and as large as the value in it; the plot starts lower where one would reach above it. Two peaks of a day are the largest value and one more point:

```json
{
  "mark_points": [
    { "category": "max" },
    { "category": "index", "index": 28 }
  ]
}
```

#### `series_list[].mark_areas[]`

<!-- keys: base.series_list.mark_areas -->

| Key | Type | Default | Description |
|---|---|---|---|
| `from` | number / `"average"` / `"min"` / `"max"` |  | One edge of the band. |
| `to` | number / `"average"` / `"min"` / `"max"` |  | The other edge of the band. |
| `color` | color |  | Color of the band. Default: the color of the series. |
| `opacity` | number | `0.16` | How opaque the band is, from 0 to 1. A `color` with an alpha of its own (`"#ff000080"`) keeps it when no opacity is given. |

#### `series_list[].symbol` and `series_symbol`

<!-- keys: base.series_list.symbol -->
<!-- keys: base.series_symbol = base.series_list.symbol -->
<!-- keys: base.theme.series_symbol = base.series_list.symbol -->

| Key | Type | Default | Description |
|---|---|---|---|
| `type` | `"circle"` / `"rect"` / `"square"` / `"triangle"` / `"diamond"` / `"none"` |  | Shape of the marker (`square` is the same as `rect`); `"none"` draws no marker, as `null` does. |
| `size` | number |  | Size of the marker: its radius, or half its side. |
| `radius` | number |  | The same as `size`, which wins when both are set. |
| `color` | color |  | Fill color of the marker; without one the marker is hollow. |

#### `series_list[].band`

<!-- keys: base.series_list.band -->

| Key | Type | Default | Description |
|---|---|---|---|
| `lower` | number[] |  | Lower bound of each point; `null` leaves a gap in the band. |
| `upper` | number[] |  | Upper bound of each point; `null` leaves a gap in the band. |

#### `series_list[].error_bar`

<!-- keys: base.series_list.error_bar -->

The same two lists as a band: a point has an error bar where both of its bounds are given.

| Key | Type | Default | Description |
|---|---|---|---|
| `lower` | number[] |  | Lower end of the error bar of each point; `null` leaves the point without one. |
| `upper` | number[] |  | Upper end of the error bar of each point; `null` leaves the point without one. |
| `stroke_width` | number | `1.5` | Width of the error bars. |

### `y_axis_configs[]`

<!-- keys: base.y_axis_configs -->

| Key | Type | Default | Description |
|---|---|---|---|
| `axis_font_size` | number | `14` | Font size of the axis labels. |
| `axis_font_color` | color | theme | Font color of the axis labels. |
| `axis_font_weight` | string |  | Font weight of the axis labels, e.g. `"bold"`. |
| `axis_stroke_color` | color | `transparent` | Color of the axis line; transparent by default. |
| `axis_stroke_width` | number | `1` | Width of the axis line and ticks. |
| `axis_width` | number |  | Width reserved for the axis; by default as wide as its labels need. |
| `axis_split_number` | integer 0–1000 | `6` | Number of intervals the value range is split into. |
| `axis_name_gap` | number | `8` | Gap between the axis line and its labels. |
| `axis_formatter` | string |  | Format of the axis labels: `{c}` value, `{t}` value in thousands notation, e.g. `"{c} ms"`. |
| `axis_margin` | margin |  | Margin around the axis. |
| `axis_min` | number |  | Fixed lower bound of the axis; by default derived from the data. |
| `axis_max` | number |  | Fixed upper bound of the axis; by default derived from the data. |
| `axis_scale` | scale | `"linear"` | Scale of the axis: linear or logarithmic. |
| `axis_title` | string |  | Title of the axis, written along it. |
| `axis_inverse` | boolean | `false` | Turns the axis upside down: the smallest value at the top, the largest at the bottom (a ranking, where 1 is the best place). |
| `axis_precision` | integer 0–20 |  | Decimal places of the axis labels, zeros kept: `2` writes `72.20`. By default at most one, without a trailing zero. Not applied to `{t}` labels. |

### `texts[]`

<!-- keys: base.texts -->
<!-- keys: table.texts = base.texts -->
<!-- keys: mermaid.texts = base.texts -->
<!-- keys: dot.texts = base.texts -->
<!-- keys: wavedrom.texts = base.texts -->
<!-- keys: svgbob.texts = base.texts -->
<!-- keys: c4.texts = base.texts -->
<!-- keys: dbml.texts = base.texts -->
<!-- keys: plantuml.texts = base.texts -->
<!-- keys: d2.texts = base.texts -->
<!-- keys: multi.texts = base.texts -->
<!-- keys: base.theme.texts = base.texts -->

A text is placed by its distances from the edges of the chart, in pixels. With a `left` it starts there, with a `right` it ends there, and with neither it is centered; `top` and `bottom` do the same from above and from below. It is written last, over everything else — and over a part of the chart, where it is put on one. A text that is to have room of its own, such as a line of sources below the axis, asks for it with `reserve`.

| Key | Type | Default | Description |
|---|---|---|---|
| `text` | string |  | The text, on one line. An entry without text is left out. |
| `left` | number |  | Distance of the start of the text from the left edge. |
| `top` | number |  | Distance of the top of the text from the top edge. |
| `right` | number |  | Distance of the end of the text from the right edge. `left` wins where both are given. |
| `bottom` | number |  | Distance of the bottom of the text from the bottom edge. `top` wins where both are given. |
| `font_size` | number | `12` | Font size of the text. |
| `font_color` | color | theme | Font color of the text; by default that of the sub-title. A watermark wants a color with an alpha, e.g. `"#00000020"`. |
| `font_weight` | string |  | Font weight of the text, e.g. `"bold"`. |
| `rotate` | number | `0` | Degrees the text is turned by, clockwise, about the point it is placed by: its start, its end or, centered, its middle. |
| `reserve` | boolean | `false` | Makes room for the text at the edge it is placed from, instead of writing it over the chart: the chart is drawn in what is left, with its `margin` inside of that. A text with a `top` or a `bottom` takes a band across there, as far in as it reaches (`bottom` and its font size, say); one with a `left` or a `right` only takes a band down that side, as wide as it is. Two at an edge take the room of the one that reaches further in. A text in the middle has no edge to take room at. A table, a calendar and a multi chart, which are as large as what is in them, are larger by the room. |

```json
{
  "texts": [
    { "text": "© 2026 ACME Inc.", "right": 10, "bottom": 6, "reserve": true },
    { "text": "CONFIDENTIAL", "font_size": 56, "font_color": "#00000018", "rotate": -25 }
  ]
}
```

### `animation`

<!-- keys: base.animation -->
<!-- keys: table.animation = base.animation -->
<!-- keys: mermaid.animation = base.animation -->
<!-- keys: dot.animation = base.animation -->
<!-- keys: wavedrom.animation = base.animation -->
<!-- keys: svgbob.animation = base.animation -->
<!-- keys: c4.animation = base.animation -->
<!-- keys: dbml.animation = base.animation -->
<!-- keys: plantuml.animation = base.animation -->
<!-- keys: d2.animation = base.animation -->
<!-- keys: multi.animation = base.animation -->

| Key | Type | Default | Description |
|---|---|---|---|
| `duration_ms` | integer ≥ 0 | `600` | Duration of the entrance animation per element in milliseconds. |
| `stagger_ms` | integer ≥ 0 | `30` | Delay step in milliseconds between consecutive elements (total stagger capped at `1200` ms). |
| `easing` | string | `"ease-out"` | CSS easing function: `ease`, `linear`, `ease-in`, `ease-out`, `ease-in-out`. |
| `duration` | integer ≥ 0 | `600` | Legacy alias for `duration_ms`. |
| `delay` | integer ≥ 0 | `30` | Legacy alias for `stagger_ms`. |

### `sketch`

<!-- keys: base.sketch -->
<!-- keys: table.sketch = base.sketch -->
<!-- keys: mermaid.sketch = base.sketch -->
<!-- keys: dot.sketch = base.sketch -->
<!-- keys: wavedrom.sketch = base.sketch -->
<!-- keys: svgbob.sketch = base.sketch -->
<!-- keys: c4.sketch = base.sketch -->
<!-- keys: dbml.sketch = base.sketch -->
<!-- keys: plantuml.sketch = base.sketch -->
<!-- keys: d2.sketch = base.sketch -->
<!-- keys: multi.sketch = base.sketch -->

| Key | Type | Default | Description |
|---|---|---|---|
| `roughness` | number | `1` | Wobble and overshoot multiplier for hand-drawn strokes (`0` disables perturbation). |
| `seed` | integer ≥ 0 | `42` | Deterministic seed for stroke perturbation. |
| `font_family` | string |  | Optional font family override applied to chart text elements in sketch mode. |

### Inline theme object

A request-scoped theme override passed directly as `"theme": { ... }` without mutating global registered themes via `add_theme`.

<!-- keys: base.theme -->

| Key | Type | Default | Description |
|---|---|---|---|
| `extends` | string | `"light"` | Base registered theme name to extend before applying overrides. |
| `is_light` | boolean |  | Whether this inline theme is light or dark; auto-derived from `background_color` when omitted. |
| `font_family` | string |  | Default font family for the inline theme. |
| `margin` | margin |  | Default canvas margin around the chart. |
| `width` | number > 0 |  | Default canvas width in pixels. |
| `height` | number > 0 |  | Default canvas height in pixels. |
| `background_color` | color |  | Default background color. |
| `title_text` | string |  | Default title text. |
| `title_font_size` | number |  | Default title font size. |
| `title_font_color` | color |  | Default title font color. |
| `title_font_weight` | string |  | Default title font weight. |
| `title_margin` | margin |  | Default margin around the title. |
| `title_align` | `"left"` / `"center"` / `"right"` |  | Default horizontal alignment of the title. |
| `title_height` | number |  | Default height reserved for the title row. |
| `sub_title_text` | string |  | Default sub-title text. |
| `sub_title_font_size` | number |  | Default sub-title font size. |
| `sub_title_font_color` | color |  | Default sub-title font color. |
| `sub_title_font_weight` | string |  | Default sub-title font weight. |
| `sub_title_margin` | margin |  | Default margin around the sub-title. |
| `sub_title_align` | `"left"` / `"center"` / `"right"` |  | Default horizontal alignment of the sub-title. |
| `sub_title_height` | number |  | Default height reserved for the sub-title row. |
| `legend_font_size` | number |  | Default legend font size. |
| `legend_font_color` | color |  | Default legend font color. |
| `legend_font_weight` | string |  | Default legend font weight. |
| `legend_align` | `"left"` / `"center"` / `"right"` |  | Default legend horizontal alignment. |
| `legend_margin` | margin |  | Default margin around the legend. |
| `legend_category` | `"normal"` / `"rect"` / `"round_rect"` / `"circle"` |  | Default legend marker shape. |
| `legend_show` | boolean |  | Whether the legend is shown by default. |
| `legend_position` | `"top"` / `"bottom"` / `"left"` / `"right"` |  | Default legend position. |
| `x_axis_height` | number |  | Default x axis height. |
| `x_axis_stroke_color` | color |  | Default x axis stroke color. |
| `x_axis_stroke_width` | number |  | Default x axis stroke width. |
| `x_axis_font_size` | number |  | Default x axis label font size. |
| `x_axis_font_color` | color |  | Default x axis label font color. |
| `x_axis_font_weight` | string |  | Default x axis label font weight. |
| `x_axis_name_gap` | number |  | Default gap between x axis line and labels. |
| `x_axis_name_rotate` | number |  | Default rotation angle of x axis labels in radians. |
| `x_axis_margin` | margin |  | Default margin around the x axis. |
| `x_boundary_gap` | boolean |  | Default x axis boundary gap setting. |
| `x_axis_label_overflow` | `"thin"` / `"rotate"` / `"ellipsis"` |  | Default x axis label overflow behavior. |
| `x_axis_type` | `"category"` / `"value"` / `"time"` |  | Default x axis type. |
| `x_axis_min` | x value |  | Default x axis lower bound. |
| `x_axis_max` | x value |  | Default x axis upper bound. |
| `x_axis_formatter` | string |  | Default x axis label format pattern. |
| `x_axis_time_offset` | number |  | Default x axis UTC offset in minutes. |
| `x_axis_title` | string |  | Default x axis title. |
| `x_axis_hidden` | boolean |  | Whether to hide the x axis by default. |
| `y_axis_font_size` | number |  | Default y axis label font size. |
| `y_axis_font_color` | color |  | Default y axis label font color. |
| `y_axis_font_weight` | string |  | Default y axis label font weight. |
| `y_axis_stroke_color` | color |  | Default y axis stroke color. |
| `y_axis_stroke_width` | number |  | Default y axis stroke width. |
| `y_axis_width` | number |  | Default reserved y axis width. |
| `y_axis_split_number` | integer 0–1000 |  | Default number of y axis tick intervals. |
| `y_axis_name_gap` | number |  | Default gap between y axis line and labels. |
| `y_axis_name_align` | `"left"` / `"center"` / `"right"` |  | Default alignment of y axis labels. |
| `y_axis_margin` | margin |  | Default margin around the y axis. |
| `y_axis_formatter` | string |  | Default y axis label format string. |
| `y_axis_precision` | integer 0–20 |  | Default y axis label decimal precision. |
| `y_axis_min` | number |  | Default y axis lower bound. |
| `y_axis_max` | number |  | Default y axis upper bound. |
| `y_axis_scale` | scale |  | Default y axis scale (`"linear"`, `"log"`, `"log2"`, `"log10"`). |
| `y_axis_title` | string |  | Default y axis title. |
| `y_axis_inverse` | boolean |  | Whether to invert the y axis by default. |
| `grid_stroke_color` | color |  | Default grid line stroke color. |
| `grid_stroke_width` | number |  | Default grid line stroke width. |
| `grid_stroke_dash_array` | string |  | Default grid line stroke dash pattern. |
| `grid_left` | number |  | Default minimum left plot inset. |
| `grid_right` | number |  | Default minimum right plot inset. |
| `series_stroke_width` | number |  | Default series stroke width. |
| `series_colors` | color[] |  | Default series color palette. |
| `series_symbol` | object |  | Default point marker symbol (`type`, `size`, `radius`, `color`). See [`series_symbol`](#series_listsymbol-and-series_symbol). |
| `series_smooth` | boolean |  | Whether line series are smooth by default. |
| `series_fill` | boolean |  | Whether line/radar series fill by default. |
| `series_fill_opacity` | number |  | Default fill opacity between `0` and `1`. |
| `series_label_font_size` | number |  | Default series data label font size. |
| `series_label_font_color` | color |  | Default series data label font color. |
| `series_label_font_weight` | string |  | Default series data label font weight. |
| `series_label_formatter` | string |  | Default series data label format string. |
| `series_label_hide_overlap` | boolean |  | Whether overlapping series data labels are hidden by default. |
| `texts` | object[] |  | Default overlay annotations or watermark texts. See [`texts[]`](#texts). |
| `table_header_color` | color |  | Default table header background color. |
| `table_body_colors` | color[] |  | Default alternating table body background colors. |
| `table_border_color` | color |  | Default border color for table, stat, and timeline cards. |

### Adaptive dark theme object

A color-only override passed as `"dark_theme": "dark"` or `"dark_theme": { ... }` to emit a single self-contained SVG that adapts via `@media (prefers-color-scheme: dark)` CSS classes. Both passes must keep identical layout geometry and SVG DOM trees (non-color layout/typography keys such as `width`, `font_family`, or `title_font_size` are rejected during validation; incompatible registered themes fail with `dark_theme_incompatible`). Raster export (`svg_to_png` / `svg_to_jpeg` / `svg_to_webp` / `svg_to_avif`) uses `resvg`'s light-mode CSS evaluation and renders in light mode. Note that embedded `@media (prefers-color-scheme: dark)` follows the OS/browser preference (not a host webpage's manual theme toggle unless wrapped in `<picture><source media="...">`).

<!-- keys: base.dark_theme -->

| Key | Type | Default | Description |
|---|---|---|---|
| `extends` | string | `"dark"` | Base registered theme name to extend before applying color overrides. |
| `is_light` | boolean |  | Whether this dark-mode variant is light or dark polarity. |
| `background_color` | color |  | Background color override for dark mode. |
| `title_font_color` | color |  | Title font color override for dark mode. |
| `sub_title_font_color` | color |  | Sub-title font color override for dark mode. |
| `legend_font_color` | color |  | Legend font color override for dark mode. |
| `x_axis_stroke_color` | color |  | X axis line stroke color override for dark mode. |
| `x_axis_font_color` | color |  | X axis label font color override for dark mode. |
| `y_axis_stroke_color` | color |  | Y axis line stroke color override for dark mode. |
| `y_axis_font_color` | color |  | Y axis label font color override for dark mode. |
| `grid_stroke_color` | color |  | Grid line stroke color override for dark mode. |
| `series_colors` | color[] |  | Series palette override for dark mode. |
| `series_label_font_color` | color |  | Series data label font color override for dark mode. |
| `table_header_color` | color |  | Table header background color override for dark mode. |
| `table_body_colors` | color[] |  | Alternating table body row background colors override for dark mode. |
| `table_border_color` | color |  | Border color override for table, stat, and timeline cards in dark mode. |

## Bar

`BarChart::from_json` — Best for comparing discrete categories, grouped/stacked totals (`stack`, `stack_percent`), bar+line combos (`"category": "line"`), lollipop, or dumbbell charts. Vertical bars, one group per category of `x_axis_data`; `y_axis_index` binds a series to the right y axis.

<!-- guide: bar -->

- category: core
- best_for: Discrete category comparison, grouped series, stacked or 100% composition (`stack` / `stack_percent`), bar+line combos (`category: "line"`), lollipop (`bar_style: "lollipop"`), dumbbell range comparisons (`bar_style: "dumbbell"`), and error bars.
- avoid_when: Use `horizontal_bar` when category labels are long or ranked; `waterfall` for running cumulative deltas; `histogram` for continuous value binning.
- alternatives: `horizontal_bar`, `line`, `waterfall`, `histogram`, `polar_bar`
- primary_keys: `x_axis_data`, `series_list`
- key_options: `x_axis_data`, `series_list`, `bar_style`, `series_list.stack`, `stack_percent`, `series_list.category`, `series_list.error_bar`
- note: Set `bar_style: "lollipop"` for stems + dots; `category: "line"` on a series for bar+line; `stack` for stacked bars.

<!-- keys: bar -->

| Key | Type | Default | Description |
|---|---|---|---|
| `radius` | number |  | Corner radius of the bars. |
| `series_label_position` | `"top"` / `"inside"` | `"top"` | Where the value labels of the bars go: above their end, or in the middle of the bar, which suits stacked bars (and is the default with `stack_percent`). |
| `bar_style` | `"bar"` / `"lollipop"` / `"dumbbell"` | `"bar"` | How bar series are drawn: `lollipop` draws a thin stem with a circle head; `dumbbell` draws each series in a category as dots joined by a line and ignores `stack`. |

<!-- example: bar -->

```json
{
  "title_text": "Visits",
  "radius": 3,
  "x_axis_data": ["Mon", "Tue", "Wed"],
  "series_list": [
    {"name": "Email", "data": [120, 132, 101], "label_show": true},
    {"name": "Search", "data": [220, 182, 191], "category": "line"}
  ]
}
```

## Horizontal bar

`HorizontalBarChart::from_json` — Best for ranked top-N comparisons, leaderboards, or categories with long labels. Horizontal bars (also supporting `lollipop`, `dumbbell`, `stack`, and `stack_percent`): the categories of `x_axis_data` go down the left side, the values along the bottom.

<!-- guide: horizontal_bar -->

- category: core
- best_for: Ranked top-N lists, leaderboards, survey bars, or categories with long labels where horizontal text reads cleanly; also supports `stack`, `stack_percent`, `lollipop`, and `dumbbell`.
- avoid_when: Use `bar` for time-ordered buckets or bar+line combos; `bullet` when each metric needs its own scale, target marker, and threshold bands.
- alternatives: `bar`, `bullet`, `waterfall`, `polar_bar`
- primary_keys: `x_axis_data`, `series_list`
- key_options: `x_axis_data`, `series_list`, `bar_style`, `series_list.stack`, `stack_percent`, `series_label_position`
- note: Categories sit along the left axis; set `bar_style: "dumbbell"` with 2 series for connected range dots.

<!-- keys: horizontal_bar -->

| Key | Type | Default | Description |
|---|---|---|---|
| `radius` | number |  | Corner radius of the bars. |
| `series_label_position` | `"left"` / `"right"` / `"top"` / `"bottom"` / `"inside"` | `"right"` | Where the value labels go; by default to the right of the bars. |
| `bar_style` | `"bar"` / `"lollipop"` / `"dumbbell"` | `"bar"` | How bar series are drawn: `lollipop` draws a thin stem with a circle head; `dumbbell` draws each series in a category as dots joined by a line and ignores `stack`. |

<!-- example: horizontal_bar -->

```json
{
  "x_axis_data": ["Brazil", "India", "China"],
  "series_label_position": "inside",
  "series_list": [
    {"name": "2023", "data": [182, 234, 290], "label_show": true}
  ]
}
```

## Line

`LineChart::from_json` — Lines over the categories of `x_axis_data`, or over a continuous x axis when `x_axis_values` are given. Best for time-series trends, multi-series tracking, area fills, step functions, confidence bands, and directly labelled slope charts (`end_label`); smooth curves, steps, area fill, markers, mark lines and bands are [common options](#common-options).

<!-- guide: line -->

- category: core
- best_for: Time-series trends, multi-series comparisons, area fills (`fill: true` / `series_fill`), step functions (`step`), confidence/min-max envelopes (`band`), error bars, and directly labelled before/after slope charts (`end_label`).
- avoid_when: Use `bar` for sparse discrete buckets; `gantt` for task start/end durations; `scatter` when x-values are irregular unpaired measurements.
- alternatives: `bar`, `theme_river`, `scatter`, `gantt`
- primary_keys: `x_axis_data`, `x_axis_values`, `series_list`
- key_options: `x_axis_data`, `x_axis_values`, `series_list`, `series_fill`, `series_list.step`, `series_list.band`, `y_axis_configs.axis_inverse`, `end_label`
- note: Use `x_axis_values` for numeric/date x axes (numbers on a time axis are unix seconds); `end_label: "both"` + `end_label_formatter` creates slope charts.

<!-- keys: line -->

| Key | Type | Default | Description |
|---|---|---|---|
| `end_label` | `"none"` / `"end"` / `"start"` / `"both"` | `"none"` | Draw series labels next to line endpoints: right end only (`"end"`), left start only (`"start"`), or both ends (`"both"` for slope charts). |
| `end_label_formatter` | string |  | Custom label template for endpoint labels (e.g. `"{a} {c}%"`, supporting `{a}` series name, `{b}` category, `{c}` / `{t}` value). Defaults to `"<series name> <value>"`. |
| `end_label_avoid_overlap` | boolean | `true` | Vertically separates crowded labels at the same endpoint and draws subtle horizontal/angled leader ticks back to their line ends. |

<!-- example: line -->

```json
{
  "series_smooth": true,
  "x_axis_data": ["Mon", "Tue", "Wed", "Thu"],
  "series_list": [
    {
      "name": "Email",
      "data": [120, 132, null, 134],
      "mark_lines": [
        {"category": "average"}
      ]
    },
    {"name": "Search", "data": [220, 182, 191, 234], "fill": true}
  ]
}
```

## Pie

`PieChart::from_json` — Best for showing simple part-to-whole proportions (`<= 6` slices), donut rings, nested comparison rings (`ring`), or Nightingale rose magnitudes. Every series is one slice whose value is the sum of its `data`; nested `ring` slices split the space between `inner_radius` and `radius`.

<!-- guide: pie -->

- category: core
- best_for: Simple part-to-whole shares (`<= 6` slices), donut rings (`inner_radius > 0`), nested comparison rings (`ring`), and Nightingale rose magnitude slices (`rose_type: true`).
- avoid_when: Use `bar` / `horizontal_bar` for >6 categories or tiny share differences; `treemap` / `sunburst` for deep multi-level hierarchies.
- alternatives: `bar`, `horizontal_bar`, `treemap`, `sunburst`
- primary_keys: `series_list`
- key_options: `series_list`, `rose_type`, `inner_radius`, `end_angle`, `series_list.ring`
- note: Note `rose_type` defaults to `true`; set `rose_type: false` for proportional-angle pie/donut.

<!-- keys: pie -->

| Key | Type | Default | Description |
|---|---|---|---|
| `radius` | number | `150` | Outer radius of the pie in pixels. |
| `inner_radius` | number | `40` | Inner radius; above `0` the pie is a donut. |
| `rose_type` | boolean | `true` | Draws a nightingale rose: every slice has the same angle and its radius follows its value. `false` draws a plain pie. |
| `border_radius` | number |  | Corner radius of the slices. |
| `start_angle` | number | `0` | Angle the first slice starts at, in degrees clockwise from 12 o’clock. |
| `end_angle` | number |  | Angle the last slice ends at: the slices share the part of the circle between the two angles (`-90` to `90` is the upper half, a half doughnut). Default: a full turn after `start_angle`. |
| `series_label_position` | `"inside"` / `"outside"` | `"outside"` | Where the labels go: inside the slices, or outside with a leader line (the default). |
| `min_show_label_angle` | number | `0` | Slices spanning fewer degrees than this get no label. |
| `ring_gap` | number | `6` | Gap between two rings of nested pies (series with a `ring`), in pixels. |
| `avoid_label_overlap` | boolean | `false` | Shift outside slice labels vertically so neighboring callouts do not overlap. |

<!-- example: pie -->

```json
{
  "rose_type": false,
  "radius": 120,
  "inner_radius": 60,
  "series_list": [
    {"name": "Email", "data": [40]},
    {"name": "Search", "data": [38]},
    {"name": "Direct", "data": [32]}
  ]
}
```

## Radar

`RadarChart::from_json` — Best for multivariate profile comparisons across 3–8 shared `indicators` (e.g., skill matrices, scorecards, benchmark profiles). Every series is a polygon over `indicators`, filled unless `series_fill` is `false`; `"shape": "circle"` draws circular rings.

<!-- guide: radar -->

- category: core
- best_for: Comparing 3-8 bounded multivariate attributes per entity (skill profiles, vendor scorecards, model evals across shared `indicators`).
- avoid_when: Use `parallel` for >8 dimensions or vastly different unnormalized units; `horizontal_bar` when precise per-metric length comparison is required.
- alternatives: `parallel`, `horizontal_bar`, `polar_bar`
- primary_keys: `indicators`, `series_list`
- key_options: `indicators`, `series_list`, `shape`
- note: Set `shape: "circle"` for concentric circular web.

<!-- keys: radar -->

| Key | Type | Default | Description |
|---|---|---|---|
| `indicators` | object[] |  | The axes of the radar; every series has one value for each. |
| `split_number` | integer 0–1000 | `5` | Number of rings of the web; `0` means 5. |
| `shape` | `"polygon"` / `"circle"` | `"polygon"` | `polygon` draws a straight-sided web. `circle` draws concentric circles. The spokes are lines either way. |

### `indicators[]`

<!-- keys: radar.indicators -->

| Key | Type | Default | Description |
|---|---|---|---|
| `name` | string |  | Name of the indicator. |
| `min` | number | `0` | Value at the center of this axis. A value below it is drawn at the center. |
| `max` | number |  | Value at the outer ring. Raised to the largest value of the data when that is larger. |

<!-- example: radar -->

```json
{
  "indicators": [
    {"name": "Sales", "max": 6500},
    {"name": "Marketing", "max": 16000},
    {"name": "Support", "max": 30000}
  ],
  "series_list": [
    {"name": "Budget", "data": [4200, 3000, 20000]},
    {"name": "Spending", "data": [5000, 14000, 28000]}
  ]
}
```

## Scatter

`ScatterChart::from_json` — Best for two-variable correlation, 3-variable bubble charts (`bubble`), linear/polynomial regression (`regression`), marginal histograms (`marginal`), and 2D density contours (`contour`). Points sit on two value axes; series `data` is a flat list of `x, y` pairs (or `x, y, size` triples).

<!-- guide: scatter -->

- category: core
- best_for: Correlation between two numeric axes, 3-variable bubble charts (`bubble: true`), linear/polynomial regression fits (`regression`), marginal distributions (`marginal`), and 2D kernel density contours (`contour`).
- avoid_when: Use `histogram` or `box_plot` for 1D distributions per category; `heatmap` when points are already aggregated into a regular grid.
- alternatives: `histogram`, `box_plot`, `heatmap`, `line`
- primary_keys: `series_list`
- key_options: `series_list`, `bubble`, `regression`, `contour`, `marginal`
- note: `series_list[].data` is a flat list of `[x, y, ...]` pairs (or `[x, y, size, ...]` triples when `bubble: true`).

<!-- keys: scatter -->

| Key | Type | Default | Description |
|---|---|---|---|
| `series_symbol_sizes` | number[] |  | Radius of the markers of each series. |
| `bubble` | boolean | `false` | Bubble chart: the series data are `[x, y, size]` triples and the area of each marker follows its size. |
| `bubble_min_size` | number | `4` | Radius of the smallest bubble. |
| `bubble_max_size` | number | `30` | Radius of the largest bubble. |
| `series_symbols` | (string / object)[] |  | Marker of each series: its shape as a string (`"circle"`, `"triangle"`, `"rect"`, `"diamond"`), or an object with that `type` and a fill `color`. The size is `series_symbol_sizes`. By default the series cycle through the four shapes, in the color of the series. |
| `x_axis_config` | object |  | Configuration of the x axis, which is a value axis here. By default the same as the first of `y_axis_configs`. |
| `regression` | `"linear"` / `"exponential"` / `"logarithmic"` / `"polynomial"` |  | Draws the curve of this kind that fits the points of each series best (by least squares), in the color of the series. An exponential curve is fitted to the points above 0, a logarithmic one to the points right of 0. |
| `regression_order` | integer 0–1000 | `2` | Order of a `polynomial` regression, from 1 to 6. |
| `regression_label_show` | boolean | `false` | Writes the formula of each fitted curve at its end, e.g. `y = 1.5x + 2`. |
| `marginal` | object |  | Histograms of the points of this chart: the distribution of x above the plot and the distribution of y to its right. The bins span the axes, so a bar sits over the points it counts. `{}` turns them on. |
| `contour` | object |  | Unfilled density contours of the points. Each series is estimated with a Gaussian kernel, and the lines are drawn under the points in the color of the series. `{}` turns them on. |

### `marginal`

<!-- keys: scatter.marginal -->

| Key | Type | Default | Description |
|---|---|---|---|
| `size` | number | `64` | Height of the top histogram and width of the right one, in pixels. The plot keeps at least 40 pixels; a chart too small for that draws neither. |
| `bin_count` | integer 0–1000 | `0` | Bins along each axis. `0` derives the number from the points. Never more than 40. |
| `bar_gap` | number | `1` | Gap between adjacent bars, in pixels. |

### `contour`

<!-- keys: scatter.contour -->

| Key | Type | Default | Description |
|---|---|---|---|
| `levels` | integer 0–1000 | `4` | How many lines to draw, at `k / (levels + 1)` of the highest density. `4` is 20%, 40%, 60% and 80%. `0` is those four. Never more than 8. |
| `grid_size` | integer 0–1000 | `64` | Cells along each axis of the grid the density is estimated on. `0` is 64. Clamped to 16..=128. |

### `x_axis_config`

<!-- keys: scatter.x_axis_config = base.y_axis_configs -->

The same keys as [`y_axis_configs[]`](#y_axis_configs). What they say of the values of the axis is used — `axis_min`, `axis_max`, `axis_split_number`, `axis_formatter`; the font, the color and the line width of the x axis are those of the `x_axis_*` options.

<!-- example: scatter -->

```json
{
  "series_symbol_sizes": [6, 6],
  "series_list": [
    {"name": "Female", "data": [161.2, 51.6, 167.5, 59, 159.5, 49.2]},
    {"name": "Male", "data": [174, 65.6, 175.3, 71.8, 193.5, 80.7]}
  ]
}
```

## Candlestick

`CandlestickChart::from_json` — Best for financial OHLC price movements and trading period volatility. One candle per category of `x_axis_data`; series `data` is a flat list of four values per category: open, close, lowest, highest.

<!-- guide: candlestick -->

- category: core
- best_for: Financial OHLC market prices and volatility intervals over trading periods (`[open, close, lowest, highest]` per period).
- avoid_when: Use `line` (`band`) for statistical confidence intervals or single-price series.
- alternatives: `line`, `bar`
- primary_keys: `x_axis_data`, `series_list`
- key_options: `x_axis_data`, `series_list`, `candlestick_style`
- note: `data` packs 4 numbers per category: open, close, lowest, highest.

<!-- keys: candlestick -->

| Key | Type | Default | Description |
|---|---|---|---|
| `candlestick_up_color` | color | `#EC0000` | Fill color of the candles that close higher than they open. |
| `candlestick_up_border_color` | color | `#8A0000` | Border color of those candles. |
| `candlestick_down_color` | color | `#00DA3C` | Fill color of the candles that close lower than they open. |
| `candlestick_down_border_color` | color | `#008F28` | Border color of those candles. |
| `candlestick_style` | `"candle"` / `"ohlc"` | `"candle"` | Draws candles, or OHLC bars: a line from the lowest to the highest price with a tick to its left at the open and one to its right at the close. |

<!-- example: candlestick -->

```json
{
  "x_axis_data": ["2024-10-24", "2024-10-25", "2024-10-28"],
  "series_list": [
    {"name": "MA5", "data": [20, 34, 10, 38, 40, 35, 30, 50, 31, 38, 33, 44]}
  ]
}
```

## Table

`TableChart::from_json` — Best for structured tabular reports, scorecards with styled cells (`cell_styles`), and inline numeric `sparklines`. It does not take the common options: the keys below are all it accepts.

<!-- guide: table -->

- category: core
- best_for: Structured multi-column reports, financial sheets, styled status cells (`cell_styles`), and inline trend/bar sparklines (`sparklines`).
- avoid_when: Use `heatmap` for pure numeric matrices; `stat` for large KPI summary numbers.
- alternatives: `heatmap`, `stat`, `bullet`
- primary_keys: `data`
- key_options: `data`, `sparkline_type`, `text_aligns`, `cell_styles`
- note: First row of `data` is the header; any cell set to a `number[]` array renders an inline sparkline.

<!-- keys: table -->

| Key | Type | Default | Description |
|---|---|---|---|
| `theme` | string / object | `"light"` | Name of a registered theme (`light`, `dark`, `ant`, `vintage`, `shine`, `walden`, `westeros`, `chalk`, `grafana`, `shadcn`, or added with `add_theme`), or an [inline theme object](#inline-theme-object) (`{"extends": "...", ...}`). An unknown theme name or key is an error. |
| `width` | number > 0 | `600` | Width of the chart in pixels. |
| `height` | number > 0 |  | Ignored: a table is as high as its rows. |
| `x` | number | `0` | Horizontal offset of the chart inside the SVG. |
| `y` | number | `0` | Vertical offset of the chart inside the SVG. |
| `font_family` | string | `"Roboto"` | Font family of every text. Unregistered names are not rejected: they stay in the SVG while text width measurement silently falls back to `"Roboto"` (see [Fonts](./guide.md#fonts)). |
| `background_color` | color | theme | Background color behind the title; the rows have `header_background_color` and `body_background_colors`. |
| `title_text` | string |  | Title text; no title is drawn when empty. |
| `title_font_size` | number | `18` | Title font size. |
| `title_font_color` | color | theme | Title font color. |
| `title_font_weight` | string | `"bold"` | Title font weight, e.g. `"bold"`. |
| `title_margin` | margin |  | Margin around the title. |
| `title_align` | `"left"` / `"center"` / `"right"` | `"center"` | Horizontal alignment of the title. |
| `title_height` | number | `45` | Height reserved for the title row. |
| `sub_title_text` | string |  | Sub-title text, drawn under the title. |
| `sub_title_font_size` | number | `14` | Sub-title font size. |
| `sub_title_font_color` | color | theme | Sub-title font color. |
| `sub_title_font_weight` | string |  | Sub-title font weight, e.g. `"bold"`. |
| `sub_title_margin` | margin |  | Margin around the sub-title. |
| `sub_title_align` | `"left"` / `"center"` / `"right"` | `"center"` | Horizontal alignment of the sub-title. |
| `sub_title_height` | number | `20` | Height reserved for the sub-title row. |
| `data` | (string / number / boolean / null / number[])[][] |  | The rows of the table, each an array of cells; the first row is the header. A cell is a string, a number or boolean (written as it is) or `null` (empty); an array of numbers is a sparkline, drawn in place of text: a small line of the values, from the lowest at the bottom of the cell to the highest at the top, with a dot on the last of them. A `null` in it leaves a gap. |
| `spans` | number[] |  | Width of each column: values below 1 are shares of the table width, larger ones pixels; the other columns share the rest. |
| `text_aligns` | string[] |  | Alignment of the text of each column: `"left"`, `"center"` or `"right"`. |
| `sparkline_type` | `"line"` / `"bar"` | `"line"` | What the sparklines are drawn as: a line, or a bar for each value, from 0. |
| `sparkline_color` | color |  | Color of the sparklines; by default the first color of the palette of the theme. |
| `border_color` | color | theme | Color of the lines between the rows. |
| `border_width` | number | `1` | Width of the lines between the rows, and of the outer border. |
| `header_row_padding` | margin | `{"left": 10, "top": 8, "right": 10, "bottom": 8}` | Padding of the header row. |
| `header_row_height` | number | `30` | Smallest height of the header row. |
| `header_font_size` | number | `14` | Font size of the header. |
| `header_font_color` | color | theme | Font color of the header. |
| `header_font_weight` | string |  | Font weight of the header, e.g. `"bold"`. |
| `header_background_color` | color | theme | Background color of the header. |
| `body_row_padding` | margin | `{"left": 10, "top": 5, "right": 10, "bottom": 5}` | Padding of the body rows. |
| `body_row_height` | number | `30` | Smallest height of a body row. |
| `body_font_size` | number | `14` | Font size of the body. |
| `body_font_color` | color | theme | Font color of the body. |
| `body_font_weight` | string |  | Font weight of the body, e.g. `"bold"`. |
| `body_background_colors` | color[] | theme | Background colors of the body rows, taken in turn. |
| `outlined` | boolean | `false` | Draws a border around the table. |
| `cell_styles` | object[] |  | Styles of single cells. |
| `texts` | object[] |  | Texts written over the table: a copyright line, a watermark. See [`texts[]`](#texts). |
| `compact` | boolean | `false` | Emits compact SVG: the same picture, typically 20–30% smaller. |
| `text_as_paths` | boolean | `false` | Converts every `<text>` element into self-contained glyph `<path>` elements wrapped in `<g aria-label="...">`. |
| `dark_theme` | string / object |  | Optional dark-mode theme name or [color-only inline override object](#adaptive-dark-theme-object) emitting `@media (prefers-color-scheme: dark)` CSS classes. |
| `animation` | boolean / object | `false` | Staggers table rows and sparklines as the table appears (`true` uses the defaults, or pass `duration_ms`, `stagger_ms`, `easing`). See [`animation`](#animation). |
| `sketch` | boolean / object | `false` | Draws the table in a hand-drawn sketch style (`true` uses the defaults, or pass `roughness`, `seed`, `font_family`). See [`sketch`](#sketch). |

### `cell_styles[]`

<!-- keys: table.cell_styles -->

| Key | Type | Default | Description |
|---|---|---|---|
| `indexes` | [integer, integer] |  | The cell as `[row, column]`, counted from 0 with the header as row 0. |
| `font_color` | color |  | Font color of the cell. |
| `font_weight` | string |  | Font weight of the cell. |
| `background_color` | color |  | Background color of the cell. |

<!-- example: table -->

```json
{
  "title_text": "NASDAQ",
  "data": [
    ["Name", "Price", "Change"],
    ["Datadog Inc", "97.32", "-7.49%"],
    ["Hashicorp Inc", "28.66", "-9.25%"]
  ],
  "text_aligns": ["left", "center", "right"],
  "body_font_weight": "bold",
  "cell_styles": [
    {"indexes": [1, 2], "font_color": "#fff", "background_color": "#2d7c2b"}
  ]
}
```

## Heatmap

`HeatmapChart::from_json` — Best for 2D matrix intensity, correlation tables, punch cards, cohort retention, or hour-by-weekday density grids. Cells span `x_axis_data` and `y_axis_data`, colored by value; data live in `series`, not `series_list`.

<!-- guide: heatmap -->

- category: core
- best_for: 2D matrix intensity, punch cards, cohort retention tables, correlation matrices, or hour-by-weekday patterns across two categorical axes (`x_axis_data` x `y_axis_data`).
- avoid_when: Use `calendar` when one axis is continuous calendar dates; `table` when exact cell text/sparklines matter more than color intensity.
- alternatives: `calendar`, `table`, `scatter`
- primary_keys: `x_axis_data`, `y_axis_data`, `series`
- key_options: `x_axis_data`, `y_axis_data`, `series`, `series.thresholds`, `series.symbol`
- note: Data lives in `series.data` (not `series_list`); `series.symbol: "circle"` renders a punch card.

<!-- keys: heatmap -->

| Key | Type | Default | Description |
|---|---|---|---|
| `y_axis_data` | string[] |  | Labels of the y axis: the categories from bottom to top. |
| `series` | object |  | The cells and how their values map to colors. |

### `series`

<!-- keys: heatmap.series -->

| Key | Type | Default | Description |
|---|---|---|---|
| `min` | number | `0` | Value shown in `min_color`. |
| `max` | number | `0` | Value shown in `max_color`; `0` takes the largest value of the data. |
| `min_color` | color | `#F0D99C` | Color of the smallest value. |
| `max_color` | color | `#BF444C` | Color of the largest value. |
| `min_font_color` | color | `#464646` | Font color of the labels on cells with low values; with `colors`, `steps` or `thresholds`, on light cells. |
| `max_font_color` | color | `#EEEEEE` | Font color of the labels on cells with high values; with `colors`, `steps` or `thresholds`, on dark cells. |
| `colors` | color[] |  | The colors of the scale, from the smallest value to the largest. Two or more take the place of `min_color` and `max_color`: the scale goes through all of them. |
| `steps` | integer 0–1000 | `0` | Number of classes of the same width the values are sorted into, each drawn in one color, instead of a continuous scale; `0` and `1` keep it continuous. With as many `colors` as steps, every class has one of them. |
| `thresholds` | number[] |  | The values where one class ends and the next begins; takes the place of `steps`. A value below the first one is in the first class. |
| `symbol` | `"rect"` / `"circle"` | `"rect"` | Fills the cells (`rect`), or draws a circle in each cell that has a value, its area following the value — a punch card. The circles of a row lie on a line; they carry no label. |
| `data` | [integer, number][] |  | The cells as `[index, value]`, where `index` = y index × number of x categories + x index. |

<!-- example: heatmap -->

```json
{
  "x_axis_data": ["12a", "6a", "12p"],
  "y_axis_data": ["Sat", "Sun"],
  "series": {
    "min": 0,
    "max": 10,
    "data": [[0, 9], [1, 3], [2, 6], [3, 8], [4, 2], [5, 5]]
  }
}
```

## Funnel

`FunnelChart::from_json` — Best for monotonic conversion pipelines and stage-by-stage drop-off rates (e.g., impressions -> clicks -> signups -> orders). Every series is one stage whose value is the sum of its `data`.

<!-- guide: funnel -->

- category: core
- best_for: Monotonic stage-by-stage drop-off and conversion pipelines (impressions -> clicks -> signups -> paid orders, hiring stages).
- avoid_when: Use `sankey` if stages branch or split across multiple paths; `bar` if stages do not represent a funnel sequence.
- alternatives: `sankey`, `bar`, `horizontal_bar`
- primary_keys: `series_list`
- key_options: `series_list`, `series_label_position`, `sort_ascending`
- note: Each series represents one funnel stage; set `series_label_position: "inside"` or `"right"`.

<!-- keys: funnel -->

| Key | Type | Default | Description |
|---|---|---|---|
| `funnel_gap` | number | `2` | Gap between the stages in pixels. |
| `min_width` | number | `20` | Width of the narrowest stage in pixels. |
| `sort_ascending` | boolean | `false` | Puts the smallest value at the top instead of the largest. |
| `series_label_position` | `"inside"` / `"left"` / `"right"` | `"right"` | Where the labels go: inside the stages, or to their left or right. |
| `funnel_align` | `"left"` / `"center"` / `"right"` | `"center"` | Horizontal alignment of the stages. |

<!-- example: funnel -->

```json
{
  "series_label_position": "inside",
  "series_list": [
    {"name": "Show", "data": [100]},
    {"name": "Click", "data": [80]},
    {"name": "Order", "data": [20]}
  ]
}
```

## Waterfall

`WaterfallChart::from_json` — Best for budget/profit bridges and cumulative positive-negative change breakdowns showing how steps build from an opening balance to subtotals/totals. Bars start where the previous one ended; values live in `data`, one per category of `x_axis_data`.

<!-- guide: waterfall -->

- category: core
- best_for: Financial/budget bridges, revenue-to-profit breakdowns, and inventory deltas showing how positive and negative steps accumulate from start to subtotal/total (`[val, is_total]`).
- avoid_when: Use stacked `bar` when comparing sub-parts of independent totals rather than sequential carry-over.
- alternatives: `bar`, `horizontal_bar`
- primary_keys: `x_axis_data`, `data`
- key_options: `x_axis_data`, `data`
- note: Each entry in `data` is `[value, is_total]` where `is_total: true` draws a running subtotal/total bar.

<!-- keys: waterfall -->

| Key | Type | Default | Description |
|---|---|---|---|
| `label_show` | boolean | `true` | Shows the value of every bar as a label. |
| `connector_line_show` | boolean | `true` | Draws a dashed line from each bar to the next. |
| `connector_line_dash_array` | string | `"4,4"` | Dashes of the connector lines, as the `stroke-dasharray` of SVG takes them; `""` draws solid lines. |
| `bar_width_ratio` | number | `0.6` | Share of a category’s width taken by its bar, from 0 to 1. |
| `increase_color` | color | theme | Color of the bars that add to the total. |
| `decrease_color` | color | `#EE6666` | Color of the bars that take from the total. |
| `total_color` | color | theme | Color of the bars that show the running total. |
| `data` | (number / [number, boolean])[] |  | One entry per category: a number (the change), or `[value, is_total]`, where a total shows the sum so far instead of a change. |

<!-- example: waterfall -->

```json
{
  "x_axis_data": ["Revenue", "Cost", "Tax", "Profit"],
  "data": [[900, false], [-345, false], [-108, false], [0, true]]
}
```

## Calendar

`CalendarChart::from_json` — Best for tracking daily activity, commits, incidents, or streaks across months or a full year as a colored day-square grid. Size is controlled by `cell_size` and `cell_gap` rather than `width` and `height`.

<!-- guide: calendar -->

- category: core
- best_for: Daily activity density over months or a full year (commit heatmaps, SLA incidents, habit/attendance streaks per date).
- avoid_when: Use `heatmap` for non-date 2D matrices (e.g., hour x weekday); `timeline` for milestone cards.
- alternatives: `heatmap`, `timeline`
- primary_keys: `start_date`, `end_date`, `data`
- key_options: `start_date`, `end_date`, `data`, `cell_size`, `cell_gap`
- note: Chart dimensions grow from `cell_size` and `cell_gap` rather than fixed `width`/`height`.

<!-- keys: calendar -->

| Key | Type | Default | Description |
|---|---|---|---|
| `start_date` | string |  | First day shown, as `"YYYY-MM-DD"`. Default: January 1st of the current year. |
| `end_date` | string |  | Last day shown, as `"YYYY-MM-DD"`. Default: December 31st of the current year. |
| `min` | number | `0` | Value shown in `min_color`; `0` takes the smallest value of the data. |
| `max` | number | `0` | Value shown in `max_color`; `0` takes the largest value of the data. |
| `min_color` | color | `#EBEDF0` | Color of the days with the smallest value. |
| `max_color` | color | `#216E39` | Color of the days with the largest value. |
| `colors` | color[] |  | The colors of the scale, from the smallest value to the largest. Two or more take the place of `min_color` and `max_color`: the scale goes through all of them. |
| `steps` | integer 0–1000 | `0` | Number of classes of the same width the values are sorted into, each drawn in one color, instead of a continuous scale; `0` and `1` keep it continuous. With as many `colors` as steps, every class has one of them. |
| `thresholds` | number[] |  | The values where one class ends and the next begins; takes the place of `steps`. A value below the first one is in the first class. |
| `empty_color` | color | theme | Color of the days without a value. |
| `cell_size` | number | `13` | Side of a day square in pixels. |
| `cell_gap` | number | `3` | Gap between the squares in pixels. |
| `month_label_height` | number | `20` | Height of the row of month names above the grid. |
| `week_label_width` | number | `30` | Width of the column of weekday names left of the grid. |
| `show_dow_labels` | (integer 0–6)[] | `[1, 3, 5]` | The weekdays that are named, as numbers from 0 (Sunday) to 6 (Saturday). |
| `data` | [date, number][] |  | The values: `["YYYY-MM-DD", value]` for each day. |

<!-- example: calendar -->

```json
{
  "start_date": "2024-01-01",
  "end_date": "2024-03-31",
  "data": [["2024-01-05", 3], ["2024-02-10", 7], ["2024-03-21", 5]]
}
```

## Gauge

`GaugeChart::from_json` — Best for single-value capacity/SLA attainment dials, segmented threshold gauges (`thresholds`), or concentric activity rings (`multi_ring`). Every series plots the first value of its `data` along the scale.

<!-- guide: gauge -->

- category: core
- best_for: Single-value capacity/SLA attainment dials (`gauge`), multi-segment threshold arcs (`thresholds`), or concentric activity rings (`multi_ring: true`).
- avoid_when: Use `bullet` or `stat` when displaying 4+ KPIs cleanly without wasting space.
- alternatives: `bullet`, `stat`, `polar_bar`
- primary_keys: `series_list`, `min`, `max`
- key_options: `series_list`, `thresholds`, `multi_ring`, `min`, `max`, `value_precision`, `value_formatter`
- note: `multi_ring: true` renders concentric progress rings for multiple series; `value_precision` (`0`-`20`) fixes decimal places (with trailing zeros) on series values.

<!-- keys: gauge -->

| Key | Type | Default | Description |
|---|---|---|---|
| `min` | number | `0` | Value at the start of the scale. |
| `max` | number | `100` | Value at the end of the scale. |
| `start_angle` | number | `225` | Angle the scale starts at, in degrees clockwise from 12 o’clock. `0` selects the default: write `360` to start at 12 o’clock. |
| `sweep_angle` | number | `270` | Angle the scale spans, in degrees clockwise. |
| `radius` | number | `0` | Outer radius in pixels; `0` fits the plot. |
| `arc_width` | number | `15` | Thickness of the arc in pixels. |
| `background_arc_color` | color | `#E6E6E6` | Color of the part of the arc that is not filled. |
| `show_pointer` | boolean | `true` | Draws the needle. |
| `pointer_color` | color |  | Color of the needle; by default the color of the first series. |
| `show_axis_label` | boolean | `true` | Writes the minimum and maximum at the ends of the arc. |
| `split_number` | integer 0–1000 | `5` | Number of intervals between the major ticks. |
| `value_formatter` | string | `"{c}"` | Format of the value shown in the center: `{c}` is the value. |
| `value_precision` | integer 0–20 |  | Decimal places of the series values written on the gauge (the value in the center, or the list of values), zeros kept: `2` writes `94.30`. By default at most one, without a trailing zero. |
| `thresholds` | number[] |  | The values where one segment of the scale ends and the next begins. With thresholds the arc shows the segments, each in a color of its own, instead of the progress, and a pointer takes the color of the segment it points at. |
| `colors` | color[] |  | The colors of the segments, from the lowest to the highest. Default: the colors of the series. |
| `multi_ring` | boolean | `false` | Draws every series as a ring of progress of its own, one inside the other, with the values listed in the middle, instead of as pointers on one dial. |

<!-- example: gauge -->

```json
{
  "min": 0,
  "max": 100,
  "value_formatter": "{c}%",
  "series_list": [
    {"name": "CPU", "data": [72]}
  ]
}
```

## Bullet

`BulletChart::from_json` — Best for benchmarking multiple KPIs against targets and poor/fair/good threshold bands in a compact space (prefer over multiple gauges). Each row in `bullets` has its own scale, bar, target marker, and bands; takes no `series_list`.

<!-- guide: bullet -->

- category: core
- best_for: Dense KPI benchmark rows comparing current `value` against a `target` line and poor/fair/good background `ranges`, each row with its own scale.
- avoid_when: Use `stat` for card grids with sparklines/deltas; `gauge` when a visual speedometer metaphor is explicitly desired.
- alternatives: `stat`, `gauge`, `horizontal_bar`
- primary_keys: `bullets`
- key_options: `bullets`, `label_show`, `range_colors`
- note: Each entry in `bullets` has `name`, `value`, `target`, and `ranges`; fits multiple KPIs cleanly where one gauge would waste space.

<!-- keys: bullet -->

| Key | Type | Default | Description |
|---|---|---|---|
| `bullets` | object[] |  | The measures, one row each, from the top down. See [`bullets[]`](#bullets). |
| `range_colors` | color[] |  | Colors of the bands, from the first one on. Without them the bands are shades of the text color, the first one the darkest. A measure for which less is better, a waiting time, wants them the other way round. |
| `target_color` | color |  | Color of the target lines; by default that of the title. |
| `label_show` | boolean | `false` | Writes the value of each row to the right of it, in the format of `series_label_formatter`: `{c}` is the value and `{b}` the name. |

The names are written in the font of the x axis, and the scale below each row in the font, the color and the format (`axis_formatter`) of the first of `y_axis_configs`, as the value axis of a horizontal bar chart is; `x_axis_hidden` leaves the scales out. The ticks of a scale are round numbers that the chart picks: `axis_split_number` is not used. With `tooltip_show` a bar tells its name and value on hover.

### `bullets[]`

<!-- keys: bullet.bullets -->

| Key | Type | Default | Description |
|---|---|---|---|
| `name` | string |  | Name of the measure, written to the left of its row; cut with an ellipsis where it is wider than a third of the chart. |
| `value` | number |  | The value, drawn as a bar from 0, or from the start of the scale where 0 is not on it. Without one the row has no bar. |
| `target` | number |  | The value aimed at, drawn as a line across the bar. |
| `ranges` | number[] |  | Where the bands behind the bar end: the first reaches from the start of the scale to the first of them, the next from there to the second, and so on. Without them there is one band, all along. |
| `min` | number |  | The start of the scale. Default: 0, or a round number below the smallest value where that is below 0. |
| `max` | number |  | The end of the scale. Default: the first round number from the largest of the value, the target and the ranges on. |
| `color` | color |  | Color of the bar; by default the first color of the palette. |

<!-- example: bullet -->

```json
{
  "label_show": true,
  "bullets": [
    {"name": "Done in time (%)", "value": 92, "target": 95, "ranges": [80, 90, 100], "max": 100},
    {"name": "Wait (min)", "value": 12, "target": 10, "ranges": [10, 20, 30]}
  ]
}
```

## Stat

`StatChart::from_json` — Best for executive KPI summary card grids displaying headline values, period-over-period delta badges, units, and optional inline sparklines. It takes no `series_list` and auto-fits `natural_height` when `height` is omitted.

<!-- guide: stat -->

- category: core
- best_for: KPI executive summary cards laid out in a grid showing headline metric values, period-over-period `delta` badges, units, and optional inline `sparkline` trends.
- avoid_when: Use `bullet` to benchmark metrics against targets and qualitative zones; `gauge` for a single dial progress indicator.
- alternatives: `bullet`, `gauge`, `table`
- primary_keys: `items`
- key_options: `items`, `columns`, `sparkline_type`, `value_formatter`, `delta_formatter`
- note: Each entry in `items` accepts `label`, `value` or `value_text`, `unit`, `delta`, `delta_label`, and `sparkline`; auto-fits height when omitted.

<!-- keys: stat -->

| Key | Type | Default | Description |
|---|---|---|---|
| `items` | object[] |  | The KPI cards, laid out left-to-right, top-to-bottom. See [`items[]`](#items). |
| `columns` | integer ≥ 0 | `0` | Number of columns; `0` places all cards in a single row. |
| `gap` | number | `12` | Gap between cards in pixels. |
| `card_height` | number | `104` | Target height of each card in pixels when sizing the chart naturally. |
| `value_formatter` | string | `"{t}"` | Format for `value` using `{c}` (raw) or `{t}` (thousands-grouped) placeholders. |
| `delta_formatter` | string | `"{c}%"` | Format for the magnitude `|delta|`; a direction triangle indicates the sign. |
| `up_color` | color | `#3BA272` | Color for positive deltas; swap with `down_color` for red-up / green-down conventions. |
| `down_color` | color | `#EE6666` | Color for negative deltas. |
| `card_background_color` | color | theme | Card fill color; defaults to the chart or theme `background_color`. |
| `card_border_color` | color | theme | Card border color; defaults to the theme's `table_border_color`. |
| `card_radius` | number | `6` | Corner radius of each card in pixels. |
| `value_font_size` | number | `28` | Font size of the primary value text in pixels. |
| `label_font_size` | number | `14` | Font size of the card label and delta row in pixels. |
| `sparkline_type` | `"line"` / `"bar"` | `"line"` | Style of the optional sparkline drawn in each card. |

### `items[]`

<!-- keys: stat.items -->

| Key | Type | Default | Description |
|---|---|---|---|
| `label` | string |  | Card title shown at the top-left of the card. |
| `value` | number |  | Numeric value of the KPI; missing or `null` renders as `"-"`. |
| `value_text` | string |  | Explicit text shown instead of formatting `value`. |
| `unit` | string |  | Optional unit appended to the formatted `value` (for example `"ms"` or `"%"`). |
| `delta` | number |  | Period-over-period change (`> 0` up, `< 0` down, `0` flat). |
| `delta_label` | string |  | Context text following the formatted delta (for example `"vs yesterday"`). |
| `sparkline` | number[] |  | Optional inline trend values drawn as a sparkline in the lower-right corner. |
| `color` | color |  | Color override for the card's value text and sparkline. |

<!-- example: stat -->

```json
{
  "items": [
    {"label": "Orders", "value": 3204, "delta": 12.5, "sparkline": [3, 4, 3.5, 5, 6]},
    {"label": "Latency", "value": 182, "unit": "ms", "delta": -8.1}
  ]
}
```

## Timeline

`TimelineChart::from_json` — Best for narrative product roadmaps, quarterly release plans, project history milestones, and incident timelines. Places periods left-to-right with optional `section` bands and stacked event cards; takes no `series_list` and auto-fits `natural_height` when `height` is omitted.

<!-- guide: timeline -->

- category: core
- best_for: Narrative roadmaps, quarterly product plans, company history milestones, and incident timelines grouping vertical event cards under horizontal period columns and `section` bands.
- avoid_when: Use `gantt` for overlapping task duration bars and completion percentages; `calendar` for per-day density grids.
- alternatives: `gantt`, `calendar`, `mermaid`
- primary_keys: `periods`
- key_options: `periods`, `period_gap`, `event_gap`
- note: Each period in `periods` has `label`, `events` (strings), optional `section` grouping, and `color`; height auto-fits when omitted.

<!-- keys: timeline -->

| Key | Type | Default | Description |
|---|---|---|---|
| `periods` | object[] |  | Time periods arranged left-to-right along the timeline. See [`periods[]`](#periods). |
| `period_gap` | number | `12` | Horizontal gap between adjacent period columns in pixels. |
| `event_gap` | number | `8` | Vertical gap between stacked event cards in pixels. |
| `period_height` | number | `36` | Height of each period header box in pixels. |
| `period_font_size` | number | `14` | Font size of section bands and period headers in pixels. |
| `event_font_size` | number | `12` | Font size of event card text in pixels. |
| `event_max_lines` | integer ≥ 0 | `3` | Maximum wrapped lines per event card before truncating with an ellipsis. |
| `line_color` | color | theme | Color of the horizontal axis line; defaults to `x_axis_stroke_color`. |

### `periods[]`

<!-- keys: timeline.periods -->

| Key | Type | Default | Description |
|---|---|---|---|
| `label` | string |  | Period label displayed inside the header box (for example `"2024 Q1"`). |
| `events` | string[] |  | Milestone descriptions stacked top-to-bottom beneath this period. |
| `section` | string |  | Optional section name; consecutive periods sharing the same section share a band and palette color. |
| `color` | color |  | Color override for the period header, axis dot, and event cards. |

<!-- example: timeline -->

```json
{
  "periods": [
    {"label": "2024 Q1", "section": "Launch", "events": ["Beta"]},
    {"label": "2024 Q2", "section": "Launch", "events": ["GA", "1k users"]}
  ]
}
```

## Treemap

`TreemapChart::from_json` — Best for space-filling hierarchical part-to-whole comparisons where leaf rectangle areas reflect quantitative weights (e.g., disk usage, budget breakdown, portfolio allocation). Flat items use `series_list`; nested trees use `series_data`.

<!-- guide: treemap -->

- category: core
- best_for: Space-filling rectangular comparison of weighted leaf items and nested hierarchical groups (`series_data`), optimizing area readability for budgets, disk usage, or portfolio weights.
- avoid_when: Use `sunburst` to emphasize parent-to-child ring depth; `pie` when there is only 1 flat level and `<= 6` slices.
- alternatives: `sunburst`, `tree`, `pie`, `mermaid`
- primary_keys: `series_data`, `series_list`
- key_options: `series_data`, `series_list`
- note: Use nested `series_data` (`{"name", "value", "children"}`) for hierarchical partitions.

<!-- keys: treemap -->

| Key | Type | Default | Description |
|---|---|---|---|
| `item_gap` | number | `2` | Gap between adjacent cells in pixels. |
| `series_data` | object[] |  | Nested data; when set it takes the place of `series_list`, and every branch is divided into its children. |

### `series_data[]`

<!-- keys: treemap.series_data -->

| Key | Type | Default | Description |
|---|---|---|---|
| `name` | string |  | Name of the node, shown as its label. |
| `value` | number |  | Value of a leaf; a node with children is as large as their sum. |
| `color` | color |  | Color of the node; by default taken from the palette. |
| `children` | object[] |  | The child nodes, each with the same keys. |

<!-- example: treemap -->

```json
{
  "series_data": [
    {
      "name": "Docs",
      "children": [
        {"name": "Guides", "value": 6},
        {"name": "API", "value": 4}
      ]
    },
    {"name": "Media", "value": 5}
  ]
}
```

## Box plot

`BoxPlotChart::from_json` — Best for comparing medians, quartiles, spread, and distributions across categories via five-number box plots (`box_series`) or mirrored kernel-density violin plots (`violin_series` / `box_style: "violin"`).

<!-- guide: box_plot -->

- category: core
- best_for: Comparing statistical spread, median, quartiles, and outliers across categories using five-number summaries (`box_series`), mirrored kernel-density violin plots (`violin_series` / `box_style: "violin"`), or stacked ridgeline distributions (`box_style: "ridgeline"`).
- avoid_when: Use `histogram` for detailed single-distribution binning; `bar` (`dumbbell`) for simple two-point comparisons.
- alternatives: `histogram`, `scatter`, `bar`
- primary_keys: `x_axis_data`, `box_series`, `violin_series`
- key_options: `x_axis_data`, `box_series`, `violin_series`, `box_style`, `ridgeline_overlap`
- note: Use `box_series` (`[min, q1, median, q3, max]`) or `violin_series` for raw distribution samples; set `box_style: "violin"` for mirrored contours or `box_style: "ridgeline"` for overlapping ridge rows on a shared value axis.

<!-- keys: box_plot -->

| Key | Type | Default | Description |
|---|---|---|---|
| `box_series` | object[] |  | The series of boxes (`[min, q1, median, q3, max]`); takes the place of `series_list`. |
| `violin_series` | object[] |  | Raw per-category observation arrays drawn as mirrored 1D kernel-density violin contours (or stacked ridge rows when `box_style: "ridgeline"`). |
| `box_style` | `"box"` / `"violin"` / `"ridgeline"` | `"box"` | Rendering style: classic Tukey boxes (`"box"`), violin contours (`"violin"`), or horizontal ridgeline curves (`"ridgeline"`). |
| `inner_box_show` | boolean | `true` | Draws the whisker spine, inner IQR rectangle, and median dot inside each violin, or the vertical median line in ridgeline mode. |
| `bandwidth` | number > 0 |  | Fixed 1D Gaussian KDE bandwidth in axis units (log exponent units on log axes); omitted uses Silverman's rule of thumb. |
| `ridgeline_overlap` | 0..=1 | `0.5` | Vertical peak overlap ratio for `box_style: "ridgeline"` (`0.0` = no overlap, `0.5` = half-row overlap, `1.0` = tall overlapping peaks). |

### `box_series[]`

<!-- keys: box_plot.box_series -->

| Key | Type | Default | Description |
|---|---|---|---|
| `name` | string |  | Name of the series, shown in the legend. |
| `index` | integer ≥ 0 |  | Position in the color palette; by default the position of the series. |
| `data` | [number, number, number, number, number][] |  | One box per category: `[min, q1, median, q3, max]`. |

### `violin_series[]`

<!-- keys: box_plot.violin_series -->

| Key | Type | Default | Description |
|---|---|---|---|
| `name` | string |  | Name of the series, shown in the legend. |
| `index` | integer ≥ 0 |  | Position in the color palette; by default the position of the series. |
| `data` | number[][] |  | One array of raw observations per category (`null` entries skipped). |

<!-- example: box_plot -->

```json
{
  "x_axis_data": ["Mon", "Tue"],
  "box_series": [
    {
      "name": "Latency",
      "data": [[655, 850, 940, 980, 1175], [672, 800, 845, 885, 1012]]
    }
  ]
}
```

## Sunburst

`SunburstChart::from_json` — Best for multi-level hierarchical composition shown as concentric rings, making parent-to-child drill-down shares clear across levels. Every level of `series_data` forms a ring with arc length proportional to value.

<!-- guide: sunburst -->

- category: core
- best_for: Multi-level hierarchical composition shown as concentric rings (`inner_radius` -> outer leaves), tracing how sub-branches roll up into parent shares.
- avoid_when: Use `treemap` when leaf area precision matters more than explicit depth rings; `tree` for topology without numeric weights.
- alternatives: `treemap`, `tree`, `pie`
- primary_keys: `series_data`, `folded`
- key_options: `series_data`, `folded`, `layout`, `icicle_orient`, `inner_radius`
- note: Each level of `series_data` maps to an outer concentric ring; set `layout: "icicle"` for rectangular level bands (with `icicle_orient: "bottom_up"` and `folded` for `perf` / `inferno` flame graphs). `series_data` and `folded` are mutually exclusive.

<!-- keys: sunburst -->

| Key | Type | Default | Description |
|---|---|---|---|
| `series_data` | object[] |  | The roots of the hierarchy; several roots share the circle. Mutually exclusive with `folded`. |
| `folded` | string |  | Folded stack lines (`frame1;frame2 count` per line, as emitted by `perf` or `inferno`); merges shared prefixes, sorts siblings alphabetically, and colors frames deterministically by name. Mutually exclusive with `series_data`. |
| `layout` | `"sunburst"` / `"icicle"` | `"sunburst"` | Layout geometry: polar concentric rings (`"sunburst"`) or rectangular hierarchy bands (`"icicle"`). |
| `icicle_orient` | `"top_down"` / `"bottom_up"` | `"top_down"` | Growth direction when `layout` is `"icicle"`: root at top growing down (`"top_down"`) or flame graph with root at bottom growing up (`"bottom_up"`). |
| `min_frame_width` | >= 0 | `0.5` | Minimum rectangle width in pixels required to draw a frame when `layout` is `"icicle"` (narrower frames still reserve horizontal span). |
| `radius` | number | `0` | Outer radius in pixels; `0` fits the plot. |
| `inner_radius` | number | `0` | Radius of the hole in the center. |
| `start_angle` | number | `0` | Angle the first root starts at, in degrees clockwise from 12 o’clock. |
| `level_thickness` | number[] |  | Relative thickness of each ring (or icicle row), from the center/root outwards; levels without one count as `1`. |

### `series_data[]`

<!-- keys: sunburst.series_data -->

| Key | Type | Default | Description |
|---|---|---|---|
| `name` | string |  | Name of the node, shown as its label. The label is written along the arc of the node where the arc is long enough for it. Where it is too short, the label is turned to run along the radius instead, if the ring is thick enough for it and the node as wide as a line of text; a label that fits neither way is left out. |
| `value` | number |  | Value of a leaf; a node with children is as large as their sum. |
| `color` | color |  | Color of the node; by default taken from the palette. |
| `children` | object[] |  | The child nodes, each with the same keys. |

<!-- example: sunburst -->

```json
{
  "inner_radius": 30,
  "series_data": [
    {
      "name": "Grandpa",
      "children": [
        {"name": "Uncle Leo", "value": 15},
        {
          "name": "Father",
          "children": [
            {"name": "Me", "value": 5},
            {"name": "Brother", "value": 1}
          ]
        }
      ]
    }
  ]
}
```

## Sankey

`SankeyChart::from_json` — Best for multi-stage directed flow volumes and resource/budget/traffic attribution (e.g., energy grids, cost breakdown, funnel branching). Nodes align in columns connected by value-proportional ribbons.

<!-- guide: sankey -->

- category: core
- best_for: Multi-stage conserved flow volumes (energy grids, budget allocation, user funnel branching, cloud cost attribution) from left to right or top to bottom.
- avoid_when: Use `chord` for bidirectional/cyclic flows within one closed set of entities; `funnel` for strict linear conversion stages.
- alternatives: `chord`, `funnel`, `graph`, `lines`, `mermaid`
- primary_keys: `nodes`, `links`
- key_options: `nodes`, `links`, `orient`, `link_gradient`
- note: Nodes can be omitted and derived from `links`; supports `orient: "vertical"`.

<!-- keys: sankey -->

| Key | Type | Default | Description |
|---|---|---|---|
| `nodes` | object[] |  | The nodes. Optional: nodes are derived from the names in `links`, in first-seen order; list them to fix their order or colors. |
| `links` | object[] |  | The directed flows between the nodes. |
| `node_width` | number | `16` | Width of the node rectangles in pixels. |
| `node_gap` | number | `8` | Vertical gap between the nodes of a column in pixels. |
| `link_opacity` | number | `0.45` | Opacity of the flow ribbons, from 0 to 1. |
| `node_align` | `"left"` / `"right"` / `"justify"` | `"left"` | Which column a node goes in: as far left as its sources allow (`left`, the default), as far right as its targets allow (`right`), or `left` with the end nodes in the last column (`justify`). |
| `link_gradient` | boolean | `false` | Fills every link with a gradient from the color of its source to the color of its target, instead of the color of its source. |
| `orient` | `"horizontal"` / `"vertical"` | `"horizontal"` | Direction of the flows: from left to right, or from top to bottom (the columns of nodes become rows). |

### `nodes[]`

<!-- keys: sankey.nodes -->

| Key | Type | Default | Description |
|---|---|---|---|
| `name` | string |  | Name of the node, shown as its label; links refer to it. |
| `color` | color |  | Color of the node; by default the palette color at its position. |

### `links[]`

<!-- keys: sankey.links -->

| Key | Type | Default | Description |
|---|---|---|---|
| `source` | string |  | Name of the node the link starts at. |
| `target` | string |  | Name of the node the link ends at. |
| `value` | number |  | Volume of the flow; a link without a positive value is left out. |

<!-- example: sankey -->

```json
{
  "link_gradient": true,
  "links": [
    {"source": "Coal", "target": "Electricity", "value": 25},
    {"source": "Gas", "target": "Electricity", "value": 15},
    {"source": "Electricity", "target": "Homes", "value": 30},
    {"source": "Electricity", "target": "Industry", "value": 10}
  ]
}
```

## Tree

`TreeChart::from_json` — Best for showing parent-child hierarchy topology, taxonomies, org charts, or decision trees (`orthogonal` LR/RL/TB/BT or `radial`) when node connections matter more than quantitative area.

<!-- guide: tree -->

- category: core
- best_for: Taxonomies, org charts, decision trees, and nested structure topology (`orthogonal` LR/RL/TB/BT or `radial`) without requiring quantitative area sizing.
- avoid_when: Use `treemap` / `sunburst` when branch sizes encode quantities; `mermaid` (`mindmap`) for quick text-authored brainstorming maps.
- alternatives: `treemap`, `sunburst`, `mermaid`, `graph`
- primary_keys: `series_data`
- key_options: `series_data`, `layout`, `orient`
- note: Supports `layout: "orthogonal"` (`orient`: `LR`/`RL`/`TB`/`BT`) or `layout: "radial"`.

<!-- keys: tree -->

| Key | Type | Default | Description |
|---|---|---|---|
| `series_data` | object[] |  | The roots of the hierarchy; several roots are laid out side by side. |
| `orient` | `"LR"` / `"RL"` / `"TB"` / `"BT"` | `"LR"` | Where the root is, and which way the tree grows: root on the left (`LR`), on the right (`RL`), at the top (`TB`) or at the bottom (`BT`). |
| `symbol_size` | number | `6` | Radius of the node circles in pixels. |
| `layout` | `"orthogonal"` / `"radial"` | `"orthogonal"` | `orthogonal` lays the levels out side by side, by `orient`; `radial` puts the root in the middle and every level on a circle around it. Around the root the names run along the spokes, and a small chart has no room for all of them: a name is cut with an ellipsis before it would be written over a node, over another name or off the chart, and left out where no two letters of it fit. The names of the leaves come first, and those of the nodes they hang from give way to them. With `tooltip_show` every node has its name in full in its tooltip. |
| `edge_shape` | `"curve"` / `"polyline"` | `"curve"` | Shape of the links: curves, or lines with square corners (straight lines in a radial tree). |

### `series_data[]`

<!-- keys: tree.series_data -->

| Key | Type | Default | Description |
|---|---|---|---|
| `name` | string |  | Name of the node, shown as its label. |
| `value` | number |  | Value of the node, shown in its tooltip; a node with children takes the sum of theirs. |
| `color` | color |  | Color of the node; by default taken from the palette. |
| `children` | object[] |  | The child nodes, each with the same keys. |

<!-- example: tree -->

```json
{
  "orient": "TB",
  "series_data": [
    {
      "name": "root",
      "children": [
        {
          "name": "a",
          "children": [
            {"name": "a1"},
            {"name": "a2"}
          ]
        },
        {"name": "b"}
      ]
    }
  ]
}
```

## Graph

`GraphChart::from_json` — Best for general non-hierarchical entity networks, social/team clusters, and dependency graphs using `force` or `circular` layout with node `categories` and weighted `links`.

<!-- guide: graph -->

- category: core
- best_for: Non-hierarchical entity networks, dependency clusters, and community topology using `force` or `circular` layout with weighted edges and `categories`.
- avoid_when: Use `dot` / `mermaid` when deterministic layered hierarchy or labeled orthogonal routing is needed; `tree` for strict single-parent trees.
- alternatives: `dot`, `mermaid`, `sankey`, `chord`, `tree`
- primary_keys: `nodes`, `links`, `categories`
- key_options: `nodes`, `links`, `categories`, `layout`
- note: Supports `layout: "force"` or `"circular"` and colored node `categories`.

<!-- keys: graph -->

| Key | Type | Default | Description |
|---|---|---|---|
| `nodes` | object[] |  | The nodes. Optional: nodes are derived from the names in `links`, in first-seen order. |
| `links` | object[] |  | The edges between the nodes. |
| `symbol_size` | number | `10` | Radius of a node circle in pixels; nodes with a `value` are scaled from it. |
| `layout` | `"force"` / `"circular"` | `"force"` | Placement of the nodes: by a force simulation (`force`, the default) or evenly on a circle (`circular`). |
| `categories` | string[] |  | Names of the node categories (a node refers to one by `category`); when set they are the legend. |

### `nodes[]`

<!-- keys: graph.nodes -->

| Key | Type | Default | Description |
|---|---|---|---|
| `name` | string |  | Name of the node, shown as its label; links refer to it. |
| `value` | number |  | Importance of the node: larger values draw larger circles. |
| `color` | color |  | Color of the node; by default the palette color of its category, or of its position. |
| `category` | integer ≥ 0 |  | Index into `categories`; nodes of a category share a color. |

### `links[]`

<!-- keys: graph.links -->

| Key | Type | Default | Description |
|---|---|---|---|
| `source` | string |  | Name of the node the link starts at. |
| `target` | string |  | Name of the node the link ends at. |
| `value` | number |  | Weight of the edge: larger values draw thicker lines. |

<!-- example: graph -->

```json
{
  "categories": ["Team", "Tool"],
  "nodes": [
    {"name": "Ann", "category": 0, "value": 3},
    {"name": "Bob", "category": 0},
    {"name": "Git", "category": 1}
  ],
  "links": [
    {"source": "Ann", "target": "Bob", "value": 2},
    {"source": "Ann", "target": "Git"},
    {"source": "Bob", "target": "Git"}
  ]
}
```

## Parallel

`ParallelChart::from_json` — Best for high-dimensional multivariate comparison across dimensions with vastly different units or ranges (prefer over `radar` for >8 dimensions or unnormalized scales). `x_axis_data` names the vertical axes and `y_axis_configs` configures per-axis bounds/formatters.

<!-- guide: parallel -->

- category: core
- best_for: High-dimensional multi-attribute comparison across independent axis scales (`price`, `weight`, `latency`, `rating` per item).
- avoid_when: Use `radar` for compact closed-polygon profiles on normalized axes; `scatter` for two primary numeric variables.
- alternatives: `radar`, `scatter`
- primary_keys: `x_axis_data`, `series_list`, `y_axis_configs`
- key_options: `x_axis_data`, `series_list`, `y_axis_configs`, `y_axis_configs.axis_precision`
- note: Supports `y_axis_configs` per dimension and `y_axis_configs[].axis_precision` (`0`-`20`).

<!-- example: parallel -->

```json
{
  "x_axis_data": ["Price", "Weight", "Rating"],
  "series_list": [
    {"name": "A", "data": [120, 3.2, 4.5]},
    {"name": "B", "data": [90, 4.1, 3.8]}
  ]
}
```

## Theme river

`ThemeRiverChart::from_json` — Best for organic streamgraph visualization of how multiple category volumes and shares ebb and flow over ordered time periods in `x_axis_data`.

<!-- guide: theme_river -->

- category: core
- best_for: Continuous stacked streamgraph showing how category volume and total share shift over ordered time periods (topic trends, traffic mix evolution).
- avoid_when: Use `line` or stacked `bar` when exact baseline reading matters more than organic flow shape.
- alternatives: `line`, `bar`
- primary_keys: `x_axis_data`, `series_list`
- key_options: `x_axis_data`, `series_list`, `stream_opacity`
- note: Renders smooth symmetric stacked ribbons across `x_axis_data`.

<!-- keys: theme_river -->

| Key | Type | Default | Description |
|---|---|---|---|
| `stream_opacity` | number | `0.85` | Opacity of the streams, from 0 to 1. |

<!-- example: theme_river -->

```json
{
  "x_axis_data": ["Jan", "Feb", "Mar", "Apr"],
  "series_list": [
    {"name": "News", "data": [10, 25, 18, 30]},
    {"name": "Sport", "data": [15, 12, 22, 16]}
  ]
}
```

## Histogram

`HistogramChart::from_json` — Best for inspecting the empirical distribution and frequency bins of continuous raw numeric samples (prefer over `bar` when raw observations need binning). `x_axis_min` and `x_axis_max` fix the bin range.

<!-- guide: histogram -->

- category: core
- best_for: Frequency or percentage distribution of a continuous raw sample binned automatically or by `bin_width` (latency distribution, age/score spread, overlaid series).
- avoid_when: Use `bar` when data are already grouped into labels; `box_plot` to compare quartiles across many categories side by side.
- alternatives: `box_plot`, `scatter`, `bar`
- primary_keys: `series_list`
- key_options: `series_list`, `bin_width`, `x_axis_title`
- note: Pass raw numeric samples in `series_list[].data`; bins are computed automatically or via `bin_width`.

<!-- keys: histogram -->

| Key | Type | Default | Description |
|---|---|---|---|
| `bin_count` | integer 0–1000 | `0` | Number of bins; `0` chooses it from the size of the sample, with round bin edges. |
| `bin_width` | number > 0 |  | Width of a bin; wins over `bin_count`. The bin edges are multiples of it. |
| `percent` | boolean | `false` | Shows the share of each series’ sample, in percent, instead of a count. |
| `bar_gap` | number | `1` | Gap between adjacent bars in pixels. |

<!-- example: histogram -->

```json
{
  "bin_width": 5,
  "x_axis_title": "Height (cm)",
  "series_list": [
    {
      "name": "Adults",
      "data": [162.4, 171, 168.3, 175.9, 158.2, 169.7, 173.1, 166.8]
    }
  ]
}
```

## Polar bar

`PolarBarChart::from_json` — Best for cyclical categories (time of day, wind/compass sectors) or concentric radial progress rings (`category_axis: "radius"`). Draws bars on polar axes over `x_axis_data`, with value scaling in `y_axis_configs[0]`.

<!-- guide: polar_bar -->

- category: core
- best_for: Cyclical or radial comparisons (hours of day, compass/wind sectors, multi-goal concentric progress rings with `category_axis: "radius"` and `round_cap: true`).
- avoid_when: Use `bar` when exact linear bar length comparison matters more than cyclical framing; `radar` for polygon profiles across disparate scales.
- alternatives: `bar`, `horizontal_bar`, `radar`, `gauge`
- primary_keys: `x_axis_data`, `y_axis_configs`, `series_list`
- key_options: `x_axis_data`, `y_axis_configs`, `series_list`, `category_axis`, `round_cap`
- note: Set `category_axis: "radius"` + `round_cap: true` for Apple-Watch-style concentric activity rings.

<!-- keys: polar_bar -->

| Key | Type | Default | Description |
|---|---|---|---|
| `category_axis` | `"angle"` / `"radius"` | `"angle"` | The axis the categories lie on: around the circle (`angle`, bars grow outwards) or from the center outwards (`radius`, bars run around the circle). |
| `radius` | number > 0 |  | Largest outer radius; by default the chart fills the plot. |
| `inner_radius` | number |  | Radius of the hole in the center. Default: `0` with the categories on the angle axis, a quarter of the radius otherwise. |
| `start_angle` | number | `0` | Angle both axes start at, in degrees clockwise from 12 o’clock. |
| `end_angle` | number |  | Angle the value axis ends at, with the categories on the radius axis. Default: 270 degrees after `start_angle`; at most a full turn. |
| `round_cap` | boolean | `false` | Rounds the ends of the bars that run around the circle. |
| `category_gap` | number | `0.2` | Share of a category’s slot left free between it and its neighbours, from 0 to 0.9. |

<!-- example: polar_bar -->

```json
{
  "category_axis": "radius",
  "round_cap": true,
  "y_axis_configs": [
    {"axis_max": 100}
  ],
  "x_axis_data": ["Sleep", "Steps", "Water"],
  "series_list": [
    {"name": "Done", "data": [92, 74, 61], "label_show": true}
  ]
}
```

## Chord

`ChordChart::from_json` — Best for bidirectional or cyclic flow volumes among a closed ring of entities (e.g., inter-region trade, microservice traffic, migration). Nodes form perimeter arcs sized by total flow and connected by ribbons.

<!-- guide: chord -->

- category: core
- best_for: Bidirectional or cyclic interaction volumes among a closed ring of entities (inter-region trade, service-to-service traffic, migration pairs).
- avoid_when: Use `sankey` for acyclic multi-stage pipelines; `graph` for sparse general networks without ring proportionality.
- alternatives: `sankey`, `graph`, `lines`
- primary_keys: `nodes`, `links`
- key_options: `nodes`, `links`, `link_gradient`
- note: Arc lengths show entity volume while ribbons connect bidirectional pairs.

<!-- keys: chord -->

| Key | Type | Default | Description |
|---|---|---|---|
| `nodes` | object[] |  | The nodes, clockwise. Optional: nodes are derived from the names in `links`, in first-seen order; list them to fix their order or colors. |
| `links` | object[] |  | The flows between the nodes. |
| `radius` | number > 0 |  | Largest outer radius; by default the diagram fills the plot. |
| `node_width` | number | `12` | Thickness of the ring of nodes in pixels. |
| `node_gap` | number | `3` | Gap between neighbouring nodes in degrees. |
| `start_angle` | number | `0` | Angle the first node starts at, in degrees clockwise from 12 o’clock. |
| `link_opacity` | number | `0.5` | Opacity of the ribbons, from 0 to 1. |
| `link_gradient` | boolean | `false` | Fills every ribbon with a gradient from the color of its source to the color of its target, instead of the color of its source. |

### `nodes[]`

<!-- keys: chord.nodes -->

| Key | Type | Default | Description |
|---|---|---|---|
| `name` | string |  | Name of the node, shown as its label; links refer to it. |
| `color` | color |  | Color of the node; by default the palette color at its position. |

### `links[]`

<!-- keys: chord.links -->

| Key | Type | Default | Description |
|---|---|---|---|
| `source` | string |  | Name of the node the link starts at. |
| `target` | string |  | Name of the node the link ends at. |
| `value` | number |  | Volume of the flow; a link without a positive value is left out. |

<!-- example: chord -->

```json
{
  "link_gradient": true,
  "links": [
    {"source": "Asia", "target": "Europe", "value": 60},
    {"source": "Asia", "target": "Americas", "value": 45},
    {"source": "Europe", "target": "Americas", "value": 50}
  ]
}
```

## Gantt

`GanttChart::from_json` — Best for project schedules, sprint planning, task durations, completion progress (`progress`), and point milestones along a time (unix seconds) or numeric (`x_axis_type: "value"`) axis. Tasks take `tasks` (no `series_list`) and categories become the legend.

<!-- guide: gantt -->

- category: core
- best_for: Project schedules, sprints, and task dependencies along a time (or numeric) axis, with optional `progress` bars, category colors, `now` marker, and point milestones (`end` omitted/equal).
- avoid_when: Use `timeline` for narrative release roadmaps or incident postmortems without progress bars; `bar` for non-duration metrics.
- alternatives: `timeline`, `line`, `mermaid`, `plantuml`
- primary_keys: `tasks`
- key_options: `tasks`, `now`
- note: Omit `end` (or set `end == start`) on a task to draw a diamond milestone marker.

<!-- keys: gantt -->

| Key | Type | Default | Description |
|---|---|---|---|
| `tasks` | object[] |  | The tasks; the rows are taken from them, top to bottom in the order they are first met. |
| `bar_height` | number |  | Height of the bars in pixels; by default 60% of the height of a row. |
| `radius` | number | `3` | Corner radius of the bars. |
| `label_show` | boolean | `true` | Writes the name of a task on its bar, or beside it when it does not fit there. A task on a row of its own is not named again: the row tells its name. |
| `now` | x value |  | A moment marked by a dashed line across the chart, such as today. |

### `tasks[]`

<!-- keys: gantt.tasks -->

| Key | Type | Default | Description |
|---|---|---|---|
| `name` | string |  | Name of the task. |
| `start` | x value |  | When the task starts; a task without a start is left out. |
| `end` | x value |  | When the task ends. Without an end, or with the end at the start, the task is a milestone, drawn as a diamond. |
| `row` | string |  | The row the task is drawn on; tasks with the same row share it. By default a row of its own, named after the task. |
| `category` | string |  | Category of the task: the tasks of a category share a color, and the categories are the legend. |
| `progress` | number |  | How much of the task is done, from 0 to 1: that part of the bar is in the full color, the rest lighter. |
| `color` | color |  | Color of the task; by default the color of its category. |

<!-- example: gantt -->

```json
{
  "now": "2024-03-19",
  "tasks": [
    {
      "name": "Research",
      "category": "Plan",
      "start": "2024-03-04",
      "end": "2024-03-08",
      "progress": 1
    },
    {
      "name": "Design",
      "category": "Build",
      "start": "2024-03-07",
      "end": "2024-03-22",
      "progress": 0.6
    },
    {"name": "Sign-off", "category": "Build", "start": "2024-03-22"},
    {"name": "Launch", "category": "Plan", "start": "2024-03-25", "end": "2024-03-29"}
  ]
}
```

## Lines

`LinesChart::from_json` — Best for origin-destination flows, logistics routes, or network arcs (`from` -> `to` weighted by `value`) on a 2D plane or overlaid on geographic `geo_json` maps. Takes `lines` rather than `series_list`.

<!-- guide: lines -->

- category: core
- best_for: Origin-destination flows, logistics routes, or network arcs (`from` -> `to` weighted by `value`), either on a Cartesian plane or overlaid onto `geo_json` maps.
- avoid_when: Use `map` for regional value shading without route lines; `sankey` / `chord` for non-spatial flows.
- alternatives: `map`, `sankey`, `chord`, `graph`
- primary_keys: `lines`, `geo_json`
- key_options: `lines`, `geo_json`, `curveness`, `projection`
- note: Supports optional registered map names (`register_geo_json` / `list_geo_json`) or inline GeoJSON as `geo_json` underlay.

<!-- keys: lines -->

| Key | Type | Default | Description |
|---|---|---|---|
| `lines` | object[] |  | The flows. See [`lines[]`](#lines-1). On a map, `x` is longitude and `y` is latitude. |
| `curveness` | number | `0` | How far a line bends, as a fraction of its length, to the left of the direction it travels. `0` is straight. Clamped to -1…1. |
| `min_width` | number | `1` | Width of the smallest value. `0` means 1. |
| `max_width` | number | `6` | Width of the largest value. `0` means 6. |
| `arrow` | boolean | `true` | Draws an arrow at the end of each line. |
| `geo_json` | object / string |  | The regions under the lines: a GeoJSON `FeatureCollection` (or a single `Feature`) of `Polygon` and `MultiPolygon` geometries, or the name of a map registered with `register_geo_json`. Without it the chart is a plane. |
| `name_property` | string | `"name"` | The property of a GeoJSON feature that is the name of its region. |
| `projection` | `"mercator"` / `"equirectangular"` | `"mercator"` | How longitudes and latitudes are laid on the plane, the same way as a map. Ignored when there is no `geo_json`. |

### `lines[]`

<!-- keys: lines.lines -->

| Key | Type | Default | Description |
|---|---|---|---|
| `from` | [number, number] |  | Start point `[x, y]`, used when `coords` is omitted. |
| `to` | [number, number] |  | End point `[x, y]`, used when `coords` is omitted. |
| `coords` | [[number, number], [number, number]] |  | Start and end points `[[x1, y1], [x2, y2]]`; takes precedence over `from` and `to`. |
| `value` | number | `1` | Flow weight controlling line width. |
| `name` | string | `""` | Label shown in tooltips. |

<!-- example: lines -->

```json
{
  "curveness": 0.3,
  "lines": [
    {"name": "North", "value": 80, "from": [0, 0], "to": [40, 30]},
    {"name": "East", "value": 20, "from": [0, 0], "to": [50, -10]},
    {"name": "South", "value": 50, "from": [10, 20], "to": [30, -20]}
  ]
}
```

## Map

`MapChart::from_json` — Best for geographic choropleth maps coloring regions by value and/or overlaying geo scatter/bubble markers (`points`) using inline GeoJSON or pre-registered map names (`register_geo_json`). Takes no `series_list`.

<!-- guide: map -->

- category: core
- best_for: Geographic choropleth shading by region value and/or geo scatter/bubble markers using built-in registered map names (`register_geo_json`) or inline `geo_json`.
- avoid_when: Use `lines` to show origin-destination routes/flights; `bar` / `horizontal_bar` when geography itself carries no insight.
- alternatives: `lines`, `bar`, `horizontal_bar`
- primary_keys: `geo_json`, `data`, `points`
- key_options: `geo_json`, `data`, `points`, `point_label_show`, `thresholds`, `projection`
- note: Pass a registered map name (`list_geo_json`) or inline GeoJSON as `geo_json`; `points` overlays proportional geo scatter/bubbles.

<!-- keys: map -->

| Key | Type | Default | Description |
|---|---|---|---|
| `geo_json` | object / string |  | The regions: a GeoJSON `FeatureCollection` (or a single `Feature`) of `Polygon` and `MultiPolygon` geometries with longitudes and latitudes in degrees, or the name of a map registered with `register_geo_json`. Other geometries are left out. |
| `name_property` | string | `"name"` | The property of a GeoJSON feature that is the name of its region; without it, the `id` of the feature. |
| `data` | [string, number][] |  | The values: `["name of the region", value]` for each region that has one. |
| `projection` | `"mercator"` / `"equirectangular"` | `"mercator"` | How longitudes and latitudes are laid on the plane: Mercator keeps the shapes (and cuts the map off at 85° north and south), equirectangular takes them as they are. |
| `min` | number | `0` | Value at the start of the scale. With `min` and `max` both `0` the scale goes from the smallest value to the largest. |
| `max` | number | `0` | Value at the end of the scale. |
| `min_color` | color | theme | Color of the smallest value: by default a light tint of the first color of the theme. |
| `max_color` | color | theme | Color of the largest value: by default the first color of the theme. |
| `colors` | color[] |  | The colors of the scale, from the smallest value to the largest. Two or more take the place of `min_color` and `max_color`: the scale goes through all of them. |
| `steps` | integer 0–1000 | `0` | Number of classes of the same width the values are sorted into, each drawn in one color, instead of a continuous scale; `0` and `1` keep it continuous. |
| `thresholds` | number[] |  | The values where one class ends and the next begins; takes the place of `steps`. A value below the first one is in the first class. |
| `empty_color` | color | theme | Color of the regions without a value. |
| `border_color` | color | theme | Color of the borders of the regions: by default the background color. |
| `border_width` | number | `1` | Width of the borders of the regions; `0` draws none. |
| `label_show` | boolean | `false` | Writes the name of every region on it; a name that would run into another one is left out. |
| `visual_map_show` | boolean | `true` | Shows the scale of the colors beside the map: a bar from the smallest value to the largest, or a swatch for every class. |
| `points` | object[] |  | Geographic scatter / bubble markers overlaid on top of the regions (or plotted on their own when `geo_json` is omitted). |
| `point_min_size` | number | `4` | Radius in pixels for the smallest `points` value (and default dot radius when points carry no `value`). |
| `point_max_size` | number | `20` | Radius in pixels for the largest `points` value when scaling bubble areas. |
| `point_color` | color |  | Uniform fill color for uncategorized `points` when `point_colors` is not set. |
| `point_colors` | color[] |  | Two or more colors mapped across finite `points[].value` values from smallest to largest. |
| `point_label_show` | boolean | `false` | Draws non-overlapping labels beside plotted `points`. |
| `point_label_formatter` | string |  | Label template for `points` supporting `{a}` (category), `{b}` (point name), and `{c}` / `{t}` (value). Defaults to point `name`. |

### `points[]`

<!-- keys: map.points -->

| Key | Type | Default | Description |
|---|---|---|---|
| `name` | string | `""` | Display label and tooltip title for the point. |
| `coord` | [number, number] |  | Geographic coordinates `[longitude, latitude]` in degrees. |
| `value` | number |  | Numeric value scaled by bubble area between `point_min_size` and `point_max_size` (and colored via `point_colors` when set). |
| `color` | color |  | Explicit fill color overriding category and `point_colors`. |
| `category` | string | `""` | Group name colored from the theme palette and listed in the chart legend. |

<!-- example: map -->

```json
{
  "label_show": true,
  "thresholds": [100, 300],
  "colors": ["#deebf7", "#9ecae1", "#3182bd"],
  "data": [["West", 80], ["East", 420]],
  "geo_json": {
    "type": "FeatureCollection",
    "features": [
      {
        "type": "Feature",
        "properties": {"name": "West"},
        "geometry": {
          "type": "Polygon",
          "coordinates": [[[100, 20], [106, 20], [107, 26], [101, 27], [100, 20]]]
        }
      },
      {
        "type": "Feature",
        "properties": {"name": "East"},
        "geometry": {
          "type": "Polygon",
          "coordinates": [[[106, 20], [113, 21], [112, 27], [107, 26], [106, 20]]]
        }
      }
    ]
  }
}
```

## Word cloud

`WordCloudChart::from_json` — Best for visualizing relative keyword, topic, or tag importance where text size encodes weight via deterministic collision-free spiral packing. Takes `words` (`min_font_size`..`max_font_size`) and no `series_list` or `x_axis_data`.

<!-- guide: word_cloud -->

- category: core
- best_for: Emphasizing relative keyword, topic, or search-term weights via collision-free deterministic spiral text sizing.
- avoid_when: Use `horizontal_bar` when exact frequency ranking and numeric values must be read accurately.
- alternatives: `horizontal_bar`, `treemap`
- primary_keys: `words`
- key_options: `words`, `min_font_size`, `max_font_size`, `rotation_angles`, `seed`
- note: Deterministic Archimedes spiral layout; pass `words: [{"name", "value"}]`.

<!-- keys: word_cloud -->

| Key | Type | Default | Description |
|---|---|---|---|
| `words` | object[] |  | Words and weights to render in the cloud. See [`words[]`](#words). |
| `min_font_size` | number | `14` | Font size in pixels for the smallest positive weight. |
| `max_font_size` | number | `52` | Font size in pixels for the largest weight. |
| `word_gap` | number | `4` | Minimum spacing in pixels preserved around each placed word's bounding box. |
| `rotation_angles` | number[] | `[0]` | Candidate rotation angles in degrees sampled deterministically per word (e.g. `[0, -90]`). |
| `seed` | integer | `42` | Deterministic seed controlling spiral starting angles and candidate orientation picks. |
| `font_weight` | string |  | CSS `font-weight` applied to every word (e.g. `"bold"`); when omitted, the largest words render bold automatically. |

### `words[]`

<!-- keys: word_cloud.words -->

| Key | Type | Default | Description |
|---|---|---|---|
| `name` | string |  | Word or short phrase to draw. |
| `value` | number |  | Relative frequency or importance weight (positive values are placed). |
| `color` | color |  | Explicit fill color overriding palette and category colors. |
| `category` | string | `""` | Group name colored from the theme palette and shown in the top legend. |

<!-- example: word_cloud -->

```json
{
  "rotation_angles": [0, 0, -90],
  "words": [
    {"name": "Rust", "value": 95},
    {"name": "SVG", "value": 76},
    {"name": "Mermaid", "value": 64},
    {"name": "Schema", "value": 52},
    {"name": "Themes", "value": 41}
  ]
}
```

## Venn

`VennChart::from_json` — Best for showing overlap sizes and intersections among 1–3 sets using area-proportional or equal-radius circles in the familiar `venn.js` `{sets, value}` format.

<!-- guide: venn -->

- category: core
- best_for: Visualizing overlap areas and pairwise or triple intersections across 1 to 3 named sets (channel overlap, shared customers, feature adoption, cohort overlap).
- avoid_when: Do not use for 4 or more sets (validation rejects >3 sets with `out_of_range`); switch to `table` or `heatmap` for multi-set intersection matrices, or `chord` / `sankey` for directed flows.
- alternatives: `table`, `heatmap`, `chord`, `sankey`
- primary_keys: `data`
- key_options: `data`, `proportional`, `label_show`, `fill_opacity`, `value_formatter`
- note: Accepts `venn.js` entries (`{"sets": ["A"], "value": 40}` and `{"sets": ["A", "B"], "value": 12}`) across 1 to 3 distinct sets.

<!-- keys: venn -->

| Key | Type | Default | Description |
|---|---|---|---|
| `data` | object[] |  | Set and intersection entries (`1` to `3` distinct set names total). See [`data[]`](#data-venn). |
| `proportional` | boolean | `true` | Scales circle areas and overlap geometry proportionally to `value`; `false` draws equal-radius classic circles. |
| `label_show` | boolean | `true` | Draws outer set titles and interior region value labels. |
| `fill_opacity` | 0..=1 | `0.35` | Opacity of set circle fills (`0.0` transparent to `1.0` opaque). |
| `stroke_width` | number ≥ 0 | `2` | Stroke width of circle outlines in pixels. |
| `value_formatter` | string | `""` | Formatter for region values supporting `{c}` (value) and `{t}` (thousands-grouped); empty uses default formatting. |

### `data[]` (`venn`)

<!-- keys: venn.data -->

| Key | Type | Default | Description |
|---|---|---|---|
| `sets` | string[] |  | One to three set names belonging to this region (`["A"]` for total set size, `["A", "B"]` for intersection). |
| `value` | number |  | Non-negative numeric size of the set or intersection. |
| `label` | string |  | Optional display override (overrides outer set title on 1-set entries, or interior region label on intersections). |
| `color` | color |  | Explicit fill/stroke color override (primarily on 1-set entries). |

<!-- example: venn -->

```json
{
  "title_text": "Active Users by Platform",
  "data": [
    {"sets": ["Web"], "value": 45},
    {"sets": ["Mobile"], "value": 36},
    {"sets": ["CLI"], "value": 24},
    {"sets": ["Web", "Mobile"], "value": 14},
    {"sets": ["Web", "CLI"], "value": 9},
    {"sets": ["Mobile", "CLI"], "value": 6},
    {"sets": ["Web", "Mobile", "CLI"], "value": 3}
  ]
}
```

## Mermaid

`MermaidChart::from_json` (requires the `mermaid` feature) — Best as the default text-to-diagram DSL for flowcharts, sequence, state, class, ER, mindmap, quadrant, user journey, requirement, gitGraph, block, architecture, packet, and kanban diagrams, plus lightweight Markdown chart adapters (`flowchart` / `graph`, `sequenceDiagram`, `stateDiagram` / `stateDiagram-v2`, `classDiagram` / `classDiagram-v2`, `erDiagram`, `mindmap`, `quadrantChart`, `pie`, `gantt`, `sankey-beta`, `xychart-beta`, `radar-beta`, `treemap-beta`, `timeline`, `packet-beta`, `kanban`, `gitGraph`, `block-beta`, `architecture-beta`, `journey`, `requirementDiagram`). Accepts only `source` and the options below.

<!-- guide: mermaid -->

- category: diagram
- best_for: General software & technical docs: 21 core diagram types (`flowchart`, `sequenceDiagram`, `stateDiagram-v2`, `classDiagram`, `erDiagram`, `mindmap`, `quadrantChart`, `gitGraph`, `block-beta`, `architecture-beta`, `packet-beta`, `kanban`, `journey`, `requirementDiagram`, plus lightweight chart adapters `pie`, `gantt`, `sankey-beta`, `xychart-beta`, `radar-beta`, `treemap-beta`, `timeline`) and `C4Context`..`C4Deployment` when `c4` is enabled.
- avoid_when: Use core JSON charts (`bar`, `line`, `pie`, `gantt`, `sankey`, `radar`, `treemap`, `timeline`) when you need rich axes, tooltips, formatters, or `MultiChart` precision; use `d2` for deep nested infra containers or `c4` for formal Structurizr C4 views.
- alternatives: `d2`, `c4`, `dot`, `plantuml`, `dbml`, `bar`, `line`, `pie`, `gantt`, `sankey`, `radar`, `treemap`, `timeline`
- primary_keys: `source`
- key_options: `source`, `allow_links`, `theme`, `theme_variables`, `font_family`, `sketch`
- note: Supports `theme_variables` (`themeVariables`), `sketch` (`look: handDrawn`), and `validate_diagram` / `render_diagram` (`allow_links` defaults to `false`).

<!-- keys: mermaid -->

| Key | Type | Default | Description |
|---|---|---|---|
| `source` | string |  | Mermaid diagram source text. |
| `theme` | string / object | `"light"` | Name of a registered theme (`light`, `dark`, `ant`, `vintage`, `shine`, `walden`, `westeros`, `chalk`, `grafana`, `shadcn`, or added with `add_theme`), or an [inline theme object](#inline-theme-object). |
| `width` | number > 0 | auto | Target width in pixels; when omitted, graph and diagram engines (`flowchart`, `sequenceDiagram`, `stateDiagram`, `classDiagram`, `erDiagram`, `mindmap`, `packet-beta`, `kanban`, `gitGraph`, `block-beta`, `architecture-beta`, `journey`, `requirementDiagram`) size automatically to the diagram content. |
| `height` | number > 0 | auto | Target height in pixels; when omitted, graph and diagram engines (`flowchart`, `sequenceDiagram`, `stateDiagram`, `classDiagram`, `erDiagram`, `mindmap`, `packet-beta`, `kanban`, `gitGraph`, `block-beta`, `architecture-beta`, `journey`, `requirementDiagram`) size automatically to the diagram content. |
| `x` | number | `0` | Horizontal offset of the chart inside the SVG. |
| `y` | number | `0` | Vertical offset of the chart inside the SVG. |
| `margin` | margin | theme | Margin around the diagram. |
| `font_family` | string | `"Roboto"` | Font family of every text; unregistered names stay in the SVG while text measurement silently falls back to `"Roboto"`. |
| `background_color` | color | theme | Background color of the diagram. |
| `title_text` | string |  | Title text; overrides any frontmatter or diagram title. |
| `title_font_size` | number | `18` | Title font size. |
| `title_font_color` | color | theme | Title font color. |
| `title_font_weight` | string | `"bold"` | Title font weight. |
| `title_margin` | margin |  | Margin around the title. |
| `title_align` | `"left"` / `"center"` / `"right"` | `"center"` | Horizontal alignment of the title. |
| `title_height` | number | `45` | Height reserved for the title row. |
| `sub_title_text` | string |  | Sub-title text, drawn under the title. |
| `sub_title_font_size` | number | `14` | Sub-title font size. |
| `sub_title_font_color` | color | theme | Sub-title font color. |
| `sub_title_font_weight` | string |  | Sub-title font weight. |
| `sub_title_margin` | margin |  | Margin around the sub-title. |
| `sub_title_align` | `"left"` / `"center"` / `"right"` | `"center"` | Horizontal alignment of the sub-title. |
| `sub_title_height` | number | `20` | Height reserved for the sub-title row. |
| `texts` | object[] |  | Texts written over the diagram: a copyright line, a watermark. See [`texts[]`](#texts). |
| `compact` | boolean | `false` | Emits compact SVG: the same picture, typically 20–30% smaller. |
| `text_as_paths` | boolean | `false` | Converts every `<text>` element into self-contained glyph `<path>` elements wrapped in `<g aria-label="...">`. |
| `dark_theme` | string / object |  | Optional dark-mode theme name or [color-only inline override object](#adaptive-dark-theme-object) emitting `@media (prefers-color-scheme: dark)` CSS classes. |
| `animation` | boolean / object | `false` | Staggers nodes and edges by topological rank or depth as the diagram appears (`true` uses the defaults, or pass `duration_ms`, `stagger_ms`, `easing`). See [`animation`](#animation). |
| `sketch` | boolean / object | `false` | Draws the diagram in a hand-drawn sketch style (`true` uses the defaults, or pass `roughness`, `seed`, `font_family`). See [`sketch`](#sketch). |
| `tooltip_show` | boolean | `false` | Emits native SVG `<title>` tooltips on nodes and labeled edges (without floating text overlays). |
| `allow_links` | boolean | `true` | When `true`, safe `click` / `link` directives wrap nodes in SVG `<a href="...">` elements (allowing `http://`, `https://`, `mailto:`, and relative URLs; blocking `javascript:` / `data:`). Set to `false` to disable all emitted hyperlinks for untrusted input. |
| `theme_variables` | object |  | Mermaid `themeVariables` overrides (`primaryColor`, `primaryTextColor`, `primaryBorderColor`, `secondaryColor`, `tertiaryColor`, `lineColor`, `background`, `textColor`, `clusterBkg`, `pie1`–`pie12`, `git0`–`git7`, `cScale0`–`cScale11`, etc.), taking precedence over in-source frontmatter or `%%{init}%%` variables. |

<!-- example: mermaid -->

```json
{
  "title_text": "Request Flow",
  "source": "flowchart LR\n  A[Client] --> B{Gateway}\n  B -->|OK| C[(Database)]"
}
```

## Dot

`DotChart::from_json` (requires the `dot` feature) — Best for complex directed dependency graphs, undirected force/circular graphs (`layout=neato|circo`), `rank=same` layering, clustered topologies, and multi-port `record`/`<table>` blocks in Graphviz DOT syntax. Accepts only `source` and the options below.

<!-- guide: dot -->

- category: diagram
- best_for: Complex directed graphs (`digraph`), undirected force/circular graphs (`graph` with `layout=neato|fdp|circo`), `rank=same` constraints, clustered dependency graphs, and `record`/`<table>` multi-port struct or hardware blocks.
- avoid_when: Use `mermaid` or `d2` for clean software docs without fine-grained Graphviz rank/port control.
- alternatives: `mermaid`, `d2`, `graph`
- primary_keys: `source`
- key_options: `source`, `allow_links`, `theme`, `font_family`, `sketch`
- note: Layered Sugiyama (`digraph`) & force/circular (`graph`, `layout=neato|fdp|circo`). Prefer `render_diagram` (`DiagramLanguage::Dot`) for standalone diagrams.

<!-- keys: dot -->

| Key | Type | Default | Description |
|---|---|---|---|
| `source` | string |  | Graphviz DOT diagram source text (`digraph` / `graph`). |
| `theme` | string / object | `"light"` | Name of a registered theme (`light`, `dark`, `ant`, `vintage`, `shine`, `walden`, `westeros`, `chalk`, `grafana`, `shadcn`, or added with `add_theme`), or an [inline theme object](#inline-theme-object). |
| `width` | number > 0 | auto | Target width in pixels; when omitted, automatically sizes to the laid-out diagram content. |
| `height` | number > 0 | auto | Target height in pixels; when omitted, automatically sizes to the laid-out diagram content. |
| `x` | number | `0` | Horizontal offset of the chart inside the SVG. |
| `y` | number | `0` | Vertical offset of the chart inside the SVG. |
| `margin` | margin | theme | Margin around the diagram. |
| `font_family` | string | `"Roboto"` | Font family of every text; unregistered names stay in the SVG while text measurement silently falls back to `"Roboto"`. |
| `background_color` | color | theme | Background color of the diagram. |
| `title_text` | string |  | Title text rendered above the diagram. |
| `title_font_size` | number | `18` | Title font size. |
| `title_font_color` | color | theme | Title font color. |
| `title_font_weight` | string | `"bold"` | Title font weight. |
| `title_margin` | margin |  | Margin around the title. |
| `title_align` | `"left"` / `"center"` / `"right"` | `"center"` | Horizontal alignment of the title. |
| `title_height` | number | `45` | Height reserved for the title row. |
| `sub_title_text` | string |  | Sub-title text, drawn under the title. |
| `sub_title_font_size` | number | `14` | Sub-title font size. |
| `sub_title_font_color` | color | theme | Sub-title font color. |
| `sub_title_font_weight` | string |  | Sub-title font weight. |
| `sub_title_margin` | margin |  | Margin around the sub-title. |
| `sub_title_align` | `"left"` / `"center"` / `"right"` | `"center"` | Horizontal alignment of the sub-title. |
| `sub_title_height` | number | `20` | Height reserved for the sub-title row. |
| `texts` | object[] |  | Texts written over the diagram: a copyright line, a watermark. See [`texts[]`](#texts). |
| `compact` | boolean | `false` | Emits compact SVG: the same picture, typically 20–30% smaller. |
| `text_as_paths` | boolean | `false` | Converts every `<text>` element into self-contained glyph `<path>` elements wrapped in `<g aria-label="...">`. |
| `dark_theme` | string / object |  | Optional dark-mode theme name or [color-only inline override object](#adaptive-dark-theme-object) emitting `@media (prefers-color-scheme: dark)` CSS classes. |
| `animation` | boolean / object | `false` | Staggers nodes and edges by topological rank or depth as the diagram appears (`true` uses the defaults, or pass `duration_ms`, `stagger_ms`, `easing`). See [`animation`](#animation). |
| `sketch` | boolean / object | `false` | Draws the diagram in a hand-drawn sketch style (`true` uses the defaults, or pass `roughness`, `seed`, `font_family`). See [`sketch`](#sketch). |
| `tooltip_show` | boolean | `false` | Emits native SVG `<title>` tooltips on nodes and labeled edges (without floating text overlays). |
| `allow_links` | boolean | `false` | When `true`, safe `URL` / `href` attributes wrap nodes and clusters in SVG `<a href="...">` elements (allowing `http://`, `https://`, `mailto:`, and relative URLs; blocking `javascript:` / `data:`). Defaults to `false`. |

<!-- example: dot -->

```json
{
  "title_text": "Request Flow",
  "source": "digraph {\n  rankdir=LR;\n  node [shape=box, style=\"rounded,filled\", fillcolor=\"#eef2ff\"];\n  Client -> Gateway [label=\"HTTPS\"];\n  Gateway -> Database [label=\"SQL\"];\n}"
}
```

## WaveDrom

`WaveDromChart::from_json` (requires the `wavedrom` feature) — Best for hardware engineering digital timing waveforms (`signal`: clocks, buses, edges) and register/packet bitfield layouts (`reg`) from WaveDrom JSON/JSON5 `source`. Accepts only `source` and the options below.

<!-- guide: wavedrom -->

- category: diagram
- best_for: Hardware engineering digital timing waveforms (`signal`: clocks, buses, edges, node annotations) and bit/register field layouts (`reg`: MSB/LSB lanes, bit ranges).
- avoid_when: Do not use for general charts or software sequence diagrams (use `mermaid` `sequenceDiagram` for message timing).
- alternatives: `mermaid`, `plantuml`
- primary_keys: `source`
- key_options: `source`, `theme`, `font_family`, `sketch`
- note: Accepts WaveDrom WaveJSON (`{ signal: [...] }` or `{ reg: [...] }`, including unquoted JS object keys and single quotes).

<!-- keys: wavedrom -->

| Key | Type | Default | Description |
|---|---|---|---|
| `source` | string |  | WaveDrom JSON or JSON5 diagram source (`signal` waveform or `reg` bitfield). |
| `theme` | string / object | `"light"` | Name of a registered theme (`light`, `dark`, `ant`, `vintage`, `shine`, `walden`, `westeros`, `chalk`, `grafana`, `shadcn`, or added with `add_theme`), or an [inline theme object](#inline-theme-object). |
| `width` | number > 0 | auto | Target width in pixels; when omitted, automatically sizes to the laid-out diagram content. |
| `height` | number > 0 | auto | Target height in pixels; when omitted, automatically sizes to the laid-out diagram content. |
| `x` | number | `0` | Horizontal offset of the chart inside the SVG. |
| `y` | number | `0` | Vertical offset of the chart inside the SVG. |
| `margin` | margin | theme | Margin around the diagram. |
| `font_family` | string | `"Roboto"` | Font family of every text; unregistered names stay in the SVG while text measurement silently falls back to `"Roboto"`. |
| `background_color` | color | theme | Background color of the diagram. |
| `title_text` | string |  | Title text rendered above the diagram. |
| `title_font_size` | number | `18` | Title font size. |
| `title_font_color` | color | theme | Title font color. |
| `title_font_weight` | string | `"bold"` | Title font weight. |
| `title_margin` | margin |  | Margin around the title. |
| `title_align` | `"left"` / `"center"` / `"right"` | `"center"` | Horizontal alignment of the title. |
| `title_height` | number | `45` | Height reserved for the title row. |
| `sub_title_text` | string |  | Sub-title text, drawn under the title. |
| `sub_title_font_size` | number | `14` | Sub-title font size. |
| `sub_title_font_color` | color | theme | Sub-title font color. |
| `sub_title_font_weight` | string |  | Sub-title font weight. |
| `sub_title_margin` | margin |  | Margin around the sub-title. |
| `sub_title_align` | `"left"` / `"center"` / `"right"` | `"center"` | Horizontal alignment of the sub-title. |
| `sub_title_height` | number | `20` | Height reserved for the sub-title row. |
| `texts` | object[] |  | Texts written over the diagram: a copyright line, a watermark. See [`texts[]`](#texts). |
| `compact` | boolean | `false` | Emits compact SVG: the same picture, typically 20–30% smaller. |
| `text_as_paths` | boolean | `false` | Converts every `<text>` element into self-contained glyph `<path>` elements wrapped in `<g aria-label="...">`. |
| `dark_theme` | string / object |  | Optional dark-mode theme name or [color-only inline override object](#adaptive-dark-theme-object) emitting `@media (prefers-color-scheme: dark)` CSS classes. |
| `animation` | boolean / object | `false` | Staggers nodes and edges by topological rank or depth as the diagram appears (`true` uses the defaults, or pass `duration_ms`, `stagger_ms`, `easing`). See [`animation`](#animation). |
| `sketch` | boolean / object | `false` | Draws the diagram in a hand-drawn sketch style (`true` uses the defaults, or pass `roughness`, `seed`, `font_family`). See [`sketch`](#sketch). |
| `tooltip_show` | boolean | `false` | Emits native SVG `<title>` tooltips on nodes and labeled edges (without floating text overlays). |
| `allow_links` | boolean | `false` | Uniform hyperlink opt-in flag across diagram types (WaveDrom diagrams emit no links). Defaults to `false`. |

<!-- example: wavedrom -->

```json
{
  "title_text": "AXI Handshake",
  "source": "{\n  \"signal\": [\n    { \"name\": \"clk\", \"wave\": \"p....\" },\n    { \"name\": \"valid\", \"wave\": \"01.0.\" },\n    { \"name\": \"data\", \"wave\": \"x.=.x\", \"data\": [\"PKT\"] }\n  ]\n}"
}
```

## Svgbob

`SvgbobChart::from_json` (requires the `svgbob` feature) — Best for converting existing ASCII/Unicode box-and-arrow diagrams cleanly into crisp SVG vectors without rewriting them into another DSL. Accepts only `source` and the options below.

<!-- guide: svgbob -->

- category: diagram
- best_for: Turning ASCII or Unicode box-and-arrow diagrams (`+--+`, `--->`, diamonds, cylinders, bridges) directly into clean vector SVG diagrams.
- avoid_when: Use structured DSLs (`mermaid`, `d2`, `dot`) when authoring diagrams from scratch rather than preserving an ASCII layout.
- alternatives: `mermaid`, `d2`, `dot`
- primary_keys: `source`
- key_options: `source`, `theme`, `font_family`, `sketch`
- note: Converts ASCII boxes, Unicode box-drawing characters, intersections, and arrows into smooth crisp SVG paths.

<!-- keys: svgbob -->

| Key | Type | Default | Description |
|---|---|---|---|
| `source` | string |  | ASCII or Unicode diagram source text (`+`, `-`, `|`, box-drawing characters, arrows, and labels). |
| `theme` | string / object | `"light"` | Name of a registered theme (`light`, `dark`, `ant`, `vintage`, `shine`, `walden`, `westeros`, `chalk`, `grafana`, `shadcn`, or added with `add_theme`), or an [inline theme object](#inline-theme-object). |
| `width` | number > 0 | auto | Target width in pixels; when omitted, automatically sizes to the laid-out diagram content. |
| `height` | number > 0 | auto | Target height in pixels; when omitted, automatically sizes to the laid-out diagram content. |
| `x` | number | `0` | Horizontal offset of the chart inside the SVG. |
| `y` | number | `0` | Vertical offset of the chart inside the SVG. |
| `margin` | margin | theme | Margin around the diagram. |
| `font_family` | string | `"Roboto"` | Font family of every text; unregistered names stay in the SVG while text measurement silently falls back to `"Roboto"`. |
| `background_color` | color | theme | Background color of the diagram. |
| `title_text` | string |  | Title text rendered above the diagram. |
| `title_font_size` | number | `18` | Title font size. |
| `title_font_color` | color | theme | Title font color. |
| `title_font_weight` | string | `"bold"` | Title font weight. |
| `title_margin` | margin |  | Margin around the title. |
| `title_align` | `"left"` / `"center"` / `"right"` | `"center"` | Horizontal alignment of the title. |
| `title_height` | number | `45` | Height reserved for the title row. |
| `sub_title_text` | string |  | Sub-title text, drawn under the title. |
| `sub_title_font_size` | number | `14` | Sub-title font size. |
| `sub_title_font_color` | color | theme | Sub-title font color. |
| `sub_title_font_weight` | string |  | Sub-title font weight. |
| `sub_title_margin` | margin |  | Margin around the sub-title. |
| `sub_title_align` | `"left"` / `"center"` / `"right"` | `"center"` | Horizontal alignment of the sub-title. |
| `sub_title_height` | number | `20` | Height reserved for the sub-title row. |
| `texts` | object[] |  | Texts written over the diagram: a copyright line, a watermark. See [`texts[]`](#texts). |
| `compact` | boolean | `false` | Emits compact SVG: the same picture, typically 20–30% smaller. |
| `text_as_paths` | boolean | `false` | Converts every `<text>` element into self-contained glyph `<path>` elements wrapped in `<g aria-label="...">`. |
| `dark_theme` | string / object |  | Optional dark-mode theme name or [color-only inline override object](#adaptive-dark-theme-object) emitting `@media (prefers-color-scheme: dark)` CSS classes. |
| `animation` | boolean / object | `false` | Staggers nodes and edges by topological rank or depth as the diagram appears (`true` uses the defaults, or pass `duration_ms`, `stagger_ms`, `easing`). See [`animation`](#animation). |
| `sketch` | boolean / object | `false` | Draws the diagram in a hand-drawn sketch style (`true` uses the defaults, or pass `roughness`, `seed`, `font_family`). See [`sketch`](#sketch). |
| `tooltip_show` | boolean | `false` | Emits native SVG `<title>` tooltips on nodes and labeled edges (without floating text overlays). |
| `allow_links` | boolean | `false` | When `true`, safe `http://` and `https://` URLs detected in text labels wrap text in SVG `<a href="...">` elements. Defaults to `false`. |

<!-- example: svgbob -->

```json
{
  "title_text": "Pipeline",
  "source": "+-------+     +-------+\n| Parse | --> |  Emit |\n+-------+     +-------+"
}
```

## C4

`C4Chart::from_json` (requires the `c4` feature) — Best for formal C4 software architecture diagrams (`SystemContext`, `Container`, `Component`, `Dynamic`, `Deployment`) using Structurizr DSL, Mermaid C4, or PlantUML C4 stdlib macros. Accepts only `source` and the options below.

<!-- guide: c4 -->

- category: diagram
- best_for: Multi-level C4 software architecture (`SystemContext`, `Container`, `Component`, `Dynamic`, `Deployment`) written in Structurizr DSL, Mermaid C4, or PlantUML C4 stdlib macros with deployment nesting and boundary legends.
- avoid_when: Use `d2` or `mermaid` (`flowchart` / `architecture-beta`) for ad-hoc topology sketches without formal C4 element/view hierarchy.
- alternatives: `d2`, `mermaid`, `plantuml`
- primary_keys: `source`
- key_options: `source`, `allow_links`, `theme`, `font_family`, `sketch`
- note: Supports Structurizr `workspace`, `C4Context`..`C4Deployment`, and PlantUML C4 stdlib macros (`allow_links` defaults to `false`).

<!-- keys: c4 -->

| Key | Type | Default | Description |
|---|---|---|---|
| `source` | string |  | C4 diagram source text (Structurizr DSL, Mermaid C4, or PlantUML C4). |
| `theme` | string / object | `"light"` | Name of a registered theme (`light`, `dark`, `ant`, `vintage`, `shine`, `walden`, `westeros`, `chalk`, `grafana`, `shadcn`, or added with `add_theme`), or an [inline theme object](#inline-theme-object). |
| `width` | number > 0 | auto | Target width in pixels; when omitted, automatically sizes to the laid-out diagram content. |
| `height` | number > 0 | auto | Target height in pixels; when omitted, automatically sizes to the laid-out diagram content. |
| `x` | number | `0` | Horizontal offset of the chart inside the SVG. |
| `y` | number | `0` | Vertical offset of the chart inside the SVG. |
| `margin` | margin | theme | Margin around the diagram. |
| `font_family` | string | `"Roboto"` | Font family of every text; unregistered names stay in the SVG while text measurement silently falls back to `"Roboto"`. |
| `background_color` | color | theme | Background color of the diagram. |
| `title_text` | string |  | Title text rendered above the diagram. |
| `title_font_size` | number | `18` | Title font size. |
| `title_font_color` | color | theme | Title font color. |
| `title_font_weight` | string | `"bold"` | Title font weight. |
| `title_margin` | margin |  | Margin around the title. |
| `title_align` | `"left"` / `"center"` / `"right"` | `"center"` | Horizontal alignment of the title. |
| `title_height` | number | `45` | Height reserved for the title row. |
| `sub_title_text` | string |  | Sub-title text, drawn under the title. |
| `sub_title_font_size` | number | `14` | Sub-title font size. |
| `sub_title_font_color` | color | theme | Sub-title font color. |
| `sub_title_font_weight` | string |  | Sub-title font weight. |
| `sub_title_margin` | margin |  | Margin around the sub-title. |
| `sub_title_align` | `"left"` / `"center"` / `"right"` | `"center"` | Horizontal alignment of the sub-title. |
| `sub_title_height` | number | `20` | Height reserved for the sub-title row. |
| `texts` | object[] |  | Texts written over the diagram: a copyright line, a watermark. See [`texts[]`](#texts). |
| `compact` | boolean | `false` | Emits compact SVG: the same picture, typically 20–30% smaller. |
| `text_as_paths` | boolean | `false` | Converts every `<text>` element into self-contained glyph `<path>` elements wrapped in `<g aria-label="...">`. |
| `dark_theme` | string / object |  | Optional dark-mode theme name or [color-only inline override object](#adaptive-dark-theme-object) emitting `@media (prefers-color-scheme: dark)` CSS classes. |
| `animation` | boolean / object | `false` | Staggers nodes and edges by topological rank or depth as the diagram appears (`true` uses the defaults, or pass `duration_ms`, `stagger_ms`, `easing`). See [`animation`](#animation). |
| `sketch` | boolean / object | `false` | Draws the diagram in a hand-drawn sketch style (`true` uses the defaults, or pass `roughness`, `seed`, `font_family`). See [`sketch`](#sketch). |
| `tooltip_show` | boolean | `false` | Emits native SVG `<title>` tooltips on nodes and labeled edges (without floating text overlays). |
| `allow_links` | boolean | `false` | When `true`, safe `$link` / `url` attributes wrap elements and boundaries in SVG `<a href="...">` elements (allowing `http://`, `https://`, `mailto:`, and relative URLs; blocking `javascript:` / `data:`). Defaults to `false`. |

<!-- example: c4 -->

```json
{
  "title_text": "Banking Context",
  "source": "workspace {\n  model {\n    customer = person \"Customer\" \"Bank account holder\"\n    banking = softwareSystem \"Internet Banking\" \"Allows customers to manage accounts\"\n    ledger = softwareSystem \"Core Ledger\" \"Account ledger\"\n    customer -> banking \"Uses\" \"HTTPS\"\n    banking -> ledger \"Queries\" \"XML\"\n  }\n  views {\n    systemContext banking {\n      include *\n      autoLayout lr\n    }\n  }\n}"
}
```

## DBML

`DbmlChart::from_json` (requires the `dbml` feature) — Best for database schema ER modeling authored directly in DBML (`Table`, `Ref`, `Enum`, `TableGroup`, `Project`) with primary/foreign keys and column types. Accepts only `source` and the options below.

<!-- guide: dbml -->

- category: diagram
- best_for: Database schema ER diagrams authored directly in DBML (`Table`, `Ref`, `Enum`, `TableGroup`, `Project`) with keys, constraints, cardinality, and column types.
- avoid_when: Use `mermaid` (`erDiagram`) for lightweight conceptual ER diagrams; `d2` (`sql_table`) when mixing DB tables with services/queues.
- alternatives: `mermaid`, `d2`, `plantuml`
- primary_keys: `source`
- key_options: `source`, `allow_links`, `theme`, `font_family`, `sketch`
- note: Parses tables, PK/UK/FK indexes, enums, table groups, and schemas directly into an ER diagram SVG.

<!-- keys: dbml -->

| Key | Type | Default | Description |
|---|---|---|---|
| `source` | string |  | DBML schema source text (`Table`, `Ref`, `Enum`, `TableGroup`, `Project`). |
| `theme` | string / object | `"light"` | Name of a registered theme (`light`, `dark`, `ant`, `vintage`, `shine`, `walden`, `westeros`, `chalk`, `grafana`, `shadcn`, or added with `add_theme`), or an [inline theme object](#inline-theme-object). |
| `width` | number > 0 | auto | Target width in pixels; when omitted, automatically sizes to the laid-out diagram content. |
| `height` | number > 0 | auto | Target height in pixels; when omitted, automatically sizes to the laid-out diagram content. |
| `x` | number | `0` | Horizontal offset of the chart inside the SVG. |
| `y` | number | `0` | Vertical offset of the chart inside the SVG. |
| `margin` | margin | theme | Margin around the diagram. |
| `font_family` | string | `"Roboto"` | Font family of every text; unregistered names stay in the SVG while text measurement silently falls back to `"Roboto"`. |
| `background_color` | color | theme | Background color of the diagram. |
| `title_text` | string |  | Title text rendered above the diagram. |
| `title_font_size` | number | `18` | Title font size. |
| `title_font_color` | color | theme | Title font color. |
| `title_font_weight` | string | `"bold"` | Title font weight. |
| `title_margin` | margin |  | Margin around the title. |
| `title_align` | `"left"` / `"center"` / `"right"` | `"center"` | Horizontal alignment of the title. |
| `title_height` | number | `45` | Height reserved for the title row. |
| `sub_title_text` | string |  | Sub-title text, drawn under the title. |
| `sub_title_font_size` | number | `14` | Sub-title font size. |
| `sub_title_font_color` | color | theme | Sub-title font color. |
| `sub_title_font_weight` | string |  | Sub-title font weight. |
| `sub_title_margin` | margin |  | Margin around the sub-title. |
| `sub_title_align` | `"left"` / `"center"` / `"right"` | `"center"` | Horizontal alignment of the sub-title. |
| `sub_title_height` | number | `20` | Height reserved for the sub-title row. |
| `texts` | object[] |  | Texts written over the diagram: a copyright line, a watermark. See [`texts[]`](#texts). |
| `compact` | boolean | `false` | Emits compact SVG: the same picture, typically 20–30% smaller. |
| `text_as_paths` | boolean | `false` | Converts every `<text>` element into self-contained glyph `<path>` elements wrapped in `<g aria-label="...">`. |
| `dark_theme` | string / object |  | Optional dark-mode theme name or [color-only inline override object](#adaptive-dark-theme-object) emitting `@media (prefers-color-scheme: dark)` CSS classes. |
| `animation` | boolean / object | `false` | Staggers nodes and edges by topological rank or depth as the diagram appears (`true` uses the defaults, or pass `duration_ms`, `stagger_ms`, `easing`). See [`animation`](#animation). |
| `sketch` | boolean / object | `false` | Draws the diagram in a hand-drawn sketch style (`true` uses the defaults, or pass `roughness`, `seed`, `font_family`). See [`sketch`](#sketch). |
| `tooltip_show` | boolean | `false` | Emits native SVG `<title>` tooltips on nodes and labeled edges (without floating text overlays). |
| `allow_links` | boolean | `false` | Uniform hyperlink opt-in flag across diagram types. Defaults to `false`. |

<!-- example: dbml -->

```json
{
  "title_text": "Store Schema",
  "source": "Table users {\n  id int [pk]\n  email varchar [unique]\n}\n\nTable orders {\n  id int [pk]\n  user_id int [ref: > users.id]\n  total int\n}"
}
```

## PlantUML

`PlantUmlChart::from_json` (requires the `plantuml` feature) — Best when working with existing PlantUML specifications across the supported subset (sequence, class, modern activity, state, component, mindmap, WBS, gantt, plus PlantUML C4 when `c4` is enabled). Accepts only `source` and the options below.

<!-- guide: plantuml -->

- category: diagram
- best_for: Existing PlantUML specifications across the supported subset: `sequence`, `class`, modern `activity` (`if/while/fork`), `state`, `component`, `mindmap`, `WBS`, `gantt`, plus PlantUML C4.
- avoid_when: Use `mermaid` for greenfield docs unless targeting PlantUML compatibility.
- alternatives: `mermaid`, `c4`, `d2`, `gantt`
- primary_keys: `source`
- key_options: `source`, `allow_links`, `theme`, `font_family`, `sketch`
- note: Supports `@startuml`, `@startmindmap`, `@startwbs`, `@startgantt`, plus C4 stdlib macros (`!include <C4/C4_*>`).

<!-- keys: plantuml -->

| Key | Type | Default | Description |
|---|---|---|---|
| `source` | string |  | PlantUML diagram source (`@startuml`..`@enduml`, `@startmindmap`, `@startwbs`, `@startgantt`). |
| `theme` | string / object | `"light"` | Name of a registered theme (`light`, `dark`, `ant`, `vintage`, `shine`, `walden`, `westeros`, `chalk`, `grafana`, `shadcn`, or added with `add_theme`), or an [inline theme object](#inline-theme-object). |
| `width` | number > 0 | auto | Target width in pixels; when omitted, automatically sizes to the laid-out diagram content. |
| `height` | number > 0 | auto | Target height in pixels; when omitted, automatically sizes to the laid-out diagram content. |
| `x` | number | `0` | Horizontal offset of the chart inside the SVG. |
| `y` | number | `0` | Vertical offset of the chart inside the SVG. |
| `margin` | margin | theme | Margin around the diagram. |
| `font_family` | string | `"Roboto"` | Font family of every text; unregistered names stay in the SVG while text measurement silently falls back to `"Roboto"`. |
| `background_color` | color | theme | Background color of the diagram. |
| `title_text` | string |  | Title text rendered above the diagram. |
| `title_font_size` | number | `18` | Title font size. |
| `title_font_color` | color | theme | Title font color. |
| `title_font_weight` | string | `"bold"` | Title font weight. |
| `title_margin` | margin |  | Margin around the title. |
| `title_align` | `"left"` / `"center"` / `"right"` | `"center"` | Horizontal alignment of the title. |
| `title_height` | number | `45` | Height reserved for the title row. |
| `sub_title_text` | string |  | Sub-title text, drawn under the title. |
| `sub_title_font_size` | number | `14` | Sub-title font size. |
| `sub_title_font_color` | color | theme | Sub-title font color. |
| `sub_title_font_weight` | string |  | Sub-title font weight. |
| `sub_title_margin` | margin |  | Margin around the sub-title. |
| `sub_title_align` | `"left"` / `"center"` / `"right"` | `"center"` | Horizontal alignment of the sub-title. |
| `sub_title_height` | number | `20` | Height reserved for the sub-title row. |
| `texts` | object[] |  | Texts written over the diagram: a copyright line, a watermark. See [`texts[]`](#texts). |
| `compact` | boolean | `false` | Emits compact SVG: the same picture, typically 20–30% smaller. |
| `text_as_paths` | boolean | `false` | Converts every `<text>` element into self-contained glyph `<path>` elements wrapped in `<g aria-label="...">`. |
| `dark_theme` | string / object |  | Optional dark-mode theme name or [color-only inline override object](#adaptive-dark-theme-object) emitting `@media (prefers-color-scheme: dark)` CSS classes. |
| `animation` | boolean / object | `false` | Staggers nodes and edges by topological rank or depth as the diagram appears (`true` uses the defaults, or pass `duration_ms`, `stagger_ms`, `easing`). See [`animation`](#animation). |
| `sketch` | boolean / object | `false` | Draws the diagram in a hand-drawn sketch style (`true` uses the defaults, or pass `roughness`, `seed`, `font_family`). See [`sketch`](#sketch). |
| `tooltip_show` | boolean | `false` | Emits native SVG `<title>` tooltips on nodes and labeled edges (without floating text overlays). |
| `allow_links` | boolean | `false` | When `true`, safe URL links may wrap elements in SVG `<a href="...">` tags. Defaults to `false`. |

<!-- example: plantuml -->

```json
{
  "title_text": "Order Flow",
  "source": "@startuml\nparticipant Client\nparticipant Gateway\nparticipant Orders\nClient -> Gateway : Request\nGateway -> Orders : Create\nOrders --> Gateway : Created\nGateway --> Client : Done\n@enduml"
}
```

## D2

`D2Chart::from_json` (requires the `d2` feature) — Best for modern declarative system architecture, nested cloud/service containers, `sql_table` schemas, and `class` blocks written in D2 syntax. Accepts only `source` and the options below.

<!-- guide: d2 -->

- category: diagram
- best_for: Modern declarative system architecture, nested multi-tier cloud/infrastructure containers, 21 semantic shapes (`cylinder`, `queue`, `cloud`, `person`), and mixed `sql_table` / `class` blocks with automatic styling.
- avoid_when: Use `mermaid` when broad Markdown compatibility or sequence/state/gitGraph/kanban diagrams are needed; use `c4` for strict Structurizr C4 semantics.
- alternatives: `mermaid`, `c4`, `dot`, `dbml`
- primary_keys: `source`
- key_options: `source`, `allow_links`, `theme`, `font_family`, `sketch`
- note: Pure-Rust D2 renderer supporting 21 shapes, crow's-foot arrowheads, dashed strokes, 3D stores, and style classes. Prefer `render_diagram` (`DiagramLanguage::D2`).

<!-- keys: d2 -->

| Key | Type | Default | Description |
|---|---|---|---|
| `source` | string |  | D2 diagram source text (nodes, containers, edges, `sql_table`, `class`, `style.*`). |
| `theme` | string / object | `"light"` | Name of a registered theme (`light`, `dark`, `ant`, `vintage`, `shine`, `walden`, `westeros`, `chalk`, `grafana`, `shadcn`, or added with `add_theme`), or an [inline theme object](#inline-theme-object). |
| `width` | number > 0 | auto | Target width in pixels; when omitted, automatically sizes to the laid-out diagram content. |
| `height` | number > 0 | auto | Target height in pixels; when omitted, automatically sizes to the laid-out diagram content. |
| `x` | number | `0` | Horizontal offset of the chart inside the SVG. |
| `y` | number | `0` | Vertical offset of the chart inside the SVG. |
| `margin` | margin | theme | Margin around the diagram. |
| `font_family` | string | `"Roboto"` | Font family of every text; unregistered names stay in the SVG while text measurement silently falls back to `"Roboto"`. |
| `background_color` | color | theme | Background color of the diagram. |
| `title_text` | string |  | Title text rendered above the diagram. |
| `title_font_size` | number | `18` | Title font size. |
| `title_font_color` | color | theme | Title font color. |
| `title_font_weight` | string | `"bold"` | Title font weight. |
| `title_margin` | margin |  | Margin around the title. |
| `title_align` | `"left"` / `"center"` / `"right"` | `"center"` | Horizontal alignment of the title. |
| `title_height` | number | `45` | Height reserved for the title row. |
| `sub_title_text` | string |  | Sub-title text, drawn under the title. |
| `sub_title_font_size` | number | `14` | Sub-title font size. |
| `sub_title_font_color` | color | theme | Sub-title font color. |
| `sub_title_font_weight` | string |  | Sub-title font weight. |
| `sub_title_margin` | margin |  | Margin around the sub-title. |
| `sub_title_align` | `"left"` / `"center"` / `"right"` | `"center"` | Horizontal alignment of the sub-title. |
| `sub_title_height` | number | `20` | Height reserved for the sub-title row. |
| `texts` | object[] |  | Texts written over the diagram: a copyright line, a watermark. See [`texts[]`](#texts). |
| `compact` | boolean | `false` | Emits compact SVG: the same picture, typically 20–30% smaller. |
| `text_as_paths` | boolean | `false` | Converts every `<text>` element into self-contained glyph `<path>` elements wrapped in `<g aria-label="...">`. |
| `dark_theme` | string / object |  | Optional dark-mode theme name or [color-only inline override object](#adaptive-dark-theme-object) emitting `@media (prefers-color-scheme: dark)` CSS classes. |
| `animation` | boolean / object | `false` | Staggers nodes and edges by topological rank or depth as the diagram appears (`true` uses the defaults, or pass `duration_ms`, `stagger_ms`, `easing`). See [`animation`](#animation). |
| `sketch` | boolean / object | `false` | Draws the diagram in a hand-drawn sketch style (`true` uses the defaults, or pass `roughness`, `seed`, `font_family`). See [`sketch`](#sketch). |
| `tooltip_show` | boolean | `false` | Emits native SVG `<title>` tooltips on nodes and labeled edges (without floating text overlays). |
| `allow_links` | boolean | `false` | When `true`, safe `link` attributes wrap nodes and containers in SVG `<a href="...">` elements (blocking unsafe schemes). Defaults to `false`. |

<!-- example: d2 -->

```json
{
  "title_text": "System Topology",
  "source": "direction: right\nweb: Web App\napi: API Gateway\ndb: Postgres { shape: cylinder }\nweb -> api: HTTPS\napi -> db: SQL"
}
```

## Multi chart

`MultiChart::from_json` — Best for composite dashboards combining multiple heterogeneous charts in vertical stacks (`gap`), shared-x aligned stacks (`align_plots`), responsive grids (`columns`), or explicit positions (`x`, `y`). It does not take the common options.

<!-- guide: multi -->

- category: core
- best_for: Composite dashboards combining heterogeneous child charts in vertical stacks (`gap`), aligned shared-x stacks (`align_plots`), 2D grids (`columns`), or explicit coordinates (`x`, `y`).
- avoid_when: Use a single chart directly whenever only one chart is needed.
- alternatives: none
- primary_keys: `child_charts`
- key_options: `child_charts`, `columns`, `align_plots`, `gap`, `row_gap`
- note: Set `columns` + per-child `col_span` for CSS-grid-like dashboards, or explicit `x`/`y` / `align_plots`. For CJK text in `multi`, set `font_family` on each child chart.

<!-- keys: multi -->

| Key | Type | Default | Description |
|---|---|---|---|
| `theme` | string / object |  | Theme (name or [inline theme object](#inline-theme-object)) of every child that does not set its own. |
| `margin` | margin | `10` | Margin around the whole composition. |
| `gap` | number | `10` | Vertical gap between the children that are placed automatically. |
| `background_color` | color |  | Background color of the whole composition; without one only the children draw their backgrounds. |
| `child_charts` | array |  | The charts, drawn one below the other: each one the options of its chart type, plus the keys below. |
| `compact` | boolean | `false` | Emits compact SVG for the composition and every child. |
| `text_as_paths` | boolean | `false` | Converts every `<text>` element in the composition and child charts into self-contained glyph `<path>` elements wrapped in `<g aria-label="...">`. |
| `dark_theme` | string / object |  | Optional root dark-mode theme name or [color-only inline override object](#adaptive-dark-theme-object); runs dual-pass at the composition root and merges CSS rules into one shared `<style>`. |
| `animation` | boolean / object | `false` | Lets every child chart that does not explicitly set or disable `animation` inherit this entrance animation configuration. See [`animation`](#animation). |
| `sketch` | boolean / object | `false` | Draws every child chart that does not explicitly set or disable `sketch` in a hand-drawn sketch style. See [`sketch`](#sketch). |
| `texts` | object[] |  | Texts written over the whole composition: a copyright line, a watermark. See [`texts[]`](#texts). A child has `texts` of its own, over itself. The room a text reserves is around the `margin`: the children start inside of it, but for those placed by `x` and `y`, which stay where they are put. |
| `align_plots` | boolean | `false` | Lines up the plots of the children one above the other: they start where the one that starts furthest from the left starts and end where the one that ends furthest from the right ends, whatever their axes take — a candlestick chart and the bars of its volume below it share their x positions. It sets `grid_left` and `grid_right` of the bar, line, candlestick, histogram, scatter, box plot and waterfall children that are not placed by `x` and `y`. Ignored when `columns > 0`. |
| `columns` | integer ≥ 0 | `0` | Number of grid columns; `0` disables grid layout and keeps vertical stacking. When `columns > 0`, `align_plots` is ignored, each grid child's `width` is overridden by its spanned cells, children with `x` or `y` stay outside the grid, and a Mermaid child wider than its cell overflows without scaling. |
| `width` | number |  | Total width of the composition (including margins and reserved text room) in grid mode (`columns > 0`). Without one, column width comes from the widest grid child. |
| `row_gap` | number |  | Vertical gap between grid rows when `columns > 0`; defaults to `gap`. |
| `column_gap` | number |  | Horizontal gap between grid columns when `columns > 0`; defaults to `gap`. |

### `child_charts[]`

<!-- keys: multi.child_charts -->

| Key | Type | Default | Description |
|---|---|---|---|
| `type` | string |  | Type of the child: `bar` (the default), `line`, `horizontal_bar`, `pie`, `radar`, `table`, `scatter`, `candlestick`, `heatmap`, `funnel`, `waterfall`, `calendar`, `gauge`, `treemap`, `venn`, `box_plot`, `sunburst`, `sankey`, `tree`, `graph`, `parallel`, `theme_river`, `histogram`, `polar_bar`, `chord`, `gantt`, `map`, `lines`, `bullet`, `stat`, `timeline`, `word_cloud`, `mermaid` (with the `mermaid` feature), `dot` (with the `dot` feature), `dbml` (with the `dbml` feature), `wavedrom` (with the `wavedrom` feature), `svgbob` (with the `svgbob` feature), `plantuml` (with the `plantuml` feature), `c4` (with the `c4` feature) or `d2` (with the `d2` feature). |
| `x` | number |  | Horizontal position of the child; with `x` or `y` set, the child is placed there instead of below the previous one or into the grid. |
| `y` | number |  | Vertical position of the child. |
| `col_span` | integer ≥ 0 | `1` | Number of grid columns the child spans when `columns > 0` (clamped to `1..=columns`). |
| `row_span` | integer ≥ 0 | `1` | Number of grid rows the child spans when `columns > 0` (minimum `1`). |

<!-- example: multi -->

```json
{
  "gap": 10,
  "child_charts": [
    {
      "type": "bar",
      "x_axis_data": ["Mon", "Tue"],
      "series_list": [
        {"name": "Email", "data": [120, 132]}
      ]
    },
    {
      "type": "pie",
      "height": 300,
      "series_list": [
        {"name": "Email", "data": [40]},
        {"name": "Search", "data": [38]}
      ]
    }
  ]
}
```

## Keys for tools

Two more keys are accepted by every chart and do nothing, so that a tool around the library (the web editor, for one) can keep them in the same document:

<!-- keys: envelope -->

| Key | Type | Default | Description |
|---|---|---|---|
| `type` | string |  | Chart type, for tools that pass one document to several chart types. Ignored by `from_json`. |
| `quality` | number |  | Image quality, for tools that also encode the image. Ignored by `from_json`. |
