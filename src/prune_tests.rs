//! Tests for `TileMapCache::prune`.

#![allow(clippy::unwrap_used)]

use chrono::{Duration, Local};
use rusqlite::{Connection, params};

use super::test_util::TempDb;
use super::{TIME_FORMAT, TileMapCache, TileMapSource};

fn cache(db: &TempDb, name: &str) -> TileMapCache {
    let source = TileMapSource {
        name: name.into(),
        url_template: "http://example.invalid/{zoom}/{x}/{y}.png".into(),
        tile_size: 256,
    };
    TileMapCache::open(db.path(), source, Duration::days(60)).unwrap()
}

/// Store a tile under `request`, written `age` ago.
fn insert(db: &TempDb, request: &str, age: Duration) {
    let create_time = Local::now()
        .naive_local()
        .checked_sub_signed(age)
        .unwrap()
        .format(TIME_FORMAT)
        .to_string();
    Connection::open(db.path())
        .unwrap()
        .execute(
            "INSERT INTO cache (request, data, create_time) VALUES (?1, ?2, ?3)",
            params![request, b"tile".as_slice(), create_time],
        )
        .unwrap();
}

fn requests(db: &TempDb) -> Vec<String> {
    Connection::open(db.path())
        .unwrap()
        .prepare("SELECT request FROM cache ORDER BY request")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

#[test]
fn removes_expired_and_keeps_fresh() {
    let db = TempDb::new("prune-expired");
    let cache = cache(&db, "OSM");
    insert(&db, "OSM#1#1#1", Duration::zero());
    insert(&db, "OSM#2#2#2", Duration::days(59));
    insert(&db, "OSM#3#3#3", Duration::days(61));
    insert(&db, "OSM#4#4#4", Duration::days(400));

    assert_eq!(cache.prune().unwrap(), 2);
    assert_eq!(requests(&db), ["OSM#1#1#1", "OSM#2#2#2"]);

    // Nothing left to prune.
    assert_eq!(cache.prune().unwrap(), 0);
}

#[test]
fn empty_cache_prunes_nothing() {
    let db = TempDb::new("prune-empty");
    assert_eq!(cache(&db, "OSM").prune().unwrap(), 0);
}

#[test]
fn leaves_other_sources_alone() {
    // `_` is a `LIKE` wildcard, so a `LIKE 'OSM_HOT#%'` filter would also
    // match `OSMxHOT`. TileMapBase's own source names contain underscores.
    let db = TempDb::new("prune-sources");
    let cache = cache(&db, "OSM_HOT");
    insert(&db, "OSM_HOT#1#1#1", Duration::days(61));
    insert(&db, "OSMxHOT#1#1#1", Duration::days(61));
    insert(&db, "OSM_HOT_2#1#1#1", Duration::days(61));
    insert(&db, "Other#1#1#1", Duration::days(61));

    assert_eq!(cache.prune().unwrap(), 1);
    assert_eq!(
        requests(&db),
        ["OSM_HOT_2#1#1#1", "OSMxHOT#1#1#1", "Other#1#1#1"]
    );
}

#[test]
fn list_matches_source_name_exactly() {
    let db = TempDb::new("list-sources");
    let cache = cache(&db, "OSM_HOT");
    insert(&db, "OSM_HOT#1#2#3", Duration::zero());
    insert(&db, "OSMxHOT#4#5#6", Duration::zero());

    let tiles = cache.list().unwrap();
    assert_eq!(tiles.len(), 1);
    assert_eq!(tiles.first().map(|t| (t.x, t.y, t.zoom)), Some((1, 2, 3)));
}
