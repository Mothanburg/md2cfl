#!/usr/bin/env bash
# Package the two already tested release builds and their upstream notices.
set -euo pipefail
version=$(cargo metadata --locked --offline --format-version 1 --no-deps | jq -r '.packages[0].version')
sha256sum -c assets/SHA256SUMS
mkdir -p dist
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
packages=()
for abi in gnu musl; do
    target=x86_64-unknown-linux-$abi
    pkg_dir="md2cfl-$version-linux-x86_64-$abi"
    root="$stage/$pkg_dir"
    mkdir -p "$root"
    cp README.md LICENSE-MIT LICENSE-APACHE THIRD_PARTY_NOTICES.md "$root/"
    cp "target/$target/release/md2cfl" "$root/md2cfl"

    args=()
    if [[ $abi = musl ]]; then args+=(--no-default-features); fi
    cargo metadata --offline --format-version 1 --locked --filter-platform "$target" "${args[@]}" |
        jq -r '.packages[] | select(.source!=null) | [.name,.version,.license,.manifest_path] | @tsv' > "$stage/crates.tsv"

    {
        printf 'Third-Party Licenses for md2cfl %s (%s)\n' "$version" "$target"
        printf '\n================================================================================\n'
        printf 'EMBEDDED FONTS\n'
        printf '================================================================================\n'
        printf '\n==== Noto Sans SC 2.004 (SIL OFL 1.1) ====\n'
        cat assets/licenses/notosanssc.txt
        printf '\n==== STIX Two Math 2.120 (SIL OFL 1.1) ====\n'
        cat assets/licenses/stixtwomath.txt

        if [[ $abi = gnu ]]; then
            printf '\n================================================================================\n'
            printf 'EMBEDDED JAVASCRIPT BUNDLES\n'
            printf '================================================================================\n'
            printf '\n==== Vega 6.2.0 (BSD-3-Clause) ====\n'
            cat assets/licenses/vega.txt
            printf '\n==== Vega-Lite 6.4.1 (BSD-3-Clause) ====\n'
            cat assets/licenses/vega-lite.txt
        fi

        printf '\n================================================================================\n'
        printf 'RUST DEPENDENCY LICENSES AND SOURCE ARCHIVES\n'
        printf '================================================================================\n'
        while IFS=$'\t' read -r name ver license path; do
            dir=${path%/*}
            printf '\n==== %s %s (%s) ====\nhttps://crates.io/api/v1/crates/%s/%s/download\n' "$name" "$ver" "$license" "$name" "$ver"
            while IFS= read -r -d '' file; do
                printf '\n--- %s ---\n' "${file#"$dir"/}"
                cat "$file"
            done < <(find "$dir" -type f \( -iname '*license*' -o -iname 'licence*' -o -iname 'copying*' -o -iname 'notice*' -o -iname 'OFL*' -o -path '*/LICENSES/*' \) ! -name '*.rs' -print0 | sort -z)
        done < "$stage/crates.tsv"
    } > "$root/THIRD_PARTY_LICENSES.txt"

    chmod 0755 "$root" "$root/md2cfl"
    chmod 0644 "$root/README.md" "$root/LICENSE-MIT" "$root/LICENSE-APACHE" \
        "$root/THIRD_PARTY_NOTICES.md" "$root/THIRD_PARTY_LICENSES.txt"

    archive="$pkg_dir.tar.gz"
    packages+=("$archive")
    tar -C "$stage" --sort=name --owner=0 --group=0 --mtime=@0 -czf "dist/$archive" "$pkg_dir"
done
cd dist
sha256sum "${packages[@]}" > SHA256SUMS
sha256sum -c SHA256SUMS
