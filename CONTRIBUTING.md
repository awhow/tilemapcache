# Contributing

## Development

```console
$ cargo build
$ cargo clippy --all-targets
$ cargo test
```

The crate denies clippy's `pedantic` and `nursery` groups, plus lints that
can panic (`unwrap_used`, `expect_used`, `indexing_slicing`, and others). See
`[lints.clippy]` in `Cargo.toml`.
