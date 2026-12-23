#!/usr/bin/env bash
# Package the two already tested Linux x86_64 release builds and their upstream notices.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(cargo metadata --locked --offline --format-version 1 --no-deps | jq -r '.packages[0].version')
mkdir -p dist
python3 scripts/package-target.py \
    --target x86_64-unknown-linux-gnu \
    --label linux-x86_64-gnu \
    --archive tar.gz
python3 scripts/package-target.py \
    --target x86_64-unknown-linux-musl \
    --label linux-x86_64-musl \
    --archive tar.gz \
    --no-default-features
cd dist
sha256sum \
    "md2cfl-$version-linux-x86_64-gnu.tar.gz" \
    "md2cfl-$version-linux-x86_64-musl.tar.gz" > SHA256SUMS
sha256sum -c SHA256SUMS
