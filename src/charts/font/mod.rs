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

use arc_swap::ArcSwap;

use super::util::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use ttf_parser::{Face, GlyphId, Language, OutlineBuilder, PlatformId, name_id};

mod outline;
pub(crate) use outline::{TextPathRun, TextPathSpec, text_to_svg_path_transformed};

// Crate-level error/result (see `error.rs`); re-exported to keep `font::Error`.
pub use super::error::{Error, Result};

/// The default font family (the embedded Roboto).
pub static DEFAULT_FONT_FAMILY: &str = "Roboto";
/// Raw TTF data of the embedded default font.
pub static DEFAULT_FONT_DATA: &[u8] = include_bytes!("../../Roboto.ttf");

/// Raw font bytes shared between the registry and the raster / PDF `fontdb`s
/// (`raster` / `pdf` features), so each font is held in memory once.
pub(crate) type FontData = Arc<dyn AsRef<[u8]> + Send + Sync>;

/// A registered font: its bytes, and the numbers every measurement starts
/// from. The glyphs are read from the bytes as they are first measured, so a
/// font costs no more memory than its file.
pub(super) struct FontFace {
    // Tells the fonts apart in the per-thread glyph cache.
    id: u64,
    pub(super) data: FontData,
    data_hash: u64,
    // Which of the faces of a collection (`.ttc`) it is; 0 otherwise.
    pub(super) index: u32,
    units_per_em: f32,
    // Of a line, in font units: from its top down to the baseline, and down
    // to the top of the next line.
    ascent: f32,
    new_line: f32,
    // Precomputed ASCII glyphs (0..128) for O(1) lookup without touching TLS.
    ascii_glyphs: std::boxed::Box<[Glyph; 128]>,
}

/// What a face is registered by: the names of its family, and how far it is
/// from the regular face of that family.
struct FaceNames {
    // The families the face is found under, as `fontdb` reads them.
    families: Vec<String>,
    // Its full name without the words of a weight, which is what a font was
    // registered under up to 1.x; kept so that such a name still measures.
    alias: Option<String>,
    is_italic: bool,
    weight: u16,
    width: u16,
    // Slanted or not, and how far from the normal weight and width.
    slant: (bool, u16, u16),
}

#[derive(Clone)]
pub(super) struct RegisteredFace {
    pub(super) families: Vec<String>,
    pub(super) is_italic: bool,
    pub(super) weight: u16,
    pub(super) width: u16,
    pub(super) face: Arc<FontFace>,
}

impl FontFace {
    /// Reads face `index` of a font: its names and what it is measured with.
    fn new(data: FontData, data_hash: u64, index: u32) -> Result<(FaceNames, FontFace)> {
        static NEXT_ID: AtomicU64 = AtomicU64::new(0);
        let (names, units_per_em, ascent, new_line, ascii_glyphs) = {
            let face = Face::parse((*data).as_ref(), index).map_err(|e| Error::ParseFont {
                message: e.to_string(),
            })?;
            let ascent = i32::from(face.ascender());
            let new_line = ascent - i32::from(face.descender()) + i32::from(face.line_gap());
            let families = family_names(&face);
            // Only the first face of a file ever had one.
            let alias = Some(get_family_from_face(&face))
                .filter(|alias| index == 0 && !alias.is_empty() && !families.contains(alias));
            let is_italic = face.is_italic() || face.is_oblique();
            let weight = face.weight().to_number();
            let width = face.width().to_number();
            let names = FaceNames {
                families,
                alias,
                is_italic,
                weight,
                width,
                slant: (is_italic, weight.abs_diff(400), width.abs_diff(5)),
            };
            let units_per_em = f32::from(face.units_per_em());
            let mut outline = OutlineBox::new(units_per_em);
            let mut ascii_glyphs = std::boxed::Box::new([Glyph::default(); 128]);
            for (code, slot) in ascii_glyphs.iter_mut().enumerate() {
                *slot = read_glyph_from_face(&face, &mut outline, code as u8 as char);
            }
            (
                names,
                units_per_em,
                ascent as f32,
                new_line as f32,
                ascii_glyphs,
            )
        };
        Ok((
            names,
            FontFace {
                id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
                data,
                data_hash,
                index,
                units_per_em,
                ascent,
                new_line,
                ascii_glyphs,
            },
        ))
    }

    /// The glyph of a character, served in O(1) for ASCII or read from the
    /// font the first time a thread asks for a non-ASCII character.
    #[inline]
    fn glyph(&self, c: char) -> Glyph {
        let code = c as u32;
        if code < 128 {
            return self.ascii_glyphs[code as usize];
        }
        self.non_ascii_glyph(c)
    }

    #[inline(never)]
    fn non_ascii_glyph(&self, c: char) -> Glyph {
        let generation = FONT_GENERATION.load(Ordering::Acquire);
        GLYPHS.with(|cell| {
            let mut cache = cell.borrow_mut();
            if cache.0 != generation {
                cache.1.clear();
                cache.0 = generation;
            }
            if let Some(glyph) = cache.1.get(&(self.id, c)) {
                return *glyph;
            }
            let glyph = self.read_glyph(c);
            if cache.1.len() >= GLYPH_CACHE_LIMIT {
                cache.1.clear();
            }
            cache.1.insert((self.id, c), glyph);
            glyph
        })
    }

    fn read_glyph(&self, c: char) -> Glyph {
        // The bytes were parsed when the font was registered.
        let Ok(face) = Face::parse((*self.data).as_ref(), self.index) else {
            return Glyph::default();
        };
        let mut outline = OutlineBox::new(self.units_per_em);
        read_glyph_from_face(&face, &mut outline, c)
    }
}

fn read_glyph_from_face(face: &Face, outline: &mut OutlineBox, c: char) -> Glyph {
    // A character the font does not have is measured as its glyph for
    // those, the first one.
    let id = face
        .glyph_index(c)
        .or_else(|| symbol_glyph(face, c))
        .unwrap_or(GlyphId(0));
    if id.0 >= face.number_of_glyphs() {
        return Glyph::default();
    }
    outline.reset();
    face.outline_glyph(id, outline);
    let (xmin, ymin, width, height) = outline.finish_reset();
    Glyph {
        advance: face.glyph_hor_advance(id).map(f32::from).unwrap_or(0.0),
        xmin,
        ymin,
        width,
        height,
    }
}

/// What is measured of a glyph, in font units: how far on the next one
/// starts, and the box around its outline.
#[derive(Clone, Copy, Default)]
struct Glyph {
    advance: f32,
    xmin: f32,
    ymin: f32,
    width: f32,
    height: f32,
}

const FX_SEED: u64 = 0x517cc1b727220a95;
const ALT_SEED: u64 = 0x9e3779b97f4a7c15;

#[inline]
fn fx_step(hash: u64, word: u64) -> u64 {
    (hash.rotate_left(5) ^ word).wrapping_mul(FX_SEED)
}

#[inline]
fn fx_bytes(mut hash: u64, bytes: &[u8]) -> u64 {
    let (chunks, rem) = bytes.as_chunks::<8>();
    for &chunk in chunks {
        hash = fx_step(hash, u64::from_le_bytes(chunk));
    }
    if rem.len() >= 4 {
        let word = u32::from_le_bytes([rem[0], rem[1], rem[2], rem[3]]);
        hash = fx_step(hash, u64::from(word));
        for &b in &rem[4..] {
            hash = fx_step(hash, u64::from(b));
        }
    } else {
        for &b in rem {
            hash = fx_step(hash, u64::from(b));
        }
    }
    fx_step(hash, bytes.len() as u64)
}

#[inline]
fn splitmix64(mut x: u64) -> u64 {
    x ^= x >> 30;
    x = x.wrapping_mul(0xbf58476d1ce4e5b9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94d049bb133111eb);
    x ^= x >> 31;
    x
}

#[inline]
fn fmix64(mut k: u64) -> u64 {
    k ^= k >> 33;
    k = k.wrapping_mul(0xff51afd7ed558ccd);
    k ^= k >> 33;
    k = k.wrapping_mul(0xc4ceb9fe1a85ec53);
    k ^= k >> 33;
    k
}

#[derive(Default, Clone, Copy)]
struct IdentityU64Hasher(u64);

impl Hasher for IdentityU64Hasher {
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        self.0 = fx_bytes(self.0, bytes);
    }

    #[inline]
    fn write_u64(&mut self, i: u64) {
        self.0 = i;
    }
}

type IdentityBuildHasher = BuildHasherDefault<IdentityU64Hasher>;
type FastU64Map<V> = HashMap<u64, V, IdentityBuildHasher>;

#[derive(Default, Clone, Copy)]
struct FxHasher(u64);

impl Hasher for FxHasher {
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        self.0 = fx_bytes(self.0, bytes);
    }

    #[inline]
    fn write_u32(&mut self, i: u32) {
        self.0 = fx_step(self.0, u64::from(i));
    }

    #[inline]
    fn write_u64(&mut self, i: u64) {
        self.0 = fx_step(self.0, i);
    }
}

type FxBuildHasher = BuildHasherDefault<FxHasher>;

// Upper bound of the per-thread glyph cache below: far more than the
// characters of any chart, and cleared when full so that it stays bounded
// whatever is measured.
const GLYPH_CACHE_LIMIT: usize = 16384;

// The generation of the registry the glyphs were read at, and the non-ASCII
// glyphs by font and character.
type GlyphCache = (u64, HashMap<(u64, char), Glyph, FxBuildHasher>);

thread_local! {
    // The non-ASCII glyphs a thread has read so far.
    static GLYPHS: RefCell<GlyphCache> = RefCell::new((0, HashMap::default()));
}

/// The box around the outline of a glyph. The text of every chart was placed
/// with the boxes of `fontdue`, which are kept to the bit: a curve is cut
/// into the lines it was cut into there, and a level line is left out as it
/// was (the algorithm is `fontdue`'s, MIT / Apache-2.0 / Zlib).
struct OutlineBox {
    // Twice the area of the triangle a curve may bulge by before it is cut.
    max_area: f32,
    start: (f32, f32),
    previous: (f32, f32),
    xmin: f32,
    xmax: f32,
    ymin: f32,
    ymax: f32,
    // Whether any line counted.
    lines: bool,
    // The pieces of the curve that is being cut: both ends, as a point and
    // as how far along the curve it is.
    pieces: Vec<[(f32, f32, f32); 2]>,
}

impl OutlineBox {
    fn new(units_per_em: f32) -> Self {
        // 3 pixels at 40 pixels to the em.
        OutlineBox {
            max_area: 3.0 * 2.0 * (units_per_em / 40.0),
            start: (0.0, 0.0),
            previous: (0.0, 0.0),
            xmin: f32::MAX,
            xmax: f32::MIN,
            ymin: f32::MAX,
            ymax: f32::MIN,
            lines: false,
            pieces: Vec::new(),
        }
    }

    fn reset(&mut self) {
        self.start = (0.0, 0.0);
        self.previous = (0.0, 0.0);
        self.xmin = f32::MAX;
        self.xmax = f32::MIN;
        self.ymin = f32::MAX;
        self.ymax = f32::MIN;
        self.lines = false;
        self.pieces.clear();
    }

    fn line(&mut self, from: (f32, f32), to: (f32, f32)) {
        // Only whether they are exactly the same matters.
        if from.1.to_bits() == to.1.to_bits() {
            return;
        }
        self.lines = true;
        for (x, y) in [from, to] {
            if x < self.xmin {
                self.xmin = x;
            }
            if x > self.xmax {
                self.xmax = x;
            }
            if y < self.ymin {
                self.ymin = y;
            }
            if y > self.ymax {
                self.ymax = y;
            }
        }
    }

    /// Cuts a curve from the previous point to `end` into lines; `point`
    /// gives the point at a share of the way along it.
    fn curve(&mut self, end: (f32, f32), point: impl Fn(f32) -> (f32, f32)) {
        let start = self.previous;
        self.pieces.clear();
        self.pieces
            .push([(start.0, start.1, 0.0), (end.0, end.1, 1.0)]);
        while let Some([a, c]) = self.pieces.pop() {
            let t = (a.2 + c.2) * 0.5;
            let b = point(t);
            let area = (b.0 - a.0) * (c.1 - a.1) - (c.0 - a.0) * (b.1 - a.1);
            if area.abs() > self.max_area {
                self.pieces.push([a, (b.0, b.1, t)]);
                self.pieces.push([(b.0, b.1, t), c]);
            } else {
                self.line((a.0, a.1), (c.0, c.1));
            }
        }
        self.previous = end;
    }

    /// `(xmin, ymin, width, height)` without consuming `self`.
    fn finish_reset(&mut self) -> (f32, f32, f32, f32) {
        if !self.lines {
            return (0.0, 0.0, 0.0, 0.0);
        }
        (
            self.xmin,
            self.ymin,
            self.xmax - self.xmin,
            self.ymax - self.ymin,
        )
    }
}

impl OutlineBuilder for OutlineBox {
    fn move_to(&mut self, x: f32, y: f32) {
        self.start = (x, y);
        self.previous = (x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.line(self.previous, (x, y));
        self.previous = (x, y);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (a, b, c) = (self.previous, (x1, y1), (x, y));
        self.curve(c, |t| {
            let tm = 1.0 - t;
            let (ka, kb, kc) = (tm * tm, 2.0 * tm * t, t * t);
            (
                ka * a.0 + kb * b.0 + kc * c.0,
                ka * a.1 + kb * b.1 + kc * c.1,
            )
        });
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (a, b, c, d) = (self.previous, (x1, y1), (x2, y2), (x, y));
        self.curve(d, |t| {
            let tm = 1.0 - t;
            let (ka, kb, kc, kd) = (
                tm * tm * tm,
                3.0 * (tm * tm) * t,
                3.0 * tm * (t * t),
                t * t * t,
            );
            (
                ka * a.0 + kb * b.0 + kc * c.0 + kd * d.0,
                ka * a.1 + kb * b.1 + kc * c.1 + kd * d.1,
            )
        });
    }

    fn close(&mut self) {
        if self.start != self.previous {
            self.line(self.previous, self.start);
        }
        self.previous = self.start;
    }
}

pub(super) struct FontRegistry {
    fonts: HashMap<String, Arc<FontFace>>,
    /// All registered font faces preserved in registration order for bold/italic
    /// selection and per-character glyph fallback when converting text to paths.
    pub(super) faces: Vec<RegisteredFace>,
    // Raw bytes of every registered font; the raster fontdb (raster feature)
    // needs the original data to rebuild itself when fonts change.
    datas: Vec<FontData>,
    // Hash of each entry in `datas` (at the same index) for fast content
    // deduplication before falling back to full-slice comparison.
    hashes: Vec<u64>,
}

// Bumped whenever the registry changes so the per-thread measurement caches
// drop entries computed against the previous fonts.
static FONT_GENERATION: AtomicU64 = AtomicU64::new(0);

/// The glyph of a character in a symbol font, which has no table of Unicode
/// characters: its glyphs are at U+F000 to U+F0FF, and it is written with
/// the characters up to U+00FF as well — as the shaper of the rasterizer
/// reads such a font.
pub(super) fn symbol_glyph(face: &Face, c: char) -> Option<GlyphId> {
    const WINDOWS_SYMBOL_ENCODING: u16 = 0;
    let subtable = face.tables().cmap?.subtables.into_iter().find(|subtable| {
        subtable.platform_id == PlatformId::Windows
            && subtable.encoding_id == WINDOWS_SYMBOL_ENCODING
    })?;
    let code = u32::from(c);
    subtable.glyph_index(code).or_else(|| {
        (code <= 0xFF)
            .then(|| subtable.glyph_index(0xF000 + code))
            .flatten()
    })
}

/// The families of a face, as `fontdb` — which the rasterizer finds its
/// fonts with — reads them: the typographic family and the family, in every
/// language they are named in. Old fonts name theirs in Mac Roman only;
/// such a name counts where there is no English one in Unicode.
fn family_names(face: &Face) -> Vec<String> {
    const MAC_ROMAN_ENCODING: u16 = 0;
    let mut families: Vec<String> = vec![];
    let mut add = |name: String| {
        let name = name.trim().to_string();
        if !name.is_empty() && !families.contains(&name) {
            families.push(name);
        }
    };
    for id in [name_id::TYPOGRAPHIC_FAMILY, name_id::FAMILY] {
        let mut english = false;
        for name in face.names() {
            if name.name_id == id
                && name.is_unicode()
                && let Some(text) = name.to_string()
            {
                english |= name.language() == Language::English_UnitedStates;
                add(text);
            }
        }
        if english {
            continue;
        }
        // The letters of ASCII are those of Mac Roman; a name with others
        // is left to its Unicode form.
        let mac_roman = face.names().into_iter().find_map(|name| {
            (name.name_id == id
                && name.platform_id == PlatformId::Macintosh
                && name.encoding_id == MAC_ROMAN_ENCODING
                && name.name.is_ascii())
            .then(|| String::from_utf8_lossy(name.name).into_owned())
        });
        if let Some(text) = mac_roman {
            add(text);
        }
    }
    families
}

fn get_family_from_face(face: &Face) -> String {
    // The full name of the font, where it is given in Unicode.
    let Some(name) = face
        .names()
        .into_iter()
        .find(|name| name.name_id == name_id::FULL_NAME && name.is_unicode())
        .and_then(|name| name.to_string())
    else {
        return String::new();
    };
    // Strip font-weight words so e.g. "Roboto Bold" registers as "Roboto".
    // https://developer.mozilla.org/en-US/docs/Web/CSS/font-weight
    let mut family = name;
    for weight in ["Thin", "Light", "Regular", "Medium", "Bold"] {
        if family.contains(weight) {
            family = family.replace(weight, "");
        }
    }
    if let Some(value) = family.strip_suffix("Black") {
        family = value.to_string();
    }
    family.trim().to_string()
}

#[inline]
fn font_data_hash(bytes: &[u8]) -> u64 {
    splitmix64(fx_bytes(0, bytes))
}

fn find_matching_data(
    hashes: &[u64],
    datas: &[FontData],
    hash: u64,
    bytes: &[u8],
) -> Option<FontData> {
    hashes
        .iter()
        .zip(datas.iter())
        .find_map(|(&existing_hash, existing_data)| {
            (existing_hash == hash && (**existing_data).as_ref() == bytes)
                .then(|| existing_data.clone())
        })
}

pub(super) fn global_fonts() -> Result<&'static ArcSwap<FontRegistry>> {
    static GLOBAL_FONTS: OnceLock<ArcSwap<FontRegistry>> = OnceLock::new();
    if let Some(cell) = GLOBAL_FONTS.get() {
        return Ok(cell);
    }
    // Build outside the cell: std's `OnceLock` has no stable `get_or_try_init`,
    // so a font-parse failure is propagated here before anything is stored.
    // The embedded font is referenced in place, not copied.
    let data: FontData = Arc::new(DEFAULT_FONT_DATA);
    let default_hash = font_data_hash(DEFAULT_FONT_DATA);
    let (names, font) = FontFace::new(data.clone(), default_hash, 0)?;
    let font_arc = Arc::new(font);
    let mut face_families = names.families;
    if !face_families
        .iter()
        .any(|f| f.eq_ignore_ascii_case(DEFAULT_FONT_FAMILY))
    {
        face_families.push(DEFAULT_FONT_FAMILY.to_string());
    }
    let registered_default = RegisteredFace {
        families: face_families,
        is_italic: names.is_italic,
        weight: names.weight,
        width: names.width,
        face: Arc::clone(&font_arc),
    };
    let mut fonts = HashMap::new();
    fonts.insert(DEFAULT_FONT_FAMILY.to_string(), font_arc);
    let registry = FontRegistry {
        fonts,
        faces: vec![registered_default],
        datas: vec![data],
        hashes: vec![default_hash],
    };
    // A concurrent caller may have initialized first; keep whichever won.
    Ok(GLOBAL_FONTS.get_or_init(|| ArcSwap::from_pointee(registry)))
}

enum FontBytes<'a> {
    Borrowed(&'a [u8]),
    Owned(Vec<u8>),
}

impl FontBytes<'_> {
    fn as_slice(&self) -> &[u8] {
        match self {
            FontBytes::Borrowed(bytes) => bytes,
            FontBytes::Owned(bytes) => bytes,
        }
    }

    fn into_font_data(self) -> FontData {
        match self {
            FontBytes::Borrowed(bytes) => Arc::new(bytes.to_vec()),
            // Move ownership straight into `Arc` without copying or reallocating.
            FontBytes::Owned(bytes) => Arc::new(bytes),
        }
    }
}

struct ParsedFontInput {
    hash: u64,
    data: FontData,
    faces: Vec<(FaceNames, FontFace)>,
}

fn register_fonts(inputs: Vec<FontBytes<'_>>) -> Result<()> {
    if inputs.is_empty() {
        return Ok(());
    }
    let cell = global_fonts()?;
    let snapshot = cell.load();

    // Parse up front so errors surface before the registry is touched, and
    // reuse any already-registered identical bytes before copying `Borrowed`.
    let mut parsed: Vec<ParsedFontInput> = Vec::with_capacity(inputs.len());
    for input in inputs {
        let hash = font_data_hash(input.as_slice());
        let data = find_matching_data(&snapshot.hashes, &snapshot.datas, hash, input.as_slice())
            .or_else(|| {
                parsed.iter().find_map(|item| {
                    (item.hash == hash && (*item.data).as_ref() == input.as_slice())
                        .then(|| item.data.clone())
                })
            })
            .unwrap_or_else(|| input.into_font_data());

        let count = ttf_parser::fonts_in_collection((*data).as_ref()).unwrap_or(1);
        let mut error = None;
        let mut faces = Vec::new();
        for index in 0..count.max(1) {
            match FontFace::new(data.clone(), hash, index) {
                Ok(face) => faces.push(face),
                Err(e) => {
                    error.get_or_insert(e);
                }
            }
        }
        // A file none of whose faces can be read is no font; a collection
        // with a face that cannot is used for the others.
        if faces.is_empty()
            && let Some(e) = error
        {
            return Err(e);
        }
        parsed.push(ParsedFontInput { hash, data, faces });
    }
    if parsed.is_empty() {
        return Ok(());
    }

    // One call at a time from here on. The fonts of the rasterizer are built
    // again from the registry as this call leaves it: were two calls to do
    // that at once, the one that ends last could put an older set back.
    static REGISTERING: Mutex<()> = Mutex::new(());
    let _registering = REGISTERING.lock().unwrap_or_else(|e| e.into_inner());
    let current = cell.load();

    // For each name the face of this call it stands for, and how much that
    // face is the one the name asks for: a family before an old alias, an
    // upright face before a slanted one, then the weight and the width.
    type Rank = (bool, (bool, u16, u16));
    let mut chosen: HashMap<String, (Rank, Arc<FontFace>)> = HashMap::new();
    let mut parsed_faces: Vec<RegisteredFace> = Vec::new();
    let mut new_hashes: Vec<u64> = Vec::new();
    let mut new_datas: Vec<FontData> = Vec::new();

    for item in parsed {
        let canonical = find_matching_data(
            &current.hashes,
            &current.datas,
            item.hash,
            (*item.data).as_ref(),
        )
        .or_else(|| find_matching_data(&new_hashes, &new_datas, item.hash, (*item.data).as_ref()))
        .unwrap_or_else(|| {
            new_hashes.push(item.hash);
            new_datas.push(item.data.clone());
            item.data
        });

        for (names, mut face) in item.faces {
            face.data = canonical.clone();
            let face = Arc::new(face);
            let mut rf_families = names.families.clone();
            if let Some(ref alias) = names.alias
                && !rf_families.contains(alias)
            {
                rf_families.push(alias.clone());
            }
            parsed_faces.push(RegisteredFace {
                families: rf_families,
                is_italic: names.is_italic,
                weight: names.weight,
                width: names.width,
                face: face.clone(),
            });
            let aliases = names.alias.into_iter().map(|name| (name, true));
            let families = names.families.into_iter().map(|name| (name, false));
            for (name, is_alias) in families.chain(aliases) {
                let rank = (is_alias, names.slant);
                match chosen.get(&name) {
                    Some((best, _)) if *best <= rank => {}
                    _ => {
                        chosen.insert(name, (rank, face.clone()));
                    }
                }
            }
        }
    }

    let mut fonts = current.fonts.clone();
    for (family, (_, font)) in &chosen {
        fonts.insert(family.clone(), font.clone());
    }
    let mut faces = current.faces.clone();
    for rf in parsed_faces {
        for existing in &mut faces {
            if existing.is_italic == rf.is_italic
                && existing.weight == rf.weight
                && existing.width == rf.width
            {
                existing
                    .families
                    .retain(|ef| !rf.families.iter().any(|nf| nf.eq_ignore_ascii_case(ef)));
            }
        }
        faces.retain(|existing| {
            !existing.families.is_empty()
                && !(Arc::ptr_eq(&existing.face.data, &rf.face.data)
                    && existing.face.index == rf.face.index)
        });
        faces.push(rf);
    }

    let datas_changed = !new_datas.is_empty();
    let fonts_changed = chosen.iter().any(|(family, (_, face))| {
        current.fonts.get(family).is_none_or(|existing| {
            !Arc::ptr_eq(&existing.data, &face.data) || existing.index != face.index
        })
    });
    let faces_changed = faces.len() != current.faces.len()
        || faces.iter().zip(&current.faces).any(|(a, b)| {
            !Arc::ptr_eq(&a.face.data, &b.face.data)
                || a.face.index != b.face.index
                || a.families != b.families
        });
    if !datas_changed && !fonts_changed && !faces_changed {
        return Ok(());
    }

    // Prune superseded heap buffers so overwriting a font family does not leak
    // old allocations, while keeping the zero-heap static DEFAULT_FONT_DATA
    // pinned for reuse if re-registered later.
    let is_referenced = |d: &FontData| -> bool {
        std::ptr::eq((**d).as_ref().as_ptr(), DEFAULT_FONT_DATA.as_ptr())
            || fonts.values().any(|f| Arc::ptr_eq(&f.data, d))
            || faces.iter().any(|rf| Arc::ptr_eq(&rf.face.data, d))
    };
    let mut datas = Vec::with_capacity(current.datas.len() + new_datas.len());
    let mut hashes = Vec::with_capacity(current.hashes.len() + new_hashes.len());
    for (d, h) in current
        .datas
        .iter()
        .cloned()
        .zip(current.hashes.iter().copied())
        .chain(new_datas.into_iter().zip(new_hashes))
    {
        if is_referenced(&d) && !datas.iter().any(|existing| Arc::ptr_eq(existing, &d)) {
            datas.push(d);
            hashes.push(h);
        }
    }

    let next_registry = Arc::new(FontRegistry {
        fonts,
        faces,
        datas,
        hashes,
    });
    #[cfg(any(feature = "raster", feature = "pdf"))]
    let fontdb_datas = ordered_fontdb_datas(&next_registry);
    cell.store(next_registry);
    FONT_GENERATION.fetch_add(1, Ordering::Release);
    #[cfg(any(feature = "raster", feature = "pdf"))]
    {
        #[cfg(feature = "raster")]
        super::encoder::rebuild_fontdb(&fontdb_datas);
        #[cfg(feature = "pdf")]
        super::pdf::rebuild_fontdb(&fontdb_datas);
    }
    Ok(())
}

#[inline]
pub(crate) fn font_generation() -> u64 {
    FONT_GENERATION.load(Ordering::Acquire)
}

pub(crate) fn font_registry_digest() -> (u64, u64) {
    let Ok(cell) = global_fonts() else {
        return (font_generation(), 0);
    };
    // Read generation before snapshot so a concurrent write never tags stale
    // data with a newer generation.
    let generation = font_generation();
    let reg = cell.load();
    let mut entries: Vec<(&str, u32, u64)> = reg
        .fonts
        .iter()
        .map(|(name, face)| (name.as_str(), face.index, face.data_hash))
        .collect();
    entries.sort_unstable_by(|a, b| a.0.cmp(b.0).then_with(|| a.1.cmp(&b.1)));
    let mut w = super::fingerprint::DigestWriter::new();
    for (name, index, data_hash) in entries {
        w.write_str(name);
        w.write_u32(index);
        w.write_u64(data_hash);
    }
    (generation, w.finish())
}

/// Registers fonts (TTF/OTF data, or a collection of them: TTC); the family
/// names are read from the fonts themselves, in every language they are
/// given in (`"PingFang SC"` and `"苹方-简"`), and each face of a collection
/// is registered. Fonts can be added at any time — new fonts take effect for
/// subsequent renders, replacing any font already registered under the same
/// family. Duplicate font buffers are ignored by content so repeated calls do
/// not consume extra memory.
///
/// Text is measured with one face of a family: of the faces given in one
/// call, the regular one (upright, of normal weight and width) or the one
/// nearest to it.
///
/// When you already hold owned `Vec<u8>` buffers (for example from
/// `std::fs::read`), prefer [`add_font_buffers`] or [`add_font_files`] to avoid
/// an extra copy.
pub fn add_fonts(fonts: &[&[u8]]) -> Result<()> {
    let inputs = fonts.iter().map(|data| FontBytes::Borrowed(data)).collect();
    register_fonts(inputs)
}

/// Registers owned font buffers (TTF/OTF/TTC) without copying their bytes into
/// an intermediate buffer.
///
/// Duplicate font buffers are deduplicated by content against already
/// registered fonts and within the same call, while still updating active
/// family mappings using the same selection rules as [`add_fonts`].
pub fn add_font_buffers(fonts: impl IntoIterator<Item = Vec<u8>>) -> Result<()> {
    let inputs = fonts.into_iter().map(FontBytes::Owned).collect();
    register_fonts(inputs)
}

/// Reads font files from disk and registers them via [`add_font_buffers`]
/// without making an extra in-memory copy of each file.
pub fn add_font_files<P: AsRef<std::path::Path>>(paths: impl IntoIterator<Item = P>) -> Result<()> {
    let iter = paths.into_iter();
    let (_, upper) = iter.size_hint();
    let mut buffers = Vec::with_capacity(upper.unwrap_or(0));
    for path in iter {
        let path = path.as_ref();
        let bytes = std::fs::read(path).map_err(|source| Error::Io {
            path: path.to_path_buf(),
            source,
        })?;
        buffers.push(bytes);
    }
    add_font_buffers(buffers)
}

#[cfg(any(feature = "raster", feature = "pdf"))]
fn ordered_fontdb_datas(reg: &FontRegistry) -> Vec<FontData> {
    let mut ordered: Vec<FontData> = Vec::with_capacity(reg.datas.len());
    for rf in reg.faces.iter().rev() {
        if !ordered.iter().any(|d| Arc::ptr_eq(d, &rf.face.data)) {
            ordered.push(rf.face.data.clone());
        }
    }
    for d in &reg.datas {
        if !ordered.iter().any(|existing| Arc::ptr_eq(existing, d)) {
            ordered.push(d.clone());
        }
    }
    ordered
}

#[cfg(any(feature = "raster", feature = "pdf"))]
pub(crate) fn registered_font_datas() -> Vec<FontData> {
    global_fonts()
        .map(|cell| ordered_fontdb_datas(&cell.load()))
        .unwrap_or_default()
}

thread_local! {
    static LAST_FONT: RefCell<Option<(u64, String, std::sync::Weak<FontFace>)>> =
        const { RefCell::new(None) };
}

fn load_font_from_registry(name: &str) -> Result<Arc<FontFace>> {
    let registry = global_fonts()?.load();
    if let Some(font) = registry
        .fonts
        .get(name)
        .or_else(|| registry.fonts.get(DEFAULT_FONT_FAMILY))
    {
        Ok(font.clone())
    } else {
        Err(Error::FontNotFound {
            name: name.to_string(),
        })
    }
}

/// Gets the font of a family, or the default one when it is not registered.
#[cfg(test)]
fn get_font(name: &str) -> Result<Arc<FontFace>> {
    let generation = FONT_GENERATION.load(Ordering::Acquire);
    LAST_FONT.with(|cell| {
        {
            let slot = cell.borrow();
            if let Some((cached_gen, cached_name, weak)) = slot.as_ref()
                && *cached_gen == generation
                && cached_name == name
                && let Some(font) = weak.upgrade()
            {
                return Ok(font);
            }
        }
        let font = load_font_from_registry(name)?;
        *cell.borrow_mut() = Some((generation, name.to_string(), Arc::downgrade(&font)));
        Ok(font)
    })
}

/// Runs `f` with the resolved `FontFace`, avoiding `FontRegistry` lookup on TLS
/// hits while storing only a `Weak` pointer so idle threads never pin superseded
/// font buffers.
fn with_font<R>(name: &str, f: impl FnOnce(&FontFace) -> R) -> Result<R> {
    let generation = FONT_GENERATION.load(Ordering::Acquire);
    LAST_FONT.with(|cell| {
        {
            let slot = cell.borrow();
            if let Some((cached_gen, cached_name, weak)) = slot.as_ref()
                && *cached_gen == generation
                && cached_name == name
                && let Some(font) = weak.upgrade()
            {
                return Ok(f(&font));
            }
        }
        let font = load_font_from_registry(name)?;
        let result = f(&font);
        *cell.borrow_mut() = Some((generation, name.to_string(), Arc::downgrade(&font)));
        Ok(result)
    })
}
/// Gets all supported font family
pub fn get_font_families() -> Result<Vec<String>> {
    let registry = global_fonts()?.load();
    let mut families: Vec<String> = registry.fonts.keys().cloned().collect();
    families.sort_unstable();
    Ok(families)
}

// What ends a line after the character before.
#[derive(Clone, Copy, PartialEq)]
enum LineEnd {
    None,
    // A line feed and the like: the next character starts a line.
    Always,
    // A carriage return: so does the next one, unless it is the line feed
    // of the pair.
    CarriageReturn,
}

/// The extent of text as it is laid out, one character after another. The
/// lines and the rounding to whole pixels are those of the layout of
/// `fontdue`, which the charts were measured with before: a glyph starts on
/// a whole pixel and its box is as many whole pixels as cover its outline.
#[derive(Clone, Copy)]
struct Extent<'a> {
    font: &'a FontFace,
    scale: f32,
    // Of a line, in pixels.
    ascent: f32,
    new_line: f32,
    // Where the next glyph starts, and where its line did.
    position: f32,
    line_start: f32,
    // Of the line: its baseline, and how far below it the next line starts.
    baseline: f32,
    below: f32,
    line_end: LineEnd,
    count: usize,
    right: f32,
    bottom: f32,
}

impl<'a> Extent<'a> {
    fn new(font: &'a FontFace, font_size: f32) -> Self {
        let scale = font_size / font.units_per_em;
        let ascent = (font.ascent * scale).ceil();
        let new_line = (font.new_line * scale).ceil();
        // The first line is never less than nothing.
        let first_ascent = if ascent > 0.0 { ascent } else { 0.0 };
        let first_new_line = if new_line > 0.0 { new_line } else { 0.0 };
        Extent {
            font,
            scale,
            ascent,
            new_line,
            position: 0.0,
            line_start: 0.0,
            baseline: first_ascent,
            below: first_new_line - first_ascent,
            line_end: LineEnd::None,
            count: 0,
            right: 0.0,
            bottom: 0.0,
        }
    }

    fn push(&mut self, c: char) {
        let starts_line = match self.line_end {
            LineEnd::None => false,
            LineEnd::Always => true,
            LineEnd::CarriageReturn => c != '\n',
        };
        self.line_end = match c {
            '\n' | '\u{0B}' | '\u{0C}' | '\u{85}' | '\u{2028}' | '\u{2029}' => LineEnd::Always,
            '\r' => LineEnd::CarriageReturn,
            _ => LineEnd::None,
        };
        if starts_line && self.count > 0 {
            self.baseline += self.below;
            self.baseline += self.ascent;
            self.below = self.new_line - self.ascent;
            self.line_start = self.position;
        }
        self.count += 1;

        // A control character takes no room.
        let glyph = if matches!(c, '\0'..='\x1F' | '\x7F') {
            Glyph::default()
        } else {
            self.font.glyph(c)
        };
        let (xmin, ymin) = (glyph.xmin * self.scale, glyph.ymin * self.scale);
        let (width, height) = (glyph.width * self.scale, glyph.height * self.scale);
        // The box in whole pixels: what the outline starts into its first
        // pixel is added to its size before that is rounded up.
        let mut offset_x = (xmin + 0.0).fract();
        if offset_x.is_sign_negative() {
            offset_x += 1.0;
        }
        let mut offset_y = (1.0 - height.fract() - ymin.fract()).fract();
        if offset_y.is_sign_negative() {
            offset_y += 1.0;
        }
        let pixels = |size: f32| (size.ceil() as i32) as usize as f32;
        let x = (self.position + xmin).floor() + (0.0 - self.line_start);
        let y = (-height - ymin).floor() + self.baseline;
        let right = x + pixels(width + offset_x);
        let bottom = y + pixels(height + offset_y);
        if right > self.right {
            self.right = right;
        }
        if bottom > self.bottom {
            self.bottom = bottom;
        }
        self.position += (self.scale * glyph.advance).ceil();
    }

    #[inline]
    fn push_str(&mut self, text: &str) {
        if text.is_ascii() {
            for &b in text.as_bytes() {
                self.push(b as char);
            }
        } else {
            for c in text.chars() {
                self.push(c);
            }
        }
    }

    fn width(&self) -> f32 {
        self.right
    }

    fn to_box(self) -> Box {
        Box {
            right: self.right,
            bottom: self.bottom,
            ..Default::default()
        }
    }
}

/// Measures the display area of text of a specified font size.
fn measure_text(font: &FontFace, font_size: f32, text: &str) -> Box {
    let mut extent = Extent::new(font, font_size);
    extent.push_str(text);
    extent.to_box()
}

enum CacheBucket<T> {
    One(T),
    Many(Vec<T>),
}

impl<T> CacheBucket<T> {
    #[inline]
    fn find_map<R>(&self, pred: impl Fn(&T) -> Option<R>) -> Option<R> {
        match self {
            CacheBucket::One(entry) => pred(entry),
            CacheBucket::Many(entries) => entries.iter().find_map(pred),
        }
    }

    fn push(&mut self, item: T) {
        match self {
            CacheBucket::Many(entries) => entries.push(item),
            CacheBucket::One(_) => {
                // Swap out the single entry cleanly without unsafe.
                let placeholder = CacheBucket::Many(Vec::new());
                let CacheBucket::One(first) = std::mem::replace(self, placeholder) else {
                    unreachable!();
                };
                if let CacheBucket::Many(entries) = self {
                    entries.reserve(2);
                    entries.push(first);
                    entries.push(item);
                }
            }
        }
    }
}

// Upper bound for the measurement memo below; charts re-measure the same
// labels constantly (legend layout measures twice, axis ticks repeat), so a
// small per-thread cache removes most glyph-layout work. Cleared when full to
// stay bounded for long-running processes with ever-changing texts.
const MEASURE_CACHE_LIMIT: usize = 4096;

struct CachedMeasure {
    family: String,
    size_bits: u32,
    text: String,
    right: f32,
    bottom: f32,
}

// generation, entry count, hash → entries (compared on hit, so a lookup
// borrows the caller's strings and allocates only on a miss).
type MeasureCache = (u64, usize, FastU64Map<CacheBucket<CachedMeasure>>);

#[inline]
fn hash_measure(family: &str, size_bits: u32, text: &str) -> u64 {
    let mut h = fx_step(0, u64::from(size_bits));
    h = fx_bytes(h, family.as_bytes());
    h = fx_bytes(h, text.as_bytes());
    splitmix64(h)
}

/// Measures the display area of text of a specified font size and font family.
pub fn measure_text_width_family(font_family: &str, font_size: f32, text: &str) -> Result<Box> {
    thread_local! {
        // The generation detects font registry changes that would invalidate
        // cached widths.
        static MEASURE_CACHE: RefCell<MeasureCache> =
            RefCell::new((0, 0, HashMap::default()));
    }
    let generation = FONT_GENERATION.load(Ordering::Acquire);
    let size_bits = font_size.to_bits();
    let hash = hash_measure(font_family, size_bits, text);
    if let Some(b) = MEASURE_CACHE.with(|c| {
        let mut cache = c.borrow_mut();
        if cache.0 != generation {
            cache.1 = 0;
            cache.2.clear();
            cache.0 = generation;
        }
        cache.2.get(&hash).and_then(|bucket| {
            bucket.find_map(|entry| {
                (entry.size_bits == size_bits && entry.family == font_family && entry.text == text)
                    .then_some((entry.right, entry.bottom))
            })
        })
    }) {
        return Ok(Box {
            right: b.0,
            bottom: b.1,
            ..Default::default()
        });
    }
    let b = with_font(font_family, |font| measure_text(font, font_size, text))?;
    MEASURE_CACHE.with(|c| {
        let mut cache = c.borrow_mut();
        if cache.0 == generation {
            if cache.1 >= MEASURE_CACHE_LIMIT {
                cache.1 = 0;
                cache.2.clear();
            }
            let item = CachedMeasure {
                family: font_family.to_string(),
                size_bits,
                text: text.to_string(),
                right: b.right,
                bottom: b.bottom,
            };
            match cache.2.entry(hash) {
                std::collections::hash_map::Entry::Vacant(e) => {
                    e.insert(CacheBucket::One(item));
                }
                std::collections::hash_map::Entry::Occupied(mut e) => {
                    e.get_mut().push(item);
                }
            }
            cache.1 += 1;
        }
    });
    Ok(b)
}

/// Measures the exact horizontal pen advance of `text` in `font_family` at
/// `font_size` without pixel-rounding padding, suitable for underline strokes.
#[cfg(any(feature = "mermaid", feature = "plantuml", feature = "dot"))]
pub(crate) fn measure_text_advance_family(
    font_family: &str,
    font_size: f32,
    text: &str,
) -> Result<f32> {
    with_font(font_family, |font| {
        let scale = font_size / font.units_per_em;
        let mut advance = 0.0_f32;
        for c in text.chars() {
            if !matches!(c, '\0'..='\x1F' | '\x7F') {
                advance += font.glyph(c).advance * scale;
            }
        }
        advance
    })
}

/// One cached width of a joined axis-label row.
struct LabelRowHit {
    check: u64,
    count: usize,
    bytes: usize,
    width: f32,
}

/// Width of `labels` joined by single spaces, after `formatter` (empty leaves
/// them unchanged). Memoized per thread as the width alone, so an axis with
/// thousands of categories does not rebuild or remeasure that string on every
/// render. The width matches measuring the joined string directly.
pub(crate) fn measure_label_row_width(
    font_family: &str,
    font_size: f32,
    formatter: &str,
    labels: &[String],
) -> Result<f32> {
    if labels.is_empty() {
        return Ok(0.0);
    }
    thread_local! {
        static ROW_CACHE: RefCell<(u64, FastU64Map<CacheBucket<LabelRowHit>>)> =
            RefCell::new((0, HashMap::default()));
    }
    let generation = FONT_GENERATION.load(Ordering::Acquire);
    let (primary, check, count, bytes) =
        label_row_fingerprint(font_family, font_size.to_bits(), formatter, labels);
    if let Some(width) = ROW_CACHE.with(|c| {
        let mut cache = c.borrow_mut();
        if cache.0 != generation {
            cache.1.clear();
            cache.0 = generation;
        }
        cache.1.get(&primary).and_then(|bucket| {
            bucket.find_map(|hit| {
                (hit.check == check && hit.count == count && hit.bytes == bytes)
                    .then_some(hit.width)
            })
        })
    }) {
        return Ok(width);
    }
    let width = with_font(font_family, |font| {
        let mut extent = Extent::new(font, font_size);
        for (i, label) in labels.iter().enumerate() {
            if i > 0 {
                extent.push(' ');
            }
            push_formatted_label(&mut extent, label, formatter);
        }
        extent.width()
    })?;
    ROW_CACHE.with(|c| {
        let mut cache = c.borrow_mut();
        if cache.0 != generation {
            return;
        }
        if cache.1.len() >= MEASURE_CACHE_LIMIT {
            cache.1.clear();
        }
        let hit = LabelRowHit {
            check,
            count,
            bytes,
            width,
        };
        match cache.1.entry(primary) {
            std::collections::hash_map::Entry::Vacant(e) => {
                e.insert(CacheBucket::One(hit));
            }
            std::collections::hash_map::Entry::Occupied(mut e) => {
                e.get_mut().push(hit);
            }
        }
    });
    Ok(width)
}

fn push_formatted_label(extent: &mut Extent<'_>, label: &str, formatter: &str) {
    if formatter.is_empty() {
        extent.push_str(label);
        return;
    }
    // If `label` contains no braces, replacing `{c}` then `{t}` on
    // `formatter` cannot match across boundaries created by `label`, so we can
    // stream directly into `extent` with zero allocations.
    if !label.contains(['{', '}']) {
        let mut rest = formatter;
        while let Some(pos) = rest.find('{') {
            extent.push_str(&rest[..pos]);
            let tail = &rest[pos..];
            if let Some(after) = tail
                .strip_prefix(VALUE_FORMAT_LABEL)
                .or_else(|| tail.strip_prefix(THOUSANDS_FORMAT_LABEL))
            {
                extent.push_str(label);
                rest = after;
            } else {
                extent.push('{');
                rest = &tail[1..];
            }
        }
        extent.push_str(rest);
    } else {
        extent.push_str(&format_string(label, formatter));
    }
}

#[inline]
fn alt_step(hash: u64, word: u64) -> u64 {
    (hash.rotate_left(17) ^ word).wrapping_mul(ALT_SEED)
}

#[inline]
fn alt_bytes(mut hash: u64, bytes: &[u8]) -> u64 {
    let (chunks, rem) = bytes.as_chunks::<8>();
    for &chunk in chunks {
        hash = alt_step(hash, u64::from_be_bytes(chunk));
    }
    for &b in rem {
        hash = alt_step(hash, u64::from(b));
    }
    alt_step(hash, bytes.len() as u64)
}

fn label_row_fingerprint(
    family: &str,
    size_bits: u32,
    formatter: &str,
    labels: &[String],
) -> (u64, u64, usize, usize) {
    let mut primary = fx_step(0, u64::from(size_bits));
    primary = fx_bytes(primary, family.as_bytes());
    primary = fx_bytes(primary, formatter.as_bytes());

    let mut check = alt_step(0xA5A5_u64, u64::from(size_bits));
    check = alt_bytes(check, family.as_bytes());
    check = alt_bytes(check, formatter.as_bytes());
    check = alt_step(check, labels.len() as u64);

    let mut bytes = 0usize;
    for (i, label) in labels.iter().enumerate() {
        let lb = label.as_bytes();
        primary = fx_step(primary, i as u64);
        primary = fx_bytes(primary, lb);
        check = alt_bytes(check, lb);
        check = alt_step(check, (i as u64).wrapping_add(1));
        bytes += lb.len();
    }
    check = alt_step(check, bytes as u64);
    (splitmix64(primary), fmix64(check), labels.len(), bytes)
}

/// Gets the max width of multi text.
pub fn measure_max_text_width_family(
    font_family: &str,
    font_size: f32,
    texts: Vec<&str>,
) -> Result<Box> {
    let mut result = Box::default();
    for item in texts.iter() {
        let b = measure_text_width_family(font_family, font_size, item)?;
        if b.width() > result.width() {
            result = b;
        }
    }
    Ok(result)
}

/// Shortens `text` with an ellipsis so it is at most `max_width` wide at
/// `font_size`; text that already fits comes back unchanged.
pub(crate) fn text_ellipsis(
    font_family: &str,
    font_size: f32,
    text: &str,
    max_width: f32,
) -> String {
    const ELLIPSIS: &str = "…";
    let Ok(result) = with_font(font_family, |font| {
        let mut extent = Extent::new(font, font_size);
        let mut fits = true;
        if text.is_ascii() {
            for &b in text.as_bytes() {
                extent.push(b as char);
                if extent.width() > max_width {
                    fits = false;
                    break;
                }
            }
        } else {
            for c in text.chars() {
                extent.push(c);
                if extent.width() > max_width {
                    fits = false;
                    break;
                }
            }
        }
        if fits && extent.width() <= max_width {
            return text.to_string();
        }

        let mut char_ends = Vec::new();
        let len = if text.is_ascii() {
            text.len()
        } else {
            char_ends.extend(text.char_indices().map(|(i, c)| i + c.len_utf8()));
            char_ends.len()
        };
        let byte_of = |idx: usize| -> usize {
            if idx == 0 {
                0
            } else if char_ends.is_empty() {
                idx
            } else {
                char_ends[idx - 1]
            }
        };

        // Binary search the longest prefix that fits together with the ellipsis.
        // Advancing `lo_extent` as `lo` grows keeps total glyph layouts O(n)
        // with zero per-iteration string allocations.
        let (mut lo, mut hi) = (0_usize, len);
        let mut lo_extent = Extent::new(font, font_size);
        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            let mut probe = lo_extent;
            probe.push_str(&text[byte_of(lo)..byte_of(mid)]);
            let mut with_ellipsis = probe;
            with_ellipsis.push('…');
            if with_ellipsis.width() <= max_width {
                lo = mid;
                lo_extent = probe;
            } else {
                hi = mid - 1;
            }
        }
        let end = byte_of(lo);
        let mut out = String::with_capacity(end + ELLIPSIS.len());
        out.push_str(&text[..end]);
        out.push_str(ELLIPSIS);
        out
    }) else {
        return text.to_string();
    };
    result
}

/// Cuts the text wrap fix size to muli text list.
pub fn text_wrap_fit(
    font_family: &str,
    font_size: f32,
    text: &str,
    width: f32,
) -> Result<Vec<String>> {
    with_font(font_family, |font| {
        if text.is_empty() {
            return if 0.0 <= width {
                vec![String::new()]
            } else {
                Vec::new()
            };
        }
        // Append char by char into one running extent instead of measuring the
        // full string separately beforehand (O(n) single pass). No kerning is
        // applied, so the running extent matches a fresh one of the same prefix.
        let mut extent = Extent::new(font, font_size);
        let mut line_start = 0usize;
        let mut broke = false;
        let mut result = Vec::new();
        for (byte_idx, item) in text.char_indices() {
            extent.push(item);
            if extent.width() > width {
                result.push(text[line_start..byte_idx].to_string());
                line_start = byte_idx;
                broke = true;
                // Start the next line's measurement from scratch.
                extent = Extent::new(font, font_size);
                extent.push(item);
            }
        }
        if !broke {
            return vec![text.to_string()];
        }
        result.push(text[line_start..].to_string());
        result
    })
}

#[cfg(test)]
mod tests {
    use super::{
        Arc, Extent, FONT_GENERATION, GLYPH_CACHE_LIMIT, GLYPHS, Mutex, Ordering, get_font,
        get_font_families, global_fonts, measure_label_row_width,
        measure_text as measure_font_text, measure_text_width_family, text_ellipsis, text_wrap_fit,
    };
    use crate::{
        DEFAULT_FONT_DATA, DEFAULT_FONT_FAMILY, add_font_buffers, add_fonts, format_string,
    };
    use pretty_assertions::assert_eq;

    fn reference_text_ellipsis(
        font_family: &str,
        font_size: f32,
        text: &str,
        max_width: f32,
    ) -> String {
        let Ok(font) = get_font(font_family) else {
            return text.to_string();
        };
        if measure_font_text(&font, font_size, text).width() <= max_width {
            return text.to_string();
        }
        const ELLIPSIS: &str = "…";
        let chars: Vec<char> = text.chars().collect();
        let (mut lo, mut hi) = (0_usize, chars.len());
        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            let candidate: String = chars[..mid]
                .iter()
                .copied()
                .chain(ELLIPSIS.chars())
                .collect();
            if measure_font_text(&font, font_size, &candidate).width() <= max_width {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        chars[..lo]
            .iter()
            .copied()
            .chain(ELLIPSIS.chars())
            .collect()
    }

    fn reference_text_wrap_fit(
        font_family: &str,
        font_size: f32,
        text: &str,
        width: f32,
    ) -> Vec<String> {
        let font = get_font(font_family).unwrap();
        let b = measure_font_text(&font, font_size, text);
        if b.width() <= width {
            return vec![text.to_string()];
        }
        let mut extent = Extent::new(&font, font_size);
        let mut current = String::new();
        let mut result = vec![];
        for item in text.chars() {
            extent.push(item);
            if extent.width() > width {
                result.push(current);
                current = String::from(item);
                extent = Extent::new(&font, font_size);
                extent.push(item);
                continue;
            }
            current.push(item);
        }
        if !current.is_empty() {
            result.push(current);
        }
        result
    }
    #[test]
    fn measure_text() {
        let name = "Roboto";
        get_font(name).unwrap();

        let str = "Hello World!";
        let b = measure_text_width_family(name, 14.0, str).unwrap();

        assert_eq!(79.0, b.width().ceil());
        assert_eq!(14.0, b.height());

        assert_eq!("Roboto", get_font_families().unwrap().join(","));
    }
    #[test]
    fn glyphs_are_read_as_they_are_measured() {
        let font = get_font("Roboto").unwrap();
        // A space has no outline, and so no box; it still takes room.
        let space = font.glyph(' ');
        assert_eq!((0.0, 0.0), (space.width, space.height));
        assert!(space.advance > 0.0);
        // A letter stands on the baseline.
        let letter = font.glyph('H');
        assert!(letter.width > 0.0 && letter.height > 0.0 && letter.ymin == 0.0);
        assert!(letter.advance > letter.width);

        // The glyphs a thread has read are kept, up to a limit: more
        // characters than that (none of them in the font) do not grow it.
        let first = 0x4E00_u32;
        for code in first..first + GLYPH_CACHE_LIMIT as u32 + 100 {
            font.glyph(char::from_u32(code).unwrap());
        }
        let kept = GLYPHS.with(|cell| cell.borrow().1.len());
        assert!(kept > 0 && kept <= GLYPH_CACHE_LIMIT, "{kept}");
        // What was dropped is read again, the same.
        let again = font.glyph('H');
        assert_eq!(
            (letter.advance, letter.width, letter.height),
            (again.advance, again.width, again.height)
        );
    }
    #[test]
    fn wrap_fit() {
        let name = "Roboto";
        let result = text_wrap_fit(name, 14.0, "An event-driven, non-blocking I/O platform for writing asynchronous I/O backed applications", 100.0).unwrap();
        assert_eq!(
            vec![
                "An event-drive",
                "n, non-blocking ",
                "I/O platform fo",
                "r writing async",
                "hronous I/O ba",
                "cked applicati",
                "ons",
            ],
            result
        );
    }
    #[test]
    fn label_row_width_matches_joined_string() {
        let name = "Roboto";
        let labels: Vec<String> = ["Mon", "Tue", "Wednesday", "t10000"]
            .into_iter()
            .map(str::to_string)
            .collect();
        let joined = labels.join(" ");
        let expected = measure_text_width_family(name, 14.0, &joined)
            .unwrap()
            .width();
        let width = measure_label_row_width(name, 14.0, "", &labels).unwrap();
        assert_eq!(expected, width);
        assert_eq!(
            width,
            measure_label_row_width(name, 14.0, "", &labels).unwrap()
        );

        let formatter = "[{c}]";
        let formatted = labels
            .iter()
            .map(|label| format_string(label, formatter))
            .collect::<Vec<_>>()
            .join(" ");
        let expected = measure_text_width_family(name, 14.0, &formatted)
            .unwrap()
            .width();
        assert_eq!(
            expected,
            measure_label_row_width(name, 14.0, formatter, &labels).unwrap()
        );

        // Label containing braces must still match `format_string` identically.
        let brace_labels = vec!["{t}".to_string(), "a{c}b".to_string()];
        let brace_formatter = "{c} {t}";
        let expected_brace = measure_text_width_family(
            name,
            14.0,
            &brace_labels
                .iter()
                .map(|l| format_string(l, brace_formatter))
                .collect::<Vec<_>>()
                .join(" "),
        )
        .unwrap()
        .width();
        assert_eq!(
            expected_brace,
            measure_label_row_width(name, 14.0, brace_formatter, &brace_labels).unwrap()
        );
    }

    #[test]
    fn ascii_glyph_table_matches_read_glyph() {
        let font = get_font("Roboto").unwrap();
        for code in 0_u8..128 {
            let ch = code as char;
            let cached = font.glyph(ch);
            let direct = font.read_glyph(ch);
            assert_eq!(
                (
                    cached.advance.to_bits(),
                    cached.xmin.to_bits(),
                    cached.ymin.to_bits(),
                    cached.width.to_bits(),
                    cached.height.to_bits()
                ),
                (
                    direct.advance.to_bits(),
                    direct.xmin.to_bits(),
                    direct.ymin.to_bits(),
                    direct.width.to_bits(),
                    direct.height.to_bits()
                ),
                "ASCII mismatch at code {code}"
            );
        }
    }

    #[test]
    fn ellipsis_and_wrap_fit_match_reference() {
        let samples = [
            "",
            "A",
            "Hello World!",
            "An event-driven, non-blocking I/O platform",
            "line1\nline2\nlonger line three",
            "中文测试标签很长很长",
            "Mixed 中英文 café 🚀 label",
        ];
        for text in samples {
            for max_w in [-5.0, 0.0, 5.0, 20.0, 45.0, 100.0, 500.0, f32::NAN] {
                assert_eq!(
                    reference_text_ellipsis("Roboto", 14.0, text, max_w),
                    text_ellipsis("Roboto", 14.0, text, max_w),
                    "ellipsis mismatch for {text:?} at {max_w}"
                );
                assert_eq!(
                    reference_text_wrap_fit("Roboto", 14.0, text, max_w),
                    text_wrap_fit("Roboto", 14.0, text, max_w).unwrap(),
                    "wrap_fit mismatch for {text:?} at {max_w}"
                );
            }
        }
    }

    #[test]
    fn tls_font_slot_invalidates_after_add_fonts() {
        let _test_guard = test_registry_lock();
        // Warm TLS slot on an unregistered family (falls back to Roboto),
        // then register it and verify the slot refreshes via FONT_GENERATION.
        let before = get_font("Roboto").unwrap().id;
        let miss = get_font("SlotTestFont").unwrap().id;
        assert_eq!(before, miss);

        // Clone embedded Roboto renaming "Roboto" -> "SlotTf" (6 chars), or
        // test generation bump via add_fonts with DEFAULT_FONT_DATA.
        let mut font_bytes = DEFAULT_FONT_DATA.to_vec();
        let utf16_from: Vec<u8> = "Roboto".bytes().flat_map(|b| [0, b]).collect();
        let utf16_to: Vec<u8> = "SlotTf".bytes().flat_map(|b| [0, b]).collect();
        let mut idx = 0;
        while idx + utf16_from.len() <= font_bytes.len() {
            if font_bytes[idx..idx + utf16_from.len()] == utf16_from[..] {
                font_bytes[idx..idx + utf16_to.len()].copy_from_slice(&utf16_to);
                idx += utf16_from.len();
            } else {
                idx += 1;
            }
        }
        let fallback_before = get_font("SlotTf").unwrap().id;
        assert_eq!(before, fallback_before);
        add_fonts(&[&font_bytes]).unwrap();
        let registered = get_font("SlotTf").unwrap().id;
        assert_ne!(fallback_before, registered);
    }

    fn test_registry_lock() -> std::sync::MutexGuard<'static, ()> {
        static TEST_REGISTRY_LOCK: Mutex<()> = Mutex::new(());
        TEST_REGISTRY_LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    // Mutates only the `modified` timestamp inside the `head` table so the
    // bytes are distinct while the family name remains `"Roboto"` (avoiding
    // interference with `measure_text`).
    fn roboto_with_modified_tag(tag: u64) -> Vec<u8> {
        let mut bytes = DEFAULT_FONT_DATA.to_vec();
        let u32_at = |data: &[u8], at: usize| {
            u32::from_be_bytes(data[at..at + 4].try_into().unwrap()) as usize
        };
        let count = u16::from_be_bytes([bytes[4], bytes[5]]) as usize;
        let head_offset = (0..count)
            .map(|i| 12 + i * 16)
            .find(|&record| &bytes[record..record + 4] == b"head")
            .map(|record| u32_at(&bytes, record + 8))
            .expect("head table");
        bytes[head_offset + 28..head_offset + 36].copy_from_slice(&tag.to_be_bytes());
        bytes
    }

    #[test]
    fn add_font_buffers_moves_bytes_without_copying() {
        let _test_guard = test_registry_lock();
        let bytes = roboto_with_modified_tag(0x1111_2222_3333_4444);
        let expected_bytes = bytes.clone();
        let expected_ptr = bytes.as_ptr();

        add_font_buffers([bytes]).unwrap();

        let registry = global_fonts().unwrap().load();
        let stored = registry
            .datas
            .iter()
            .find(|d| (***d).as_ref() == expected_bytes.as_slice())
            .expect("owned buffer must be stored");
        assert_eq!((**stored).as_ref().as_ptr(), expected_ptr);
        let active = registry.fonts.get(DEFAULT_FONT_FAMILY).unwrap();
        assert!(Arc::ptr_eq(&active.data, stored));
    }

    #[test]
    fn register_fonts_deduplicates_identical_bytes() {
        let _test_guard = test_registry_lock();
        let bytes = roboto_with_modified_tag(0xAAAA_BBBB_CCCC_DDDD);

        // Passing duplicate slices within one call stores one copy.
        add_fonts(&[&bytes, &bytes]).unwrap();
        let reg1 = global_fonts().unwrap().load();
        let matches1: Vec<_> = reg1
            .datas
            .iter()
            .filter(|d| (***d).as_ref() == bytes.as_slice())
            .collect();
        assert_eq!(matches1.len(), 1);
        let first_arc = matches1[0].clone();
        let gen_after_first = FONT_GENERATION.load(Ordering::Acquire);

        // Repeating the already-active bytes via `add_fonts` and
        // `add_font_buffers` is a complete no-op: count stays 1, Arc pointer
        // stays identical, and generation does not advance.
        add_fonts(&[&bytes]).unwrap();
        add_font_buffers([bytes.clone()]).unwrap();

        let reg2 = global_fonts().unwrap().load();
        let matches2: Vec<_> = reg2
            .datas
            .iter()
            .filter(|d| (***d).as_ref() == bytes.as_slice())
            .collect();
        assert_eq!(matches2.len(), 1);
        assert!(Arc::ptr_eq(&first_arc, matches2[0]));
        assert_eq!(FONT_GENERATION.load(Ordering::Acquire), gen_after_first);

        // Re-registering DEFAULT_FONT_DATA reuses the existing embedded slice
        // without adding a duplicate entry, while restoring `"Roboto"`'s
        // active face and advancing FONT_GENERATION.
        add_fonts(&[DEFAULT_FONT_DATA]).unwrap();
        let reg3 = global_fonts().unwrap().load();
        assert_eq!(
            reg3.datas
                .iter()
                .filter(|d| (***d).as_ref() == DEFAULT_FONT_DATA)
                .count(),
            1
        );
        let active_roboto = reg3.fonts.get(DEFAULT_FONT_FAMILY).unwrap();
        assert_eq!((*active_roboto.data).as_ref(), DEFAULT_FONT_DATA);
        assert_eq!(FONT_GENERATION.load(Ordering::Acquire), gen_after_first + 1);
    }

    #[test]
    fn concurrent_registrations_of_same_bytes_store_one_copy() {
        let _test_guard = test_registry_lock();
        let bytes = roboto_with_modified_tag(0x9999_8888_7777_6666);

        std::thread::scope(|scope| {
            for i in 0..8 {
                let bytes_ref = bytes.as_slice();
                let owned = bytes.clone();
                scope.spawn(move || {
                    if i % 2 == 0 {
                        add_fonts(&[bytes_ref]).unwrap();
                    } else {
                        add_font_buffers([owned]).unwrap();
                    }
                });
            }
        });

        let registry = global_fonts().unwrap().load();
        let matches: Vec<_> = registry
            .datas
            .iter()
            .filter(|d| (***d).as_ref() == bytes.as_slice())
            .collect();
        assert_eq!(matches.len(), 1);
        let active = registry.fonts.get(DEFAULT_FONT_FAMILY).unwrap();
        assert!(Arc::ptr_eq(&active.data, matches[0]));
    }

    fn renamed_roboto_with_weight(target_name: &str, weight: u16, tag: u64) -> Vec<u8> {
        assert_eq!(target_name.len(), "Roboto".len());
        let mut bytes = roboto_with_modified_tag(tag);
        let utf16 = |text: &str| -> Vec<u8> { text.bytes().flat_map(|b| [0, b]).collect() };
        let (from, to) = (utf16("Roboto"), utf16(target_name));
        let u32_at = |data: &[u8], at: usize| {
            u32::from_be_bytes(data[at..at + 4].try_into().unwrap()) as usize
        };
        let count = u16::from_be_bytes([bytes[4], bytes[5]]) as usize;
        let find_table = |data: &[u8], name: &[u8; 4]| -> (usize, usize) {
            (0..count)
                .map(|i| 12 + i * 16)
                .find(|&rec| &data[rec..rec + 4] == name)
                .map(|rec| (u32_at(data, rec + 8), u32_at(data, rec + 12)))
                .unwrap()
        };
        let (name_off, name_len) = find_table(&bytes, b"name");
        let (os2_off, _) = find_table(&bytes, b"OS/2");
        let mut at = name_off;
        while at + from.len() <= name_off + name_len {
            if bytes[at..at + from.len()] == from[..] {
                bytes[at..at + to.len()].copy_from_slice(&to);
                at += from.len();
            } else {
                at += 1;
            }
        }
        bytes[os2_off + 4..os2_off + 6].copy_from_slice(&weight.to_be_bytes());
        bytes
    }

    #[test]
    fn overwriting_family_releases_superseded_buffer_and_keeps_distinct_weights() {
        let _test_guard = test_registry_lock();

        // Register first Regular face for "GcTest".
        let v1 = renamed_roboto_with_weight("GcTest", 400, 0x0101_0101_0101_0101);
        let v1_copy = v1.clone();
        add_font_buffers([v1]).unwrap();
        let weak_v1 = {
            let reg = global_fonts().unwrap().load();
            let face = reg.fonts.get("GcTest").unwrap();
            Arc::downgrade(&face.data)
        };
        assert!(weak_v1.upgrade().is_some());
        measure_text_width_family("GcTest", 14.0, "Hi").unwrap();
        #[cfg(feature = "raster")]
        super::super::encoder::svg_to_rgba(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"40\" height=\"20\"><text x=\"2\" y=\"14\" font-family=\"GcTest\">Hi</text></svg>",
            None,
            None,
        )
        .unwrap();
        #[cfg(feature = "pdf")]
        super::super::pdf::svg_to_pdf(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"40\" height=\"20\"><text x=\"2\" y=\"14\" font-family=\"GcTest\">Hi</text></svg>",
        )
        .unwrap();

        // Register a distinct weight (Bold 700) for the same family: both buffers remain live.
        let bold = renamed_roboto_with_weight("GcTest", 700, 0x0202_0202_0202_0202);
        let bold_copy = bold.clone();
        add_font_buffers([bold]).unwrap();
        assert!(weak_v1.upgrade().is_some());
        {
            let reg = global_fonts().unwrap().load();
            assert!(
                reg.datas
                    .iter()
                    .any(|d| (**d).as_ref() == v1_copy.as_slice())
            );
            assert!(
                reg.datas
                    .iter()
                    .any(|d| (**d).as_ref() == bold_copy.as_slice())
            );
        }

        // Overwrite Regular 400 with v2: old Regular buffer is released, while Bold 700 stays.
        let v2 = renamed_roboto_with_weight("GcTest", 400, 0x0303_0303_0303_0303);
        let v2_copy = v2.clone();
        add_font_buffers([v2]).unwrap();
        {
            let reg = global_fonts().unwrap().load();
            assert!(
                reg.datas
                    .iter()
                    .any(|d| (**d).as_ref() == v2_copy.as_slice())
            );
            assert!(
                reg.datas
                    .iter()
                    .any(|d| (**d).as_ref() == bold_copy.as_slice())
            );
            assert!(
                !reg.datas
                    .iter()
                    .any(|d| (**d).as_ref() == v1_copy.as_slice())
            );
        }

        // Wait briefly for any concurrent unit test's in-flight ArcSwap/usvg snapshot to finish.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while weak_v1.upgrade().is_some() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(
            weak_v1.upgrade().is_none(),
            "superseded Regular font buffer should be dropped"
        );
    }
}
