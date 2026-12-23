#!/usr/bin/env bash
# Run release binaries with no PATH, network, host fonts, home or host utilities.
set -euo pipefail
: "${GLIBC_SYSROOT:?Set GLIBC_SYSROOT to the extracted Debian 11 root}"
temp=$(mktemp -d)
trap 'rm -rf "$temp"' EXIT
mkdir "$temp/examples"
cp -r examples/{example.md,diagrams.md,complex.md,images} "$temp/examples"
for abi in gnu musl; do
    bin="$PWD/target/x86_64-unknown-linux-$abi/release/md2cfl"
    out="$temp/$abi"
    mkdir "$out"
    runtime=()
    if [[ $abi = gnu ]]; then
        runtime=(--ro-bind "$GLIBC_SYSROOT/lib" /lib --ro-bind "$GLIBC_SYSROOT/lib64" /lib64)
        version=$(readelf --version-info "$bin" | grep -oE 'GLIBC_[0-9.]+' | sort -Vu | tail -1)
        echo "$version"
        [[ $(printf '%s\n' "$version" GLIBC_2.31 | sort -V | tail -1) = GLIBC_2.31 ]]
        expected=15
        warnings=0
    else
        if readelf -l -d "$bin" | grep -E 'INTERP|NEEDED'; then exit 1; fi
        expected=11
        warnings=4
    fi
    stat -c '%n %s bytes' "$bin"
    run_page() {
        /usr/bin/time -f "$abi $1 %e s" bwrap --unshare-all --die-with-parent \
            --clearenv --dev /dev --proc /proc --tmpfs /tmp "${runtime[@]}" \
            --ro-bind "$bin" /md2cfl --bind "$out" /out \
            --ro-bind "$temp/examples" /examples /md2cfl "$@"
    }
    run_page --version
    run_page engines --json > "$out/engines.json"
    jq -e '.schema_version == 1 and (.engines | length) == 13' "$out/engines.json"
    run_page convert examples/example.md --strict -o /out/example --json > "$out/base.json"
    jq -e '.summary.attachments == 6 and .status == "success"' "$out/base.json"
    options=()
    if [[ $abi = gnu ]]; then
        options+=(--strict)
        run_page check examples/diagrams.md --json > "$out/check.json"
        jq -e '.output == null and .summary.attachments == 15 and .status == "success"' "$out/check.json"
    else
        rc=0
        run_page convert examples/diagrams.md --strict -o /out/rejected --json > "$out/check.json" || rc=$?
        [[ $rc = 1 && ! -e "$out/rejected" ]]
        jq -e '.output == null and .status == "failed" and .summary.warnings == 4' "$out/check.json"
    fi
    run_page convert examples/diagrams.md "${options[@]}" -o /out/diagrams --json > "$out/charts.json"
    jq -e --argjson n "$expected" --argjson w "$warnings" '
        .summary.attachments==$n and .summary.originals==$n and .summary.warnings==$w and
        all(.diagnostics[]; .code=="RENDERER_UNAVAILABLE")' "$out/charts.json"
    [[ $(find "$out/diagrams/attachments" -name '*.png' | wc -l) = "$expected" ]]
    [[ $(find "$out/diagrams/originals" -name '*.svg' | wc -l) = "$expected" ]]
    run_page convert examples/complex.md "${options[@]}" -o /out/complex --json > "$out/complex.json"
    jq -e --argjson w "$warnings" '
        .summary.attachments==(28-$w) and .summary.originals==(26-$w) and
        .summary.warnings==$w and all(.diagnostics[]; .code=="RENDERER_UNAVAILABLE")' "$out/complex.json"
done
