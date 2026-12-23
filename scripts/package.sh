#!/usr/bin/env bash
# Package the two already tested release builds and their upstream notices.
set -euo pipefail
version=$(cargo metadata --locked --offline --format-version 1 --no-deps | jq -r '.packages[0].version')
sha256sum -c assets/SHA256SUMS
mkdir -p dist
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
cp README.md LICENSE-MIT LICENSE-APACHE THIRD_PARTY_NOTICES.md "$stage"
cp -r schemas "$stage/"
cp -r assets/licenses "$stage/"
cp assets/SHA256SUMS "$stage/licenses/assets.sha256"
packages=()
for abi in gnu musl; do
    target=x86_64-unknown-linux-$abi
    args=()
    if [[ $abi = musl ]]; then args+=(--no-default-features); fi
    cp "target/$target/release/md2cfl" "$stage/md2cfl"
    cargo metadata --offline --format-version 1 --locked --filter-platform "$target" "${args[@]}" |
        jq -r '.packages[] | select(.source!=null) | [.name,.version,.license,.manifest_path] | @tsv' > "$stage/crates.tsv"
    {
        printf 'Rust dependency licenses and source archives\n\n'
        while IFS=$'\t' read -r name ver license path; do
            dir=${path%/*}
            printf '\n==== %s %s (%s) ====\nhttps://crates.io/api/v1/crates/%s/%s/download\n' "$name" "$ver" "$license" "$name" "$ver"
            while IFS= read -r -d '' file; do
                printf '\n--- %s ---\n' "${file#"$dir"/}"
                cat "$file"
            done < <(find "$dir" -type f \( -iname '*license*' -o -iname 'licence*' -o -iname 'copying*' -o -iname 'notice*' -o -iname 'OFL*' -o -path '*/LICENSES/*' \) ! -name '*.rs' -print0 | sort -z)
        done < "$stage/crates.tsv"
    } > "$stage/licenses/rust.txt"
    archive="md2cfl-$version-linux-x86_64-$abi.tar.gz"
    packages+=("$archive")
    tar -C "$stage" --sort=name --owner=0 --group=0 --mtime=@0 -czf "dist/$archive" \
        md2cfl README.md LICENSE-MIT LICENSE-APACHE THIRD_PARTY_NOTICES.md schemas licenses
done
cd dist
sha256sum "${packages[@]}" > SHA256SUMS
sha256sum -c SHA256SUMS
