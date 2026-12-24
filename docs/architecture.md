# Architecture

`md2cfl` compiles a single UTF-8 Markdown document into a verified Confluence Cloud Storage XHTML package in five deterministic stages:

```mermaid
flowchart LR
    A["CLI & Config\n(cli.rs, config.rs)"] --> B["Markdown Preprocess & Parse\n(document.rs)"]
    B --> C["Parallel Subprocess Rendering\n(assets.rs, render/worker.rs)"]
    C --> D["HTML Sanitize & Storage Emit\n(storage.rs)"]
    D --> E["Verify, Lock & Transactional Publish\n(publish.rs)"]
```

## 1. CLI & Configuration (`src/cli.rs`, `src/config.rs`)
- Resolves options with precedence `CLI flags > MD2CFL_* env vars > md2cfl.toml > built-in defaults`.
- Supports file paths and `-` (stdin) for both `convert` and `check`, plus `md2cfl engines [--json]` for capability discovery.
- Uses a strict built-in flat TOML parser so configuration requires zero additional crate dependencies.

## 2. Document Parsing (`src/document.rs`)
- Strips UTF-8 BOM, normalizes line endings, and replaces disallowed XML 1.0 control characters with U+FFFD while recording exact line/column warnings.
- Strips leading YAML frontmatter (`---\n...\n---`) only when the body parses as a non-empty YAML mapping, preserving line offsets with blank newlines.
- Extracts `\(...\)`, `\[...\]`, and AMS environments (`align`, `equation`, `matrix`, `cases`, etc.) outside code spans, code blocks, HTML blocks, and link destinations.
- Parses CommonMark + GFM (tables, strikethrough, autolinks, alerts, task lists, footnotes, `$...$`/`$$...$$` math) via `comrak` and replaces fenced/math blocks with unique opaque placeholders (`data-md2cfl-block`).

## 3. Isolated Rendering & Asset Resolution (`src/render/`, `src/assets.rs`)
- Unique diagram/math blocks can be pre-rendered concurrently via `std::thread::scope` (`--jobs N`) while preserving deterministic numbering (`mermaid_001.png`, etc.) and diagnostic order.
- Each unique render runs in an isolated child process (`MD2CFL_WORKER=1 --__render`) with:
  - Cleared environment (`env_clear()`, preserving only `SYSTEMROOT` on Windows), private temporary directory, detached `stdout`/`stderr`, and a 120-second hard timeout.
  - Binary protocol written to a parent-owned response file (`response`) inside the temporary directory so accidental stdout logs from upstream crates cannot corrupt output.
  - Embedded `Noto Sans SC` and `STIX Two Math` fonts cached via `LazyLock<ttf_parser::Face>` and resolved with fallback so both CJK and math glyphs rasterize deterministically in `resvg`.
  - Embedded QuickJS sandbox for Vega/Vega-Lite/GeoJSON/TopoJSON (256 MiB memory cap, 4 MiB stack cap, no filesystem/network/module loader APIs; `build.rs` sets an 8 MiB main thread stack on Windows to match Linux/macOS).
- Local asset resolution enforces input-root containment by default (`ASSET_OUTSIDE_ROOT` unless `--allow-outside-root` is set).
- Optional remote image downloads (`--remote-images download`) enforce a 25 MiB limit, 20s timeout, 5-redirect cap, and SSRF IP filtering on every hop unless `--allow-private-net` is set.

## 4. Storage XHTML Translation (`src/storage.rs`)
- Indexes explicit HTML `id` / `<a name>` anchors, footnote anchors, and heading slugs; detects duplicates and broken `#fragment` links.
- Rebuilds HTML through an explicit allowlist of tags and attributes; strips scripts, inline styles, event handlers, forms, and untrusted `ac:`/`ri:` tags.
- Translates code blocks, GitHub alerts, `<details>/<summary>`, task lists, attachments, and images into Confluence Cloud Storage Format (`ac:*` / `ri:*`).

## 5. Transactional Publication (`src/publish.rs`)
- Validates generated `page.storage.xhtml` as well-formed XML and asserts that `<ri:attachment>` filenames exactly match `attachments/`.
- Stages the new package and `.md2cfl.json` SHA-256 manifest in a sibling temporary directory under the canonicalized parent directory, acquires a blocking parent lock (directory fd lock on Unix, canonical-path-hashed lockfile in the system temp dir on Windows) for the sub-millisecond swap, rejects symlinks at the target and inside the package, verifies existing managed files before replacement, installs via `hard_link` (preventing silent overwrites), and rolls back automatically on error.
