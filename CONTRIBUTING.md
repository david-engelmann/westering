# Contributing to westering

Thank you for your interest in westering. Changes follow a contract first, deterministic, synthetic only discipline, and [AGENTS.md](AGENTS.md) carries the full working practice.

Everyone who takes part follows the [code of conduct](CODE_OF_CONDUCT.md).

## Local gate

Before opening a pull request, run these from the repository root and confirm every command exits with status zero.

```sh
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
sh examples/check.sh
python3 scripts/check_console_blocks.py
cargo package --locked
```

The full test suite runs a large committed command line corpus and takes a few minutes.

## Core discipline

- Contract first. Behavioural obligations are written into `CONTRACT.md` before the code that meets them. Where code and contract disagree, the contract is the spec.
- Deterministic and offline. The crate uses no network, clock, environment, randomness, or process spawning, and a test in `tests/hygiene.rs` fails if it starts to.
- No panics. A refusal is an error, never a panic. The library and the binary set `clippy::unwrap_used`, `clippy::expect_used`, `clippy::panic`, `clippy::indexing_slicing`, and `clippy::unreachable` at their crate roots for every build but the test harness, so the clippy line of the local gate fails on a new panic site. A site that cannot panic keeps a narrow `#[allow]` with a comment naming the invariant, and `tests/panic_surface.rs` runs a seeded fuzz pass over the reader, the trace loader, and the binary.
- Synthetic fixtures only. Never commit real traces, agent logs, transcripts, names, or paths from a working machine. Every fixture is written for this repository.
- Real output only. Every output block in the README and docs is captured from a run of the binary, never composed by hand.
- Typography. Public prose carries no em dashes and no en dashes, and a test in `tests/setup.rs` scans every text file for them.
- Sign off. Sign every commit with `git commit -s` so it carries a `Signed-off-by` trailer.

## Pull requests

Keep one pull request per change. Describe what changed, why, and which commands you ran, and fill in the pull request template.

## Releases

A release is cut from main. The version in Cargo.toml names it, and so does the heading `## VERSION - YYYY-MM-DD` in CHANGELOG.md, dated the UTC day on which the tag is pushed, below an empty Unreleased section. A manual dispatch of the release workflow on the merge commit runs the dry run, and an annotated tag `vVERSION` on that commit, pushed on the day the heading names, publishes the release with its archives, `SHA256SUMS` and attestations. The workflow refuses a tag pushed on any other UTC day, so a late push publishes nothing. The tag is then deleted from the remote and the local repository, and pushed again on the merge commit of a pull request that redates the heading. A rerun of a tag run takes only its failed jobs, since a whole rerun on a later UTC day fails the check in the same way.

Once the tag run has published the release, `cargo publish --locked --dry-run` and then `cargo publish --locked`, run in a clean checkout of the tag, publish the crate to crates.io, so the crate holds the files of the tagged commit and `cargo binstall westering` finds the archives the release carries.

The workflow also refuses a tag pushed while the Unreleased section of CHANGELOG.md holds an entry, and a dry run warns of one, so the pull request of a release moves every entry under the heading of its version.
