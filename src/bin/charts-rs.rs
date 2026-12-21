//! charts-rs command line: renders diagrams across up to 8 languages (Mermaid, Graphviz DOT, WaveDrom, svgbob, C4, DBML, PlantUML, D2), JSON charts, Markdown fenced blocks, and structured source formats to SVG, PDF, PNG, JPEG, WebP or AVIF without Node.js or a browser.

use std::env;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[cfg(any(feature = "png", feature = "jpeg", feature = "webp", feature = "avif"))]
use charts_rs::RasterOptions;
#[cfg(feature = "avif")]
use charts_rs::svg_to_avif_with;
#[cfg(feature = "jpeg")]
use charts_rs::svg_to_jpeg_with;
#[cfg(feature = "png")]
use charts_rs::svg_to_png_with;
#[cfg(feature = "webp")]
use charts_rs::svg_to_webp_with;
use charts_rs::{
    DiagramLanguage, DiagramSeverity, MarkdownMode, MarkdownOptions, add_font_buffers,
    list_chart_types, list_diagram_languages, list_theme_name, render_chart_from_value,
    render_diagram, render_markdown, validate_chart_json, validate_diagram,
};
#[cfg(feature = "pdf")]
use charts_rs::{PdfOptions, svg_to_pdf_with};
#[cfg(feature = "sources")]
use charts_rs::{SourceFormat, convert_source, list_source_formats};
use serde_json::{Map, Value};

#[cfg(any(feature = "png", feature = "jpeg", feature = "webp", feature = "avif"))]
const MAX_RASTER_DIM: f32 = 16_384.0;

fn join_with_or(items: &[&str]) -> String {
    match items {
        [] => String::new(),
        [only] => (*only).to_string(),
        [first, second] => format!("{first} or {second}"),
        [head @ .., last] => format!("{} or {last}", head.join(", ")),
    }
}

fn supported_format_list() -> String {
    let mut fmts = vec!["svg"];
    if cfg!(feature = "pdf") {
        fmts.push("pdf");
    }
    if cfg!(feature = "png") {
        fmts.push("png");
    }
    if cfg!(feature = "jpeg") {
        fmts.push("jpg");
    }
    if cfg!(feature = "webp") {
        fmts.push("webp");
    }
    if cfg!(feature = "avif") {
        fmts.push("avif");
    }
    join_with_or(&fmts)
}

fn supported_extensions() -> String {
    let mut exts = vec![".svg"];
    if cfg!(feature = "pdf") {
        exts.push(".pdf");
    }
    if cfg!(feature = "png") {
        exts.push(".png");
    }
    if cfg!(feature = "jpeg") {
        exts.push(".jpg");
        exts.push(".jpeg");
    }
    if cfg!(feature = "webp") {
        exts.push(".webp");
    }
    if cfg!(feature = "avif") {
        exts.push(".avif");
    }
    exts.join("/")
}

fn usage() -> &'static str {
    static USAGE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    USAGE.get_or_init(|| {
        let mut diagrams = vec!["Mermaid"];
        if cfg!(feature = "dot") {
            diagrams.push("DOT");
        }
        if cfg!(feature = "wavedrom") {
            diagrams.push("WaveDrom");
        }
        if cfg!(feature = "svgbob") {
            diagrams.push("svgbob");
        }
        if cfg!(feature = "c4") {
            diagrams.push("C4");
        }
        if cfg!(feature = "dbml") {
            diagrams.push("DBML");
        }
        if cfg!(feature = "plantuml") {
            diagrams.push("PlantUML");
        }
        if cfg!(feature = "d2") {
            diagrams.push("D2");
        }
        let diagrams = diagrams.join("/");

        let mut inputs = vec!["Mermaid (.mmd)"];
        if cfg!(feature = "dot") {
            inputs.push("DOT (.dot/.gv)");
        }
        if cfg!(feature = "wavedrom") {
            inputs.push("WaveDrom (.wavedrom)");
        }
        if cfg!(feature = "svgbob") {
            inputs.push("svgbob (.bob/.svgbob)");
        }
        if cfg!(feature = "c4") {
            inputs.push("C4 (.dsl/.c4)");
        }
        if cfg!(feature = "dbml") {
            inputs.push("DBML (.dbml)");
        }
        if cfg!(feature = "plantuml") {
            inputs.push("PlantUML (.puml/.plantuml/.iuml)");
        }
        if cfg!(feature = "d2") {
            inputs.push("D2 (.d2)");
        }
        inputs.push("JSON (.json)");
        let inputs = inputs.join(", ");

        let source_format_line = if cfg!(feature = "sources") {
            "      --source-format <fmt>   Transpile structured input (sql_ddl, open_api, protobuf, ...)\n"
        } else {
            ""
        };
        let mut outputs = vec!["SVG"];
        if cfg!(feature = "pdf") {
            outputs.push("PDF");
        }
        if cfg!(feature = "png") {
            outputs.push("PNG");
        }
        if cfg!(feature = "jpeg") {
            outputs.push("JPEG");
        }
        if cfg!(feature = "webp") {
            outputs.push("WebP");
        }
        if cfg!(feature = "avif") {
            outputs.push("AVIF");
        }
        let outputs_summary = join_with_or(&outputs);
        let format_list = supported_format_list();

        let has_raster = cfg!(any(
            feature = "png",
            feature = "jpeg",
            feature = "webp",
            feature = "avif"
        ));
        let scale_line = if has_raster && cfg!(feature = "pdf") {
            "  -s, --scale <n>             Scale factor of raster or PDF output (default 1)\n"
        } else if has_raster {
            "  -s, --scale <n>             Pixel scale of raster output (default 1)\n"
        } else if cfg!(feature = "pdf") {
            "  -s, --scale <n>             Scale factor of PDF output (default 1)\n"
        } else {
            ""
        };
        let mut quality_formats = Vec::new();
        if cfg!(feature = "png") {
            quality_formats.push("png (quantized)");
        }
        if cfg!(feature = "jpeg") {
            quality_formats.push("jpg");
        }
        if cfg!(feature = "avif") {
            quality_formats.push("avif");
        }
        let quality_line = if quality_formats.is_empty() {
            String::new()
        } else {
            format!(
                "      --quality <0-100>       Raster quality for {} (0 = default)\n",
                join_with_or(&quality_formats)
            )
        };

        format!(
            "charts-rs: render {diagrams} diagrams and JSON charts to {outputs_summary}\n\
\n\
Usage: charts-rs -i <input> [-o <output>] [options]\n\
       charts-rs --check <input>...\n\
\n\
Input and output:\n\
  -i, --input <file>          {inputs} or Markdown (.md); - reads stdin\n\
  -o, --output <file>         Output file, its extension picks the format; - writes stdout\n\
                              (default: <input>.svg, or stdout when reading stdin)\n\
  -e, --outputFormat <fmt>    {format_list} (overrides the extension)\n\
      --type <chart>          Chart type of a JSON document without a \"type\" key\n\
      --language <lang>       Diagram language override (e.g. wavedrom, svgbob; see --list-languages)\n\
{source_format_line}\
      --check                 Validate only: print errors with line numbers, write nothing\n\
  -a, --artefacts <dir>       Image folder for Markdown input, relative to the output file\n\
      --inline                Markdown input: embed SVG instead of writing image files\n\
Look:\n\
  -t, --theme <name>          light (default), dark, ant, grafana, ... (see --list-themes)\n\
  -w, --width <px>            Width of the chart\n\
  -H, --height <px>           Height of the chart\n\
  -b, --backgroundColor <c>   Background: #rrggbb, rgb(...) or transparent\n\
{scale_line}\
{quality_line}\
  -c, --configFile <file>     JSON object of chart options, merged under the input\n\
      --font <file>           Register a TTF/OTF/TTC font (repeatable)\n\
      --font-family <name>    Font family to draw text with\n\
Other:\n\
  -q, --quiet                 Print no \"ok\" lines or warnings\n\
      --list-types            Print the chart types\n\
      --list-languages        Print the diagram languages\n\
      --list-themes           Print the themes\n\
  -h, --help                  Print this help\n\
  -V, --version               Print the version\n\
\n\
Exit status: 0 success, 1 invalid input or render error, 2 usage error.\n"
        )
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Format {
    Svg,
    Pdf,
    Png,
    Jpeg,
    Webp,
    Avif,
}

impl Format {
    fn parse(raw: &str) -> Option<Self> {
        match raw.to_ascii_lowercase().as_str() {
            "svg" => Some(Self::Svg),
            "pdf" => Some(Self::Pdf),
            "png" => Some(Self::Png),
            "jpg" | "jpeg" => Some(Self::Jpeg),
            "webp" => Some(Self::Webp),
            "avif" => Some(Self::Avif),
            _ => None,
        }
    }

    fn extension(self) -> &'static str {
        match self {
            Self::Svg => "svg",
            Self::Pdf => "pdf",
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Webp => "webp",
            Self::Avif => "avif",
        }
    }
}

#[derive(Default, Debug)]
struct Args {
    inputs: Vec<String>,
    output: Option<String>,
    format: Option<Format>,
    theme: Option<String>,
    width: Option<f32>,
    height: Option<f32>,
    background: Option<String>,
    scale: Option<f32>,
    quality: Option<u8>,
    config: Option<String>,
    chart_type: Option<String>,
    language: Option<String>,
    source_format: Option<String>,
    fonts: Vec<String>,
    font_family: Option<String>,
    artefacts: Option<String>,
    inline: bool,
    check: bool,
    quiet: bool,
}

#[derive(Debug)]
enum Command {
    Help,
    Version,
    ListTypes,
    ListLanguages,
    ListThemes,
    Run(Box<Args>),
}

#[derive(Debug)]
struct Failure {
    code: u8,
    message: String,
}

impl Failure {
    fn usage(message: impl Into<String>) -> Self {
        Self {
            code: 2,
            message: message.into(),
        }
    }

    fn fail(message: impl Into<String>) -> Self {
        Self {
            code: 1,
            message: message.into(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InputKind {
    Mermaid,
    Dot,
    WaveDrom,
    Svgbob,
    C4,
    Dbml,
    PlantUml,
    D2,
    Json,
    Auto,
}

struct Job {
    input_path: String,
    label: String,
    chart_type: String,
    language: Option<DiagramLanguage>,
    source: Option<String>,
    options: Value,
}

fn main() -> ExitCode {
    let raw: Vec<String> = env::args().skip(1).collect();
    match parse_args(&raw) {
        Ok(Command::Help) => {
            print!("{}", usage());
            ExitCode::SUCCESS
        }
        Ok(Command::Version) => {
            println!("charts-rs {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Ok(Command::ListTypes) => {
            for kind in list_chart_types() {
                println!("{kind}");
            }
            ExitCode::SUCCESS
        }
        Ok(Command::ListLanguages) => {
            for info in list_diagram_languages() {
                println!("{}", info.slug);
            }
            ExitCode::SUCCESS
        }
        Ok(Command::ListThemes) => {
            for theme in list_theme_name() {
                println!("{theme}");
            }
            ExitCode::SUCCESS
        }
        Ok(Command::Run(args)) => match run(&args) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => report_failure(&err),
        },
        Err(err) => report_failure(&err),
    }
}

fn report_failure(err: &Failure) -> ExitCode {
    eprintln!("charts-rs: {}", err.message);
    if err.code == 2 {
        eprintln!("Try 'charts-rs --help'.");
    }
    ExitCode::from(err.code)
}

fn parse_args(raw: &[String]) -> Result<Command, Failure> {
    let mut args = Args::default();
    let mut want_help = false;
    let mut want_version = false;
    let mut want_list_types = false;
    let mut want_list_languages = false;
    let mut want_list_themes = false;
    let mut first_err: Option<Failure> = None;
    let mut end_of_opts = false;
    let mut i = 0;

    let mut set_err = |err: Failure| {
        if first_err.is_none() {
            first_err = Some(err);
        }
    };

    while i < raw.len() {
        let arg = &raw[i];
        if end_of_opts || arg == "-" || !arg.starts_with('-') {
            args.inputs.push(arg.clone());
            i += 1;
            continue;
        }
        if arg == "--" {
            end_of_opts = true;
            i += 1;
            continue;
        }

        let (flag, inline_val) = if arg.starts_with("--") {
            match arg.split_once('=') {
                Some((name, val)) => (name, Some(val)),
                None => (arg.as_str(), None),
            }
        } else {
            (arg.as_str(), None)
        };

        let is_bool = matches!(
            flag,
            "--check"
                | "--inline"
                | "-q"
                | "--quiet"
                | "-h"
                | "--help"
                | "-V"
                | "--version"
                | "--list-types"
                | "--list-languages"
                | "--list-themes"
        );
        if is_bool {
            if inline_val.is_some() {
                set_err(Failure::usage(format!("option `{flag}` takes no value")));
            }
            match flag {
                "--check" => args.check = true,
                "--inline" => args.inline = true,
                "-q" | "--quiet" => args.quiet = true,
                "-h" | "--help" => want_help = true,
                "-V" | "--version" => want_version = true,
                "--list-types" => want_list_types = true,
                "--list-languages" => want_list_languages = true,
                "--list-themes" => want_list_themes = true,
                _ => {}
            }
            i += 1;
            continue;
        }

        let is_value_flag = matches!(
            flag,
            "-i" | "--input"
                | "-o"
                | "--output"
                | "-e"
                | "--outputFormat"
                | "--output-format"
                | "-t"
                | "--theme"
                | "-w"
                | "--width"
                | "-H"
                | "--height"
                | "-b"
                | "--backgroundColor"
                | "--background-color"
                | "-s"
                | "--scale"
                | "--quality"
                | "-c"
                | "--configFile"
                | "--config"
                | "--type"
                | "--language"
                | "--source-format"
                | "-a"
                | "--artefacts"
                | "--artifacts"
                | "--font"
                | "--font-family"
        );
        if !is_value_flag {
            set_err(Failure::usage(format!("unknown option `{flag}`")));
            i += 1;
            continue;
        }

        let val = if let Some(v) = inline_val {
            i += 1;
            v.to_string()
        } else if i + 1 < raw.len() {
            let v = raw[i + 1].clone();
            i += 2;
            v
        } else {
            set_err(Failure::usage(format!("option `{flag}` needs a value")));
            i += 1;
            continue;
        };

        match flag {
            "-i" | "--input" => args.inputs.push(val),
            "-o" | "--output" => args.output = Some(val),
            "-e" | "--outputFormat" | "--output-format" => match Format::parse(&val) {
                Some(fmt) => args.format = Some(fmt),
                None => {
                    let expected = supported_format_list();
                    set_err(Failure::usage(format!(
                        "unknown output format `{val}`; expected {expected}"
                    )));
                }
            },
            "-t" | "--theme" => {
                args.theme = Some(if val == "default" {
                    "light".to_string()
                } else {
                    val
                });
            }
            "-w" | "--width" => match parse_positive_f32(flag, &val) {
                Ok(n) => args.width = Some(n),
                Err(err) => set_err(err),
            },
            "-H" | "--height" => match parse_positive_f32(flag, &val) {
                Ok(n) => args.height = Some(n),
                Err(err) => set_err(err),
            },
            "-b" | "--backgroundColor" | "--background-color" => args.background = Some(val),
            "-s" | "--scale" => match parse_positive_f32(flag, &val) {
                Ok(n) => args.scale = Some(n),
                Err(err) => set_err(err),
            },
            "--quality" => match parse_quality(flag, &val) {
                Ok(q) => args.quality = Some(q),
                Err(err) => set_err(err),
            },
            "-c" | "--configFile" | "--config" => args.config = Some(val),
            "--type" => args.chart_type = Some(val),
            "--language" => args.language = Some(val),
            "--source-format" => args.source_format = Some(val),
            "-a" | "--artefacts" | "--artifacts" => args.artefacts = Some(val),
            "--font" => args.fonts.push(val),
            "--font-family" => args.font_family = Some(val),
            _ => {}
        }
    }

    if want_help {
        return Ok(Command::Help);
    }
    if want_version {
        return Ok(Command::Version);
    }
    if let Some(err) = first_err {
        return Err(err);
    }
    if want_list_types {
        return Ok(Command::ListTypes);
    }
    if want_list_languages {
        return Ok(Command::ListLanguages);
    }
    if want_list_themes {
        return Ok(Command::ListThemes);
    }
    Ok(Command::Run(Box::new(args)))
}

fn parse_positive_f32(flag: &str, raw: &str) -> Result<f32, Failure> {
    let val: f32 = raw
        .parse()
        .map_err(|_| Failure::usage(format!("option `{flag}` needs a number, got `{raw}`")))?;
    if !val.is_finite() || val <= 0.0 {
        return Err(Failure::usage(format!(
            "option `{flag}` needs a positive finite number, got `{raw}`"
        )));
    }
    Ok(val)
}

fn parse_quality(flag: &str, raw: &str) -> Result<u8, Failure> {
    let val: u8 = raw.parse().map_err(|_| {
        Failure::usage(format!(
            "option `{flag}` needs an integer in 0..=100, got `{raw}`"
        ))
    })?;
    if val > 100 {
        return Err(Failure::usage(format!(
            "option `{flag}` must be in 0..=100, got `{raw}`"
        )));
    }
    Ok(val)
}

fn hash_font_buffers(buffers: &[Vec<u8>]) -> String {
    const FNV1A_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const FNV1A_PRIME: u64 = 0x0100_0000_01b3;
    let mut hash = FNV1A_OFFSET_BASIS;
    let mut update = |bytes: &[u8]| {
        for &b in bytes {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(FNV1A_PRIME);
        }
    };
    update(&(buffers.len() as u64).to_le_bytes());
    for buf in buffers {
        update(&(buf.len() as u64).to_le_bytes());
        update(buf);
    }
    format!("{hash:016x}")
}

fn strip_utf8_bom(text: &mut String) {
    if text.starts_with('\u{feff}') {
        text.drain(..'\u{feff}'.len_utf8());
    }
}

fn run(args: &Args) -> Result<(), Failure> {
    let font_salt = if args.fonts.is_empty() {
        None
    } else {
        let mut buffers = Vec::with_capacity(args.fonts.len());
        for path in &args.fonts {
            let bytes = fs::read(path)
                .map_err(|e| Failure::fail(format!("cannot load font {path}: {e}")))?;
            buffers.push(bytes);
        }
        let salt = hash_font_buffers(&buffers);
        add_font_buffers(buffers).map_err(|e| Failure::fail(format!("cannot load fonts: {e}")))?;
        Some(salt)
    };

    let config = load_config(args.config.as_deref())?;

    if args.inputs.is_empty() {
        return Err(Failure::usage(
            "no input; pass -i <file>, or -i - for stdin",
        ));
    }
    if args.language.is_some() && args.source_format.is_some() {
        return Err(Failure::usage(
            "--language and --source-format cannot be used together",
        ));
    }
    if args.language.is_some() && args.chart_type.is_some() {
        return Err(Failure::usage(
            "--language and --type cannot be used together",
        ));
    }
    if args.source_format.is_some() && args.chart_type.is_some() {
        return Err(Failure::usage(
            "--source-format and --type cannot be used together",
        ));
    }
    if let Some(raw_lang) = &args.language {
        parse_language_arg(raw_lang)?;
    }
    if let Some(raw_fmt) = &args.source_format {
        validate_source_format_arg(raw_fmt)?;
    }

    if args.check {
        if args.output.is_some() {
            return Err(Failure::usage("--check writes nothing; drop -o"));
        }
        let total = args.inputs.len();
        let mut failed = 0usize;
        for input in &args.inputs {
            if args.source_format.is_none() && is_markdown_path(input) {
                match check_markdown(input, args, &config) {
                    Ok(true) => {}
                    Ok(false) => failed += 1,
                    Err(err) if err.code == 2 => return Err(err),
                    Err(err) => {
                        failed += 1;
                        eprintln!("{}", err.message);
                    }
                }
                continue;
            }
            match build_job(input, args, &config) {
                Ok(job) => {
                    let messages = validate_job(&job);
                    if messages.is_empty() {
                        if !args.quiet {
                            eprintln!("{}: ok", job.label);
                        }
                    } else {
                        failed += 1;
                        for msg in messages {
                            eprintln!("{msg}");
                        }
                    }
                }
                Err(err) if err.code == 2 => return Err(err),
                Err(err) => {
                    failed += 1;
                    eprintln!("{}", err.message);
                }
            }
        }
        if failed > 0 {
            return Err(Failure::fail(format!(
                "{failed} of {total} inputs failed the check"
            )));
        }
        return Ok(());
    }

    if args.inputs.len() > 1 {
        return Err(Failure::usage(format!(
            "rendering takes one input (got {}); use --check to validate several",
            args.inputs.len()
        )));
    }

    let input = &args.inputs[0];
    if args.source_format.is_none() && is_markdown_path(input) {
        return render_markdown_input(input, args, &config, font_salt.as_deref());
    }

    let job = build_job(input, args, &config)?;
    render_job(&job, args)
}

fn is_markdown_path(path: &str) -> bool {
    if path == "-" {
        return false;
    }
    matches!(
        Path::new(path)
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref(),
        Some("md" | "markdown")
    )
}

fn flag_overrides(args: &Args) -> Map<String, Value> {
    let mut map = Map::new();
    if let Some(theme) = &args.theme {
        map.insert("theme".to_string(), Value::String(theme.clone()));
    }
    if let Some(w) = args.width {
        map.insert("width".to_string(), serde_json::json!(f64::from(w)));
    }
    if let Some(h) = args.height {
        map.insert("height".to_string(), serde_json::json!(f64::from(h)));
    }
    if let Some(bg) = &args.background {
        map.insert("background_color".to_string(), Value::String(bg.clone()));
    }
    if let Some(ff) = &args.font_family {
        map.insert("font_family".to_string(), Value::String(ff.clone()));
    }
    map
}

fn build_markdown_options(
    args: &Args,
    config: &Map<String, Value>,
    mode: MarkdownMode,
    scale: Option<f32>,
    quality: Option<u8>,
    font_salt: Option<&str>,
) -> MarkdownOptions {
    let mut opts = MarkdownOptions::default();
    opts.defaults = config.clone();
    opts.overrides = flag_overrides(args);
    opts.mode = mode;
    opts.scale = scale;
    opts.quality = quality;
    opts.font_salt = font_salt.map(ToString::to_string);
    opts
}

fn check_markdown(input: &str, args: &Args, config: &Map<String, Value>) -> Result<bool, Failure> {
    if args.chart_type.is_some() {
        return Err(Failure::usage("--type does not apply to Markdown input"));
    }
    if args.language.is_some() {
        return Err(Failure::usage(
            "--language does not apply to Markdown input",
        ));
    }
    let text = fs::read_to_string(input)
        .map_err(|e| Failure::fail(format!("cannot read {input}: {e}")))?;
    let opts = build_markdown_options(args, config, MarkdownMode::Inline, None, None, None);
    let out = render_markdown(&text, &opts);
    if out.issues.is_empty() {
        if !args.quiet {
            eprintln!("{input}: ok");
        }
        Ok(true)
    } else {
        for issue in &out.issues {
            eprintln!("{input}:{}: {}", issue.line, issue.message);
        }
        Ok(false)
    }
}

fn render_markdown_input(
    input: &str,
    args: &Args,
    config: &Map<String, Value>,
    font_salt: Option<&str>,
) -> Result<(), Failure> {
    if args.chart_type.is_some() {
        return Err(Failure::usage("--type does not apply to Markdown input"));
    }
    if args.language.is_some() {
        return Err(Failure::usage(
            "--language does not apply to Markdown input",
        ));
    }
    let Some(out_arg) = args.output.as_deref() else {
        return Err(Failure::usage(
            "Markdown input needs -o <file.md>, -o <dir>/ or -o -",
        ));
    };

    let is_stdout = out_arg == "-";
    if is_stdout && args.artefacts.is_some() {
        return Err(Failure::usage("-a needs -o <file> or <dir>/"));
    }

    let is_inline = args.inline || is_stdout;
    let fmt = args.format.unwrap_or(Format::Svg);
    if is_inline && fmt != Format::Svg {
        return Err(Failure::usage("--inline embeds SVG; drop -e"));
    }
    check_output_format(fmt)?;

    if !is_inline
        && let Some(dir) = &args.artefacts
        && Path::new(dir).is_absolute()
    {
        return Err(Failure::usage("-a requires a relative directory path"));
    }

    let md_path: Option<PathBuf> = if is_stdout {
        None
    } else {
        let p = Path::new(out_arg);
        let is_dir = out_arg.ends_with('/') || out_arg.ends_with('\\') || p.is_dir();
        if is_dir {
            let file_name = Path::new(input)
                .file_name()
                .ok_or_else(|| Failure::usage("cannot determine input file name"))?;
            Some(p.join(file_name))
        } else {
            Some(p.to_path_buf())
        }
    };

    if let Some(target) = &md_path
        && target.exists()
        && let (Ok(target_canon), Ok(input_canon)) =
            (fs::canonicalize(target), fs::canonicalize(input))
        && target_canon == input_canon
    {
        return Err(Failure::usage(
            "refusing to overwrite the input; choose another -o",
        ));
    }

    let text = fs::read_to_string(input)
        .map_err(|e| Failure::fail(format!("cannot read {input}: {e}")))?;

    if let Some(target) = &md_path
        && let Some(parent) = target.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| {
            Failure::fail(format!("cannot create directory {}: {e}", parent.display()))
        })?;
    }

    let (mode, assets_dir) = if is_inline {
        (MarkdownMode::Inline, PathBuf::new())
    } else {
        let md_dir = md_path
            .as_ref()
            .and_then(|p| p.parent())
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let (link_prefix, assets_dir) = match args.artefacts.as_deref() {
            Some(raw) => {
                let normalized = raw.replace('\\', "/");
                let trimmed = normalized.trim_end_matches('/');
                if trimmed.is_empty() || trimmed == "." {
                    (String::new(), md_dir.to_path_buf())
                } else {
                    (format!("{trimmed}/"), md_dir.join(raw))
                }
            }
            None => (String::new(), md_dir.to_path_buf()),
        };
        (
            MarkdownMode::External {
                link_prefix,
                extension: fmt.extension().to_string(),
            },
            assets_dir,
        )
    };

    let raster_scale = if fmt == Format::Svg { None } else { args.scale };
    let supports_quality = matches!(fmt, Format::Png | Format::Jpeg | Format::Avif);
    if !supports_quality && args.quality.is_some_and(|q| q > 0) && !args.quiet {
        eprintln!("charts-rs: --quality applies to png, jpg or avif output only");
    }
    let raster_quality = if supports_quality { args.quality } else { None };
    let opts = build_markdown_options(args, config, mode, raster_scale, raster_quality, font_salt);
    let out = render_markdown(&text, &opts);

    let mut written = 0usize;
    let mut cached = 0usize;
    for img in out.images {
        let img_path = assets_dir.join(&img.file_name);
        if img_path.exists() {
            cached += 1;
        } else {
            fs::create_dir_all(&assets_dir).map_err(|e| {
                Failure::fail(format!(
                    "cannot create directory {}: {e}",
                    assets_dir.display()
                ))
            })?;
            let bytes = encode(img.svg, fmt, args.scale, raster_quality, args.quiet, input)?;
            fs::write(&img_path, &bytes)
                .map_err(|e| Failure::fail(format!("cannot write {}: {e}", img_path.display())))?;
            written += 1;
        }
    }

    write_output(md_path.as_deref(), out.markdown.as_bytes())?;

    for issue in &out.issues {
        eprintln!("{input}:{}: {}", issue.line, issue.message);
    }
    if !args.quiet {
        eprintln!(
            "{input}: {} chart blocks, {written} written, {cached} cached, {} errors",
            out.blocks,
            out.issues.len()
        );
    }

    if !out.issues.is_empty() {
        return Err(Failure::fail(format!(
            "{} chart blocks failed",
            out.issues.len()
        )));
    }
    Ok(())
}

fn load_config(path: Option<&str>) -> Result<Map<String, Value>, Failure> {
    let Some(path) = path else {
        return Ok(Map::new());
    };
    let mut content = fs::read_to_string(path)
        .map_err(|e| Failure::fail(format!("cannot read config {path}: {e}")))?;
    strip_utf8_bom(&mut content);
    let val: Value = serde_json::from_str(&content)
        .map_err(|e| Failure::usage(format!("config file {path} is not valid JSON: {e}")))?;
    match val {
        Value::Object(map) => Ok(map),
        _ => Err(Failure::usage(format!(
            "config file {path} must be a JSON object"
        ))),
    }
}

fn strip_dot_ws_and_comments(mut s: &str) -> Option<&str> {
    loop {
        s = s.trim_start();
        if s.starts_with("//") || s.starts_with('#') {
            let nl = s.find('\n')?;
            s = &s[nl + 1..];
            continue;
        }
        if s.starts_with("/*") {
            let end = s.find("*/")?;
            s = &s[end + 2..];
            continue;
        }
        return Some(s);
    }
}

fn skip_dot_optional_id(s: &str) -> &str {
    if let Some(after_q) = s.strip_prefix('"') {
        let mut chars = after_q.char_indices();
        while let Some((idx, ch)) = chars.next() {
            if ch == '\\' {
                chars.next();
                continue;
            }
            if ch == '"' {
                return &after_q[idx + 1..];
            }
        }
        return "";
    }
    let end = s
        .find(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '.' && c != '-')
        .unwrap_or(s.len());
    &s[end..]
}

fn looks_like_dot_source(text: &str) -> bool {
    let s = text.trim_start_matches('\u{feff}');
    let Some(s) = strip_dot_ws_and_comments(s) else {
        return false;
    };
    let word_len = s
        .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .unwrap_or(s.len());
    let first = &s[..word_len];
    if first.eq_ignore_ascii_case("strict") {
        let Some(rest) = strip_dot_ws_and_comments(&s[word_len..]) else {
            return false;
        };
        let second_len = rest
            .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .unwrap_or(rest.len());
        let second = &rest[..second_len];
        return second.eq_ignore_ascii_case("digraph") || second.eq_ignore_ascii_case("graph");
    }
    if first.eq_ignore_ascii_case("digraph") {
        return true;
    }
    if first.eq_ignore_ascii_case("graph") {
        let Some(rest) = strip_dot_ws_and_comments(&s[word_len..]) else {
            return false;
        };
        if rest.starts_with('{') {
            return true;
        }
        let after_id = skip_dot_optional_id(rest);
        let Some(after_id) = strip_dot_ws_and_comments(after_id) else {
            return false;
        };
        return after_id.starts_with('{');
    }
    false
}

fn is_language_enabled(lang: DiagramLanguage) -> bool {
    (lang == DiagramLanguage::Mermaid && cfg!(feature = "mermaid"))
        || (lang == DiagramLanguage::Dot && cfg!(feature = "dot"))
        || (lang == DiagramLanguage::Dbml && cfg!(feature = "dbml"))
        || (lang == DiagramLanguage::WaveDrom && cfg!(feature = "wavedrom"))
        || (lang == DiagramLanguage::PlantUml && cfg!(feature = "plantuml"))
        || (lang == DiagramLanguage::Svgbob && cfg!(feature = "svgbob"))
        || (lang == DiagramLanguage::C4 && cfg!(feature = "c4"))
        || (lang == DiagramLanguage::D2 && cfg!(feature = "d2"))
}

fn parse_language_arg(raw: &str) -> Result<DiagramLanguage, Failure> {
    DiagramLanguage::parse(raw).ok_or_else(|| {
        Failure::usage(format!(
            "unknown diagram language `{raw}` (see --list-languages)"
        ))
    })
}

#[cfg(feature = "sources")]
fn validate_source_format_arg(raw_fmt: &str) -> Result<SourceFormat, Failure> {
    SourceFormat::parse(raw_fmt).ok_or_else(|| {
        let known: Vec<&str> = list_source_formats().into_iter().map(|i| i.slug).collect();
        Failure::usage(format!(
            "unknown source format `{raw_fmt}`; expected one of: {}",
            known.join(", ")
        ))
    })
}

#[cfg(not(feature = "sources"))]
fn validate_source_format_arg(_raw_fmt: &str) -> Result<(), Failure> {
    Err(Failure::usage(
        "source transpilation (`--source-format`) is disabled in this build (rebuild with `--features cli` or `--features sources`)",
    ))
}

fn build_diagram_job(
    input_path: &str,
    label: String,
    lang: DiagramLanguage,
    source: String,
    args: &Args,
    config: &Map<String, Value>,
) -> Job {
    let mut options = config.clone();
    options.insert("source".to_string(), Value::String(source.clone()));
    for (k, v) in flag_overrides(args) {
        options.insert(k, v);
    }
    Job {
        input_path: input_path.to_string(),
        label,
        chart_type: lang.as_str().to_string(),
        language: Some(lang),
        source: Some(source),
        options: Value::Object(options),
    }
}

fn build_job(path: &str, args: &Args, config: &Map<String, Value>) -> Result<Job, Failure> {
    let label = if path == "-" {
        "<stdin>".to_string()
    } else {
        path.to_string()
    };

    let mut text = if path == "-" {
        let mut buf = String::new();
        io::stdin()
            .read_to_string(&mut buf)
            .map_err(|e| Failure::fail(format!("cannot read <stdin>: {e}")))?;
        buf
    } else {
        fs::read_to_string(path).map_err(|e| Failure::fail(format!("cannot read {path}: {e}")))?
    };
    strip_utf8_bom(&mut text);

    if let Some(raw_fmt) = &args.source_format {
        #[cfg(feature = "sources")]
        {
            let fmt = validate_source_format_arg(raw_fmt)?;
            let converted =
                convert_source(fmt, &text).map_err(|e| Failure::fail(format!("{label}: {e}")))?;
            return Ok(build_diagram_job(
                path,
                label,
                converted.language,
                converted.source,
                args,
                config,
            ));
        }
        #[cfg(not(feature = "sources"))]
        {
            let () = validate_source_format_arg(raw_fmt)?;
            unreachable!();
        }
    }

    if let Some(raw_lang) = &args.language {
        let lang = parse_language_arg(raw_lang)?;
        return Ok(build_diagram_job(path, label, lang, text, args, config));
    }

    let kind = if path == "-" {
        InputKind::Auto
    } else {
        let ext = Path::new(path)
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase);
        match ext.as_deref() {
            Some("mmd" | "mermaid") => InputKind::Mermaid,
            Some("dot" | "gv") => InputKind::Dot,
            Some("wavedrom") => InputKind::WaveDrom,
            Some("bob" | "svgbob") => InputKind::Svgbob,
            Some("dsl" | "c4") => InputKind::C4,
            Some("dbml") => InputKind::Dbml,
            Some("puml" | "plantuml" | "iuml" | "pu") => InputKind::PlantUml,
            Some("d2") => InputKind::D2,
            Some("json") => InputKind::Json,
            _ => InputKind::Auto,
        }
    };

    let resolved = match kind {
        InputKind::Auto => {
            if text.trim_start().starts_with('{') {
                InputKind::Json
            } else if looks_like_dot_source(&text) {
                InputKind::Dot
            } else {
                InputKind::Mermaid
            }
        }
        other => other,
    };

    let mut options = config.clone();
    let chart_type = match resolved {
        InputKind::Mermaid
        | InputKind::Auto
        | InputKind::Dot
        | InputKind::WaveDrom
        | InputKind::Svgbob
        | InputKind::C4
        | InputKind::Dbml
        | InputKind::PlantUml
        | InputKind::D2 => {
            let (slug, display_name, enabled) = match resolved {
                InputKind::Mermaid | InputKind::Auto => ("mermaid", "Mermaid", true),
                InputKind::Dot => ("dot", "DOT", cfg!(feature = "dot")),
                InputKind::WaveDrom => ("wavedrom", "WaveDrom", cfg!(feature = "wavedrom")),
                InputKind::Svgbob => ("svgbob", "svgbob", cfg!(feature = "svgbob")),
                InputKind::C4 => ("c4", "C4", cfg!(feature = "c4")),
                InputKind::Dbml => ("dbml", "DBML", cfg!(feature = "dbml")),
                InputKind::PlantUml => ("plantuml", "PlantUML", cfg!(feature = "plantuml")),
                InputKind::D2 => ("d2", "D2", cfg!(feature = "d2")),
                InputKind::Json => unreachable!(),
            };
            check_source_input(
                args.chart_type.as_deref(),
                &label,
                slug,
                display_name,
                enabled,
            )?;
            options.insert("source".to_string(), Value::String(text));
            slug.to_string()
        }
        InputKind::Json => {
            let doc: Value = serde_json::from_str(&text)
                .map_err(|e| Failure::fail(format!("{label}: invalid JSON: {e}")))?;
            let Value::Object(doc_map) = doc else {
                return Err(Failure::fail(format!("{label}: expected a JSON object")));
            };
            let doc_type = doc_map
                .get("type")
                .and_then(Value::as_str)
                .map(ToString::to_string);
            for (k, v) in doc_map {
                options.insert(k, v);
            }
            match args.chart_type.as_deref() {
                Some(t) => t.to_string(),
                None => match doc_type {
                    Some(t) => t,
                    None => {
                        return Err(Failure::fail(format!(
                            "{label}: no chart type; add \"type\" to the JSON or pass --type (one of: {})",
                            list_chart_types().join(", ")
                        )));
                    }
                },
            }
        }
    };

    for (k, v) in flag_overrides(args) {
        options.insert(k, v);
    }

    Ok(Job {
        input_path: path.to_string(),
        label,
        chart_type,
        language: None,
        source: None,
        options: Value::Object(options),
    })
}

fn check_source_input(
    chart_type_flag: Option<&str>,
    label: &str,
    slug: &str,
    display_name: &str,
    enabled: bool,
) -> Result<(), Failure> {
    if !enabled {
        return Err(Failure::usage(format!(
            "{label}: {display_name} support is disabled in this build (rebuild with `--features cli` or `--features {slug}`)"
        )));
    }
    if let Some(t) = chart_type_flag
        && t != slug
    {
        return Err(Failure::usage(format!(
            "--type {t} needs a JSON document; {label} is {display_name} source"
        )));
    }
    Ok(())
}

fn validate_chart_job_issues(job: &Job) -> Vec<String> {
    match validate_chart_json(&job.chart_type, &job.options) {
        Ok(issues) => issues
            .into_iter()
            .map(|issue| {
                let mut line = if let Some(line_no) = issue.line {
                    format!("{}:{line_no}: {}", job.label, issue.message)
                } else if !issue.path.is_empty() {
                    format!("{}: {}: {}", job.label, issue.path, issue.message)
                } else {
                    format!("{}: {}", job.label, issue.message)
                };
                if let Some(suggestion) = issue.suggestion
                    && !issue.message.contains(&suggestion)
                {
                    line.push_str(&format!(" (did you mean `{suggestion}`?)"));
                }
                line
            })
            .collect(),
        Err(err) => vec![format!("{}: {err}", job.label)],
    }
}

fn validate_job(job: &Job) -> Vec<String> {
    if let (Some(lang), Some(src)) = (job.language, job.source.as_deref()) {
        let diag = validate_diagram(lang, src);
        let msgs: Vec<String> = diag
            .issues
            .into_iter()
            .filter(|issue| issue.severity == DiagramSeverity::Error)
            .map(|issue| {
                let mut line = if let Some(line_no) = issue.line {
                    format!("{}:{line_no}: {}", job.label, issue.message)
                } else {
                    format!("{}: {}", job.label, issue.message)
                };
                if let Some(suggestion) = issue.suggestion
                    && !issue.message.contains(&suggestion)
                {
                    line.push_str(&format!(" ({suggestion})"));
                }
                line
            })
            .collect();
        if !msgs.is_empty() || !is_language_enabled(lang) {
            return msgs;
        }
    }

    validate_chart_job_issues(job)
}

fn encode(
    svg: String,
    fmt: Format,
    scale: Option<f32>,
    quality: Option<u8>,
    quiet: bool,
    #[cfg_attr(
        not(any(
            feature = "pdf",
            feature = "png",
            feature = "jpeg",
            feature = "webp",
            feature = "avif"
        )),
        allow(unused_variables)
    )]
    label: &str,
) -> Result<Vec<u8>, Failure> {
    if !matches!(fmt, Format::Png | Format::Jpeg | Format::Avif)
        && quality.is_some_and(|q| q > 0)
        && !quiet
    {
        eprintln!("charts-rs: --quality applies to png, jpg or avif output only");
    }

    if fmt == Format::Svg {
        if let Some(scale) = scale
            && (scale - 1.0).abs() > f32::EPSILON
            && !quiet
        {
            let kinds = if cfg!(feature = "pdf") {
                "raster or PDF"
            } else {
                "raster"
            };
            eprintln!("charts-rs: --scale applies to {kinds} output only");
        }
        return Ok(svg.into_bytes());
    }

    if fmt == Format::Pdf {
        #[cfg(feature = "pdf")]
        {
            let mut opts = PdfOptions::default();
            if let Some(s) = scale {
                opts.scale = s;
            }
            return svg_to_pdf_with(&svg, &opts)
                .map_err(|e| Failure::fail(format!("{label}: {e}")));
        }
        #[cfg(not(feature = "pdf"))]
        {
            return Err(Failure::usage(
                "PDF output is disabled in this build (rebuild with `--features cli` or `--features pdf`)",
            ));
        }
    }

    #[cfg(any(feature = "png", feature = "jpeg", feature = "webp", feature = "avif"))]
    {
        let (target_w, target_h) = match scale {
            Some(scale) if (scale - 1.0).abs() > f32::EPSILON => {
                let (w, h) = svg_size(&svg)
                    .ok_or_else(|| Failure::fail(format!("{label}: cannot read SVG dimensions")))?;
                let tw = (w * scale).round();
                let th = (h * scale).round();
                if !(1.0..=MAX_RASTER_DIM).contains(&tw) || !(1.0..=MAX_RASTER_DIM).contains(&th) {
                    return Err(Failure::fail(format!(
                        "scaled size {tw}x{th} px is outside 1..={}",
                        MAX_RASTER_DIM as u32
                    )));
                }
                (Some(tw as u32), None)
            }
            _ => (None, None),
        };

        let mut raster_opts = RasterOptions::default();
        raster_opts.width = target_w;
        raster_opts.height = target_h;
        raster_opts.max_pixels = u64::MAX;
        raster_opts.quality = quality;

        match fmt {
            #[cfg(feature = "png")]
            Format::Png => svg_to_png_with(&svg, &raster_opts),
            #[cfg(feature = "jpeg")]
            Format::Jpeg => svg_to_jpeg_with(&svg, &raster_opts),
            #[cfg(feature = "webp")]
            Format::Webp => svg_to_webp_with(&svg, &raster_opts),
            #[cfg(feature = "avif")]
            Format::Avif => svg_to_avif_with(&svg, &raster_opts),
            _ => return check_output_format(fmt).map(|()| unreachable!()),
        }
        .map_err(|e| Failure::fail(format!("{label}: {e}")))
    }
    #[cfg(not(any(feature = "png", feature = "jpeg", feature = "webp", feature = "avif")))]
    {
        check_output_format(fmt).map(|()| unreachable!())
    }
}

fn check_output_format(fmt: Format) -> Result<(), Failure> {
    match fmt {
        Format::Svg => Ok(()),
        Format::Pdf if cfg!(feature = "pdf") => Ok(()),
        Format::Png if cfg!(feature = "png") => Ok(()),
        Format::Jpeg if cfg!(feature = "jpeg") => Ok(()),
        Format::Webp if cfg!(feature = "webp") => Ok(()),
        Format::Avif if cfg!(feature = "avif") => Ok(()),
        Format::Pdf => Err(Failure::usage(
            "PDF output is disabled in this build (rebuild with `--features cli` or `--features pdf`)",
        )),
        Format::Png => Err(Failure::usage(
            "PNG output is disabled in this build (rebuild with `--features cli` or `--features png`)",
        )),
        Format::Jpeg => Err(Failure::usage(
            "JPEG output is disabled in this build (rebuild with `--features cli` or `--features jpeg`)",
        )),
        Format::Webp => Err(Failure::usage(
            "WebP output is disabled in this build (rebuild with `--features cli` or `--features webp`)",
        )),
        Format::Avif => Err(Failure::usage(
            "AVIF output is disabled in this build (rebuild with `--features cli` or `--features avif`)",
        )),
    }
}

fn write_output(dest: Option<&Path>, bytes: &[u8]) -> Result<(), Failure> {
    match dest {
        None => {
            let stdout = io::stdout();
            let mut handle = stdout.lock();
            handle
                .write_all(bytes)
                .and_then(|()| handle.flush())
                .map_err(|e| Failure::fail(format!("cannot write stdout: {e}")))?;
        }
        Some(path) => {
            fs::write(path, bytes)
                .map_err(|e| Failure::fail(format!("cannot write {}: {e}", path.display())))?;
        }
    }
    Ok(())
}

fn render_job(job: &Job, args: &Args) -> Result<(), Failure> {
    let fmt = resolve_format(args.format, args.output.as_deref())?;
    check_output_format(fmt)?;

    if let (Some(lang), Some(src)) = (job.language, job.source.as_deref())
        && (!is_language_enabled(lang) || !validate_diagram(lang, src).valid)
    {
        render_diagram(lang, src, &Default::default())
            .map_err(|e| Failure::fail(format!("{}: {e}", job.label)))?;
    }
    let svg = render_chart_from_value(&job.chart_type, &job.options)
        .map_err(|e| Failure::fail(format!("{}: {e}", job.label)))?;

    let dest: Option<PathBuf> = match args.output.as_deref() {
        Some("-") => None,
        Some(path) => Some(PathBuf::from(path)),
        None if job.input_path == "-" => None,
        None => Some(PathBuf::from(format!(
            "{}.{}",
            job.input_path,
            fmt.extension()
        ))),
    };

    let bytes = encode(svg, fmt, args.scale, args.quality, args.quiet, &job.label)?;
    write_output(dest.as_deref(), &bytes)
}

fn resolve_format(explicit: Option<Format>, output: Option<&str>) -> Result<Format, Failure> {
    if let Some(fmt) = explicit {
        return Ok(fmt);
    }
    if let Some(out) = output
        && out != "-"
    {
        return Path::new(out)
            .extension()
            .and_then(|e| e.to_str())
            .and_then(Format::parse)
            .ok_or_else(|| {
                let exts = supported_extensions();
                Failure::usage(format!("cannot tell the format of {out}; use {exts} or -e"))
            });
    }
    Ok(Format::Svg)
}

#[cfg(any(feature = "png", feature = "jpeg", feature = "webp", feature = "avif"))]
fn svg_size(svg: &str) -> Option<(f32, f32)> {
    let start = svg.find("<svg")?;
    let rest = &svg[start..];
    let end = rest.find('>')?;
    let tag = &rest[..end];
    Some((
        parse_svg_attr(tag, "width")?,
        parse_svg_attr(tag, "height")?,
    ))
}

#[cfg(any(feature = "png", feature = "jpeg", feature = "webp", feature = "avif"))]
fn parse_svg_attr(tag: &str, attr: &str) -> Option<f32> {
    let needle = format!(" {attr}=\"");
    let pos = tag.find(&needle)?;
    let value_start = pos + needle.len();
    let value_end = tag[value_start..].find('"')?;
    let raw = &tag[value_start..value_start + value_end];
    let num = raw.strip_suffix("px").unwrap_or(raw);
    let val: f32 = num.parse().ok()?;
    (val.is_finite() && val > 0.0).then_some(val)
}
