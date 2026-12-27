use std::fmt::Write as _;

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
use charts_rs::DiagramLanguage;
use charts_rs::RenderLimits;
#[cfg(feature = "sources")]
use charts_rs::SourceFormat;

#[cfg(any(
    feature = "sources",
    feature = "mermaid",
    feature = "dot",
    feature = "dbml",
    feature = "wavedrom",
    feature = "svgbob",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
fn cap_push_str(buf: &mut String, snippet: &str, max_bytes: usize) -> bool {
    if buf.len().saturating_add(snippet.len()) > max_bytes {
        return false;
    }
    buf.push_str(snippet);
    true
}

/// Builds deterministic near-limit JSON chart inputs covering heavy data,
/// layout, KDE, wrapping, and multi-chart grid paths under `limits`.
pub fn worst_case_charts(limits: &RenderLimits) -> Vec<(&'static str, &'static str, String)> {
    let mut out = Vec::new();
    let max_json = limits.max_json_bytes.saturating_sub(4096).max(8192);

    // 1. Bar chart near max_data_points (4 series + x_axis_data = 5 arrays).
    {
        let n = ((limits.max_data_points.saturating_sub(64)) / 5).min(18_000);
        let n = n.max(16);
        let mut x = String::from("[");
        let mut s_data = String::from("[");
        for i in 0..n {
            if i > 0 {
                x.push(',');
                s_data.push(',');
            }
            let _ = write!(x, "\"D{i}\"");
            let _ = write!(s_data, "{}", (i % 100) + 10);
            if x.len() + s_data.len() * 4 > max_json {
                // Keep total payload cleanly below max_json_bytes.
                break;
            }
        }
        x.push(']');
        s_data.push(']');
        let json = format!(
            r#"{{"width":900,"height":500,"title_text":"Worst Case Bar","x_axis_data":{x},"series_list":[{{"name":"S1","data":{s_data}}},{{"name":"S2","data":{s_data}}},{{"name":"S3","data":{s_data}}},{{"name":"S4","data":{s_data}}}]}}"#
        );
        out.push(("chart/bar", "bar", json));
    }

    // 2. Smooth filled Line chart near max_data_points (4 series + x_axis_data).
    {
        let n = ((limits.max_data_points.saturating_sub(64)) / 5).min(18_000);
        let n = n.max(16);
        let mut x = String::from("[");
        let mut d0 = String::from("[");
        let mut d1 = String::from("[");
        for i in 0..n {
            if i > 0 {
                x.push(',');
                d0.push(',');
                d1.push(',');
            }
            let _ = write!(x, "\"T{i}\"");
            let v0 = ((i * 7) % 120) + 10;
            let v1 = ((i * 11) % 90) + 20;
            let _ = write!(d0, "{v0}");
            let _ = write!(d1, "{v1}");
            if x.len() + d0.len() * 2 + d1.len() * 2 > max_json {
                break;
            }
        }
        x.push(']');
        d0.push(']');
        d1.push(']');
        let json = format!(
            r#"{{"width":900,"height":500,"title_text":"Worst Case Line","series_smooth":true,"series_fill":true,"x_axis_data":{x},"series_list":[{{"name":"L0","data":{d0}}},{{"name":"L1","data":{d1}}},{{"name":"L2","data":{d0}}},{{"name":"L3","data":{d1}}}]}}"#
        );
        out.push(("chart/line", "line", json));
    }

    // 3. Scatter with polynomial regression + 2D KDE contour near max_layout_work.
    {
        let grid_size = 64u64;
        let levels = 6u64;
        let grid_pts = (grid_size + 1) * (grid_size + 1);
        let trace_work = levels * grid_size * grid_size;
        let avail = limits.max_layout_work.saturating_sub(2 * trace_work + 4096);
        let total_samples = ((avail / grid_pts) as usize).clamp(24, 4_000);
        let per_series = (total_samples / 2).max(12);
        let mut p0 = String::from("[");
        let mut p1 = String::from("[");
        for i in 0..per_series {
            if i > 0 {
                p0.push(',');
                p1.push(',');
            }
            let x0 = (i as f64) * 0.5;
            let y0 = 10.0 + ((i % 19) as f64) * 2.3 + (x0 * 0.07).sin() * 8.0;
            let y1 = 22.0 + ((i % 23) as f64) * 1.9 + (x0 * 0.05).cos() * 7.0;
            let _ = write!(p0, "{x0:.2},{y0:.2}");
            let _ = write!(p1, "{x0:.2},{y1:.2}");
        }
        p0.push(']');
        p1.push(']');
        let json = format!(
            r#"{{"width":720,"height":480,"title_text":"Scatter KDE & Regression","regression":"polynomial","regression_order":3,"contour":{{"levels":{levels},"grid_size":{grid_size}}},"series_symbol_sizes":[4,4],"series_list":[{{"name":"Cluster A","data":{p0}}},{{"name":"Cluster B","data":{p1}}}]}}"#
        );
        out.push(("chart/scatter_kde_regression", "scatter", json));
    }

    // 4. BoxPlot in violin mode (1D KDE) near max_layout_work.
    {
        let cats = 12usize;
        let avail_samples = (limits.max_layout_work.saturating_sub(4096) / 65) as usize;
        let per_cat = (avail_samples / cats).clamp(16, 1_200);
        let mut x_axis = String::from("[");
        let mut data_rows = String::from("[");
        for c in 0..cats {
            if c > 0 {
                x_axis.push(',');
                data_rows.push(',');
            }
            let _ = write!(x_axis, "\"G{c}\"");
            data_rows.push('[');
            for s in 0..per_cat {
                if s > 0 {
                    data_rows.push(',');
                }
                let val = 10.0 + (c as f64) * 2.5 + ((s % 29) as f64) * 1.4;
                let _ = write!(data_rows, "{val:.1}");
            }
            data_rows.push(']');
        }
        x_axis.push(']');
        data_rows.push(']');
        let json = format!(
            r#"{{"width":800,"height":460,"title_text":"Violin 1D KDE","box_style":"violin","x_axis_data":{x_axis},"violin_series":[{{"name":"Latency","data":{data_rows}}}]}}"#
        );
        out.push(("chart/box_plot_violin", "box_plot", json));
    }

    // 5. WordCloud up to min(max_nodes, 300) words.
    {
        let count = limits.max_nodes.clamp(20, 300);
        let mut words = String::from("[");
        for i in 0..count {
            if i > 0 {
                words.push(',');
            }
            let val = (count - i) * 3 + 10;
            let _ = write!(words, r#"{{"name":"term{i}","value":{val}}}"#);
        }
        words.push(']');
        let json = format!(
            r#"{{"width":800,"height":500,"title_text":"Worst Case Word Cloud","seed":7,"rotation_angles":[0,-90,90],"words":{words}}}"#
        );
        out.push(("chart/word_cloud", "word_cloud", json));
    }

    // 6. Sankey multi-stage DAG near max_nodes / max_edges.
    {
        let stages = 64usize;
        let target_nodes = limits.max_nodes.max(64);
        let per_stage = (target_nodes / stages).max(2);
        let n = per_stage * stages;
        let max_links = limits.max_edges;
        let mut nodes = String::from("[");
        for i in 0..n {
            if i > 0 {
                nodes.push(',');
            }
            let _ = write!(nodes, r#"{{"name":"N{i}"}}"#);
        }
        nodes.push(']');
        let mut links = String::from("[");
        let mut link_count = 0usize;
        'outer: for st in 0..(stages - 1) {
            for a in 0..per_stage {
                let src = st * per_stage + a;
                for offset in 0..4usize {
                    if link_count >= max_links || nodes.len() + links.len() + 64 > max_json {
                        break 'outer;
                    }
                    let dst = (st + 1) * per_stage + ((a + offset) % per_stage);
                    if link_count > 0 {
                        links.push(',');
                    }
                    let val = (a % 7) + offset + 1;
                    let _ = write!(
                        links,
                        r#"{{"source":"N{src}","target":"N{dst}","value":{val}}}"#
                    );
                    link_count += 1;
                }
            }
        }
        links.push(']');
        let json = format!(
            r#"{{"width":1600,"height":1200,"node_gap":2,"title_text":"Worst Case Sankey","nodes":{nodes},"links":{links}}}"#
        );
        out.push(("chart/sankey", "sankey", json));
    }

    // 7. Force-directed Graph near max_nodes / max_edges.
    {
        let n = limits.max_nodes.max(20);
        let max_links = limits.max_edges;
        let mut nodes = String::from("[");
        for i in 0..n {
            if i > 0 {
                nodes.push(',');
            }
            let val = (i % 5) + 1;
            let _ = write!(nodes, r#"{{"name":"V{i}","value":{val}}}"#);
        }
        nodes.push(']');
        let mut links = String::from("[");
        let mut link_count = 0usize;
        'links: for i in 0..n {
            for step in [1usize, 3, 7, 13] {
                if link_count >= max_links || nodes.len() + links.len() + 64 > max_json {
                    break 'links;
                }
                let j = (i + step) % n;
                if i == j {
                    continue;
                }
                if link_count > 0 {
                    links.push(',');
                }
                let _ = write!(links, r#"{{"source":"V{i}","target":"V{j}","value":1}}"#);
                link_count += 1;
            }
        }
        links.push(']');
        let json = format!(
            r#"{{"width":800,"height":600,"title_text":"Worst Case Force Graph","layout":"force","nodes":{nodes},"links":{links}}}"#
        );
        out.push(("chart/graph_force", "graph", json));
    }

    // 8. Table with wrapped text cells + sparklines.
    {
        // Title + header take ~91px and each wrapped 2-line body row takes 70px;
        // scale row count to stay near (and cleanly within) `max_canvas_side`
        // and `max_data_points`.
        let max_rows_by_height = ((limits.max_canvas_side.max(240.0) - 160.0) / 70.0) as usize;
        let max_rows_by_points = limits.max_data_points.saturating_sub(32) / 24;
        let rows = max_rows_by_height.min(max_rows_by_points).clamp(1, 180);
        let mut rows_json = String::from(r#"[["Service","Owner","Notes","Region","Trend"]"#);
        for r in 0..rows {
            let mut spark = String::from("[");
            for k in 0..16 {
                if k > 0 {
                    spark.push(',');
                }
                let _ = write!(spark, "{}", ((r + k * 3) % 80) + 15);
            }
            spark.push(']');
            let _ = write!(
                rows_json,
                r#",["svc-{r:03}","team-{}","Throughput endpoint handling multi-zone failover validation and metrics export","eu-west-{}",{spark}]"#,
                r % 8,
                (r % 4) + 1
            );
            if rows_json.len() > max_json / 2 {
                break;
            }
        }
        rows_json.push(']');
        let json = format!(
            r#"{{"width":960,"title_text":"Worst Case Table","spans":[0.14,0.14,0.42,0.14],"data":{rows_json}}}"#
        );
        out.push(("chart/table_sparklines", "table", json));
    }

    // 9. MultiChart declarative 3-column grid combining 6 heavy child types.
    {
        let child_graph_n = (limits.max_nodes / 5).clamp(12, 120);
        let child_sankey_n = (limits.max_nodes / 6).clamp(8, 60);
        let mut g_nodes = String::from("[");
        let mut g_links = String::from("[");
        for i in 0..child_graph_n {
            if i > 0 {
                g_nodes.push(',');
                g_links.push(',');
            }
            let _ = write!(g_nodes, r#"{{"name":"G{i}","value":{}}}"#, (i % 4) + 1);
            let _ = write!(
                g_links,
                r#"{{"source":"G{i}","target":"G{}","value":1}}"#,
                (i + 1) % child_graph_n
            );
        }
        g_nodes.push(']');
        g_links.push(']');

        let mut s_nodes = String::from("[");
        let mut s_links = String::from("[");
        for i in 0..child_sankey_n {
            if i > 0 {
                s_nodes.push(',');
            }
            let _ = write!(s_nodes, r#"{{"name":"S{i}"}}"#);
        }
        s_nodes.push(']');
        let half = child_sankey_n / 2;
        for i in 0..half {
            for j in 0..2 {
                if s_links.len() > 1 {
                    s_links.push(',');
                }
                let dst = half + ((i + j) % (child_sankey_n - half));
                let _ = write!(
                    s_links,
                    r#"{{"source":"S{i}","target":"S{dst}","value":{}}}"#,
                    (i + j) % 9 + 1
                );
            }
        }
        s_links.push(']');

        let pts = 60usize;
        let mut cats = String::from("[");
        let mut vals = String::from("[");
        for i in 0..pts {
            if i > 0 {
                cats.push(',');
                vals.push(',');
            }
            let _ = write!(cats, "\"P{i}\"");
            let _ = write!(vals, "{}", ((i * 9) % 100) + 15);
        }
        cats.push(']');
        vals.push(']');

        let mut tbl = String::from(r#"[["Route","Owner","Latency"]"#);
        for r in 0..24 {
            let _ = write!(
                tbl,
                r#",["/v1/item/{r}","edge-{}","{}ms"]"#,
                r % 4,
                12 + (r % 30)
            );
        }
        tbl.push(']');

        let json = format!(
            r#"{{
                "columns": 3,
                "width": 1200,
                "gap": 12,
                "child_charts": [
                    {{"type":"stat","col_span":3,"items":[{{"label":"QPS","value":48200,"delta":5.1,"sparkline":[40,42,45,44,47,48]}},{{"label":"P99","value":18.4,"unit":"ms","delta":-2.3,"sparkline":[21,20,19,19,18.6,18.4]}},{{"label":"Errors","value":0.02,"unit":"%","delta":-0.4,"sparkline":[0.05,0.04,0.03,0.02,0.02,0.02]}}]}},
                    {{"type":"bar","height":240,"title_text":"Throughput","x_axis_data":{cats},"series_list":[{{"name":"OK","data":{vals}}}]}},
                    {{"type":"line","height":240,"title_text":"Trend","series_smooth":true,"x_axis_data":{cats},"series_list":[{{"name":"Avg","data":{vals}}}]}},
                    {{"type":"graph","height":260,"title_text":"Topology","layout":"force","nodes":{g_nodes},"links":{g_links}}},
                    {{"type":"sankey","col_span":2,"height":260,"title_text":"Traffic Flow","nodes":{s_nodes},"links":{s_links}}},
                    {{"type":"table","height":260,"title_text":"Endpoints","data":{tbl}}}
                ]
            }}"#
        );
        out.push(("chart/multi_grid", "multi", json));
    }

    out
}

/// Builds deterministic near-limit inputs for all 8 compiled diagram languages.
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
pub fn worst_case_diagrams(limits: &RenderLimits) -> Vec<(&'static str, DiagramLanguage, String)> {
    let mut out = Vec::new();
    let max_src = limits.max_diagram_source.saturating_sub(512).max(2048);

    #[cfg(feature = "mermaid")]
    {
        // 1a. Mermaid flowchart with nested subgraphs and cross edges near max_nodes / max_diagram_source.
        let mut fc = String::from("flowchart TD\n");
        let n = limits.max_nodes.clamp(16, 1_800);
        let per_group = 60usize;
        let groups = (n / per_group).max(2);
        let mut node_idx = 0usize;
        for g in 0..groups {
            let head = format!("  subgraph G{g}\n");
            if !cap_push_str(&mut fc, &head, max_src / 2) {
                break;
            }
            for _ in 0..per_group {
                if node_idx >= n {
                    break;
                }
                let decl = format!("    n{node_idx}[N{node_idx}]\n");
                if !cap_push_str(&mut fc, &decl, max_src / 2) {
                    break;
                }
                node_idx += 1;
            }
            let _ = cap_push_str(&mut fc, "  end\n", max_src - 8);
        }
        let mut edges = 0usize;
        let max_e = limits.max_edges;
        for i in 0..node_idx.saturating_sub(1) {
            if edges >= max_e {
                break;
            }
            let line = format!("  n{i}-->n{}\n", i + 1);
            if !cap_push_str(&mut fc, &line, max_src) {
                break;
            }
            edges += 1;
            if i + 7 < node_idx && i % 2 == 0 && edges < max_e {
                let hop = format!("  n{i}-.->n{}\n", i + 7);
                if !cap_push_str(&mut fc, &hop, max_src) {
                    break;
                }
                edges += 1;
            }
        }
        out.push(("diagram/mermaid_flowchart", DiagramLanguage::Mermaid, fc));

        // 1b. Mermaid sequenceDiagram with nested blocks and messages.
        let mut seq = String::from("sequenceDiagram\n");
        let p_count = limits.max_nodes.clamp(4, 24);
        for p in 0..p_count {
            let _ = writeln!(seq, "  participant P{p}");
        }
        let max_msgs = limits.max_edges.saturating_sub(32).min(900);
        let depth = limits.max_nesting_depth.clamp(2, 6);
        for d in 0..depth {
            let _ = writeln!(seq, "{}alt Branch {d}", "  ".repeat(d + 1));
        }
        let indent = "  ".repeat(depth + 1);
        for m in 0..max_msgs {
            let a = m % p_count;
            let b = (m + 1) % p_count;
            let line = format!("{indent}P{a}->>P{b}: msg_{m}\n");
            if !cap_push_str(&mut seq, &line, max_src - depth * 12) {
                break;
            }
        }
        for d in (0..depth).rev() {
            let _ = writeln!(seq, "{}end", "  ".repeat(d + 1));
        }
        out.push(("diagram/mermaid_sequence", DiagramLanguage::Mermaid, seq));
    }

    #[cfg(feature = "dot")]
    {
        let mut dot = String::from("digraph Worst {\n  rankdir=LR;\n");
        let n = limits.max_nodes.clamp(16, 1_800);
        let cluster_sz = 60usize;
        let mut idx = 0usize;
        let clusters = (n / cluster_sz).max(2);
        for c in 0..clusters {
            if !cap_push_str(
                &mut dot,
                &format!("  subgraph cluster_{c} {{\n"),
                max_src / 2,
            ) {
                break;
            }
            for _ in 0..cluster_sz {
                if idx >= n {
                    break;
                }
                if !cap_push_str(&mut dot, &format!("    n{idx};\n"), max_src / 2) {
                    break;
                }
                idx += 1;
            }
            let _ = cap_push_str(&mut dot, "  }\n", max_src - 8);
        }
        let max_e = limits.max_edges;
        let mut e = 0usize;
        for i in 0..idx.saturating_sub(1) {
            if e >= max_e {
                break;
            }
            if !cap_push_str(&mut dot, &format!("  n{i}->n{};\n", i + 1), max_src - 4) {
                break;
            }
            e += 1;
            if i + 5 < idx && i % 2 == 0 && e < max_e {
                if !cap_push_str(&mut dot, &format!("  n{i}->n{};\n", i + 5), max_src - 4) {
                    break;
                }
                e += 1;
            }
        }
        dot.push_str("}\n");
        out.push(("diagram/dot_digraph", DiagramLanguage::Dot, dot));
    }

    #[cfg(feature = "dbml")]
    {
        let mut dbml = String::new();
        let mut tables = 0usize;
        let max_tables = limits.max_nodes.min(180).min(limits.max_edges / 5).max(8);
        for t in 0..max_tables {
            let block = format!(
                "Table tbl_{t} {{\n  id int [pk]\n  parent_id int\n  status varchar(32)\n}}\n"
            );
            if !cap_push_str(&mut dbml, &block, max_src - 64) {
                break;
            }
            tables = t + 1;
        }
        for t in 1..tables {
            let r = format!("Ref: tbl_{t}.parent_id > tbl_{}.id\n", t - 1);
            if !cap_push_str(&mut dbml, &r, max_src) {
                break;
            }
        }
        out.push(("diagram/dbml_er", DiagramLanguage::Dbml, dbml));
    }

    #[cfg(feature = "wavedrom")]
    {
        let lanes = limits.max_nodes.clamp(8, 480);
        let max_cycles_budget = (limits.max_nodes.saturating_mul(16) / lanes.max(1)).clamp(8, 32);
        let wave_str = "p.".repeat(max_cycles_budget / 2);
        let mut wd = String::from("{ signal: [\n");
        for i in 0..lanes {
            let line = if i == 0 {
                format!("  {{ name: 'clk_{i}', wave: '{wave_str}', node: '.a.' }},\n")
            } else if i == 1 {
                let data_wave = format!("0{}0", "1".repeat(wave_str.len().saturating_sub(2)));
                format!("  {{ name: 'sig_{i}', wave: '{data_wave}', node: '..b.' }},\n")
            } else if i % 4 == 0 {
                format!("  {{ name: 'clk_{i}', wave: '{wave_str}' }},\n")
            } else {
                let data_wave = format!("0{}0", "1".repeat(wave_str.len().saturating_sub(2)));
                format!("  {{ name: 'sig_{i}', wave: '{data_wave}' }},\n")
            };
            if !cap_push_str(&mut wd, &line, max_src - 64) {
                break;
            }
        }
        wd.push_str("], edge: ['a~>b'] }");
        out.push(("diagram/wavedrom_signal", DiagramLanguage::WaveDrom, wd));

        let mut reg = String::from("{ reg: [\n");
        let fields = limits.max_nodes.clamp(8, 64);
        for i in 0..fields {
            let _ = writeln!(
                reg,
                "  {{ bits: 1, name: 'F{i}', attr: 'RW', type: {} }},",
                (i % 7) + 1
            );
        }
        reg.push_str("], config: { lanes: 4, bits: 64 } }");
        out.push(("diagram/wavedrom_reg", DiagramLanguage::WaveDrom, reg));
    }

    #[cfg(feature = "svgbob")]
    {
        let grid_cols = 18usize;
        let grid_rows = (limits.max_nodes / grid_cols).clamp(2, 24);
        let mut bob = String::new();
        for r in 0..grid_rows {
            // Top border row
            for c in 0..grid_cols {
                if c > 0 {
                    let _ = cap_push_str(&mut bob, "   ", max_src);
                }
                let _ = cap_push_str(&mut bob, "+------+", max_src);
            }
            let _ = cap_push_str(&mut bob, "\n", max_src);
            // Middle label row with horizontal arrows
            for c in 0..grid_cols {
                if c > 0 {
                    let _ = cap_push_str(&mut bob, "-->", max_src);
                }
                let idx = r * grid_cols + c;
                let _ = cap_push_str(&mut bob, &format!("|B{idx:03}  |"), max_src);
            }
            let _ = cap_push_str(&mut bob, "\n", max_src);
            // Bottom border row
            for c in 0..grid_cols {
                if c > 0 {
                    let _ = cap_push_str(&mut bob, "   ", max_src);
                }
                let _ = cap_push_str(&mut bob, "+------+", max_src);
            }
            let _ = cap_push_str(&mut bob, "\n", max_src);
            // Vertical connector row
            if r + 1 < grid_rows {
                for c in 0..grid_cols {
                    if c > 0 {
                        let _ = cap_push_str(&mut bob, "   ", max_src);
                    }
                    let _ = cap_push_str(&mut bob, "   v    ", max_src);
                }
                let _ = cap_push_str(&mut bob, "\n", max_src);
            }
        }
        out.push(("diagram/svgbob_grid", DiagramLanguage::Svgbob, bob));
    }

    #[cfg(feature = "plantuml")]
    {
        let mut puml = String::from("@startuml\ntitle Stress Class Diagram\n");
        let n = limits.max_nodes.clamp(16, 240);
        let per_pkg = 30usize;
        let pkgs = (n / per_pkg).max(2);
        let mut idx = 0usize;
        for p in 0..pkgs {
            if !cap_push_str(&mut puml, &format!("package Pkg{p} {{\n"), max_src - 64) {
                break;
            }
            for _ in 0..per_pkg {
                if idx >= n {
                    break;
                }
                let decl = format!("  class Cls{idx} {{\n    +id: i64\n    +run(): void\n  }}\n");
                if !cap_push_str(&mut puml, &decl, max_src - 64) {
                    break;
                }
                idx += 1;
            }
            let _ = cap_push_str(&mut puml, "}\n", max_src - 16);
        }
        let max_e = limits.max_edges.min(600);
        for (e, i) in (0..idx.saturating_sub(1)).enumerate() {
            if e >= max_e {
                break;
            }
            if !cap_push_str(
                &mut puml,
                &format!("Cls{i} --> Cls{}\n", i + 1),
                max_src - 16,
            ) {
                break;
            }
        }
        puml.push_str("@enduml\n");
        out.push(("diagram/plantuml_class", DiagramLanguage::PlantUml, puml));
    }

    #[cfg(feature = "c4")]
    {
        let mut c4 = String::from("C4Container\n");
        let max_elems = limits.max_nodes.clamp(12, 180);
        let b_count = 6usize;
        let per_b = ((max_elems.saturating_sub(b_count)) / b_count).max(2);
        let mut c_idx = 0usize;
        for b in 0..b_count {
            if !cap_push_str(
                &mut c4,
                &format!("  System_Boundary(b{b}, \"Domain {b}\") {{\n"),
                max_src - 64,
            ) {
                break;
            }
            for _ in 0..per_b {
                let decl = format!(
                    "    Container(c{c_idx}, \"Service {c_idx}\", \"Rust\", \"Handles stage {c_idx}\")\n"
                );
                if !cap_push_str(&mut c4, &decl, max_src - 64) {
                    break;
                }
                c_idx += 1;
            }
            let _ = cap_push_str(&mut c4, "  }\n", max_src - 8);
        }
        let max_rels = limits.max_edges.min(400);
        for (r, i) in (0..c_idx.saturating_sub(1)).enumerate() {
            if r >= max_rels {
                break;
            }
            let rel = format!("  Rel(c{i}, c{}, \"Calls\", \"gRPC\")\n", i + 1);
            if !cap_push_str(&mut c4, &rel, max_src) {
                break;
            }
        }
        out.push(("diagram/c4_containers", DiagramLanguage::C4, c4));
    }

    #[cfg(feature = "d2")]
    {
        let mut d2 = String::from("direction: right\n");
        let total = limits.max_nodes.clamp(16, 260);
        let groups = 6usize;
        let per_group = (total.saturating_sub(groups * 2) / groups).max(2);
        let mut leaf_paths = Vec::new();
        for g in 0..groups {
            let head = format!("grp{g}: Group {g} {{\n  inner{g}: Inner {g} {{\n");
            if !cap_push_str(&mut d2, &head, max_src - 64) {
                break;
            }
            for k in 0..per_group {
                let line = format!("    n{k}: Service {g}-{k}\n");
                if !cap_push_str(&mut d2, &line, max_src - 64) {
                    break;
                }
                leaf_paths.push(format!("grp{g}.inner{g}.n{k}"));
            }
            let _ = cap_push_str(&mut d2, "  }\n}\n", max_src - 16);
        }
        let max_e = limits.max_edges.min(600);
        for (e, i) in (0..leaf_paths.len().saturating_sub(1)).enumerate() {
            if e >= max_e {
                break;
            }
            let edge = format!("{} -> {}: flow\n", leaf_paths[i], leaf_paths[i + 1]);
            if !cap_push_str(&mut d2, &edge, max_src) {
                break;
            }
        }
        out.push(("diagram/d2_containers", DiagramLanguage::D2, d2));
    }

    out
}

/// Builds deterministic near-limit inputs for heavy `SourceFormat` transpilers.
#[cfg(feature = "sources")]
pub fn worst_case_sources(limits: &RenderLimits) -> Vec<(&'static str, SourceFormat, String)> {
    let mut out = Vec::new();
    let max_json = limits.max_json_bytes.saturating_sub(4096).max(8192);
    let max_src = limits.max_diagram_source.saturating_sub(512).max(2048);

    // 1. Cargo metadata JSON near max_nodes / max_edges.
    {
        let n = limits.max_nodes.clamp(16, 1_200);
        let mut pkgs = String::from("[");
        let mut ws = String::from("[");
        let mut resolve = String::from("[");
        for i in 0..n {
            if i > 0 {
                pkgs.push(',');
                resolve.push(',');
            }
            let _ = write!(
                pkgs,
                r#"{{"name":"pkg{i}","version":"0.1.0","id":"ws#pkg{i}@0.1.0"}}"#
            );
            if i < 16 {
                if i > 0 {
                    ws.push(',');
                }
                let _ = write!(ws, r#""ws#pkg{i}@0.1.0""#);
            }
            let mut deps = String::from("[");
            for off in [1usize, 3, 7] {
                if deps.len() > 1 {
                    deps.push(',');
                }
                let _ = write!(deps, r#""ws#pkg{}@0.1.0""#, (i + off) % n);
            }
            deps.push(']');
            let _ = write!(
                resolve,
                r#"{{"id":"ws#pkg{i}@0.1.0","dependencies":{deps}}}"#
            );
            if pkgs.len() + resolve.len() > max_json - 256 {
                break;
            }
        }
        pkgs.push(']');
        ws.push(']');
        resolve.push(']');
        let json = format!(
            r#"{{"packages":{pkgs},"workspace_members":{ws},"resolve":{{"nodes":{resolve}}}}}"#
        );
        out.push(("source/cargo_metadata", SourceFormat::CargoMetadata, json));
    }

    // 2. npm package-lock.json near max_nodes / max_edges.
    {
        let n = limits.max_nodes.clamp(16, 1_200);
        let mut entries = String::from(
            r#""":{"name":"web","version":"1.0.0","dependencies":{"pkg0":"^1.0.0","pkg1":"^1.0.0"}}"#,
        );
        for i in 0..n {
            let next_a = (i + 1) % n;
            let next_b = (i + 5) % n;
            let entry = format!(
                r#","node_modules/pkg{i}":{{"version":"1.0.0","dependencies":{{"pkg{next_a}":"^1.0.0","pkg{next_b}":"^1.0.0"}}}}"#
            );
            if !cap_push_str(&mut entries, &entry, max_json - 128) {
                break;
            }
        }
        let json = format!(
            r#"{{"name":"web","version":"1.0.0","lockfileVersion":3,"packages":{{{entries}}}}}"#
        );
        out.push(("source/package_lock", SourceFormat::PackageLock, json));
    }

    // 3. SQL DDL near max_diagram_source / max_nodes.
    {
        let n = limits.max_nodes.clamp(8, 120);
        let mut sql =
            String::from("CREATE TABLE t0 (id BIGINT PRIMARY KEY, name VARCHAR(64) NOT NULL);\n");
        for i in 1..n {
            let prev = i - 1;
            let stmt = format!(
                "CREATE TABLE t{i} (id BIGINT PRIMARY KEY, parent_id BIGINT NOT NULL REFERENCES t{prev}(id), status VARCHAR(32) NOT NULL);\n"
            );
            if !cap_push_str(&mut sql, &stmt, max_src) {
                break;
            }
        }
        out.push(("source/sql_ddl", SourceFormat::SqlDdl, sql));
    }

    out
}
