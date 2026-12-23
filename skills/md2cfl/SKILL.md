---
name: md2cfl
description: Compile and validate a Markdown document (with diagrams, LaTeX math, tables, tasks, alerts, and attachments) into a Confluence Cloud Storage XHTML package completely offline using `md2cfl`, then guide or pair with Atlassian MCP / REST API upload.
---

# md2cfl Agent Skill

Use `md2cfl` whenever a user asks to convert, validate, or prepare a Markdown document for Confluence Cloud—especially when the document contains Mermaid, PlantUML, D2, Graphviz, Vega/Vega-Lite, GeoJSON/TopoJSON, WaveDrom, Markmap, ASCII diagrams, inline SVG, or LaTeX math.

`md2cfl` is **offline-first** and never logs into Confluence itself. It produces a verified, self-contained directory (`<doc>.confluence/`) containing:
- `page.storage.xhtml` — Confluence Cloud Storage Format XHTML fragment
- `attachments/` — rasterized PNGs and referenced local/downloaded attachments (upload these to the page)
- `originals/` — original SVG sources for local archival (do **not** upload to Confluence)
- `.md2cfl.json` — SHA-256 package manifest for safe idempotent re-runs

## Workflow

### 1. Inspect available renderers (once per session)

```sh
md2cfl engines --json
```

Check `engines[].available`. If `vega`, `vega-lite`, `geojson`, or `topojson` are `false`, you are running a build compiled without the `vega` feature (such as the Linux `musl` static build with 9 engines); switch to a full build (Linux GNU, macOS, or Windows) if those 4 chart types are needed.

### 2. Validate Markdown and self-heal diagnostics

Always run `check --json` before publishing:

```sh
md2cfl check path/to/doc.md --json
```

Or validate a drafted document from stdin without touching disk:

```sh
cat draft.md | md2cfl check - --json
```

Inspect `status` and `diagnostics[]` in the v1 JSON report:
- `exit 0` and `"status": "success"` -> clean, ready to convert.
- `exit 1` -> inspect each item in `diagnostics[]` using `code`, `line`, `column`, `kind`, and `message`:
  - `RENDER_FAILED` / `INVALID_SVG`: fix syntax in the fenced block or LaTeX expression at `line`.
  - `ANCHOR_NOT_FOUND` / `ANCHOR_DUPLICATE`: fix broken `#fragment` links or duplicate `id` attributes.
  - `ASSET_NOT_FOUND`: fix missing relative image/attachment paths.
  - `ASSET_OUTSIDE_ROOT`: move referenced files inside the document directory, or pass `--allow-outside-root` only if the user explicitly intends to attach files outside the directory.
  - `EXTERNAL_RESOURCE_BLOCKED`: replace remote/file imports in diagrams with inline data; for remote images, keep default `--remote-images keep` or pass `--allow-private-net` only for trusted internal hosts.
  - `RENDERER_UNAVAILABLE`: switch to a full build (compiled with the `vega` feature) or rewrite the diagram using an available engine.

Repeat `md2cfl check --json` until `status == "success"`.

### 3. Build the verified Confluence package

```sh
md2cfl convert path/to/doc.md --strict --jobs 4 --json
```

Useful options:
- `-o <DIR>` — custom output directory (must not contain `..` or symlinks)
- `--theme default|neutral|forest|dark` — Mermaid theme
- `--scale N` — PNG rasterization scale (default `4`)
- `--remote-images keep|download` — keep remote `http(s)` image URLs or download into `attachments/`

On success (`exit 0`), `output.directory`, `output.storage`, and `output.attachments` list the exact files to upload.

### 4. Publish to Confluence (via Atlassian MCP or REST API)

Because `md2cfl` does not connect to Confluence directly:
- **If an Atlassian MCP server is available**:
  1. Upload every file in `output.attachments` to the target Confluence page using the exact filename (basename inside `attachments/`).
  2. Read `<output.directory>/page.storage.xhtml` and update/create the page body with `representation = "storage"`.
  3. If `page.storage.xhtml` exceeds the MCP tool payload limit, fall back to the Confluence Cloud REST API v2 (`PUT /wiki/api/v2/pages/{pageId}` with `body.representation = "storage"`) and v1 attachment upload endpoint (`POST /wiki/rest/api/content/{pageId}/child/attachment`).
- **If no MCP server is configured**:
  - Give the user the generated `<output.directory>` path and explain how to upload every file in `attachments/` (keeping exact filenames) and update the page body with `page.storage.xhtml` via Confluence REST API v2 or Source Editor.

## Safety Rules

- Never upload `originals/` or `.md2cfl.json` to Confluence.
- Do not bypass `--strict` unless the user explicitly accepts fallback warnings.
- Do not enable `--allow-outside-root` or `--allow-private-net` on untrusted Markdown inputs.
- If `OUTPUT_CONFLICT` occurs, do **not** delete user-modified files—convert into a fresh directory with `-o`.
