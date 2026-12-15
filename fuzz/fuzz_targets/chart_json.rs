#![no_main]

use charts_rs::{
    RenderLimits, list_chart_types, render_chart_from_json_with_limits,
    validate_chart_json_with_limits,
};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Some((&first, rest)) = data.split_first() else {
        return;
    };
    let Ok(json) = std::str::from_utf8(rest) else {
        return;
    };
    let types = list_chart_types();
    if types.is_empty() {
        return;
    }
    let chart_type = types[(first as usize) % types.len()];
    let limits = RenderLimits::default();
    if json.len() <= limits.max_json_bytes
        && let Ok(val) = serde_json::from_str::<serde_json::Value>(json)
    {
        let _ = validate_chart_json_with_limits(chart_type, &val, &limits);
    }
    let _ = render_chart_from_json_with_limits(chart_type, json, &limits);
});
