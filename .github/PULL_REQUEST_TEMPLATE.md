## Summary

<!-- Describe what this PR changes and why. Link any related issue (`Fixes #...`). -->

## Checklist

- [ ] `cargo fmt --check` passes
- [ ] `cargo clippy --locked --all-targets -- -D warnings` passes
- [ ] `cargo clippy --locked --no-default-features --all-targets -- -D warnings` passes
- [ ] `cargo test --locked` passes
- [ ] Unit/integration tests cover the new behavior or bug fix
- [ ] CLI help, diagnostics, and source comments are in English
- [ ] Updated `schemas/*.json`, `README*.md`, and `CHANGELOG.md` if user-facing contracts changed
- [ ] No GPL/AGPL/SSPL dependencies introduced (`deny.toml` compliant)
