# Build, Packaging, and Release Guide

## Design Notes on Embedded Engines

- **Vega / Vega-Lite / GeoJSON / TopoJSON (full builds)**: Uses embedded QuickJS (`rquickjs`) with bundled Vega 6.2.0 and Vega-Lite 6.4.1. Only JSON specs cross the boundary; text metrics use the cached embedded `Noto Sans SC` font, and no filesystem, timer, module loader, or network APIs exist in the JS context. Enabled by default on Linux GNU, macOS, and Windows; disabled on the `musl` static build via `--no-default-features`.
- **D2**: Compiles IR in-process without file import callbacks and lays out graphs with Dagre.
- **PlantUML**: Uses `puml` with CLI and URL include features disabled; input checks reject preprocessor directives and file includes.
- **Mermaid**: Uses `merman` with `parity-svg` and `SvgPipeline::resvg_safe()`.
- **glibc compatibility**: Release Linux GNU builds link against a private Debian 11 sysroot (`scripts/sysroot.sh` + `scripts/gnu-linker`) so binaries remain compatible with glibc >= 2.31 across Linux distributions.
- **macOS deployment target**: Release macOS builds set `MACOSX_DEPLOYMENT_TARGET=11.0` and verify via `otool -L` that only `/usr/lib/` and `/System/Library/` dynamic libraries are linked.
- **Windows standalone binary**: Release Windows builds compile with `CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS="-C target-feature=+crt-static"` (verified via `dumpbin /dependents` to have no dynamic `VCRUNTIME`/`MSVCP` dependency) and configure an 8 MiB main thread stack in `build.rs` to match Linux/macOS for QuickJS and large documents.

## Multi-Platform Release Matrix (GitHub Actions)

Tagging `v*` triggers `.github/workflows/release.yml`, which builds, verifies, smoke-tests (`scripts/smoke-test.py`), and packages (`scripts/package-target.py`) all five targets:
- `md2cfl-<version>-linux-x86_64-gnu.tar.gz` (`ubuntu-latest`, 13 engines, glibc <= 2.31)
- `md2cfl-<version>-linux-x86_64-musl.tar.gz` (`ubuntu-latest`, 9 engines, static ELF)
- `md2cfl-<version>-macos-aarch64.tar.gz` (`macos-15-intel` Universal SDK cross-build, 13 engines, macOS >= 11.0, ad-hoc signed arm64 Mach-O)
- `md2cfl-<version>-macos-x86_64.tar.gz` (`macos-15-intel`, 13 engines, macOS >= 11.0)
- `md2cfl-<version>-windows-x86_64-msvc.zip` (`windows-latest`, 13 engines, static CRT)
- Unified `SHA256SUMS`

Each archive extracts into a single top-level directory (`md2cfl-<version>-<platform>/`) containing `md2cfl` (or `md2cfl.exe`), `README.md`, `LICENSE-MIT`, `LICENSE-APACHE`, `THIRD_PARTY_NOTICES.md`, and a generated `THIRD_PARTY_LICENSES.txt` (embedded font/JS licenses for that build plus every resolved crate's license and upstream crates.io source URL).

## Reproducing Dual Linux x86_64 Releases Locally

Run from the repository root on Linux x86_64. Required tools: `rustup`, `gcc`, `musl-gcc`, `python3`, `curl`, `dpkg-deb`, `jq`, `readelf`, GNU `time`, `sha256sum`, and `bwrap` (Bubblewrap with user namespaces for offline acceptance).

```sh
./scripts/sysroot.sh "$PWD/target/debian11"
export GLIBC_SYSROOT="$PWD/target/debian11/root"
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER="$PWD/scripts/gnu-linker"
cargo build --release --locked --target x86_64-unknown-linux-gnu
unset CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER
cargo build --release --locked --no-default-features --target x86_64-unknown-linux-musl
./scripts/acceptance.sh
./scripts/benchmark.sh
./scripts/package.sh
```

Release archives for Linux are written to `dist/`:
- `md2cfl-<version>-linux-x86_64-gnu.tar.gz`
- `md2cfl-<version>-linux-x86_64-musl.tar.gz`
- `SHA256SUMS`

## Offline Acceptance Verification

`scripts/acceptance.sh` executes both release binaries inside a Bubblewrap sandbox (`bwrap --unshare-all --clearenv`) with:
- No network access
- No `PATH` or host utilities
- No host fonts or home directory
- Only the binary, test inputs, `/tmp`, `/dev`, `/proc`, and (for GNU) the Debian 11 runtime libraries mounted read-only.

It verifies:
- GNU binary maximum `GLIBC_*` symbol version is <= `GLIBC_2.31`.
- musl binary has zero `INTERP` or `NEEDED` dynamic entries.
- Full conversion and strict checks pass on `examples/example.md`, `examples/diagrams.md`, and `examples/complex.md`.
