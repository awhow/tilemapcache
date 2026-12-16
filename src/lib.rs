use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::{collections::HashMap, fs};

use chrono::{Duration, Local, NaiveDateTime};
use reqwest::Client;
use rusqlite::{Connection, OptionalExtension, params};
use thiserror::Error;

/// Format of the `create_time` column, as used by `TileMapBase`.
///
/// Times are local time with no timezone, because `TileMapBase` writes
/// Python's `datetime.now()`.
const TIME_FORMAT: &str = "%Y-%m-%dT%H:%M:%S";

#[derive(Debug, Error)]
pub enum TileMapError {
    #[error("database error")]
    Database(#[from] rusqlite::Error),

    #[error(transparent)]
    Io(#[from] std::io::Error),

    #[error("invalid TileMapBase create_time")]
    InvalidCreateTime(#[from] chrono::ParseError),

    #[error("HTTP request failed")]
    Request(#[from] reqwest::Error),

    #[error("map server returned HTTP {status} for tile {zoom}/{x}/{y}")]
    HttpStatus {
        status: reqwest::StatusCode,
        zoom: u8,
        x: u32,
        y: u32,
    },

    #[error("map server returned an empty tile")]
    EmptyTile,

    #[error("invalid tile cache size")]
    InvalidSize(#[from] std::num::TryFromIntError),

    #[error(transparent)]
    UrlFormat(#[from] strfmt::FmtError),
}

/// Defines a tile map source used to retrieve and cache map tiles.
#[derive(Debug, Clone)]
pub struct TileMapSource {
    /// Name used to identify this tile source in the `TileMapBase` cache.
    pub name: String,

    /// URL template used to request tiles.
    ///
    /// The template must contain `{x}`, `{y}`, and `{zoom}` placeholders,
    /// which are replaced with the corresponding tile coordinates.
    pub url_template: String,

    /// Width and height of each raster tile in pixels.
    pub tile_size: u32,
}

/// A SQLite-backed cache for map tiles.
///
/// Tiles are stored using the TileMapBase-compatible cache format, with
/// each tile identified by its source name and tile coordinates.
///
/// `TileMapCache` is `Send` and `Sync`, so it can be shared between tasks
/// (for example in an `Arc`) and the futures it returns can be spawned.
#[derive(Debug)]
pub struct TileMapCache {
    db: Mutex<Connection>,
    pub source: TileMapSource,
    pub ttl: Duration,
}

/// Metadata describing a cached map tile.
#[derive(Debug)]
pub struct TileInfo {
    /// Name of the tile source.
    pub source: String,

    /// Tile X coordinate.
    pub x: u32,

    /// Tile Y coordinate.
    pub y: u32,

    /// Tile zoom level.
    pub zoom: u8,

    /// Size of the cached tile data in bytes.
    pub size: usize,

    /// Local time at which the tile was added to the cache, formatted as
    /// `YYYY-MM-DDTHH:MM:SS`.
    pub create_time: String,
}

impl TileMapCache {
    /// Open or create database
    pub fn open(
        path: impl AsRef<Path>,
        source: TileMapSource,
        ttl: Duration,
    ) -> Result<Self, TileMapError> {
        let path = path.as_ref();

        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }

        let db = Connection::open(path)?;

        db.execute(
            r"
            CREATE TABLE IF NOT EXISTS cache (
            request STRING UNIQUE,
            data BLOB,
            create_time STRING
            )
            ",
            [],
        )?;

        Ok(Self {
            db: Mutex::new(db),
            source,
            ttl,
        })
    }

    /// Path of the cache database file, or `None` for an in-memory database.
    #[must_use]
    pub fn path(&self) -> Option<String> {
        self.conn().path().map(ToOwned::to_owned)
    }

    pub async fn fetch_tile(
        &self,
        client: &Client,
        x: u32,
        y: u32,
        zoom: u8,
    ) -> Result<Vec<u8>, TileMapError> {
        if let Some(data) = self.get(x, y, zoom)? {
            return Ok(data);
        }

        let response = client.get(&self.url(x, y, zoom)?).send().await?;

        let status = response.status();
        if !status.is_success() {
            return Err(TileMapError::HttpStatus { status, zoom, x, y });
        }

        let data = response.bytes().await?.to_vec();
        if data.is_empty() {
            return Err(TileMapError::EmptyTile);
        }

        self.put(x, y, zoom, &data)?;

        Ok(data)
    }

    /// Get image from cache database
    pub fn get(&self, x: u32, y: u32, zoom: u8) -> Result<Option<Vec<u8>>, TileMapError> {
        let request = self.key(x, y, zoom);

        let row: Option<(Vec<u8>, String)> = self
            .conn()
            .query_row(
                "SELECT data, create_time FROM cache WHERE request = ?1",
                params![request],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;

        let Some((data, create_time)) = row else {
            return Ok(None);
        };

        let created = NaiveDateTime::parse_from_str(&create_time, TIME_FORMAT)?;

        // Stored times are local. During a daylight-saving change a local time
        // can be ambiguous (take the earlier one) or not exist at all (treat
        // the tile as expired so it is fetched again).
        let Some(created) = created.and_local_timezone(Local).earliest() else {
            return Ok(None);
        };

        let age = Local::now().signed_duration_since(created);

        if age > self.ttl {
            // println!("CACHE EXPIRED {request}");
            return Ok(None);
        }

        Ok(Some(data))
    }

    /// List all tiles in cache database
    pub fn list(&self) -> Result<Vec<TileInfo>, TileMapError> {
        let pattern = format!("{}#%", self.source.name);

        let db = self.conn();
        let mut stmt = db.prepare(
            r"
            SELECT request, length(data), create_time
            FROM cache
            WHERE request LIKE ?1
            ORDER BY request
            ",
        )?;
        let rows: Vec<(String, i64, String)> = stmt
            .query_map(params![pattern], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })?
            .collect::<Result<_, _>>()?;
        drop(stmt);
        drop(db);

        rows.into_iter()
            .map(|(request, size, create_time)| parse_tile_info(&request, size, create_time))
            .collect()
    }

    /// Lock the database connection.
    ///
    /// The lock must never be held across an `.await`. If another thread
    /// panicked while holding it, the connection is still usable (SQLite
    /// keeps the database consistent), so a poisoned lock is recovered.
    fn conn(&self) -> MutexGuard<'_, Connection> {
        self.db.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Key for cache database
    fn key(&self, x: u32, y: u32, zoom: u8) -> String {
        format!("{}#{x}#{y}#{zoom}", self.source.name)
    }

    /// Insert image into cache database
    fn put(&self, x: u32, y: u32, zoom: u8, data: &[u8]) -> Result<(), TileMapError> {
        let request = self.key(x, y, zoom);
        let create_time = Local::now().format(TIME_FORMAT).to_string();

        self.conn().execute(
            r"
            INSERT OR REPLACE INTO cache (request, data, create_time)
            VALUES (?1, ?2, ?3)
            ",
            params![request, data, create_time],
        )?;

        Ok(())
    }

    // Build URL for tile
    fn url(&self, x: u32, y: u32, zoom: u8) -> Result<String, TileMapError> {
        let mut vars = HashMap::new();

        vars.insert("x".to_owned(), x.to_string());
        vars.insert("y".to_owned(), y.to_string());
        vars.insert("zoom".to_owned(), zoom.to_string());

        Ok(strfmt::strfmt(&self.source.url_template, &vars)?)
    }
}

fn parse_tile_info(
    request: &str,
    size: i64,
    create_time: String,
) -> Result<TileInfo, TileMapError> {
    let mut parts = request.split('#');

    let source = parts.next().unwrap_or_default().to_string();

    let x: u32 = parts.next().unwrap_or_default().parse().unwrap_or_default();

    let y: u32 = parts.next().unwrap_or_default().parse().unwrap_or_default();

    let zoom: u8 = parts.next().unwrap_or_default().parse().unwrap_or_default();

    Ok(TileInfo {
        source,
        x,
        y,
        zoom,
        size: usize::try_from(size)?,
        create_time,
    })
}

#[cfg(test)]
mod tilemapbase_compat_tests;

#[cfg(test)]
mod tests {
    use super::{Client, TileMapCache};

    const fn assert_send_sync<T: Send + Sync>() {}

    // Compile-time check: fails to build if `TileMapCache` or the future
    // returned by `fetch_tile` stops being `Send`. Never called.
    #[allow(dead_code)]
    fn fetch_tile_future_is_send(cache: &TileMapCache, client: &Client) {
        fn assert_send<T: Send>(_: T) {}
        assert_send(cache.fetch_tile(client, 0, 0, 0));
    }

    const _: () = assert_send_sync::<TileMapCache>();
}
