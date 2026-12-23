# Third-Party Notices

`md2cfl` itself is dual-licensed under **MIT OR Apache-2.0** (see `LICENSE-MIT` and `LICENSE-APACHE`).

Release archives include a consolidated `THIRD_PARTY_LICENSES.txt` containing full license texts for the embedded fonts, JavaScript bundles (GNU build only), and resolved Rust dependencies for that target. Rust crate versions are locked in `Cargo.lock`, and `THIRD_PARTY_LICENSES.txt` lists each resolved dependency, its version, SPDX license expression, upstream source archive URL, and upstream license/notice files (including build-time dependencies).

## Embedded Fonts and JavaScript Bundles

| Asset | Upstream Source | License |
| :--- | :--- | :--- |
| `assets/fonts/notosanssc.ttf` | [Noto Sans SC 2.004](https://github.com/google/fonts/tree/main/ofl/notosanssc), instantiated at `wght=400` via FontTools `varLib.instancer` | SIL OFL 1.1 (`assets/licenses/notosanssc.txt`) |
| `assets/fonts/stixtwomath.ttf` | [STIX Two Math 2.120](https://github.com/google/fonts/tree/main/ofl/stixtwomath) | SIL OFL 1.1 (`assets/licenses/stixtwomath.txt`) |
| `assets/vega/vega.min.js` | [Vega 6.2.0](https://cdn.jsdelivr.net/npm/vega@6.2.0/build/vega.min.js) (GNU build / `vega` feature only) | BSD-3-Clause (`assets/licenses/vega.txt`) |
| `assets/vega/vega-lite.min.js` | [Vega-Lite 6.4.1](https://cdn.jsdelivr.net/npm/vega-lite@6.4.1/build/vega-lite.min.js) (GNU build / `vega` feature only) | BSD-3-Clause (`assets/licenses/vega-lite.txt`) |

Notes on embedded fonts:
- Original Noto Sans SC variable font SHA-256: `a3041811a78c361b1de50f953c805e0244951c21c5bd412f7232ef0d899af0da`.
- Embedded asset checksums are tracked in `assets/SHA256SUMS`.
- Both fonts remain licensed under SIL OFL 1.1 and must not be sold by themselves. Neither embedded file uses the upstream Reserved Font Names (`Source` / `TM Math`).
- WaveDrom's optional Helvetica font feature is disabled.

## Major Rust Dependencies

| Role | Crates | Upstream License(s) |
| :--- | :--- | :--- |
| Markdown & HTML | `comrak`, `scraper`, `html5ever` | BSD-2-Clause, ISC, MIT OR Apache-2.0 |
| XML | `quick-xml`, `roxmltree` | MIT, MIT OR Apache-2.0 |
| Fonts & Rasterization | `ttf-parser`, `resvg`, `tiny-skia`, `image` | MIT OR Apache-2.0, BSD-3-Clause |
| Mermaid & LaTeX Math | `merman`, `mathra` | MIT OR Apache-2.0 (`mathra` also embeds OFL-1.1 fonts) |
| Graphviz DOT & Markmap | `graphviz-pure-*` (`parser`, `layout`, `render`, `core`, `geom`) | **EPL-2.0** (some crates also include MIT) |
| D2 Diagrams | `d2-rs-*` (`core`, `language`, `layout`, `render`, and transitive crates) | **MPL-2.0** |
| WaveDrom, ASCII, PlantUML | `wavedrom`, `svgbob`, `puml` | MIT OR Apache-2.0, Apache-2.0, MIT |
| Embedded JS Engine | `rquickjs`, QuickJS (`vega` feature only) | MIT |
| HTTP Downloads | `reqwest`, `rustls`, `webpki-roots` | MIT OR Apache-2.0, ISC, CDLA-Permissive-2.0 |

## Weak Copyleft Source Availability (`EPL-2.0` and `MPL-2.0`)

`md2cfl` uses unmodified upstream crates published on crates.io, including weak-copyleft components under `EPL-2.0` (`graphviz-pure-*`) and `MPL-2.0` (`d2-rs-*`, `cssparser`, `selectors`, etc.). Corresponding upstream source code for every version is available directly from crates.io via the exact versioned URLs listed in `THIRD_PARTY_LICENSES.txt` and `Cargo.lock` (for example, `https://crates.io/api/v1/crates/<name>/<version>/download`).

When redistributing source or binary archives, retain `LICENSE-MIT`, `LICENSE-APACHE`, `THIRD_PARTY_NOTICES.md`, and `THIRD_PARTY_LICENSES.txt`.
