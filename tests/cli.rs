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
    assert!(String::from_utf8_lossy(&help.stdout).contains("-i, --input"));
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
    let bad = write_file(&dir.0, "bad.mmd", "\n\njourney\n  title Trip\n");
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
