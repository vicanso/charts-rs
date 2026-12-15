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
use ttf_parser::{Face, GlyphId, Language, OutlineBuilder, PlatformId, Tag, name_id};

// Crate-level error/result (see `error.rs`); re-exported to keep `font::Error`.
pub use super::error::{Error, Result};

/// The default font family (the embedded Roboto).
pub static DEFAULT_FONT_FAMILY: &str = "Roboto";
/// Raw TTF data of the embedded default font.
pub static DEFAULT_FONT_DATA: &[u8] = include_bytes!("../Roboto.ttf");

/// Raw font bytes shared between the registry and the raster / PDF `fontdb`s
/// (`raster` / `pdf` features), so each font is held in memory once.
pub(crate) type FontData = Arc<dyn AsRef<[u8]> + Send + Sync>;

/// A registered font: its bytes, and the numbers every measurement starts
/// from. The glyphs are read from the bytes as they are first measured, so a
/// font costs no more memory than its file.
struct FontFace {
    // Tells the fonts apart in the per-thread glyph cache.
    id: u64,
    data: FontData,
    data_hash: u64,
    // Which of the faces of a collection (`.ttc`) it is; 0 otherwise.
    index: u32,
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
struct RegisteredFace {
    families: Vec<String>,
    is_italic: bool,
    weight: u16,
    width: u16,
    face: Arc<FontFace>,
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

struct FontRegistry {
    fonts: HashMap<String, Arc<FontFace>>,
    /// All registered font faces preserved in registration order for bold/italic
    /// selection and per-character glyph fallback when converting text to paths.
    faces: Vec<RegisteredFace>,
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
fn symbol_glyph(face: &Face, c: char) -> Option<GlyphId> {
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

fn global_fonts() -> Result<&'static ArcSwap<FontRegistry>> {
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

    let datas_changed = !new_datas.is_empty();
    let fonts_changed = chosen.iter().any(|(family, (_, face))| {
        current.fonts.get(family).is_none_or(|existing| {
            !Arc::ptr_eq(&existing.data, &face.data) || existing.index != face.index
        })
    });
    if !datas_changed && !fonts_changed {
        return Ok(());
    }

    let mut fonts = current.fonts.clone();
    for (family, (_, font)) in chosen {
        fonts.insert(family, font);
    }
    let mut faces = current.faces.clone();
    for rf in parsed_faces {
        faces.retain(|existing| {
            !(Arc::ptr_eq(&existing.face.data, &rf.face.data)
                && existing.face.index == rf.face.index)
        });
        faces.push(rf);
    }
    let mut datas = current.datas.clone();
    datas.extend(new_datas);
    let mut hashes = current.hashes.clone();
    hashes.extend(new_hashes);

    cell.store(Arc::new(FontRegistry {
        fonts,
        faces,
        datas,
        hashes,
    }));
    FONT_GENERATION.fetch_add(1, Ordering::Release);
    #[cfg(any(feature = "raster", feature = "pdf"))]
    if datas_changed {
        #[cfg(feature = "raster")]
        super::encoder::rebuild_fontdb(&cell.load().datas);
        #[cfg(feature = "pdf")]
        super::pdf::rebuild_fontdb(&cell.load().datas);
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
pub(crate) fn registered_font_datas() -> Vec<FontData> {
    global_fonts()
        .map(|cell| cell.load().datas.clone())
        .unwrap_or_default()
}

thread_local! {
    static LAST_FONT: RefCell<Option<(u64, String, Arc<FontFace>)>> = const { RefCell::new(None) };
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
            if let Some((cached_gen, cached_name, font)) = slot.as_ref()
                && *cached_gen == generation
                && cached_name == name
            {
                return Ok(font.clone());
            }
        }
        let font = load_font_from_registry(name)?;
        *cell.borrow_mut() = Some((generation, name.to_string(), font.clone()));
        Ok(font)
    })
}

/// Runs `f` with the resolved `FontFace`, avoiding `Arc` refcount traffic on TLS hits.
fn with_font<R>(name: &str, f: impl FnOnce(&FontFace) -> R) -> Result<R> {
    let generation = FONT_GENERATION.load(Ordering::Acquire);
    LAST_FONT.with(|cell| {
        {
            let slot = cell.borrow();
            if let Some((cached_gen, cached_name, font)) = slot.as_ref()
                && *cached_gen == generation
                && cached_name == name
            {
                return Ok(f(font));
            }
        }
        let font = load_font_from_registry(name)?;
        let result = f(&font);
        *cell.borrow_mut() = Some((generation, name.to_string(), font));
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
#[allow(dead_code)]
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

const VALUE_X_ADVANCE_BIT: u16 = 0x0004;

#[inline]
fn read_be_u16(bytes: &[u8], off: usize) -> Option<u16> {
    let b = bytes.get(off..off + 2)?;
    Some(u16::from_be_bytes([b[0], b[1]]))
}

#[inline]
fn read_be_i16(bytes: &[u8], off: usize) -> Option<i16> {
    let b = bytes.get(off..off + 2)?;
    Some(i16::from_be_bytes([b[0], b[1]]))
}

#[inline]
fn read_be_u32(bytes: &[u8], off: usize) -> Option<u32> {
    let b = bytes.get(off..off + 4)?;
    Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

fn coverage_index(cov: &[u8], gid: u16) -> Option<usize> {
    let format = read_be_u16(cov, 0)?;
    match format {
        1 => {
            let count = usize::from(read_be_u16(cov, 2)?);
            let mut lo = 0usize;
            let mut hi = count;
            while lo < hi {
                let mid = lo + (hi - lo) / 2;
                let g = read_be_u16(cov, 4 + mid * 2)?;
                match g.cmp(&gid) {
                    std::cmp::Ordering::Less => lo = mid + 1,
                    std::cmp::Ordering::Greater => hi = mid,
                    std::cmp::Ordering::Equal => return Some(mid),
                }
            }
            None
        }
        2 => {
            let count = usize::from(read_be_u16(cov, 2)?);
            let mut lo = 0usize;
            let mut hi = count;
            while lo < hi {
                let mid = lo + (hi - lo) / 2;
                let rec = 4 + mid * 6;
                let start = read_be_u16(cov, rec)?;
                let end = read_be_u16(cov, rec + 2)?;
                if gid < start {
                    hi = mid;
                } else if gid > end {
                    lo = mid + 1;
                } else {
                    let start_cov = read_be_u16(cov, rec + 4)?;
                    return Some(usize::from(start_cov) + usize::from(gid - start));
                }
            }
            None
        }
        _ => None,
    }
}

fn class_def_get(cd: &[u8], gid: u16) -> u16 {
    let Some(format) = read_be_u16(cd, 0) else {
        return 0;
    };
    match format {
        1 => {
            let Some(start) = read_be_u16(cd, 2) else {
                return 0;
            };
            let Some(count) = read_be_u16(cd, 4) else {
                return 0;
            };
            if gid < start {
                return 0;
            }
            let idx = usize::from(gid - start);
            if idx >= usize::from(count) {
                return 0;
            }
            read_be_u16(cd, 6 + idx * 2).unwrap_or(0)
        }
        2 => {
            let Some(count) = read_be_u16(cd, 2).map(usize::from) else {
                return 0;
            };
            let mut lo = 0usize;
            let mut hi = count;
            while lo < hi {
                let mid = lo + (hi - lo) / 2;
                let rec = 4 + mid * 6;
                let (Some(start), Some(end)) = (read_be_u16(cd, rec), read_be_u16(cd, rec + 2))
                else {
                    return 0;
                };
                if gid < start {
                    hi = mid;
                } else if gid > end {
                    lo = mid + 1;
                } else {
                    return read_be_u16(cd, rec + 4).unwrap_or(0);
                }
            }
            0
        }
        _ => 0,
    }
}

fn pair_pos_x_advance(sub: &[u8], prev: u16, curr: u16) -> Option<i16> {
    let format = read_be_u16(sub, 0)?;
    let cov_off = usize::from(read_be_u16(sub, 2)?);
    let vf1 = read_be_u16(sub, 4)?;
    let vf2 = read_be_u16(sub, 6)?;
    if (vf1 & VALUE_X_ADVANCE_BIT) == 0 {
        return None;
    }
    let vr1_len = usize::from((vf1 & 0x00FF).count_ones() as u16) * 2;
    let vr2_len = usize::from((vf2 & 0x00FF).count_ones() as u16) * 2;
    let xadv_off = usize::from((vf1 & 0x0003).count_ones() as u16) * 2;

    match format {
        1 => {
            let cov_idx = coverage_index(sub.get(cov_off..)?, prev)?;
            let pair_set_count = usize::from(read_be_u16(sub, 8)?);
            if cov_idx >= pair_set_count {
                return None;
            }
            let pset_off = usize::from(read_be_u16(sub, 10 + cov_idx * 2)?);
            let pset = sub.get(pset_off..)?;
            let pv_count = usize::from(read_be_u16(pset, 0)?);
            let stride = 2 + vr1_len + vr2_len;
            let mut lo = 0usize;
            let mut hi = pv_count;
            while lo < hi {
                let mid = lo + (hi - lo) / 2;
                let rec = 2 + mid * stride;
                let second = read_be_u16(pset, rec)?;
                match second.cmp(&curr) {
                    std::cmp::Ordering::Less => lo = mid + 1,
                    std::cmp::Ordering::Greater => hi = mid,
                    std::cmp::Ordering::Equal => return read_be_i16(pset, rec + 2 + xadv_off),
                }
            }
            None
        }
        2 => {
            coverage_index(sub.get(cov_off..)?, prev)?;
            let cd1_off = usize::from(read_be_u16(sub, 8)?);
            let cd2_off = usize::from(read_be_u16(sub, 10)?);
            let c1_count = read_be_u16(sub, 12)?;
            let c2_count = read_be_u16(sub, 14)?;
            let c1 = class_def_get(sub.get(cd1_off..)?, prev);
            let c2 = class_def_get(sub.get(cd2_off..)?, curr);
            if c1 >= c1_count || c2 >= c2_count {
                return None;
            }
            let rec_len = vr1_len + vr2_len;
            let rec = 16 + (usize::from(c1) * usize::from(c2_count) + usize::from(c2)) * rec_len;
            read_be_i16(sub, rec + xadv_off)
        }
        _ => None,
    }
}

fn gpos_kern(face: &Face<'_>, prev: GlyphId, curr: GlyphId) -> Option<i16> {
    let gpos = face.raw_face().table(Tag::from_bytes(b"GPOS"))?;
    let feat_off = usize::from(read_be_u16(gpos, 6)?);
    let lookup_off = usize::from(read_be_u16(gpos, 8)?);
    let feat_list = gpos.get(feat_off..)?;
    let lookup_list = gpos.get(lookup_off..)?;

    let feat_count = usize::from(read_be_u16(feat_list, 0)?);
    let lookup_count = usize::from(read_be_u16(lookup_list, 0)?);
    let mut kern_lookups: Vec<u16> = Vec::new();
    for i in 0..feat_count {
        let rec = 2 + i * 6;
        let tag = feat_list.get(rec..rec + 4)?;
        if tag == b"kern" {
            let f_off = usize::from(read_be_u16(feat_list, rec + 4)?);
            let feat = feat_list.get(f_off..)?;
            let l_cnt = usize::from(read_be_u16(feat, 2)?);
            for j in 0..l_cnt {
                let li = read_be_u16(feat, 4 + j * 2)?;
                if usize::from(li) < lookup_count && !kern_lookups.contains(&li) {
                    kern_lookups.push(li);
                    if kern_lookups.len() >= 64 {
                        break;
                    }
                }
            }
        }
    }
    if kern_lookups.is_empty() {
        return None;
    }
    kern_lookups.sort_unstable();

    for li in kern_lookups {
        let l_off = usize::from(read_be_u16(lookup_list, 2 + usize::from(li) * 2)?);
        let lookup = lookup_list.get(l_off..)?;
        let l_type = read_be_u16(lookup, 0)?;
        if l_type != 2 && l_type != 9 {
            continue;
        }
        let sub_count = usize::from(read_be_u16(lookup, 4)?);
        for s in 0..sub_count {
            let sub_off = usize::from(read_be_u16(lookup, 6 + s * 2)?);
            let mut sub = lookup.get(sub_off..)?;
            if l_type == 9 {
                let ext_fmt = read_be_u16(sub, 0)?;
                let ext_type = read_be_u16(sub, 2)?;
                if ext_fmt != 1 || ext_type != 2 {
                    continue;
                }
                let ext_off = usize::try_from(read_be_u32(sub, 4)?).ok()?;
                sub = sub.get(ext_off..)?;
            }
            if let Some(val) = pair_pos_x_advance(sub, prev.0, curr.0) {
                return Some(val);
            }
        }
    }
    None
}

fn glyph_pair_kerning(face: &Face<'_>, prev: GlyphId, curr: GlyphId) -> f32 {
    if let Some(k) = gpos_kern(face, prev, curr) {
        return f32::from(k);
    }
    if let Some(kern) = face.tables().kern {
        let mut total = 0_i32;
        for sub in kern.subtables {
            if sub.horizontal
                && !sub.variable
                && !sub.has_cross_stream
                && let Some(k) = sub.glyphs_kerning(prev, curr)
            {
                total += i32::from(k);
            }
        }
        return total as f32;
    }
    0.0
}

fn parse_target_weight(want_bold: bool, font_weight: Option<&str>) -> u16 {
    if want_bold {
        return 700;
    }
    let Some(raw) = font_weight.map(str::trim).filter(|s| !s.is_empty()) else {
        return 400;
    };
    if raw.eq_ignore_ascii_case("bold") || raw.eq_ignore_ascii_case("bolder") {
        700
    } else if raw.eq_ignore_ascii_case("lighter") {
        300
    } else if raw.eq_ignore_ascii_case("normal") {
        400
    } else if let Ok(n) = raw.parse::<u16>() {
        n.clamp(100, 1000)
    } else {
        400
    }
}

fn parse_target_italic(want_italic: bool, font_style: Option<&str>) -> bool {
    want_italic
        || font_style.is_some_and(|s| {
            let t = s.trim();
            t.eq_ignore_ascii_case("italic") || t.eq_ignore_ascii_case("oblique")
        })
}

fn select_primary_face_idx(
    reg: &FontRegistry,
    family_spec: &str,
    italic: bool,
    weight: u16,
) -> usize {
    let best_for_family = |family: &str| -> Option<usize> {
        reg.faces
            .iter()
            .enumerate()
            .filter(|(_, rf)| rf.families.iter().any(|f| f.eq_ignore_ascii_case(family)))
            .min_by_key(|(idx, rf)| {
                (
                    rf.is_italic != italic,
                    rf.weight.abs_diff(weight),
                    rf.width.abs_diff(5),
                    std::cmp::Reverse(*idx),
                )
            })
            .map(|(idx, _)| idx)
    };

    for raw in family_spec.split(',') {
        let name = raw.trim().trim_matches(|c| c == '"' || c == '\'').trim();
        if !name.is_empty()
            && let Some(idx) = best_for_family(name)
        {
            return idx;
        }
    }
    best_for_family(DEFAULT_FONT_FAMILY).unwrap_or(0)
}

fn ensure_parsed_face<'s, 'd>(
    reg: &'d FontRegistry,
    slots: &'s mut [Option<Face<'d>>],
    idx: usize,
) -> Option<&'s Face<'d>> {
    if slots[idx].is_none() {
        let rf = &reg.faces[idx];
        slots[idx] = Face::parse((*rf.face.data).as_ref(), rf.face.index).ok();
    }
    slots[idx].as_ref()
}

fn lookup_char_glyph<'a>(
    reg: &'a FontRegistry,
    parsed_faces: &mut [Option<Face<'a>>],
    primary_idx: usize,
    italic: bool,
    weight: u16,
    c: char,
) -> Option<(usize, GlyphId)> {
    if let Some(face) = ensure_parsed_face(reg, parsed_faces, primary_idx)
        && let Some(gid) = face.glyph_index(c).or_else(|| symbol_glyph(face, c))
    {
        return Some((primary_idx, gid));
    }

    let mut candidates: Vec<usize> = (0..reg.faces.len())
        .filter(|&idx| idx != primary_idx)
        .collect();
    candidates.sort_by_key(|&idx| {
        let rf = &reg.faces[idx];
        (
            rf.is_italic != italic,
            rf.weight.abs_diff(weight),
            std::cmp::Reverse(idx),
        )
    });
    for idx in candidates {
        if let Some(face) = ensure_parsed_face(reg, parsed_faces, idx)
            && let Some(gid) = face.glyph_index(c).or_else(|| symbol_glyph(face, c))
        {
            return Some((idx, gid));
        }
    }
    Some((primary_idx, GlyphId(0)))
}

fn alignment_baseline_shift(face: &Face<'_>, font_size: f32, baseline: Option<&str>) -> f32 {
    let Some(name) = baseline.map(str::trim).filter(|s| !s.is_empty()) else {
        return 0.0;
    };
    let upem = f32::from(face.units_per_em().max(1));
    let scale = font_size / upem;
    let ascent = f32::from(face.ascender()) * scale;
    let descent = f32::from(face.descender()) * scale;
    let x_height_units = face
        .x_height()
        .filter(|&x| x > 0)
        .map(f32::from)
        .unwrap_or_else(|| {
            ((f32::from(face.ascender()) - f32::from(face.descender())) * 0.45).round()
        });
    let x_height = x_height_units * scale;

    if name.eq_ignore_ascii_case("before-edge") || name.eq_ignore_ascii_case("text-before-edge") {
        ascent
    } else if name.eq_ignore_ascii_case("middle") {
        x_height * 0.5
    } else if name.eq_ignore_ascii_case("central") {
        0.5 * (ascent + descent)
    } else if name.eq_ignore_ascii_case("after-edge")
        || name.eq_ignore_ascii_case("text-after-edge")
        || name.eq_ignore_ascii_case("ideographic")
    {
        descent
    } else if name.eq_ignore_ascii_case("hanging") {
        ascent * 0.8
    } else if name.eq_ignore_ascii_case("mathematical") {
        ascent * 0.5
    } else {
        0.0
    }
}

fn push_path_num(out: &mut String, v: f32) {
    if !v.is_finite() || v.abs() > 1e14 {
        out.push('0');
        return;
    }
    let scaled = ((v as f64) * 100.0).round_ties_even() as i64;
    if scaled == 0 {
        out.push('0');
        return;
    }
    let mag = scaled.unsigned_abs();
    let int_part = mag / 100;
    let frac = (mag % 100) as u8;
    if scaled < 0 {
        out.push('-');
    }
    if int_part > 0 {
        let mut buf = [0_u8; 20];
        let mut pos = buf.len();
        let mut n = int_part;
        while n > 0 {
            pos -= 1;
            buf[pos] = b'0' + (n % 10) as u8;
            n /= 10;
        }
        out.push_str(std::str::from_utf8(&buf[pos..]).unwrap_or("0"));
    }
    if frac > 0 {
        out.push('.');
        let d1 = frac / 10;
        let d2 = frac % 10;
        out.push((b'0' + d1) as char);
        if d2 != 0 {
            out.push((b'0' + d2) as char);
        }
    }
}

struct SvgOutlineBuilder<'a> {
    out: &'a mut String,
    origin_x: f32,
    baseline_y: f32,
    scale: f32,
    pending_sep: bool,
}

impl SvgOutlineBuilder<'_> {
    #[inline]
    fn tx(&self, gx: f32) -> f32 {
        self.origin_x + gx * self.scale
    }

    #[inline]
    fn ty(&self, gy: f32) -> f32 {
        self.baseline_y - gy * self.scale
    }

    #[inline]
    fn push_xy(&mut self, gx: f32, gy: f32) {
        if self.pending_sep {
            self.out.push(' ');
        }
        push_path_num(self.out, self.tx(gx));
        self.out.push(' ');
        push_path_num(self.out, self.ty(gy));
        self.pending_sep = true;
    }
}

impl OutlineBuilder for SvgOutlineBuilder<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.out.push('M');
        self.pending_sep = false;
        self.push_xy(x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.out.push('L');
        self.pending_sep = false;
        self.push_xy(x, y);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.out.push('Q');
        self.pending_sep = false;
        self.push_xy(x1, y1);
        self.push_xy(x, y);
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.out.push('C');
        self.pending_sep = false;
        self.push_xy(x1, y1);
        self.push_xy(x2, y2);
        self.push_xy(x, y);
    }

    fn close(&mut self) {
        self.out.push('Z');
        self.pending_sep = false;
    }
}

pub(crate) struct TextPathRun<'a> {
    pub(crate) text: &'a str,
    pub(crate) bold: bool,
    pub(crate) italic: bool,
}

pub(crate) struct TextPathSpec<'a> {
    pub(crate) font_family: Option<&'a str>,
    pub(crate) font_size: Option<f32>,
    pub(crate) font_weight: Option<&'a str>,
    pub(crate) font_style: Option<&'a str>,
    pub(crate) x: Option<f32>,
    pub(crate) y: Option<f32>,
    pub(crate) dx: Option<f32>,
    pub(crate) dy: Option<f32>,
    pub(crate) line_height: Option<f32>,
    pub(crate) dominant_baseline: Option<&'a str>,
    pub(crate) alignment_baseline: Option<&'a str>,
    pub(crate) text_anchor: Option<&'a str>,
    pub(crate) text: &'a str,
    pub(crate) runs: &'a [TextPathRun<'a>],
}

/// Converts a text element specification into merged SVG `<path d="...">` data
/// matching `usvg 0.50` baseline alignment, pair kerning, `text-anchor`,
/// bold/italic selection, multi-line stepping, and registered CJK glyph fallback.
pub(crate) fn text_to_svg_path(spec: &TextPathSpec<'_>) -> String {
    let font_size = spec.font_size.unwrap_or(14.0);
    if !font_size.is_finite() || font_size <= 0.0 {
        return String::new();
    }
    let Ok(cell) = global_fonts() else {
        return String::new();
    };
    let reg = cell.load();
    if reg.faces.is_empty() {
        return String::new();
    }

    let family_spec = spec
        .font_family
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_FONT_FAMILY);
    let base_weight = parse_target_weight(false, spec.font_weight);
    let base_italic = parse_target_italic(false, spec.font_style);
    let base_primary_idx = select_primary_face_idx(&reg, family_spec, base_italic, base_weight);

    let mut parsed_faces: Vec<Option<Face<'_>>> = vec![None; reg.faces.len()];
    if parsed_faces[base_primary_idx].is_none() {
        let rf = &reg.faces[base_primary_idx];
        parsed_faces[base_primary_idx] = Face::parse((*rf.face.data).as_ref(), rf.face.index).ok();
    }
    let Some(base_face) = parsed_faces[base_primary_idx].as_ref() else {
        return String::new();
    };

    let eff_baseline = spec
        .alignment_baseline
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("auto"))
        .or(spec.dominant_baseline);
    let baseline_shift = alignment_baseline_shift(base_face, font_size, eff_baseline);
    let base_upem = f32::from(base_face.units_per_em().max(1));
    let base_new_line = f32::from(base_face.ascender()) - f32::from(base_face.descender())
        + f32::from(base_face.line_gap());
    let line_step = spec
        .line_height
        .filter(|&lh| lh.is_finite() && lh > 0.0)
        .unwrap_or_else(|| {
            (base_new_line * (font_size / base_upem))
                .ceil()
                .max(font_size)
        });

    let base_x = spec.x.unwrap_or(0.0) + spec.dx.unwrap_or(0.0);
    let base_y = spec.y.unwrap_or(0.0) + spec.dy.unwrap_or(0.0) + baseline_shift;
    if !base_x.is_finite() || !base_y.is_finite() {
        return String::new();
    }

    struct StyledGlyph {
        face_idx: usize,
        gid: GlyphId,
        kern: f32,
        advance: f32,
    }
    let mut lines: Vec<Vec<StyledGlyph>> = vec![Vec::new()];

    let fallback_runs = [TextPathRun {
        text: spec.text,
        bold: false,
        italic: false,
    }];
    let active_runs: &[TextPathRun<'_>] = if spec.runs.is_empty() {
        &fallback_runs
    } else {
        spec.runs
    };

    let mut prev_face_and_glyph: Option<(usize, GlyphId)> = None;
    for run in active_runs {
        if run.text.is_empty() {
            continue;
        }
        let weight = if run.bold { 700 } else { base_weight };
        let italic = run.italic || base_italic;
        let run_primary_idx = if weight == base_weight && italic == base_italic {
            base_primary_idx
        } else {
            select_primary_face_idx(&reg, family_spec, italic, weight)
        };

        for ch in run.text.chars() {
            if ch == '\r' {
                continue;
            }
            if ch == '\n' {
                lines.push(Vec::new());
                prev_face_and_glyph = None;
                continue;
            }
            if matches!(ch, '\0'..='\x1F' | '\x7F') {
                continue;
            }
            let Some((face_idx, gid)) =
                lookup_char_glyph(&reg, &mut parsed_faces, run_primary_idx, italic, weight, ch)
            else {
                continue;
            };
            let Some(face) = parsed_faces[face_idx].as_ref() else {
                continue;
            };
            let scale = font_size / f32::from(face.units_per_em().max(1));
            let kern = if let Some((p_face, p_gid)) = prev_face_and_glyph
                && p_face == face_idx
            {
                glyph_pair_kerning(face, p_gid, gid) * scale
            } else {
                0.0
            };
            let adv = face.glyph_hor_advance(gid).map(f32::from).unwrap_or(0.0) * scale;
            lines.last_mut().unwrap().push(StyledGlyph {
                face_idx,
                gid,
                kern,
                advance: adv,
            });
            prev_face_and_glyph = Some((face_idx, gid));
        }
    }

    let anchor = spec.text_anchor.map(str::trim).unwrap_or("start");
    let mut path_d = String::new();
    for (line_idx, line) in lines.iter().enumerate() {
        if line.is_empty() {
            continue;
        }
        let total_advance: f32 = line.iter().map(|g| g.kern + g.advance).sum();
        let start_x = if anchor.eq_ignore_ascii_case("middle") {
            base_x - 0.5 * total_advance
        } else if anchor.eq_ignore_ascii_case("end") {
            base_x - total_advance
        } else {
            base_x
        };
        let baseline_y = base_y + line_idx as f32 * line_step;
        let mut pen_x = start_x;
        for g in line {
            pen_x += g.kern;
            if let Some(face) = parsed_faces[g.face_idx].as_ref() {
                let scale = font_size / f32::from(face.units_per_em().max(1));
                let mut builder = SvgOutlineBuilder {
                    out: &mut path_d,
                    origin_x: pen_x,
                    baseline_y,
                    scale,
                    pending_sep: false,
                };
                let _ = face.outline_glyph(g.gid, &mut builder);
            }
            pen_x += g.advance;
        }
    }
    path_d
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
}
