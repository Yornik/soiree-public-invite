//! Privacy-preserving server-side geocoding and static OpenStreetMap tile
//! cache for the public invitation page.
//!
//! All third-party calls to Nominatim and `tile.openstreetmap.org` happen
//! from the server with a proper `User-Agent`, strict timeouts, disabled
//! redirects, and bounded response sizes. Guests only ever talk to `'self'`,
//! keeping the strict CSP (`img-src 'self'`) intact without leaking guest IPs
//! or `Referer` headers to external map servers.

use std::{
    collections::hash_map::DefaultHasher,
    f64::consts::PI,
    hash::{Hash, Hasher},
    sync::Arc,
    time::{Duration, Instant},
};

use reqwest::Client;
use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex, RwLock};

/// Fixed zoom level for the embedded 3x3 OpenStreetMap tile mosaic.
pub const MAP_ZOOM: u8 = 16;

/// Number of tile columns in the 3x3 grid (`768px` wide at native 1:1 DPI).
pub const TILE_COLS: usize = 3;

/// Number of tile rows in the 3x3 grid (`768px` tall at native 1:1 DPI).
pub const TILE_ROWS: usize = 3;

/// Number of tiles in the 3x3 grid (`0..9`).
pub const TILE_COUNT: usize = TILE_COLS * TILE_ROWS;

/// Default Nominatim search endpoint.
const DEFAULT_NOMINATIM_URL: &str = "https://nominatim.openstreetmap.org/search";

/// Default OpenStreetMap raster tile endpoint template base.
const DEFAULT_TILE_BASE_URL: &str = "https://tile.openstreetmap.org";

/// Identifying User-Agent required by Nominatim and OSM tile usage policies.
const USER_AGENT: &str = concat!(
    "soiree-public-invite/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/Yornik/soiree-public-invite)"
);

/// Maximum time to wait for a single Nominatim or tile HTTP request.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);

/// Maximum Nominatim JSON response size (64 KiB).
const MAX_GEOCODE_BYTES: usize = 64 * 1024;

/// Maximum PNG tile size (256 KiB).
const MAX_TILE_BYTES: usize = 256 * 1024;

/// Cache TTL for a successful geocode result.
const GEOCODE_OK_TTL: Duration = Duration::from_hours(24);

/// Cache TTL when Nominatim returns no match for the address.
const GEOCODE_MISS_TTL: Duration = Duration::from_hours(1);

/// Backoff TTL after a transient Nominatim error.
const GEOCODE_ERR_TTL: Duration = Duration::from_mins(5);

/// Cache TTL for fetched PNG tiles.
const TILE_OK_TTL: Duration = Duration::from_hours(24 * 7);

/// PNG magic signature.
const PNG_SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

/// Attribution target required under `ODbL` 1.0.
pub const OSM_COPYRIGHT_URL: &str = "https://www.openstreetmap.org/copyright";

/// Public metadata returned by `GET /api/v1/venue-map`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VenueMapMetadata {
    pub lat: f64,
    pub lon: f64,
    pub zoom: u8,
    pub pin_x_pct: f64,
    pub pin_y_pct: f64,
    pub address: String,
    pub osm_url: String,
    pub attribution_url: String,
    pub version: String,
}

#[derive(Debug, Clone, Copy)]
struct TileCoord {
    x: u32,
    y: u32,
}

#[derive(Debug, Clone)]
struct GeocodeEntry {
    address: String,
    fetched_at: Instant,
    ttl: Duration,
    result: Option<ResolvedVenue>,
}

#[derive(Debug, Clone)]
struct ResolvedVenue {
    metadata: VenueMapMetadata,
    tiles: [TileCoord; TILE_COUNT],
}

#[derive(Debug, Clone)]
struct TileEntry {
    version: String,
    idx: usize,
    fetched_at: Instant,
    bytes: Vec<u8>,
}

#[derive(Clone)]
struct Inner {
    client: Client,
    nominatim_url: String,
    tile_base_url: String,
    geocode: Arc<RwLock<Option<GeocodeEntry>>>,
    geocode_lock: Arc<Mutex<()>>,
    tiles: Arc<RwLock<Vec<TileEntry>>>,
    tile_lock: Arc<Mutex<()>>,
}

/// Shared, cheaply cloneable venue geocoder and 3x3 tile cache.
#[derive(Clone)]
pub struct VenueMapService {
    inner: Inner,
}

#[derive(Deserialize)]
struct NominatimHit {
    lat: String,
    lon: String,
}

impl VenueMapService {
    /// Build a service using the public Nominatim and OpenStreetMap endpoints.
    pub fn new() -> Result<Self, reqwest::Error> {
        Self::with_endpoints(DEFAULT_NOMINATIM_URL, DEFAULT_TILE_BASE_URL)
    }

    /// Build a service with custom endpoints (used by offline integration tests).
    pub fn with_endpoints(
        nominatim_url: impl Into<String>,
        tile_base_url: impl Into<String>,
    ) -> Result<Self, reqwest::Error> {
        let client = Client::builder()
            .user_agent(USER_AGENT)
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(REQUEST_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .build()?;
        Ok(Self {
            inner: Inner {
                client,
                nominatim_url: nominatim_url.into().trim_end_matches('/').to_owned(),
                tile_base_url: tile_base_url.into().trim_end_matches('/').to_owned(),
                geocode: Arc::new(RwLock::new(None)),
                geocode_lock: Arc::new(Mutex::new(())),
                tiles: Arc::new(RwLock::new(Vec::new())),
                tile_lock: Arc::new(Mutex::new(())),
            },
        })
    }

    /// Resolve and cache metadata for the given address string.
    /// Returns `None` when the address cannot be geocoded or temporarily failed.
    pub async fn metadata(&self, address: &str) -> Option<VenueMapMetadata> {
        self.resolve(address).await.map(|r| r.metadata)
    }

    /// Fetch and cache PNG bytes for tile `idx` (`0..9`) of the given address.
    /// Returns `None` for out-of-range indices, unknown addresses, or upstream errors.
    pub async fn tile(&self, address: &str, idx: usize) -> Option<Vec<u8>> {
        if idx >= TILE_COUNT {
            return None;
        }
        let resolved = self.resolve(address).await?;
        let coord = resolved.tiles.get(idx).copied()?;
        let version = resolved.metadata.version;

        {
            let cache = self.inner.tiles.read().await;
            if let Some(hit) = cache.iter().find(|entry| {
                entry.idx == idx
                    && entry.version == version
                    && entry.fetched_at.elapsed() < TILE_OK_TTL
            }) {
                return Some(hit.bytes.clone());
            }
        }

        let _guard = self.inner.tile_lock.lock().await;
        {
            let cache = self.inner.tiles.read().await;
            if let Some(hit) = cache.iter().find(|entry| {
                entry.idx == idx
                    && entry.version == version
                    && entry.fetched_at.elapsed() < TILE_OK_TTL
            }) {
                return Some(hit.bytes.clone());
            }
        }

        let url = format!(
            "{}/{MAP_ZOOM}/{}/{}.png",
            self.inner.tile_base_url, coord.x, coord.y
        );
        let bytes = fetch_png(&self.inner.client, &url).await?;

        let mut cache = self.inner.tiles.write().await;
        cache.retain(|entry| entry.version == version && entry.idx != idx);
        cache.push(TileEntry {
            version,
            idx,
            fetched_at: Instant::now(),
            bytes: bytes.clone(),
        });
        Some(bytes)
    }

    async fn resolve(&self, address: &str) -> Option<ResolvedVenue> {
        let trimmed = address.trim();
        if trimmed.is_empty() {
            return None;
        }

        {
            let cache = self.inner.geocode.read().await;
            if let Some(entry) = cache.as_ref()
                && entry.address == trimmed
                && entry.fetched_at.elapsed() < entry.ttl
            {
                return entry.result.clone();
            }
        }

        let _guard = self.inner.geocode_lock.lock().await;
        {
            let cache = self.inner.geocode.read().await;
            if let Some(entry) = cache.as_ref()
                && entry.address == trimmed
                && entry.fetched_at.elapsed() < entry.ttl
            {
                return entry.result.clone();
            }
        }

        let (result, ttl) = match fetch_nominatim(
            &self.inner.client,
            &self.inner.nominatim_url,
            trimmed,
        )
        .await
        {
            Ok(Some((lat, lon))) => {
                let (tiles, pin_left_pct, pin_top_pct) = tile_grid(lat, lon, MAP_ZOOM);
                let osm_url = format!(
                    "https://www.openstreetmap.org/?mlat={lat:.5}&mlon={lon:.5}#map={MAP_ZOOM}/{lat:.5}/{lon:.5}"
                );
                let version = short_version_hash(trimmed, lat, lon);
                let resolved = ResolvedVenue {
                    metadata: VenueMapMetadata {
                        lat,
                        lon,
                        zoom: MAP_ZOOM,
                        pin_x_pct: pin_left_pct,
                        pin_y_pct: pin_top_pct,
                        address: trimmed.to_owned(),
                        osm_url,
                        attribution_url: OSM_COPYRIGHT_URL.to_owned(),
                        version,
                    },
                    tiles,
                };
                (Some(resolved), GEOCODE_OK_TTL)
            }
            Ok(None) => (None, GEOCODE_MISS_TTL),
            Err(err) => {
                log::warn!("venue geocoding failed for '{trimmed}': {err}");
                (None, GEOCODE_ERR_TTL)
            }
        };

        let mut cache = self.inner.geocode.write().await;
        *cache = Some(GeocodeEntry {
            address: trimmed.to_owned(),
            fetched_at: Instant::now(),
            ttl,
            result: result.clone(),
        });
        result
    }
}

async fn fetch_nominatim(
    client: &Client,
    endpoint: &str,
    address: &str,
) -> Result<Option<(f64, f64)>, String> {
    let response = client
        .get(endpoint)
        .query(&[("format", "jsonv2"), ("limit", "1"), ("q", address)])
        .send()
        .await
        .map_err(|e| e.to_string())?;

    if !response.status().is_success() {
        return Err(format!("nominatim HTTP {}", response.status()));
    }

    let body = read_body_capped(response, MAX_GEOCODE_BYTES).await?;
    let hits: Vec<NominatimHit> = serde_json::from_slice(&body).map_err(|e| e.to_string())?;
    let Some(first) = hits.first() else {
        return Ok(None);
    };
    let lat: f64 = first.lat.parse().map_err(|_| "invalid lat".to_owned())?;
    let lon: f64 = first.lon.parse().map_err(|_| "invalid lon".to_owned())?;
    if !lat.is_finite()
        || !lon.is_finite()
        || !(-90.0..=90.0).contains(&lat)
        || !(-180.0..=180.0).contains(&lon)
    {
        return Err("coordinates out of range".to_owned());
    }
    Ok(Some((lat, lon)))
}

async fn fetch_png(client: &Client, url: &str) -> Option<Vec<u8>> {
    let response = match client.get(url).send().await {
        Ok(r) => r,
        Err(err) => {
            log::warn!("venue tile fetch failed ({url}): {err}");
            return None;
        }
    };
    if !response.status().is_success() {
        log::warn!("venue tile HTTP {} ({url})", response.status());
        return None;
    }
    let is_png_ct = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|ct| ct.to_ascii_lowercase().starts_with("image/png"));
    if !is_png_ct {
        log::warn!("venue tile unexpected content-type ({url})");
        return None;
    }
    let bytes = match read_body_capped(response, MAX_TILE_BYTES).await {
        Ok(b) => b,
        Err(err) => {
            log::warn!("venue tile read failed ({url}): {err}");
            return None;
        }
    };
    if !bytes.starts_with(PNG_SIGNATURE) {
        log::warn!("venue tile invalid PNG signature ({url})");
        return None;
    }
    Some(bytes)
}

async fn read_body_capped(
    mut response: reqwest::Response,
    max_bytes: usize,
) -> Result<Vec<u8>, String> {
    if let Some(len) = response.content_length()
        && usize::try_from(len).is_ok_and(|n| n > max_bytes)
    {
        return Err("response exceeded size cap".to_owned());
    }
    let mut buf = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
        if buf.len().saturating_add(chunk.len()) > max_bytes {
            return Err("response exceeded size cap".to_owned());
        }
        buf.extend_from_slice(&chunk);
    }
    Ok(buf)
}

/// Compute the 3x3 Slippy Map tile coordinates around `(lat, lon)` and the
/// exact percentage position `(pin_x_pct, pin_y_pct)` of the pin within that
/// 3x3 mosaic (`768x768` px at native 1x resolution).
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn tile_grid(lat: f64, lon: f64, zoom: u8) -> ([TileCoord; TILE_COUNT], f64, f64) {
    let tiles_per_axis = 1_u32 << zoom;
    let n = f64::from(tiles_per_axis);
    let axis_len = i64::from(tiles_per_axis);
    let max_idx = axis_len - 1;

    let lat_clamped = lat.clamp(-85.051_128_78, 85.051_128_78);
    let lat_rad = lat_clamped.to_radians();

    let x_float = ((lon + 180.0) / 360.0 * n).clamp(0.0, n - f64::EPSILON);
    let y_float = ((1.0 - (lat_rad.tan() + 1.0 / lat_rad.cos()).ln() / PI) / 2.0 * n)
        .clamp(0.0, n - f64::EPSILON);

    let cx = x_float.floor() as i64;
    let cy = y_float.floor() as i64;

    let pin_left_pct = ((1.0 + (x_float - x_float.floor())) / 3.0) * 100.0;
    let pin_top_pct = ((1.0 + (y_float - y_float.floor())) / 3.0) * 100.0;

    let mut tiles = [TileCoord { x: 0, y: 0 }; TILE_COUNT];
    for (slot, (row, col)) in tiles
        .iter_mut()
        .zip((0_i64..3).flat_map(|r| (0_i64..3).map(move |c| (r, c))))
    {
        let tx = (cx + col - 1).rem_euclid(axis_len) as u32;
        let ty = (cy + row - 1).clamp(0, max_idx) as u32;
        *slot = TileCoord { x: tx, y: ty };
    }
    (tiles, pin_left_pct, pin_top_pct)
}

fn short_version_hash(address: &str, lat: f64, lon: f64) -> String {
    let mut hasher = DefaultHasher::new();
    address.hash(&mut hasher);
    lat.to_bits().hash(&mut hasher);
    lon.to_bits().hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tile_grid_centers_pin_inside_middle_tile() {
        let (tiles, pin_x, pin_y) = tile_grid(52.090_552_2, 5.110_128_4, MAP_ZOOM);
        assert!((33.33..66.67).contains(&pin_x));
        assert!((33.33..66.67).contains(&pin_y));
        // Utrecht Centraal (52.0905522, 5.1101284) at zoom 16 lies in tile (33698, 21620), index 4 in 3x3.
        let center = tiles.get(4).copied().unwrap_or(TileCoord { x: 0, y: 0 });
        assert_eq!(center.x, 33_698);
        assert_eq!(center.y, 21_620);
        assert_eq!(tiles.first().map(|t| (t.x, t.y)), Some((33_697, 21_619)));
        assert_eq!(tiles.last().map(|t| (t.x, t.y)), Some((33_699, 21_621)));
    }
}
