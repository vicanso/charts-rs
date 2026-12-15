use charts_rs::{
    BarChart, DEFAULT_FONT_DATA, Theme, add_font_buffers, add_theme, get_theme, register_geo_json,
    render_fingerprint,
};

fn build_renamed_roboto(target_name: &str) -> Vec<u8> {
    assert_eq!(target_name.len(), "Roboto".len());
    let utf16 = |text: &str| -> Vec<u8> { text.bytes().flat_map(|b| [0, b]).collect() };
    let (from, to) = (utf16("Roboto"), utf16(target_name));
    let mut font = DEFAULT_FONT_DATA.to_vec();
    let count = u16::from_be_bytes([font[4], font[5]]) as usize;
    let name_record = (0..count)
        .map(|i| 12 + i * 16)
        .find(|&rec| &font[rec..rec + 4] == b"name")
        .unwrap();
    let offset =
        u32::from_be_bytes(font[name_record + 8..name_record + 12].try_into().unwrap()) as usize;
    let length =
        u32::from_be_bytes(font[name_record + 12..name_record + 16].try_into().unwrap()) as usize;
    let mut at = offset;
    while at + from.len() <= offset + length {
        if font[at..at + from.len()] == from[..] {
            font[at..at + to.len()].copy_from_slice(&to);
            at += from.len();
        } else {
            at += 1;
        }
    }
    font
}

#[test]
fn render_fingerprint_format_idempotence_and_registry_invalidation() {
    let fp0 = render_fingerprint();
    let (ver, hex) = fp0
        .split_once('-')
        .expect("fingerprint must be `<version>-<16hex>`");
    assert_eq!(ver, env!("CARGO_PKG_VERSION"));
    assert_eq!(hex.len(), 16, "fingerprint hash suffix: {fp0}");
    assert!(
        hex.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
        "expected lowercase hex: {fp0}"
    );
    assert_eq!(
        fp0,
        render_fingerprint(),
        "fingerprint must be deterministic"
    );

    // Mutating theme registry invalidates the fingerprint.
    let mut custom_theme: Theme = (*get_theme("light")).clone();
    custom_theme.background_color = (12, 34, 56).into();
    add_theme("__fp_test_theme", custom_theme.clone());
    let fp1 = render_fingerprint();
    assert_ne!(fp1, fp0);
    assert_eq!(fp1, render_fingerprint());

    // Updating the same theme name with a different color changes it again.
    custom_theme.background_color = (65, 43, 21).into();
    add_theme("__fp_test_theme", custom_theme);
    let fp2 = render_fingerprint();
    assert_ne!(fp2, fp1);

    // Mutating GeoJSON registry invalidates the fingerprint.
    let geo1 = serde_json::json!({
        "type": "FeatureCollection",
        "features": []
    });
    register_geo_json("__fp_test_map", geo1).unwrap();
    let fp3 = render_fingerprint();
    assert_ne!(fp3, fp2);

    let geo2 = serde_json::json!({
        "type": "FeatureCollection",
        "features": [{
            "type": "Feature",
            "properties": {"name": "A"},
            "geometry": {"type": "Polygon", "coordinates": [[[0,0],[1,0],[1,1],[0,0]]]}
        }]
    });
    register_geo_json("__fp_test_map", geo2).unwrap();
    let fp4 = render_fingerprint();
    assert_ne!(fp4, fp3);

    // Mutating font registry invalidates the fingerprint.
    let font_bytes = build_renamed_roboto("FpTest");
    add_font_buffers([font_bytes]).unwrap();
    let fp5 = render_fingerprint();
    assert_ne!(fp5, fp4);
    assert_eq!(fp5, render_fingerprint());

    // Rendered SVG output must never embed the fingerprint or crate version.
    let svg = BarChart::new(
        vec![("A", vec![10.0, 20.0]).into()],
        vec!["x".into(), "y".into()],
    )
    .svg()
    .unwrap();
    assert!(!svg.contains(&fp5));
}
