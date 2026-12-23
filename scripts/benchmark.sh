#!/usr/bin/env bash
set -euo pipefail
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
for abi in gnu musl; do
    bin=target/x86_64-unknown-linux-$abi/release/md2cfl
    stat -c '%n %s bytes' "$bin"
    start=$(date +%s%N)
    for ((i=0;i<30;i++)); do "$bin" --version >/dev/null; done
    echo "$abi --version $(( ($(date +%s%N) - start) / 30000 )) us average"
    for input in example diagrams; do
        /usr/bin/time -f "$abi $input %e seconds %M KiB" "$bin" convert "examples/$input.md" -o "$tmp/$abi-$input" --json | jq -c '.summary'
    done
done
