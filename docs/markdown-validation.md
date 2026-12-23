# Markdown Compatibility & Upstream Corpus Validation

`md2cfl` includes an opt-in upstream corpus test suite (`scripts/test-specs.sh`) that downloads and validates **all 1,329 examples** from the official CommonMark and GitHub Flavored Markdown specifications without filtering or skipping cases.

## Upstream Corpora

| Specification | Total Cases | Description |
| :--- | :---: | :--- |
| [CommonMark 0.31.2](https://spec.commonmark.org/0.31.2/spec.json) | 652 | Complete official JSON test corpus |
| [GitHub Flavored Markdown 0.29-gfm](https://github.github.com/gfm/) | 677 | Extracted directly from official spec HTML (`div.example`) |

## What Is Checked Per Example

1. **HTML parity measurement** (prior to `md2cfl`'s math extraction, HTML allowlist sanitization, and Storage translation):
   - **Standard spec config**: `comrak` configured to match each specification's defaults (GFM adds tables, strikethrough, tasklists, autolinks, and tagfilter).
   - **Product config**: `Document::options()` (with `sourcepos` and `tasklist_classes` disabled for byte comparison).
2. **End-to-end CLI verification**:
   - Runs `md2cfl convert input.md --json` in a clean temporary directory with a cleared environment.
   - Verifies exit code `0`, zero errors, well-formed XML when wrapped with `ac:`/`ri:` namespaces, and that every `<ri:attachment>` file exists under `attachments/`.
   - Runs `md2cfl convert input.md --strict --json -o strict`: requires byte-identical `page.storage.xhtml` when warnings == 0, or exit code `1` with `output: null` and no directory created when warnings > 0.
   - Asserts that no unexpected diagnostics occur (only `ASSET_NOT_FOUND`, `ANCHOR_NOT_FOUND`, or `UNSAFE_LINK_BLOCKED` are expected from standalone spec snippets referencing nonexistent files/anchors or `javascript:` examples).

## Reproducing Locally

Requires Rust, `curl`, `sha256sum`, and `jq`:

```sh
./scripts/test-specs.sh
./scripts/test-specs.sh --strict
jq '.gfm[] | select(.standard.exact == false)' target/specs/report.json
```

Outputs:
- `target/specs/report.json` — per-example diff and diagnostic details
- `target/specs/summary.json` — aggregate pass/diff counts

Note that official spec expectations target HTML rather than Confluence Storage Format; visual verification in a real Confluence Cloud instance remains recommended when adopting new macro structures.
