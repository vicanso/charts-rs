# JSON 参数

[English](./json.md)

每种图表都可以通过各自的 `from_json` 从一份 JSON 文档创建，例如 `BarChart::from_json(json)`。本页列出这类文档可以使用的全部键。

- 省略的键，或值为 `null` 的键，保持默认值。
- 文档在使用前会先校验：未知的键（疑似拼写错误时会给出提示）、类型不对的值、未知的枚举值或超出范围的尺寸都会报错，而不是被悄悄忽略。
- 枚举值不区分大小写。
- 默认值为“主题”表示取自所用主题。
- 键名与图表结构体的字段名一致，因此 [API 文档](https://docs.rs/charts-rs)对 Builder API 给出了同样的说明。

## 目录

- [值类型](#值类型)
- [通用参数](#通用参数)
- 图表：[Bar](#bar)、[Horizontal bar](#horizontal-bar)、[Line](#line)、[Pie](#pie)、[Radar](#radar)、[Scatter](#scatter)、[Candlestick](#candlestick)、[Table](#table)、[Heatmap](#heatmap)、[Funnel](#funnel)、[Waterfall](#waterfall)、[Calendar](#calendar)、[Gauge](#gauge)、[Bullet](#bullet)、[Stat](#stat)、[Timeline](#timeline)、[Treemap](#treemap)、[Box plot](#box-plot)、[Sunburst](#sunburst)、[Sankey](#sankey)、[Tree](#tree)、[Graph](#graph)、[Parallel](#parallel)、[Theme river](#theme-river)、[Histogram](#histogram)、[Polar bar](#polar-bar)、[Chord](#chord)、[Gantt](#gantt)、[Lines](#lines)、[Map](#map)、[Word cloud](#word-cloud)、[Dot](#dot)、[Mermaid](#mermaid)、[Multi chart](#multi-chart)
- [供工具使用的键](#供工具使用的键)

## 值类型

| 类型 | 写法 |
|---|---|
| 数字 | 任意 JSON 数字。 |
| 整数 | 非负整数。刻度数、分段数最大 1000，序号最大 1 000 000。 |
| 颜色 | `"#rgb"`、`"#rgba"`、`"#rrggbb"`、`"#rrggbbaa"`、`"rgb(r, g, b)"`、`"rgba(r, g, b, a)"` 或 `"transparent"`。 |
| 边距 | 一个数字（四边相同），或 `{"left": 5, "top": 5, "right": 5, "bottom": 5}`（省略的边为 `0`）。 |
| 刻度类型 | `"linear"`、`"log"`（以 10 为底）、`"log2"`、`"log10"`，或 `{"type": "log", "base": 5}`。 |
| x 值 | 数字，或字符串形式的日期：`"2024-03-01"`、`"2024-03-01 08:30"`、`"2024-03-01T08:30:00+08:00"`。时间轴上的数字是 unix 秒。 |
| 数字数组 | 数字组成的数组；`null` 表示缺失值。 |
| 颜色数组 | 颜色组成的数组；`null` 表示该位置保持默认。 |

## 通用参数

除表格和组合图外，所有图表都接受这些键。每种图表只使用对它有意义的部分：例如饼图没有坐标轴，轴相关的键对它不起作用。

<!-- keys: base -->

### 画布

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `theme` | 字符串 | `"light"` | 主题名称：`light`、`dark`、`ant`、`vintage`、`shine`、`walden`、`westeros`、`chalk`、`grafana`、`shadcn`，或通过 `add_theme` 注册的主题。未知名称会报错。 |
| `width` | 正数 | `600` | 图表宽度（像素）。 |
| `height` | 正数 | `400` | 图表高度（像素）。 |
| `x` | 数字 | `0` | 图表在 SVG 中的水平偏移。 |
| `y` | 数字 | `0` | 图表在 SVG 中的垂直偏移。 |
| `margin` | 边距 | `5` | 图表四周的外边距。 |
| `font_family` | 字符串 | `"Roboto"` | 所有文字使用的字体。未注册的字体名不会报错：仍会写入 SVG，但文字宽度测量会静默回退到 `"Roboto"`（见使用指南的[字体](./guide-zh.md#字体)一节）。 |
| `background_color` | 颜色 | 主题 | 图表背景色；为 `"transparent"` 时不绘制背景。 |
| `compact` | 布尔 | `false` | 输出精简的 SVG：画面相同，体积通常小 20–30%。 |
| `empty_text` | 字符串 |  | 没有数据可画时显示在绘图区中央的文字。 |

### 标题

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `title_text` | 字符串 |  | 标题文字；为空时不绘制标题。 |
| `title_font_size` | 数字 | `18` | 标题字号。 |
| `title_font_color` | 颜色 | 主题 | 标题字体颜色。 |
| `title_font_weight` | 字符串 | `"bold"` | 标题字重，例如 `"bold"`。 |
| `title_margin` | 边距 |  | 标题四周的边距。 |
| `title_align` | `"left"` / `"center"` / `"right"` | `"center"` | 标题的水平对齐方式。 |
| `title_height` | 数字 | `30` | 标题行占用的高度。 |

### 副标题

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `sub_title_text` | 字符串 |  | 副标题文字，显示在标题下方。 |
| `sub_title_font_size` | 数字 | `14` | 副标题字号。 |
| `sub_title_font_color` | 颜色 | 主题 | 副标题字体颜色。 |
| `sub_title_font_weight` | 字符串 |  | 副标题字重，例如 `"bold"`。 |
| `sub_title_margin` | 边距 |  | 副标题四周的边距。 |
| `sub_title_align` | `"left"` / `"center"` / `"right"` | `"center"` | 副标题的水平对齐方式。 |
| `sub_title_height` | 数字 | `20` | 副标题行占用的高度。 |

### 图例

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `legend_show` | 布尔 |  | 是否显示图例。默认显示，饼图、主题河流图和瀑布图默认隐藏。 |
| `legend_position` | `"top"` / `"bottom"` / `"left"` / `"right"` | `"top"` | 图例位置：顶部（默认）、底部，或在绘图区左侧 / 右侧纵向排列。位于顶部时，若与标题互不遮挡（例如标题居左、图例居右）则与标题同一行；若会压在标题或副标题上，则自动排到它们下方。 |
| `legend_align` | `"left"` / `"center"` / `"right"` | `"center"` | 图例的水平对齐方式。 |
| `legend_category` | `"normal"` / `"rect"` / `"round_rect"` / `"circle"` | `"normal"` | 图例标记的形状：带圆点的线段（`normal`）、矩形、圆角矩形或圆形。 |
| `legend_font_size` | 数字 | `14` | 图例字号。 |
| `legend_font_color` | 颜色 | 主题 | 图例字体颜色。 |
| `legend_font_weight` | 字符串 |  | 图例字重，例如 `"bold"`。 |
| `legend_margin` | 边距 |  | 图例四周的边距。顶部图例设置了 `top` 边距时，位置以该边距为准，不会再自动移到标题下方。 |

### X 轴

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `x_axis_data` | 字符串数组 |  | x 轴标签，即图表的类目。 |
| `x_axis_type` | `"category"` / `"value"` / `"time"` | `"category"` | 连续 x 轴上的值如何解读：普通数值（`value`）或时间戳（`time`）。只要给出 x 值，x 轴就是连续轴；日期字符串会自动选用 `time`。 |
| `x_axis_values` | x 值数组 |  | 每个数据点的 x 值，所有系列共用。设置后 x 轴变为连续轴：点按其数值定位，而不是等距排列（折线图、柱状图）。 |
| `x_axis_min` | x 值 |  | 连续 x 轴的固定起点；默认取第一个值。直方图中为第一个分箱的起点。 |
| `x_axis_max` | x 值 |  | 连续 x 轴的固定终点；默认取最后一个值。直方图中为最后一个分箱的终点。 |
| `x_axis_formatter` | 字符串 |  | x 轴标签的格式：`{c}` 代表标签本身；时间轴可使用由 `%Y %y %m %d %H %M %S %b` 组成的模式，例如 `"%m-%d %H:%M"`。 |
| `x_axis_time_offset` | 数字 | `0` | 时间轴显示所用的时区，以相对 UTC 的分钟数表示（东八区为 480）。 |
| `x_axis_title` | 字符串 |  | x 轴标题，显示在轴标签下方。 |
| `x_axis_hidden` | 布尔 | `false` | 隐藏 x 轴。极坐标柱状图中隐藏类目标签。 |
| `x_axis_height` | 数字 | `30` | x 轴占用的高度。 |
| `x_axis_stroke_color` | 颜色 | 主题 | x 轴轴线和刻度线的颜色。 |
| `x_axis_stroke_width` | 数字 | `1` | x 轴轴线和刻度线的宽度。 |
| `x_axis_font_size` | 数字 | `14` | x 轴标签字号。 |
| `x_axis_font_color` | 颜色 | 主题 | x 轴标签字体颜色。 |
| `x_axis_font_weight` | 字符串 |  | x 轴标签字重，例如 `"bold"`。 |
| `x_axis_name_gap` | 数字 | `5` | x 轴轴线与标签之间的间距。 |
| `x_axis_name_rotate` | 数字 | `0` | x 轴标签的旋转角度（弧度），例如 `0.785` 即 45°。 |
| `x_axis_margin` | 边距 |  | x 轴四周的边距。 |
| `x_boundary_gap` | 布尔 | `true` | `true` 时 x 轴两端留白，数据点位于类目中间；`false` 时首尾数据点落在轴的两端。 |
| `x_axis_label_overflow` | `"thin"` / `"rotate"` / `"ellipsis"` | `"thin"` | x 轴标签放不下时的处理方式：间隔省略（`thin`）、旋转（`rotate`）或截断加省略号（`ellipsis`）。 |

### Y 轴

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `y_axis_hidden` | 布尔 | `false` | 隐藏 y 轴。极坐标柱状图中隐藏数值标签。 |
| `y_axis_configs` | 对象数组 |  | 数值轴配置：第一项是左侧 y 轴，第二项是右侧 y 轴。 |

### 网格

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `grid_stroke_color` | 颜色 | 主题 | 网格线颜色。 |
| `grid_stroke_width` | 数字 | `1` | 网格线宽度。 |
| `grid_stroke_dash_array` | 字符串 |  | 网格线的虚线样式，写法同 SVG 的 `stroke-dasharray`（例如 `"4,2"`）。默认为实线。作用于带 x、y 轴的图表，甘特图、雷达图和极坐标柱状图的网格，以及单轴散点图（punch card）的行线和平行坐标图的轴线。 |
| `grid_left` | 数字 |  | 绘图区左边缘离图表左边缘的最小距离：比 y 轴所需的位置更靠里，用于让上下排列的图表绘图区对齐（见组合图的 `align_plots`）。y 轴需要更多空间时以 y 轴为准。适用于柱状图、折线图、蜡烛图、直方图、散点图、箱线图和瀑布图；散点图绘图区右侧的边缘直方图仍紧贴绘图区。 |
| `grid_right` | 数字 |  | 绘图区右边缘离图表右边缘的最小距离，含义同 `grid_left`。 |

### 系列

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `series_list` | 对象数组 |  | 图表的数据系列。 |
| `series_colors` | 颜色数组 | 主题 | 调色板：每个系列按顺序取色，用完后循环。 |
| `series_stroke_width` | 数字 | `2` | 系列线条的宽度。 |
| `series_symbol` | 对象 |  | 折线数据点上、以及雷达图多边形顶点上的标记；设为 `null` 则不绘制。折线的默认是半径等于 `series_stroke_width`、以背景色填充的圆。雷达图在此项和每个系列的 `symbol` 都未设置时，每个顶点仍是半径 2 的圆。 |
| `series_smooth` | 布尔 | `false` | 折线系列绘制为平滑曲线。 |
| `series_fill` | 布尔 | `false` | 填充折线系列下方的区域。 |
| `series_fill_opacity` | 数字 |  | 面积填充的不透明度，0 到 1。默认折线下方为 `0.39`，雷达图为 `0.2`。 |
| `series_label_formatter` | 字符串 |  | 数据标签的格式：`{c}` 数值、`{a}` 系列名、`{b}` 类目名、`{d}` 百分比、`{t}` 千位格式的数值。 |
| `series_label_font_size` | 数字 | `14` | 数据标签字号。 |
| `series_label_font_color` | 颜色 | 主题 | 数据标签字体颜色。 |
| `series_label_font_weight` | 字符串 |  | 数据标签字重，例如 `"bold"`。 |
| `series_label_hide_overlap` | 布尔 | `false` | 隐藏会与已绘制标签重叠的数据标签。 |
| `stack_percent` | 布尔 | `false` | 把同一堆叠内的系列显示为各自的占比：每个堆叠合计 100%，数值轴以百分比显示（柱状图、条形图、折线图、极坐标柱状图）。 |

### 提示与动画

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `tooltip_show` | 布尔 | `false` | 为每个数据图形添加悬停提示（纯 CSS 实现，无需脚本），同时写入供辅助工具使用的 `<title>`。日历图、仪表盘、平行坐标图、雷达图和主题河流图不支持。 |
| `tooltip_font_size` | 数字 |  | 悬停提示的字号。默认与数据标签相同（`series_label_font_size`）。 |
| `tooltip_font_color` | 颜色 |  | 悬停提示的字体颜色。默认与数据标签相同（`series_label_font_color`）。 |
| `tooltip_font_weight` | 字符串 |  | 悬停提示的字重，例如 `"bold"`。默认不设置。 |
| `texts` | 对象数组 |  | 叠加在图表上的文字，位置可以任意指定：版权声明、水印等。见 [`texts[]`](#texts)。主题也可以带文字，这里设置后会取代主题中的。 |
| `animation` | 对象 |  | 图表出现时的动画；`{}` 表示使用默认值。支持柱状图、条形图、折线图、饼图、漏斗图、旭日图、矩形树图、桑基图、直方图、极坐标柱状图与和弦图。 |
| `sketch` | 布尔 / 对象 | `false` | 以手绘草图风格绘制图表（`true` 使用默认值，或传入 `roughness`、`seed`、`font_family` 配置）。见 [`sketch`](#sketch)。 |

### `series_list[]`

<!-- keys: base.series_list -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `name` | 字符串 |  | 系列名称，显示在图例和提示中。 |
| `data` | 数字数组 |  | 系列的数值，每个类目一个；`null` 表示缺失点。部分图表的读取方式不同，见各图表小节。 |
| `index` | 非负整数 |  | 在调色板中的位置；默认取系列的序号。 |
| `y_axis_index` | 非负整数 | `0` | 系列所属的 y 轴：`0`（左）或 `1`（右）。 |
| `label_show` | 布尔 | `false` | 在每个数据点上显示数值标签。 |
| `category` | `"line"` / `"bar"` |  | 柱状图中把该系列绘制为折线（`line`）而不是柱。 |
| `start_index` | 非负整数 | `0` | 第一个数值对应的类目序号。 |
| `mark_lines` | 对象数组 |  | 横跨绘图区的标记线，位于系列的统计值或固定值处。 |
| `mark_points` | 对象数组 |  | 标记系列中的点，气泡里显示该点的数值：最小点、最大点，或按下标指定的任意点。以折线绘制的系列支持。 |
| `mark_areas` | 对象数组 |  | 横跨绘图区、介于两个值之间的阴影带。 |
| `colors` | 颜色数组 |  | 每个数据点各自的颜色（柱状图、条形图、极坐标柱状图）；`null` 保持系列颜色。 |
| `stroke_dash_array` | 字符串 |  | 折线系列和雷达图多边形的虚线样式，例如 `"4 2"`。 |
| `stack` | 字符串 |  | 堆叠分组名：名称相同（且 y 轴相同）的系列会堆叠。 |
| `smooth` | 布尔 |  | 覆盖图表级的 `series_smooth`。 |
| `fill` | 布尔 |  | 覆盖图表级的 `series_fill`。 |
| `symbol` | 对象 |  | 覆盖图表级的 `series_symbol`；`null` 表示不绘制标记。用于折线系列和雷达图多边形。 |
| `x_values` | x 值数组 |  | 该系列每个数据点的 x 值，用于采样位置与图表 `x_axis_values` 不同的系列。 |
| `band` | 对象 |  | 折线周围的填充区间带：每个数据点一个下界和一个上界。 |
| `step` | `"start"` / `"middle"` / `"end"` |  | 把折线绘制为阶梯线：两点之间保持水平，在当前点（`start`）、两点中间（`middle`）或下一个点（`end`）处变为下一个值。优先于 `smooth`。 |
| `error_bar` | 对象 |  | 误差线：每个数据点一个下界和一个上界，在柱或数据点上绘制为两端带短横的竖线（柱状图、折线图、散点图）。y 轴范围会自动包含上下界，提示中会显示区间。 |
| `ring` | 非负整数 | `0` | 饼图中该系列所属的环。同一环的系列共享一个圆，数值越小越靠内——即嵌套饼图。 |

#### `series_list[].mark_lines[]`

<!-- keys: base.series_list.mark_lines -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `category` | `"average"` / `"min"` / `"max"` / `"value"` |  | 标记线的位置：系列的平均值、最小值、最大值，或由 `value` 指定。 |
| `value` | 数字 |  | `category` 为 `value` 时标记线所在的数值。 |
| `color` | 颜色 |  | 标记线及其圆点、箭头的颜色。默认为系列颜色。 |
| `stroke_width` | 数字 | `1` | 标记线的宽度。 |
| `stroke_dash_array` | 字符串 | `"4,2"` | 标记线的虚线样式，写法同 SVG 的 `stroke-dasharray`；`""` 表示实线。 |

#### `series_list[].mark_points[]`

<!-- keys: base.series_list.mark_points -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `category` | `"min"` / `"max"` / `"index"` |  | 被标记的点：系列的最小值、最大值，或由 `index` 指定的点。 |
| `index` | 整数 |  | `category` 为 `"index"` 时指定是哪个点：它在系列 `data` 中的下标，从 0 开始。该位置没有值时不显示气泡。 |

气泡位于数据点上方，大小随其中的数值变化；气泡会伸出绘图区上方时，绘图区会相应下移。一天里的两个波峰，就是最大值再加一个指定的点：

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

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `from` | 数字 / `"average"` / `"min"` / `"max"` |  | 阴影带的一条边。 |
| `to` | 数字 / `"average"` / `"min"` / `"max"` |  | 阴影带的另一条边。 |
| `color` | 颜色 |  | 阴影带的颜色。默认为系列颜色。 |
| `opacity` | 数字 | `0.16` | 阴影带的不透明度，0 到 1。未设置时，如果 `color` 自带透明度（如 `"#ff000080"`）则沿用它。 |

#### `series_list[].symbol` 与 `series_symbol`

<!-- keys: base.series_list.symbol -->
<!-- keys: base.series_symbol = base.series_list.symbol -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `type` | `"circle"` / `"rect"` / `"square"` / `"triangle"` / `"diamond"` / `"none"` |  | 标记的形状（`square` 与 `rect` 相同）；`"none"` 表示不画标记，与 `null` 相同。 |
| `size` | 数字 |  | 标记的大小：半径，或边长的一半。 |
| `radius` | 数字 |  | 与 `size` 含义相同；两者都设置时以 `size` 为准。 |
| `color` | 颜色 |  | 标记的填充颜色；不设置时标记为空心。 |

#### `series_list[].band`

<!-- keys: base.series_list.band -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `lower` | 数字数组 |  | 每个点的下界；`null` 处区间带断开。 |
| `upper` | 数字数组 |  | 每个点的上界；`null` 处区间带断开。 |

#### `series_list[].error_bar`

<!-- keys: base.series_list.error_bar -->

与区间带同样的两个列表：上下界都给出的数据点才会画出误差线。

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `lower` | 数字数组 |  | 每个点误差线的下端；`null` 表示该点没有误差线。 |
| `upper` | 数字数组 |  | 每个点误差线的上端；`null` 表示该点没有误差线。 |
| `stroke_width` | 数字 | `1.5` | 误差线的宽度。 |

### `y_axis_configs[]`

<!-- keys: base.y_axis_configs -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `axis_font_size` | 数字 | `14` | 轴标签字号。 |
| `axis_font_color` | 颜色 | 主题 | 轴标签字体颜色。 |
| `axis_font_weight` | 字符串 |  | 轴标签字重，例如 `"bold"`。 |
| `axis_stroke_color` | 颜色 | `transparent` | 轴线颜色；默认透明。 |
| `axis_stroke_width` | 数字 | `1` | 轴线和刻度线的宽度。 |
| `axis_width` | 数字 |  | 轴占用的宽度；默认按标签所需宽度计算。 |
| `axis_split_number` | 0–1000 的整数 | `6` | 数值范围被分成的段数。 |
| `axis_name_gap` | 数字 | `8` | 轴线与标签之间的间距。 |
| `axis_formatter` | 字符串 |  | 轴标签的格式：`{c}` 数值、`{t}` 千位格式的数值，例如 `"{c} ms"`。 |
| `axis_margin` | 边距 |  | 轴四周的边距。 |
| `axis_min` | 数字 |  | 轴的固定下界；默认由数据推导。 |
| `axis_max` | 数字 |  | 轴的固定上界；默认由数据推导。 |
| `axis_scale` | 刻度类型 | `"linear"` | 轴的刻度类型：线性或对数。 |
| `axis_title` | 字符串 |  | 轴标题，沿轴方向显示。 |
| `axis_inverse` | 布尔 | `false` | 把轴上下颠倒：最小值在顶部，最大值在底部（用于排名，1 为最好的名次）。 |
| `axis_precision` | 0–20 的整数 |  | 轴标签的小数位数，保留末尾的零：`2` 写作 `72.20`。默认最多一位小数，并去掉末尾的零。不作用于 `{t}` 标签。 |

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

文字按它到图表各边的距离（像素）定位。给出 `left` 时从该处开始，给出 `right` 时在该处结束，两者都不给则水平居中；`top` 与 `bottom` 在垂直方向同理。文字最后绘制，位于其它内容之上——放在图表内容所在的位置时，会盖住那部分内容。需要独占空间的文字（例如坐标轴下方的一行数据来源），用 `reserve` 让图表为它让出位置。

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `text` | 字符串 |  | 文字内容，单行。没有内容的项会被忽略。 |
| `left` | 数字 |  | 文字起点到左边缘的距离。 |
| `top` | 数字 |  | 文字顶部到上边缘的距离。 |
| `right` | 数字 |  | 文字终点到右边缘的距离。与 `left` 同时给出时以 `left` 为准。 |
| `bottom` | 数字 |  | 文字底部到下边缘的距离。与 `top` 同时给出时以 `top` 为准。 |
| `font_size` | 数字 | `12` | 文字字号。 |
| `font_color` | 颜色 | 主题 | 文字颜色，默认与副标题相同。水印建议使用带透明度的颜色，例如 `"#00000020"`。 |
| `font_weight` | 字符串 |  | 文字字重，例如 `"bold"`。 |
| `rotate` | 数字 | `0` | 文字顺时针旋转的角度，绕其定位点旋转：起点、终点，居中时为中点。 |
| `reserve` | 布尔 | `false` | 在文字所贴的那条边为它预留空间，而不是把它叠在图表上：图表画在剩下的区域里，图表自己的 `margin` 在这个区域之内。给了 `top` 或 `bottom` 的文字占用横贯上方或下方的一条，高度到文字够到的位置为止（例如 `bottom` 加字号）；只给了 `left` 或 `right` 的文字占用那一侧的一条，宽度为文字宽度加边距。同一条边上有多条文字时，取伸入最深的那条。居中的文字不贴任何边，不预留空间。表格、日历图和组合图的尺寸由内容决定，它们会相应变大。 |

```json
{
  "texts": [
    { "text": "© 2026 ACME Inc.", "right": 10, "bottom": 6, "reserve": true },
    { "text": "机密", "font_size": 56, "font_color": "#00000018", "rotate": -25 }
  ]
}
```

### `animation`

<!-- keys: base.animation -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `duration` | 非负整数 | `1000` | 动画时长（毫秒）。 |
| `easing` | 字符串 | `"ease"` | CSS 缓动函数：`ease`、`linear`、`ease-in`、`ease-out`、`ease-in-out`。 |
| `delay` | 非负整数 | `80` | 相邻元素（柱、系列、扇区、层级）之间的延迟（毫秒）。 |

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

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `roughness` | 数字 | `1` | 手绘描边抖动与出头幅度倍率（`0` 关闭抖动）。 |
| `seed` | 非负整数 | `42` | 决定性随机数种子，保证每次渲染结果完全一致。 |
| `font_family` | 字符串 |  | 草图模式下可选覆盖图表文字的字体名称。 |

## Bar

`BarChart::from_json` — 竖直柱状图，`x_axis_data` 的每个类目一组柱。设置 `"category": "line"` 的系列绘制为折线；`stack` 相同的系列堆叠；`y_axis_index` 把系列绑定到右侧 y 轴。

<!-- keys: bar -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `radius` | 数字 |  | 柱的圆角半径。 |
| `series_label_position` | `"top"` / `"inside"` | `"top"` | 柱的数值标签位置：柱末端上方，或柱的中间（适合堆叠柱，开启 `stack_percent` 时默认使用）。 |
| `bar_style` | `"bar"` / `"lollipop"` / `"dumbbell"` | `"bar"` | 柱系列的绘制形态：`lollipop` 为细茎加圆头；`dumbbell` 将同一类目的各系列画成圆点并用线相连，且忽略 `stack`。两者均不执行生长动画。 |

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

`HorizontalBarChart::from_json` — 水平条形图：`x_axis_data` 的类目沿左侧排列，数值沿底部展开。

<!-- keys: horizontal_bar -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `series_label_position` | `"left"` / `"right"` / `"top"` / `"bottom"` / `"inside"` | `"right"` | 数值标签的位置；默认在条的右侧。 |
| `bar_style` | `"bar"` / `"lollipop"` / `"dumbbell"` | `"bar"` | 条形系列的绘制形态：`lollipop` 为细茎加圆头；`dumbbell` 将同一类目的各系列画成圆点并用线相连，且忽略 `stack`。两者均不执行生长动画。 |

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

`LineChart::from_json` — 折线图，x 轴为 `x_axis_data` 的类目，或在给出 `x_axis_values` 时为连续轴。平滑曲线、阶梯线、面积填充、标记、标记线和区间带均属于[通用参数](#通用参数)。配置端点系列标签（`end_label`）可直接将两点或多点折线绘制为坡度图（Slope Chart）。

<!-- keys: line -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `end_label` | `"none"` / `"end"` / `"start"` / `"both"` | `"none"` | 在折线端点旁绘制系列名称标签：仅右侧终点（`"end"`）、仅左侧起点（`"start"`）或两端均标注（`"both"`，适合坡度图）。 |
| `end_label_formatter` | 字符串 |  | 端点标签格式模板（如 `"{a} {c}%"`，支持 `{a}` 系列名、`{b}` 类目、`{c}` / `{t}` 数值）；默认输出 `"<系列名> <数值>"`。 |
| `end_label_avoid_overlap` | 布尔 | `true` | 自动分离同一侧过近或重叠的端点标签，并绘制轻微引线指回原端点。 |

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

`PieChart::from_json` — 饼图、环形图或南丁格尔玫瑰图。每个系列是一个扇区，数值为其 `data` 之和。`ring` 不同的系列构成嵌套饼图：每个环在自己的扇区之间分配角度，各环平分 `inner_radius` 与 `radius` 之间的空间，内环扇区的名称写在扇区上。

<!-- keys: pie -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `radius` | 数字 | `150` | 饼图外半径（像素）。 |
| `inner_radius` | 数字 | `40` | 内半径；大于 `0` 时为环形图。 |
| `rose_type` | 布尔 | `true` | 绘制南丁格尔玫瑰图：各扇区角度相同，半径随数值变化。`false` 为普通饼图。 |
| `border_radius` | 数字 |  | 扇区的圆角半径。 |
| `start_angle` | 数字 | `0` | 第一个扇区的起始角度，从 12 点方向顺时针计（度）。 |
| `end_angle` | 数字 |  | 最后一个扇区的终止角度：各扇区平分两个角度之间的圆弧（`-90` 到 `90` 是上半圆，即半环形图）。默认为 `start_angle` 之后一整圈。 |
| `series_label_position` | `"inside"` / `"outside"` | `"outside"` | 标签位置：扇区内部，或带引导线的外部（默认）。 |
| `min_show_label_angle` | 数字 | `0` | 角度小于该值的扇区不显示标签。 |
| `ring_gap` | 数字 | `6` | 嵌套饼图（设置了 `ring` 的系列）相邻两环之间的间隙，单位为像素。 |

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

`RadarChart::from_json` — 每个系列是覆盖在各 `indicators` 上的一个多边形，每个指标对应一个值。多边形默认填充，`series_fill` 为 `false` 时不填充；单个系列可以用自己的 `fill` 覆盖。`"shape": "circle"` 把环画成圆。两种形状的辐条都是直线。

<!-- keys: radar -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `indicators` | 对象数组 |  | 雷达图的各个指标轴；每个系列在每个指标上有一个值。 |
| `split_number` | 0–1000 的整数 | `5` | 网状图的圈数；`0` 表示 5。 |
| `shape` | `"polygon"` / `"circle"` | `"polygon"` | `polygon` 画折线网。`circle` 画同心圆。两种形状的辐条都是直线。 |

### `indicators[]`

<!-- keys: radar.indicators -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `name` | 字符串 |  | 指标名称。 |
| `min` | 数字 | `0` | 该轴圆心对应的数值。更小的值画在圆心。 |
| `max` | 数字 |  | 外圈对应的数值。数据中的最大值更大时取数据最大值。 |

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

`ScatterChart::from_json` — 两条数值轴上的散点。系列的 `data` 是扁平的 `x, y` 数对列表（开启 `bubble` 时为 `x, y, size` 三元组）。`x_boundary_gap` 不生效：点始终按刻度定位。

<!-- keys: scatter -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `series_symbol_sizes` | 数字数组 |  | 各系列标记的半径。 |
| `bubble` | 布尔 | `false` | 气泡图：系列数据为 `[x, y, size]` 三元组，标记面积随 size 变化。 |
| `bubble_min_size` | 数字 | `4` | 最小气泡的半径。 |
| `bubble_max_size` | 数字 | `30` | 最大气泡的半径。 |
| `series_symbols` | （字符串 / 对象）数组 |  | 各系列的标记：用字符串写出形状（`"circle"`、`"triangle"`、`"rect"`、`"diamond"`），或写成带 `type` 和填充色 `color` 的对象。大小由 `series_symbol_sizes` 决定。默认各系列依次使用这四种形状，颜色为系列颜色。 |
| `x_axis_config` | 对象 |  | x 轴配置（散点图的 x 轴是数值轴）。默认与 `y_axis_configs` 的第一项相同。 |
| `regression` | `"linear"` / `"exponential"` / `"logarithmic"` / `"polynomial"` |  | 为每个系列绘制最贴合其数据点的该类型曲线（最小二乘拟合），颜色与系列相同。指数曲线只拟合 y 大于 0 的点，对数曲线只拟合 x 大于 0 的点。 |
| `regression_order` | 0–1000 的整数 | `2` | `polynomial` 回归的阶数，1 到 6。 |
| `regression_label_show` | 布尔 | `false` | 在每条拟合曲线的末端写出公式，例如 `y = 1.5x + 2`。 |
| `marginal` | 对象 |  | 这张散点图自身数据的直方图：x 的分布画在图的上方，y 的分布画在图的右侧。分箱铺满坐标轴，所以一根柱正好盖住它统计的那些点。`{}` 即开启。 |
| `contour` | 对象 |  | 点的密度等高线，只画线、不填色。每个系列用高斯核估计密度，线画在点的下面，颜色与系列相同。`{}` 即开启。 |

### `marginal`

<!-- keys: scatter.marginal -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `size` | 数字 | `64` | 上方直方图的高度，也是右侧直方图的宽度，单位像素。绘图区至少保留 40 像素；图太小放不下时两张都不画。 |
| `bin_count` | 0–1000 的整数 | `0` | 每条轴上的分箱数。`0` 按点数推算。最多 40 个。 |
| `bar_gap` | 数字 | `1` | 相邻柱之间的间隔，单位像素。 |

### `contour`

<!-- keys: scatter.contour -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `levels` | 0–1000 的整数 | `4` | 等高线的条数，落在最高密度的 `k / (levels + 1)` 处。`4` 就是 20%、40%、60%、80%。`0` 同样是这四条。最多 8 条。 |
| `grid_size` | 0–1000 的整数 | `64` | 估计密度的网格在每条轴上的格数。`0` 即 64。限制在 16 到 128。 |

### `x_axis_config`

<!-- keys: scatter.x_axis_config = base.y_axis_configs -->

与 [`y_axis_configs[]`](#y_axis_configs) 的键相同。其中决定数值的键会生效——`axis_min`、`axis_max`、`axis_split_number`、`axis_formatter`；x 轴的字体、颜色和线宽仍由 `x_axis_*` 参数设置。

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

`CandlestickChart::from_json` — 每个类目一根蜡烛。系列的 `data` 是扁平列表，每个类目四个值：开盘、收盘、最低、最高。

<!-- keys: candlestick -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `candlestick_up_color` | 颜色 | `#EC0000` | 收盘价高于开盘价的蜡烛的填充色。 |
| `candlestick_up_border_color` | 颜色 | `#8A0000` | 上述蜡烛的边框色。 |
| `candlestick_down_color` | 颜色 | `#00DA3C` | 收盘价低于开盘价的蜡烛的填充色。 |
| `candlestick_down_border_color` | 颜色 | `#008F28` | 上述蜡烛的边框色。 |
| `candlestick_style` | `"candle"` / `"ohlc"` | `"candle"` | 绘制蜡烛，或 OHLC 线：一条从最低价到最高价的竖线，左侧短横表示开盘价，右侧短横表示收盘价。 |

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

`TableChart::from_json` — 表格。它不使用通用参数：下面列出的就是它接受的全部键。

<!-- keys: table -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `theme` | 字符串 | `"light"` | 主题名称：`light`、`dark`、`ant`、`vintage`、`shine`、`walden`、`westeros`、`chalk`、`grafana`、`shadcn`，或通过 `add_theme` 注册的主题。未知名称会报错。 |
| `width` | 正数 | `600` | 图表宽度（像素）。 |
| `height` | 正数 |  | 不生效：表格高度由各行高度决定。 |
| `x` | 数字 | `0` | 图表在 SVG 中的水平偏移。 |
| `y` | 数字 | `0` | 图表在 SVG 中的垂直偏移。 |
| `font_family` | 字符串 | `"Roboto"` | 所有文字使用的字体。未注册的字体名不会报错：仍会写入 SVG，但文字宽度测量会静默回退到 `"Roboto"`（见使用指南的[字体](./guide-zh.md#字体)一节）。 |
| `background_color` | 颜色 | 主题 | 标题区域的背景色；表头和表体各行分别使用 `header_background_color` 与 `body_background_colors`。 |
| `title_text` | 字符串 |  | 标题文字；为空时不绘制标题。 |
| `title_font_size` | 数字 | `18` | 标题字号。 |
| `title_font_color` | 颜色 | 主题 | 标题字体颜色。 |
| `title_font_weight` | 字符串 | `"bold"` | 标题字重，例如 `"bold"`。 |
| `title_margin` | 边距 |  | 标题四周的边距。 |
| `title_align` | `"left"` / `"center"` / `"right"` | `"center"` | 标题的水平对齐方式。 |
| `title_height` | 数字 | `45` | 标题行占用的高度。 |
| `sub_title_text` | 字符串 |  | 副标题文字，显示在标题下方。 |
| `sub_title_font_size` | 数字 | `14` | 副标题字号。 |
| `sub_title_font_color` | 颜色 | 主题 | 副标题字体颜色。 |
| `sub_title_font_weight` | 字符串 |  | 副标题字重，例如 `"bold"`。 |
| `sub_title_margin` | 边距 |  | 副标题四周的边距。 |
| `sub_title_align` | `"left"` / `"center"` / `"right"` | `"center"` | 副标题的水平对齐方式。 |
| `sub_title_height` | 数字 | `20` | 副标题行占用的高度。 |
| `data` | （字符串 / 数字 / 布尔 / null / 数字数组）二维数组 |  | 表格内容，每行是一个单元格数组；第一行为表头。单元格可以是字符串、数字、布尔（原样显示）或 `null`（空单元格）；数字数组表示迷你图，代替文字绘制在单元格里：一条反映这组数值走势的小折线，最小值在单元格底部、最大值在顶部，最后一个值上有圆点。数组里的 `null` 会让折线断开。 |
| `spans` | 数字数组 |  | 各列宽度：小于 1 的值表示占表格宽度的比例，更大的值表示像素；其余列平分剩余宽度。 |
| `text_aligns` | 字符串数组 |  | 各列文字的对齐方式：`"left"`、`"center"` 或 `"right"`。 |
| `sparkline_type` | `"line"` / `"bar"` | `"line"` | 迷你图的样式：折线，或每个值一根从 0 开始的柱子。 |
| `sparkline_color` | 颜色 |  | 迷你图的颜色；默认取主题调色板的第一个颜色。 |
| `border_color` | 颜色 | 主题 | 行间分隔线的颜色。 |
| `border_width` | 数字 | `1` | 行间分隔线及外边框的宽度。 |
| `header_row_padding` | 边距 | `{"left": 10, "top": 8, "right": 10, "bottom": 8}` | 表头行的内边距。 |
| `header_row_height` | 数字 | `30` | 表头行的最小高度。 |
| `header_font_size` | 数字 | `14` | 表头字号。 |
| `header_font_color` | 颜色 | 主题 | 表头字体颜色。 |
| `header_font_weight` | 字符串 |  | 表头字重，例如 `"bold"`。 |
| `header_background_color` | 颜色 | 主题 | 表头背景色。 |
| `body_row_padding` | 边距 | `{"left": 10, "top": 5, "right": 10, "bottom": 5}` | 表体各行的内边距。 |
| `body_row_height` | 数字 | `30` | 表体各行的最小高度。 |
| `body_font_size` | 数字 | `14` | 表体字号。 |
| `body_font_color` | 颜色 | 主题 | 表体字体颜色。 |
| `body_font_weight` | 字符串 |  | 表体字重，例如 `"bold"`。 |
| `body_background_colors` | 颜色数组 | 主题 | 表体各行的背景色，依次循环使用。 |
| `outlined` | 布尔 | `false` | 绘制表格外边框。 |
| `cell_styles` | 对象数组 |  | 单个单元格的样式。 |
| `texts` | 对象数组 |  | 叠加在表格上的文字：版权声明、水印等。见 [`texts[]`](#texts)。 |
| `compact` | 布尔 | `false` | 输出精简的 SVG：画面相同，体积通常小 20–30%。 |
| `sketch` | 布尔 / 对象 | `false` | 以手绘草图风格绘制表格（`true` 使用默认值，或传入 `roughness`、`seed`、`font_family` 配置）。见 [`sketch`](#sketch)。 |

### `cell_styles[]`

<!-- keys: table.cell_styles -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `indexes` | [整数, 整数] |  | 单元格位置 `[行, 列]`，从 0 开始计数，表头为第 0 行。 |
| `font_color` | 颜色 |  | 单元格字体颜色。 |
| `font_weight` | 字符串 |  | 单元格字重。 |
| `background_color` | 颜色 |  | 单元格背景色。 |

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

`HeatmapChart::from_json` — 由 `x_axis_data` 与 `y_axis_data` 的类目构成的网格，按数值着色。数据写在 `series` 中，而不是 `series_list`。

<!-- keys: heatmap -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `y_axis_data` | 字符串数组 |  | y 轴标签：自下而上的类目。 |
| `series` | 对象 |  | 单元格数据及数值到颜色的映射。 |

### `series`

<!-- keys: heatmap.series -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `min` | 数字 | `0` | 对应 `min_color` 的数值。 |
| `max` | 数字 | `0` | 对应 `max_color` 的数值；`0` 表示取数据中的最大值。 |
| `min_color` | 颜色 | `#F0D99C` | 最小值的颜色。 |
| `max_color` | 颜色 | `#BF444C` | 最大值的颜色。 |
| `min_font_color` | 颜色 | `#464646` | 低数值单元格上标签的字体颜色；使用 `colors`、`steps` 或 `thresholds` 时用于浅色单元格。 |
| `max_font_color` | 颜色 | `#EEEEEE` | 高数值单元格上标签的字体颜色；使用 `colors`、`steps` 或 `thresholds` 时用于深色单元格。 |
| `colors` | 颜色数组 |  | 色阶的颜色，从最小值到最大值。给出两个或更多时取代 `min_color` 和 `max_color`，色阶依次经过所有颜色。 |
| `steps` | 0–1000 的整数 | `0` | 把数值分成这么多个等宽的分段，每段一种颜色，而不是连续渐变；`0` 和 `1` 表示保持连续。`colors` 的数量与分段数相同时，每段正好对应其中一种颜色。 |
| `thresholds` | 数字数组 |  | 各分段的分界值；取代 `steps`。小于第一个分界值的数值属于第一段。 |
| `symbol` | `"rect"` / `"circle"` | `"rect"` | 填充整个单元格（`rect`），或在每个有数值的单元格内画一个面积随数值变化的圆（`circle`），即打卡图。同一行的圆排列在一条线上，不显示数值标签。 |
| `data` | [整数, 数字][] |  | 单元格数据 `[index, value]`，其中 `index` = y 序号 × x 类目数 + x 序号。 |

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

`FunnelChart::from_json` — 流程的各个阶段，自上而下排列。每个系列是一个阶段，数值为其 `data` 之和。

<!-- keys: funnel -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `funnel_gap` | 数字 | `2` | 各阶段之间的间距（像素）。 |
| `min_width` | 数字 | `20` | 最窄阶段的宽度（像素）。 |
| `sort_ascending` | 布尔 | `false` | 最小值排在顶部（默认最大值在顶部）。 |
| `series_label_position` | `"inside"` / `"left"` / `"right"` | `"right"` | 标签位置：阶段内部、左侧或右侧。 |
| `funnel_align` | `"left"` / `"center"` / `"right"` | `"center"` | 各阶段的水平对齐方式。 |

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

`WaterfallChart::from_json` — 每根柱从上一根柱结束的位置开始。数值写在 `data` 中（`x_axis_data` 的每个类目一项），而不是 `series_list`。

<!-- keys: waterfall -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `label_show` | 布尔 | `true` | 在每根柱上显示数值标签。 |
| `connector_line_show` | 布尔 | `true` | 在相邻柱之间绘制虚线连接。 |
| `connector_line_dash_array` | 字符串 | `"4,4"` | 连接线的虚线样式，写法同 SVG 的 `stroke-dasharray`；`""` 表示实线。 |
| `bar_width_ratio` | 数字 | `0.6` | 柱宽占类目宽度的比例，0 到 1。 |
| `increase_color` | 颜色 | 主题 | 增加项的柱颜色。 |
| `decrease_color` | 颜色 | `#EE6666` | 减少项的柱颜色。 |
| `total_color` | 颜色 | 主题 | 合计项的柱颜色。 |
| `data` | （数字 / [数字, 布尔]）数组 |  | 每个类目一项：数字（变化量），或 `[value, is_total]`；合计项显示到此为止的累计值。 |

<!-- example: waterfall -->

```json
{
  "x_axis_data": ["Revenue", "Cost", "Tax", "Profit"],
  "data": [[900, false], [-345, false], [-108, false], [0, true]]
}
```

## Calendar

`CalendarChart::from_json` — 把一年（或任意日期范围）画成按数值着色的日期方格。图表大小由方格决定：`width` 和 `height` 不生效，请改用 `cell_size` 与 `cell_gap`。

<!-- keys: calendar -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `start_date` | 字符串 |  | 显示的第一天，格式 `"YYYY-MM-DD"`。默认为当年 1 月 1 日。 |
| `end_date` | 字符串 |  | 显示的最后一天，格式 `"YYYY-MM-DD"`。默认为当年 12 月 31 日。 |
| `min` | 数字 | `0` | 对应 `min_color` 的数值；`0` 表示取数据中的最小值。 |
| `max` | 数字 | `0` | 对应 `max_color` 的数值；`0` 表示取数据中的最大值。 |
| `min_color` | 颜色 | `#EBEDF0` | 数值最小的日期的颜色。 |
| `max_color` | 颜色 | `#216E39` | 数值最大的日期的颜色。 |
| `colors` | 颜色数组 |  | 色阶的颜色，从最小值到最大值。给出两个或更多时取代 `min_color` 和 `max_color`，色阶依次经过所有颜色。 |
| `steps` | 0–1000 的整数 | `0` | 把数值分成这么多个等宽的分段，每段一种颜色，而不是连续渐变；`0` 和 `1` 表示保持连续。`colors` 的数量与分段数相同时，每段正好对应其中一种颜色。 |
| `thresholds` | 数字数组 |  | 各分段的分界值；取代 `steps`。小于第一个分界值的数值属于第一段。 |
| `empty_color` | 颜色 | 主题 | 没有数据的日期的颜色。 |
| `cell_size` | 数字 | `13` | 每个日期方格的边长（像素）。 |
| `cell_gap` | 数字 | `3` | 方格之间的间距（像素）。 |
| `month_label_height` | 数字 | `20` | 网格上方月份名称行的高度。 |
| `week_label_width` | 数字 | `30` | 网格左侧星期名称列的宽度。 |
| `show_dow_labels` | 0–6 整数数组 | `[1, 3, 5]` | 显示名称的星期，以 0（周日）到 6（周六）的数字表示。 |
| `data` | [日期, 数字][] |  | 数据：每天一项 `["YYYY-MM-DD", value]`。 |

<!-- example: calendar -->

```json
{
  "start_date": "2024-01-01",
  "end_date": "2024-03-31",
  "data": [["2024-01-05", 3], ["2024-02-10", 7], ["2024-03-21", 5]]
}
```

## Gauge

`GaugeChart::from_json` — 仪表盘。每个系列是刻度上的一个值（取其 `data` 的第一项）：各画一根指针，开启 `multi_ring` 时各画一个进度环。

<!-- keys: gauge -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `min` | 数字 | `0` | 刻度起点的数值。 |
| `max` | 数字 | `100` | 刻度终点的数值。 |
| `start_angle` | 数字 | `225` | 刻度的起始角度，从 12 点方向顺时针计（度）。`0` 表示使用默认值：要从 12 点方向开始请写 `360`。 |
| `sweep_angle` | 数字 | `270` | 刻度跨越的角度（顺时针，度）。 |
| `radius` | 数字 | `0` | 外半径（像素）；`0` 表示自适应绘图区。 |
| `arc_width` | 数字 | `15` | 弧的厚度（像素）。 |
| `background_arc_color` | 颜色 | `#E6E6E6` | 弧上未填充部分的颜色。 |
| `show_pointer` | 布尔 | `true` | 是否绘制指针。 |
| `pointer_color` | 颜色 |  | 指针颜色；默认使用第一个系列的颜色。 |
| `show_axis_label` | 布尔 | `true` | 是否在弧的两端显示最小值和最大值。 |
| `split_number` | 0–1000 的整数 | `5` | 主刻度之间的分段数。 |
| `value_formatter` | 字符串 | `"{c}"` | 中心数值的格式：`{c}` 代表数值。 |
| `value_precision` | 0–20 的整数 |  | 仪表盘上数值的小数位数（中心数值、数值列表以及最小值 / 最大值标签），保留末尾的零：`2` 写作 `94.30`。默认最多一位小数，并去掉末尾的零。 |
| `thresholds` | 数字数组 |  | 刻度各分段的分界值。设置后弧上显示各个分段（每段一种颜色）而不是进度，指针使用它所指分段的颜色。 |
| `colors` | 颜色数组 |  | 各分段的颜色，从低到高。默认使用系列颜色。 |
| `multi_ring` | 布尔 | `false` | 每个系列画成一个独立的进度环，由外向内排列，数值列在中间，而不是同一表盘上的多根指针。 |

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

`BulletChart::from_json` — 子弹图：每个指标一行，横条是实际值，横穿它的短线是目标值，背后的色带表示差、中、良等区间，每行有自己的刻度。一个仪表盘的位置可以放下好几个指标。不使用 `series_list`。

<!-- keys: bullet -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `bullets` | 对象数组 |  | 各个指标，每个一行，自上而下。见 [`bullets[]`](#bullets)。 |
| `range_colors` | 颜色数组 |  | 各色带的颜色，从第一段起。不设置时取文字颜色的深浅变化，第一段最深。越小越好的指标（如等待时间）通常要把颜色反过来设置。 |
| `target_color` | 颜色 |  | 目标线的颜色；默认与标题颜色相同。 |
| `label_show` | 布尔 | `false` | 在每行右侧写出数值，格式取 `series_label_formatter`：`{c}` 为数值，`{b}` 为名称。 |

名称使用 x 轴的字体；每行下方的刻度使用 `y_axis_configs` 第一项的字体、颜色和格式（`axis_formatter`），与条形图的数值轴一致；`x_axis_hidden` 可以隐藏刻度。刻度值由图表自动取整，不使用 `axis_split_number`。开启 `tooltip_show` 后，悬停在横条上会显示名称和数值。

### `bullets[]`

<!-- keys: bullet.bullets -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `name` | 字符串 |  | 指标名称，写在该行左侧；宽于图表三分之一时以省略号截断。 |
| `value` | 数字 |  | 实际值，画成从 0 开始的横条（0 不在刻度范围内时从刻度起点开始）。不设置时该行没有横条。 |
| `target` | 数字 |  | 目标值，画成横穿横条的短线。 |
| `ranges` | 数字数组 |  | 各色带的终点：第一段从刻度起点到第一个值，下一段从那里到第二个值，依此类推。不设置时整行只有一段色带。 |
| `min` | 数字 |  | 刻度起点。默认为 0；有负值时取其下方的整数值。 |
| `max` | 数字 |  | 刻度终点。默认取实际值、目标值和各区间终点中的最大值，向上取整。 |
| `color` | 颜色 |  | 横条颜色；默认取调色板的第一个颜色。 |

<!-- example: bullet -->

```json
{
  "label_show": true,
  "bullets": [
    {"name": "按时办结率 (%)", "value": 92, "target": 95, "ranges": [80, 90, 100], "max": 100},
    {"name": "平均等待 (分钟)", "value": 12, "target": 10, "ranges": [10, 20, 30]}
  ]
}
```

## Stat

`StatChart::from_json` — KPI 指标卡，以网格卡片展示关键数值、环比/同比涨跌徽章与可选迷你走势图，不使用 `series_list`。省略 `height` 时，图表会根据行数自动计算高度（`natural_height`）。

<!-- keys: stat -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `items` | 对象数组 |  | 指标卡列表，按从左到右、从上到下的顺序排布。见 [`items[]`](#items)。 |
| `columns` | ≥ 0 的整数 | `0` | 网格列数；`0` 表示将所有卡片排在同一行。 |
| `gap` | 数字 | `12` | 卡片之间的间距（像素）。 |
| `card_height` | 数字 | `104` | 自动计算图表高度时每张卡片的目标高度（像素）。 |
| `value_formatter` | 字符串 | `"{t}"` | 数值显示格式，支持 `{c}`（原始值）与 `{t}`（千分位分组）占位符。 |
| `delta_formatter` | 字符串 | `"{c}%"` | 涨跌幅绝对值 `|delta|` 的格式，方向由三角形符号表示。 |
| `up_color` | 颜色 | `#3BA272` | 正向变化的颜色；若习惯「涨红跌绿」，可与 `down_color` 对调。 |
| `down_color` | 颜色 | `#EE6666` | 负向变化的颜色。 |
| `card_background_color` | 颜色 | 主题 | 卡片背景色；默认取图表或主题的 `background_color`。 |
| `card_border_color` | 颜色 | 主题 | 卡片边框颜色；默认取主题的 `table_border_color`。 |
| `card_radius` | 数字 | `6` | 卡片圆角半径（像素）。 |
| `value_font_size` | 数字 | `28` | 主数值文字的字号（像素）。 |
| `label_font_size` | 数字 | `14` | 卡片标题与涨跌说明文字的字号（像素）。 |
| `sparkline_type` | `"line"` / `"bar"` | `"line"` | 卡片右下角可选迷你走势图的样式。 |

### `items[]`

<!-- keys: stat.items -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `label` | 字符串 |  | 卡片左上角显示的指标标题。 |
| `value` | 数字 |  | 指标数值；缺失或为 `null` 时显示 `"-"`。 |
| `value_text` | 字符串 |  | 自定义显示文本，设置后替代 `value` 的格式化结果。 |
| `unit` | 字符串 |  | 附加在格式化数值后的单位（例如 `"ms"` 或 `"%"`）。 |
| `delta` | 数字 |  | 同比/环比变化值（`> 0` 上升，`< 0` 下降，`0` 持平）。 |
| `delta_label` | 字符串 |  | 跟在涨跌幅数值后的说明文字（例如 `"vs yesterday"`）。 |
| `sparkline` | 数字数组 |  | 可选迷你走势数据，绘制在卡片右下角。 |
| `color` | 颜色 |  | 覆盖该卡片主数值与迷你走势图的颜色。 |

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

`TimelineChart::from_json` — 水平时间轴，将各时间节点从左到右排列在轴线上，支持相邻阶段共享分段色带，并在每个节点下方纵向堆叠事件卡片，不使用 `series_list`。省略 `height` 时，图表会根据换行后的事件高度自动调整画布高度（`natural_height`）。

<!-- keys: timeline -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `periods` | 对象数组 |  | 按从左到右顺序排布的时间节点列表。见 [`periods[]`](#periods)。 |
| `period_gap` | 数字 | `12` | 相邻时间列之间的水平间距（像素）。 |
| `event_gap` | 数字 | `8` | 纵向堆叠事件卡片之间的间距（像素）。 |
| `period_height` | 数字 | `36` | 时间节点标题框的高度（像素）。 |
| `period_font_size` | 数字 | `14` | 分段标题与时间节点标题的字号（像素）。 |
| `event_font_size` | 数字 | `12` | 事件卡片正文文字的字号（像素）。 |
| `event_max_lines` | ≥ 0 的整数 | `3` | 单张事件卡片的最大折行行数，超出后以省略号截断。 |
| `line_color` | 颜色 | 主题 | 水平时间轴主线的颜色；默认取 `x_axis_stroke_color`。 |

### `periods[]`

<!-- keys: timeline.periods -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `label` | 字符串 |  | 节点框中显示的时间标签（例如 `"2024 Q1"`）。 |
| `events` | 字符串数组 |  | 该时间点下方从上到下排列的事件说明。 |
| `section` | 字符串 |  | 可选分段名称；相邻且同名的节点共享上方分段色带与调色板颜色。 |
| `color` | 颜色 |  | 覆盖该节点框、圆点与事件卡片的颜色。 |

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

`TreemapChart::from_json` — 面积与数值成比例的矩形。每个系列是一个矩形（数值取其 `data` 的第一项）；`series_data` 可提供嵌套数据。

<!-- keys: treemap -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `item_gap` | 数字 | `2` | 相邻单元格之间的间距（像素）。 |
| `series_data` | 对象数组 |  | 嵌套数据；设置后代替 `series_list`，每个分支按其子节点再细分。 |

### `series_data[]`

<!-- keys: treemap.series_data -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `name` | 字符串 |  | 节点名称，作为标签显示。 |
| `value` | 数字 |  | 叶子节点的数值；有子节点的节点取子节点之和。 |
| `color` | 颜色 |  | 节点颜色；默认取自调色板。 |
| `children` | 对象数组 |  | 子节点，每个子节点使用相同的键。 |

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

`BoxPlotChart::from_json` — `x_axis_data` 的每个类目、每个系列绘制箱体或镜像核密度小提琴轮廓。可通过 `box_series` 传五数概括、`violin_series` 传原始样本数组，或通过 `box_style: "violin"` 将 `box_series` 渲染为小提琴图。

<!-- keys: box_plot -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `box_series` | 对象数组 |  | 箱线系列；代替 `series_list`。 |
| `violin_series` | 对象数组 |  | 原始样本系列，为每个类目绘制镜像一维核密度小提琴轮廓。 |
| `box_style` | `"box"` / `"violin"` | `"box"` | `box_series` 的渲染方式：传统箱线图（`"box"`）或由五数拟合的小提琴图（`"violin"`）。 |
| `inner_box_show` | 布尔 | `true` | 是否在小提琴内部叠加须线、IQR 矩形框与中位数圆点。 |
| `bandwidth` | 正数 |  | 固定的一维高斯核密度带宽（坐标轴单位；对数轴为对数指数单位）；省略时使用 Silverman 经验法则。 |

### `box_series[]`

<!-- keys: box_plot.box_series -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `name` | 字符串 |  | 系列名称，显示在图例中。 |
| `index` | 非负整数 |  | 在调色板中的位置；默认取系列的序号。 |
| `data` | [数字, 数字, 数字, 数字, 数字][] |  | 每个类目一个箱体：`[min, q1, median, q3, max]`。 |

### `violin_series[]`

<!-- keys: box_plot.violin_series -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `name` | 字符串 |  | 系列名称，显示在图例中。 |
| `index` | 非负整数 |  | 在调色板中的位置；默认取系列的序号。 |
| `data` | number[][] |  | 每个类目一组原始观测值（`null` 会被跳过）。 |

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

`SunburstChart::from_json` — 用圆环表示层级：每一层是一个圆环，每个节点是一段长度与数值成比例的弧。

<!-- keys: sunburst -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `series_data` | 对象数组 |  | 层级结构的根节点；多个根节点共享整个圆。 |
| `radius` | 数字 | `0` | 外半径（像素）；`0` 表示自适应绘图区。 |
| `inner_radius` | 数字 | `0` | 中心空洞的半径。 |
| `start_angle` | 数字 | `0` | 第一个根节点的起始角度，从 12 点方向顺时针计（度）。 |
| `level_thickness` | 数字数组 |  | 各层圆环的相对厚度，由内向外；未指定的层按 `1` 计。 |

### `series_data[]`

<!-- keys: sunburst.series_data -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `name` | 字符串 |  | 节点名称，作为标签显示。弧长放得下时标签沿弧线方向书写；弧长不够时改为沿半径方向（朝向圆心）书写，前提是圆环足够厚、节点的宽度不小于一行字高；两种方式都放不下时不显示。 |
| `value` | 数字 |  | 叶子节点的数值；有子节点的节点取子节点之和。 |
| `color` | 颜色 |  | 节点颜色；默认取自调色板。 |
| `children` | 对象数组 |  | 子节点，每个子节点使用相同的键。 |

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

`SankeyChart::from_json` — 从左到右的有向流量：节点按列排布，连接是宽度与数值成比例的流量带。

<!-- keys: sankey -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `nodes` | 对象数组 |  | 节点。可省略：节点会根据 `links` 中出现的名称按首次出现顺序生成；列出后可固定顺序或颜色。 |
| `links` | 对象数组 |  | 节点之间的有向流量。 |
| `node_width` | 数字 | `16` | 节点矩形的宽度（像素）。 |
| `node_gap` | 数字 | `8` | 同一列中节点之间的垂直间距（像素）。 |
| `link_opacity` | 数字 | `0.45` | 流量带的不透明度，0 到 1。 |
| `node_align` | `"left"` / `"right"` / `"justify"` | `"left"` | 节点所在的列：尽量靠左（`left`，默认）、尽量靠右（`right`），或在靠左的基础上把终点节点放到最后一列（`justify`）。 |
| `link_gradient` | 布尔 | `false` | 流量带使用从源节点颜色到目标节点颜色的渐变，而不是源节点颜色。 |
| `orient` | `"horizontal"` / `"vertical"` | `"horizontal"` | 流向：从左到右，或从上到下（节点的列变为行）。 |

### `nodes[]`

<!-- keys: sankey.nodes -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `name` | 字符串 |  | 节点名称，作为标签显示；连接通过它引用节点。 |
| `color` | 颜色 |  | 节点颜色；默认按位置取调色板颜色。 |

### `links[]`

<!-- keys: sankey.links -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `source` | 字符串 |  | 连接起点的节点名称。 |
| `target` | 字符串 |  | 连接终点的节点名称。 |
| `value` | 数字 |  | 流量大小；数值不为正的连接会被忽略。 |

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

`TreeChart::from_json` — 用连线连接节点来表示层级。

<!-- keys: tree -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `series_data` | 对象数组 |  | 层级结构的根节点；多个根节点并排布局。 |
| `orient` | `"LR"` / `"RL"` / `"TB"` / `"BT"` | `"LR"` | 根节点的位置和树的生长方向：根在左侧（`LR`）、右侧（`RL`）、顶部（`TB`）或底部（`BT`）。 |
| `symbol_size` | 数字 | `6` | 节点圆的半径（像素）。 |
| `layout` | `"orthogonal"` / `"radial"` | `"orthogonal"` | `orthogonal` 按 `orient` 把各层并排布局；`radial` 把根节点放在中心，每一层排在围绕它的一个圆上。径向布局的名称沿辐条方向书写，画布较小时放不下全部名称：名称在会压到节点、其它名称或超出图表之前截断并加省略号，连两个字符都放不下时不显示。叶子节点的名称优先，上层节点的名称为其让位。开启 `tooltip_show` 后，每个节点的完整名称都在它的悬停提示里。 |
| `edge_shape` | `"curve"` / `"polyline"` | `"curve"` | 连线的形状：曲线，或直角折线（径向布局下为直线）。 |

### `series_data[]`

<!-- keys: tree.series_data -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `name` | 字符串 |  | 节点名称，作为标签显示。 |
| `value` | 数字 |  | 节点的数值，显示在提示中；有子节点的节点取子节点之和。 |
| `color` | 颜色 |  | 节点颜色；默认取自调色板。 |
| `children` | 对象数组 |  | 子节点，每个子节点使用相同的键。 |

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

`GraphChart::from_json` — 关系网络：节点之间可以任意连接。

<!-- keys: graph -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `nodes` | 对象数组 |  | 节点。可省略：节点会根据 `links` 中出现的名称按首次出现顺序生成。 |
| `links` | 对象数组 |  | 节点之间的边。 |
| `symbol_size` | 数字 | `10` | 节点圆的基础半径（像素）；设置了 `value` 的节点在此基础上缩放。 |
| `layout` | `"force"` / `"circular"` | `"force"` | 节点布局：力导向（`force`，默认）或均匀分布在圆周上（`circular`）。 |
| `categories` | 字符串数组 |  | 节点分类的名称（节点通过 `category` 引用）；设置后作为图例显示。 |

### `nodes[]`

<!-- keys: graph.nodes -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `name` | 字符串 |  | 节点名称，作为标签显示；连接通过它引用节点。 |
| `value` | 数字 |  | 节点的重要程度：数值越大圆越大。 |
| `color` | 颜色 |  | 节点颜色；默认取其分类（或其位置）对应的调色板颜色。 |
| `category` | 非负整数 |  | `categories` 中的序号；同一分类的节点颜色相同。 |

### `links[]`

<!-- keys: graph.links -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `source` | 字符串 |  | 连接起点的节点名称。 |
| `target` | 字符串 |  | 连接终点的节点名称。 |
| `value` | 数字 |  | 边的权重：数值越大线越粗。 |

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

`ParallelChart::from_json` — 平行坐标图：`x_axis_data` 是各个维度的名称（每个维度一条竖轴），每个系列是一条记录，在每个维度上有一个值。它没有专属参数；可通过 `y_axis_configs` 按下标为指定维度配置范围与格式（`axis_min`、`axis_max`、`axis_formatter`），未配置的维度按数据自动缩放。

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

`ThemeRiverChart::from_json` — 主题河流图：每个系列是沿 `x_axis_data` 类目延伸的一条流带，厚度对应数值。

<!-- keys: theme_river -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `stream_opacity` | 数字 | `0.85` | 各条流带的不透明度，0 到 1。 |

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

`HistogramChart::from_json` — 样本在等宽分箱上的分布。系列的 `data` 是原始样本；`x_axis_min` 与 `x_axis_max` 固定分箱的范围。

<!-- keys: histogram -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `bin_count` | 0–1000 的整数 | `0` | 分箱数量；`0` 表示根据样本量自动选择，并让分箱边界取整。 |
| `bin_width` | 正数 |  | 分箱宽度；优先于 `bin_count`。分箱边界是它的整数倍。 |
| `percent` | 布尔 | `false` | 显示占各系列样本的百分比，而不是数量。 |
| `bar_gap` | 数字 | `1` | 相邻柱之间的间距（像素）。 |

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

`PolarBarChart::from_json` — 极坐标上的柱状图，类目来自 `x_axis_data`。数值轴使用 `y_axis_configs` 的第一项。

<!-- keys: polar_bar -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `category_axis` | `"angle"` / `"radius"` | `"angle"` | 类目所在的轴：沿圆周（`angle`，柱向外生长）或从圆心向外（`radius`，柱沿圆周延伸）。 |
| `radius` | 正数 |  | 最大外半径；默认填满绘图区。 |
| `inner_radius` | 数字 |  | 中心空洞的半径。默认：类目在角度轴时为 `0`，否则为半径的四分之一。 |
| `start_angle` | 数字 | `0` | 两条轴的起始角度，从 12 点方向顺时针计（度）。 |
| `end_angle` | 数字 |  | 类目在半径轴时数值轴的终止角度。默认为 `start_angle` 之后 270 度；最多一整圈。 |
| `round_cap` | 布尔 | `false` | 沿圆周延伸的柱两端为圆头。 |
| `category_gap` | 数字 | `0.2` | 类目之间留白占类目宽度的比例，0 到 0.9。 |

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

`ChordChart::from_json` — 圆周上节点之间的流量：每个节点是一段长度对应其流量的弧，每条连接是一条横跨圆内的色带。

<!-- keys: chord -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `nodes` | 对象数组 |  | 节点，按顺时针排列。可省略：节点会根据 `links` 中出现的名称按首次出现顺序生成；列出后可固定顺序或颜色。 |
| `links` | 对象数组 |  | 节点之间的流量。 |
| `radius` | 正数 |  | 最大外半径；默认填满绘图区。 |
| `node_width` | 数字 | `12` | 节点环的厚度（像素）。 |
| `node_gap` | 数字 | `3` | 相邻节点之间的间隔角度（度）。 |
| `start_angle` | 数字 | `0` | 第一个节点的起始角度，从 12 点方向顺时针计（度）。 |
| `link_opacity` | 数字 | `0.5` | 色带的不透明度，0 到 1。 |
| `link_gradient` | 布尔 | `false` | 色带使用从源节点颜色到目标节点颜色的渐变，而不是源节点颜色。 |

### `nodes[]`

<!-- keys: chord.nodes -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `name` | 字符串 |  | 节点名称，作为标签显示；连接通过它引用节点。 |
| `color` | 颜色 |  | 节点颜色；默认按位置取调色板颜色。 |

### `links[]`

<!-- keys: chord.links -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `source` | 字符串 |  | 连接起点的节点名称。 |
| `target` | 字符串 |  | 连接终点的节点名称。 |
| `value` | 数字 |  | 流量大小；数值不为正的连接会被忽略。 |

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

`GanttChart::from_json` — 甘特图：任务以横条形式画在时间轴上，可以每个任务一行，也可以多个任务共用一行。x 轴默认是时间轴（数字表示 unix 秒），把 `x_axis_type` 设为 `value` 则是普通数值轴；`x_axis_min` 和 `x_axis_max` 固定范围，`x_axis_formatter` 和 `x_axis_time_offset` 控制刻度标签。它不使用 `series_list`：图例是任务的类别。

<!-- keys: gantt -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `tasks` | 对象数组 |  | 任务列表；行由任务决定，按首次出现的顺序自上而下排列。 |
| `bar_height` | 数字 |  | 任务条的高度（像素）；默认为行高的 60%。 |
| `radius` | 数字 | `3` | 任务条的圆角半径。 |
| `label_show` | 布尔 | `true` | 在任务条上显示任务名称，放不下时显示在旁边。独占一行的任务不再重复显示：行名就是它的名称。 |
| `now` | x 值 |  | 用虚线标出的一个时刻，例如今天。 |

### `tasks[]`

<!-- keys: gantt.tasks -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `name` | 字符串 |  | 任务名称。 |
| `start` | x 值 |  | 任务开始的时刻；没有开始时刻的任务会被忽略。 |
| `end` | x 值 |  | 任务结束的时刻。省略或与开始时刻相同时，任务是一个里程碑，绘制为菱形。 |
| `row` | 字符串 |  | 任务所在的行；`row` 相同的任务共用一行。默认独占一行，行名即任务名称。 |
| `category` | 字符串 |  | 任务的类别：同一类别的任务颜色相同，类别作为图例显示。 |
| `progress` | 数字 |  | 任务的完成进度，0 到 1：已完成部分使用完整颜色，其余部分颜色较浅。 |
| `color` | 颜色 |  | 任务的颜色；默认使用其类别的颜色。 |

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

`LinesChart::from_json` — 流向线：从一点到另一点，直线或弧线，线宽表示流量。没有 `geo_json` 时点在平面上，y 向上。有 `geo_json` 时点是经纬度，区域画在线的下面。不使用 `series_list`。

<!-- keys: lines -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `lines` | 对象数组 |  | 各条流向。见 [`lines[]`](#lines-1)。在地图上 `x` 是经度，`y` 是纬度。 |
| `curveness` | 数字 | `0` | 线向行进方向的左侧弯曲的程度，按长度的比例。`0` 是直线。限制在 -1 到 1。 |
| `min_width` | 数字 | `1` | 最小流量的线宽。`0` 表示 1。 |
| `max_width` | 数字 | `6` | 最大流量的线宽。`0` 表示 6。 |
| `arrow` | 布尔 | `true` | 在每条线的终点画箭头。 |
| `geo_json` | 对象 / 字符串 |  | 线下面的区域：GeoJSON `FeatureCollection`（或单个 `Feature`），几何类型为 `Polygon` 或 `MultiPolygon`，或通过 `register_geo_json` 注册的地图名称。没有它时图表是平面。 |
| `name_property` | 字符串 | `"name"` | GeoJSON 要素里作为区域名的属性。 |
| `projection` | `"mercator"` / `"equirectangular"` | `"mercator"` | 经纬度铺到平面上的方式，与地图相同。没有 `geo_json` 时忽略。 |

### `lines[]`

<!-- keys: lines.lines -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `from` | [数字, 数字] |  | 起点 `[x, y]`，未指定 `coords` 时使用。 |
| `to` | [数字, 数字] |  | 终点 `[x, y]`，未指定 `coords` 时使用。 |
| `coords` | [[数字, 数字], [数字, 数字]] |  | 起点与终点 `[[x1, y1], [x2, y2]]`；优先于 `from` 和 `to`。 |
| `value` | 数字 | `1` | 流量权重，决定线宽。 |
| `name` | 字符串 | `""` | 悬停提示中显示的名称。 |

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

`MapChart::from_json` — 地图：各区域按数值着色，并支持通过 `points` 在地图上叠加地理散点或气泡图层。区域数据随参数以 GeoJSON 形式传入，图表本身不内置任何地图数据，也不使用 `series_list`。

<!-- keys: map -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `geo_json` | 对象 / 字符串 |  | 区域数据：GeoJSON 的 `FeatureCollection`（或单个 `Feature`，几何类型为 `Polygon` 和 `MultiPolygon`，坐标为经纬度），或通过 `register_geo_json` 注册的地图名称。其它几何类型会被忽略。 |
| `name_property` | 字符串 | `"name"` | GeoJSON feature 中作为区域名称的属性；没有该属性时使用 feature 的 `id`。 |
| `data` | [字符串, 数字][] |  | 数值：每个有数值的区域一项 `["区域名称", 数值]`。 |
| `projection` | `"mercator"` / `"equirectangular"` | `"mercator"` | 经纬度到平面的投影方式：墨卡托投影保持形状（南北纬 85° 以外被截掉），等距圆柱投影直接使用经纬度。 |
| `min` | 数字 | `0` | 色阶起点对应的数值。`min` 和 `max` 都为 `0` 时，色阶从最小值到最大值。 |
| `max` | 数字 | `0` | 色阶终点对应的数值。 |
| `min_color` | 颜色 | 主题 | 最小值的颜色：默认是主题第一个颜色的浅色调。 |
| `max_color` | 颜色 | 主题 | 最大值的颜色：默认是主题的第一个颜色。 |
| `colors` | 颜色数组 |  | 色阶的颜色，从最小值到最大值。给出两个或更多时取代 `min_color` 和 `max_color`，色阶依次经过所有颜色。 |
| `steps` | 0–1000 的整数 | `0` | 把数值分成这么多个等宽的分段，每段一种颜色，而不是连续渐变；`0` 和 `1` 表示保持连续。 |
| `thresholds` | 数字数组 |  | 各分段的分界值；取代 `steps`。小于第一个分界值的数值属于第一段。 |
| `empty_color` | 颜色 | 主题 | 没有数值的区域的颜色。 |
| `border_color` | 颜色 | 主题 | 区域边界线的颜色：默认使用背景色。 |
| `border_width` | 数字 | `1` | 区域边界线的宽度；`0` 表示不绘制。 |
| `label_show` | 布尔 | `false` | 在每个区域上显示其名称；会与其它名称重叠的名称会被省略。 |
| `visual_map_show` | 布尔 | `true` | 在地图旁显示颜色的图例：从最小值到最大值的色条，或每个分段一个色块。 |
| `points` | 对象数组 |  | 叠加在地图上的地理散点 / 气泡点位；若不传 `geo_json`，也可仅根据 `points` 投影绘图。 |
| `point_min_size` | 数字 | `4` | 最小 `points` 数值对应的气泡半径（像素），也是无 `value` 点位的默认半径。 |
| `point_max_size` | 数字 | `20` | 最大 `points` 数值对应的气泡半径（像素），按面积开方缩放。 |
| `point_color` | 颜色 |  | 未分组点位在未设置 `point_colors` 时的统一填充颜色。 |
| `point_colors` | 颜色数组 |  | 两个或更多颜色，按 `points[].value` 从小到大做连续渐变着色。 |
| `point_label_show` | 布尔 | `false` | 是否在点位旁显示自动避让的标签。 |
| `point_label_formatter` | 字符串 |  | 点位标签格式模板，支持 `{a}`（分组 `category`）、`{b}`（名称 `name`）、`{c}` / `{t}`（数值 `value`）；默认显示点位名称。 |

### `points[]`

<!-- keys: map.points -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `name` | 字符串 | `""` | 点位名称（用于标签与悬停提示标题）。 |
| `coord` | [数字, 数字] |  | 地理坐标 `[经度, 纬度]`（单位为度）。 |
| `value` | 数字 |  | 数值：控制 `point_min_size` 到 `point_max_size` 之间的气泡面积大小（并在配置 `point_colors` 时映射颜色）。 |
| `color` | 颜色 |  | 单点自定义颜色，优先级高于 `category` 与 `point_colors`。 |
| `category` | 字符串 | `""` | 分组名称，按主题色板配色并显示在顶部图例中。 |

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

`WordCloudChart::from_json` — 确定性阿基米德螺旋词云图，按权重缩放字体并做防重叠排版。不使用 `series_list` 或 `x_axis_data`，直接读取 `words` 中的词条与权重。

<!-- keys: word_cloud -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `words` | 对象数组 |  | 要排版绘制的词条列表，字段见 [`words[]`](#words)。 |
| `min_font_size` | 数字 | `14` | 最小正权重词条的字号（像素）。 |
| `max_font_size` | 数字 | `52` | 最大权重词条的字号（像素）。 |
| `word_gap` | 数字 | `4` | 相邻词条包围盒之间保留的最小间距（像素）。 |
| `rotation_angles` | 数字数组 | `[0]` | 供每个词条确定性抽取的旋转角度列表（单位为度，如 `[0, -90]`）。 |
| `seed` | 整数 | `42` | 确定性伪随机种子，控制螺旋初始相位与旋转角度选择。 |
| `font_weight` | 字符串 |  | 统一的 CSS `font-weight`（如 `"bold"`）；省略时高权重词自动加粗。 |

### `words[]`

<!-- keys: word_cloud.words -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `name` | 字符串 |  | 要显示的词语或短语。 |
| `value` | 数字 |  | 词频或重要度权重（仅正有限值会被排版绘制）。 |
| `color` | 颜色 |  | 单条词缀的自定义填充色，优先于分组与色板。 |
| `category` | 字符串 | `""` | 分组名称，按主题色板配色并显示在顶部图例中。 |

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

## Mermaid

`MermaidChart::from_json`（需启用 `mermaid` feature）— 渲染 Mermaid 图表（`flowchart` / `graph`、`sequenceDiagram`、`stateDiagram` / `stateDiagram-v2`、`classDiagram` / `classDiagram-v2`、`erDiagram`、`mindmap`、`quadrantChart`、`pie`、`gantt`、`sankey-beta`、`xychart-beta`、`radar-beta`、`treemap-beta`、`timeline`、`packet-beta`、`kanban`、`gitGraph`、`block-beta`、`architecture-beta`）。它不使用 `series_list` 与 `x_axis_data`，下面列出的就是它接受的全部键。

<!-- keys: mermaid -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `source` | 字符串 |  | Mermaid 图表源码文本。 |
| `theme` | 字符串 | `"light"` | 主题名称：`light`、`dark`、`ant`、`vintage`、`shine`、`walden`、`westeros`、`chalk`、`grafana`、`shadcn`，或通过 `add_theme` 注册的主题。 |
| `width` | 正数 | 自动 | 目标宽度（像素）；不设置时图结构与树形引擎（`flowchart`、`sequenceDiagram`、`stateDiagram`、`classDiagram`、`erDiagram`、`mindmap`、`packet-beta`、`kanban`、`gitGraph`、`block-beta`、`architecture-beta`）按内容自动计算宽度。 |
| `height` | 正数 | 自动 | 目标高度（像素）；不设置时图结构与树形引擎（`flowchart`、`sequenceDiagram`、`stateDiagram`、`classDiagram`、`erDiagram`、`mindmap`、`packet-beta`、`kanban`、`gitGraph`、`block-beta`、`architecture-beta`）按内容自动计算高度。 |
| `x` | 数字 | `0` | 图表在 SVG 中的水平偏移。 |
| `y` | 数字 | `0` | 图表在 SVG 中的垂直偏移。 |
| `margin` | 边距 | 主题 | 图表四周的外边距。 |
| `font_family` | 字符串 | `"Roboto"` | 所有文字使用的字体；未注册的字体名不会报错，仍会写入 SVG，但宽度测量会静默回退到 `"Roboto"`。 |
| `background_color` | 颜色 | 主题 | 图表背景色。 |
| `title_text` | 字符串 |  | 标题文字；会覆盖源码 frontmatter 或内部声明的标题。 |
| `title_font_size` | 数字 | `18` | 标题字号。 |
| `title_font_color` | 颜色 | 主题 | 标题字体颜色。 |
| `title_font_weight` | 字符串 | `"bold"` | 标题字重。 |
| `title_margin` | 边距 |  | 标题四周的边距。 |
| `title_align` | `"left"` / `"center"` / `"right"` | `"center"` | 标题的水平对齐方式。 |
| `title_height` | 数字 | `45` | 标题行占用的高度。 |
| `sub_title_text` | 字符串 |  | 副标题文字，显示在标题下方。 |
| `sub_title_font_size` | 数字 | `14` | 副标题字号。 |
| `sub_title_font_color` | 颜色 | 主题 | 副标题字体颜色。 |
| `sub_title_font_weight` | 字符串 |  | 副标题字重。 |
| `sub_title_margin` | 边距 |  | 副标题四周的边距。 |
| `sub_title_align` | `"left"` / `"center"` / `"right"` | `"center"` | 副标题的水平对齐方式。 |
| `sub_title_height` | 数字 | `20` | 副标题行占用的高度。 |
| `texts` | 对象数组 |  | 叠加在图表上的文字：版权声明、水印等。见 [`texts[]`](#texts)。 |
| `compact` | 布尔 | `false` | 输出精简的 SVG：画面相同，体积通常小 20–30%。 |
| `sketch` | 布尔 / 对象 | `false` | 以手绘草图风格绘制图表（`true` 使用默认值，或传入 `roughness`、`seed`、`font_family` 配置）。见 [`sketch`](#sketch)。 |
| `allow_links` | 布尔 | `true` | 为 `true` 时，安全的 `click` / `link` 指令会将节点包裹在 SVG `<a href="...">` 元素中（仅允许 `http://`、`https://`、`mailto:` 与相对路径，自动拦截 `javascript:` / `data:`）；渲染不可信输入时可设为 `false` 禁用全部超链接。 |
| `theme_variables` | 对象 |  | Mermaid `themeVariables` 主题变量覆盖项（支持 `primaryColor`、`primaryTextColor`、`primaryBorderColor`、`secondaryColor`、`tertiaryColor`、`lineColor`、`background`、`textColor`、`clusterBkg`、`pie1`–`pie12`、`git0`–`git7`、`cScale0`–`cScale11` 等），优先级高于源码 frontmatter 或 `%%{init}%%` 中的同名变量。 |

<!-- example: mermaid -->

```json
{
  "title_text": "请求链路",
  "source": "flowchart LR\n  A[Client] --> B{Gateway}\n  B -->|OK| C[(Database)]"
}
```

## Dot

`DotChart::from_json`（需启用 `dot` feature）— 渲染 Graphviz DOT 图表（`digraph` 使用内部共享 Sugiyama 分层引擎，`graph` 与 `layout=neato|circo` 使用力导向/环形无重叠布局；支持嵌套 `subgraph cluster_*`、`rankdir`、`rank=same`、`record` / `Mrecord` 与 HTML `<table ...>` 端口单元、常用节点形状与边样式）。它不使用 `series_list` 与 `x_axis_data`，下面列出的就是它接受的全部键。

<!-- keys: dot -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `source` | 字符串 |  | Graphviz DOT 源码文本（`digraph` / `graph`）。 |
| `theme` | 字符串 | `"light"` | 主题名称：`light`、`dark`、`ant`、`vintage`、`shine`、`walden`、`westeros`、`chalk`、`grafana`、`shadcn`，或通过 `add_theme` 注册的主题。 |
| `width` | 正数 | 自动 | 目标宽度（像素）；不设置时按布局后图表内容自动计算宽度。 |
| `height` | 正数 | 自动 | 目标高度（像素）；不设置时按布局后图表内容自动计算高度。 |
| `x` | 数字 | `0` | 图表在 SVG 中的水平偏移。 |
| `y` | 数字 | `0` | 图表在 SVG 中的垂直偏移。 |
| `margin` | 边距 | 主题 | 图表四周的外边距。 |
| `font_family` | 字符串 | `"Roboto"` | 所有文字使用的字体；未注册的字体名不会报错，仍会写入 SVG，但宽度测量会静默回退到 `"Roboto"`。 |
| `background_color` | 颜色 | 主题 | 图表背景色。 |
| `title_text` | 字符串 |  | 图表顶部标题文字。 |
| `title_font_size` | 数字 | `18` | 标题字号。 |
| `title_font_color` | 颜色 | 主题 | 标题字体颜色。 |
| `title_font_weight` | 字符串 | `"bold"` | 标题字重。 |
| `title_margin` | 边距 |  | 标题四周的边距。 |
| `title_align` | `"left"` / `"center"` / `"right"` | `"center"` | 标题的水平对齐方式。 |
| `title_height` | 数字 | `45` | 标题行占用的高度。 |
| `sub_title_text` | 字符串 |  | 副标题文字，显示在标题下方。 |
| `sub_title_font_size` | 数字 | `14` | 副标题字号。 |
| `sub_title_font_color` | 颜色 | 主题 | 副标题字体颜色。 |
| `sub_title_font_weight` | 字符串 |  | 副标题字重。 |
| `sub_title_margin` | 边距 |  | 副标题四周的边距。 |
| `sub_title_align` | `"left"` / `"center"` / `"right"` | `"center"` | 副标题的水平对齐方式。 |
| `sub_title_height` | 数字 | `20` | 副标题行占用的高度。 |
| `texts` | 对象数组 |  | 叠加在图表上的文字：版权声明、水印等。见 [`texts[]`](#texts)。 |
| `compact` | 布尔 | `false` | 输出精简的 SVG：画面相同，体积通常小 20–30%。 |
| `sketch` | 布尔 / 对象 | `false` | 以手绘草图风格绘制图表（`true` 使用默认值，或传入 `roughness`、`seed`、`font_family` 配置）。见 [`sketch`](#sketch)。 |
| `allow_links` | 布尔 | `false` | 为 `true` 时，安全的 `URL` / `href` 属性会将节点与子图包裹在 SVG `<a href="...">` 元素中（仅允许 `http://`、`https://`、`mailto:` 与相对路径，自动拦截 `javascript:` / `data:`）；默认关闭。 |

<!-- example: dot -->

```json
{
  "title_text": "请求链路",
  "source": "digraph {\n  rankdir=LR;\n  node [shape=box, style=\"rounded,filled\", fillcolor=\"#eef2ff\"];\n  Client -> Gateway [label=\"HTTPS\"];\n  Gateway -> Database [label=\"SQL\"];\n}"
}
```

## WaveDrom

`WaveDromChart::from_json`（需启用 `wavedrom` feature）— 从 WaveDrom JSON / JSON5 源码文本渲染数字时序波形图（`signal`）或寄存器位域图（`reg`）。它不使用 `series_list` 与 `x_axis_data`，下面列出的就是它接受的全部键。

<!-- keys: wavedrom -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `source` | 字符串 |  | WaveDrom JSON 或 JSON5 源码文本（`signal` 时序波形或 `reg` 位域）。 |
| `theme` | 字符串 | `"light"` | 主题名称：`light`、`dark`、`ant`、`vintage`、`shine`、`walden`、`westeros`、`chalk`、`grafana`、`shadcn`，或通过 `add_theme` 注册的主题。 |
| `width` | 正数 | 自动 | 目标宽度（像素）；不设置时按布局后图表内容自动计算宽度。 |
| `height` | 正数 | 自动 | 目标高度（像素）；不设置时按布局后图表内容自动计算高度。 |
| `x` | 数字 | `0` | 图表在 SVG 中的水平偏移。 |
| `y` | 数字 | `0` | 图表在 SVG 中的垂直偏移。 |
| `margin` | 边距 | 主题 | 图表四周的外边距。 |
| `font_family` | 字符串 | `"Roboto"` | 所有文字使用的字体；未注册的字体名不会报错，仍会写入 SVG，但宽度测量会静默回退到 `"Roboto"`。 |
| `background_color` | 颜色 | 主题 | 图表背景色。 |
| `title_text` | 字符串 |  | 图表顶部标题文字。 |
| `title_font_size` | 数字 | `18` | 标题字号。 |
| `title_font_color` | 颜色 | 主题 | 标题字体颜色。 |
| `title_font_weight` | 字符串 | `"bold"` | 标题字重。 |
| `title_margin` | 边距 |  | 标题四周的边距。 |
| `title_align` | `"left"` / `"center"` / `"right"` | `"center"` | 标题的水平对齐方式。 |
| `title_height` | 数字 | `45` | 标题行占用的高度。 |
| `sub_title_text` | 字符串 |  | 副标题文字，显示在标题下方。 |
| `sub_title_font_size` | 数字 | `14` | 副标题字号。 |
| `sub_title_font_color` | 颜色 | 主题 | 副标题字体颜色。 |
| `sub_title_font_weight` | 字符串 |  | 副标题字重。 |
| `sub_title_margin` | 边距 |  | 副标题四周的边距。 |
| `sub_title_align` | `"left"` / `"center"` / `"right"` | `"center"` | 副标题的水平对齐方式。 |
| `sub_title_height` | 数字 | `20` | 副标题行占用的高度。 |
| `texts` | 对象数组 |  | 叠加在图表上的文字：版权声明、水印等。见 [`texts[]`](#texts)。 |
| `compact` | 布尔 | `false` | 输出精简的 SVG：画面相同，体积通常小 20–30%。 |
| `sketch` | 布尔 / 对象 | `false` | 以手绘草图风格绘制图表（`true` 使用默认值，或传入 `roughness`、`seed`、`font_family` 配置）。见 [`sketch`](#sketch)。 |
| `allow_links` | 布尔 | `false` | 统一图语言超链接开关（WaveDrom 暂不输出超链接）；默认关闭。 |

<!-- example: wavedrom -->

```json
{
  "title_text": "AXI 握手时序",
  "source": "{\n  \"signal\": [\n    { \"name\": \"clk\", \"wave\": \"p....\" },\n    { \"name\": \"valid\", \"wave\": \"01.0.\" },\n    { \"name\": \"data\", \"wave\": \"x.=.x\", \"data\": [\"PKT\"] }\n  ]\n}"
}
```

## Svgbob

`SvgbobChart::from_json`（需启用 `svgbob` feature）— 将 svgbob ASCII / Unicode 线框图识别并渲染为矢量 SVG。它不使用 `series_list` 与 `x_axis_data`，下面列出的就是它接受的全部键。

<!-- keys: svgbob -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `source` | 字符串 |  | ASCII 或 Unicode 框线图源码文本（`+`、`-`、`|`、制表符框线、箭头与标签）。 |
| `theme` | 字符串 | `"light"` | 主题名称：`light`、`dark`、`ant`、`vintage`、`shine`、`walden`、`westeros`、`chalk`、`grafana`、`shadcn`，或通过 `add_theme` 注册的主题。 |
| `width` | 正数 | 自动 | 目标宽度（像素）；不设置时按布局后图表内容自动计算宽度。 |
| `height` | 正数 | 自动 | 目标高度（像素）；不设置时按布局后图表内容自动计算高度。 |
| `x` | 数字 | `0` | 图表在 SVG 中的水平偏移。 |
| `y` | 数字 | `0` | 图表在 SVG 中的垂直偏移。 |
| `margin` | 边距 | 主题 | 图表四周的外边距。 |
| `font_family` | 字符串 | `"Roboto"` | 所有文字使用的字体；未注册的字体名不会报错，仍会写入 SVG，但宽度测量会静默回退到 `"Roboto"`。 |
| `background_color` | 颜色 | 主题 | 图表背景色。 |
| `title_text` | 字符串 |  | 图表顶部标题文字。 |
| `title_font_size` | 数字 | `18` | 标题字号。 |
| `title_font_color` | 颜色 | 主题 | 标题字体颜色。 |
| `title_font_weight` | 字符串 | `"bold"` | 标题字重。 |
| `title_margin` | 边距 |  | 标题四周的边距。 |
| `title_align` | `"left"` / `"center"` / `"right"` | `"center"` | 标题的水平对齐方式。 |
| `title_height` | 数字 | `45` | 标题行占用的高度。 |
| `sub_title_text` | 字符串 |  | 副标题文字，显示在标题下方。 |
| `sub_title_font_size` | 数字 | `14` | 副标题字号。 |
| `sub_title_font_color` | 颜色 | 主题 | 副标题字体颜色。 |
| `sub_title_font_weight` | 字符串 |  | 副标题字重。 |
| `sub_title_margin` | 边距 |  | 副标题四周的边距。 |
| `sub_title_align` | `"left"` / `"center"` / `"right"` | `"center"` | 副标题的水平对齐方式。 |
| `sub_title_height` | 数字 | `20` | 副标题行占用的高度。 |
| `texts` | 对象数组 |  | 叠加在图表上的文字：版权声明、水印等。见 [`texts[]`](#texts)。 |
| `compact` | 布尔 | `false` | 输出精简的 SVG：画面相同，体积通常小 20–30%。 |
| `sketch` | 布尔 / 对象 | `false` | 以手绘草图风格绘制图表（`true` 使用默认值，或传入 `roughness`、`seed`、`font_family` 配置）。见 [`sketch`](#sketch)。 |
| `allow_links` | 布尔 | `false` | 为 `true` 时，识别到的安全 `http://` 与 `https://` 链接会包裹在 SVG `<a href="...">` 元素中；默认关闭。 |

<!-- example: svgbob -->

```json
{
  "title_text": "流水线",
  "source": "+-------+     +-------+\n| Parse | --> |  Emit |\n+-------+     +-------+"
}
```

## C4

`C4Chart::from_json`（需启用 `c4` feature）— C4 架构图渲染器，支持 Structurizr DSL（`workspace { ... }`）、Mermaid C4（`C4Context`..`C4Deployment`）和 PlantUML C4 宏语法。它不使用 `series_list` 与 `x_axis_data`：下面的键就是全部可用选项。

<!-- keys: c4 -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `source` | 字符串 |  | C4 图表源码（Structurizr DSL、Mermaid C4 或 PlantUML C4）。 |
| `theme` | 字符串 | `"light"` | 主题名：`light`、`dark`、`ant`、`vintage`、`shine`、`walden`、`westeros`、`chalk`、`grafana`、`shadcn`，或通过 `add_theme` 注册的主题。 |
| `width` | > 0 的数字 | 自动 | 目标像素宽度；省略时按布局结果自动匹配图表内容尺寸。 |
| `height` | > 0 的数字 | 自动 | 目标像素高度；省略时按布局结果自动匹配图表内容尺寸。 |
| `x` | 数字 | `0` | 图表在 SVG 内的水平偏移。 |
| `y` | 数字 | `0` | 图表在 SVG 内的垂直偏移。 |
| `margin` | 边距 | 主题 | 图表四周的外边距。 |
| `font_family` | 字符串 | `"Roboto"` | 所有文字使用的字体；未注册的字体名不会报错，仍会写入 SVG，但宽度测量会静默回退到 `"Roboto"`。 |
| `background_color` | 颜色 | 主题 | 图表背景色。 |
| `title_text` | 字符串 |  | 图表顶部标题文字。 |
| `title_font_size` | 数字 | `18` | 标题字号。 |
| `title_font_color` | 颜色 | 主题 | 标题字体颜色。 |
| `title_font_weight` | 字符串 | `"bold"` | 标题字重。 |
| `title_margin` | 边距 |  | 标题四周的边距。 |
| `title_align` | `"left"` / `"center"` / `"right"` | `"center"` | 标题的水平对齐方式。 |
| `title_height` | 数字 | `45` | 标题行占用的高度。 |
| `sub_title_text` | 字符串 |  | 副标题文字，显示在标题下方。 |
| `sub_title_font_size` | 数字 | `14` | 副标题字号。 |
| `sub_title_font_color` | 颜色 | 主题 | 副标题字体颜色。 |
| `sub_title_font_weight` | 字符串 |  | 副标题字重。 |
| `sub_title_margin` | 边距 |  | 副标题四周的边距。 |
| `sub_title_align` | `"left"` / `"center"` / `"right"` | `"center"` | 副标题的水平对齐方式。 |
| `sub_title_height` | 数字 | `20` | 副标题行占用的高度。 |
| `texts` | 对象数组 |  | 叠加在图表上的文字：版权声明、水印等。见 [`texts[]`](#texts)。 |
| `compact` | 布尔 | `false` | 输出精简的 SVG：画面相同，体积通常小 20–30%。 |
| `sketch` | 布尔 / 对象 | `false` | 以手绘草图风格绘制图表（`true` 使用默认值，或传入 `roughness`、`seed`、`font_family` 配置）。见 [`sketch`](#sketch)。 |
| `allow_links` | 布尔 | `false` | 为 `true` 时，安全的 `$link` / `url` 属性会将元素与边界包裹在 SVG `<a href="...">` 元素中（仅允许 `http://`、`https://`、`mailto:` 与相对链接，拒绝 `javascript:` / `data:`）；默认关闭。 |

<!-- example: c4 -->

```json
{
  "title_text": "银行系统上下文",
  "source": "workspace {\n  model {\n    customer = person \"客户\" \"银行账户持有人\"\n    banking = softwareSystem \"网上银行\" \"账户管理与转账服务\"\n    ledger = softwareSystem \"核心账务\" \"后端账务主机\"\n    customer -> banking \"访问\" \"HTTPS\"\n    banking -> ledger \"读写\" \"XML\"\n  }\n  views {\n    systemContext banking {\n      include *\n      autoLayout lr\n    }\n  }\n}"
}
```

## DBML

`DbmlChart::from_json`（需启用 `dbml` feature）— DBML（Database Markup Language）实体关系图渲染器，将表结构、外键、枚举与分组转为纯 SVG。它不使用 `series_list` 与 `x_axis_data`：下面的键就是全部可用选项。

<!-- keys: dbml -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `source` | 字符串 |  | DBML 源码文本（`Table`、`Ref`、`Enum`、`TableGroup`、`Project`）。 |
| `theme` | 字符串 | `"light"` | 主题名：`light`、`dark`、`ant`、`vintage`、`shine`、`walden`、`westeros`、`chalk`、`grafana`、`shadcn`，或通过 `add_theme` 注册的主题。 |
| `width` | > 0 的数字 | 自动 | 目标像素宽度；省略时按布局结果自动匹配图表内容尺寸。 |
| `height` | > 0 的数字 | 自动 | 目标像素高度；省略时按布局结果自动匹配图表内容尺寸。 |
| `x` | 数字 | `0` | 图表在 SVG 内的水平偏移。 |
| `y` | 数字 | `0` | 图表在 SVG 内的垂直偏移。 |
| `margin` | 边距 | 主题 | 图表四周的外边距。 |
| `font_family` | 字符串 | `"Roboto"` | 所有文字使用的字体；未注册的字体名不会报错，仍会写入 SVG，但宽度测量会静默回退到 `"Roboto"`。 |
| `background_color` | 颜色 | 主题 | 图表背景色。 |
| `title_text` | 字符串 |  | 图表顶部标题文字。 |
| `title_font_size` | 数字 | `18` | 标题字号。 |
| `title_font_color` | 颜色 | 主题 | 标题字体颜色。 |
| `title_font_weight` | 字符串 | `"bold"` | 标题字重。 |
| `title_margin` | 边距 |  | 标题四周的边距。 |
| `title_align` | `"left"` / `"center"` / `"right"` | `"center"` | 标题的水平对齐方式。 |
| `title_height` | 数字 | `45` | 标题行占用的高度。 |
| `sub_title_text` | 字符串 |  | 副标题文字，显示在标题下方。 |
| `sub_title_font_size` | 数字 | `14` | 副标题字号。 |
| `sub_title_font_color` | 颜色 | 主题 | 副标题字体颜色。 |
| `sub_title_font_weight` | 字符串 |  | 副标题字重。 |
| `sub_title_margin` | 边距 |  | 副标题四周的边距。 |
| `sub_title_align` | `"left"` / `"center"` / `"right"` | `"center"` | 副标题的水平对齐方式。 |
| `sub_title_height` | 数字 | `20` | 副标题行占用的高度。 |
| `texts` | 对象数组 |  | 叠加在图表上的文字：版权声明、水印等。见 [`texts[]`](#texts)。 |
| `compact` | 布尔 | `false` | 输出精简的 SVG：画面相同，体积通常小 20–30%。 |
| `sketch` | 布尔 / 对象 | `false` | 以手绘草图风格绘制图表（`true` 使用默认值，或传入 `roughness`、`seed`、`font_family` 配置）。见 [`sketch`](#sketch)。 |
| `allow_links` | 布尔 | `false` | 各图表类型统一的超链接开关，默认关闭。 |

<!-- example: dbml -->

```json
{
  "title_text": "电商表结构",
  "source": "Table users {\n  id int [pk]\n  email varchar [unique]\n}\n\nTable orders {\n  id int [pk]\n  user_id int [ref: > users.id]\n  total int\n}"
}
```

## PlantUML

`PlantUmlChart::from_json`（需启用 `plantuml` feature）— 纯 Rust PlantUML 子集渲染器（支持时序图、类图、现代活动图、状态图、组件图、思维导图、WBS 与甘特图；启用 `c4` feature 后同时支持 PlantUML C4）。它不使用 `series_list` 与 `x_axis_data`：下面的键就是全部可用选项。

<!-- keys: plantuml -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `source` | 字符串 |  | PlantUML 图表源码（`@startuml`..`@enduml`、`@startmindmap`、`@startwbs`、`@startgantt`）。 |
| `theme` | 字符串 | `"light"` | 主题名：`light`、`dark`、`ant`、`vintage`、`shine`、`walden`、`westeros`、`chalk`、`grafana`、`shadcn`，或通过 `add_theme` 注册的主题。 |
| `width` | > 0 的数字 | 自动 | 目标像素宽度；省略时按布局结果自动匹配图表内容尺寸。 |
| `height` | > 0 的数字 | 自动 | 目标像素高度；省略时按布局结果自动匹配图表内容尺寸。 |
| `x` | 数字 | `0` | 图表在 SVG 内的水平偏移。 |
| `y` | 数字 | `0` | 图表在 SVG 内的垂直偏移。 |
| `margin` | 边距 | 主题 | 图表四周的外边距。 |
| `font_family` | 字符串 | `"Roboto"` | 所有文字使用的字体；未注册的字体名不会报错，仍会写入 SVG，但宽度测量会静默回退到 `"Roboto"`。 |
| `background_color` | 颜色 | 主题 | 图表背景色。 |
| `title_text` | 字符串 |  | 图表顶部标题文字。 |
| `title_font_size` | 数字 | `18` | 标题字号。 |
| `title_font_color` | 颜色 | 主题 | 标题字体颜色。 |
| `title_font_weight` | 字符串 | `"bold"` | 标题字重。 |
| `title_margin` | 边距 |  | 标题四周的边距。 |
| `title_align` | `"left"` / `"center"` / `"right"` | `"center"` | 标题的水平对齐方式。 |
| `title_height` | 数字 | `45` | 标题行占用的高度。 |
| `sub_title_text` | 字符串 |  | 副标题文字，显示在标题下方。 |
| `sub_title_font_size` | 数字 | `14` | 副标题字号。 |
| `sub_title_font_color` | 颜色 | 主题 | 副标题字体颜色。 |
| `sub_title_font_weight` | 字符串 |  | 副标题字重。 |
| `sub_title_margin` | 边距 |  | 副标题四周的边距。 |
| `sub_title_align` | `"left"` / `"center"` / `"right"` | `"center"` | 副标题的水平对齐方式。 |
| `sub_title_height` | 数字 | `20` | 副标题行占用的高度。 |
| `texts` | 对象数组 |  | 叠加在图表上的文字：版权声明、水印等。见 [`texts[]`](#texts)。 |
| `compact` | 布尔 | `false` | 输出精简的 SVG：画面相同，体积通常小 20–30%。 |
| `sketch` | 布尔 / 对象 | `false` | 以手绘草图风格绘制图表（`true` 使用默认值，或传入 `roughness`、`seed`、`font_family` 配置）。见 [`sketch`](#sketch)。 |
| `allow_links` | 布尔 | `false` | 为 `true` 时允许安全的超链接包裹元素；默认关闭。 |

<!-- example: plantuml -->

```json
{
  "title_text": "订单调用链",
  "source": "@startuml\nparticipant 客户端\nparticipant 网关\nparticipant 订单服务\n客户端 -> 网关 : 请求\n网关 -> 订单服务 : 创建\n订单服务 --> 网关 : 完成\n网关 --> 客户端 : 返回\n@enduml"
}
```

## D2

`D2Chart::from_json`（需启用 `d2` feature）— 声明式 D2 架构图与数据表图渲染器，输出纯 SVG。它不使用 `series_list` 与 `x_axis_data`：下面的键就是全部可用选项。

<!-- keys: d2 -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `source` | 字符串 |  | D2 图表源码（节点、容器、连线、`sql_table`、`class`、`style.*`）。 |
| `theme` | 字符串 | `"light"` | 主题名：`light`、`dark`、`ant`、`vintage`、`shine`、`walden`、`westeros`、`chalk`、`grafana`、`shadcn`，或通过 `add_theme` 注册的主题。 |
| `width` | > 0 的数字 | 自动 | 目标像素宽度；省略时按布局结果自动匹配图表内容尺寸。 |
| `height` | > 0 的数字 | 自动 | 目标像素高度；省略时按布局结果自动匹配图表内容尺寸。 |
| `x` | 数字 | `0` | 图表在 SVG 内的水平偏移。 |
| `y` | 数字 | `0` | 图表在 SVG 内的垂直偏移。 |
| `margin` | 边距 | 主题 | 图表四周的外边距。 |
| `font_family` | 字符串 | `"Roboto"` | 所有文字使用的字体；未注册的字体名不会报错，仍会写入 SVG，但宽度测量会静默回退到 `"Roboto"`。 |
| `background_color` | 颜色 | 主题 | 图表背景色。 |
| `title_text` | 字符串 |  | 图表顶部标题文字。 |
| `title_font_size` | 数字 | `18` | 标题字号。 |
| `title_font_color` | 颜色 | 主题 | 标题字体颜色。 |
| `title_font_weight` | 字符串 | `"bold"` | 标题字重。 |
| `title_margin` | 边距 |  | 标题四周的边距。 |
| `title_align` | `"left"` / `"center"` / `"right"` | `"center"` | 标题的水平对齐方式。 |
| `title_height` | 数字 | `45` | 标题行占用的高度。 |
| `sub_title_text` | 字符串 |  | 副标题文字，显示在标题下方。 |
| `sub_title_font_size` | 数字 | `14` | 副标题字号。 |
| `sub_title_font_color` | 颜色 | 主题 | 副标题字体颜色。 |
| `sub_title_font_weight` | 字符串 |  | 副标题字重。 |
| `sub_title_margin` | 边距 |  | 副标题四周的边距。 |
| `sub_title_align` | `"left"` / `"center"` / `"right"` | `"center"` | 副标题的水平对齐方式。 |
| `sub_title_height` | 数字 | `20` | 副标题行占用的高度。 |
| `texts` | 对象数组 |  | 叠加在图表上的文字：版权声明、水印等。见 [`texts[]`](#texts)。 |
| `compact` | 布尔 | `false` | 输出精简的 SVG：画面相同，体积通常小 20–30%。 |
| `sketch` | 布尔 / 对象 | `false` | 以手绘草图风格绘制图表（`true` 使用默认值，或传入 `roughness`、`seed`、`font_family` 配置）。见 [`sketch`](#sketch)。 |
| `allow_links` | 布尔 | `false` | 为 `true` 时，安全的 `link` 属性会包裹节点与容器为 SVG `<a href="...">` 元素，默认关闭。 |

<!-- example: d2 -->

```json
{
  "title_text": "系统拓扑",
  "source": "direction: right\nweb: 浏览器\napi: API 网关\ndb: 数据库 { shape: cylinder }\nweb -> api: HTTPS\napi -> db: SQL"
}
```

## Multi chart

`MultiChart::from_json` — 把多个图表合并到一张 SVG 中，自上而下排列或各自指定位置。它不使用通用参数。

<!-- keys: multi -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `theme` | 字符串 |  | 未单独设置主题的子图表所使用的主题。 |
| `margin` | 边距 | `10` | 整个组合图四周的外边距。 |
| `gap` | 数字 | `10` | 自动排列的子图表之间的垂直间距。 |
| `background_color` | 颜色 |  | 整个组合图的背景色；不设置时只有各子图表绘制自己的背景。 |
| `child_charts` | 数组 |  | 子图表，自上而下依次绘制：每项是对应图表类型的参数，外加下面的键。 |
| `compact` | 布尔 | `false` | 组合图及所有子图表都输出精简 SVG。 |
| `sketch` | 布尔 / 对象 | `false` | 让未显式设置或关闭 `sketch` 的子图表以手绘草图风格绘制。见 [`sketch`](#sketch)。 |
| `texts` | 对象数组 |  | 叠加在整个组合图上的文字：版权声明、水印等。见 [`texts[]`](#texts)。子图表也可以有自己的 `texts`，叠加在该子图表上。文字预留的空间位于 `margin` 之外：子图表从其内侧开始排列，但用 `x`、`y` 指定了位置的子图表保持原位。 |
| `align_plots` | 布尔 | `false` | 让上下排列的子图表绘图区对齐：都从最靠右的左边缘开始、到最靠左的右边缘结束，不受各自坐标轴宽度的影响——例如蜡烛图和下方的成交量柱按日期上下对齐。通过设置柱状图、折线图、蜡烛图、直方图、散点图、箱线图和瀑布图子图表的 `grid_left`、`grid_right` 实现；用 `x`、`y` 指定了位置的子图表不参与。`columns > 0` 时忽略。 |
| `columns` | ≥ 0 的整数 | `0` | 网格列数；`0` 表示沿用纵向堆叠。开启后（`columns > 0`）将忽略 `align_plots`，网格内子图表的 `width` 会被所跨列宽覆盖，带有 `x`/`y` 的子图表仍按绝对位置渲染不进网格，且 Mermaid 子图表若超出单元格宽度将直接溢出而不缩放。 |
| `width` | 数字 |  | 网格模式（`columns > 0`）下整张组合图的总宽度（含 `margin` 与文字预留区）；不设时按最宽网格子图推导单列宽度。 |
| `row_gap` | 数字 |  | 网格行间距（`columns > 0`）；未设置时取 `gap`。 |
| `column_gap` | 数字 |  | 网格列间距（`columns > 0`）；未设置时取 `gap`。 |

### `child_charts[]`

<!-- keys: multi.child_charts -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `type` | 字符串 |  | 子图表类型：`bar`（默认）、`line`、`horizontal_bar`、`pie`、`radar`、`table`、`scatter`、`candlestick`、`heatmap`、`funnel`、`waterfall`、`calendar`、`gauge`、`treemap`、`box_plot`、`sunburst`、`sankey`、`tree`、`graph`、`parallel`、`theme_river`、`histogram`、`polar_bar`、`chord`、`gantt`、`map`、`lines`、`bullet`、`stat`、`timeline`、`word_cloud`、`mermaid`（需启用 `mermaid` feature）、`dot`（需启用 `dot` feature）、`dbml`（需启用 `dbml` feature）、`wavedrom`（需启用 `wavedrom` feature）、`svgbob`（需启用 `svgbob` feature）、`plantuml`（需启用 `plantuml` feature）、`c4`（需启用 `c4` feature）或 `d2`（需启用 `d2` feature）。 |
| `x` | 数字 |  | 子图表的水平位置；设置了 `x` 或 `y` 后，子图表放在指定位置而不是排在上一个下方或进入网格。 |
| `y` | 数字 |  | 子图表的垂直位置。 |
| `col_span` | ≥ 0 的整数 | `1` | 网格模式下子图表横向跨越的列数（限制在 `1..=columns`）。 |
| `row_span` | ≥ 0 的整数 | `1` | 网格模式下子图表纵向跨越的行数（最小为 `1`）。 |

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

## 供工具使用的键

另有两个键所有图表都接受但不产生任何效果，方便库外的工具（例如 Web 编辑器）把它们放在同一份文档里：

<!-- keys: envelope -->

| 键 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `type` | 字符串 |  | 图表类型，供把同一份文档交给多种图表的工具使用。`from_json` 会忽略它。 |
| `quality` | 数字 |  | 图片质量，供同时负责图片编码的工具使用。`from_json` 会忽略它。 |
