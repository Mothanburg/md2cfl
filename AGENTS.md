# AGENTS.md

Guidance for AI coding agents and contributors working in the `md2cfl` repository.

## Project Overview

`md2cfl` is an offline-first Rust CLI that compiles a single UTF-8 Markdown document into a Confluence Cloud Storage Format package (`page.storage.xhtml`, `attachments/`, `originals/`, `.md2cfl.json`) using 13 embedded diagram and math renderers and embedded fonts (`Noto Sans SC` + `STIX Two Math`).

`md2cfl` intentionally does **not** talk to Confluence APIs or store credentials.

## Architecture Map

- `build.rs` — Sets an 8 MiB main thread stack on Windows binaries/tests to match Linux and macOS.
- `src/main.rs` & `src/lib.rs` — Binary entry point, worker dispatch (`MD2CFL_WORKER=1 --__render`), and top-level pipeline.
- `src/cli.rs` & `src/config.rs` — English-only `clap` CLI (`convert`, `check`, `engines`), `MD2CFL_*` env vars, and zero-dependency `md2cfl.toml` loader.
- `src/diagnostics.rs` — Versioned JSON (`schemas/report.v1.schema.json`) and plain-text diagnostics.
- `src/document.rs` — XML 1.0 character sanitization, YAML frontmatter stripping, LaTeX delimiter extraction, and Comrak CommonMark/GFM parsing.
- `src/document/specs.rs` — Opt-in CommonMark (652) + GFM (677) upstream spec corpus audit (`scripts/test-specs.sh`).
- `src/assets.rs` — Asset-root sandbox, SSRF-safe remote download, deduplication, aligned SVG/PNG naming, and optional parallel pre-rendering (`--jobs`).
- `src/storage.rs` — HTML DOM sanitization and Confluence Storage XHTML emission.
- `src/publish.rs` — XML attachment cross-check, symlink protection, serialized parent lock, SHA-256 `.md2cfl.json` manifest verification, and rollback.
- `src/render/` — Registry (`registry.rs`), 13 render engines (`mod.rs`, `markmap.rs`, `vega.rs`), SVG sanitizer + `resvg` rasterizer (`raster.rs`), and isolated 120s-timeout subprocess runner (`worker.rs`).
- `schemas/` — JSON Schemas (`report.v1`, `manifest.v1`, `engines.v1`).
- `skills/md2cfl/SKILL.md` — Agent Skill for end users running `md2cfl`.

## Invariants (Do Not Break)

1. **English-only CLI & diagnostics**: All CLI help, errors, and diagnostic messages must remain English. CJK rendering inside Markdown/diagrams/formulas must remain fully functional.
2. **Offline-by-default & zero external binaries**: Conversion and `cargo test` must succeed with `PATH=""` and no network access (remote download tests use local loopback with `--allow-private-net`).
3. **Structured errors**: Never classify error codes by matching localized human messages; use `RenderError` variants.
4. **Schema stability**: Any change to JSON reports, `engines --json`, or `.md2cfl.json` must stay backward-compatible within `schema_version: 1` and stay in sync with `schemas/*.json`.
5. **Security boundaries**:
   - Local files outside the input root require `--allow-outside-root`.
   - Remote downloads to private/loopback/link-local IPs require `--allow-private-net`.
   - Diagrams/SVGs must never load external URLs, scripts, or local includes.
   - `publish.rs` must never overwrite unmanaged or user-edited files.
6. **License compliance**: Do not add GPL/AGPL/SSPL crates (`graphviz-pure-*` is `EPL-2.0`). Keep `deny.toml` and `THIRD_PARTY_NOTICES.md` accurate.

## Verification Commands

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo clippy --locked --no-default-features --all-targets -- -D warnings
cargo test --locked
cargo test --locked --no-default-features --target x86_64-unknown-linux-musl
python3 scripts/smoke-test.py --binary target/debug/md2cfl
./scripts/test-specs.sh
```
