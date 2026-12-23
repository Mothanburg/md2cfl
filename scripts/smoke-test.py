#!/usr/bin/env python3
"""Cross-platform offline smoke test for a compiled md2cfl binary.

Runs with PATH="" and no proxy configuration across Linux, macOS, and Windows,
verifying embedded asset checksums, `engines --json`, and strict conversion of
the bundled examples.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parent.parent


def verify_asset_checksums() -> None:
    sums_path = ROOT / "assets" / "SHA256SUMS"
    for line_no, raw in enumerate(sums_path.read_text(encoding="utf-8").splitlines(), 1):
        line = raw.strip()
        if not line:
            continue
        expected, rel_path = line.split(None, 1)
        target = ROOT / rel_path.lstrip("*")
        h = hashlib.sha256(target.read_bytes()).hexdigest()
        if h != expected.lower():
            sys.exit(f"checksum mismatch for {rel_path}: expected {expected}, got {h}")


def isolated_env() -> dict[str, str]:
    env = {"PATH": "", "NO_PROXY": "*"}
    if os.name == "nt":
        for key in ("SYSTEMROOT", "TEMP", "TMP"):
            val = os.environ.get(key)
            if val:
                env[key] = val
    else:
        for key in ("TMPDIR",):
            val = os.environ.get(key)
            if val:
                env[key] = val
    return env


def run_bin(binary: Path, args: list[str], expect_code: int = 0) -> subprocess.CompletedProcess[str]:
    proc = subprocess.run(
        [str(binary), *args],
        cwd=ROOT,
        env=isolated_env(),
        capture_output=True,
        text=True,
        encoding="utf-8",
    )
    if proc.returncode != expect_code:
        sys.exit(
            f"command {args} exited {proc.returncode} (expected {expect_code})\n"
            f"stdout:\n{proc.stdout}\nstderr:\n{proc.stderr}"
        )
    return proc


def main() -> None:
    parser = argparse.ArgumentParser(description="Run cross-platform offline smoke tests for md2cfl.")
    parser.add_argument("--binary", required=True, help="Path to compiled md2cfl binary")
    parser.add_argument("--no-vega", action="store_true", help="Expect 9 engines (musl / --no-default-features)")
    args = parser.parse_args()

    verify_asset_checksums()
    binary = Path(args.binary).resolve()
    if not binary.is_file():
        sys.exit(f"binary not found: {binary}")

    ver = run_bin(binary, ["--version"]).stdout.strip()
    print(f"Verified version: {ver}")

    engines = json.loads(run_bin(binary, ["engines", "--json"]).stdout)
    assert engines["schema_version"] == 1, engines
    assert len(engines["engines"]) == 13, engines
    expected_avail = 9 if args.no_vega else 13
    actual_avail = sum(1 for e in engines["engines"] if e["available"])
    assert actual_avail == expected_avail, f"expected {expected_avail} available engines, got {actual_avail}: {engines}"
    print(f"Verified platform={engines['platform']} available_engines={actual_avail}/13")

    with tempfile.TemporaryDirectory() as tmp:
        out_root = Path(tmp)

        base = json.loads(
            run_bin(
                binary,
                ["convert", "examples/example.md", "--strict", "-o", str(out_root / "example"), "--json"],
            ).stdout
        )
        assert base["status"] == "success" and base["summary"]["attachments"] == 6, base

        if args.no_vega:
            rejected = json.loads(
                run_bin(
                    binary,
                    ["convert", "examples/diagrams.md", "--strict", "-o", str(out_root / "rejected"), "--json"],
                    expect_code=1,
                ).stdout
            )
            assert rejected["status"] == "failed" and rejected["summary"]["warnings"] == 4, rejected
            assert not (out_root / "rejected").exists()
            extra = []
            expected_diagrams, expected_warnings = 11, 4
        else:
            check = json.loads(run_bin(binary, ["check", "examples/diagrams.md", "--json"]).stdout)
            assert check["output"] is None and check["status"] == "success" and check["summary"]["attachments"] == 15, check
            extra = ["--strict"]
            expected_diagrams, expected_warnings = 15, 0

        diagrams_out = out_root / "diagrams"
        diagrams = json.loads(
            run_bin(
                binary,
                ["convert", "examples/diagrams.md", *extra, "--jobs", "2", "-o", str(diagrams_out), "--json"],
            ).stdout
        )
        assert diagrams["summary"]["attachments"] == expected_diagrams, diagrams
        assert diagrams["summary"]["originals"] == expected_diagrams, diagrams
        assert diagrams["summary"]["warnings"] == expected_warnings, diagrams
        assert all(d["code"] == "RENDERER_UNAVAILABLE" for d in diagrams["diagnostics"]), diagrams
        assert len(list((diagrams_out / "attachments").glob("*.png"))) == expected_diagrams
        assert len(list((diagrams_out / "originals").glob("*.svg"))) == expected_diagrams

        complex_out = out_root / "complex"
        complex_rep = json.loads(
            run_bin(
                binary,
                ["convert", "examples/complex.md", *extra, "--jobs", "2", "-o", str(complex_out), "--json"],
            ).stdout
        )
        assert complex_rep["summary"]["attachments"] == 28 - expected_warnings, complex_rep
        assert complex_rep["summary"]["originals"] == 26 - expected_warnings, complex_rep
        assert complex_rep["summary"]["warnings"] == expected_warnings, complex_rep
        assert all(d["code"] == "RENDERER_UNAVAILABLE" for d in complex_rep["diagnostics"]), complex_rep

    print("All offline smoke tests passed.")


if __name__ == "__main__":
    main()
