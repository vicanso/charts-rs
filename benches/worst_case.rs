use std::hint::black_box;
use std::time::Duration;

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
use charts_rs::{RenderLimits, render_chart_from_json_with_limits};
use criterion::{Criterion, criterion_group, criterion_main};

#[path = "../tests/worst_case_support/mod.rs"]
mod worst_case_support;

fn worst_case_benchmarks(c: &mut Criterion) {
    let limits = RenderLimits::default();
    let mut group = c.benchmark_group("worst_case");
    group.sample_size(10);
    group.warm_up_time(Duration::from_millis(500));

    for (label, chart_type, json) in worst_case_support::worst_case_charts(&limits) {
        group.bench_function(label, |b| {
            b.iter(|| {
                render_chart_from_json_with_limits(
                    black_box(chart_type),
                    black_box(&json),
                    black_box(&limits),
                )
                .unwrap()
            })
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
            group.bench_function(label, |b| {
                b.iter(|| {
                    render_diagram_with_limits(
                        black_box(lang),
                        black_box(&src),
                        black_box(&opts),
                        black_box(&limits),
                    )
                    .unwrap()
                })
            });
        }
    }

    #[cfg(feature = "sources")]
    {
        for (label, fmt, input) in worst_case_support::worst_case_sources(&limits) {
            group.bench_function(label, |b| {
                b.iter(|| {
                    convert_source_with_limits(
                        black_box(fmt),
                        black_box(&input),
                        black_box(&limits),
                    )
                    .unwrap()
                })
            });
        }
    }

    group.finish();
}

criterion_group!(worst_case, worst_case_benchmarks);
criterion_main!(worst_case);
