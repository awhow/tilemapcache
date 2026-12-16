# Contributing

## Development

```console
$ cargo build
$ cargo fmt --check
$ cargo clippy --all-targets -- -D warnings
$ cargo test
```

CI runs the format, clippy and test checks on every push and pull request
to `master`.

The TileMapBase compatibility tests only catch timezone bugs when run in a
timezone other than UTC, so CI runs them with `TZ=America/Chicago`. To do the
same locally:

```console
$ TZ=America/Chicago cargo test
```

The crate denies clippy's `pedantic` and `nursery` groups, plus lints that
can panic (`unwrap_used`, `expect_used`, `indexing_slicing`, and others). See
`[lints.clippy]` in `Cargo.toml`.
