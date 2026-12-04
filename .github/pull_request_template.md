## What changed

## Why

## Checks run

- [ ] `cargo fmt --check`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo test --workspace`
- [ ] `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps`
- [ ] `sh examples/check.sh`
- [ ] Output blocks in README and docs were captured from a real run
- [ ] Commits carry a `Signed-off-by` trailer
