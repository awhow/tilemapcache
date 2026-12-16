//! Tests for cache key parsing and source name validation.

#![allow(clippy::unwrap_used)]

use chrono::Duration;

use super::test_util::{TempDb, cache, insert, insert_raw};
use super::{TileMapCache, TileMapError, TileMapSource};

#[test]
fn open_rejects_source_name_with_hash() {
    let db = TempDb::new("key-hash-name");
    let source = TileMapSource {
        name: "OSM#v2".into(),
        url_template: "http://example.invalid/{zoom}/{x}/{y}.png".into(),
        tile_size: 256,
    };

    let err = TileMapCache::open(db.path(), source, Duration::days(60)).unwrap_err();

    assert!(
        matches!(&err, TileMapError::InvalidSourceName { name } if name == "OSM#v2"),
        "{err:?}"
    );
    assert!(!db.path().exists(), "no database should be created");
}

#[test]
fn put_rejects_source_name_with_hash() {
    // `source` is private, so only code inside the crate can do this.
    let db = TempDb::new("key-hash-put");
    let mut cache = cache(&db, "OSM");
    cache.source.name = "OSM#v2".into();

    let err = cache.put(1, 2, 3, b"tile").unwrap_err();

    assert!(
        matches!(&err, TileMapError::InvalidSourceName { name } if name == "OSM#v2"),
        "{err:?}"
    );
    cache.source.name = "OSM".into();
    assert!(
        cache.list().unwrap().is_empty(),
        "nothing should be written"
    );
}

#[test]
fn list_rejects_malformed_keys() {
    let malformed = [
        "OSM#",        // no coordinates
        "OSM#1#2",     // too few parts
        "OSM#1#2#3#4", // too many parts
        "OSM#1#two#3", // not a number
        "OSM#-1#2#3",  // negative
        "OSM#1#2#256", // zoom out of range for u8
        "OSM#1#2#",    // empty zoom
        "OSM#1.0#2#3", // not an integer
    ];

    for (i, key) in malformed.into_iter().enumerate() {
        let db = TempDb::new(&format!("key-malformed-{i}"));
        let cache = cache(&db, "OSM");
        insert(&db, "OSM#5#6#7", Duration::zero());
        insert(&db, key, Duration::zero());

        let err = cache.list().unwrap_err();

        assert!(
            matches!(&err, TileMapError::InvalidKey { key: k } if k == key),
            "{key}: {err:?}"
        );
    }
}

#[test]
fn list_accepts_valid_keys() {
    let db = TempDb::new("key-valid");
    let cache = cache(&db, "OSM");
    insert(&db, "OSM#0#0#0", Duration::zero());
    insert(&db, "OSM#4294967295#4294967295#255", Duration::zero());

    let tiles: Vec<_> = cache
        .list()
        .unwrap()
        .into_iter()
        .map(|t| (t.source, t.x, t.y, t.zoom))
        .collect();

    assert_eq!(
        tiles,
        [
            ("OSM".to_owned(), 0, 0, 0),
            ("OSM".to_owned(), u32::MAX, u32::MAX, 255),
        ]
    );
}

#[test]
fn invalid_create_time_error_names_the_tile() {
    let db = TempDb::new("key-bad-time");
    let cache = cache(&db, "OSM");
    insert_raw(&db, "OSM#1#2#3", "yesterday");

    let err = cache.get(1, 2, 3).unwrap_err();

    assert!(
        matches!(
            &err,
            TileMapError::InvalidCreateTime { key, create_time, .. }
                if key == "OSM#1#2#3" && create_time == "yesterday"
        ),
        "{err:?}"
    );
    assert_eq!(
        err.to_string(),
        r#"invalid create_time "yesterday" for cache key "OSM#1#2#3""#
    );
}
