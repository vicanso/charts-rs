#![no_main]

use charts_rs::{
    DiagramRenderOptions, RenderLimits, SourceFormat, convert_and_render_source_with_limits,
    convert_source_with_limits,
};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(src) = std::str::from_utf8(data) else {
        return;
    };
    let limits = RenderLimits::default();
    let _ = convert_source_with_limits(SourceFormat::CargoMetadata, src, &limits);
    let _ = convert_and_render_source_with_limits(
        SourceFormat::CargoMetadata,
        src,
        &DiagramRenderOptions::default(),
        &limits,
    );
});
