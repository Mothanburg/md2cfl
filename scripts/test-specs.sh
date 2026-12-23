#!/usr/bin/env bash
# Download the original corpora only when missing. Never execute example code.
set -euo pipefail
cd "$(dirname "$0")/.."
if (( $# > 1 )) || [[ $# == 1 && $1 != --strict ]]; then
    echo "Usage: $0 [--strict]" >&2
    exit 2
fi
mkdir -p target/specs
fetch_spec() {
    local url=$1 path=target/specs/$2
    if [[ ! -f $path ]]; then
        curl --fail --location --retry 2 "$url" -o "$path.part"
        mv "$path.part" "$path"
    fi
}
fetch_spec https://spec.commonmark.org/0.31.2/spec.json commonmark.json
fetch_spec https://github.github.com/gfm/ gfm.html
sha256sum -c <<'CHECKSUMS'
d431b29d97b6f73e69d547109cf5081578fac931e72afe95639ebe766c1b2a20  target/specs/commonmark.json
b153d814fdfc8624bb6da7449162c1cd707a637f7d1c1b636eb44b9cf63fa220  target/specs/gfm.html
CHECKSUMS
cargo build --locked --bin md2cfl --target-dir target
rm -f target/specs/{report,summary}.json
cargo test --locked --target-dir target --lib document::specs::upstream_examples -- --ignored --exact
jq 'map_values({
    total:length,
    standard_exact:map(select(.standard.exact))|length,
    standard_dom:map(select(.standard.dom))|length,
    configured_exact:map(select(.configured.exact))|length,
    configured_dom:map(select(.configured.dom))|length,
    converted:map(select(.cli.ok))|length,
    strict_published:map(select(.cli.strict_published))|length,
    warned:map(select(.cli.diagnostics|length>0))|length,
    warnings:[.[].cli.diagnostics[]?.code]|group_by(.)|map({code:.[0],count:length}),
    standard_diff:[.[]|select(.standard.exact|not)|.id],
    configured_diff:[.[]|select(.configured.exact|not)|.id]
})' target/specs/report.json | tee target/specs/summary.json
# Standalone spec snippets reference absent files, anchors, or javascript: links.
# Treat any other diagnostic (including a spurious math render failure) as a regression.
jq -e 'all(.[][].cli.diagnostics[]; .code=="ASSET_NOT_FOUND" or .code=="ANCHOR_NOT_FOUND" or .code=="UNSAFE_LINK_BLOCKED")' \
    target/specs/report.json > /dev/null
# Optionally treat every byte-level difference from the specs as a failure.
if [[ ${1:-} == --strict ]]; then
    if ! jq -e 'all(.[][]; .standard.exact and .configured.exact)' target/specs/report.json > /dev/null; then
        echo "HTML differences detected. See target/specs/report.json" >&2
        exit 1
    fi
fi
