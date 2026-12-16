# TileMapCache

Store map tiles in a SQLite database with a configurable time-to-live.
Uses the same database format as Python's
[TileMapBase](https://github.com/MatthewDaws/TileMapBase), so the two can
share one cache file.

The crate has two parts:

- **A library** (`tilemapcache`) that fetches raster map tiles over HTTP and
  caches them in SQLite.
- **A command-line tool** for fetching, listing and viewing cached tiles.

## Library

### Installation

The crate is not on crates.io yet. Add it as a git dependency:

```toml
[dependencies]
tilemapcache = { git = "https://github.com/awhow/tilemapcache" }
chrono = "0.4"
reqwest = "0.12"
tokio = { version = "1", features = ["full"] }
```

### Usage

```rust
use chrono::Duration;
use reqwest::Client;
use tilemapcache::{TileMapCache, TileMapSource};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = TileMapSource {
        name: "CARTO Light".into(),
        url_template: "https://basemaps.cartocdn.com/rastertiles/light_all/{zoom}/{x}/{y}.png"
            .into(),
        tile_size: 256,
    };

    // Opens the database, creating it and any parent directories if needed.
    let cache = TileMapCache::open("tiles.db", source, Duration::days(30))?;

    // Many tile servers require an identifying User-Agent.
    let client = Client::builder().user_agent("my-app/0.1").build()?;

    // Returns the cached tile if it is younger than the TTL,
    // otherwise downloads it and stores it in the cache.
    let png: Vec<u8> = cache.fetch_tile(&client, 0, 0, 0).await?;
    println!("{} bytes", png.len());

    Ok(())
}
```

### API overview

| Item | Description |
| --- | --- |
| `TileMapSource` | A tile server: a `name` (used in cache keys), a `url_template` containing `{x}`, `{y}` and `{zoom}`, and the `tile_size` in pixels. |
| `TileMapCache::open(path, source, ttl)` | Opens or creates the cache database. |
| `TileMapCache::fetch_tile(&client, x, y, zoom)` | Returns a tile from the cache, downloading it on a miss or when it has expired. |
| `TileMapCache::get(x, y, zoom)` | Returns a cached tile, or `None` if it is missing or expired. Never touches the network. |
| `TileMapCache::source()` | Returns the cache's `TileMapSource`. |
| `TileMapCache::path()` | Returns the database file path. |
| `TileMapCache::prune()` | Deletes this source's expired tiles and returns how many were removed. |
| `TileMapCache::list()` | Lists every cached tile for this source as `TileInfo` (coordinates, size, creation time). |
| `TileMapError` | The error type for all fallible operations. |

Source names must not contain `#`, which separates the parts of a cache key:
`TileMapCache::open` rejects them, and a cache's source cannot be changed
after it is opened.

`TileMapCache` is `Send` and `Sync`: share it between tasks with an `Arc`,
and pass the future from `fetch_tile` to `tokio::spawn`.

### Known limitations

- Expired tiles are skipped when read but stay in the database until they
  are fetched again or removed with `prune()`. Pruning frees space for new
  tiles but does not shrink the database file.

## Command-line tool

The CLI uses the CARTO Light basemap with a 30-day TTL.

```console
$ cargo install --path .

# Download a tile (or read it from the cache) and save it
$ tilemapcache fetch -x 4093 -y 2723 -z 13 -o tile.png

# List cached tiles
$ tilemapcache list

# Open a tile in the default image viewer, fetching it if needed
$ tilemapcache show -x 4093 -y 2723 -z 13

# Print the cache database path
$ tilemapcache path

# Delete expired tiles
$ tilemapcache prune
```

Use `--cache <PATH>` before the subcommand to use a different database file.
By default the cache lives in the platform cache directory:

| Platform | Default path |
| --- | --- |
| Linux | `$XDG_CACHE_HOME/tile-map-cache/tilemapbase.db` (usually `~/.cache/...`) |
| macOS | `~/Library/Caches/com.example.tile-map-cache/tilemapbase.db` |
| Windows | `%LOCALAPPDATA%\example\tile-map-cache\cache\tilemapbase.db` |

## Cache format

Tiles are stored in a single table:

```sql
CREATE TABLE IF NOT EXISTS cache (
    request     STRING UNIQUE,
    data        BLOB,
    create_time STRING
);
```

- `request` is the key `{source name}#{x}#{y}#{zoom}`, for example
  `CARTO Light#4093#2723#13`.
- `data` holds the raw image bytes exactly as the server returned them.
- `create_time` is the time the tile was stored, formatted as
  `YYYY-MM-DDTHH:MM:SS`.

> **Note:** `create_time` is **local time** with no timezone, not UTC. This
> matches TileMapBase, which stores Python's `datetime.now()`, so tiles written
> by either program expire correctly in the other. A consequence is that a
> cache file shared between machines in different timezones will see tiles as
> older or newer than they really are.
