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

use std::time::{Duration, Instant};

#[cfg(feature = "sources")]
use charts_rs::convert_source_with_limits;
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
use charts_rs::{DiagramRenderOptions, render_diagram_with_limits};
use charts_rs::{RenderLimits, render_chart_from_json_with_limits, render_fingerprint};

#[path = "worst_case_support/mod.rs"]
mod worst_case_support;

fn parse_perf_factor(raw: Option<&str>) -> Result<f64, String> {
    let Some(s) = raw else {
        return Ok(1.0);
    };
    let factor: f64 = s
        .trim()
        .parse()
        .map_err(|e| format!("invalid CHARTS_RS_PERF_FACTOR '{s}': {e}"))?;
    if !factor.is_finite() || factor <= 0.0 {
        return Err(format!(
            "CHARTS_RS_PERF_FACTOR must be finite and > 0, got {s}"
        ));
    }
    Ok(factor)
}

fn perf_factor() -> f64 {
    let raw = std::env::var("CHARTS_RS_PERF_FACTOR").ok();
    parse_perf_factor(raw.as_deref()).unwrap_or_else(|msg| panic!("{msg}"))
}

fn assert_svg_finite(label: &str, svg: &str, max_bytes: usize) {
    assert!(
        svg.starts_with("<svg"),
        "{label}: expected SVG root tag, got prefix {:?}",
        &svg[..svg.len().min(64)]
    );
    assert!(
        svg.len() <= max_bytes,
        "{label}: SVG bytes ({}) exceeded max_svg_bytes ({max_bytes})",
        svg.len()
    );
    assert!(!svg.contains("NaN"), "{label}: SVG contains NaN");
    assert!(!svg.contains("Infinity"), "{label}: SVG contains Infinity");

    let bytes = svg.as_bytes();
    for (idx, win) in bytes.windows(3).enumerate() {
        if win.eq_ignore_ascii_case(b"inf") {
            let prev_alpha = idx
                .checked_sub(1)
                .is_some_and(|p| bytes[p].is_ascii_alphabetic());
            let next_alpha = bytes.get(idx + 3).is_some_and(u8::is_ascii_alphabetic);
            assert!(
                prev_alpha || next_alpha,
                "{label}: SVG contains standalone inf token near byte {idx}: {:?}",
                &svg[idx.saturating_sub(16)..(idx + 16).min(svg.len())]
            );
        }
    }
}

fn run_timed_case<F>(label: &str, budget: Duration, violations: &mut Vec<String>, mut exec: F)
where
    F: FnMut() -> Result<usize, String>,
{
    // Warm up allocator / lazily initialized static tables once before timing.
    let _ = exec().unwrap_or_else(|e| panic!("{label} warm-up failed: {e}"));
    let started = Instant::now();
    let out_bytes = exec().unwrap_or_else(|e| panic!("{label} timed run failed: {e}"));
    let elapsed = started.elapsed();
    let elapsed_ms = elapsed.as_secs_f64() * 1000.0;
    let budget_ms = budget.as_secs_f64() * 1000.0;
    println!(
        "[worst_case] {label:<32} {elapsed_ms:>7.2} ms / {budget_ms:.1} ms ({out_bytes} bytes)"
    );
    if elapsed > budget {
        violations.push(format!(
            "{label}: {elapsed_ms:.2} ms > {budget_ms:.1} ms ({out_bytes} bytes)"
        ));
    }
}

#[test]
fn worst_case_factor_and_fixture_sanity() {
    assert_eq!(parse_perf_factor(None).unwrap(), 1.0);
    assert_eq!(parse_perf_factor(Some("2.0")).unwrap(), 2.0);
    assert!(parse_perf_factor(Some("0")).is_err());
    assert!(parse_perf_factor(Some("-1")).is_err());
    assert!(parse_perf_factor(Some("NaN")).is_err());
    assert!(parse_perf_factor(Some("bad")).is_err());

    let limits = RenderLimits::default();
    let charts = worst_case_support::worst_case_charts(&limits);
    assert_eq!(charts.len(), 9);
    for (label, _, json) in &charts {
        assert!(!json.is_empty(), "{label} is empty");
        assert!(
            json.len() <= limits.max_json_bytes,
            "{label} ({} bytes) exceeds max_json_bytes ({})",
            json.len(),
            limits.max_json_bytes
        );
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
    {
        let diagrams = worst_case_support::worst_case_diagrams(&limits);
        assert!(!diagrams.is_empty());
        for (label, _, src) in &diagrams {
            assert!(!src.is_empty(), "{label} is empty");
            assert!(
                src.len() <= limits.max_diagram_source,
                "{label} ({} bytes) exceeds max_diagram_source ({})",
                src.len(),
                limits.max_diagram_source
            );
        }
    }

    #[cfg(feature = "sources")]
    {
        let sources = worst_case_support::worst_case_sources(&limits);
        assert_eq!(sources.len(), 3);
        for (label, _, input) in &sources {
            assert!(!input.is_empty(), "{label} is empty");
        }
    }

    assert_svg_finite(
        "ok",
        "<svg><text>info infra serif infinite</text></svg>",
        1024,
    );
}

#[test]
#[ignore = "run in release mode with -- --ignored to verify single-core <=100ms worst-case latency budget"]
fn worst_case_all_under_100ms_budget() {
    let limits = RenderLimits::default();
    let budget = Duration::from_secs_f64(0.100 * perf_factor());
    let _ = render_fingerprint();

    let mut violations = Vec::new();
    for (label, chart_type, json) in worst_case_support::worst_case_charts(&limits) {
        run_timed_case(label, budget, &mut violations, || {
            let svg = render_chart_from_json_with_limits(chart_type, &json, &limits)
                .map_err(|e| e.to_string())?;
            assert!(
                svg.len() >= 1024,
                "{label}: rendered suspiciously tiny SVG ({} bytes)",
                svg.len()
            );
            assert_svg_finite(label, &svg, limits.max_svg_bytes);
            Ok(svg.len())
        });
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
    {
        let opts = DiagramRenderOptions::default();
        for (label, lang, src) in worst_case_support::worst_case_diagrams(&limits) {
            run_timed_case(label, budget, &mut violations, || {
                let svg = render_diagram_with_limits(lang, &src, &opts, &limits)
                    .map_err(|e| e.to_string())?;
                assert!(
                    svg.len() >= 1024,
                    "{label}: rendered suspiciously tiny SVG ({} bytes)",
                    svg.len()
                );
                assert_svg_finite(label, &svg, limits.max_svg_bytes);
                Ok(svg.len())
            });
        }
    }

    #[cfg(feature = "sources")]
    {
        for (label, fmt, input) in worst_case_support::worst_case_sources(&limits) {
            run_timed_case(label, budget, &mut violations, || {
                let converted =
                    convert_source_with_limits(fmt, &input, &limits).map_err(|e| e.to_string())?;
                assert!(!converted.source.is_empty(), "{label}: empty output");
                Ok(converted.source.len())
            });
        }
    }

    assert!(
        violations.is_empty(),
        "worst-case latency budget exceeded:\n{}",
        violations.join("\n")
    );
}
