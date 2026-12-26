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

use super::base::{ChartBase, LabelBoxes};
use super::canvas;
use super::codec::{self, ChartId, DefaultMeta, EssentialMask, ObjectSpec, ValueShape, scalars};
use super::color::*;
use super::common::*;
use super::component::*;
use super::error_codes::ErrorCode;
use super::theme::{get_default_theme_name, get_theme};
use super::util::*;
use crate::charts::measure_text_width_family;
use arc_swap::ArcSwap;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, OnceLock};

/// Latitude beyond which a Mercator map is cut off: the poles are
/// infinitely far away on it.
const MERCATOR_LIMIT: f64 = 85.0;
/// Corners of an outline closer to each other than this, in pixels, are
/// drawn as one: a map does not show more than its size allows.
const MIN_STEP: f32 = 0.4;
/// Width and height of the bar of a continuous scale.
const SCALE_BAR: (f32, f32) = (12.0, 110.0);
/// Number of pieces the bar of a continuous scale is drawn in.
const SCALE_PIECES: usize = 22;
/// Side of the swatch of a class of the scale.
const SWATCH: f32 = 14.0;
/// Gap between the scale and the map.
const SCALE_GAP: f32 = 12.0;
/// Default minimum radius in pixels for overlaid map points.
const DEFAULT_POINT_MIN_SIZE: f32 = 4.0;
/// Default maximum radius in pixels for overlaid map bubbles.
const DEFAULT_POINT_MAX_SIZE: f32 = 20.0;

// ── Public data model ──────────────────────────────────────────────────────────

/// A geographic point or bubble plotted at `(longitude, latitude)` on a [`MapChart`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MapPoint {
    /// Display name of the point (used for labels and hover tooltips).
    pub name: String,
    /// Geographic coordinates `(longitude, latitude)` in degrees.
    pub coord: (f64, f64),
    /// Optional numeric value mapped to bubble area between `point_min_size`
    /// and `point_max_size` (and to `point_colors` when 2+ colors are given).
    pub value: Option<f32>,
    /// Optional explicit fill color override for this point.
    pub color: Option<Color>,
    /// Optional category / group name; points sharing a category share a
    /// theme palette color and appear in the top legend.
    pub category: String,
}

impl MapPoint {
    /// Creates a valued point at `(lon, lat)`.
    pub fn new(name: impl Into<String>, lon: f64, lat: f64, value: f32) -> Self {
        Self {
            name: name.into(),
            coord: (lon, lat),
            value: Some(value),
            color: None,
            category: String::new(),
        }
    }
}

impl<S: Into<String>> From<(S, f64, f64, f32)> for MapPoint {
    fn from((name, lon, lat, value): (S, f64, f64, f32)) -> Self {
        Self::new(name, lon, lat, value)
    }
}

impl From<(f64, f64, f32)> for MapPoint {
    fn from((lon, lat, value): (f64, f64, f32)) -> Self {
        Self::new("", lon, lat, value)
    }
}

impl<S: Into<String>> From<(S, (f64, f64))> for MapPoint {
    fn from((name, coord): (S, (f64, f64))) -> Self {
        Self {
            name: name.into(),
            coord,
            value: None,
            color: None,
            category: String::new(),
        }
    }
}

/// One region of a map: its name, and its outline.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MapRegion {
    /// Name of the region; the values of the chart refer to it.
    pub name: String,
    /// The parts of the region (a mainland and its islands). Each part is a
    /// list of rings, the first one its outline and the others holes in it;
    /// a ring is a list of `(longitude, latitude)` corners in degrees.
    pub polygons: Vec<Vec<Vec<(f64, f64)>>>,
}

impl MapRegion {
    /// Reads the regions of a GeoJSON document: a `FeatureCollection`, or a
    /// single `Feature`, of `Polygon` and `MultiPolygon` geometries. The
    /// name of a region is its property `name_property` (usually `"name"`).
    pub fn from_geo_json(geo_json: &str, name_property: &str) -> canvas::Result<Vec<MapRegion>> {
        let value: serde_json::Value = serde_json::from_str(geo_json)?;
        Ok(regions_from_value(&value, name_property))
    }
}

/// How the longitudes and latitudes of a map are laid on the plane.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum MapProjection {
    /// Mercator: shapes are kept, areas grow towards the poles.
    #[default]
    Mercator,
    /// Longitude and latitude as they are, as x and y.
    Equirectangular,
}

/// The corners of one closed outline.
type Ring = Vec<(f64, f64)>;

/// A ring of GeoJSON coordinates: `[[lon, lat], …]`.
fn ring_from_value(value: &serde_json::Value) -> Ring {
    value
        .as_array()
        .map(|points| {
            points
                .iter()
                .filter_map(|point| {
                    let point = point.as_array()?;
                    let (lon, lat) = (point.first()?.as_f64()?, point.get(1)?.as_f64()?);
                    (lon.is_finite() && lat.is_finite()).then_some((lon, lat))
                })
                .collect()
        })
        .unwrap_or_default()
}

type GeoPolygonRings = Vec<Vec<(f64, f64)>>;

fn polygon_rings(rings: &[serde_json::Value]) -> GeoPolygonRings {
    rings.iter().map(ring_from_value).collect()
}

fn extract_feature_polygons(feature: &serde_json::Value) -> Option<Vec<GeoPolygonRings>> {
    let geometry = feature.get("geometry")?;
    let coordinates = geometry.get("coordinates")?.as_array()?;
    match geometry.get("type").and_then(|t| t.as_str())? {
        "Polygon" => Some(vec![polygon_rings(coordinates)]),
        "MultiPolygon" => Some(
            coordinates
                .iter()
                .map(|c| {
                    c.as_array()
                        .map_or_else(Vec::new, |rings| polygon_rings(rings))
                })
                .collect(),
        ),
        _ => None,
    }
}

fn stringify_geo_prop(val: &serde_json::Value) -> String {
    match val.as_str() {
        Some(text) => text.to_string(),
        None => val.to_string(),
    }
}

fn feature_slice(value: &serde_json::Value) -> &[serde_json::Value] {
    match value.get("features").and_then(|f| f.as_array()) {
        Some(features) => features.as_slice(),
        // A single feature is a map of one region.
        None => std::slice::from_ref(value),
    }
}

/// The regions of a GeoJSON document that is already parsed.
pub(crate) fn regions_from_value(value: &serde_json::Value, name_property: &str) -> Vec<MapRegion> {
    feature_slice(value)
        .iter()
        .filter_map(|feature| {
            let polygons = extract_feature_polygons(feature)?;
            let name = feature
                .get("properties")
                .and_then(|p| p.get(name_property))
                .or_else(|| feature.get("id"))
                .map(stringify_geo_prop)
                .unwrap_or_default();
            Some(MapRegion { name, polygons })
        })
        .collect()
}

struct ParsedGeoFeature {
    default_name: String,
    properties: Vec<(String, String)>,
    id: Option<String>,
    polygons: Vec<GeoPolygonRings>,
}

#[derive(Clone)]
struct RegisteredMap {
    features: Arc<[ParsedGeoFeature]>,
    hash: u64,
}

impl RegisteredMap {
    fn from_value(value: &serde_json::Value, hash: u64) -> Self {
        let features: Vec<ParsedGeoFeature> = feature_slice(value)
            .iter()
            .filter_map(|feature| {
                let polygons = extract_feature_polygons(feature)?;
                let properties: Vec<(String, String)> = feature
                    .get("properties")
                    .and_then(|p| p.as_object())
                    .map(|map| {
                        map.iter()
                            .map(|(k, v)| (k.clone(), stringify_geo_prop(v)))
                            .collect()
                    })
                    .unwrap_or_default();
                let id = feature.get("id").map(stringify_geo_prop);
                let default_name = properties
                    .iter()
                    .find(|(k, _)| k == "name")
                    .map(|(_, v)| v.clone())
                    .or_else(|| id.clone())
                    .unwrap_or_default();
                Some(ParsedGeoFeature {
                    default_name,
                    properties,
                    id,
                    polygons,
                })
            })
            .collect();
        Self {
            features: features.into(),
            hash,
        }
    }

    fn to_regions(&self, name_property: &str) -> Vec<MapRegion> {
        self.features
            .iter()
            .map(|f| {
                let name = if name_property == "name" {
                    f.default_name.clone()
                } else {
                    f.properties
                        .iter()
                        .find(|(k, _)| k == name_property)
                        .map(|(_, v)| v.clone())
                        .or_else(|| f.id.clone())
                        .unwrap_or_default()
                };
                MapRegion {
                    name,
                    polygons: f.polygons.clone(),
                }
            })
            .collect()
    }
}

type GeoJsonMap = HashMap<String, RegisteredMap>;

pub(crate) struct GeoSlot {
    maps: GeoJsonMap,
    digest: OnceLock<u64>,
}

impl std::fmt::Debug for GeoSlot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GeoSlot")
            .field("count", &self.maps.len())
            .finish()
    }
}

impl Clone for GeoSlot {
    fn clone(&self) -> Self {
        let digest = OnceLock::new();
        if let Some(&v) = self.digest.get() {
            let _ = digest.set(v);
        }
        Self {
            maps: self.maps.clone(),
            digest,
        }
    }
}

impl GeoSlot {
    fn new(maps: GeoJsonMap) -> Self {
        Self {
            maps,
            digest: OnceLock::new(),
        }
    }

    fn insert(&mut self, name: impl Into<String>, entry: RegisteredMap) {
        self.maps.insert(name.into(), entry);
        self.digest = OnceLock::new();
    }

    pub(crate) fn list_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.maps.keys().cloned().collect();
        names.sort_unstable();
        names
    }

    pub(crate) fn contains(&self, name: &str) -> bool {
        self.maps.contains_key(name)
    }

    pub(crate) fn resolve(&self, value: &serde_json::Value, name_property: &str) -> Vec<MapRegion> {
        if let Some(name) = value.as_str() {
            return self
                .maps
                .get(name)
                .map(|entry| entry.to_regions(name_property))
                .unwrap_or_default();
        }
        regions_from_value(value, name_property)
    }

    pub(crate) fn digest(&self) -> u64 {
        *self.digest.get_or_init(|| {
            let mut entries: Vec<(&str, u64)> = self
                .maps
                .iter()
                .map(|(k, v)| (k.as_str(), v.hash))
                .collect();
            entries.sort_unstable_by(|a, b| a.0.cmp(b.0));
            let mut w = super::fingerprint::DigestWriter::new();
            for (name, hash) in entries {
                w.write_str(name);
                w.write_u64(hash);
            }
            w.finish()
        })
    }
}

static BUILTIN_GEO_SLOT: LazyLock<Arc<GeoSlot>> =
    LazyLock::new(|| Arc::new(GeoSlot::new(HashMap::new())));

static GLOBAL_GEO_SLOT: LazyLock<ArcSwap<GeoSlot>> =
    LazyLock::new(|| ArcSwap::from_pointee((**BUILTIN_GEO_SLOT).clone()));
static GEO_JSON_GENERATION: AtomicU64 = AtomicU64::new(0);

pub(crate) fn builtin_geo_slot() -> &'static Arc<GeoSlot> {
    &BUILTIN_GEO_SLOT
}

pub(crate) fn snapshot_global_geo_slot() -> Arc<GeoSlot> {
    let _ = &*GLOBAL_GEO_SLOT;
    if global_geo_generation() == 0 {
        return Arc::clone(builtin_geo_slot());
    }
    GLOBAL_GEO_SLOT.load_full()
}

fn parse_geo_json_entry(name: &str, geo_json: &serde_json::Value) -> canvas::Result<RegisteredMap> {
    if name.trim().is_empty() {
        return Err(canvas::Error::Params {
            message: "map name must not be empty".to_string(),
        });
    }
    if !geo_json.is_object() {
        return Err(canvas::Error::Params {
            message: "geo_json must be a JSON object".to_string(),
        });
    }
    let mut w = super::fingerprint::DigestWriter::new();
    w.write_json(geo_json);
    Ok(RegisteredMap::from_value(geo_json, w.finish()))
}

pub(crate) fn insert_geo_cow(
    slot: &mut Arc<GeoSlot>,
    name: &str,
    geo_json: &serde_json::Value,
) -> canvas::Result<()> {
    let entry = parse_geo_json_entry(name, geo_json)?;
    Arc::make_mut(slot).insert(name, entry);
    Ok(())
}

/// Registers a named GeoJSON document so [`MapChart`] and [`crate::LinesChart`] can
/// reference it in JSON via `"geo_json": "<name>"`.
///
/// Useful in HTTP / MCP servers where preloaded maps (such as the files under
/// `asset/geo/china/`) are kept on the server rather than sent in every tool
/// call. Returns [`Error::Params`](crate::Error::Params) if `name` is empty or
/// `geo_json` is not a JSON object.
pub fn register_geo_json(name: &str, geo_json: serde_json::Value) -> canvas::Result<()> {
    let entry = parse_geo_json_entry(name, &geo_json)?;
    let name = name.to_string();
    GLOBAL_GEO_SLOT.rcu(|slot| {
        let mut next = (**slot).clone();
        next.insert(name.clone(), entry.clone());
        next
    });
    GEO_JSON_GENERATION.fetch_add(1, Ordering::Release);
    Ok(())
}

/// Lists the registered GeoJSON map names in alphabetical order.
pub fn list_geo_json() -> Vec<String> {
    if let Some(names) = super::env::try_with_active_geo(|slot| slot.list_names()) {
        return names;
    }
    GLOBAL_GEO_SLOT.load().list_names()
}

pub(crate) fn has_geo_json(name: &str) -> bool {
    if let Some(present) = super::env::try_with_active_geo(|slot| slot.contains(name)) {
        return present;
    }
    GLOBAL_GEO_SLOT.load().contains(name)
}

#[inline]
pub(crate) fn global_geo_generation() -> u64 {
    GEO_JSON_GENERATION.load(Ordering::Acquire)
}

pub(crate) fn global_geo_registry_digest() -> (u64, u64) {
    let _ = &*GLOBAL_GEO_SLOT;
    // Read generation before snapshot so a concurrent write never tags stale
    // data with a newer generation.
    let generation = global_geo_generation();
    let slot = GLOBAL_GEO_SLOT.load();
    (generation, slot.digest())
}

pub(crate) fn resolve_geo_json(value: &serde_json::Value, name_property: &str) -> Vec<MapRegion> {
    if let Some(regions) =
        super::env::try_with_active_geo(|slot| slot.resolve(value, name_property))
    {
        return regions;
    }
    GLOBAL_GEO_SLOT.load().resolve(value, name_property)
}

// ── MapChart ───────────────────────────────────────────────────────────────────

/// A map of regions colored by their values (a choropleth).
///
/// The regions come from the caller — usually as GeoJSON — and the chart
/// has no map data of its own. A region takes the color of its value on
/// the scale of the chart; one without a value is drawn in `empty_color`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MapChart {
    /// The shared chart options (size, series, title/legend, axes); exposed
    /// directly on the chart through `Deref`, e.g. `chart.title.text`.
    pub base: ChartBase,
    y_axis_configs: Vec<YAxisConfig>,

    // map-specific
    /// The regions of the map.
    pub regions: Vec<MapRegion>,
    /// The values: the name of a region, and its value.
    pub data: Vec<(String, f32)>,
    /// How longitudes and latitudes are laid on the plane.
    pub projection: MapProjection,
    /// Value at the start of the scale. With `min` and `max` both 0 the
    /// scale goes from the smallest to the largest value.
    pub min: f32,
    /// Value at the end of the scale.
    pub max: f32,
    /// Color of the smallest value. Default: a light tint of the first
    /// color of the theme.
    pub min_color: Color,
    /// Color of the largest value. Default: the first color of the theme.
    pub max_color: Color,
    /// The colors of the scale, from the smallest value to the largest.
    /// Two or more take the place of `min_color` and `max_color`.
    pub colors: Vec<Color>,
    /// Number of classes of the same width the values are sorted into, each
    /// in one color, instead of a continuous scale.
    pub steps: usize,
    /// The values where one class ends and the next begins; takes the place
    /// of `steps`.
    pub thresholds: Vec<f32>,
    /// Color of the regions without a value.
    pub empty_color: Color,
    /// Color of the borders of the regions. Default: the background color.
    pub border_color: Color,
    /// Width of the borders of the regions. Default: 1.0.
    pub border_width: f32,
    /// Writes the name of every region on it; a name that would run into
    /// another one is left out.
    pub label_show: bool,
    /// Shows the scale of the colors beside the map. Default: true.
    pub visual_map_show: Option<bool>,
    /// Geographic scatter / bubble points overlaid at `(longitude, latitude)`.
    pub points: Vec<MapPoint>,
    /// Radius in pixels for the smallest point value (or fixed radius when
    /// points carry no `value`). Default: `4.0`.
    pub point_min_size: f32,
    /// Radius in pixels for the largest point value. Default: `20.0`.
    pub point_max_size: f32,
    /// Uniform fill color for uncategorized points when `point_colors` is not
    /// set. Default: `None` (picked from the theme palette).
    pub point_color: Option<Color>,
    /// Gradient colors mapped across finite point `value`s (requires 2+ colors).
    pub point_colors: Vec<Color>,
    /// Draws a label beside each point, skipping labels that would collide.
    pub point_label_show: bool,
    /// Template for point labels supporting `{a}` (category), `{b}` (name),
    /// and `{c}` / `{t}` (value).
    pub point_label_formatter: Option<String>,
    theme_label_color: Option<Color>,
}

impl std::ops::Deref for MapChart {
    type Target = ChartBase;
    fn deref(&self) -> &ChartBase {
        &self.base
    }
}
impl std::ops::DerefMut for MapChart {
    fn deref_mut(&mut self) -> &mut ChartBase {
        &mut self.base
    }
}

fn is_valid_geo_coord(lon: f64, lat: f64) -> bool {
    lon.is_finite()
        && lat.is_finite()
        && (-180.0..=180.0).contains(&lon)
        && (-90.0..=90.0).contains(&lat)
}

fn format_unvalued_point_label(fmt: &str, category: &str, name: &str) -> String {
    if fmt == THOUSANDS_FORMAT_LABEL
        || fmt == VALUE_FORMAT_LABEL
        || fmt == PERCENTAGE_FORMAT_LABEL
        || fmt.parse::<usize>().is_ok()
        || fmt
            .strip_prefix("{:.")
            .and_then(|s| s.strip_suffix('}'))
            .is_some_and(|n| n.parse::<usize>().is_ok())
    {
        return String::new();
    }
    const MARK: char = '\0';
    let mut tmpl = fmt
        .replace(VALUE_FORMAT_LABEL, "\0")
        .replace(THOUSANDS_FORMAT_LABEL, "\0")
        .replace(PERCENTAGE_FORMAT_LABEL, "\0");
    loop {
        let next = tmpl
            .replace("(\0)", "\0")
            .replace("( \0 )", "\0")
            .replace("(\0 )", "\0")
            .replace("( \0)", "\0")
            .replace("[\0]", "\0")
            .replace("[ \0 ]", "\0")
            .replace("[\0 ]", "\0")
            .replace("[ \0]", "\0");
        if next == tmpl {
            break;
        }
        tmpl = next;
    }
    while let Some(pos) = tmpl.find(MARK) {
        let before = &tmpl[..pos];
        let after = &tmpl[pos + MARK.len_utf8()..];
        let seps = [
            ": ", ":", " = ", "=", " - ", " – ", " / ", "/", ", ", ",", " | ", "|", " ",
        ];
        let mut trim_before = 0;
        for sep in seps {
            if before.ends_with(sep) {
                trim_before = sep.len();
                break;
            }
        }
        let mut trim_after = 0;
        if trim_before == 0 || before[..before.len() - trim_before].trim().is_empty() {
            for sep in seps {
                if after.starts_with(sep) {
                    trim_after = sep.len();
                    break;
                }
            }
        }
        let mut next = String::with_capacity(tmpl.len());
        next.push_str(&before[..before.len() - trim_before]);
        next.push_str(&after[trim_after..]);
        tmpl = next;
    }
    tmpl.replace(SERIES_NAME_FORMAT_LABEL, category)
        .replace(CATEGORY_NAME_FORMAT_LABEL, name)
        .trim()
        .to_string()
}

fn point_in_rings(rings: &[Vec<Point>], x: f32, y: f32) -> bool {
    let mut inside = false;
    for ring in rings {
        let n = ring.len();
        if n < 3 {
            continue;
        }
        let mut prev = ring[n - 1];
        for &curr in ring {
            if (curr.y > y) != (prev.y > y) {
                let x_intersect = (prev.x - curr.x) * (y - curr.y) / (prev.y - curr.y) + curr.x;
                if x < x_intersect {
                    inside = !inside;
                }
            }
            prev = curr;
        }
    }
    inside
}

fn composite_over(bg: Color, fg: Color) -> Color {
    if fg.is_transparent() {
        return bg;
    }
    if fg.a == 255 || bg.is_transparent() {
        return fg.with_alpha(255);
    }
    mix_color(bg.with_alpha(255), fg.with_alpha(255), fg.a as f32 / 255.0)
}

/// The corners of a ring on the plot, and what it encloses.
struct Outline {
    points: Vec<Point>,
    /// Twice the signed area of the ring.
    area: f32,
    /// The point its area balances on.
    center: Point,
}

const GEO_COORD_TUPLE: &[ValueShape] = &[
    ValueShape::NumberRange(-180.0, 180.0),
    ValueShape::NumberRange(-90.0, 90.0),
];
const GEO_COORD_SHAPE: ValueShape = ValueShape::Tuple(GEO_COORD_TUPLE);
const MAP_DATUM_TUPLE: &[ValueShape] = &[ValueShape::String, ValueShape::Number];
const MAP_DATUM_SHAPE: ValueShape = ValueShape::Tuple(MAP_DATUM_TUPLE);

#[derive(Default)]
struct MapPointDecode {
    name: String,
    coord: Option<(f64, f64)>,
    value: Option<f32>,
    color: Option<Color>,
    category: String,
}

fn map_min_tint(first: Color, background: Color) -> Color {
    let tint = |a: u8, b: u8| (b as f32 + (a as f32 - b as f32) * 0.15).round() as u8;
    Color {
        r: tint(first.r, background.r),
        g: tint(first.g, background.g),
        b: tint(first.b, background.b),
        a: 255,
    }
}

codec::define_object_spec! {
    static MAP_POINT_SPEC: ObjectSpec<MapPointDecode> {
        doc_section: "points",
        finish: |t, obj, ctx| {
            if t.coord.is_none()
                && !ctx.is_full()
                && obj.get("coord").is_none_or(|v| v.is_null())
            {
                ctx.path.push(codec::PathPart::Key("coord"));
                let p = ctx.current_path();
                ctx.push_diag(crate::charts::diag::Diag::params(
                    ErrorCode::InvalidType,
                    p.clone(),
                    format!("field `{p}` must be [lon, lat] with lon in -180..=180 and lat in -90..=90"),
                ));
                ctx.path.pop();
            }
        },
        fields: [
            "name" => ValueShape::String, default = DefaultMeta::Str(""), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(s) = scalars::parse_string(v) { t.name = s; } },
            "coord" => GEO_COORD_SHAPE, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| {
                    if let Some(arr) = v.as_array()
                        && let (Some(lon), Some(lat)) = (arr.first().and_then(|x| x.as_f64()), arr.get(1).and_then(|x| x.as_f64()))
                        && is_valid_geo_coord(lon, lat)
                    {
                        t.coord = Some((lon, lat));
                    }
                },
            "value" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.value = scalars::parse_f32(v).filter(|n| n.is_finite()); },
            "color" => ValueShape::Color, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.color = scalars::parse_color(v); },
            "category" => ValueShape::String, default = DefaultMeta::Str(""), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(s) = scalars::parse_string(v) { t.category = s; } },
        ]
    }
}

codec::define_object_spec! {
    pub(crate) static SPEC: ObjectSpec<MapChart> {
        doc_section: "",
        finish: |t, obj, ctx| {
            t.theme_label_color = obj
                .get("series_label_font_color")
                .and_then(scalars::parse_color)
                .is_none()
                .then_some(t.series.label.font.color);
            let first = get_color(&t.series.colors, 0);
            let bg = t.background_color;
            if obj.get("max_color").and_then(scalars::parse_color).is_none() {
                t.max_color = first;
            }
            if obj.get("min_color").and_then(scalars::parse_color).is_none() {
                t.min_color = map_min_tint(first, bg);
            }
            if obj
                .get("border_color")
                .and_then(scalars::parse_color)
                .is_none()
            {
                t.border_color = bg;
            }
            if let Some(geo_json) = obj.get("geo_json") && !geo_json.is_null() {
                let name_property = obj
                    .get("name_property")
                    .and_then(|v| v.as_str())
                    .unwrap_or("name");
                t.regions = ctx.registry.resolve_geo_json_value(geo_json, name_property);
            }
        },
        fields: [
            "geo_json" => ValueShape::GeoJson, default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Map)
                => |_, _, _| {},
            "name_property" => ValueShape::String, default = DefaultMeta::Str("name"), essential = EssentialMask::NONE
                => |_, _, _| {},
            "data" => ValueShape::Items(&MAP_DATUM_SHAPE), default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Map)
                => |t, v, _| {
                    if let Some(arr) = v.as_array() {
                        t.data = arr
                            .iter()
                            .filter_map(|item| {
                                let pair = item.as_array()?;
                                let name = pair.first()?.as_str()?;
                                Some((name.to_string(), pair.get(1)?.as_f64()? as f32))
                            })
                            .collect();
                    }
                },
            "projection" => ValueShape::Enum(&["mercator", "equirectangular"]), default = DefaultMeta::Str("mercator"), essential = EssentialMask::NONE
                => |t, v, _| {
                    if let Some(s) = v.as_str() {
                        t.projection = if s.eq_ignore_ascii_case("equirectangular") {
                            MapProjection::Equirectangular
                        } else {
                            MapProjection::Mercator
                        };
                    }
                },
            "min" => ValueShape::Number, default = DefaultMeta::Int(0), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.min = n; } },
            "max" => ValueShape::Number, default = DefaultMeta::Int(0), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.max = n; } },
            "min_color" => ValueShape::Color, default = DefaultMeta::Theme, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.min_color = c; } },
            "max_color" => ValueShape::Color, default = DefaultMeta::Theme, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.max_color = c; } },
            "colors" => ValueShape::ColorArray, default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Map)
                => |t, v, _| { if let Some(cs) = scalars::parse_color_slice(v) { t.colors = cs; } },
            "steps" => ValueShape::Count, default = DefaultMeta::Int(0), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_usize(v) { t.steps = n; } },
            "thresholds" => ValueShape::NumberArray, default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Map)
                => |t, v, _| { if let Some(ts) = scalars::parse_f32_slice(v) { t.thresholds = ts; } },
            "empty_color" => ValueShape::Color, default = DefaultMeta::Theme, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.empty_color = c; } },
            "border_color" => ValueShape::Color, default = DefaultMeta::Theme, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.border_color = c; } },
            "border_width" => ValueShape::Number, default = DefaultMeta::Int(1), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(w) = scalars::parse_f32(v) { t.border_width = w; } },
            "label_show" => ValueShape::Bool, default = DefaultMeta::Bool(false), essential = EssentialMask::bit(ChartId::Map)
                => |t, v, _| { if let Some(b) = scalars::parse_bool(v) { t.label_show = b; } },
            "visual_map_show" => ValueShape::Bool, default = DefaultMeta::Bool(true), essential = EssentialMask::NONE
                => |t, v, _| { t.visual_map_show = scalars::parse_bool(v); },
            "points" => ValueShape::ArrayOf(&MAP_POINT_SPEC.meta), default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Map)
                => |t, v, ctx| {
                    if let Some(items) = codec::evaluate_array_of(&MAP_POINT_SPEC, MapPointDecode::default, v, ctx) {
                        t.points = items
                            .into_iter()
                            .filter_map(|p| Some(MapPoint {
                                name: p.name,
                                coord: p.coord?,
                                value: p.value,
                                color: p.color,
                                category: p.category,
                            }))
                            .collect();
                    }
                },
            "point_min_size" => ValueShape::Number, default = DefaultMeta::Int(4), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.point_min_size = n; } },
            "point_max_size" => ValueShape::Number, default = DefaultMeta::Int(20), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.point_max_size = n; } },
            "point_color" => ValueShape::Color, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.point_color = scalars::parse_color(v); },
            "point_colors" => ValueShape::ColorArray, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(cs) = scalars::parse_color_slice(v) { t.point_colors = cs; } },
            "point_label_show" => ValueShape::Bool, default = DefaultMeta::Bool(false), essential = EssentialMask::bit(ChartId::Map)
                => |t, v, _| { if let Some(b) = scalars::parse_bool(v) { t.point_label_show = b; } },
            "point_label_formatter" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.point_label_formatter = scalars::parse_string(v); },
        ]
    }
}

impl codec::CoreChartCodec for MapChart {
    const SPEC: &'static ObjectSpec<Self> = &SPEC;
    fn base_and_y_axis_mut(&mut self) -> (&mut ChartBase, &mut Vec<YAxisConfig>) {
        (&mut self.base, &mut self.y_axis_configs)
    }
    fn on_theme_init(&mut self, base: &codec::BaseDecodeTarget) {
        self.base.is_light = base.base.is_light;
        self.base.background_color = base.base.background_color;
        self.base.series.colors = base.base.series.colors.clone();
        self.fill_default();
    }
}

/// Counts regions and polygon ring vertices across `regions`, stopping early
/// once `cap` is exceeded so typed envelope checks stay bounded on large
/// GeoJSON or `MapRegion` geometries.
pub(crate) fn count_region_data_points(regions: &[MapRegion], cap: usize) -> usize {
    let mut count = 0usize;
    for region in regions {
        count = count.saturating_add(1);
        if count > cap {
            return count;
        }
        for polygon in &region.polygons {
            for ring in polygon {
                count = count.saturating_add(ring.len().max(1));
                if count > cap {
                    return count;
                }
            }
        }
    }
    count
}

impl super::adaptive::CoreChartHost for MapChart {
    fn render_canvas(&self) -> canvas::Result<canvas::Canvas> {
        self.canvas()
    }
    fn extra_data_points(&self, cap: usize) -> usize {
        let base_extra = self
            .data
            .len()
            .saturating_add(self.points.len())
            .saturating_add(self.colors.len())
            .saturating_add(self.thresholds.len())
            .saturating_add(self.point_colors.len());
        if base_extra > cap {
            return base_extra;
        }
        base_extra.saturating_add(count_region_data_points(
            &self.regions,
            cap.saturating_sub(base_extra),
        ))
    }
    fn before_dark_delta(&mut self, light: &super::theme::Theme) {
        if self.theme_label_color != Some(self.series.label.font.color)
            || self.series.label.font.color != light.series.label.font.color
        {
            self.theme_label_color = None;
        }
    }
    fn apply_extra_dark_delta(
        &mut self,
        light: &super::theme::Theme,
        dark: &std::sync::Arc<super::theme::Theme>,
    ) {
        let light_first = get_color(&light.series.colors, 0);
        let light_bg = light.background_color;
        let light_min = map_min_tint(light_first, light_bg);
        let light_empty: Color = if light.is_light {
            (235, 237, 240).into()
        } else {
            (60, 63, 70).into()
        };
        let dark_first = get_color(&dark.series.colors, 0);
        let dark_bg = dark.background_color;
        let dark_min = map_min_tint(dark_first, dark_bg);
        let dark_empty: Color = if dark.is_light {
            (235, 237, 240).into()
        } else {
            (60, 63, 70).into()
        };
        if self.max_color == light_first {
            self.max_color = dark_first;
        }
        if self.min_color == light_min {
            self.min_color = dark_min;
        }
        if self.empty_color == light_empty {
            self.empty_color = dark_empty;
        }
        if self.border_color == light_bg {
            self.border_color = dark_bg;
        }
        if self.theme_label_color == Some(light.series.label.font.color) {
            self.theme_label_color = Some(dark.series.label.font.color);
        }
    }
}

impl MapChart {
    fn fill_default(&mut self) {
        let first = get_color(&self.series.colors, 0);
        let background = self.background_color;
        self.max_color = first;
        self.min_color = map_min_tint(first, background);
        self.empty_color = if self.is_light {
            (235, 237, 240).into()
        } else {
            (60, 63, 70).into()
        };
        self.border_color = background;
        self.border_width = 1.0;
        self.point_min_size = DEFAULT_POINT_MIN_SIZE;
        self.point_max_size = DEFAULT_POINT_MAX_SIZE;
    }

    /// Creates a map chart with the default theme.
    pub fn new(regions: Vec<MapRegion>, data: Vec<(String, f32)>) -> MapChart {
        MapChart::new_with_theme(regions, data, &get_default_theme_name())
    }

    /// Creates a map chart with a custom theme.
    pub fn new_with_theme(
        regions: Vec<MapRegion>,
        data: Vec<(String, f32)>,
        theme: &str,
    ) -> MapChart {
        let mut c = MapChart {
            regions,
            data,
            ..Default::default()
        };
        c.base.fill_theme(get_theme(theme), &mut c.y_axis_configs);
        c.fill_default();
        c.theme_label_color = Some(c.series.label.font.color);
        c
    }

    /// Creates a map chart from a JSON string. The regions are the GeoJSON
    /// document under `geo_json`.
    pub fn from_json(json: &str) -> canvas::Result<MapChart> {
        let value: serde_json::Value = serde_json::from_str(json)?;
        Self::from_value_checked(&value, false)
    }
    #[allow(dead_code)]
    pub(crate) fn from_value(value: &serde_json::Value) -> canvas::Result<MapChart> {
        Self::from_value_checked(value, false)
    }
    pub(crate) fn from_value_checked(
        value: &serde_json::Value,
        _prevalidated: bool,
    ) -> canvas::Result<MapChart> {
        codec::decode_core(value, &[&codec::shared::ENVELOPE_META])
    }

    /// A longitude and a latitude on the plane, y growing downwards.
    fn project(&self, (lon, lat): (f64, f64)) -> (f64, f64) {
        match self.projection {
            MapProjection::Equirectangular => (lon, -lat),
            MapProjection::Mercator => {
                let lat = lat.clamp(-MERCATOR_LIMIT, MERCATOR_LIMIT).to_radians();
                let y = (std::f64::consts::FRAC_PI_4 + lat / 2.0).tan().ln();
                (lon, -y.to_degrees())
            }
        }
    }

    /// The ends of the scale: as set, or the smallest and the largest value.
    fn range(&self) -> (f32, f32) {
        if self.max > self.min {
            return (self.min, self.max);
        }
        let values = self.data.iter().map(|d| d.1).filter(|v| v.is_finite());
        let (min, max) = values.fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
        if min > max { (0.0, 1.0) } else { (min, max) }
    }

    /// The colors the scale goes through.
    fn scale_colors(&self) -> Vec<Color> {
        if self.colors.len() >= 2 {
            self.colors.clone()
        } else {
            vec![self.min_color, self.max_color]
        }
    }

    /// The limits between the classes of the scale, when it has classes.
    fn class_limits(&self, (min, max): (f32, f32)) -> Vec<f32> {
        let mut limits: Vec<f32> = self
            .thresholds
            .iter()
            .copied()
            .filter(|t| t.is_finite())
            .collect();
        if !limits.is_empty() {
            limits.sort_by(f32::total_cmp);
            limits.dedup();
            return limits;
        }
        if self.steps < 2 {
            return vec![];
        }
        (1..self.steps)
            .map(|i| min + (max - min) * i as f32 / self.steps as f32)
            .collect()
    }

    /// Draws the scale of the colors at the bottom left of `c`, and returns
    /// the width it takes.
    fn render_visual_map(&self, c: &mut canvas::Canvas, range: (f32, f32)) -> f32 {
        let font_size = self.series.label.font.size;
        let colors = self.scale_colors();
        let limits = self.class_limits(range);
        let label = |c: &mut canvas::Canvas, text: String, x: f32, y: f32| -> f32 {
            let width = measure_text_width_family(&self.font_family, font_size, &text)
                .map(|b| b.width())
                .unwrap_or_default();
            c.text_unmeasured(Text {
                text,
                font_family: Some(self.font_family.clone()),
                font_color: Some(self.series.label.font.color),
                font_size: Some(font_size),
                x: Some(x),
                y: Some(y),
                dominant_baseline: Some("central".to_string()),
                ..Default::default()
            });
            width
        };
        let bottom = c.height();
        if limits.is_empty() {
            // A bar from the color of the smallest value, at the bottom, to
            // that of the largest, at the top.
            let (width, height) = SCALE_BAR;
            let piece = height / SCALE_PIECES as f32;
            for i in 0..SCALE_PIECES {
                let position = (i as f32 + 0.5) / SCALE_PIECES as f32;
                c.rect(Rect {
                    fill: Some(gradient_color(&colors, position).into()),
                    left: 0.0,
                    top: bottom - piece * (i + 1) as f32,
                    width,
                    // A hair more, so no line shows between two pieces.
                    height: piece + 0.5,
                    ..Default::default()
                });
            }
            let x = width + 4.0;
            let high = label(
                c,
                format_float(range.1),
                x,
                bottom - height + font_size / 2.0,
            );
            let low = label(c, format_float(range.0), x, bottom - font_size / 2.0);
            return x + high.max(low);
        }
        // A swatch for every class, the highest one on top.
        let classes = limits.len() + 1;
        let row = SWATCH + 4.0;
        let mut widest = 0.0_f32;
        for class in 0..classes {
            let position = class as f32 / (classes - 1) as f32;
            let top = bottom - row * (class + 1) as f32 + 4.0;
            c.rect(Rect {
                fill: Some(gradient_color(&colors, position).into()),
                left: 0.0,
                top,
                width: SWATCH,
                height: SWATCH,
                rx: Some(2.0),
                ry: Some(2.0),
                ..Default::default()
            });
            let text = if class == 0 {
                format!("< {}", format_float(limits[0]))
            } else if class == classes - 1 {
                format!("≥ {}", format_float(limits[class - 1]))
            } else {
                format!(
                    "{} – {}",
                    format_float(limits[class - 1]),
                    format_float(limits[class])
                )
            };
            widest = widest.max(label(c, text, SWATCH + 6.0, top + SWATCH / 2.0));
        }
        SWATCH + 6.0 + widest
    }

    fn label_color_for_box(
        &self,
        regions: &[(Vec<Vec<Point>>, Color)],
        lx: f32,
        ly: f32,
        width: f32,
        height: f32,
    ) -> (Color, bool) {
        let preferred = self.series.label.font.color;
        if !self.theme_label_color.is_some_and(|c| c == preferred) {
            return (preferred, true);
        }
        let bg_at = |sx: f32, sy: f32| {
            regions
                .iter()
                .rev()
                .find(|(rings, _)| point_in_rings(rings, sx, sy))
                .map_or(self.background_color, |(_, fill)| {
                    composite_over(self.background_color, *fill)
                })
        };
        let mut bgs = [Color::default(); 14];
        let xs = [0.05, 0.20, 0.35, 0.50, 0.65, 0.80, 0.95];
        let ys = [ly + height * 0.30, ly + height * 0.70];
        let mut k = 0;
        for &sy in &ys {
            for &xf in &xs {
                bgs[k] = bg_at(lx + width * xf, sy);
                k += 1;
            }
        }
        let center_bg = bg_at(lx + width * 0.5, ly + height * 0.5);
        let center_color = ensure_readable_text(center_bg, preferred);
        let all_ok = |col: Color| {
            bgs.iter().all(|bg| {
                bg.is_transparent()
                    || contrast_ratio(bg.with_alpha(255), col.with_alpha(255)) >= 3.5
            })
        };
        if all_ok(center_color) {
            return (center_color, true);
        }
        for alt in [Color::white(), Color::from((31, 35, 40))] {
            if all_ok(alt) {
                return (alt, true);
            }
        }
        (center_color, false)
    }

    /// Renders geographic scatter/bubble markers and optional non-overlapping labels.
    #[allow(clippy::too_many_arguments)]
    fn render_points(
        &self,
        content: &mut canvas::Canvas,
        points: &[&MapPoint],
        positions: &[Point],
        categories: &[&str],
        has_values: bool,
        rendered_regions: &[(Vec<Vec<Point>>, Color)],
        boxes: &mut LabelBoxes,
    ) {
        if points.is_empty() {
            return;
        }
        let mut min_r = if self.point_min_size > 0.0 && self.point_min_size.is_finite() {
            self.point_min_size
        } else {
            DEFAULT_POINT_MIN_SIZE
        };
        let mut max_r = if self.point_max_size > 0.0 && self.point_max_size.is_finite() {
            self.point_max_size
        } else {
            DEFAULT_POINT_MAX_SIZE
        };
        if max_r < min_r {
            std::mem::swap(&mut min_r, &mut max_r);
        }
        let (val_min, val_max) = points
            .iter()
            .filter_map(|p| p.value.filter(|v| v.is_finite()))
            .fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
        let any_val = val_min <= val_max;

        let radii: Vec<f32> = points
            .iter()
            .map(|p| match p.value.filter(|v| v.is_finite()) {
                Some(v) if any_val && val_max > val_min => {
                    let ratio = ((v - val_min) / (val_max - val_min)).clamp(0.0, 1.0);
                    min_r + (max_r - min_r) * ratio.sqrt()
                }
                Some(_) => (min_r + max_r) * 0.5,
                None => min_r,
            })
            .collect();

        // Draw larger bubbles first so smaller nearby points remain visible on top.
        let mut order: Vec<usize> = (0..points.len()).collect();
        order.sort_by(|&a, &b| radii[b].total_cmp(&radii[a]));

        let fill_alpha = self.fill_alpha(204);
        let default_color = get_color(&self.series.colors, if has_values { 3 } else { 0 });

        for (step, &idx) in order.iter().enumerate() {
            let point = points[idx];
            let pos = positions[idx];
            let r = radii[idx];
            let base_color = if let Some(col) = point.color {
                col
            } else if self.point_colors.len() >= 2 {
                if let Some(v) = point.value.filter(|v| v.is_finite()) {
                    let t = if val_max > val_min {
                        ((v - val_min) / (val_max - val_min)).clamp(0.0, 1.0)
                    } else {
                        0.5
                    };
                    gradient_color(&self.point_colors, t)
                } else {
                    self.point_color.unwrap_or(self.point_colors[0])
                }
            } else if !point.category.is_empty() {
                let cat_idx = categories
                    .iter()
                    .position(|c| *c == point.category)
                    .unwrap_or(0);
                get_color(&self.series.colors, cat_idx)
            } else {
                self.point_color.unwrap_or(default_color)
            };
            let fill_color = if base_color.a == 255 || self.series.fill_opacity.is_some() {
                base_color.with_alpha(fill_alpha)
            } else {
                base_color
            };

            let mut dataset = Vec::new();
            if !point.name.is_empty() {
                dataset.push(("name".to_string(), point.name.clone()));
            }
            if let Some(v) = point.value.filter(|v| v.is_finite()) {
                dataset.push(("value".to_string(), format_float(v)));
            }
            if !point.category.is_empty() {
                dataset.push(("category".to_string(), point.category.clone()));
            }

            let tip_text = match (
                !point.name.is_empty(),
                point.value.filter(|v| v.is_finite()),
            ) {
                (true, Some(v)) => Some(format!("{}: {}", point.name, format_float(v))),
                (true, None) => Some(point.name.clone()),
                (false, Some(v)) => Some(format_float(v)),
                (false, None) => None,
            };
            let tooltip_text = tip_text.filter(|_| self.tooltip.show);
            let point_class = match (self.animation.is_some(), tooltip_text.is_some()) {
                (true, true) => Some("map-anim ct-trigger".to_string()),
                (true, false) => Some("map-anim".to_string()),
                (false, true) => Some("ct-trigger".to_string()),
                (false, false) => None,
            };

            content.circle(Circle {
                stroke_color: Some(self.background_color),
                fill: Some(fill_color),
                stroke_width: 1.5,
                cx: pos.x,
                cy: pos.y,
                r,
                class: point_class,
                style: self.animation.as_ref().map(|a| a.delay_style(step)),
                title: tooltip_text.clone(),
                dataset,
                ..Default::default()
            });

            if let Some(text) = tooltip_text {
                content.text_unmeasured(Text {
                    text,
                    class: Some("ct-tip".to_string()),
                    font_weight: self.tooltip.font.weight.clone(),
                    font_family: Some(self.font_family.clone()),
                    font_color: Some(self.tooltip_font_color(self.series.label.font.color)),
                    font_size: Some(self.tooltip_font_size(self.series.label.font.size)),
                    x: Some(pos.x),
                    y: Some(pos.y - r - 6.0),
                    text_anchor: Some("middle".to_string()),
                    dominant_baseline: Some("central".to_string()),
                    ..Default::default()
                });
            }
        }

        if !self.point_label_show {
            return;
        }
        let font_size = self.series.label.font.size;
        let cw = content.width();
        let ch = content.height();
        let hits_circle = |lx: f32, ly: f32, w: f32, h: f32| -> bool {
            positions.iter().zip(radii.iter()).any(|(cp, &cr)| {
                let cx = cp.x.clamp(lx, lx + w);
                let cy = cp.y.clamp(ly, ly + h);
                let dx = cp.x - cx;
                let dy = cp.y - cy;
                let pad_r = cr + 2.0;
                dx * dx + dy * dy < pad_r * pad_r
            })
        };
        for (step, &idx) in order.iter().enumerate() {
            let point = points[idx];
            let finite_value = point.value.filter(|v| v.is_finite());
            let label = if let Some(fmt) = self
                .point_label_formatter
                .as_deref()
                .filter(|s| !s.is_empty())
            {
                if let Some(v) = finite_value {
                    format_series_label(fmt, v, &point.category, &point.name)
                } else {
                    format_unvalued_point_label(fmt, &point.category, &point.name)
                }
            } else if !point.name.is_empty() {
                point.name.clone()
            } else if let Some(v) = finite_value {
                format_float(v)
            } else {
                continue;
            };
            if label.is_empty() {
                continue;
            }
            let width = measure_text_width_family(&self.font_family, font_size, &label)
                .map(|b| b.width())
                .unwrap_or_default();
            let pos = positions[idx];
            let r = radii[idx];
            let gap = r + 4.0;
            let candidates = [
                // Right
                (
                    pos.x + gap,
                    pos.y - font_size / 2.0,
                    "start",
                    pos.x + gap,
                    pos.y,
                ),
                // Above
                (
                    pos.x - width / 2.0,
                    pos.y - r - font_size - 3.0,
                    "middle",
                    pos.x,
                    pos.y - r - 3.0 - font_size / 2.0,
                ),
                // Below
                (
                    pos.x - width / 2.0,
                    pos.y + r + 3.0,
                    "middle",
                    pos.x,
                    pos.y + r + 3.0 + font_size / 2.0,
                ),
                // Left
                (
                    pos.x - gap - width,
                    pos.y - font_size / 2.0,
                    "end",
                    pos.x - gap,
                    pos.y,
                ),
            ];
            let mut chosen: Option<(f32, f32, &str, f32, f32, Color, bool)> = None;
            for (lx, ly, anchor, tx, ty) in candidates {
                if lx < 0.0 || ly < 0.0 || lx + width > cw || ly + font_size > ch {
                    continue;
                }
                if hits_circle(lx, ly, width, font_size) {
                    continue;
                }
                if !boxes.fits(lx, ly, width, font_size) {
                    continue;
                }
                let (color, uniform) =
                    self.label_color_for_box(rendered_regions, lx, ly, width, font_size);
                if content.retain_transparent || uniform {
                    chosen = Some((lx, ly, anchor, tx, ty, color, uniform));
                    break;
                }
                if chosen.is_none() {
                    chosen = Some((lx, ly, anchor, tx, ty, color, uniform));
                }
            }
            if let Some((lx, ly, anchor, tx, ty, color, uniform)) = chosen {
                boxes.try_place(lx, ly, width, font_size);
                let make_text = |text: String, x: f32, y: f32, font_color: Color| Text {
                    text,
                    font_family: Some(self.font_family.clone()),
                    font_color: Some(font_color),
                    font_size: Some(font_size),
                    font_weight: self.series.label.font.weight.clone(),
                    x: Some(x),
                    y: Some(y),
                    text_anchor: Some(anchor.to_string()),
                    dominant_baseline: Some("central".to_string()),
                    class: self.animation.as_ref().map(|_| "map-anim".to_string()),
                    style: self.animation.as_ref().map(|a| a.delay_style(step)),
                    ..Default::default()
                };
                if content.retain_transparent {
                    let halo_color = if uniform {
                        Color::transparent()
                    } else if color.is_light() {
                        Color::black().with_alpha(200)
                    } else {
                        Color::white().with_alpha(220)
                    };
                    content.text_unmeasured(make_text(
                        label.clone(),
                        tx + 0.75,
                        ty + 0.75,
                        halo_color,
                    ));
                }
                content.text_unmeasured(make_text(label, tx, ty, color));
            }
        }
    }

    /// Renders the chart to an SVG string.
    pub fn svg(&self) -> canvas::Result<String> {
        super::adaptive::render_adaptive_svg(self)
    }
    /// Lays the chart out on a canvas, whose components [`svg`](Self::svg)
    /// serialises: a renderer other than SVG draws them from here.
    pub fn canvas(&self) -> canvas::Result<canvas::Canvas> {
        let mut c = self.new_canvas();
        let mut axis_top = self.render_header(&mut c);

        let valid_points: Vec<&MapPoint> = self
            .points
            .iter()
            .filter(|p| is_valid_geo_coord(p.coord.0, p.coord.1))
            .collect();
        let mut categories: Vec<&str> = Vec::new();
        for point in &valid_points {
            if !point.category.is_empty() && !categories.contains(&point.category.as_str()) {
                categories.push(point.category.as_str());
            }
        }
        if !categories.is_empty() && self.legend.show.unwrap_or(true) {
            let entries: Vec<(&str, Color)> = categories
                .iter()
                .enumerate()
                .map(|(i, name)| (*name, get_color(&self.series.colors, i)))
                .collect();
            axis_top += self.render_legend_entries(
                c.child(Box {
                    top: axis_top,
                    ..Default::default()
                }),
                &entries,
            );
        }

        let mut content = c.child(Box {
            top: axis_top,
            ..Default::default()
        });
        if content.width() <= 0.0 || content.height() <= 0.0 {
            return Ok(c);
        }

        // The regions and points on the plane, and the box around all of them.
        let projected: Vec<Vec<Vec<Ring>>> = self
            .regions
            .iter()
            .map(|region| {
                region
                    .polygons
                    .iter()
                    .map(|rings| {
                        rings
                            .iter()
                            .map(|ring| ring.iter().map(|p| self.project(*p)).collect())
                            .collect()
                    })
                    .collect()
            })
            .collect();
        let projected_points: Vec<(f64, f64)> =
            valid_points.iter().map(|p| self.project(p.coord)).collect();
        let (mut left, mut top, mut right, mut bottom) = (
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        );
        let has_region_coords = projected
            .iter()
            .flatten()
            .flatten()
            .flatten()
            .next()
            .is_some();
        if has_region_coords {
            for (x, y) in projected.iter().flatten().flatten().flatten() {
                left = left.min(*x);
                right = right.max(*x);
                top = top.min(*y);
                bottom = bottom.max(*y);
            }
        } else {
            for (x, y) in projected_points.iter() {
                left = left.min(*x);
                right = right.max(*x);
                top = top.min(*y);
                bottom = bottom.max(*y);
            }
        }
        if left > right {
            // No region and no point, no map.
            self.render_empty_text(content);
            return Ok(c);
        }
        if !has_region_coords {
            let pad_x = (right - left).max(1.0) * 0.08;
            let pad_y = (bottom - top).max(1.0) * 0.08;
            left -= pad_x;
            right += pad_x;
            top -= pad_y;
            bottom += pad_y;
        }

        // The scale, left of the map.
        let range = self.range();
        let has_values = self.data.iter().any(|d| d.1.is_finite());
        let scale_width = if self.visual_map_show.unwrap_or(true) && has_values {
            self.render_visual_map(&mut content, range) + SCALE_GAP
        } else {
            0.0
        };

        // As large as fits, in the middle of what is left of the plot.
        let (plot_width, plot_height) = (content.width() - scale_width, content.height());
        if plot_width <= 0.0 {
            return Ok(c);
        }
        let (map_width, map_height) = ((right - left).max(1e-9), (bottom - top).max(1e-9));
        let scale = (plot_width as f64 / map_width).min(plot_height as f64 / map_height);
        let offset_x = scale_width as f64 + (plot_width as f64 - map_width * scale) / 2.0;
        let offset_y = (plot_height as f64 - map_height * scale) / 2.0;
        let place = |(x, y): (f64, f64)| -> Point {
            Point {
                x: (offset_x + (x - left) * scale) as f32,
                y: (offset_y + (y - top) * scale) as f32,
            }
        };

        let colors = self.scale_colors();
        let mut labels: Vec<(usize, Point, &str, Color)> = vec![];
        let track_regions = self.point_label_show && !valid_points.is_empty();
        let mut rendered_regions: Vec<(Vec<Vec<Point>>, Color)> = Vec::new();
        let mut region_step = 0usize;
        for (region, polygons) in self.regions.iter().zip(projected.iter()) {
            // The outlines of the region on the plot, without the corners
            // that are too close to the one before to show.
            let mut outlines: Vec<Outline> = vec![];
            for ring in polygons.iter().flatten() {
                let mut points: Vec<Point> = Vec::with_capacity(ring.len());
                for point in ring.iter().map(|p| place(*p)) {
                    let far = points.last().is_none_or(|last| {
                        (point.x - last.x).abs() >= MIN_STEP || (point.y - last.y).abs() >= MIN_STEP
                    });
                    if far {
                        points.push(point);
                    }
                }
                // A closed ring ends where it starts: once is enough.
                if points.len() > 1
                    && let (Some(first), Some(last)) = (points.first(), points.last())
                    && (first.x - last.x).abs() < MIN_STEP
                    && (first.y - last.y).abs() < MIN_STEP
                {
                    points.pop();
                }
                if points.len() < 3 {
                    continue;
                }
                let (mut area, mut cx, mut cy) = (0.0_f32, 0.0_f32, 0.0_f32);
                for (i, a) in points.iter().enumerate() {
                    let b = points[(i + 1) % points.len()];
                    let cross = a.x * b.y - b.x * a.y;
                    area += cross;
                    cx += (a.x + b.x) * cross;
                    cy += (a.y + b.y) * cross;
                }
                let center = if area.abs() > f32::EPSILON {
                    Point {
                        x: cx / (3.0 * area),
                        y: cy / (3.0 * area),
                    }
                } else {
                    points[0]
                };
                outlines.push(Outline {
                    points,
                    area,
                    center,
                });
            }
            if outlines.is_empty() {
                continue;
            }
            let value = self
                .data
                .iter()
                .find(|d| d.0 == region.name)
                .map(|d| d.1)
                .filter(|v| v.is_finite());
            let fill = match value {
                Some(value) => gradient_color(
                    &colors,
                    scale_position(value, range, self.steps, &self.thresholds),
                ),
                None => self.empty_color,
            };
            let text = match value {
                Some(value) => format!("{}: {}", region.name, format_float(value)),
                None => region.name.clone(),
            };
            let tooltip_text = (self.tooltip.show && !text.is_empty()).then_some(text);
            // The name stands on the largest part of the region.
            let center = outlines
                .iter()
                .max_by(|a, b| a.area.abs().total_cmp(&b.area.abs()))
                .map(|outline| outline.center)
                .unwrap_or_default();
            let mut dataset = vec![("name".to_string(), region.name.clone())];
            if let Some(value) = value {
                dataset.push(("value".to_string(), format_float(value)));
            }
            let rings: Vec<Vec<Point>> = outlines.into_iter().map(|o| o.points).collect();
            if track_regions {
                rendered_regions.push((rings.clone(), fill));
            }
            let shape_class = match (self.animation.is_some(), tooltip_text.is_some()) {
                (true, true) => Some("map-anim ct-trigger".to_string()),
                (true, false) => Some("map-anim".to_string()),
                (false, true) => Some("ct-trigger".to_string()),
                (false, false) => None,
            };
            let shape_style = self.animation.as_ref().map(|a| a.delay_style(region_step));
            content.shape(Shape {
                color: Some(self.border_color),
                stroke_width: self.border_width.max(0.0),
                fill: Some(fill),
                rings,
                class: shape_class,
                style: shape_style,
                title: tooltip_text.clone(),
                dataset,
            });
            if let Some(text) = tooltip_text {
                content.text_unmeasured(Text {
                    text,
                    class: Some("ct-tip".to_string()),
                    font_weight: self.tooltip.font.weight.clone(),
                    font_family: Some(self.font_family.clone()),
                    font_color: Some(self.tooltip_font_color(self.series.label.font.color)),
                    font_size: Some(self.tooltip_font_size(self.series.label.font.size)),
                    x: Some(center.x),
                    y: Some(center.y),
                    text_anchor: Some("middle".to_string()),
                    dominant_baseline: Some("central".to_string()),
                    ..Default::default()
                });
            }
            if self.label_show && !region.name.is_empty() {
                // Dark on a light region, light on a dark one.
                let color = if fill.is_light() {
                    Color::black().with_alpha(200)
                } else {
                    Color::white()
                };
                labels.push((region_step, center, &region.name, color));
            }
            region_step += 1;
        }

        // The names, over every region.
        let font_size = self.series.label.font.size;
        let mut boxes = LabelBoxes::new(true);
        for (region_step, center, name, color) in labels {
            let width = measure_text_width_family(&self.font_family, font_size, name)
                .map(|b| b.width())
                .unwrap_or_default();
            if !boxes.try_place(
                center.x - width / 2.0,
                center.y - font_size / 2.0,
                width,
                font_size,
            ) {
                continue;
            }
            content.text_unmeasured(Text {
                text: name.to_string(),
                font_family: Some(self.font_family.clone()),
                font_color: Some(color),
                font_size: Some(font_size),
                font_weight: self.series.label.font.weight.clone(),
                x: Some(center.x),
                y: Some(center.y),
                text_anchor: Some("middle".to_string()),
                dominant_baseline: Some("central".to_string()),
                class: self.animation.as_ref().map(|_| "map-anim".to_string()),
                style: self.animation.as_ref().map(|a| a.delay_style(region_step)),
                ..Default::default()
            });
        }

        if !valid_points.is_empty() {
            let mut visible_points = Vec::with_capacity(valid_points.len());
            let mut visible_positions = Vec::with_capacity(valid_points.len());
            let (cw, ch) = (content.width(), content.height());
            for (&point, &projected_pt) in valid_points.iter().zip(projected_points.iter()) {
                let pos = place(projected_pt);
                if has_region_coords
                    && (pos.x < scale_width - 1.0
                        || pos.x > cw + 1.0
                        || pos.y < -1.0
                        || pos.y > ch + 1.0)
                {
                    continue;
                }
                visible_points.push(point);
                visible_positions.push(pos);
            }
            if !visible_points.is_empty() {
                self.render_points(
                    &mut content,
                    &visible_points,
                    &visible_positions,
                    &categories,
                    has_values,
                    &rendered_regions,
                    &mut boxes,
                );
            }
        }

        let mut css = String::new();
        if let Some(ref anim) = self.animation {
            css.push_str(&format!(
                "@keyframes map-in{{from{{opacity:0}}to{{opacity:1}}}} \
                 .map-anim{{animation:map-in {}ms {} both}} {REDUCED_MOTION_STYLE}",
                anim.duration,
                anim.safe_easing(),
            ));
        }
        if self.tooltip.show {
            if !css.is_empty() {
                css.push(' ');
            }
            css.push_str(TOOLTIP_STYLE);
        }
        if css.is_empty() {
            Ok(c)
        } else {
            Ok(c.with_style(&css))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{MapChart, MapProjection, MapRegion};
    use pretty_assertions::assert_eq;

    const GEO_JSON: &str = r#"{
        "type": "FeatureCollection",
        "features": [
            {"type": "Feature", "properties": {"name": "Square", "code": 7},
             "geometry": {"type": "Polygon", "coordinates": [
                [[0, 0], [10, 0], [10, 10], [0, 10], [0, 0]],
                [[4, 4], [6, 4], [6, 6], [4, 6], [4, 4]]
             ]}},
            {"type": "Feature", "id": "isles", "properties": {},
             "geometry": {"type": "MultiPolygon", "coordinates": [
                [[[12, 0], [14, 0], [14, 2], [12, 0]]],
                [[[12, 5], [15, 5], [15, 9], [12, 5]]]
             ]}},
            {"type": "Feature", "properties": {"name": "Road"},
             "geometry": {"type": "LineString", "coordinates": [[0, 0], [1, 1]]}}
        ]
    }"#;

    #[test]
    fn regions_from_geo_json() {
        let regions = MapRegion::from_geo_json(GEO_JSON, "name").unwrap();
        // The areas, with their holes and islands; a line is no region.
        assert_eq!(2, regions.len());
        assert_eq!("Square", regions[0].name);
        assert_eq!(1, regions[0].polygons.len());
        assert_eq!(2, regions[0].polygons[0].len());
        assert_eq!((10.0, 10.0), regions[0].polygons[0][0][2]);
        // Without the property the id is the name.
        assert_eq!("isles", regions[1].name);
        assert_eq!(2, regions[1].polygons.len());
        // Another property, also one that is a number.
        let regions = MapRegion::from_geo_json(GEO_JSON, "code").unwrap();
        assert_eq!("7", regions[0].name);

        // A single feature is a map of one region.
        let single = r#"{"type": "Feature", "properties": {"name": "One"},
            "geometry": {"type": "Polygon", "coordinates": [[[0, 0], [1, 0], [1, 1]]]}}"#;
        assert_eq!(
            "One",
            MapRegion::from_geo_json(single, "name").unwrap()[0].name
        );
        assert!(MapRegion::from_geo_json("{}", "name").unwrap().is_empty());
        assert!(MapRegion::from_geo_json("not json", "name").is_err());
    }

    #[test]
    fn projections() {
        let mut chart = MapChart::new(vec![], vec![]);
        assert_eq!(MapProjection::Mercator, chart.projection);
        // The equator is where it is; north is up, and further up than its
        // latitude tells.
        let (x, y) = chart.project((30.0, 0.0));
        assert!(x == 30.0 && y.abs() < 1e-9, "{x} {y}");
        let (_, y) = chart.project((0.0, 60.0));
        assert!((y + 75.456).abs() < 0.01, "{y}");
        // The poles are cut off.
        assert_eq!(chart.project((0.0, 85.0)), chart.project((0.0, 90.0)));
        chart.projection = MapProjection::Equirectangular;
        assert_eq!((30.0, -60.0), chart.project((30.0, 60.0)));
    }

    #[test]
    fn registered_geo_json_matches_direct_parsing_across_name_properties() {
        let doc: serde_json::Value = serde_json::json!({
            "type": "FeatureCollection",
            "features": [
                {
                    "type": "Feature",
                    "id": "poly-id",
                    "properties": {"name": "Alpha", "code": 42, "nullable": null},
                    "geometry": {"type": "Polygon", "coordinates": [[[0, 0], [2, 0], [2, 2], [0, 0]]]}
                },
                {
                    "type": "Feature",
                    "id": "multi-id",
                    "properties": {"code": 99},
                    "geometry": {"type": "MultiPolygon", "coordinates": [[[[3, 0], [4, 0], [4, 1], [3, 0]]]]}
                }
            ]
        });
        super::register_geo_json("__unit_preparsed_map", doc.clone()).unwrap();
        assert!(super::has_geo_json("__unit_preparsed_map"));

        let name_ref = serde_json::Value::String("__unit_preparsed_map".to_string());
        for prop in ["name", "code", "nullable", "missing"] {
            assert_eq!(
                super::resolve_geo_json(&name_ref, prop),
                super::regions_from_value(&doc, prop),
                "mismatch for name_property={prop}"
            );
        }
    }
}
