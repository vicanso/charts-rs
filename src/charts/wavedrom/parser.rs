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

//! Semantic AST and strict subset validation for WaveDrom timing diagrams
//! (`signal`) and register bitfields (`reg`).

use std::collections::HashSet;

use super::super::color::{Color, parse_css_color};
use super::super::error::{Error, Result};
use super::super::limits;
use super::json5::{JsonNumber, ObjectEntry, SpannedValue, ValueKind, parse_json5};

const MAX_SIGNAL_LANES: usize = 512;
const MAX_WAVE_CYCLES: usize = 2048;
const MAX_BITFIELD_BITS: usize = 4096;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum WaveDromSpec {
    Signal(SignalDiagram),
    Bitfield(BitfieldDiagram),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum WaveSkin {
    #[default]
    Default,
    Narrow,
    Lowkey,
    Dark,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SignalDiagram {
    pub(crate) items: Vec<SignalItem>,
    pub(crate) edges: Vec<EdgeSpec>,
    pub(crate) head: Option<HeaderFooter>,
    pub(crate) foot: Option<HeaderFooter>,
    pub(crate) config: SignalConfig,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SignalConfig {
    pub(crate) hscale: f32,
    pub(crate) skin: WaveSkin,
}

impl Default for SignalConfig {
    fn default() -> Self {
        Self {
            hscale: 1.0,
            skin: WaveSkin::Default,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HeaderFooter {
    pub(crate) text: Option<String>,
    pub(crate) tick: Option<f32>,
    pub(crate) tock: Option<f32>,
    pub(crate) every: usize,
}

impl Default for HeaderFooter {
    fn default() -> Self {
        Self {
            text: None,
            tick: None,
            tock: None,
            every: 1,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum SignalItem {
    Spacer,
    Lane(SignalLane),
    Group {
        name: String,
        items: Vec<SignalItem>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WaveToken {
    Low,
    High,
    Unknown,
    HighZ,
    DataDefault,
    DataColor(u8),
    PosPulse,
    PosPulseArrow,
    NegPulse,
    NegPulseArrow,
    LowSharp,
    LowSharpArrow,
    HighSharp,
    HighSharpArrow,
    PullUp,
    PullDown,
    Repeat,
    Gap,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SignalLane {
    pub(crate) name: String,
    pub(crate) wave: Vec<WaveToken>,
    pub(crate) data: Vec<String>,
    pub(crate) phase: f32,
    pub(crate) period: f32,
    pub(crate) hscale: f32,
    pub(crate) node: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EdgePathKind {
    Straight,
    Spline,
    StraightToCurve,
    CurveToStraight,
    OrthoHV,
    OrthoVH,
    OrthoHVH,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct EdgeSpec {
    pub(crate) from: char,
    pub(crate) to: char,
    pub(crate) start_arrow: bool,
    pub(crate) end_arrow: bool,
    pub(crate) kind: EdgePathKind,
    pub(crate) label: String,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BitfieldDiagram {
    pub(crate) fields: Vec<BitfieldEntry>,
    pub(crate) config: BitfieldConfig,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum BitfieldColor {
    Default,
    Palette(u8),
    Custom(Color),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BitfieldEntry {
    pub(crate) bits: usize,
    pub(crate) name: Option<String>,
    pub(crate) attr: Vec<String>,
    pub(crate) color: BitfieldColor,
    pub(crate) rotate: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BitfieldConfig {
    pub(crate) bits: Option<usize>,
    pub(crate) lanes: usize,
    pub(crate) hspace: Option<f32>,
    pub(crate) vspace: f32,
    pub(crate) fontsize: f32,
    pub(crate) hflip: bool,
    pub(crate) vflip: bool,
    pub(crate) compact: bool,
    pub(crate) label_left: Vec<String>,
    pub(crate) label_right: Vec<String>,
}

impl Default for BitfieldConfig {
    fn default() -> Self {
        Self {
            bits: None,
            lanes: 1,
            hspace: None,
            vspace: 80.0,
            fontsize: 14.0,
            hflip: false,
            vflip: false,
            compact: false,
            label_left: Vec::new(),
            label_right: Vec::new(),
        }
    }
}

fn err(
    line: Option<usize>,
    code: &'static str,
    message: impl Into<String>,
    suggestion: impl Into<String>,
) -> Error {
    Error::Diagram {
        language: "wavedrom",
        line,
        code,
        message: message.into(),
        suggestion: Some(suggestion.into()),
    }
}

fn tagged_err(
    line: Option<usize>,
    code: super::super::error_codes::ErrorCode,
    feature: super::super::error_codes::FeatureTag,
    message: impl Into<String>,
    suggestion: impl Into<String>,
) -> Error {
    let sug: String = suggestion.into();
    super::super::diag::Diag::diagram("wavedrom", code, line, message)
        .with_feature(feature)
        .with_suggestion(sug)
        .into_tagged_error()
}

fn as_object<'a>(val: &'a SpannedValue, ctx: &str) -> Result<&'a [ObjectEntry]> {
    match &val.kind {
        ValueKind::Object(entries) => Ok(entries),
        _ => Err(err(
            Some(val.line),
            "invalid_type",
            format!("{ctx} must be an object, got {}", val.type_name()),
            format!("Replace {ctx} with a JSON/JSON5 object `{{ ... }}`."),
        )),
    }
}

fn as_array<'a>(val: &'a SpannedValue, ctx: &str) -> Result<&'a [SpannedValue]> {
    match &val.kind {
        ValueKind::Array(items) => Ok(items),
        _ => Err(err(
            Some(val.line),
            "invalid_type",
            format!("{ctx} must be an array, got {}", val.type_name()),
            format!("Replace {ctx} with a JSON/JSON5 array `[ ... ]`."),
        )),
    }
}

fn as_string<'a>(val: &'a SpannedValue, ctx: &str) -> Result<&'a str> {
    match &val.kind {
        ValueKind::Str(s) => Ok(s.as_str()),
        _ => Err(err(
            Some(val.line),
            "invalid_type",
            format!("{ctx} must be a string, got {}", val.type_name()),
            format!("Provide a string value for {ctx}."),
        )),
    }
}

fn as_f32(val: &SpannedValue, ctx: &str) -> Result<f32> {
    match &val.kind {
        ValueKind::Number(n) => {
            let v = n.as_f64() as f32;
            if !v.is_finite() {
                return Err(err(
                    Some(val.line),
                    "invalid_config",
                    format!("{ctx} must be a finite number"),
                    format!("Use a finite number for {ctx}."),
                ));
            }
            Ok(v)
        }
        _ => Err(err(
            Some(val.line),
            "invalid_type",
            format!("{ctx} must be a number, got {}", val.type_name()),
            format!("Provide a numeric value for {ctx}."),
        )),
    }
}

fn as_positive_usize(val: &SpannedValue, ctx: &str) -> Result<usize> {
    let n = match &val.kind {
        ValueKind::Number(n) => n.as_i64(),
        _ => {
            return Err(err(
                Some(val.line),
                "invalid_type",
                format!("{ctx} must be a positive integer, got {}", val.type_name()),
                format!("Provide a positive integer >= 1 for {ctx}."),
            ));
        }
    };
    match n {
        Some(v) if v >= 1 => Ok(v as usize),
        _ => Err(err(
            Some(val.line),
            "invalid_config",
            format!("{ctx} must be an integer >= 1"),
            format!("Set {ctx} to a positive integer (e.g. 1, 2, 4)."),
        )),
    }
}

fn as_bool(val: &SpannedValue, ctx: &str) -> Result<bool> {
    match &val.kind {
        ValueKind::Bool(b) => Ok(*b),
        _ => Err(err(
            Some(val.line),
            "invalid_type",
            format!("{ctx} must be a boolean, got {}", val.type_name()),
            format!("Use `true` or `false` for {ctx}."),
        )),
    }
}

fn scalar_to_string(val: &SpannedValue, ctx: &str) -> Result<String> {
    match &val.kind {
        ValueKind::Str(s) => Ok(s.clone()),
        ValueKind::Number(n) => Ok(format_json_number(*n)),
        ValueKind::Bool(b) => Ok(b.to_string()),
        _ => Err(err(
            Some(val.line),
            "invalid_data",
            format!(
                "{ctx} items must be strings or numbers, got {}",
                val.type_name()
            ),
            "Use string or numeric values inside `data` / `attr`.",
        )),
    }
}

fn format_json_number(n: JsonNumber) -> String {
    match n {
        JsonNumber::Int(i) => i.to_string(),
        JsonNumber::Float(f) => {
            if f.fract() == 0.0 && f.abs() < 1e15 {
                format!("{}", f as i64)
            } else {
                f.to_string()
            }
        }
    }
}

fn reject_unknown_field(entry: &ObjectEntry, ctx: &str, allowed: &[&str]) -> Error {
    err(
        Some(entry.key_line),
        "unknown_field",
        format!("unknown field `{}` in {ctx}", entry.key),
        format!("Allowed fields in {ctx}: {}.", allowed.join(", ")),
    )
}

pub(crate) fn parse_wavedrom(source: &str) -> Result<WaveDromSpec> {
    let root = parse_json5(source)?;
    let entries = match &root.kind {
        ValueKind::Object(entries) => entries,
        _ => {
            return Err(err(
                Some(root.line),
                "invalid_root",
                format!(
                    "WaveDrom root must be a JSON/JSON5 object, got {}",
                    root.type_name()
                ),
                "Wrap the diagram in `{ \"signal\": [...] }` or `{ \"reg\": [...] }`.",
            ));
        }
    };

    if let Some(assign_entry) = entries.iter().find(|e| e.key == "assign") {
        return Err(tagged_err(
            Some(assign_entry.key_line),
            super::super::error_codes::ErrorCode::UnsupportedSyntax,
            super::super::error_codes::FeatureTag::WaveDromAssign,
            "WaveDrom `assign` combinational logic schematics are outside the supported subset",
            "Use `signal` for digital timing waveforms or `reg` for register bitfields.",
        ));
    }

    let has_signal = entries.iter().any(|e| e.key == "signal");
    let has_reg = entries.iter().any(|e| e.key == "reg");

    match (has_signal, has_reg) {
        (true, true) => Err(err(
            Some(root.line),
            "ambiguous_diagram",
            "WaveDrom object cannot contain both `signal` and `reg`",
            "Use `signal` for a timing diagram OR `reg` for a register bitfield diagram.",
        )),
        (false, false) => Err(err(
            Some(root.line),
            "missing_diagram_body",
            "WaveDrom object must contain either a `signal` or `reg` array",
            "Add `\"signal\": [...]` for a timing waveform or `\"reg\": [...]` for a register bitfield.",
        )),
        (true, false) => parse_signal_diagram(entries).map(WaveDromSpec::Signal),
        (false, true) => parse_bitfield_diagram(entries).map(WaveDromSpec::Bitfield),
    }
}

fn parse_signal_diagram(entries: &[ObjectEntry]) -> Result<SignalDiagram> {
    const ALLOWED_ROOT: &[&str] = &["signal", "edge", "head", "foot", "config", "hscale"];

    let mut signal_val: Option<&SpannedValue> = None;
    let mut edge_val: Option<&SpannedValue> = None;
    let mut head_val: Option<&SpannedValue> = None;
    let mut foot_val: Option<&SpannedValue> = None;
    let mut config_val: Option<&SpannedValue> = None;
    let mut root_hscale: Option<f32> = None;

    for entry in entries {
        match entry.key.as_str() {
            "signal" => signal_val = Some(&entry.value),
            "edge" => edge_val = Some(&entry.value),
            "head" => head_val = Some(&entry.value),
            "foot" => foot_val = Some(&entry.value),
            "config" => config_val = Some(&entry.value),
            "hscale" => {
                if !matches!(entry.value.kind, ValueKind::Null) {
                    let hs = as_f32(&entry.value, "hscale")?;
                    if hs <= 0.0 || hs > 32.0 {
                        return Err(err(
                            Some(entry.value.line),
                            "invalid_config",
                            format!("`hscale` must be in (0, 32], got {hs}"),
                            "Set `hscale` to a positive scale such as `1` or `2`.",
                        ));
                    }
                    root_hscale = Some(hs);
                }
            }
            _ => {
                return Err(reject_unknown_field(
                    entry,
                    "WaveDrom signal root",
                    ALLOWED_ROOT,
                ));
            }
        }
    }

    let sig_val = signal_val.expect("checked has_signal");
    let sig_arr = as_array(sig_val, "`signal`")?;

    let mut items = Vec::with_capacity(sig_arr.len());
    let mut lane_count = 0usize;
    let mut non_spacer_count = 0usize;
    let mut max_eff_cycles = 0usize;
    let mut defined_nodes = HashSet::new();

    for item in sig_arr {
        items.push(parse_signal_item(
            item,
            0,
            &mut lane_count,
            &mut non_spacer_count,
            &mut max_eff_cycles,
            &mut defined_nodes,
        )?);
    }

    if lane_count == 0 || non_spacer_count == 0 {
        return Err(err(
            Some(sig_val.line),
            "empty_diagram",
            "`signal` array contains no signal lanes",
            "Add at least one signal object, e.g. `{ \"name\": \"clk\", \"wave\": \"p....\" }`.",
        ));
    }

    let mut config = if let Some(cv) = config_val {
        if matches!(cv.kind, ValueKind::Null) {
            SignalConfig::default()
        } else {
            parse_signal_config(cv)?
        }
    } else {
        SignalConfig::default()
    };
    if let Some(hs) = root_hscale
        && config_val.is_none()
    {
        config.hscale = hs;
    }

    let head = match head_val {
        Some(v) if !matches!(v.kind, ValueKind::Null) => Some(parse_header_footer(v, "head")?),
        _ => None,
    };
    let foot = match foot_val {
        Some(v) if !matches!(v.kind, ValueKind::Null) => Some(parse_header_footer(v, "foot")?),
        _ => None,
    };

    let mut edges = Vec::new();
    if let Some(ev) = edge_val
        && !matches!(ev.kind, ValueKind::Null)
    {
        let arr = as_array(ev, "`edge`")?;
        for item in arr {
            let raw = as_string(item, "`edge` entry")?;
            let spec = parse_edge_spec(raw, item.line, &defined_nodes)?;
            limits::charge_edges_diagram("wavedrom", Some(item.line), 1, "WaveDrom edge")?;
            edges.push(spec);
        }
    }

    Ok(SignalDiagram {
        items,
        edges,
        head,
        foot,
        config,
    })
}

fn parse_signal_item(
    val: &SpannedValue,
    group_depth: usize,
    lane_count: &mut usize,
    non_spacer_count: &mut usize,
    max_eff_cycles: &mut usize,
    defined_nodes: &mut HashSet<char>,
) -> Result<SignalItem> {
    match &val.kind {
        ValueKind::Array(group_arr) => {
            limits::check_nesting_diagram(
                "wavedrom",
                Some(val.line),
                group_depth + 1,
                "WaveDrom signal group",
            )?;
            if group_arr.is_empty() {
                return Err(err(
                    Some(val.line),
                    "invalid_group",
                    "signal group array cannot be empty",
                    "Start a group array with its group label string, e.g. `[\"Bus\", { ... }]`.",
                ));
            }
            let group_name = as_string(&group_arr[0], "signal group name")?.to_string();
            let mut children = Vec::with_capacity(group_arr.len().saturating_sub(1));
            for child in &group_arr[1..] {
                children.push(parse_signal_item(
                    child,
                    group_depth + 1,
                    lane_count,
                    non_spacer_count,
                    max_eff_cycles,
                    defined_nodes,
                )?);
            }
            Ok(SignalItem::Group {
                name: group_name,
                items: children,
            })
        }
        ValueKind::Object(entries) => {
            *lane_count += 1;
            if *lane_count > MAX_SIGNAL_LANES {
                return Err(tagged_err(
                    Some(val.line),
                    super::super::error_codes::ErrorCode::LimitExceeded,
                    super::super::error_codes::FeatureTag::LimitMaxNodes,
                    format!("signal diagram exceeds maximum lane count ({MAX_SIGNAL_LANES})"),
                    "Split large diagrams into multiple smaller WaveDrom blocks.",
                ));
            }
            limits::charge_nodes_diagram("wavedrom", Some(val.line), 1, "WaveDrom lane")?;
            if entries.is_empty() {
                return Ok(SignalItem::Spacer);
            }
            const ALLOWED_LANE: &[&str] =
                &["name", "wave", "data", "phase", "period", "hscale", "node"];
            let mut name = String::new();
            let mut wave = Vec::new();
            let mut data = Vec::new();
            let mut phase = 0.0_f32;
            let mut period = 1.0_f32;
            let mut hscale = 1.0_f32;
            let mut node = String::new();

            for entry in entries {
                match entry.key.as_str() {
                    "name" => {
                        if !matches!(entry.value.kind, ValueKind::Null) {
                            name = match &entry.value.kind {
                                ValueKind::Str(s) => s.clone(),
                                ValueKind::Number(n) => format_json_number(*n),
                                _ => {
                                    return Err(err(
                                        Some(entry.value.line),
                                        "invalid_type",
                                        format!(
                                            "signal `name` must be a string, got {}",
                                            entry.value.type_name()
                                        ),
                                        "Provide a string for `name`, e.g. `\"clk\"`.",
                                    ));
                                }
                            };
                        }
                    }
                    "wave" => {
                        if !matches!(entry.value.kind, ValueKind::Null) {
                            let raw_wave = as_string(&entry.value, "signal `wave`")?;
                            wave = parse_wave_tokens(raw_wave, entry.value.line)?;
                        }
                    }
                    "data" => {
                        if !matches!(entry.value.kind, ValueKind::Null) {
                            data = parse_wave_data(&entry.value)?;
                        }
                    }
                    "phase" => {
                        if !matches!(entry.value.kind, ValueKind::Null) {
                            phase = as_f32(&entry.value, "signal `phase`")?;
                        }
                    }
                    "period" => {
                        if !matches!(entry.value.kind, ValueKind::Null) {
                            period = as_f32(&entry.value, "signal `period`")?;
                            if period <= 0.0 || period > 64.0 {
                                return Err(err(
                                    Some(entry.value.line),
                                    "invalid_config",
                                    format!("signal `period` must be in (0, 64], got {period}"),
                                    "Set `period` to a positive number such as `1` or `2`.",
                                ));
                            }
                        }
                    }
                    "hscale" => {
                        if !matches!(entry.value.kind, ValueKind::Null) {
                            hscale = as_f32(&entry.value, "signal `hscale`")?;
                            if hscale <= 0.0 || hscale > 32.0 {
                                return Err(err(
                                    Some(entry.value.line),
                                    "invalid_config",
                                    format!("signal `hscale` must be in (0, 32], got {hscale}"),
                                    "Set `hscale` to a positive scale such as `1` or `2`.",
                                ));
                            }
                        }
                    }
                    "node" => {
                        if !matches!(entry.value.kind, ValueKind::Null) {
                            node = as_string(&entry.value, "signal `node`")?.to_string();
                            for ch in node.chars() {
                                if ch != '.' && ch != ' ' {
                                    defined_nodes.insert(ch);
                                }
                            }
                        }
                    }
                    _ => return Err(reject_unknown_field(entry, "signal lane", ALLOWED_LANE)),
                }
            }

            if !name.is_empty() || !wave.is_empty() || !node.is_empty() {
                *non_spacer_count += 1;
            }
            let eff_cycles = ((wave.len() as f32) * period * hscale).ceil() as usize;
            if eff_cycles > MAX_WAVE_CYCLES {
                return Err(tagged_err(
                    Some(val.line),
                    super::super::error_codes::ErrorCode::LimitExceeded,
                    super::super::error_codes::FeatureTag::LimitMaxNodes,
                    format!("signal waveform exceeds maximum cycle span ({MAX_WAVE_CYCLES})"),
                    "Shorten `wave` or reduce `period` / `hscale`.",
                ));
            }
            *max_eff_cycles = (*max_eff_cycles).max(eff_cycles);
            if let Some(lim) = limits::active_limits() {
                let budget = lim.max_nodes.saturating_mul(16);
                let grid_cells = (*lane_count).saturating_mul(*max_eff_cycles);
                if grid_cells > budget {
                    return Err(tagged_err(
                        Some(val.line),
                        super::super::error_codes::ErrorCode::LimitExceeded,
                        super::super::error_codes::FeatureTag::LimitMaxNodes,
                        format!(
                            "WaveDrom signal grid ({} lanes x {} cycles) exceeds max_nodes cell budget ({budget})",
                            *lane_count, *max_eff_cycles
                        ),
                        "Reduce signal lanes, waveform length, or increase `RenderLimits::max_nodes`.",
                    ));
                }
            }

            Ok(SignalItem::Lane(SignalLane {
                name,
                wave,
                data,
                phase,
                period,
                hscale,
                node,
            }))
        }
        _ => Err(err(
            Some(val.line),
            "invalid_type",
            format!(
                "`signal` entries must be signal objects or group arrays, got {}",
                val.type_name()
            ),
            "Use `{ \"name\": ..., \"wave\": ... }`, `{}` for a spacer, or `[\"Group\", ...]`.",
        )),
    }
}

fn parse_wave_tokens(raw: &str, line: usize) -> Result<Vec<WaveToken>> {
    let mut tokens = Vec::with_capacity(raw.len());
    for (idx, ch) in raw.chars().enumerate() {
        let tok = match ch {
            '0' => WaveToken::Low,
            '1' => WaveToken::High,
            'x' => WaveToken::Unknown,
            'z' => WaveToken::HighZ,
            '=' => WaveToken::DataDefault,
            '2'..='9' => WaveToken::DataColor((ch as u8) - b'0'),
            'p' => WaveToken::PosPulse,
            'P' => WaveToken::PosPulseArrow,
            'n' => WaveToken::NegPulse,
            'N' => WaveToken::NegPulseArrow,
            'l' => WaveToken::LowSharp,
            'L' => WaveToken::LowSharpArrow,
            'h' => WaveToken::HighSharp,
            'H' => WaveToken::HighSharpArrow,
            'u' => WaveToken::PullUp,
            'd' => WaveToken::PullDown,
            '.' => WaveToken::Repeat,
            '|' => WaveToken::Gap,
            'X' | 'Z' => {
                return Err(err(
                    Some(line),
                    "invalid_wave_token",
                    format!("invalid uppercase wave token `{ch}` at position {idx}"),
                    "WaveDrom uses lowercase `x` (unknown) and `z` (high-impedance).",
                ));
            }
            other => {
                return Err(err(
                    Some(line),
                    "invalid_wave_token",
                    format!("unsupported wave token `{other}` at position {idx}"),
                    "Allowed wave tokens: 0, 1, x, z, =, 2..9, p, P, n, N, l, L, h, H, u, d, ., |.",
                ));
            }
        };
        tokens.push(tok);
    }
    Ok(tokens)
}

fn parse_wave_data(val: &SpannedValue) -> Result<Vec<String>> {
    match &val.kind {
        ValueKind::Str(s) => Ok(s.split_whitespace().map(str::to_string).collect()),
        ValueKind::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(scalar_to_string(item, "`data`")?);
            }
            Ok(out)
        }
        _ => Err(err(
            Some(val.line),
            "invalid_data",
            format!(
                "`data` must be an array or whitespace-separated string, got {}",
                val.type_name()
            ),
            "Use `data: [\"A\", \"B\"]` or `data: \"A B\"`.",
        )),
    }
}

fn parse_signal_config(val: &SpannedValue) -> Result<SignalConfig> {
    const ALLOWED_CFG: &[&str] = &["hscale", "skin"];
    let entries = as_object(val, "`config`")?;
    let mut cfg = SignalConfig::default();
    for entry in entries {
        match entry.key.as_str() {
            "hscale" => {
                if !matches!(entry.value.kind, ValueKind::Null) {
                    let hs = as_f32(&entry.value, "`config.hscale`")?;
                    if hs <= 0.0 || hs > 32.0 {
                        return Err(err(
                            Some(entry.value.line),
                            "invalid_config",
                            format!("`config.hscale` must be in (0, 32], got {hs}"),
                            "Set `config.hscale` to a positive scale such as `1` or `2`.",
                        ));
                    }
                    cfg.hscale = hs;
                }
            }
            "skin" => {
                if !matches!(entry.value.kind, ValueKind::Null) {
                    let s = as_string(&entry.value, "`config.skin`")?;
                    cfg.skin = match s.to_ascii_lowercase().as_str() {
                        "default" => WaveSkin::Default,
                        "narrow" => WaveSkin::Narrow,
                        "lowkey" => WaveSkin::Lowkey,
                        "dark" => WaveSkin::Dark,
                        _ => {
                            return Err(tagged_err(
                                Some(entry.value.line),
                                super::super::error_codes::ErrorCode::UnsupportedSkin,
                                super::super::error_codes::FeatureTag::WaveDromUnsupportedSkin,
                                format!("unsupported WaveDrom skin `{s}`"),
                                "Supported WaveDrom skins: default, narrow, lowkey, dark.",
                            ));
                        }
                    };
                }
            }
            _ => return Err(reject_unknown_field(entry, "`config`", ALLOWED_CFG)),
        }
    }
    Ok(cfg)
}

fn parse_header_footer(val: &SpannedValue, section: &str) -> Result<HeaderFooter> {
    const ALLOWED_HF: &[&str] = &["text", "tick", "tock", "every"];
    let entries = as_object(val, &format!("`{section}`"))?;
    let mut hf = HeaderFooter::default();
    for entry in entries {
        match entry.key.as_str() {
            "text" => {
                if !matches!(entry.value.kind, ValueKind::Null) {
                    if matches!(entry.value.kind, ValueKind::Array(_)) {
                        return Err(tagged_err(
                            Some(entry.value.line),
                            super::super::error_codes::ErrorCode::UnsupportedSyntax,
                            super::super::error_codes::FeatureTag::WaveDromUnsupportedSyntax,
                            format!(
                                "JsonML array markup in `{section}.text` is outside the supported subset"
                            ),
                            format!(
                                "Use a plain string for `{section}.text`, e.g. `\"Timing Diagram\"`."
                            ),
                        ));
                    }
                    hf.text =
                        Some(as_string(&entry.value, &format!("`{section}.text`"))?.to_string());
                }
            }
            "tick" => {
                if !matches!(entry.value.kind, ValueKind::Null) {
                    hf.tick = Some(as_f32(&entry.value, &format!("`{section}.tick`"))?);
                }
            }
            "tock" => {
                if !matches!(entry.value.kind, ValueKind::Null) {
                    hf.tock = Some(as_f32(&entry.value, &format!("`{section}.tock`"))?);
                }
            }
            "every" => {
                if !matches!(entry.value.kind, ValueKind::Null) {
                    hf.every = as_positive_usize(&entry.value, &format!("`{section}.every`"))?;
                }
            }
            _ => {
                return Err(reject_unknown_field(
                    entry,
                    &format!("`{section}`"),
                    ALLOWED_HF,
                ));
            }
        }
    }
    Ok(hf)
}

const EDGE_OPS: &[(&str, bool, EdgePathKind, bool)] = &[
    ("<-|->", true, EdgePathKind::OrthoHVH, true),
    ("<|-|>", true, EdgePathKind::OrthoHVH, true),
    ("<-|>", true, EdgePathKind::OrthoHV, true),
    ("<|->", true, EdgePathKind::OrthoVH, true),
    ("<-~>", true, EdgePathKind::StraightToCurve, true),
    ("<~->", true, EdgePathKind::CurveToStraight, true),
    ("-|->", false, EdgePathKind::OrthoHVH, true),
    ("<-|", true, EdgePathKind::OrthoHV, false),
    ("<|-", true, EdgePathKind::OrthoVH, false),
    ("<-~", true, EdgePathKind::StraightToCurve, false),
    ("<~-", true, EdgePathKind::CurveToStraight, false),
    ("<->", true, EdgePathKind::Straight, true),
    ("<~>", true, EdgePathKind::Spline, true),
    ("-|-", false, EdgePathKind::OrthoHVH, false),
    ("-|>", false, EdgePathKind::OrthoHV, true),
    ("|->", false, EdgePathKind::OrthoVH, true),
    ("-~>", false, EdgePathKind::StraightToCurve, true),
    ("~->", false, EdgePathKind::CurveToStraight, true),
    ("<-", true, EdgePathKind::Straight, false),
    ("<~", true, EdgePathKind::Spline, false),
    ("-|", false, EdgePathKind::OrthoHV, false),
    ("|-", false, EdgePathKind::OrthoVH, false),
    ("-~", false, EdgePathKind::StraightToCurve, false),
    ("~-", false, EdgePathKind::CurveToStraight, false),
    ("->", false, EdgePathKind::Straight, true),
    ("~>", false, EdgePathKind::Spline, true),
    ("-", false, EdgePathKind::Straight, false),
    ("~", false, EdgePathKind::Spline, false),
];

fn is_edge_op_char(ch: char) -> bool {
    matches!(ch, '-' | '~' | '<' | '>' | '|')
}

fn parse_edge_spec(raw: &str, line: usize, defined_nodes: &HashSet<char>) -> Result<EdgeSpec> {
    let trimmed = raw.trim();
    let mut chars = trimmed.chars();
    let Some(from) = chars.next() else {
        return Err(err(
            Some(line),
            "invalid_edge",
            "edge specification cannot be empty",
            "Use WaveDrom edge syntax such as `a->b` or `a~>b delay`.",
        ));
    };
    if is_edge_op_char(from) {
        return Err(err(
            Some(line),
            "invalid_edge",
            format!("edge `{raw}` is missing a source node before the connector"),
            "Start edges with a single-character node ID, e.g. `a->b`.",
        ));
    }

    let after_from = chars.as_str();
    let rest = if after_from.starts_with(char::is_whitespace) {
        after_from.trim_start()
    } else {
        after_from
    };

    let matched = EDGE_OPS
        .iter()
        .find(|(op, _, _, _)| rest.starts_with(op))
        .copied();
    let Some((op, start_arrow, kind, end_arrow)) = matched else {
        return Err(err(
            Some(line),
            "invalid_edge",
            format!("invalid edge connector in `{raw}`"),
            "Supported edge connectors: `->`, `<-`, `<->`, `~>`, `<~`, `<~>`, `-~`, `~-`, `-~>`, `~->`, `-|`, `|-`, `-|>`, `|->`, `-|-`, `-|->`, `-`, `~`.",
        ));
    };

    let after_op = &rest[op.len()..];
    if after_op.starts_with(|c: char| is_edge_op_char(c)) {
        return Err(err(
            Some(line),
            "invalid_edge",
            format!("unsupported edge operator sequence in `{raw}`"),
            "Use standard WaveDrom edge connectors such as `a->b`, `a~>b`, `a-~b`, `a-|b`, or `a<->b`.",
        ));
    }

    let after_op_ws = if after_from.starts_with(char::is_whitespace) {
        after_op.trim_start()
    } else {
        after_op
    };

    let mut to_chars = after_op_ws.chars();
    let Some(to) = to_chars.next() else {
        return Err(err(
            Some(line),
            "invalid_edge",
            format!("edge `{raw}` is missing a target node after `{op}`"),
            "Specify a target node ID after the connector, e.g. `a->b`.",
        ));
    };
    if to.is_whitespace() || is_edge_op_char(to) {
        return Err(err(
            Some(line),
            "invalid_edge",
            format!("edge `{raw}` is missing a valid target node after `{op}`"),
            "Follow the connector immediately with a single-character node ID, e.g. `a->b label`.",
        ));
    }

    let tail = to_chars.as_str();
    if !tail.is_empty() && !tail.starts_with(char::is_whitespace) {
        return Err(err(
            Some(line),
            "invalid_edge",
            format!(
                "node IDs in `{raw}` must be single characters separated from the label by whitespace"
            ),
            "Separate the target node ID and label with a space, e.g. `a->b delay`.",
        ));
    }

    for node_id in [from, to] {
        if !defined_nodes.contains(&node_id) {
            let mut sorted: Vec<char> = defined_nodes.iter().copied().collect();
            sorted.sort_unstable();
            let avail = if sorted.is_empty() {
                "no nodes are currently defined".to_string()
            } else {
                let list: Vec<String> = sorted.into_iter().map(|c| c.to_string()).collect();
                format!("defined nodes: {}", list.join(", "))
            };
            return Err(err(
                Some(line),
                "undefined_node",
                format!("edge `{raw}` references undefined node `{node_id}`"),
                format!(
                    "Define `{node_id}` via `node: \"...{node_id}...\"` on a signal lane ({avail})."
                ),
            ));
        }
    }

    Ok(EdgeSpec {
        from,
        to,
        start_arrow,
        end_arrow,
        kind,
        label: tail.trim().to_string(),
    })
}

fn parse_bitfield_diagram(entries: &[ObjectEntry]) -> Result<BitfieldDiagram> {
    const ALLOWED_ROOT: &[&str] = &["reg", "config"];

    let mut reg_val: Option<&SpannedValue> = None;
    let mut config_val: Option<&SpannedValue> = None;

    for entry in entries {
        match entry.key.as_str() {
            "reg" => reg_val = Some(&entry.value),
            "config" => config_val = Some(&entry.value),
            _ => {
                return Err(reject_unknown_field(
                    entry,
                    "WaveDrom bitfield root",
                    ALLOWED_ROOT,
                ));
            }
        }
    }

    let reg_v = reg_val.expect("checked has_reg");
    let reg_arr = as_array(reg_v, "`reg`")?;
    if reg_arr.is_empty() {
        return Err(err(
            Some(reg_v.line),
            "empty_diagram",
            "`reg` array cannot be empty",
            "Add at least one bitfield entry such as `{ \"bits\": 8, \"name\": \"DATA\" }`.",
        ));
    }

    let mut fields = Vec::with_capacity(reg_arr.len());
    let mut total_field_bits = 0usize;
    for item in reg_arr {
        let parsed = parse_bitfield_entry(item)?;
        limits::charge_nodes_diagram("wavedrom", Some(item.line), 1, "WaveDrom bitfield")?;
        total_field_bits = total_field_bits.checked_add(parsed.bits).ok_or_else(|| {
            tagged_err(
                Some(item.line),
                super::super::error_codes::ErrorCode::LimitExceeded,
                super::super::error_codes::FeatureTag::LimitMaxNodes,
                "bitfield total bit width overflows",
                "Reduce register field bit widths.",
            )
        })?;
        if total_field_bits > MAX_BITFIELD_BITS {
            return Err(tagged_err(
                Some(item.line),
                super::super::error_codes::ErrorCode::LimitExceeded,
                super::super::error_codes::FeatureTag::LimitMaxNodes,
                format!("bitfield total width exceeds maximum ({MAX_BITFIELD_BITS} bits)"),
                "Keep bitfield registers within 4096 bits.",
            ));
        }
        fields.push(parsed);
    }

    let config = match config_val {
        Some(cv) if !matches!(cv.kind, ValueKind::Null) => {
            parse_bitfield_config(cv, total_field_bits)?
        }
        _ => BitfieldConfig::default(),
    };

    Ok(BitfieldDiagram { fields, config })
}

fn parse_bitfield_entry(val: &SpannedValue) -> Result<BitfieldEntry> {
    const ALLOWED_FIELD: &[&str] = &["bits", "name", "attr", "type", "rotate"];
    let entries = as_object(val, "`reg` entry")?;

    let mut bits: Option<usize> = None;
    let mut name: Option<String> = None;
    let mut attr: Vec<String> = Vec::new();
    let mut color = BitfieldColor::Default;
    let mut rotate = 0.0_f32;

    for entry in entries {
        match entry.key.as_str() {
            "bits" => {
                bits = Some(as_positive_usize(&entry.value, "`reg[].bits`")?);
            }
            "name" => match &entry.value.kind {
                ValueKind::Null => name = None,
                ValueKind::Str(s) => {
                    if !s.is_empty() {
                        name = Some(s.clone());
                    }
                }
                ValueKind::Number(n) => {
                    if n.as_i64() != Some(0) {
                        name = Some(format_json_number(*n));
                    }
                }
                _ => {
                    return Err(err(
                        Some(entry.value.line),
                        "invalid_type",
                        format!(
                            "`reg[].name` must be a string or `0`, got {}",
                            entry.value.type_name()
                        ),
                        "Use a string name or `0` / omit `name` for a reserved field.",
                    ));
                }
            },
            "attr" => match &entry.value.kind {
                ValueKind::Null => {}
                ValueKind::Str(s) => {
                    if !s.is_empty() {
                        attr.push(s.clone());
                    }
                }
                ValueKind::Number(n) => attr.push(format_json_number(*n)),
                ValueKind::Array(items) => {
                    for item in items {
                        attr.push(scalar_to_string(item, "`reg[].attr`")?);
                    }
                }
                _ => {
                    return Err(err(
                        Some(entry.value.line),
                        "invalid_type",
                        format!(
                            "`reg[].attr` must be a string, number, or array, got {}",
                            entry.value.type_name()
                        ),
                        "Use e.g. `attr: \"RW\"` or `attr: [\"RO\", \"0x00\"]`.",
                    ));
                }
            },
            "type" => match &entry.value.kind {
                ValueKind::Null => color = BitfieldColor::Default,
                ValueKind::Number(n) => {
                    let Some(idx) = n.as_i64() else {
                        return Err(err(
                            Some(entry.value.line),
                            "invalid_bitfield",
                            "`reg[].type` numeric value must be an integer 0..=9",
                            "Use an integer between 0 and 9, or a CSS color string.",
                        ));
                    };
                    if !(0..=9).contains(&idx) {
                        return Err(err(
                            Some(entry.value.line),
                            "invalid_bitfield",
                            format!("`reg[].type` index {idx} is out of range 0..=9"),
                            "Use a type index from 0 to 9 or a CSS color string such as `\"#93c5fd\"`.",
                        ));
                    }
                    color = if idx == 0 {
                        BitfieldColor::Default
                    } else {
                        BitfieldColor::Palette(idx as u8)
                    };
                }
                ValueKind::Str(s) => {
                    let trimmed = s.trim();
                    if trimmed.len() == 1
                        && let Some(b @ b'0'..=b'9') = trimmed.as_bytes().first().copied()
                    {
                        let idx = b - b'0';
                        color = if idx == 0 {
                            BitfieldColor::Default
                        } else {
                            BitfieldColor::Palette(idx)
                        };
                    } else if let Some(c) = parse_css_color(trimmed) {
                        color = BitfieldColor::Custom(c);
                    } else {
                        return Err(err(
                            Some(entry.value.line),
                            "invalid_color",
                            format!("invalid color or type `{s}` in `reg[].type`"),
                            "Use an integer 0..=9 or a valid CSS color (e.g. `\"#bfdbfe\"`, `\"lightblue\"`).",
                        ));
                    }
                }
                _ => {
                    return Err(err(
                        Some(entry.value.line),
                        "invalid_type",
                        format!(
                            "`reg[].type` must be an integer 0..=9 or CSS color string, got {}",
                            entry.value.type_name()
                        ),
                        "Use `type: 2` or `type: \"#fde68a\"`.",
                    ));
                }
            },
            "rotate" => {
                if !matches!(entry.value.kind, ValueKind::Null) {
                    rotate = as_f32(&entry.value, "`reg[].rotate`")?;
                }
            }
            _ => return Err(reject_unknown_field(entry, "`reg` entry", ALLOWED_FIELD)),
        }
    }

    let Some(bits) = bits else {
        return Err(err(
            Some(val.line),
            "invalid_bitfield",
            "`reg` entry is missing required `bits` field",
            "Specify the bit width on every field, e.g. `{ \"bits\": 4, \"name\": \"MODE\" }`.",
        ));
    };

    Ok(BitfieldEntry {
        bits,
        name,
        attr,
        color,
        rotate,
    })
}

fn parse_bitfield_config(val: &SpannedValue, total_field_bits: usize) -> Result<BitfieldConfig> {
    const ALLOWED_CFG: &[&str] = &[
        "bits", "lanes", "hspace", "vspace", "fontsize", "hflip", "vflip", "compact", "label",
    ];
    let entries = as_object(val, "`config`")?;
    let mut cfg = BitfieldConfig::default();

    for entry in entries {
        match entry.key.as_str() {
            "bits" => {
                if !matches!(entry.value.kind, ValueKind::Null) {
                    let b = as_positive_usize(&entry.value, "`config.bits`")?;
                    if b > MAX_BITFIELD_BITS {
                        return Err(tagged_err(
                            Some(entry.value.line),
                            super::super::error_codes::ErrorCode::LimitExceeded,
                            super::super::error_codes::FeatureTag::LimitMaxNodes,
                            format!("`config.bits` ({b}) exceeds maximum ({MAX_BITFIELD_BITS})"),
                            "Use at most 4096 total register bits.",
                        ));
                    }
                    if b < total_field_bits {
                        return Err(err(
                            Some(entry.value.line),
                            "invalid_bitfield",
                            format!(
                                "sum of `reg` bit widths ({total_field_bits}) exceeds `config.bits` ({b})"
                            ),
                            format!(
                                "Increase `config.bits` to at least {total_field_bits} or reduce field widths."
                            ),
                        ));
                    }
                    cfg.bits = Some(b);
                }
            }
            "lanes" => {
                if !matches!(entry.value.kind, ValueKind::Null) {
                    cfg.lanes = as_positive_usize(&entry.value, "`config.lanes`")?;
                }
            }
            "hspace" => {
                if !matches!(entry.value.kind, ValueKind::Null) {
                    let v = as_f32(&entry.value, "`config.hspace`")?;
                    if v <= 0.0 || v > 8192.0 {
                        return Err(err(
                            Some(entry.value.line),
                            "invalid_config",
                            format!("`config.hspace` must be in (0, 8192], got {v}"),
                            "Set `config.hspace` to a positive pixel width such as `640` or `800`.",
                        ));
                    }
                    cfg.hspace = Some(v);
                }
            }
            "vspace" => {
                if !matches!(entry.value.kind, ValueKind::Null) {
                    let v = as_f32(&entry.value, "`config.vspace`")?;
                    if v <= 0.0 || v > 4096.0 {
                        return Err(err(
                            Some(entry.value.line),
                            "invalid_config",
                            format!("`config.vspace` must be in (0, 4096], got {v}"),
                            "Set `config.vspace` to a positive lane height such as `80`.",
                        ));
                    }
                    cfg.vspace = v;
                }
            }
            "fontsize" => {
                if !matches!(entry.value.kind, ValueKind::Null) {
                    let v = as_f32(&entry.value, "`config.fontsize`")?;
                    if v <= 0.0 || v > 128.0 {
                        return Err(err(
                            Some(entry.value.line),
                            "invalid_config",
                            format!("`config.fontsize` must be in (0, 128], got {v}"),
                            "Set `config.fontsize` to a positive size such as `14`.",
                        ));
                    }
                    cfg.fontsize = v;
                }
            }
            "hflip" => {
                if !matches!(entry.value.kind, ValueKind::Null) {
                    cfg.hflip = as_bool(&entry.value, "`config.hflip`")?;
                }
            }
            "vflip" => {
                if !matches!(entry.value.kind, ValueKind::Null) {
                    cfg.vflip = as_bool(&entry.value, "`config.vflip`")?;
                }
            }
            "compact" => {
                if !matches!(entry.value.kind, ValueKind::Null) {
                    cfg.compact = as_bool(&entry.value, "`config.compact`")?;
                }
            }
            "label" => {
                if !matches!(entry.value.kind, ValueKind::Null) {
                    const ALLOWED_LABEL: &[&str] = &["left", "right"];
                    let label_entries = as_object(&entry.value, "`config.label`")?;
                    for le in label_entries {
                        match le.key.as_str() {
                            "left" => {
                                cfg.label_left = parse_label_side(&le.value, "`config.label.left`")?
                            }
                            "right" => {
                                cfg.label_right =
                                    parse_label_side(&le.value, "`config.label.right`")?
                            }
                            _ => {
                                return Err(reject_unknown_field(
                                    le,
                                    "`config.label`",
                                    ALLOWED_LABEL,
                                ));
                            }
                        }
                    }
                }
            }
            _ => return Err(reject_unknown_field(entry, "`config`", ALLOWED_CFG)),
        }
    }

    let effective_bits = cfg.bits.unwrap_or(total_field_bits);
    if cfg.lanes > effective_bits {
        return Err(err(
            Some(val.line),
            "invalid_config",
            format!(
                "`config.lanes` ({}) cannot exceed total bits ({effective_bits})",
                cfg.lanes
            ),
            format!("Reduce `config.lanes` to at most {effective_bits}."),
        ));
    }

    Ok(cfg)
}

fn parse_label_side(val: &SpannedValue, ctx: &str) -> Result<Vec<String>> {
    match &val.kind {
        ValueKind::Null => Ok(Vec::new()),
        ValueKind::Str(s) => Ok(vec![s.clone()]),
        ValueKind::Number(n) => Ok(vec![format_json_number(*n)]),
        ValueKind::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(scalar_to_string(item, ctx)?);
            }
            Ok(out)
        }
        _ => Err(err(
            Some(val.line),
            "invalid_type",
            format!(
                "{ctx} must be a string, number, or array, got {}",
                val.type_name()
            ),
            "Provide a string or array of lane labels.",
        )),
    }
}
