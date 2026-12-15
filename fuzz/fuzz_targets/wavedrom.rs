#![no_main]

use charts_rs::{
    DiagramLanguage, DiagramRenderOptions, RenderLimits, render_diagram_with_limits,
    validate_diagram_with_limits,
};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(src) = std::str::from_utf8(data) else {
        return;
    };
    let limits = RenderLimits::default();
    let _ = validate_diagram_with_limits(DiagramLanguage::WaveDrom, src, &limits);
    let _ = render_diagram_with_limits(
        DiagramLanguage::WaveDrom,
        src,
        &DiagramRenderOptions::default(),
        &limits,
    );
});
