#![cfg(feature = "wavedrom")]
mod common;

use charts_rs::{
    Chart, Color, Error, THEME_ANT, THEME_CHALK, THEME_DARK, THEME_GRAFANA, THEME_LIGHT,
    THEME_SHADCN, THEME_SHINE, THEME_VINTAGE, THEME_WALDEN, THEME_WESTEROS, WaveDromChart,
    wavedrom_to_svg, wavedrom_to_svg_with_theme, wavedrom_validate,
};

const ALL_THEMES: [&str; 10] = [
    THEME_LIGHT,
    THEME_DARK,
    THEME_ANT,
    THEME_GRAFANA,
    THEME_VINTAGE,
    THEME_WALDEN,
    THEME_WESTEROS,
    THEME_CHALK,
    THEME_SHINE,
    THEME_SHADCN,
];

fn assert_valid_svg(svg: &str) {
    assert!(svg.starts_with("<svg"), "expected <svg root: {svg}");
    assert!(svg.ends_with("</svg>"), "expected </svg> end: {svg}");
    assert!(!svg.contains("NaN"), "SVG contains NaN: {svg}");
    assert!(!svg.contains("inf"), "SVG contains inf: {svg}");
    assert!(
        !svg.contains("<foreignObject"),
        "pure SVG must not emit foreignObject"
    );
}

fn parse_attr(tag: &str, name: &str) -> Option<String> {
    let needle = format!("{name}=\"");
    let start = tag.find(&needle)? + needle.len();
    let end = tag[start..].find('"')? + start;
    Some(tag[start..end].to_string())
}

fn parse_attr_f32(tag: &str, name: &str) -> Option<f32> {
    parse_attr(tag, name)?.parse::<f32>().ok()
}

fn svg_dimensions(svg: &str) -> (f32, f32) {
    let svg_tag = svg.split('>').next().unwrap();
    (
        parse_attr_f32(svg_tag, "width").unwrap(),
        parse_attr_f32(svg_tag, "height").unwrap(),
    )
}

#[test]
fn wavedrom_all_signal_tokens_edges_groups_and_json5() {
    let src = r#"
    // JSON5 line comment
    {
      /* Multi-line
         block comment */
      signal: [
        { name: 'clk', wave: 'p..P..n..N..', node: '.a..b..c....' },
        { name: "sharp", wave: "lLhH01x.z.|.", phase: 0.25, period: 1 },
        {},
        ['Data Group',
          { name: 'bus', wave: '=23456789...', data: 'A B C D E F G H I', node: '..d...e.....' },
          ['Nested',
            { name: 'pull', wave: '0ud1..0.|.1.', hscale: 1 },
          ],
        ],
      ],
      edge: [
        'a->d start',
        'b~>e delay',
        'c-~d curve',
        'd-|e ortho',
        'a<->c span',
        'd-|->e step',
      ],
      head: { text: 'Full Token Matrix', tick: 0, every: 2 },
      foot: { text: 'Cycle Index', tock: 1, every: 1 },
      config: { hscale: 1.5, skin: 'default' },
    }
    "#;

    wavedrom_validate(src).unwrap();
    let svg = wavedrom_to_svg(src).unwrap();
    assert_valid_svg(&svg);
    for text in [
        "clk",
        "sharp",
        "Data Group",
        "Nested",
        "bus",
        "pull",
        "Full Token Matrix",
        "Cycle Index",
        "start",
        "delay",
        "curve",
        "ortho",
        "span",
        "step",
    ] {
        assert!(svg.contains(text), "missing `{text}` in rendered SVG");
    }

    // Determinism check.
    let svg2 = wavedrom_to_svg(src).unwrap();
    assert_eq!(svg, svg2);
}

#[test]
fn wavedrom_skins_and_data_formats() {
    for skin in ["default", "narrow", "lowkey", "dark"] {
        let src = format!(
            "{{ signal: [{{ name: 'clk', wave: 'p....' }}, {{ name: 'd', wave: '=3=.', data: ['H', 'B', 'T'] }}], config: {{ skin: '{skin}' }} }}"
        );
        let svg = wavedrom_to_svg(&src).unwrap();
        assert_valid_svg(&svg);
        assert!(svg.contains('H'));
        assert!(svg.contains('B'));
        assert!(svg.contains('T'));
    }

    let default_svg = wavedrom_to_svg("{ signal: [{ name: 'c', wave: 'p....' }] }").unwrap();
    let narrow_svg =
        wavedrom_to_svg("{ signal: [{ name: 'c', wave: 'p....' }], config: { skin: 'narrow' } }")
            .unwrap();
    assert!(
        svg_dimensions(&narrow_svg).0 < svg_dimensions(&default_svg).0,
        "narrow skin should produce a narrower canvas"
    );
}

#[test]
fn wavedrom_bitfield_features_and_orientations() {
    let base_src = r##"{
      reg: [
        { bits: 1, name: "EN", attr: "RW", type: 2 },
        { bits: 3, name: "MODE", attr: ["0:idle", "1:run"], type: 3 },
        { bits: 4, name: "DIV", type: "#fde68a", rotate: -45 },
        { bits: 8, name: 0, attr: "resv" },
        { bits: 16, name: "ADDR", attr: "Base", type: 5 }
      ],
      config: {
        bits: 32,
        lanes: 2,
        hspace: 680,
        vspace: 85,
        fontsize: 13,
        hflip: false,
        vflip: false,
        compact: false,
        label: { left: ["Hi", "Lo"], right: ["MSB", "LSB"] }
      }
    }"##;

    wavedrom_validate(base_src).unwrap();
    let svg = wavedrom_to_svg(base_src).unwrap();
    assert_valid_svg(&svg);
    for text in [
        "EN", "MODE", "DIV", "ADDR", "RW", "0:idle", "1:run", "Hi", "Lo", "MSB", "LSB",
    ] {
        assert!(svg.contains(text), "missing `{text}` in bitfield SVG");
    }
    assert!(svg.contains("rotate(-45"));

    // Verify compact, hflip, and vflip alter layout cleanly without breaking SVG.
    let compact_src = r#"{
      reg: [
        { bits: 8, name: "B0", type: 1 },
        { bits: 8, name: "B1", type: 2 },
        { bits: 8, name: "B2", type: 3 },
        { bits: 8, name: "B3", type: 4 }
      ],
      config: { bits: 32, lanes: 2, compact: true, hflip: true, vflip: true }
    }"#;
    let compact_svg = wavedrom_to_svg(compact_src).unwrap();
    assert_valid_svg(&compact_svg);
    assert!(
        svg_dimensions(&compact_svg).1 < svg_dimensions(&svg).1,
        "compact bitfield should be shorter than spacious multi-attr bitfield"
    );

    // Explicit geometry checks for hflip / vflip bit and lane placement.
    let text_pos = |doc: &str, needle: &str| -> (f32, f32) {
        let pat = format!("\n{needle}\n</text>");
        let idx = doc
            .find(&pat)
            .unwrap_or_else(|| panic!("missing `{needle}`"));
        let tag_start = doc[..idx].rfind("<text ").unwrap();
        let tag = &doc[tag_start..idx];
        (
            parse_attr_f32(tag, "x").unwrap(),
            parse_attr_f32(tag, "y").unwrap(),
        )
    };
    let normal_2lane = wavedrom_to_svg(
        "{ reg: [{ bits: 8, name: 'LO' }, { bits: 8, name: 'HI' }], config: { bits: 16, lanes: 2 } }",
    )
    .unwrap();
    let (x_lo, y_lo) = text_pos(&normal_2lane, "LO");
    let (x_hi, y_hi) = text_pos(&normal_2lane, "HI");
    assert!(y_hi < y_lo, "default vflip=false puts MSB lane HI above LO");
    assert_eq!(x_lo, x_hi);

    let vflip_2lane = wavedrom_to_svg(
        "{ reg: [{ bits: 8, name: 'LO' }, { bits: 8, name: 'HI' }], config: { bits: 16, lanes: 2, vflip: true } }",
    )
    .unwrap();
    let (_, y_lo_vf) = text_pos(&vflip_2lane, "LO");
    let (_, y_hi_vf) = text_pos(&vflip_2lane, "HI");
    assert!(y_lo_vf < y_hi_vf, "vflip=true puts LSB lane LO above HI");

    let normal_1lane = wavedrom_to_svg(
        "{ reg: [{ bits: 4, name: 'A' }, { bits: 4, name: 'B' }], config: { bits: 8 } }",
    )
    .unwrap();
    let (xa, _) = text_pos(&normal_1lane, "A");
    let (xb, _) = text_pos(&normal_1lane, "B");
    assert!(xb < xa, "default hflip=false puts MSB B left of LSB A");

    let hflip_1lane = wavedrom_to_svg(
        "{ reg: [{ bits: 4, name: 'A' }, { bits: 4, name: 'B' }], config: { bits: 8, hflip: true } }",
    )
    .unwrap();
    let (xa_hf, _) = text_pos(&hflip_1lane, "A");
    let (xb_hf, _) = text_pos(&hflip_1lane, "B");
    assert!(xa_hf < xb_hf, "hflip=true puts LSB A left of MSB B");

    // Leading `.` blank lead-in + Unicode label rendering.
    let lead_dot_svg =
        wavedrom_to_svg("{ signal: [{ name: '时钟', wave: '..=.', data: ['Δt'] }] }").unwrap();
    assert_valid_svg(&lead_dot_svg);
    assert!(lead_dot_svg.contains("时钟"));
    assert!(lead_dot_svg.contains("Δt"));
    // Leading blank should only emit 1 polygon for `=.` (not for `..`).
    assert_eq!(lead_dot_svg.matches("<polygon").count(), 1);
}

#[test]
fn wavedrom_all_ten_themes_sketch_scaling_and_raster() {
    let signal_src = r#"{
      signal: [
        { name: "clk", wave: "p....", node: ".a..." },
        { name: "req", wave: "01.0.", node: "..b.." },
        { name: "dat", wave: "x23=x", data: ["HDR", "PAY", "CRC"] }
      ],
      edge: ["a->b valid"],
      head: { text: "Themed Wave", tick: 0 }
    }"#;
    let reg_src = r#"{
      reg: [
        { bits: 4, name: "OP", type: 2, attr: "cmd" },
        { bits: 4, name: "RD", type: 4, attr: "dest" },
        { bits: 8, name: 0, attr: "reserved" }
      ],
      config: { bits: 16, lanes: 2 }
    }"#;

    let mut light_sig = String::new();
    let mut dark_sig = String::new();
    for theme in ALL_THEMES {
        let s_svg = wavedrom_to_svg_with_theme(signal_src, theme).unwrap();
        let r_svg = wavedrom_to_svg_with_theme(reg_src, theme).unwrap();
        assert_valid_svg(&s_svg);
        assert_valid_svg(&r_svg);
        if theme == THEME_LIGHT {
            light_sig = s_svg;
        } else if theme == THEME_DARK {
            dark_sig = s_svg;
        }
    }
    assert_ne!(light_sig, dark_sig);

    // Chart trait, from_json, sketch, viewBox scaling, custom background, allow_links default.
    let chart = WaveDromChart::from_json(
        r#"{"source":"{ signal: [{ name: 'clk', wave: 'p...' }] }","width":480,"height":180,"sketch":true,"compact":true,"title_text":"Custom Title"}"#,
    )
    .unwrap();
    assert!(!chart.allow_links);
    let boxed: Box<dyn Chart> = Box::new(chart.clone());
    let sketch_svg1 = boxed.svg().unwrap();
    let sketch_svg2 = chart.svg().unwrap();
    assert_eq!(sketch_svg1, sketch_svg2);
    assert_valid_svg(&sketch_svg1);
    assert!(sketch_svg1.contains("viewBox="));
    assert!(sketch_svg1.contains("Custom Title"));

    let mut custom_bg = WaveDromChart::new(signal_src);
    custom_bg.background_color = Color::from((245, 248, 255));
    let bg_svg = custom_bg.svg().unwrap();
    assert_valid_svg(&bg_svg);

    #[cfg(feature = "image-encoder")]
    {
        let png = charts_rs::svg_to_png(&bg_svg).unwrap();
        assert!(png.starts_with(b"\x89PNG"));
        let reg_svg = wavedrom_to_svg(reg_src).unwrap();
        let reg_png = charts_rs::svg_to_png(&reg_svg).unwrap();
        assert!(reg_png.starts_with(b"\x89PNG"));
    }
}

#[test]
fn wavedrom_snapshots() {
    let axi_svg =
        WaveDromChart::from_json(include_str!("../asset/wavedrom_chart/axi_handshake.json"))
            .unwrap()
            .svg()
            .unwrap();
    assert_valid_svg(&axi_svg);
    common::assert_snapshot!("wavedrom_chart/axi_handshake.svg", axi_svg);

    let csr_svg =
        WaveDromChart::from_json(include_str!("../asset/wavedrom_chart/csr_bitfield.json"))
            .unwrap()
            .svg()
            .unwrap();
    assert_valid_svg(&csr_svg);
    common::assert_snapshot!("wavedrom_chart/csr_bitfield.svg", csr_svg);
}

#[test]
fn wavedrom_fifty_plus_realistic_llm_fixtures() {
    let fixtures: &[(&str, &str)] = &[
        // 1. SPI Mode 0
        (
            "spi_mode0",
            r#"{ signal: [
            { name: "CS_n", wave: "10........1" },
            { name: "SCLK", wave: "0.p.......0" },
            { name: "MOSI", wave: "x.========x", data: ["D7","D6","D5","D4","D3","D2","D1","D0"] },
            { name: "MISO", wave: "z.========z", data: ["Q7","Q6","Q5","Q4","Q3","Q2","Q1","Q0"] },
        ], head: { text: "SPI Mode 0", tick: 0 } }"#,
        ),
        // 2. SPI Mode 3
        (
            "spi_mode3",
            r#"{ signal: [
            { name: 'CS_n', wave: '10........1' },
            { name: 'SCLK', wave: '1.n.......1' },
            { name: 'MOSI', wave: 'x.=.......x', data: ['0xA5'] },
        ] }"#,
        ),
        // 3. I2C transaction with pull-ups
        (
            "i2c_write",
            r#"{ signal: [
            { name: 'SCL', wave: 'u.p.......u' },
            { name: 'SDA', wave: 'u0=..0=..0u', data: ['ADDR', 'ACK'] },
        ] }"#,
        ),
        // 4. UART 8N1
        (
            "uart_8n1",
            r#"{ signal: [
            { name: "TX", wave: "10========1", data: "b0 b1 b2 b3 b4 b5 b6 b7" },
            { name: "STATE", wave: "234.......5", data: ["IDLE", "START", "DATA", "STOP"] },
        ] }"#,
        ),
        // 5. AXI4-Lite Read
        (
            "axi_read",
            r#"{ signal: [
            { name: "ACLK", wave: "p.....", node: ".a.b.." },
            ["AR", { name: "ARVALID", wave: "01.0.." }, { name: "ARREADY", wave: "0.10.." }, { name: "ARADDR", wave: "x3.x..", data: ["0x10"] }],
            ["R",  { name: "RVALID", wave: "0...10" }, { name: "RREADY", wave: "1....." }, { name: "RDATA", wave: "x...4x", data: ["0xCAFE"] }],
        ], edge: ["a~>b read"] }"#,
        ),
        // 6. AXI4 Burst Read with gap
        (
            "axi_burst",
            r#"{ signal: [
            { name: "ACLK", wave: "p..|..p." },
            { name: "RVALID", wave: "01.|..0." },
            { name: "RLAST", wave: "0..|..10" },
            { name: "RDATA", wave: "x23|45x.", data: ["D0","D1","D6","D7"] },
        ] }"#,
        ),
        // 7. Wishbone B4
        (
            "wishbone",
            r#"{ signal: [
            { name: "CLK_I", wave: "p....." },
            { name: "CYC_O", wave: "01..0." },
            { name: "STB_O", wave: "01..0." },
            { name: "ACK_I", wave: "0..10." },
            { name: "DAT_I", wave: "z..3z.", data: ["0x42"] },
        ] }"#,
        ),
        // 8. APB3 setup + access
        (
            "apb3",
            r#"{ signal: [
            { name: "PCLK", wave: "P....." },
            { name: "PSEL", wave: "01...0" },
            { name: "PENABLE", wave: "0.1..0" },
            { name: "PREADY", wave: "0..010" },
            { name: "PRDATA", wave: "x...4x", data: ["DATA"] },
        ] }"#,
        ),
        // 9. AHB-Lite pipelined
        (
            "ahb_lite",
            r#"{ signal: [
            { name: "HCLK", wave: "p.....", node: ".a.b.." },
            { name: "HADDR", wave: "x234x.", data: ["A0", "A1", "A2"] },
            { name: "HWDATA", wave: "x.234x", data: ["D0", "D1", "D2"] },
            { name: "HREADY", wave: "1....." },
        ], edge: ["a->b pipe"] }"#,
        ),
        // 10. RISC-V 5-stage pipeline
        (
            "riscv_pipe",
            r#"{ signal: [
            { name: "CLK", wave: "p......" },
            { name: "IF", wave: "=2345..", data: ["ADD","LW","NOP","BEQ"] },
            { name: "ID", wave: ".=2345.", data: ["ADD","LW","NOP","BEQ"] },
            { name: "EX", wave: "..=2x45", data: ["ADD","LW","BEQ"] },
            { name: "WB", wave: "....=25", data: ["ADD","LW","BEQ"] },
        ] }"#,
        ),
        // 11. FIFO write/read
        (
            "fifo_rw",
            r#"{ signal: [
            { name: "clk", wave: "p..|..p" },
            { name: "wr_en", wave: "01.|.0." },
            { name: "rd_en", wave: "0..|.10" },
            { name: "empty", wave: "10.|..1" },
            { name: "full", wave: "0..|10." },
        ] }"#,
        ),
        // 12. Async reset + phase
        (
            "async_rst",
            r#"{ signal: [
            { name: "clk", wave: "p.....", phase: 0.5 },
            { name: "rst_n", wave: "0.1..." },
            { name: "q", wave: "0..101" },
        ] }"#,
        ),
        // 13. DDR dual-edge sampling
        (
            "ddr_io",
            r#"{ signal: [
            { name: "DQS", wave: "p...", period: 2 },
            { name: "DQ", wave: "x234567x", data: "B0 B1 B2 B3 B4 B5" },
        ] }"#,
        ),
        // 14. Clock dividers
        (
            "clk_div",
            r#"{ signal: [
            { name: "clk", wave: "p......." },
            { name: "div2", wave: "p...", period: 2 },
            { name: "div4", wave: "p.", period: 4 },
        ] }"#,
        ),
        // 15. CDC 2-FF synchronizer
        (
            "cdc_sync",
            r#"{ signal: [
            { name: "src_clk", wave: "p....." },
            { name: "src_sig", wave: "01.0.." },
            { name: "dst_clk", wave: "p.....", phase: 0.35 },
            { name: "ff1", wave: "0.x1.0" },
            { name: "ff2", wave: "0..1.0" },
        ] }"#,
        ),
        // 16. SDRAM command sequence
        (
            "sdram_read",
            r#"{ signal: [
            { name: "CK", wave: "p..|..p." },
            { name: "CMD", wave: "2.3|4.5.", data: ["ACT","RD","NOP","PRE"] },
            { name: "DQ", wave: "z..|345z", data: ["D0","D1","D2"] },
        ], head: { tick: 0, every: 2 } }"#,
        ),
        // 17. PCIe TLP framing
        (
            "pcie_tlp",
            r#"{ signal: [
            { name: "PCLK", wave: "p......" },
            { name: "TX_VALID", wave: "01...0." },
            { name: "TX_DATA", wave: "z2334z.", data: ["HDR0","PAY0","PAY1","ECRC"] },
        ] }"#,
        ),
        // 18. PWM deadtime
        (
            "pwm_deadtime",
            r#"{ signal: [
            { name: "PWM_H", wave: "01..0...", node: "....a..." },
            { name: "PWM_L", wave: "10...1.0", node: ".....b.." },
        ], edge: ["a<->b t_dead"] }"#,
        ),
        // 19. JTAG TAP
        (
            "jtag_tap",
            r#"{ signal: [
            { name: "TCK", wave: "p......" },
            { name: "TMS", wave: "1011001" },
            { name: "TDI", wave: "x====xx", data: ["0","1","0","1"] },
            { name: "TDO", wave: "z..===z", data: ["1","1","0"] },
        ] }"#,
        ),
        // 20. CAN Bus frame
        (
            "can_frame",
            r#"{ signal: [
            { name: "CAN_H", wave: "10234561", data: ["ID","CTRL","DATA","CRC","ACK"] },
            { name: "CAN_L", wave: "01234560", data: ["ID","CTRL","DATA","CRC","ACK"] },
        ] }"#,
        ),
        // 21. MDIO read
        (
            "mdio_read",
            r#"{ signal: [
            { name: "MDC", wave: "p......" },
            { name: "MDIO", wave: "1234z51", data: ["ST","OP","PHY","DATA"] },
        ] }"#,
        ),
        // 22. QSPI quad IO
        (
            "qspi_quad",
            r#"{ signal: [
            { name: "CS#", wave: "10.....1" },
            { name: "SCLK", wave: "0p.....0" },
            ["Quad IO",
              { name: "IO0", wave: "z2345z..", data: "C0 A0 D0 D4" },
              { name: "IO1", wave: "z.345z..", data: "A1 D1 D5" },
              { name: "IO2", wave: "z.345z..", data: "A2 D2 D6" },
              { name: "IO3", wave: "z.345z..", data: "A3 D3 D7" },
            ],
        ] }"#,
        ),
        // 23. I2S audio
        (
            "i2s_audio",
            r#"{ signal: [
            { name: "BCLK", wave: "p..|..p." },
            { name: "LRCLK", wave: "0..|..1." },
            { name: "SDATA", wave: "x2.|.3x.", data: ["Left","Right"] },
        ] }"#,
        ),
        // 24. DMA req/ack edges
        (
            "dma_req_ack",
            r#"{ signal: [
            { name: "req", wave: "01..0.", node: ".a..b." },
            { name: "ack", wave: "0.1.0.", node: "..c.d." },
            { name: "done", wave: "0...10", node: "....e." },
        ], edge: ["a-|>c grant", "c-|d hold", "d<->e done"] }"#,
        ),
        // 25. Debouncer
        (
            "debouncer",
            r#"{ signal: [
            { name: "btn_raw", wave: "010101...", node: ".a......." },
            { name: "btn_out", wave: "0.....1..", node: "......b.." },
        ], edge: ["a~>b 10ms"] }"#,
        ),
        // 26. Interrupt controller
        (
            "irq_ctrl",
            r#"{ signal: [
            { name: "irq_edge", wave: "lH..L.l" },
            { name: "irq_lvl",  wave: "0h..l.0" },
        ] }"#,
        ),
        // 27. Cache miss fill
        (
            "cache_miss",
            r#"{ signal: [
            { name: "clk", wave: "p......" },
            { name: "hit", wave: "0.0..1." },
            { name: "mem_req", wave: "01.0..." },
            { name: "line", wave: "x2345..", data: ["W0","W1","W2","W3"] },
        ] }"#,
        ),
        // 28. PLL lock
        (
            "pll_lock",
            r#"{ signal: [
            { name: "ref_clk", wave: "p.|..p." },
            { name: "lock", wave: "0.|..1." },
            { name: "out_clk", wave: "x.|..p." },
        ] }"#,
        ),
        // 29. Narrow skin watchdog
        (
            "wdt_narrow",
            r#"{ signal: [
            { name: "clk", wave: "p......." },
            { name: "kick", wave: "010..10." },
            { name: "rst", wave: "1......." },
        ], config: { skin: "narrow" }, head: { tick: 0, every: 2 } }"#,
        ),
        // 30. Lowkey skin
        (
            "lowkey_bus",
            r#"{ signal: [
            { name: "clk", wave: "p....." },
            { name: "addr", wave: "=234=.", data: ["00","04","08","0C","10"] },
        ], config: { skin: "lowkey" }, foot: { text: "Lowkey Print", tock: 0 } }"#,
        ),
        // 31. Dark skin
        (
            "dark_skin_wave",
            r#"{ signal: [
            { name: "clk", wave: "P....." },
            { name: "valid", wave: "01..0." },
            { name: "data", wave: "z4..z.", data: ["PKT"] },
        ], config: { skin: "dark", hscale: 1.5 } }"#,
        ),
        // 32. Negative phase lead
        (
            "neg_phase",
            r#"{ signal: [
            { name: "clk", wave: "p.....", phase: -0.25 },
            { name: "sig", wave: "010101", phase: 0.25 },
        ] }"#,
        ),
        // 33. Ethernet RMII
        (
            "rmii_tx",
            r#"{ signal: [
            { name: "REF_CLK", wave: "p......" },
            { name: "TX_EN",   wave: "01....0" },
            { name: "TXD",     wave: "x22345x", data: ["55","55","D5","DA","SA"] },
        ] }"#,
        ),
        // 34. Flash busy poll
        (
            "flash_poll",
            r#"{ signal: [
            { name: "CS#", wave: "10..10..1" },
            { name: "STATUS", wave: "x2..x3..x", data: ["BUSY", "READY"] },
        ] }"#,
        ),
        // 35. Heavy JSON5 timing fixture
        (
            "json5_timing",
            r#"
        // Clock & Reset sequence
        {
          signal: [
            { name: 'clk', wave: 'p.....', node: '.a..b.', },
            { name: 'rst', wave: '01....', },
            { name: 'dat', wave: 'x=23=x', data: ['H', 'B', 'T', 'F',], node: '..c.d.', },
          ],
          edge: [
            'a->c t_su',
            'b<-d t_hold',
          ],
          head: { text: 'JSON5 Timing', tick: +0, every: 1, },
          config: { hscale: 1.25, },
        }"#,
        ),
        // 36. RISC-V R-type
        (
            "riscv_r_type",
            r#"{ reg: [
            { bits: 7, name: "opcode", attr: "OP", type: 2 },
            { bits: 5, name: "rd", attr: "dest", type: 3 },
            { bits: 3, name: "funct3", type: 4 },
            { bits: 5, name: "rs1", type: 5 },
            { bits: 5, name: "rs2", type: 5 },
            { bits: 7, name: "funct7", type: 6 },
        ], config: { bits: 32, lanes: 1 } }"#,
        ),
        // 37. RISC-V I-type
        (
            "riscv_i_type",
            r#"{ reg: [
            { bits: 7, name: "opcode", type: 2 },
            { bits: 5, name: "rd", type: 3 },
            { bits: 3, name: "funct3", type: 4 },
            { bits: 5, name: "rs1", type: 5 },
            { bits: 12, name: "imm[11:0]", attr: "signed", type: 7 },
        ] }"#,
        ),
        // 38. RISC-V B-type
        (
            "riscv_b_type",
            r#"{ reg: [
            { bits: 7, name: "opcode", type: 2 },
            { bits: 1, name: "imm[11]", rotate: -90, type: 7 },
            { bits: 4, name: "imm[4:1]", type: 7 },
            { bits: 3, name: "funct3", type: 4 },
            { bits: 5, name: "rs1", type: 5 },
            { bits: 5, name: "rs2", type: 5 },
            { bits: 6, name: "imm[10:5]", type: 7 },
            { bits: 1, name: "imm[12]", rotate: -90, type: 7 },
        ] }"#,
        ),
        // 39. ARM CPSR flags
        (
            "arm_cpsr",
            r#"{ reg: [
            { bits: 5, name: "M[4:0]", attr: "Mode", type: 4 },
            { bits: 1, name: "T", rotate: -90 },
            { bits: 1, name: "F", rotate: -90 },
            { bits: 1, name: "I", rotate: -90 },
            { bits: 1, name: "A", rotate: -90 },
            { bits: 1, name: "E", rotate: -90 },
            { bits: 18, name: 0, attr: "reserved" },
            { bits: 1, name: "V", rotate: -90, type: 2 },
            { bits: 1, name: "C", rotate: -90, type: 3 },
            { bits: 1, name: "Z", rotate: -90, type: 3 },
            { bits: 1, name: "N", rotate: -90, type: 2 },
        ], config: { bits: 32, lanes: 2 } }"#,
        ),
        // 40. x86 RFLAGS 64-bit
        (
            "x86_rflags",
            r#"{ reg: [
            { bits: 1, name: "CF", rotate: -90, type: 2 },
            { bits: 1, name: 0 },
            { bits: 1, name: "PF", rotate: -90, type: 2 },
            { bits: 1, name: 0 },
            { bits: 1, name: "AF", rotate: -90, type: 2 },
            { bits: 1, name: 0 },
            { bits: 1, name: "ZF", rotate: -90, type: 2 },
            { bits: 1, name: "SF", rotate: -90, type: 2 },
            { bits: 1, name: "TF", rotate: -90, type: 4 },
            { bits: 1, name: "IF", rotate: -90, type: 4 },
            { bits: 1, name: "DF", rotate: -90, type: 4 },
            { bits: 1, name: "OF", rotate: -90, type: 2 },
            { bits: 2, name: "IOPL", type: 5 },
            { bits: 18, name: 0 },
            { bits: 32, name: "Reserved (63:32)" },
        ], config: { bits: 64, lanes: 2, compact: true } }"#,
        ),
        // 41. Cortex-M NVIC
        (
            "nvic_iser",
            r#"{ reg: [
            { bits: 16, name: "SETENA[15:0]", attr: "RW1S", type: 4 },
            { bits: 16, name: "SETENA[31:16]", attr: "RW1S", type: 4 },
        ], config: { bits: 32, lanes: 2 } }"#,
        ),
        // 42. UART LCR 8-bit
        (
            "uart_lcr",
            r#"{ reg: [
            { bits: 2, name: "WLS", attr: ["5..8 bits"], type: 3 },
            { bits: 1, name: "STB", attr: "Stop", type: 4 },
            { bits: 1, name: "PEN", attr: "Parity", type: 5 },
            { bits: 1, name: "EPS", type: 5 },
            { bits: 1, name: "SP", type: 5 },
            { bits: 1, name: "BC", type: 6 },
            { bits: 1, name: "DLAB", attr: "Divisor Latch", type: 2 },
        ], config: { bits: 8, lanes: 1, hspace: 560 } }"#,
        ),
        // 43. SPI CR1 16-bit
        (
            "spi_cr1",
            r#"{ reg: [
            { bits: 1, name: "CPHA", type: 2 },
            { bits: 1, name: "CPOL", type: 2 },
            { bits: 1, name: "MSTR", type: 3 },
            { bits: 3, name: "BR[2:0]", attr: "Baud", type: 4 },
            { bits: 1, name: "SPE", type: 5 },
            { bits: 1, name: "LSBFIRST", type: 6 },
            { bits: 8, name: "CFG_HI", type: 7 },
        ], config: { bits: 16, lanes: 1 } }"#,
        ),
        // 44. I2C SR1 padded
        (
            "i2c_sr1",
            r#"{ reg: [
            { bits: 1, name: "SB", type: 3 },
            { bits: 1, name: "ADDR", type: 3 },
            { bits: 1, name: "BTF", type: 4 },
            { bits: 5, name: "ERR", type: 1 },
        ], config: { bits: 16, lanes: 1 } }"#,
        ),
        // 45. IEEE 754 f32
        (
            "ieee754_f32",
            r#"{ reg: [
            { bits: 23, name: "Fraction (Mantissa)", attr: "23 bits", type: 4 },
            { bits: 8,  name: "Exponent", attr: "8 bits", type: 3 },
            { bits: 1,  name: "S", attr: "Sign", type: 2 },
        ], config: { bits: 32, lanes: 1, hspace: 760 } }"#,
        ),
        // 46. IEEE 754 f64
        (
            "ieee754_f64",
            r#"{ reg: [
            { bits: 52, name: "Mantissa", attr: "52 bits", type: 4 },
            { bits: 11, name: "Exponent", attr: "11 bits", type: 3 },
            { bits: 1,  name: "Sign", type: 2 },
        ], config: { bits: 64, lanes: 2, label: { left: ["HI", "LO"] } } }"#,
        ),
        // 47. IPv4 header
        (
            "ipv4_hdr",
            r#"{ reg: [
            { bits: 4, name: "Ver", type: 2 },
            { bits: 4, name: "IHL", type: 3 },
            { bits: 8, name: "ToS", type: 4 },
            { bits: 16, name: "Total Length", type: 5 },
            { bits: 16, name: "Identification", type: 6 },
            { bits: 3, name: "Flags", type: 7 },
            { bits: 13, name: "Fragment Offset", type: 8 },
        ], config: { bits: 64, lanes: 2, hflip: true, vflip: true, compact: true } }"#,
        ),
        // 48. TCP flags
        (
            "tcp_flags",
            r#"{ reg: [
            { bits: 16, name: "Source Port", type: 4 },
            { bits: 16, name: "Dest Port", type: 5 },
        ], config: { bits: 32, lanes: 2, hflip: true, vflip: true } }"#,
        ),
        // 49. Ethernet header
        (
            "eth_hdr",
            r#"{ reg: [
            { bits: 16, name: "EtherType", type: 3 },
            { bits: 16, name: "VLAN Tag", type: 4 },
        ], config: { bits: 32, lanes: 1, hflip: true } }"#,
        ),
        // 50. USB token packet
        (
            "usb_token",
            r#"{ reg: [
            { bits: 8, name: "PID", type: 2 },
            { bits: 7, name: "ADDR", type: 3 },
            { bits: 4, name: "ENDP", type: 4 },
            { bits: 5, name: "CRC5", type: 5 },
        ], config: { bits: 24, hflip: true } }"#,
        ),
        // 51. CAN standard frame
        (
            "can_id",
            r#"{ reg: [
            { bits: 4, name: "DLC", type: 5 },
            { bits: 1, name: "r0" },
            { bits: 1, name: "IDE", type: 3 },
            { bits: 1, name: "RTR", type: 2 },
            { bits: 11, name: "Identifier", type: 4 },
        ], config: { bits: 18, lanes: 1 } }"#,
        ),
        // 52. PCIe Command/Status
        (
            "pcie_cmd_sts",
            r#"{ reg: [
            { bits: 1, name: "IO", type: 3 },
            { bits: 1, name: "MEM", type: 3 },
            { bits: 1, name: "BM", type: 3 },
            { bits: 13, name: "CMD_MISC", type: 4 },
            { bits: 16, name: "STATUS", type: 5 },
        ], config: { bits: 32, lanes: 2 } }"#,
        ),
        // 53. RISC-V mstatus
        (
            "riscv_mstatus",
            r#"{ reg: [
            { bits: 3, name: 0 },
            { bits: 1, name: "MIE", type: 2, rotate: -90 },
            { bits: 3, name: 0 },
            { bits: 1, name: "MPIE", type: 3, rotate: -90 },
            { bits: 3, name: 0 },
            { bits: 2, name: "MPP", type: 4 },
            { bits: 2, name: "FS", type: 5 },
            { bits: 17, name: "WPRI" },
        ], config: { bits: 32, lanes: 2, label: { left: ["[31:16]", "[15:0]"], right: ["CSR", "0x300"] } } }"#,
        ),
        // 54. Sv32 PTE with CSS colors
        (
            "sv32_pte",
            r##"{ reg: [
            { bits: 1, name: "V", type: "#bbf7d0" },
            { bits: 1, name: "R", type: "#bfdbfe" },
            { bits: 1, name: "W", type: "#bfdbfe" },
            { bits: 1, name: "X", type: "#bfdbfe" },
            { bits: 1, name: "U", type: "#fde68a" },
            { bits: 1, name: "G", type: "#fde68a" },
            { bits: 1, name: "A", type: "#ddd6fe" },
            { bits: 1, name: "D", type: "#ddd6fe" },
            { bits: 2, name: "RSW" },
            { bits: 22, name: "PPN[1:0]", type: "lightblue" },
        ], config: { bits: 32, lanes: 1, hspace: 800 } }"##,
        ),
        // 55. JSON5-heavy bitfield with hex bits & comments
        (
            "json5_bitfield",
            r#"
        /* Register map in JSON5 */
        {
          reg: [
            { bits: 0x4, name: 'NIB_LO', attr: 'RO', type: 2, },
            { bits: 0x4, name: 'NIB_HI', attr: 'RW', type: 4, },
            { bits: 0x8, name: 0, attr: 'unused', },
          ],
          config: {
            bits: 0x10,
            lanes: 1,
            hspace: 520.,
            vspace: 76,
            fontsize: 13,
            compact: false,
          },
        }"#,
        ),
    ];

    assert!(
        fixtures.len() >= 50,
        "must test at least 50 realistic fixtures"
    );

    let mut passed = 0usize;
    for (name, src) in fixtures {
        let svg = wavedrom_to_svg(src)
            .unwrap_or_else(|e| panic!("fixture `{name}` failed to render: {e}"));
        assert_valid_svg(&svg);
        #[cfg(feature = "image-encoder")]
        {
            let png = charts_rs::svg_to_png(&svg)
                .unwrap_or_else(|e| panic!("fixture `{name}` failed SVG->PNG: {e}"));
            assert!(png.starts_with(b"\x89PNG"));
        }
        passed += 1;
    }
    assert_eq!(passed, fixtures.len());
}

#[test]
fn wavedrom_structured_errors_and_line_numbers() {
    let assert_diag = |src: &str, expected_code: &str, expected_line: Option<usize>| {
        let err = wavedrom_validate(src).expect_err("expected validation failure");
        let render_err = wavedrom_to_svg(src).expect_err("expected render failure");
        assert_eq!(err.code(), render_err.code());
        match err {
            Error::Diagram {
                language,
                line,
                code,
                message,
                suggestion,
            } => {
                assert_eq!(language, "wavedrom");
                assert_eq!(code, expected_code, "msg: {message}");
                assert_eq!(line, expected_line, "msg: {message}");
                assert!(
                    suggestion.as_ref().is_some_and(|s| !s.is_empty()),
                    "missing suggestion for {code}: {message}"
                );
            }
            other => panic!("expected Error::Diagram, got {other:?}"),
        }
    };

    // Empty / comment-only
    assert_diag("", "empty_input", None);
    assert_diag(
        "  \n  // only comments\n  /* block */  ",
        "empty_input",
        None,
    );

    // JSON5 syntax errors with exact 1-based line numbers
    assert_diag(
        "{\n  signal: [\n    { name: 'clk'\n",
        "syntax_error",
        Some(3),
    );
    assert_diag(
        "{\n  /* unterminated\n  signal: []\n}",
        "syntax_error",
        Some(2),
    );
    assert_diag(
        "{\n  signal: [\n    { name: 'unterminated }\n  ]\n}",
        "syntax_error",
        Some(3),
    );
    assert_diag(
        "{\n  signal: [{ name: 'a', wave: '0' }]\n} trailing",
        "syntax_error",
        Some(3),
    );
    assert_diag(
        "{\n  signal: [{ name: 'a', wave: '0' }, ,]\n}",
        "syntax_error",
        Some(2),
    );

    // Structural & out-of-subset errors
    assert_diag("[\n  1, 2\n]", "invalid_root", Some(1));
    assert_diag(
        "{\n  assign: [['out', ['&', 'a', 'b']]]\n}",
        "unsupported_syntax",
        Some(2),
    );
    assert_diag(
        "{\n  signal: [{ wave: '01' }],\n  reg: [{ bits: 1, name: 'A' }]\n}",
        "ambiguous_diagram",
        Some(1),
    );
    assert_diag(
        "{\n  config: { hscale: 2 }\n}",
        "missing_diagram_body",
        Some(1),
    );
    assert_diag("{\n  signal: []\n}", "empty_diagram", Some(2));
    assert_diag("{\n  reg: []\n}", "empty_diagram", Some(2));
    assert_diag(
        "{\n  signal: [{ wave: '01' }],\n  extra: 1\n}",
        "unknown_field",
        Some(3),
    );
    assert_diag(
        "{\n  signal: [{\n    wave: '01',\n    bogus: true\n  }]\n}",
        "unknown_field",
        Some(4),
    );

    // Out-of-subset wave tokens
    assert_diag(
        "{\n  signal: [{\n    name: 's',\n    wave: '01?0'\n  }]\n}",
        "invalid_wave_token",
        Some(4),
    );
    assert_diag(
        "{\n  signal: [{\n    name: 's',\n    wave: '01X0'\n  }]\n}",
        "invalid_wave_token",
        Some(4),
    );
    assert_diag(
        "{\n  signal: [{\n    name: 's',\n    wave: '01*0'\n  }]\n}",
        "invalid_wave_token",
        Some(4),
    );
    assert_diag(
        "{\n  signal: [{\n    name: 's',\n    wave: '0 1'\n  }]\n}",
        "invalid_wave_token",
        Some(4),
    );

    // Unsupported JsonML & skin
    assert_diag(
        "{\n  signal: [{ wave: 'p..' }],\n  head: {\n    text: ['tspan', 'Title']\n  }\n}",
        "unsupported_syntax",
        Some(4),
    );
    assert_diag(
        "{\n  signal: [{ wave: 'p..' }],\n  config: { skin: 'neon' }\n}",
        "unsupported_skin",
        Some(3),
    );

    // Invalid edges & undefined nodes
    assert_diag(
        "{\n  signal: [{ wave: 'p..', node: '.a.' }],\n  edge: [\n    'a-->b'\n  ]\n}",
        "invalid_edge",
        Some(4),
    );
    assert_diag(
        "{\n  signal: [{ wave: 'p..', node: '.a.' }],\n  edge: [\n    'a->z missing'\n  ]\n}",
        "undefined_node",
        Some(4),
    );
    assert_diag(
        "{\n  signal: [{ wave: 'p..', node: '.a.' }],\n  edge: [\n    'a->bc'\n  ]\n}",
        "invalid_edge",
        Some(4),
    );

    // Invalid signal config
    assert_diag(
        "{\n  signal: [{ wave: 'p..', period: 0 }]\n}",
        "invalid_config",
        Some(2),
    );
    assert_diag(
        "{\n  signal: [{ wave: 'p..' }],\n  config: { hscale: -1 }\n}",
        "invalid_config",
        Some(3),
    );
    assert_diag(
        "{\n  signal: [{ wave: 'p..' }],\n  head: { tick: 0, every: 0 }\n}",
        "invalid_config",
        Some(3),
    );

    // Invalid bitfield entries & config
    assert_diag(
        "{\n  reg: [{\n    name: 'NO_BITS'\n  }]\n}",
        "invalid_bitfield",
        Some(2),
    );
    assert_diag(
        "{\n  reg: [{ bits: 0, name: 'ZERO' }]\n}",
        "invalid_config",
        Some(2),
    );
    assert_diag(
        "{\n  reg: [{ bits: 4, name: 'BAD', type: 12 }]\n}",
        "invalid_bitfield",
        Some(2),
    );
    assert_diag(
        "{\n  reg: [{ bits: 4, name: 'BAD', type: 'not-a-color' }]\n}",
        "invalid_color",
        Some(2),
    );
    assert_diag(
        "{\n  reg: [{ bits: 16, name: 'A' }],\n  config: { bits: 8 }\n}",
        "invalid_bitfield",
        Some(3),
    );
    assert_diag(
        "{\n  reg: [{ bits: 4, name: 'A' }],\n  config: { lanes: 8 }\n}",
        "invalid_config",
        Some(3),
    );
    assert_diag(
        "{\n  reg: [{ bits: 5000, name: 'HUGE' }]\n}",
        "limit_exceeded",
        Some(2),
    );
}
