//! Compatibility tests against Python's `TileMapBase` cache format.
//!
//! These recreate exactly what `TileMapBase`'s `tilemapbase/cache.py` and
//! `tilemapbase/tiles.py` do, so no Python is needed:
//!
//! - Table: `CREATE table cache (request STRING UNIQUE, data BLOB, create_time STRING)`
//! - Key: `"{}#{}#{}#{}".format(name, x, y, zoom)`
//! - Timestamp: `datetime.now()` (local time, no timezone) formatted with
//!   `"%Y-%m-%dT%H:%M:%S"`
//!
//! The timestamp checks only catch a timezone mismatch when the tests run in
//! a timezone other than UTC.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic_in_result_fn)]

use std::path::{Path, PathBuf};

use chrono::{Duration, Local, NaiveDateTime};
use rusqlite::{Connection, params};

use super::{TileMapCache, TileMapSource};

/// `SQLiteCache._make_database` in `TileMapBase`.
const TILEMAPBASE_CREATE: &str =
    "CREATE table cache (request STRING UNIQUE, data BLOB, create_time STRING)";

/// `SQLiteCache._ISO_FORMAT` in `TileMapBase`.
const TILEMAPBASE_TIME_FORMAT: &str = "%Y-%m-%dT%H:%M:%S";

const PNG: &[u8] = b"\x89PNG\r\n\x1a\nfake tile data";

/// A database file in the temp directory, deleted when dropped.
struct TempDb(PathBuf);

impl TempDb {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "tilemapcache-test-{}-{name}.db",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDb {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn source() -> TileMapSource {
    TileMapSource {
        name: "OSM".into(),
        url_template: "http://a.tile.openstreetmap.org/{zoom}/{x}/{y}.png".into(),
        tile_size: 256,
    }
}

/// A timestamp as `TileMapBase` writes it, `age` before now.
fn tilemapbase_time(age: Duration) -> String {
    Local::now()
        .naive_local()
        .checked_sub_signed(age)
        .unwrap()
        .format(TILEMAPBASE_TIME_FORMAT)
        .to_string()
}

/// Create a database the way `TileMapBase` does and store one tile in it.
fn write_tilemapbase_db(path: &Path, x: u32, y: u32, zoom: u8, create_time: &str) {
    let conn = Connection::open(path).unwrap();
    conn.execute(TILEMAPBASE_CREATE, []).unwrap();
    conn.execute(
        "INSERT OR REPLACE INTO cache(request, data, create_time) VALUES (?,?,?)",
        params![format!("OSM#{x}#{y}#{zoom}"), PNG, create_time],
    )
    .unwrap();
}

#[test]
fn reads_tile_written_by_tilemapbase() {
    let db = TempDb::new("reads");
    write_tilemapbase_db(db.path(), 10, 20, 5, &tilemapbase_time(Duration::zero()));

    // Opening must accept the table TileMapBase already created.
    let cache = TileMapCache::open(db.path(), source(), Duration::days(60)).unwrap();

    assert_eq!(cache.get(10, 20, 5).unwrap().as_deref(), Some(PNG));
    assert_eq!(cache.get(10, 20, 6).unwrap(), None);
}

#[test]
fn lists_tiles_written_by_tilemapbase() {
    let db = TempDb::new("lists");
    let create_time = tilemapbase_time(Duration::zero());
    write_tilemapbase_db(db.path(), 10, 20, 5, &create_time);

    let cache = TileMapCache::open(db.path(), source(), Duration::days(60)).unwrap();
    let tiles = cache.list().unwrap();

    assert_eq!(tiles.len(), 1);
    let tile = tiles.first().unwrap();
    assert_eq!(tile.source, "OSM");
    assert_eq!((tile.x, tile.y, tile.zoom), (10, 20, 5));
    assert_eq!(tile.size, PNG.len());
    assert_eq!(tile.create_time, create_time);
}

#[test]
fn tilemapbase_tile_within_ttl_is_fresh() {
    // Written one hour ago in local time, with a two-hour TTL. Reading the
    // local timestamp as UTC makes it look hours older (or newer) than it is.
    let db = TempDb::new("fresh");
    write_tilemapbase_db(db.path(), 1, 2, 3, &tilemapbase_time(Duration::hours(1)));

    let cache = TileMapCache::open(db.path(), source(), Duration::hours(2)).unwrap();

    assert!(
        cache.get(1, 2, 3).unwrap().is_some(),
        "tile written 1h ago (local time) should be within a 2h TTL"
    );
}

#[test]
fn tilemapbase_tile_past_ttl_is_expired() {
    // TileMapBase's own default TTL is 60 days.
    let db = TempDb::new("expired");
    write_tilemapbase_db(db.path(), 1, 2, 3, &tilemapbase_time(Duration::days(61)));

    let cache = TileMapCache::open(db.path(), source(), Duration::days(60)).unwrap();

    assert_eq!(cache.get(1, 2, 3).unwrap(), None);
}

#[test]
fn writes_tiles_tilemapbase_can_read() {
    let db = TempDb::new("writes");
    let cache = TileMapCache::open(db.path(), source(), Duration::days(60)).unwrap();
    cache.put(10, 20, 5, PNG).unwrap();
    drop(cache);

    let conn = Connection::open(db.path()).unwrap();

    // Same columns and types as TileMapBase's table.
    let columns: Vec<(String, String)> = conn
        .prepare("SELECT name, type FROM pragma_table_info('cache') ORDER BY cid")
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(
        columns,
        [
            ("request".to_owned(), "STRING".to_owned()),
            ("data".to_owned(), "BLOB".to_owned()),
            ("create_time".to_owned(), "STRING".to_owned()),
        ]
    );

    // TileMapBase's `get_from_cache` query, key and `strptime` format.
    let (data, create_time): (Vec<u8>, String) = conn
        .query_row(
            "SELECT data, create_time FROM cache WHERE request=?",
            params!["OSM#10#20#5"],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(data, PNG);

    let written = NaiveDateTime::parse_from_str(&create_time, TILEMAPBASE_TIME_FORMAT).unwrap();

    // TileMapBase compares this against `datetime.now()`, so it must be local time.
    let skew = Local::now().naive_local().signed_duration_since(written);
    assert!(
        skew.abs() < Duration::minutes(1),
        "create_time {create_time} should be the current local time, but is {} min off",
        skew.num_minutes()
    );
}
