# Changelog

All notable changes to `md2cfl` will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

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
