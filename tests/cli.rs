#![cfg(all(feature = "mermaid", feature = "image-encoder"))]

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

static DIR_COUNTER: AtomicUsize = AtomicUsize::new(0);

struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_charts-rs"))
}

fn tmp(name: &str) -> TempDir {
    let n = DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
    let path =
        std::env::temp_dir().join(format!("charts-rs-cli-{}-{n}-{name}", std::process::id()));
    fs::create_dir_all(&path).expect("create temp test dir");
    TempDir(path)
}

fn run_with_stdin(args: &[&str], stdin_data: Option<&str>) -> Output {
    let mut cmd = bin();
    cmd.args(args);
    if stdin_data.is_some() {
        cmd.stdin(Stdio::piped());
    }
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().expect("spawn charts-rs");
    if let Some(data) = stdin_data {
        let mut stdin = child.stdin.take().expect("open stdin");
        stdin.write_all(data.as_bytes()).expect("write stdin");
    }
    child.wait_with_output().expect("wait for charts-rs")
}

fn bar_json(with_type: bool) -> String {
    if with_type {
        r#"{"type":"bar","series_list":[{"name":"Email","data":[120,132,101]}],"x_axis_data":["Mon","Tue","Wed"]}"#.to_string()
    } else {
        r#"{"series_list":[{"name":"Email","data":[120,132,101]}],"x_axis_data":["Mon","Tue","Wed"]}"#.to_string()
    }
}

fn parse_svg_width(svg: &str) -> u32 {
    let start = svg.find("<svg").expect("svg root tag");
    let tag_end = start + svg[start..].find('>').expect("svg tag close");
    let tag = &svg[start..tag_end];
    let pos = tag.find(" width=\"").expect("width attr") + " width=\"".len();
    let end = pos + tag[pos..].find('"').expect("closing quote");
    let raw = &tag[pos..end];
    raw.parse::<f32>().expect("numeric width").round() as u32
}

fn write_file(dir: &Path, name: &str, content: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, content).expect("write fixture");
    path
}

#[test]
fn cli_help_and_version() {
    let ver = bin().arg("--version").output().unwrap();
    assert!(ver.status.success());
    assert_eq!(
        String::from_utf8_lossy(&ver.stdout).trim(),
        format!("charts-rs {}", env!("CARGO_PKG_VERSION"))
    );

    let help = bin().arg("--help").output().unwrap();
    assert!(help.status.success());
    let help_text = String::from_utf8_lossy(&help.stdout);
    assert!(help_text.contains("-i, --input"));
    assert!(help_text.contains("--language"));
    assert!(help_text.contains("--list-languages"));
    if cfg!(feature = "dot") {
        assert!(help_text.contains("Mermaid/DOT"));
        assert!(help_text.contains("DOT (.dot/.gv)"));
    } else {
        assert!(!help_text.contains("DOT"));
        assert!(!help_text.contains(".dot"));
    }
}

#[test]
fn cli_mermaid_file_to_svg_and_default_output() {
    let dir = tmp("mmd");
    let mmd = write_file(&dir.0, "a.mmd", "flowchart LR\n  A[Start] --> B[Done]\n");
    let out = dir.0.join("a.svg");

    let res = bin()
        .args(["-i", mmd.to_str().unwrap(), "-o", out.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(res.status.success());
    let svg = fs::read_to_string(&out).unwrap();
    assert!(svg.starts_with("<svg"));
    assert!(svg.contains("Start"));

    let res_default = bin().args(["-i", mmd.to_str().unwrap()]).output().unwrap();
    assert!(res_default.status.success());
    let default_out = dir.0.join("a.mmd.svg");
    assert!(default_out.exists());
    assert!(
        fs::read_to_string(&default_out)
            .unwrap()
            .starts_with("<svg")
    );
}

#[test]
fn cli_stdin_to_stdout() {
    let src = "flowchart LR\n  A[Pipe] --> B[Out]\n";

    let explicit = run_with_stdin(&["-i", "-", "-o", "-"], Some(src));
    assert!(explicit.status.success());
    let svg1 = String::from_utf8(explicit.stdout).unwrap();
    assert!(svg1.starts_with("<svg"));
    assert!(svg1.contains("Pipe"));

    let implicit = run_with_stdin(&["-i", "-"], Some(src));
    assert!(implicit.status.success());
    let svg2 = String::from_utf8(implicit.stdout).unwrap();
    assert!(svg2.starts_with("<svg"));
    assert_eq!(svg1, svg2);
}

#[test]
fn cli_json_bar_raster_formats() {
    let dir = tmp("raster");
    let input = write_file(&dir.0, "bar.json", &bar_json(true));

    let png_out = dir.0.join("out.png");
    let res_png = bin()
        .args([
            "-i",
            input.to_str().unwrap(),
            "-o",
            png_out.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(res_png.status.success());
    let png = fs::read(&png_out).unwrap();
    assert!(png.starts_with(b"\x89PNG"));

    let jpg_out = dir.0.join("out.jpg");
    let res_jpg = bin()
        .args([
            "-i",
            input.to_str().unwrap(),
            "-o",
            jpg_out.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(res_jpg.status.success());
    let jpg = fs::read(&jpg_out).unwrap();
    assert!(jpg.starts_with(&[0xFF, 0xD8, 0xFF]));

    let webp_out = dir.0.join("out.bin");
    let res_webp = bin()
        .args([
            "-i",
            input.to_str().unwrap(),
            "-e",
            "webp",
            "-o",
            webp_out.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(res_webp.status.success());
    let webp = fs::read(&webp_out).unwrap();
    assert_eq!(&webp[0..4], b"RIFF");
    assert_eq!(&webp[8..12], b"WEBP");
}

#[test]
fn cli_json_requires_or_accepts_chart_type() {
    let dir = tmp("no_type");
    let input = write_file(&dir.0, "chart.json", &bar_json(false));
    let out = dir.0.join("chart.svg");

    let missing = bin()
        .args(["-i", input.to_str().unwrap(), "-o", out.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(missing.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&missing.stderr).contains("--type"));

    let with_flag = bin()
        .args([
            "-i",
            input.to_str().unwrap(),
            "--type",
            "bar",
            "-o",
            out.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(with_flag.status.success());
    assert!(fs::read_to_string(&out).unwrap().starts_with("<svg"));
}

#[test]
fn cli_scale_doubles_png_width() {
    let dir = tmp("scale");
    let input = write_file(&dir.0, "bar.json", &bar_json(true));
    let svg_out = dir.0.join("bar.svg");
    let png_out = dir.0.join("bar_2x.png");

    let res_svg = bin()
        .args([
            "-i",
            input.to_str().unwrap(),
            "-o",
            svg_out.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(res_svg.status.success());
    let svg_w = parse_svg_width(&fs::read_to_string(&svg_out).unwrap());

    let res_png = bin()
        .args([
            "-i",
            input.to_str().unwrap(),
            "-s",
            "2",
            "-o",
            png_out.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(res_png.status.success());
    let png = fs::read(&png_out).unwrap();
    assert!(png.len() >= 20);
    let png_w = u32::from_be_bytes([png[16], png[17], png[18], png[19]]);
    assert_eq!(png_w, svg_w * 2);
}

#[test]
fn cli_overrides_config_precedence_and_default_theme() {
    let dir = tmp("overrides");
    let input = write_file(&dir.0, "bar.json", &bar_json(true));
    let cfg = write_file(&dir.0, "cfg.json", r#"{"theme":"dark"}"#);

    let custom_out = dir.0.join("custom.svg");
    let res_custom = bin()
        .args([
            "-i",
            input.to_str().unwrap(),
            "-w",
            "400",
            "-t",
            "dark",
            "-b",
            "#123456",
            "-o",
            custom_out.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(res_custom.status.success());
    let custom_svg = fs::read_to_string(&custom_out).unwrap();
    assert!(custom_svg.contains("width=\"400\""));
    assert!(custom_svg.contains("#123456"));

    let via_cfg = bin()
        .args([
            "-i",
            input.to_str().unwrap(),
            "-c",
            cfg.to_str().unwrap(),
            "-o",
            "-",
        ])
        .output()
        .unwrap();
    assert!(via_cfg.status.success());

    let via_dark = bin()
        .args(["-i", input.to_str().unwrap(), "-t", "dark", "-o", "-"])
        .output()
        .unwrap();
    assert!(via_dark.status.success());
    assert_eq!(via_cfg.stdout, via_dark.stdout);

    let cfg_then_light = bin()
        .args([
            "-i",
            input.to_str().unwrap(),
            "-c",
            cfg.to_str().unwrap(),
            "-t",
            "light",
            "-o",
            "-",
        ])
        .output()
        .unwrap();
    assert!(cfg_then_light.status.success());

    let plain_light = bin()
        .args(["-i", input.to_str().unwrap(), "-t", "light", "-o", "-"])
        .output()
        .unwrap();
    assert!(plain_light.status.success());
    assert_eq!(cfg_then_light.stdout, plain_light.stdout);

    let alias_default = bin()
        .args(["-i", input.to_str().unwrap(), "-t", "default", "-o", "-"])
        .output()
        .unwrap();
    assert!(alias_default.status.success());
    assert_eq!(alias_default.stdout, plain_light.stdout);
}

#[test]
fn cli_check_mode_reports_errors_and_respects_quiet() {
    let dir = tmp("check");
    let good = write_file(&dir.0, "good.mmd", "flowchart LR\n  A --> B\n");
    let bad = write_file(&dir.0, "bad.mmd", "\n\nzenuml\n  A->B: hi\n");
    let bad_json = write_file(&dir.0, "bad.json", r#"{"type":"bar","widht":600}"#);

    let ok_res = bin()
        .args(["--check", good.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(ok_res.status.success());
    assert!(!dir.0.join("good.mmd.svg").exists());
    assert!(String::from_utf8_lossy(&ok_res.stderr).contains("ok"));

    let bad_res = bin()
        .args(["--check", bad.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(bad_res.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&bad_res.stderr).contains("bad.mmd:3:"));

    let mix_res = bin()
        .args(["--check", good.to_str().unwrap(), bad.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(mix_res.status.code(), Some(1));
    let mix_err = String::from_utf8_lossy(&mix_res.stderr);
    assert!(mix_err.contains("bad.mmd:3:"));
    for line in mix_err.lines() {
        if line.contains("good.mmd") {
            assert!(line.ends_with(": ok"));
        }
    }

    let quiet_res = bin()
        .args(["--check", "-q", good.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(quiet_res.status.success());
    assert!(quiet_res.stdout.is_empty());
    assert!(quiet_res.stderr.is_empty());

    let bad_json_res = bin()
        .args(["--check", bad_json.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(bad_json_res.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&bad_json_res.stderr).contains("widht"));
}

#[test]
fn cli_usage_errors_exit_two() {
    let dir = tmp("usage");
    let md = write_file(&dir.0, "doc.md", "# Title\n");
    let mmd = write_file(&dir.0, "a.mmd", "flowchart LR\n  A --> B\n");
    let mmd_s = mmd.to_str().unwrap();

    let cases: &[&[&str]] = &[
        &["--nope"],
        &["-i"],
        &[mmd_s, mmd_s],
        &["-i", mmd_s, "-o", "out.gif"],
        &["-i", md.to_str().unwrap()],
        &[],
        &["--check", mmd_s, "-o", "x.svg"],
    ];

    for args in cases {
        let out = bin().args(*args).output().unwrap();
        assert_eq!(
            out.status.code(),
            Some(2),
            "expected exit code 2 for args {args:?}, got {:?}, stderr: {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

fn md_doc(body: &str) -> String {
    format!("# Doc\n\nIntro\n\n```mermaid\n{body}\n```\n\nEnd\n")
}

#[test]
fn cli_markdown_external_svg_and_cache() {
    let dir = tmp("md_svg");
    let doc = write_file(&dir.0, "doc.md", &md_doc("flowchart LR\n  A --> B"));
    let out_dir = dir.0.join("out");
    let out_arg = format!("{}/", out_dir.display());

    let run1 = bin()
        .args(["-i", doc.to_str().unwrap(), "-o", &out_arg])
        .output()
        .unwrap();
    assert!(
        run1.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run1.stderr)
    );

    let out_md = fs::read_to_string(out_dir.join("doc.md")).unwrap();
    assert!(out_md.contains("![mermaid diagram](mermaid-"));
    assert!(out_md.contains("End"));

    let svgs: Vec<_> = fs::read_dir(&out_dir)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.starts_with("mermaid-") && name.ends_with(".svg")
        })
        .collect();
    assert_eq!(svgs.len(), 1);

    let run2 = bin()
        .args(["-i", doc.to_str().unwrap(), "-o", &out_arg])
        .output()
        .unwrap();
    assert!(run2.status.success());
    assert!(String::from_utf8_lossy(&run2.stderr).contains("1 cached"));
    let svgs2 = fs::read_dir(&out_dir)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.starts_with("mermaid-") && name.ends_with(".svg")
        })
        .count();
    assert_eq!(svgs2, 1);
}

#[test]
fn cli_markdown_artefacts_png_inline_and_stdout() {
    let dir = tmp("md_modes");
    let doc = write_file(&dir.0, "doc.md", &md_doc("flowchart LR\n  A --> B"));
    let out_dir = dir.0.join("site");
    let out_arg = format!("{}/", out_dir.display());

    let png_res = bin()
        .args([
            "-i",
            doc.to_str().unwrap(),
            "-o",
            &out_arg,
            "-a",
            "img",
            "-e",
            "png",
        ])
        .output()
        .unwrap();
    assert!(
        png_res.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&png_res.stderr)
    );
    let out_md = fs::read_to_string(out_dir.join("doc.md")).unwrap();
    let link_start = out_md.find("img/mermaid-").expect("png link");
    let link_end = link_start + out_md[link_start..].find(')').unwrap();
    let rel = &out_md[link_start..link_end];
    assert!(rel.ends_with(".png"));
    let png_bytes = fs::read(out_dir.join(rel)).unwrap();
    assert!(png_bytes.starts_with(b"\x89PNG"));

    let stdout_dir = tmp("md_stdout");
    let doc2 = write_file(&stdout_dir.0, "doc.md", &md_doc("flowchart LR\n  A --> B"));
    let stdout_res = bin()
        .args(["-i", doc2.to_str().unwrap(), "-o", "-"])
        .output()
        .unwrap();
    assert!(stdout_res.status.success());
    let stdout_text = String::from_utf8(stdout_res.stdout).unwrap();
    assert!(stdout_text.contains("<svg"));
    assert!(stdout_text.contains("End"));
    let created: Vec<_> = fs::read_dir(&stdout_dir.0)
        .unwrap()
        .filter_map(Result::ok)
        .collect();
    assert_eq!(created.len(), 1);

    let inline_out = dir.0.join("out.md");
    let inline_res = bin()
        .args([
            "-i",
            doc.to_str().unwrap(),
            "--inline",
            "-o",
            inline_out.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(inline_res.status.success());
    assert!(fs::read_to_string(&inline_out).unwrap().contains("<svg"));
}

#[test]
fn cli_markdown_bad_doc_and_check_mode() {
    let dir = tmp("md_err");
    let good = write_file(&dir.0, "doc.md", &md_doc("flowchart LR\n  A --> B"));
    let bad = write_file(&dir.0, "bad.md", &md_doc("zenuml\n  A->B: hi"));
    let bad_out = dir.0.join("bad_out.md");

    let render_bad = bin()
        .args(["-i", bad.to_str().unwrap(), "-o", bad_out.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(render_bad.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&render_bad.stderr).contains("bad.md:6:"));
    let bad_text = fs::read_to_string(&bad_out).unwrap();
    assert!(bad_text.contains("<!-- charts-rs: line 6:"));

    let check_ok = bin()
        .args(["--check", good.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(check_ok.status.success());
    assert!(!dir.0.join("doc.md.svg").exists());

    let check_bad = bin()
        .args(["--check", bad.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(check_bad.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&check_bad.stderr).contains("bad.md:6:"));
}

#[test]
fn cli_markdown_usage_errors_exit_two() {
    let dir = tmp("md_usage");
    let doc = write_file(&dir.0, "doc.md", &md_doc("flowchart LR\n  A --> B"));
    let doc_s = doc.to_str().unwrap();
    let out_dir = format!("{}/", dir.0.join("out").display());
    let x_md = dir.0.join("x.md");
    let x_md_s = x_md.to_str().unwrap();

    let cases: &[&[&str]] = &[
        &["-i", doc_s],
        &["-i", doc_s, "-o", doc_s],
        &["-i", doc_s, "--inline", "-e", "png", "-o", x_md_s],
        &["-i", doc_s, "-a", "/abs", "-o", &out_dir],
        &["-i", doc_s, "-o", "-", "-a", "x"],
        &["-i", doc_s, "--type", "bar", "-o", "-"],
    ];

    for args in cases {
        let out = bin().args(*args).output().unwrap();
        assert_eq!(
            out.status.code(),
            Some(2),
            "expected exit code 2 for args {args:?}, got {:?}, stderr: {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

#[cfg(feature = "dot")]
#[test]
fn cli_dot_files_stdin_disambiguation_check_and_markdown() {
    let dir = tmp("dot_cli");
    let dot_file = write_file(&dir.0, "flow.dot", "digraph { A -> B -> C }");
    let gv_file = write_file(&dir.0, "net.gv", "graph { X -- Y }");

    let svg_out = bin()
        .args(["-i", dot_file.to_str().unwrap(), "-o", "-"])
        .output()
        .unwrap();
    assert!(
        svg_out.status.success(),
        "{}",
        String::from_utf8_lossy(&svg_out.stderr)
    );
    let svg = String::from_utf8_lossy(&svg_out.stdout);
    assert!(svg.starts_with("<svg") && svg.contains('B'));

    let gv_out = bin()
        .args(["-i", gv_file.to_str().unwrap(), "-o", "-"])
        .output()
        .unwrap();
    assert!(
        gv_out.status.success(),
        "{}",
        String::from_utf8_lossy(&gv_out.stderr)
    );
    assert!(String::from_utf8_lossy(&gv_out.stdout).contains('X'));

    // Stdin DOT vs Mermaid `graph LR` disambiguation
    let stdin_dot = run_with_stdin(&["-i", "-", "-o", "-"], Some("graph Net { A -- B }"));
    assert!(
        stdin_dot.status.success(),
        "{}",
        String::from_utf8_lossy(&stdin_dot.stderr)
    );
    assert!(String::from_utf8_lossy(&stdin_dot.stdout).contains('A'));

    let stdin_mmd = run_with_stdin(&["-i", "-", "-o", "-"], Some("graph LR\n  M1 --> M2"));
    assert!(
        stdin_mmd.status.success(),
        "{}",
        String::from_utf8_lossy(&stdin_mmd.stderr)
    );
    assert!(String::from_utf8_lossy(&stdin_mmd.stdout).contains("M2"));

    // `--check` reports 1-based line number on DOT syntax errors
    let bad_dot = write_file(&dir.0, "bad.dot", "digraph {\n  A -- B\n}");
    let check_bad = bin()
        .args(["--check", bad_dot.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(check_bad.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&check_bad.stderr).contains("bad.dot:2:"));

    // Markdown with both `dot` and `graphviz` fences renders cleanly
    let md_path = write_file(
        &dir.0,
        "diagrams.md",
        "# Diagrams\n\n```dot\ndigraph { A -> B }\n```\n\n```graphviz\ngraph { C -- D }\n```\n",
    );
    let md_out = bin()
        .args(["-i", md_path.to_str().unwrap(), "--inline", "-o", "-"])
        .output()
        .unwrap();
    assert!(
        md_out.status.success(),
        "{}",
        String::from_utf8_lossy(&md_out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&md_out.stdout)
            .matches("<svg")
            .count(),
        2
    );
}

fn parse_png_size(bytes: &[u8]) -> (u32, u32) {
    assert!(bytes.starts_with(b"\x89PNG"));
    assert!(bytes.len() >= 24);
    let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    (w, h)
}

fn extract_md_image_path(md: &str, prefix: &str) -> String {
    let start = md.find(prefix).expect("expected image link in markdown");
    let end = start + md[start..].find(')').expect("closing link paren");
    md[start..end].to_string()
}

#[test]
fn cli_utf8_bom_json_stdin_and_file_and_config() {
    let dir = tmp("bom_json");
    let bom = "\u{feff}";

    let stdin_bom = run_with_stdin(
        &["-i", "-", "-o", "-"],
        Some(&format!("{bom}{}", bar_json(true))),
    );
    assert!(
        stdin_bom.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&stdin_bom.stderr)
    );
    let stdin_svg = String::from_utf8(stdin_bom.stdout).unwrap();
    assert!(stdin_svg.starts_with("<svg"));
    assert!(stdin_svg.contains("Email"));

    let stdin_ws_bom = run_with_stdin(
        &["-i", "-", "--type", "bar", "-o", "-"],
        Some(&format!("{bom}  {}", bar_json(false))),
    );
    assert!(
        stdin_ws_bom.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&stdin_ws_bom.stderr)
    );
    assert!(
        String::from_utf8(stdin_ws_bom.stdout)
            .unwrap()
            .starts_with("<svg")
    );

    let check_bom = run_with_stdin(&["--check", "-"], Some(&format!("{bom}{}", bar_json(true))));
    assert!(
        check_bom.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&check_bom.stderr)
    );
    assert!(String::from_utf8_lossy(&check_bom.stderr).contains("<stdin>: ok"));

    let json_file = write_file(&dir.0, "bom.json", &format!("{bom}{}", bar_json(true)));
    let file_res = bin()
        .args(["-i", json_file.to_str().unwrap(), "-o", "-"])
        .output()
        .unwrap();
    assert!(
        file_res.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&file_res.stderr)
    );
    assert_eq!(String::from_utf8(file_res.stdout).unwrap(), stdin_svg);

    let bom_cfg = write_file(&dir.0, "cfg.json", &format!("{bom}{{\"theme\":\"dark\"}}"));
    let cfg_res = bin()
        .args([
            "-i",
            json_file.to_str().unwrap(),
            "-c",
            bom_cfg.to_str().unwrap(),
            "-o",
            "-",
        ])
        .output()
        .unwrap();
    assert!(
        cfg_res.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&cfg_res.stderr)
    );
    let dark_res = bin()
        .args(["-i", json_file.to_str().unwrap(), "-t", "dark", "-o", "-"])
        .output()
        .unwrap();
    assert!(dark_res.status.success());
    assert_eq!(cfg_res.stdout, dark_res.stdout);
}

#[test]
fn cli_markdown_external_raster_cache_respects_scale_and_fonts() {
    let dir = tmp("md_cache_scale");
    let doc = write_file(&dir.0, "doc.md", &md_doc("flowchart LR\n  A --> B"));
    let out_dir = dir.0.join("site");
    let out_arg = format!("{}/", out_dir.display());
    let doc_s = doc.to_str().unwrap();

    // 1x explicit scale
    let run_1x = bin()
        .args([
            "-i", doc_s, "-o", &out_arg, "-a", "img", "-e", "png", "-s", "1",
        ])
        .output()
        .unwrap();
    assert!(
        run_1x.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run_1x.stderr)
    );
    assert!(String::from_utf8_lossy(&run_1x.stderr).contains("1 written, 0 cached"));
    let md_1x = fs::read_to_string(out_dir.join("doc.md")).unwrap();
    let rel_1x = extract_md_image_path(&md_1x, "img/mermaid-");
    let (w1, h1) = parse_png_size(&fs::read(out_dir.join(&rel_1x)).unwrap());

    // 2x scale must produce a distinct filename and 2x pixel dimensions (never reuse 1x cache)
    let run_2x = bin()
        .args([
            "-i", doc_s, "-o", &out_arg, "-a", "img", "-e", "png", "-s", "2",
        ])
        .output()
        .unwrap();
    assert!(
        run_2x.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run_2x.stderr)
    );
    assert!(String::from_utf8_lossy(&run_2x.stderr).contains("1 written, 0 cached"));
    let md_2x = fs::read_to_string(out_dir.join("doc.md")).unwrap();
    let rel_2x = extract_md_image_path(&md_2x, "img/mermaid-");
    assert_ne!(rel_2x, rel_1x);
    let (w2, h2) = parse_png_size(&fs::read(out_dir.join(&rel_2x)).unwrap());
    assert_eq!(w2, w1 * 2);
    assert_eq!(h2, h1 * 2);
    assert_eq!(
        parse_png_size(&fs::read(out_dir.join(&rel_1x)).unwrap()),
        (w1, h1)
    );

    // Re-running 2x hits the 2x cache; unset scale hits the 1x baseline cache
    let run_2x_cached = bin()
        .args([
            "-i", doc_s, "-o", &out_arg, "-a", "img", "-e", "png", "-s", "2",
        ])
        .output()
        .unwrap();
    assert!(run_2x_cached.status.success());
    assert!(String::from_utf8_lossy(&run_2x_cached.stderr).contains("0 written, 1 cached"));

    let run_default = bin()
        .args(["-i", doc_s, "-o", &out_arg, "-a", "img", "-e", "png"])
        .output()
        .unwrap();
    assert!(run_default.status.success());
    assert!(String::from_utf8_lossy(&run_default.stderr).contains("0 written, 1 cached"));
    let md_default = fs::read_to_string(out_dir.join("doc.md")).unwrap();
    assert_eq!(extract_md_image_path(&md_default, "img/mermaid-"), rel_1x);

    // Custom --font and --font-family each produce distinct cache filenames
    let font_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/Roboto.ttf");
    let run_font = bin()
        .args([
            "-i",
            doc_s,
            "-o",
            &out_arg,
            "-a",
            "img",
            "-e",
            "png",
            "--font",
            font_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        run_font.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run_font.stderr)
    );
    assert!(String::from_utf8_lossy(&run_font.stderr).contains("1 written, 0 cached"));
    let rel_font = extract_md_image_path(
        &fs::read_to_string(out_dir.join("doc.md")).unwrap(),
        "img/mermaid-",
    );
    assert_ne!(rel_font, rel_1x);
    assert_ne!(rel_font, rel_2x);

    let run_ff = bin()
        .args([
            "-i",
            doc_s,
            "-o",
            &out_arg,
            "-a",
            "img",
            "-e",
            "png",
            "--font-family",
            "sans-serif",
        ])
        .output()
        .unwrap();
    assert!(
        run_ff.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run_ff.stderr)
    );
    assert!(String::from_utf8_lossy(&run_ff.stderr).contains("1 written, 0 cached"));
    let rel_ff = extract_md_image_path(
        &fs::read_to_string(out_dir.join("doc.md")).unwrap(),
        "img/mermaid-",
    );
    assert_ne!(rel_ff, rel_1x);
    assert_ne!(rel_ff, rel_2x);
    assert_ne!(rel_ff, rel_font);
}

#[test]
fn cli_list_languages_and_usage_conflicts() {
    let langs = bin().arg("--list-languages").output().unwrap();
    assert!(langs.status.success());
    let text = String::from_utf8_lossy(&langs.stdout);
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines.contains(&"mermaid"), "{lines:?}");
    assert_eq!(lines.contains(&"dot"), cfg!(feature = "dot"));
    assert_eq!(lines.contains(&"wavedrom"), cfg!(feature = "wavedrom"));
    assert_eq!(lines.contains(&"svgbob"), cfg!(feature = "svgbob"));
    assert_eq!(lines.contains(&"c4"), cfg!(feature = "c4"));
    assert_eq!(lines.contains(&"dbml"), cfg!(feature = "dbml"));
    assert_eq!(lines.contains(&"plantuml"), cfg!(feature = "plantuml"));
    assert_eq!(lines.contains(&"d2"), cfg!(feature = "d2"));

    let dir = tmp("lang_usage");
    let mmd = write_file(&dir.0, "a.mmd", "flowchart LR\n  A --> B\n");
    let mmd_s = mmd.to_str().unwrap();
    let doc = write_file(&dir.0, "doc.md", &md_doc("flowchart LR\n  A --> B"));
    let doc_s = doc.to_str().unwrap();

    let cases: &[&[&str]] = &[
        &["-i", mmd_s, "--language", "unknown_lang", "-o", "-"],
        &[
            "-i",
            mmd_s,
            "--language",
            "mermaid",
            "--type",
            "bar",
            "-o",
            "-",
        ],
        &["-i", doc_s, "--language", "mermaid", "-o", "-"],
        &["-i", mmd_s, "--source-format", "bogus_format", "-o", "-"],
        &[
            "-i",
            mmd_s,
            "--language",
            "mermaid",
            "--source-format",
            "sql_ddl",
            "-o",
            "-",
        ],
        &[
            "-i",
            mmd_s,
            "--source-format",
            "sql_ddl",
            "--type",
            "bar",
            "-o",
            "-",
        ],
    ];
    for args in cases {
        let out = bin().args(*args).output().unwrap();
        assert_eq!(
            out.status.code(),
            Some(2),
            "expected exit code 2 for args {args:?}, got {:?}, stderr: {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        );
    }

    let disabled = bin()
        .args([
            "-i",
            mmd_s,
            "--language",
            "mermaid",
            "--type",
            "bar",
            "-o",
            "-",
        ])
        .output()
        .unwrap();
    assert_eq!(disabled.status.code(), Some(2));

    #[cfg(not(feature = "plantuml"))]
    {
        let disabled_lang = bin()
            .args(["-i", mmd_s, "--language", "plantuml", "-o", "-"])
            .output()
            .unwrap();
        assert_eq!(disabled_lang.status.code(), Some(1));
        assert!(
            String::from_utf8_lossy(&disabled_lang.stderr).contains("plantuml"),
            "stderr: {}",
            String::from_utf8_lossy(&disabled_lang.stderr)
        );
    }
}

#[cfg(feature = "svgbob")]
#[test]
fn cli_svgbob_files_check_and_markdown() {
    let dir = tmp("svgbob_cli");
    let bob = write_file(
        &dir.0,
        "arch.bob",
        "+-----+     +-----+\n| Api | --> | Db  |\n+-----+     +-----+\n",
    );
    let svgbob = write_file(&dir.0, "box.svgbob", "+------+\n| Node |\n+------+\n");

    let bob_out = bin()
        .args(["-i", bob.to_str().unwrap(), "-o", "-"])
        .output()
        .unwrap();
    assert!(
        bob_out.status.success(),
        "{}",
        String::from_utf8_lossy(&bob_out.stderr)
    );
    let svg1 = String::from_utf8_lossy(&bob_out.stdout);
    assert!(svg1.starts_with("<svg") && svg1.contains("Api") && svg1.contains("Db"));

    let svgbob_out = bin()
        .args(["-i", svgbob.to_str().unwrap(), "-o", "-"])
        .output()
        .unwrap();
    assert!(
        svgbob_out.status.success(),
        "{}",
        String::from_utf8_lossy(&svgbob_out.stderr)
    );
    assert!(String::from_utf8_lossy(&svgbob_out.stdout).contains("Node"));

    let check_ok = bin()
        .args(["--check", bob.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(check_ok.status.success());

    let empty_bob = write_file(&dir.0, "empty.bob", "   \n");
    let check_bad = bin()
        .args(["--check", empty_bob.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(check_bad.status.code(), Some(1));

    let md_path = write_file(
        &dir.0,
        "ascii.md",
        "# ASCII\n\n```svgbob\n+---+\n| X |\n+---+\n```\n\n```bob\n+---+\n| Y |\n+---+\n```\n",
    );
    let md_out = bin()
        .args(["-i", md_path.to_str().unwrap(), "--inline", "-o", "-"])
        .output()
        .unwrap();
    assert!(
        md_out.status.success(),
        "{}",
        String::from_utf8_lossy(&md_out.stderr)
    );
    let md_svg = String::from_utf8_lossy(&md_out.stdout);
    assert_eq!(md_svg.matches("<svg").count(), 2);
    assert!(md_svg.contains('X') && md_svg.contains('Y'));
}

#[cfg(feature = "wavedrom")]
#[test]
fn cli_wavedrom_language_json_stdin_check_and_png() {
    let dir = tmp("wavedrom_cli");
    let wave_json = write_file(
        &dir.0,
        "wave.json",
        r#"{"signal": [{"name": "clk", "wave": "p...."}, {"name": "req", "wave": "01..0"}]}"#,
    );

    let svg_out = bin()
        .args([
            "-i",
            wave_json.to_str().unwrap(),
            "--language",
            "wavedrom",
            "-o",
            "-",
        ])
        .output()
        .unwrap();
    assert!(
        svg_out.status.success(),
        "{}",
        String::from_utf8_lossy(&svg_out.stderr)
    );
    let svg = String::from_utf8_lossy(&svg_out.stdout);
    assert!(svg.starts_with("<svg") && svg.contains("clk") && svg.contains("req"));

    let png_path = dir.0.join("wave.png");
    let png_res = bin()
        .args([
            "-i",
            wave_json.to_str().unwrap(),
            "--language",
            "wavedrom",
            "-t",
            "dark",
            "-o",
            png_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        png_res.status.success(),
        "{}",
        String::from_utf8_lossy(&png_res.stderr)
    );
    assert!(fs::read(&png_path).unwrap().starts_with(b"\x89PNG"));

    let stdin_out = run_with_stdin(
        &["-i", "-", "--language", "wavedrom", "-o", "-"],
        Some("{ signal: [{ name: 'bus', wave: '=.=' }] }"),
    );
    assert!(
        stdin_out.status.success(),
        "{}",
        String::from_utf8_lossy(&stdin_out.stderr)
    );
    assert!(String::from_utf8_lossy(&stdin_out.stdout).contains("bus"));

    let check_ok = bin()
        .args([
            "--check",
            "--language",
            "wavedrom",
            wave_json.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(check_ok.status.success());

    let bad_wave = write_file(&dir.0, "bad.json", "{ signal: [ }");
    let check_bad = bin()
        .args([
            "--check",
            "--language",
            "wavedrom",
            bad_wave.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(check_bad.status.code(), Some(1));

    let mmd = write_file(&dir.0, "flow.mmd", "flowchart LR\n  A --> B\n");
    let mismatch = bin()
        .args(["--check", "--language", "wavedrom", mmd.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(mismatch.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&mismatch.stderr).contains("Mermaid"),
        "stderr: {}",
        String::from_utf8_lossy(&mismatch.stderr)
    );

    let md_path = write_file(
        &dir.0,
        "wave.md",
        "# Timing\n\n```wavedrom\n{\"signal\":[{\"name\":\"ack\",\"wave\":\"0.1.0\"}]}\n```\n",
    );
    let md_out = bin()
        .args(["-i", md_path.to_str().unwrap(), "--inline", "-o", "-"])
        .output()
        .unwrap();
    assert!(
        md_out.status.success(),
        "{}",
        String::from_utf8_lossy(&md_out.stderr)
    );
    let md_svg = String::from_utf8_lossy(&md_out.stdout);
    assert_eq!(md_svg.matches("<svg").count(), 1);
    assert!(md_svg.contains("ack"));
}

#[cfg(feature = "sources")]
#[test]
fn cli_source_format_transpile_check_and_render() {
    let dir = tmp("sources_cli");
    let sql = write_file(
        &dir.0,
        "schema.sql",
        "CREATE TABLE users (id INT PRIMARY KEY, email VARCHAR(255) NOT NULL);\n\
         CREATE TABLE orders (id INT PRIMARY KEY, user_id INT REFERENCES users(id));\n",
    );
    let sql_out = bin()
        .args([
            "-i",
            sql.to_str().unwrap(),
            "--source-format",
            "sql_ddl",
            "-o",
            "-",
        ])
        .output()
        .unwrap();
    assert!(
        sql_out.status.success(),
        "{}",
        String::from_utf8_lossy(&sql_out.stderr)
    );
    let sql_svg = String::from_utf8_lossy(&sql_out.stdout);
    assert!(sql_svg.starts_with("<svg") && sql_svg.contains("users") && sql_svg.contains("orders"));

    let check_sql = bin()
        .args([
            "--check",
            "--source-format",
            "sql_ddl",
            sql.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(check_sql.status.success());

    // `.md` file with `--source-format markdown_outline` renders as mindmap instead of fenced blocks.
    let outline = write_file(&dir.0, "outline.md", "# Architecture\n## API\n## Storage\n");
    let outline_out = bin()
        .args([
            "-i",
            outline.to_str().unwrap(),
            "--source-format",
            "markdown_outline",
            "-o",
            "-",
        ])
        .output()
        .unwrap();
    assert!(
        outline_out.status.success(),
        "{}",
        String::from_utf8_lossy(&outline_out.stderr)
    );
    let outline_svg = String::from_utf8_lossy(&outline_out.stdout);
    assert!(
        outline_svg.starts_with("<svg")
            && outline_svg.contains("Architecture")
            && outline_svg.contains("Storage")
    );

    let bad_proto = write_file(&dir.0, "bad.proto", "not valid protobuf");
    let check_bad = bin()
        .args([
            "--check",
            "--source-format",
            "protobuf",
            bad_proto.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(check_bad.status.code(), Some(1));

    if cfg!(feature = "dot") {
        let gomod_out = run_with_stdin(
            &["-i", "-", "--source-format", "go_mod_graph", "-o", "-"],
            Some("example.com/app example.com/lib@v1.0.0\n"),
        );
        assert!(
            gomod_out.status.success(),
            "{}",
            String::from_utf8_lossy(&gomod_out.stderr)
        );
        let gomod_svg = String::from_utf8_lossy(&gomod_out.stdout);
        assert!(gomod_svg.starts_with("<svg") && gomod_svg.contains("example.com/app"));
    }
}

#[cfg(feature = "c4")]
#[test]
fn cli_c4_files_check_and_markdown() {
    let dir = tmp("c4_cli");
    let dsl = write_file(
        &dir.0,
        "arch.dsl",
        "workspace {\n  model {\n    u = person \"User\"\n    s = softwareSystem \"Store\"\n    u -> s \"Shops\"\n  }\n  views {\n    systemContext s {\n      include *\n      autoLayout lr\n    }\n  }\n}\n",
    );
    let c4_file = write_file(
        &dir.0,
        "ctx.c4",
        "C4Context\n  Person(u, \"Reader\")\n  System(b, \"Library\")\n  Rel(u, b, \"Reads\")\n",
    );

    let dsl_out = bin()
        .args(["-i", dsl.to_str().unwrap(), "-o", "-"])
        .output()
        .unwrap();
    assert!(
        dsl_out.status.success(),
        "{}",
        String::from_utf8_lossy(&dsl_out.stderr)
    );
    let svg1 = String::from_utf8_lossy(&dsl_out.stdout);
    assert!(svg1.starts_with("<svg") && svg1.contains("User") && svg1.contains("Store"));

    let c4_out = bin()
        .args(["-i", c4_file.to_str().unwrap(), "-o", "-"])
        .output()
        .unwrap();
    assert!(
        c4_out.status.success(),
        "{}",
        String::from_utf8_lossy(&c4_out.stderr)
    );
    assert!(String::from_utf8_lossy(&c4_out.stdout).contains("Library"));

    let check_ok = bin()
        .args(["--check", dsl.to_str().unwrap(), c4_file.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(check_ok.status.success());

    let bad_c4 = write_file(&dir.0, "bad.c4", "C4Context\n  Rel(u, missing, \"Uses\")\n");
    let check_bad = bin()
        .args(["--check", bad_c4.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(check_bad.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&check_bad.stderr).contains("bad.c4:2:"));

    let stdin_c4 = run_with_stdin(
        &["-i", "-", "--language", "c4", "-o", "-"],
        Some(
            "C4Container\n  Container(api, \"API\", \"Rust\")\n  ContainerDb(db, \"PG\")\n  Rel(api, db, \"SQL\")",
        ),
    );
    assert!(
        stdin_c4.status.success(),
        "{}",
        String::from_utf8_lossy(&stdin_c4.stderr)
    );
    assert!(String::from_utf8_lossy(&stdin_c4.stdout).contains("API"));

    let md_path = write_file(
        &dir.0,
        "c4.md",
        "# C4\n\n```c4\nC4Context\n  Person(u, \"A\")\n  System(s, \"B\")\n  Rel(u, s, \"Uses\")\n```\n\n~~~structurizr\nworkspace {\n  model {\n    p = person \"P\"\n    sys = softwareSystem \"Sys\"\n    p -> sys \"Calls\"\n  }\n}\n~~~\n",
    );
    let md_out = bin()
        .args(["-i", md_path.to_str().unwrap(), "--inline", "-o", "-"])
        .output()
        .unwrap();
    assert!(
        md_out.status.success(),
        "{}",
        String::from_utf8_lossy(&md_out.stderr)
    );
    let md_svg = String::from_utf8_lossy(&md_out.stdout);
    assert_eq!(md_svg.matches("<svg").count(), 2);
    assert!(md_svg.contains("Sys"));
}

#[cfg(feature = "dbml")]
#[test]
fn cli_dbml_files_check_and_markdown() {
    let dir = tmp("dbml_cli");
    let dbml = write_file(
        &dir.0,
        "schema.dbml",
        "Table users {\n  id int [pk]\n}\nTable posts {\n  id int [pk]\n  user_id int [ref: > users.id]\n}\n",
    );
    let out = bin()
        .args(["-i", dbml.to_str().unwrap(), "-o", "-"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let svg = String::from_utf8_lossy(&out.stdout);
    assert!(svg.starts_with("<svg") && svg.contains("users") && svg.contains("posts"));

    let check_ok = bin()
        .args(["--check", dbml.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(check_ok.status.success());

    let bad = write_file(&dir.0, "bad.dbml", "Table {\n}\n");
    let check_bad = bin()
        .args(["--check", bad.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(check_bad.status.code(), Some(1));

    let md = write_file(
        &dir.0,
        "db.md",
        "```dbml\nTable items { id int [pk] }\n```\n",
    );
    let md_out = bin()
        .args(["-i", md.to_str().unwrap(), "--inline", "-o", "-"])
        .output()
        .unwrap();
    assert!(
        md_out.status.success(),
        "{}",
        String::from_utf8_lossy(&md_out.stderr)
    );
    let md_svg = String::from_utf8_lossy(&md_out.stdout);
    assert_eq!(md_svg.matches("<svg").count(), 1);
    assert!(md_svg.contains("items"));
}

#[cfg(feature = "plantuml")]
#[test]
fn cli_plantuml_files_check_and_markdown() {
    let dir = tmp("puml_cli");
    let puml = write_file(
        &dir.0,
        "seq.puml",
        "@startuml\nAlice -> Bob : Hi\n@enduml\n",
    );
    let plantuml = write_file(
        &dir.0,
        "mind.plantuml",
        "@startmindmap\n* Root\n** Branch\n@endmindmap\n",
    );
    let iuml = write_file(&dir.0, "state.iuml", "@startuml\n[*] --> Active\n@enduml\n");

    for (path, needle) in [(&puml, "Alice"), (&plantuml, "Branch"), (&iuml, "Active")] {
        let out = bin()
            .args(["-i", path.to_str().unwrap(), "-o", "-"])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(String::from_utf8_lossy(&out.stdout).contains(needle));
    }

    let check_ok = bin()
        .args(["--check", puml.to_str().unwrap(), iuml.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(check_ok.status.success());

    let bad = write_file(
        &dir.0,
        "bad.puml",
        "@startuml\n!include /etc/passwd\n@enduml\n",
    );
    let check_bad = bin()
        .args(["--check", bad.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(check_bad.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&check_bad.stderr).contains("bad.puml:2:"));

    let md = write_file(
        &dir.0,
        "puml.md",
        "```plantuml\n@startuml\nA -> B\n@enduml\n```\n\n~~~puml\n@startmindmap\n* R\n@endmindmap\n~~~\n",
    );
    let md_out = bin()
        .args(["-i", md.to_str().unwrap(), "--inline", "-o", "-"])
        .output()
        .unwrap();
    assert!(
        md_out.status.success(),
        "{}",
        String::from_utf8_lossy(&md_out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&md_out.stdout)
            .matches("<svg")
            .count(),
        2
    );
}

#[cfg(feature = "d2")]
#[test]
fn cli_d2_files_check_and_markdown() {
    let dir = tmp("d2_cli");
    let d2 = write_file(
        &dir.0,
        "arch.d2",
        "direction: right\nweb -> api: HTTPS\napi -> db: SQL\n",
    );
    let out = bin()
        .args(["-i", d2.to_str().unwrap(), "-o", "-"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let svg = String::from_utf8_lossy(&out.stdout);
    assert!(svg.starts_with("<svg") && svg.contains("web") && svg.contains("db"));

    let check_ok = bin()
        .args(["--check", d2.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(check_ok.status.success());

    let bad = write_file(&dir.0, "bad.d2", "...@other.d2\na -> b\n");
    let check_bad = bin()
        .args(["--check", bad.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(check_bad.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&check_bad.stderr).contains("bad.d2:1:"));

    let md = write_file(&dir.0, "d2.md", "```d2\nx -> y: msg\n```\n");
    let md_out = bin()
        .args(["-i", md.to_str().unwrap(), "--inline", "-o", "-"])
        .output()
        .unwrap();
    assert!(
        md_out.status.success(),
        "{}",
        String::from_utf8_lossy(&md_out.stderr)
    );
    let md_svg = String::from_utf8_lossy(&md_out.stdout);
    assert_eq!(md_svg.matches("<svg").count(), 1);
    assert!(md_svg.contains('x') && md_svg.contains('y'));
}

#[test]
fn cli_lists_types_themes_and_single_chart_appearance_flags() {
    let types_out = bin().arg("--list-types").output().unwrap();
    assert!(types_out.status.success());
    let types_stdout = String::from_utf8_lossy(&types_out.stdout);
    let type_lines: Vec<&str> = types_stdout.lines().collect();
    assert!(type_lines.contains(&"bar"));
    assert!(type_lines.contains(&"venn"));
    assert!(type_lines.contains(&"multi"));
    assert!(type_lines.contains(&"mermaid"));
    assert_eq!(type_lines.contains(&"d2"), cfg!(feature = "d2"));

    let themes_out = bin().arg("--list-themes").output().unwrap();
    assert!(themes_out.status.success());
    let themes_stdout = String::from_utf8_lossy(&themes_out.stdout);
    let theme_lines: Vec<&str> = themes_stdout.lines().collect();
    for theme in ["light", "dark", "grafana", "ant", "walden"] {
        assert!(theme_lines.contains(&theme), "missing theme {theme}");
    }

    let dir = tmp("appearance");
    let input = write_file(&dir.0, "bar.json", &bar_json(true));
    let font_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/Roboto.ttf");

    let svg_out = bin()
        .args([
            "-i",
            input.to_str().unwrap(),
            "-t",
            "dark",
            "-w",
            "320",
            "-H",
            "180",
            "-b",
            "transparent",
            "--font",
            font_path.to_str().unwrap(),
            "--font-family",
            "Roboto",
            "-o",
            "-",
        ])
        .output()
        .unwrap();
    assert!(
        svg_out.status.success(),
        "{}",
        String::from_utf8_lossy(&svg_out.stderr)
    );
    let svg = String::from_utf8_lossy(&svg_out.stdout);
    assert!(svg.contains("width=\"320\""), "{svg}");
    assert!(svg.contains("height=\"180\""), "{svg}");
    assert!(svg.contains("font-family=\"Roboto\""), "{svg}");
    assert!(
        !svg.contains("<rect x=\"0\" y=\"0\" width=\"320\" height=\"180\""),
        "transparent background should omit full-canvas background rect: {svg}"
    );

    let rgb_out = bin()
        .args([
            "-i",
            input.to_str().unwrap(),
            "-b",
            "rgb(10, 20, 30)",
            "-o",
            "-",
        ])
        .output()
        .unwrap();
    assert!(rgb_out.status.success());
    assert!(String::from_utf8_lossy(&rgb_out.stdout).contains("#0A141E"));

    let avif_file = dir.0.join("out.bin");
    let avif_out = bin()
        .args([
            "-i",
            input.to_str().unwrap(),
            "-w",
            "160",
            "-H",
            "100",
            "-e",
            "avif",
            "-o",
            avif_file.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        avif_out.status.success(),
        "{}",
        String::from_utf8_lossy(&avif_out.stderr)
    );
    let avif_bytes = fs::read(&avif_file).unwrap();
    assert!(avif_bytes.len() > 16);
    assert_eq!(&avif_bytes[4..8], b"ftyp");
    assert_eq!(&avif_bytes[8..12], b"avif");

    // Inline Markdown with `charts-rs` and `chart` fenced JSON blocks.
    let md_json = format!(
        "# Doc\n\n```charts-rs\n{}\n```\n\n```chart\n{}\n```\n",
        bar_json(true),
        bar_json(true)
    );
    let md_file = write_file(&dir.0, "json_blocks.md", &md_json);
    let md_res = bin()
        .args(["-i", md_file.to_str().unwrap(), "--inline", "-o", "-"])
        .output()
        .unwrap();
    assert!(
        md_res.status.success(),
        "{}",
        String::from_utf8_lossy(&md_res.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&md_res.stdout)
            .matches("<svg")
            .count(),
        2
    );
}

#[cfg(feature = "wavedrom")]
#[test]
fn cli_wavedrom_file_extension_auto_detected() {
    let dir = tmp("wavedrom_ext");
    let wf = write_file(
        &dir.0,
        "bus.wavedrom",
        "{ signal: [{ name: 'clk', wave: 'p...' }, { name: 'req', wave: '0.10' }] }\n",
    );
    let out = bin()
        .args(["-i", wf.to_str().unwrap(), "-o", "-"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let svg = String::from_utf8_lossy(&out.stdout);
    assert!(svg.starts_with("<svg") && svg.contains("clk") && svg.contains("req"));

    let chk = bin()
        .args(["--check", wf.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        chk.status.success(),
        "{}",
        String::from_utf8_lossy(&chk.stderr)
    );
}

#[cfg(feature = "sources")]
#[test]
fn cli_all_ten_source_formats_transpile_check_and_render() {
    let formats = charts_rs::list_source_formats();
    assert_eq!(formats.len(), 10);
    for info in formats {
        let can_render = (cfg!(feature = "mermaid")
            && info.target_language == charts_rs::DiagramLanguage::Mermaid)
            || (cfg!(feature = "dot") && info.target_language == charts_rs::DiagramLanguage::Dot);
        if !can_render {
            continue;
        }
        let check = run_with_stdin(
            &["--check", "--source-format", info.slug, "-"],
            Some(info.minimal_example),
        );
        assert!(
            check.status.success(),
            "--check failed for {}: {}",
            info.slug,
            String::from_utf8_lossy(&check.stderr)
        );

        let rendered = run_with_stdin(
            &["-i", "-", "--source-format", info.slug, "-o", "-"],
            Some(info.minimal_example),
        );
        assert!(
            rendered.status.success(),
            "render failed for {}: {}",
            info.slug,
            String::from_utf8_lossy(&rendered.stderr)
        );
        let svg = String::from_utf8_lossy(&rendered.stdout);
        assert!(
            svg.starts_with("<svg") && !svg.contains("NaN") && !svg.contains("inf"),
            "invalid SVG for {}",
            info.slug
        );
    }
}

#[test]
fn cli_pdf_export_and_feature_gate() {
    let dir = tmp("pdf_cli");
    let json_path = write_file(&dir.0, "bar.json", &bar_json(true));
    let pdf_out = dir.0.join("chart.pdf");
    let md_path = write_file(
        &dir.0,
        "doc.md",
        "# PDF Export\n\n```mermaid\nflowchart LR\n  A --> B\n```\n",
    );
    let md_out = dir.0.join("out").join("doc.md");

    let help = bin().arg("--help").output().unwrap();
    assert!(help.status.success());
    let help_text = String::from_utf8_lossy(&help.stdout);
    assert_eq!(help_text.contains("pdf"), cfg!(feature = "pdf"));

    if cfg!(feature = "pdf") {
        let out = bin()
            .args([
                "-i",
                json_path.to_str().unwrap(),
                "-o",
                pdf_out.to_str().unwrap(),
            ])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let bytes = fs::read(&pdf_out).unwrap();
        assert!(bytes.starts_with(b"%PDF-1."));
        assert!(String::from_utf8_lossy(&bytes).contains("/MediaBox[0 0 600 400]"));

        let stdout_pdf = bin()
            .args([
                "-i",
                json_path.to_str().unwrap(),
                "-e",
                "pdf",
                "-s",
                "0.75",
                "-o",
                "-",
            ])
            .output()
            .unwrap();
        assert!(
            stdout_pdf.status.success(),
            "{}",
            String::from_utf8_lossy(&stdout_pdf.stderr)
        );
        assert!(stdout_pdf.stdout.starts_with(b"%PDF-1."));
        assert!(
            String::from_utf8_lossy(&stdout_pdf.stdout).contains("/MediaBox[0 0 450 300]"),
            "expected scaled 450x300 MediaBox"
        );

        let md_res = bin()
            .args([
                "-i",
                md_path.to_str().unwrap(),
                "-o",
                md_out.to_str().unwrap(),
                "-e",
                "pdf",
                "-a",
                "assets",
            ])
            .output()
            .unwrap();
        assert!(
            md_res.status.success(),
            "{}",
            String::from_utf8_lossy(&md_res.stderr)
        );
        let rewritten = fs::read_to_string(&md_out).unwrap();
        assert!(rewritten.contains("assets/mermaid-"));
        assert!(rewritten.contains(".pdf)"));
        let asset_pdfs: Vec<_> = fs::read_dir(dir.0.join("out").join("assets"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        assert_eq!(asset_pdfs.len(), 1);
        assert_eq!(
            asset_pdfs[0].extension().and_then(|e| e.to_str()),
            Some("pdf")
        );
        assert!(fs::read(&asset_pdfs[0]).unwrap().starts_with(b"%PDF-1."));
    } else {
        for args in [
            vec![
                "-i",
                json_path.to_str().unwrap(),
                "-o",
                pdf_out.to_str().unwrap(),
            ],
            vec!["-i", json_path.to_str().unwrap(), "-e", "pdf", "-o", "-"],
            vec![
                "-i",
                md_path.to_str().unwrap(),
                "-o",
                md_out.to_str().unwrap(),
                "-e",
                "pdf",
            ],
        ] {
            let res = bin().args(&args).output().unwrap();
            assert_eq!(res.status.code(), Some(2), "args={args:?}");
            let err = String::from_utf8_lossy(&res.stderr);
            assert!(err.contains("--features pdf"), "stderr={err}");
        }
        assert!(!md_out.exists());
    }
}

#[test]
fn cli_quality_flag_quantized_png_jpeg_and_markdown_cache() {
    let help = bin().arg("--help").output().unwrap();
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("--quality"));

    let dir = tmp("quality_cli");
    let json_path = write_file(&dir.0, "bar.json", &bar_json(true));
    let json_s = json_path.to_str().unwrap();

    // Invalid --quality values return exit code 2.
    for bad in ["101", "-1", "abc"] {
        let out = bin()
            .args(["-i", json_s, "-e", "png", "--quality", bad, "-o", "-"])
            .output()
            .unwrap();
        assert_eq!(
            out.status.code(),
            Some(2),
            "expected exit code 2 for --quality {bad}, stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    // PNG lossless vs --quality 0 vs --quality 80.
    let png_default = dir.0.join("default.png");
    assert!(
        bin()
            .args(["-i", json_s, "-o", png_default.to_str().unwrap()])
            .output()
            .unwrap()
            .status
            .success()
    );
    let png_default_bytes = fs::read(&png_default).unwrap();
    assert_eq!(png_default_bytes[25], 6);

    let png_q0 = dir.0.join("q0.png");
    assert!(
        bin()
            .args([
                "-i",
                json_s,
                "--quality",
                "0",
                "-o",
                png_q0.to_str().unwrap(),
            ])
            .output()
            .unwrap()
            .status
            .success()
    );
    let png_q0_bytes = fs::read(&png_q0).unwrap();
    assert_eq!(png_q0_bytes[25], 6);

    let png_q80 = dir.0.join("q80.png");
    assert!(
        bin()
            .args([
                "-i",
                json_s,
                "--quality",
                "80",
                "-o",
                png_q80.to_str().unwrap(),
            ])
            .output()
            .unwrap()
            .status
            .success()
    );
    let png_q80_bytes = fs::read(&png_q80).unwrap();
    assert_eq!(png_q80_bytes[25], 3);
    assert!(
        png_q80_bytes.len() < png_default_bytes.len(),
        "expected quantized PNG ({} B) < lossless PNG ({} B)",
        png_q80_bytes.len(),
        png_default_bytes.len()
    );

    // JPEG --quality 90 vs --quality 30.
    let jpg_q90 = dir.0.join("q90.jpg");
    assert!(
        bin()
            .args([
                "-i",
                json_s,
                "--quality",
                "90",
                "-o",
                jpg_q90.to_str().unwrap(),
            ])
            .output()
            .unwrap()
            .status
            .success()
    );
    let jpg_q30 = dir.0.join("q30.jpg");
    assert!(
        bin()
            .args([
                "-i",
                json_s,
                "--quality",
                "30",
                "-o",
                jpg_q30.to_str().unwrap(),
            ])
            .output()
            .unwrap()
            .status
            .success()
    );
    let jpg_q90_bytes = fs::read(&jpg_q90).unwrap();
    let jpg_q30_bytes = fs::read(&jpg_q30).unwrap();
    assert!(jpg_q90_bytes.starts_with(&[0xFF, 0xD8, 0xFF]));
    assert!(jpg_q30_bytes.starts_with(&[0xFF, 0xD8, 0xFF]));
    assert!(
        jpg_q30_bytes.len() < jpg_q90_bytes.len(),
        "expected q=30 JPEG ({} B) < q=90 JPEG ({} B)",
        jpg_q30_bytes.len(),
        jpg_q90_bytes.len()
    );

    // Markdown external PNG cache separates --quality 80 from lossless default.
    let doc = write_file(&dir.0, "doc.md", &md_doc("flowchart LR\n  A --> B"));
    let out_dir = dir.0.join("site");
    let out_arg = format!("{}/", out_dir.display());
    let doc_s = doc.to_str().unwrap();

    let run_lossless = bin()
        .args(["-i", doc_s, "-o", &out_arg, "-a", "img", "-e", "png"])
        .output()
        .unwrap();
    assert!(run_lossless.status.success());
    let rel_lossless = extract_md_image_path(
        &fs::read_to_string(out_dir.join("doc.md")).unwrap(),
        "img/mermaid-",
    );
    assert_eq!(fs::read(out_dir.join(&rel_lossless)).unwrap()[25], 6);

    let run_q80 = bin()
        .args([
            "-i",
            doc_s,
            "-o",
            &out_arg,
            "-a",
            "img",
            "-e",
            "png",
            "--quality",
            "80",
        ])
        .output()
        .unwrap();
    assert!(run_q80.status.success());
    assert!(String::from_utf8_lossy(&run_q80.stderr).contains("1 written, 0 cached"));
    let rel_q80 = extract_md_image_path(
        &fs::read_to_string(out_dir.join("doc.md")).unwrap(),
        "img/mermaid-",
    );
    assert_ne!(rel_q80, rel_lossless);
    assert_eq!(fs::read(out_dir.join(&rel_q80)).unwrap()[25], 3);

    let run_q80_cached = bin()
        .args([
            "-i",
            doc_s,
            "-o",
            &out_arg,
            "-a",
            "img",
            "-e",
            "png",
            "--quality",
            "80",
        ])
        .output()
        .unwrap();
    assert!(run_q80_cached.status.success());
    assert!(String::from_utf8_lossy(&run_q80_cached.stderr).contains("0 written, 1 cached"));
}
