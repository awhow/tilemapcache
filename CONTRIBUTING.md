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

The crate denies clippy's `pedantic` and `nursery` groups, plus lints that
can panic (`unwrap_used`, `expect_used`, `indexing_slicing`, and others). See
`[lints.clippy]` in `Cargo.toml`.
