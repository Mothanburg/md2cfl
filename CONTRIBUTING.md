# Contributing to `md2cfl`

Thank you for your interest in contributing to `md2cfl`!

## Development Prerequisites

- Linux x86_64
- Rust toolchain pinned by `rust-toolchain.toml` (`rustup` installs it automatically)
- C compiler (`gcc`) and `musl-gcc` (for testing the static musl build)
- `jq`, `curl`, `sha256sum` (for spec audit and packaging scripts)

## Local Workflow

1. Fork the repository and create a feature branch from `main`.
2. Make focused changes with accompanying unit and integration tests.
3. Keep all CLI output, diagnostics, and source comments in English.
4. Run the full verification suite before opening a pull request:

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo clippy --locked --no-default-features --all-targets -- -D warnings
cargo test --locked
cargo test --locked --no-default-features --target x86_64-unknown-linux-musl
```

If your changes affect Markdown parsing, HTML sanitization, or Storage XHTML output, also run the full CommonMark + GFM corpus validation:

```sh
./scripts/test-specs.sh
```

## Dependency & License Policy

`md2cfl` is dual-licensed under `MIT OR Apache-2.0`, and includes weak-copyleft rendering crates under `EPL-2.0` (`graphviz-pure-*`) and `MPL-2.0` (`d2-rs-*`).

- Do **not** add dependencies licensed under `GPL`, `AGPL`, `LGPL`, or `SSPL`.
- Keep `deny.toml` and `THIRD_PARTY_NOTICES.md` up to date if dependencies or embedded assets change.
- Run `cargo deny check` if `cargo-deny` is installed.

## Pull Request Guidelines

- Explain the motivation and link any related issue.
- Update `schemas/*.json` and `README*.md` if you change CLI options, diagnostic codes, or JSON output fields.
- Keep `CHANGELOG.md` updated for user-visible changes.
- All contributions are submitted under `MIT OR Apache-2.0`.
