# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.3.1] - 2026-12-15

### Changed

- The CLI's default cache folder is now named `tilemapcache` on every
  platform: `~/.cache/tilemapcache/` on Linux,
  `~/Library/Caches/tilemapcache/` on macOS and
  `%LOCALAPPDATA%\tilemapcache\cache\` on Windows. It used a placeholder
  organization (`com.example`) and the name `tile-map-cache`. An existing
  cache in the old folder is not moved; move it by hand or pass `--cache`.
- The `show` command's help says what it does: open the tile in the default
  image viewer, fetching it if needed. The `path` command's help is clearer.

## [0.3.0] - 2026-12-15

### Added

- `--version` flag for the CLI.
- `TileMapCache::prune()` and a `prune` CLI command, which delete the
  source's expired tiles.

### Changed

- **Breaking:** `TileMapCache::source` is now private, so the source cannot
  be changed after `open` checks it. Use the new `TileMapCache::source()`
  to read it.
- **Breaking:** `TileMapCache::open` rejects a source name containing `#`
  with the new `TileMapError::InvalidSourceName`, since the tiles' keys
  could not be read back. Writing a tile also refuses such a name, as a
  safeguard.
- **Breaking:** `TileMapError::InvalidCreateTime` is now a struct variant
  carrying the cache key and the bad `create_time`, and is no longer created
  from `chrono::ParseError` with `?`.
- The CLI calls itself `tilemapcache` (the binary's name) in `--version`
  and help output, instead of `tile-map-cache`.

### Fixed

- `TileMapCache::list()` matches the source name exactly. Before, `_` and `%`
  in the name acted as wildcards, so it could list another source's tiles.
- `TileMapCache::list()` fails with the new `TileMapError::InvalidKey`, naming
  the key, when a cache key is not `name#x#y#zoom`. Before, it listed the tile
  as x=0, y=0, zoom=0.

## [0.2.0] - 2026-12-15

### Added

- README covering library usage, the CLI and the cache format.
- This changelog.
- CONTRIBUTING.md with build, lint and test instructions.
- Dual MIT / Apache-2.0 license (`LICENSE-MIT`, `LICENSE-APACHE`).
- GitHub Actions CI running `cargo fmt`, `cargo clippy` and `cargo test` on
  Linux with stable Rust.
- `TileMapCache::path()`, returning the database file path.
- Tests checking compatibility with TileMapBase's cache format. CI runs the
  tests in a non-UTC timezone so timezone bugs are not hidden.

### Changed

- **Breaking:** `TileMapCache::db` is now private. Use `TileMapCache::path()`
  to get the database path.

### Fixed

- `TileMapCache` is now `Send` and `Sync`, and the future returned by
  `fetch_tile` is `Send`, so it can be used with `tokio::spawn`. The
  connection is now behind a mutex, which is never held across an `.await`.
- `create_time` is now written and read as local time instead of UTC, to match
  TileMapBase. Previously tiles shared with TileMapBase expired early or late
  by the local UTC offset. Tiles already written as UTC by earlier versions
  will be off by the same offset until they are fetched again.

## [0.1.0] - 2026-10-02

First version.

### Added

- `TileMapCache`: a SQLite tile cache with a configurable TTL, using the same
  database format as Python's TileMapBase.
- `TileMapSource`, describing a tile server by name, URL template and tile
  size. It derives `Clone`.
- `TileMapCache::fetch_tile`, an async method that downloads tiles with
  `reqwest` on a cache miss or after expiry.
- `TileMapCache::get` and `TileMapCache::list` for reading the cache.
- `TileMapError` error type.
- `tilemapcache` CLI with `fetch`, `list`, `show` and `path` commands, using
  the CARTO Light basemap.

### Changed

- Downgraded `rusqlite` to 0.32 so it can be used alongside `sqlx` 0.8.

### Known issues

- The future returned by `fetch_tile` is not `Send`, so
  `cargo clippy --all-targets` fails on `clippy::future_not_send`.

[Unreleased]: https://github.com/awhow/tilemapcache/compare/v0.3.1...HEAD
[0.3.1]: https://github.com/awhow/tilemapcache/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/awhow/tilemapcache/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/awhow/tilemapcache/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/awhow/tilemapcache/releases/tag/v0.1.0
