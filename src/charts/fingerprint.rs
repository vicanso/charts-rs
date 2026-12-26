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

//! Deterministic rendering fingerprint (`R-35`).
//!
//! Combines the crate version with digests of the global font, theme, and
//! GeoJSON map registries so HTTP / MCP servers can build cache keys and
//! `ETag`s without embedding version strings into rendered SVG output.

use super::schema::RenderLimits;
use arc_swap::ArcSwap;
use std::sync::{Arc, OnceLock};

const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

/// Deterministic cross-platform 64-bit digest builder (independent of
/// `RandomState` and host endianness).
pub(crate) struct DigestWriter(u64);

impl DigestWriter {
    #[inline]
    pub(crate) const fn new() -> Self {
        Self(FNV_OFFSET_BASIS)
    }

    #[inline]
    pub(crate) fn write_bytes(&mut self, bytes: &[u8]) {
        self.write_u64(bytes.len() as u64);
        for &b in bytes {
            self.0 ^= u64::from(b);
            self.0 = self.0.wrapping_mul(FNV_PRIME);
        }
    }

    #[inline]
    pub(crate) fn write_str(&mut self, s: &str) {
        self.write_bytes(s.as_bytes());
    }

    #[inline]
    pub(crate) fn write_u32(&mut self, v: u32) {
        for b in v.to_le_bytes() {
            self.0 ^= u64::from(b);
            self.0 = self.0.wrapping_mul(FNV_PRIME);
        }
    }

    #[inline]
    pub(crate) fn write_u64(&mut self, v: u64) {
        for b in v.to_le_bytes() {
            self.0 ^= u64::from(b);
            self.0 = self.0.wrapping_mul(FNV_PRIME);
        }
    }

    pub(crate) fn write_json(&mut self, value: &impl serde::Serialize) {
        struct StreamHasher<'a>(&'a mut DigestWriter, u64);

        impl std::io::Write for StreamHasher<'_> {
            #[inline]
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                for &b in buf {
                    self.0.0 ^= u64::from(b);
                    self.0.0 = self.0.0.wrapping_mul(FNV_PRIME);
                }
                self.1 += buf.len() as u64;
                Ok(buf.len())
            }

            #[inline]
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }

        let mut stream = StreamHasher(self, 0);
        let _ = serde_json::to_writer(&mut stream, value);
        let len = stream.1;
        self.write_u64(len);
    }

    #[inline]
    pub(crate) fn finish(self) -> u64 {
        // SplitMix64 finalizer for strong avalanche across hex digits.
        let mut x = self.0;
        x ^= x >> 30;
        x = x.wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x ^= x >> 27;
        x = x.wrapping_mul(0x94d0_49bb_1331_11eb);
        x ^= x >> 31;
        x
    }
}

struct CachedFingerprint {
    font_gen: u64,
    theme_gen: u64,
    geo_gen: u64,
    value: String,
}

static FINGERPRINT_CACHE: OnceLock<ArcSwap<CachedFingerprint>> = OnceLock::new();

pub(crate) fn format_fingerprint(
    font_digest: u64,
    theme_digest: u64,
    geo_digest: u64,
    limits: Option<&RenderLimits>,
) -> String {
    let version = env!("CARGO_PKG_VERSION");
    let mut w = DigestWriter::new();
    w.write_str(version);
    w.write_u64(font_digest);
    w.write_u64(theme_digest);
    w.write_u64(geo_digest);
    if let Some(work) = limits.map(|l| l.max_layout_work).filter(|&w| w != u64::MAX) {
        w.write_str("max_layout_work");
        w.write_u64(work);
    }
    let digest = w.finish();
    format!("{version}-{digest:016x}")
}

fn compute_fingerprint() -> CachedFingerprint {
    let (font_gen, font_digest) = super::font::global_font_registry_digest();
    let (theme_gen, theme_digest) = super::theme::global_theme_registry_digest();
    let (geo_gen, geo_digest) = super::map_chart::global_geo_registry_digest();

    CachedFingerprint {
        font_gen,
        theme_gen,
        geo_gen,
        value: format_fingerprint(font_digest, theme_digest, geo_digest, None),
    }
}

/// Returns a deterministic rendering cache fingerprint in the form
/// `"<crate_version>-<16_hex_chars>"`.
///
/// The fingerprint covers the crate version and all currently registered fonts
/// ([`add_fonts`](crate::add_fonts), [`add_font_buffers`](crate::add_font_buffers),
/// [`add_font_files`](crate::add_font_files)), themes
/// ([`add_theme`](crate::add_theme)), and GeoJSON maps
/// ([`register_geo_json`](crate::register_geo_json)). It is automatically
/// invalidated when any registry mutates and is never embedded into rendered
/// SVG strings.
pub fn render_fingerprint() -> String {
    if let Some(fp) = super::env::try_active_fingerprint() {
        return fp;
    }
    if let Some(cell) = FINGERPRINT_CACHE.get() {
        let cached = cell.load();
        if cached.font_gen == super::font::global_font_generation()
            && cached.theme_gen == super::theme::global_theme_generation()
            && cached.geo_gen == super::map_chart::global_geo_generation()
        {
            return cached.value.clone();
        }
        let fresh = compute_fingerprint();
        let value = fresh.value.clone();
        cell.store(Arc::new(fresh));
        return value;
    }

    let fresh = compute_fingerprint();
    let cell = FINGERPRINT_CACHE.get_or_init(|| ArcSwap::from_pointee(fresh));
    // Re-check once in case another thread initialized the cache with stale gens.
    let loaded = cell.load();
    if loaded.font_gen == super::font::global_font_generation()
        && loaded.theme_gen == super::theme::global_theme_generation()
        && loaded.geo_gen == super::map_chart::global_geo_generation()
    {
        return loaded.value.clone();
    }
    let updated = compute_fingerprint();
    let res = updated.value.clone();
    cell.store(Arc::new(updated));
    res
}
