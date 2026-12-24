#!/usr/bin/env python3
"""Cross-platform release packager for md2cfl.

Verifies embedded asset checksums, generates THIRD_PARTY_LICENSES.txt from the
resolved Cargo dependency graph for the target triple, and writes a reproducible
.tar.gz or .zip archive into the output directory.
"""

from __future__ import annotations

import argparse
import gzip
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tarfile
import zipfile

ROOT = Path(__file__).resolve().parent.parent
TOP_DOCS = [
    "README.md",
    "LICENSE-MIT",
    "LICENSE-APACHE",
    "THIRD_PARTY_NOTICES.md",
]
LICENSE_PATTERNS = ("license", "licence", "copying", "notice", "ofl")


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def verify_asset_checksums() -> None:
    sums_path = ROOT / "assets" / "SHA256SUMS"
    for line_no, raw in enumerate(sums_path.read_text(encoding="utf-8").splitlines(), 1):
        line = raw.strip()
        if not line:
            continue
        parts = line.split(None, 1)
        if len(parts) != 2:
            sys.exit(f"invalid checksum line {line_no} in {sums_path}")
        expected, rel_path = parts[0].lower(), parts[1].lstrip("*")
        target = ROOT / rel_path
        if not target.is_file():
            sys.exit(f"missing embedded asset: {target}")
        actual = sha256_file(target)
        if actual != expected:
            sys.exit(f"checksum mismatch for {rel_path}: expected {expected}, got {actual}")


def cargo_metadata(*extra_args: str) -> dict:
    cmd = ["cargo", "metadata", "--locked", "--offline", "--format-version", "1", *extra_args]
    proc = subprocess.run(
        cmd,
        cwd=ROOT,
        check=True,
        capture_output=True,
        text=True,
        encoding="utf-8",
    )
    return json.loads(proc.stdout)


def is_license_file(crate_dir: Path, path: Path) -> bool:
    if path.suffix.lower() == ".rs":
        return False
    name_lower = path.name.lower()
    if any(tok in name_lower for tok in LICENSE_PATTERNS):
        return True
    rel_parts = [p.lower() for p in path.relative_to(crate_dir).parts[:-1]]
    return "licenses" in rel_parts


def collect_third_party_licenses(version: str, target: str, include_vega: bool) -> bytes:
    args = ["--filter-platform", target]
    if not include_vega:
        args.append("--no-default-features")
    meta = cargo_metadata(*args)
    crates = [pkg for pkg in meta["packages"] if pkg.get("source")]
    crates.sort(key=lambda p: (p["name"], p["version"]))

    out = io.StringIO()
    out.write(f"Third-Party Licenses for md2cfl {version} ({target})\n")
    out.write("\n" + "=" * 80 + "\n")
    out.write("EMBEDDED FONTS\n")
    out.write("=" * 80 + "\n")
    out.write("\n==== Noto Sans SC 2.004 (SIL OFL 1.1) ====\n")
    out.write((ROOT / "assets/licenses/notosanssc.txt").read_text(encoding="utf-8", errors="replace"))
    out.write("\n==== STIX Two Math 2.120 (SIL OFL 1.1) ====\n")
    out.write((ROOT / "assets/licenses/stixtwomath.txt").read_text(encoding="utf-8", errors="replace"))

    if include_vega:
        out.write("\n" + "=" * 80 + "\n")
        out.write("EMBEDDED JAVASCRIPT BUNDLES\n")
        out.write("=" * 80 + "\n")
        out.write("\n==== Vega 6.2.0 (BSD-3-Clause) ====\n")
        out.write((ROOT / "assets/licenses/vega.txt").read_text(encoding="utf-8", errors="replace"))
        out.write("\n==== Vega-Lite 6.4.1 (BSD-3-Clause) ====\n")
        out.write((ROOT / "assets/licenses/vega-lite.txt").read_text(encoding="utf-8", errors="replace"))

    out.write("\n" + "=" * 80 + "\n")
    out.write("RUST DEPENDENCY LICENSES AND SOURCE ARCHIVES\n")
    out.write("=" * 80 + "\n")
    for pkg in crates:
        name = pkg["name"]
        ver = pkg["version"]
        lic = pkg.get("license") or "UNKNOWN"
        crate_dir = Path(pkg["manifest_path"]).parent
        out.write(f"\n==== {name} {ver} ({lic}) ====\n")
        out.write(f"https://crates.io/api/v1/crates/{name}/{ver}/download\n")
        if crate_dir.is_dir():
            files = [
                p
                for p in crate_dir.rglob("*")
                if p.is_file() and is_license_file(crate_dir, p)
            ]
            files.sort(key=lambda p: p.relative_to(crate_dir).as_posix())
            for f in files:
                rel = f.relative_to(crate_dir).as_posix()
                out.write(f"\n--- {rel} ---\n")
                out.write(f.read_text(encoding="utf-8", errors="replace"))

    return out.getvalue().replace("\r\n", "\n").encode("utf-8")


def write_tar_gz(archive_path: Path, pkg_dir: str, entries: list[tuple[str, bytes, int]]) -> None:
    with archive_path.open("wb") as raw:
        with gzip.GzipFile(filename="", mode="wb", fileobj=raw, mtime=0) as gz:
            with tarfile.open(fileobj=gz, mode="w") as tf:
                root_info = tarfile.TarInfo(name=pkg_dir)
                root_info.type = tarfile.DIRTYPE
                root_info.mode = 0o755
                root_info.uid = 0
                root_info.gid = 0
                root_info.uname = ""
                root_info.gname = ""
                root_info.mtime = 0
                tf.addfile(root_info)

                for rel_name, data, mode in sorted(entries, key=lambda item: item[0]):
                    info = tarfile.TarInfo(name=f"{pkg_dir}/{rel_name}")
                    info.size = len(data)
                    info.mode = mode
                    info.uid = 0
                    info.gid = 0
                    info.uname = ""
                    info.gname = ""
                    info.mtime = 0
                    tf.addfile(info, io.BytesIO(data))


def write_zip(archive_path: Path, pkg_dir: str, entries: list[tuple[str, bytes, int]]) -> None:
    with zipfile.ZipFile(archive_path, mode="w", compression=zipfile.ZIP_DEFLATED) as zf:
        for rel_name, data, mode in sorted(entries, key=lambda item: item[0]):
            zi = zipfile.ZipInfo(filename=f"{pkg_dir}/{rel_name}", date_time=(1980, 1, 1, 0, 0, 0))
            zi.compress_type = zipfile.ZIP_DEFLATED
            zi.create_system = 3  # Unix permissions preserved for unzip tools
            zi.external_attr = (0o100000 | mode) << 16
            zf.writestr(zi, data)


def main() -> None:
    parser = argparse.ArgumentParser(description="Package a single md2cfl release target.")
    parser.add_argument("--target", required=True, help="Rust target triple")
    parser.add_argument("--label", required=True, help="Artifact platform label (e.g. macos-aarch64)")
    parser.add_argument("--archive", choices=["tar.gz", "zip"], required=True, help="Archive format")
    parser.add_argument("--no-default-features", action="store_true", help="Exclude optional vega bundle")
    parser.add_argument("--out-dir", default="dist", help="Output directory (default: dist)")
    parser.add_argument("--binary", help="Optional explicit path to compiled md2cfl binary")
    args = parser.parse_args()

    verify_asset_checksums()
    version = cargo_metadata("--no-deps")["packages"][0]["version"]

    is_windows = "windows" in args.target
    bin_name = "md2cfl.exe" if is_windows else "md2cfl"
    binary_path = (
        Path(args.binary)
        if args.binary
        else ROOT / "target" / args.target / "release" / bin_name
    )
    if not binary_path.is_file():
        sys.exit(f"compiled binary not found: {binary_path}")

    entries: list[tuple[str, bytes, int]] = [
        (bin_name, binary_path.read_bytes(), 0o755),
        (
            "THIRD_PARTY_LICENSES.txt",
            collect_third_party_licenses(version, args.target, not args.no_default_features),
            0o644,
        ),
    ]
    for doc in TOP_DOCS:
        entries.append((doc, (ROOT / doc).read_bytes(), 0o644))

    out_dir = ROOT / args.out_dir
    out_dir.mkdir(parents=True, exist_ok=True)
    pkg_dir = f"md2cfl-{version}-{args.label}"
    archive_path = out_dir / f"{pkg_dir}.{args.archive}"

    if args.archive == "tar.gz":
        write_tar_gz(archive_path, pkg_dir, entries)
    else:
        write_zip(archive_path, pkg_dir, entries)

    digest = sha256_file(archive_path)
    print(f"{digest}  {archive_path.name}")


if __name__ == "__main__":
    main()
