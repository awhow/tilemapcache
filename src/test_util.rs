//! Helpers shared by the test modules.

#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use chrono::{Duration, Local};
use rusqlite::{Connection, params};

use super::{TIME_FORMAT, TileMapCache, TileMapSource};

/// A database file in the temp directory, deleted when dropped.
pub struct TempDb(PathBuf);

impl TempDb {
    /// `name` must be unique across all tests, which run in parallel.
    pub fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "tilemapcache-test-{}-{name}.db",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        Self(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDb {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Open a cache in `db` for a source called `name`, with a 60-day TTL.
pub fn cache(db: &TempDb, name: &str) -> TileMapCache {
    let source = TileMapSource {
        name: name.into(),
        url_template: "http://example.invalid/{zoom}/{x}/{y}.png".into(),
        tile_size: 256,
    };
    TileMapCache::open(db.path(), source, Duration::days(60)).unwrap()
}

/// Store a tile under `request`, written `age` ago.
pub fn insert(db: &TempDb, request: &str, age: Duration) {
    let create_time = Local::now()
        .naive_local()
        .checked_sub_signed(age)
        .unwrap()
        .format(TIME_FORMAT)
        .to_string();
    insert_raw(db, request, &create_time);
}

/// Store a tile under `request` with `create_time` exactly as given.
pub fn insert_raw(db: &TempDb, request: &str, create_time: &str) {
    Connection::open(db.path())
        .unwrap()
        .execute(
            "INSERT INTO cache (request, data, create_time) VALUES (?1, ?2, ?3)",
            params![request, b"tile".as_slice(), create_time],
        )
        .unwrap();
}
