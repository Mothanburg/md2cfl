# Changelog

All notable changes to `md2cfl` will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.2.0] - 2026-12-24

### Added
- Native **macOS** (`macos-aarch64` Apple Silicon & `macos-x86_64` Intel, macOS 11+, system libraries only) and **Windows** (`windows-x86_64-msvc`, static CRT requiring no VC++ Redistributable) support with all **13 built-in rendering engines** including sandboxed QuickJS (`vega`, `vega-lite`, `geojson`, `topojson`).
- Multi-platform GitHub Actions CI (`.github/workflows/ci.yml`) and 5-target automated release pipeline (`.github/workflows/release.yml`) producing Linux GNU/musl `.tar.gz`, macOS Apple Silicon/Intel `.tar.gz`, Windows `.zip`, and unified `SHA256SUMS`.
- Zero-dependency Python 3 cross-platform tooling: `scripts/smoke-test.py` (offline `PATH=""` smoke testing across Linux, macOS, and Windows) and `scripts/package-target.py` (reproducible `.tar.gz` / `.zip` packaging with target-accurate `THIRD_PARTY_LICENSES.txt`).
- `build.rs` setting an 8 MiB main thread stack for Windows binaries and test executables to match Linux and macOS.
- Expanded `deny.toml` license/advisory audit targets to cover macOS (`aarch64-apple-darwin`, `x86_64-apple-darwin`) and Windows (`x86_64-pc-windows-msvc`).

### Changed
- Updated tri-lingual documentation (`README.md`, `README.zh-CN.md`, `README.zh-TW.md`), `docs/build-and-release.md`, `docs/architecture.md`, `CONTRIBUTING.md`, `AGENTS.md`, and `skills/md2cfl/SKILL.md` for Linux, macOS, and Windows downloads, verification, and building from source.
- Removed the Linux-only `x86_64-unknown-linux-musl` target from `rust-toolchain.toml` so macOS and Windows contributors do not auto-download Linux stdlib targets.
- Generalized `RENDERER_UNAVAILABLE` and `--help` wording from "GNU build" to "full build (compiled with the `vega` feature)".

### Fixed
- **Windows parent locking**: Replaced directory-handle `File::open(dir)?.lock()` with a canonicalized-path SHA-256 lockfile in `std::env::temp_dir()` on non-Unix platforms so concurrent sibling publishes serialize cleanly on Windows.
- **macOS symlinked ancestors**: Canonicalize the existing parent directory before verifying the output path so macOS system symlinks (`/var -> private/var`, `/tmp -> private/tmp`) no longer trigger false `OUTPUT_CONFLICT` errors while still strictly rejecting symlinked output targets and managed entries.
- **Windows verbatim paths & filenames**: Split relative manifest paths segment-by-segment (`join_rel`) to avoid `/` inside `\\?\` verbatim paths, prefixed Windows reserved device names (`CON`, `PRN`, `AUX`, `NUL`, `COM1`–`COM9`, `LPT1`–`LPT9`) during attachment sanitization, and prevented drive-letter paths (`C:\...`) from being misparsed as URI schemes.
- **Windows worker & tests**: Preserved only `SYSTEMROOT` when clearing worker environment variables on Windows, replaced Unix-only `sleep`/`sh` worker unit tests with self-invoking binary helpers, and added cross-platform directory symlink helpers in integration tests.

## [0.1.1] - 2026-12-23

### Changed
- Wrapped release archives in a single top-level directory (`md2cfl-<version>-linux-x86_64-<abi>/`) with normalized permissions (`0755`/`0644`) and consolidated third-party license texts into a single `THIRD_PARTY_LICENSES.txt`.
- Documented one-line Agent Skill installation (`npx skills add Mothanburg/md2cfl` and `gh skill install Mothanburg/md2cfl md2cfl`) and aligned links across `README.md`, `README.zh-CN.md`, and `README.zh-TW.md`.

### Fixed
- Excluded Vega / Vega-Lite notices from `musl` release archives and dropped internal `assets/SHA256SUMS` from binary packages.
- Made `skills/md2cfl/SKILL.md` self-contained without relative references to repository-only files.
- Removed unused legacy manifest checks in `src/publish.rs`.

## [0.1.0] - 2026-12-23

### Added
- Initial public open-source release of `md2cfl` under dual `MIT OR Apache-2.0` licensing.
- Offline-first single-binary Rust compiler targeting Linux x86_64 (`gnu` full build with 13 engines, `musl` static build with 9 engines).
- Embedded fonts (`Noto Sans SC` and `STIX Two Math`) for deterministic CJK and LaTeX math rasterization without system fonts.
- 13 built-in diagram, chart, and math engines: Mermaid, LaTeX Math, Graphviz DOT, D2, WaveDrom, SVG, AAFigure/Svgbob, Markmap, PlantUML, Vega, Vega-Lite, GeoJSON, and TopoJSON.
- Subcommands: `md2cfl convert`, `md2cfl check`, and `md2cfl engines` (including stdin `-` input, `--jobs` parallel worker rendering, `md2cfl.toml` configuration, and `MD2CFL_*` environment variables).
- Security hardening: isolated render worker subprocesses (120s timeout, detached stdout/stderr), SVG/QuickJS sandboxing, default asset-root containment (`--allow-outside-root`), SSRF protection on remote downloads (`--allow-private-net`), and transactional SHA-256 manifest publication (`.md2cfl.json`) with automatic rollback.
- Formal JSON Schemas (`schemas/report.v1.schema.json`, `schemas/manifest.v1.schema.json`, `schemas/engines.v1.schema.json`).
- AI Coding Agent Skill (`skills/md2cfl/SKILL.md`), `AGENTS.md`, and tri-lingual documentation (`README.md`, `README.zh-CN.md`, `README.zh-TW.md`).
- Full CommonMark 0.31.2 (652 cases) and GFM 0.29-gfm (677 cases) upstream corpus validation suite (`scripts/test-specs.sh`).
