# md2cfl

[![CI](https://github.com/Mothanburg/md2cfl/actions/workflows/ci.yml/badge.svg)](https://github.com/Mothanburg/md2cfl/actions/workflows/ci.yml)
[![Security](https://github.com/Mothanburg/md2cfl/actions/workflows/security.yml/badge.svg)](https://github.com/Mothanburg/md2cfl/actions/workflows/security.yml)
[![Release](https://img.shields.io/github/v/release/Mothanburg/md2cfl)](https://github.com/Mothanburg/md2cfl/releases)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](LICENSE-MIT)

**English** | [简体中文](README.zh-CN.md) | [繁體中文](README.zh-TW.md)

An **offline-first, zero-dependency** Rust CLI that compiles a single UTF-8 Markdown document into a self-contained **Confluence Cloud Storage XHTML** package (`page.storage.xhtml` + `attachments/` + `originals/` + `.md2cfl.json`) with **13 built-in diagram, chart, and LaTeX math renderers** and embedded fonts (`Noto Sans SC` + `STIX Two Math`).

Designed for humans, CI/CD pipelines, air-gapped environments, and **AI Coding Agents**. `md2cfl` never logs into Confluence, stores credentials, or requires Chrome, Node.js, Java, Graphviz, D2, or LaTeX on your machine.

---

## Why `md2cfl`?

| Tool | Tech Stack | Built-in Offline Diagram & Math Engines | Requires External Tools / Browser | Direct API Sync | AI Agent Friendly |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`md2cfl`** | **Rust single binary** | **13 built-in** (Mermaid, LaTeX, Graphviz, D2, PlantUML, WaveDrom, SVG, Svgbob, Markmap, Vega, Vega-Lite, GeoJSON, TopoJSON) + embedded CJK/Math fonts | **None** (runs with `PATH=""`, no network, no system fonts) | No (upload guides + MCP/REST workflows) | **Yes** (`--json`, formal JSON Schemas, `SKILL.md`, exit codes `0/1/2`) |
| `kovetskiy/mark` | Go binary | Relies on external tools / macros | Yes (for diagrams) | Yes | Partial |
| `hunyadi/md2conf` | Python / Docker | Mermaid, PlantUML, draw.io via external CLI / container | Yes | Yes | Partial |
| `confmark` | Rust | Core Markdown/GFM round-trip | — | Pull/push | Partial |
| `mozilla/markfluence` | CLI | Markdown-centric Confluence workflow | — | Yes | Yes |

### Key Highlights

- **Truly standalone across Linux, macOS, and Windows**: Prebuilt single binaries for Linux x86_64 (GNU 13 engines glibc >= 2.31, plus `musl` 9 engines static), macOS (Apple Silicon M-series & Intel, 13 engines, macOS >= 11.0), and Windows x86_64 (MSVC static CRT, 13 engines, no VC++ Redistributable required).
- **Deterministic & verified**: Validated against all **652 CommonMark 0.31.2** and **677 GFM 0.29-gfm** upstream examples (`./scripts/test-specs.sh`).
- **Safe by default**:
  - Isolated render worker subprocesses (cleared env, private tempdir, detached stdout/stderr, 120s hard timeout).
  - SVG sanitization & embedded QuickJS sandbox (256 MiB RAM limit, no filesystem/network/module APIs).
  - Local asset-root containment (`--allow-outside-root` opt-in) and SSRF protection for remote downloads (`--allow-private-net` opt-in).
  - Transactional publishing with `.md2cfl.json` SHA-256 verification, symlink rejection, and automatic rollback.
- **Built for AI Coding Agents**: Versioned JSON reports (`schemas/report.v1.schema.json`), `md2cfl check - --json` stdin validation, and a ready-to-use Agent Skill (`skills/md2cfl/SKILL.md`).

---

## Quick Start

### 1. Download a Release Archive (Linux / macOS / Windows)

Download `SHA256SUMS` and your platform archive from [GitHub Releases](https://github.com/Mothanburg/md2cfl/releases):

| Platform | Archive | Engines | Runtime Requirements |
| :--- | :--- | :---: | :--- |
| **Linux x86_64 (GNU)** | `md2cfl-<version>-linux-x86_64-gnu.tar.gz` | 13 | glibc >= 2.31 |
| **Linux x86_64 (musl)** | `md2cfl-<version>-linux-x86_64-musl.tar.gz` | 9 | Zero dynamic libraries (containers / distroless) |
| **macOS Apple Silicon** | `md2cfl-<version>-macos-aarch64.tar.gz` | 13 | macOS 11+ (M-series, system libraries only) |
| **macOS Intel** | `md2cfl-<version>-macos-x86_64.tar.gz` | 13 | macOS 11+ (system libraries only) |
| **Windows x86_64** | `md2cfl-<version>-windows-x86_64-msvc.zip` | 13 | Windows 10/11 (static CRT, no VC++ Redistributable needed) |

**Linux / macOS**:

```sh
# Linux: sha256sum --ignore-missing -c SHA256SUMS
# macOS: shasum -a 256 --ignore-missing -c SHA256SUMS
tar -xzf md2cfl-*.tar.gz
cd md2cfl-*
# macOS only (if downloaded via a web browser):
# xattr -d com.apple.quarantine ./md2cfl
./md2cfl --version
./md2cfl engines
```

**Windows (PowerShell)**:

```powershell
# Verify checksum against SHA256SUMS
Get-FileHash .\md2cfl-*-windows-x86_64-msvc.zip -Algorithm SHA256
Expand-Archive .\md2cfl-*-windows-x86_64-msvc.zip -DestinationPath .
cd .\md2cfl-*-windows-x86_64-msvc
.\md2cfl.exe --version
.\md2cfl.exe engines
```

### 2. Check & Convert a Document

```sh
# Validate without creating an output directory (fails on any warning)
md2cfl check design.md

# Convert in strict mode using 4 parallel render workers
md2cfl convert design.md --strict --jobs 4
```

This creates `design.confluence/` next to `design.md`:

```text
design.confluence/
├── page.storage.xhtml   # Confluence Cloud Storage Format XHTML
├── attachments/         # Upload every file here to the target Confluence page
├── originals/           # Local archival SVG sources (do NOT upload)
└── .md2cfl.json         # SHA-256 package manifest (keep locally)
```

---

## CLI Reference

```sh
md2cfl --version
md2cfl engines [--json]
md2cfl convert <INPUT> [OPTIONS]
md2cfl check   <INPUT> [OPTIONS]
```

`<INPUT>` can be a UTF-8 Markdown file path (UTF-8 BOM supported) or `-` to read from `stdin`.

| Option | Env Variable | `md2cfl.toml` Key | Default | Description |
| :--- | :--- | :--- | :--- | :--- |
| `-o, --output DIR` | — | `output` | `<stem>.confluence` | `convert` only. Target directory (no `..` or symlinks). |
| `--strict` | `MD2CFL_STRICT` | `strict` | `false` | `convert` only. Abort without publishing on any warning. |
| `--remote-images MODE` | `MD2CFL_REMOTE_IMAGES` | `remote_images` | `keep` | `keep` preserves remote HTTP(S) image URLs; `download` fetches them (25 MiB cap, 20s timeout, max 5 redirects). |
| `--theme THEME` | `MD2CFL_THEME` | `theme` | `default` | Mermaid theme: `default`, `neutral`, `forest`, `dark`. |
| `--scale N` | `MD2CFL_SCALE` | `scale` | `4` | Positive integer PNG rasterization scale (logical display dimensions remain unchanged). |
| `--jobs N` | `MD2CFL_JOBS` | `jobs` | `1` | Max concurrent render worker processes. |
| `--allow-outside-root` | `MD2CFL_ALLOW_OUTSIDE_ROOT` | `allow_outside_root` | `false` | Allow local assets outside the input file's directory. |
| `--allow-private-net` | `MD2CFL_ALLOW_PRIVATE_NET` | `allow_private_net` | `false` | Allow `--remote-images download` to fetch loopback/private network IPs. |
| `--config FILE` | `MD2CFL_CONFIG` | — | auto-detect | Explicit TOML config path (otherwise searches input dir then CWD for `md2cfl.toml` / `.md2cfl.toml`). |
| `-q, --quiet` | — | `quiet` | `false` | Suppress non-JSON status summary on stderr. |
| `--json` | — | — | `false` | Emit a single JSON report to stdout. |

Precedence: **CLI flags > Environment variables > Config file (`md2cfl.toml`) > Built-in defaults**.

### Example `md2cfl.toml`

```toml
# Project defaults for md2cfl
theme = "neutral"
scale = 2
jobs = 4
strict = true
remote_images = "keep"
allow_outside_root = false
allow_private_net = false
```

### Exit Codes

| Exit Code | Meaning |
| :---: | :--- |
| `0` | Conversion succeeded (with or without warnings in non-strict mode), or `check` / `engines` succeeded |
| `1` | Runtime/publish error, `--strict` blocked by warnings, or `check` failed |
| `2` | Invalid CLI arguments or malformed configuration file |

---

## Uploading to Confluence

`md2cfl` intentionally stops at generating a verified local package. Choose the upload workflow that fits your environment:

### Option A: Confluence Cloud REST API v2 (Recommended for CI & Cloud Fabric Editor)

Modern Confluence Cloud pages do not ship a free built-in Source Editor, so uploading via the REST API is the most reliable path:

```sh
export CONFLUENCE_BASE_URL="https://your-site.atlassian.net"
export CONFLUENCE_EMAIL="you@example.com"
export CONFLUENCE_API_TOKEN="your-api-token"
export PAGE_ID="123456789"
PKG="design.confluence"

# 1. Upload every attachment in attachments/ (v1 attachment endpoint is still used alongside v2 pages)
for f in "$PKG"/attachments/*; do
  [ -f "$f" ] || continue
  curl -fsS -u "$CONFLUENCE_EMAIL:$CONFLUENCE_API_TOKEN" \
    -H "X-Atlassian-Token: nocheck" \
    -F "file=@$f" \
    "$CONFLUENCE_BASE_URL/wiki/rest/api/content/$PAGE_ID/child/attachment" > /dev/null
done

# 2. Fetch current page version and title
META=$(curl -fsS -u "$CONFLUENCE_EMAIL:$CONFLUENCE_API_TOKEN" \
  "$CONFLUENCE_BASE_URL/wiki/api/v2/pages/$PAGE_ID")
TITLE=$(printf '%s' "$META" | jq -r '.title')
NEXT_VER=$(( $(printf '%s' "$META" | jq -r '.version.number') + 1 ))

# 3. Update the page body using Storage Format XHTML
jq -n \
  --arg id "$PAGE_ID" \
  --arg title "$TITLE" \
  --argjson ver "$NEXT_VER" \
  --rawfile body "$PKG/page.storage.xhtml" \
  '{
    id: $id,
    status: "current",
    title: $title,
    body: { representation: "storage", value: $body },
    version: { number: $ver, message: "Updated via md2cfl" }
  }' | curl -fsS -X PUT -u "$CONFLUENCE_EMAIL:$CONFLUENCE_API_TOKEN" \
    -H "Content-Type: application/json" \
    --data-binary @- \
    "$CONFLUENCE_BASE_URL/wiki/api/v2/pages/$PAGE_ID" > /dev/null
```

### Option B: Atlassian MCP + AI Coding Agent

Pair `md2cfl` with the official **Atlassian MCP Server** in Claude Code, Codex, or Cursor:

1. Install the bundled Agent Skill from [`skills/md2cfl/SKILL.md`](skills/md2cfl/SKILL.md):
   ```sh
   # Using Vercel Skills CLI (Claude Code, Codex, Cursor, etc.)
   npx skills add Mothanburg/md2cfl

   # Or using GitHub CLI (gh >= 2.90)
   gh skill install Mothanburg/md2cfl md2cfl
   ```
   *(Or manually copy `skills/md2cfl/` into your `.claude/skills/` or `.agents/skills/` directory.)*
2. Ask your agent:
   > *"Validate `docs/rfc.md` with `md2cfl check --json`, fix any broken diagrams or anchors, compile it with `md2cfl convert --strict --json`, then upload the attachments and `page.storage.xhtml` to Confluence page `123456789` via Atlassian MCP."*
3. The agent runs a deterministic self-healing loop:
   ```sh
   md2cfl check docs/rfc.md --json          # Inspect line/column/code and fix syntax
   md2cfl convert docs/rfc.md --strict --jobs 4 --json
   ```
   and uses `output.attachments` and `output.storage` from the JSON report to push clean Storage XHTML without relying on brittle browser renderers or hitting raw-Markdown translation bugs.

### Option C: Source Editor (Confluence Data Center / Cloud with Source Editor App)

1. Upload all files inside `attachments/` to the target Confluence page (keeping their exact filenames).
2. Open the page's **Source Editor**, paste the contents of `page.storage.xhtml`, preview, and save.
3. Keep `originals/` and `.md2cfl.json` locally (do not upload them).

> [!NOTE]
> Storage XHTML output is structurally validated against XML 1.0 and attachment cross-references, and tested against 1,329 CommonMark/GFM cases. Because Confluence Cloud editor versions evolve, always preview the rendered page in your target Confluence instance when adopting new macros or layouts.

---

## Markdown & Rendering Scope

Supports CommonMark, GFM tables, strikethrough, task lists, GitHub alerts (`NOTE`, `TIP`, `IMPORTANT`, `WARNING`, `CAUTION`), footnotes, reference links, nested lists, YAML frontmatter stripping, `<details>/<summary>` (mapped to Confluence `expand` macros), heading/explicit anchors, and sanitized HTML.

Fence language tags match the first whitespace-delimited token (case-insensitive). Unknown languages are emitted as Confluence `code` macros. Math supports `$...$`, `$$...$$`, `\(...\)`, `\[...\]`, and common AMS environments (`align`, `equation`, `matrix`, `cases`, etc.).

| Fence Tag(s) | Engine & Scope | Build |
| :--- | :--- | :---: |
| `mermaid`, `mmd` | `merman` (flowcharts, sequence, class, Gantt, etc.) | All builds |
| `math`, `tex`, `latex` | `mathra` strict parser with embedded STIX Two Math + Noto Sans SC | All builds |
| `graphviz`, `dot` | `graphviz-pure` DOT layout | All builds |
| `d2` | `d2-rs` Dagre layout (imports/external icons blocked) | All builds |
| `wavedrom` | Signal timing diagrams in JSON, JSON5, or YAML | All builds |
| `svg` | Standalone SVG (scripts, animations, and external resources blocked) | All builds |
| `aafigure`, `svgbob` | ASCII art diagrams via `svgbob` | All builds |
| `markmap` | Heading & list mind-map tree laid out via Graphviz | All builds |
| `plantuml`, `puml` | `puml` class, sequence, state diagrams (preprocessor includes blocked) | All builds |
| `vega` | Embedded Vega 6.2.0 in sandboxed QuickJS | Full builds (Linux GNU, macOS, Windows) |
| `vega-lite`, `vegalite` | Embedded Vega-Lite 6.4.1 in sandboxed QuickJS | Full builds (Linux GNU, macOS, Windows) |
| `geojson`, `topojson` | Mercator projection via embedded Vega (with single-point fallback) | Full builds (Linux GNU, macOS, Windows) |

PNG dimensions are capped at 8192 px per side and 32,000,000 total pixels (scaled proportionally if exceeded). Math formulas render with transparent backgrounds.

---

## Automation & JSON Schemas

Versioned JSON Schemas (Draft 2020-12) live in [`schemas/`](schemas/):
- [`schemas/report.v1.schema.json`](schemas/report.v1.schema.json) — `md2cfl convert --json` / `md2cfl check --json`
- [`schemas/manifest.v1.schema.json`](schemas/manifest.v1.schema.json) — `.md2cfl.json` package manifest
- [`schemas/engines.v1.schema.json`](schemas/engines.v1.schema.json) — `md2cfl engines --json`

Always branch on the stable English diagnostic `code`:

| Category | Diagnostic Codes |
| :--- | :--- |
| Document | `INPUT_INVALID`, `INVALID_XML_CHARACTER`, `ANCHOR_DUPLICATE`, `ANCHOR_NOT_FOUND`, `UNSAFE_LINK_BLOCKED` |
| Assets | `ASSET_NOT_FOUND`, `ASSET_OUTSIDE_ROOT`, `ASSET_DOWNLOAD_FAILED`, `ASSET_TOO_LARGE` |
| Rendering | `RENDERER_UNAVAILABLE`, `RENDER_FAILED`, `RENDER_TIMEOUT`, `EXTERNAL_RESOURCE_BLOCKED`, `INVALID_SVG` |
| Publishing | `OUTPUT_CONFLICT`, `MANIFEST_INVALID`, `PUBLISH_FAILED` |

---

## Security & File Safety

- **Local paths**: By default, local images and attachment links must resolve inside the input document's directory. Pass `--allow-outside-root` only for trusted documents that intentionally reference sibling or parent files.
- **Remote images**: Kept as URLs by default. When `--remote-images download` is enabled, loopback, RFC 1918 private, and link-local/cloud-metadata IPs are blocked on both initial requests and redirect hops unless `--allow-private-net` is explicitly set.
- **Transactional updates**: Re-converting into an existing `<doc>.confluence/` directory verifies every SHA-256 entry in `.md2cfl.json`, backs up old managed files, installs new files via `hard_link`, and rolls back on error. User-edited files, unmanaged collisions, symlinks, and unknown manifest versions block publishing without modifying existing files.

See [SECURITY.md](SECURITY.md) for our vulnerability disclosure policy.

---

## Building from Source

Requires Rust (pinned in `rust-toolchain.toml`) plus your platform C compiler (Linux: `gcc` and optionally `musl-gcc`; macOS: Xcode Command Line Tools; Windows: Visual Studio 2022 C++ Build Tools):

```sh
cargo build --release --locked
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

On Linux, you can also build and test the zero-dependency `musl` static target (9 engines):

```sh
rustup target add x86_64-unknown-linux-musl
cargo build --release --locked --no-default-features --target x86_64-unknown-linux-musl
cargo test --locked --no-default-features --target x86_64-unknown-linux-musl
```

For reproducible glibc 2.31-compatible release builds, isolated Bubblewrap acceptance, and benchmarks, see [docs/build-and-release.md](docs/build-and-release.md). For architecture details, see [docs/architecture.md](docs/architecture.md). For CommonMark + GFM validation results, see [docs/markdown-validation.md](docs/markdown-validation.md).

Examples:
- [examples/example.md](examples/example.md) — Core Markdown, tables, lists, Mermaid, math, and images
- [examples/diagrams.md](examples/diagrams.md) — All 13 built-in diagram and chart renderers
- [examples/complex.md](examples/complex.md) — Full CJK handbook stress test (45 anchors, 46 jumps, all 13 renderers)

---

## License

`md2cfl` is dual-licensed under **MIT OR Apache-2.0** ([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)).

Embedded fonts (`SIL OFL 1.1`), Vega/Vega-Lite (`BSD-3-Clause`), and Rust dependencies (including weak-copyleft crates under `EPL-2.0` and `MPL-2.0`) are documented in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). Please retain license and notice files when redistributing binaries.
