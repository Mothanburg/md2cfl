# Build, Packaging, and Release Guide

## Design Notes on Embedded Engines

- **Vega / Vega-Lite / GeoJSON / TopoJSON (GNU build)**: Uses embedded QuickJS (`rquickjs`) with bundled Vega 6.2.0 and Vega-Lite 6.4.1. Only JSON specs cross the boundary; text metrics use the cached embedded `Noto Sans SC` font, and no filesystem, timer, module loader, or network APIs exist in the JS context. The `musl` static build disables the `vega` feature via `--no-default-features`.
- **D2**: Compiles IR in-process without file import callbacks and lays out graphs with Dagre.
- **PlantUML**: Uses `puml` with CLI and URL include features disabled; input checks reject preprocessor directives and file includes.
- **Mermaid**: Uses `merman` with `parity-svg` and `SvgPipeline::resvg_safe()`.
- **glibc compatibility**: Release GNU builds link against a private Debian 11 sysroot (`scripts/sysroot.sh` + `scripts/gnu-linker`) so binaries remain compatible with glibc >= 2.31 across Linux distributions.

## Reproducing Dual Linux x86_64 Releases

Run from the repository root on Linux x86_64. Required tools: `rustup`, `gcc`, `musl-gcc`, `curl`, `dpkg-deb`, `jq`, `readelf`, GNU `time`, `tar`, `sha256sum`, and `bwrap` (Bubblewrap with user namespaces for offline acceptance).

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

Release archives are written to `dist/`:
- `md2cfl-<version>-linux-x86_64-gnu.tar.gz`
- `md2cfl-<version>-linux-x86_64-musl.tar.gz`
- `SHA256SUMS`

Each archive extracts into a single top-level directory (`md2cfl-<version>-linux-x86_64-<abi>/`) containing `md2cfl`, `README.md`, `LICENSE-MIT`, `LICENSE-APACHE`, `THIRD_PARTY_NOTICES.md`, and a generated `THIRD_PARTY_LICENSES.txt` (embedded font/JS licenses for that build plus every resolved crate's license and upstream crates.io source URL).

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
