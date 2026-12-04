# Changelog

All notable changes to westering are listed here. The format follows Keep a Changelog, and the crate follows semantic versioning once a release is published.

## Unreleased

### Changed

- README rebuilt around one first screen, the mechanism, a run with real captured output, the scope table, the sibling tools, and the docs index. The status section no longer carries a round ledger.
- AGENTS.md now carries plain contributor guidance.
- CI runs once per pull request push instead of twice, and runs on main are never cancelled.
- Links in the docs pages that leave docs/ are absolute, so they resolve in the handbook.
- The console block check reads tilde fences and refuses to run when Cargo builds outside target, and the docs link check reads reference definitions, root relative links and nested pages.
- The trace format page documents negative steps and the depth refusal, SECURITY.md says which readers run on the sized stack, and the FAQ describes the capability test as the marker scan it is.
- Source comments describe what the code does, without reference to an earlier implementation.
- The command line corpus in tests/cli_corpus.json drops the final files map from every case whose final files equal the setup files overlaid by its seeds, which takes the file from 47.9 MB to 2.4 MB with no case changed, and its harness runs the cases on several threads and names every failing case with the fields that differed.
- Every workflow action moves to its Node 24 major, pinned to a commit with its version beside it. Dependabot sends each ecosystem's updates as one pull request.
- A manual dispatch of the release workflow now runs a dry run job that downloads every archive the way the publish job does, writes SHA256SUMS, and checks that it lists the five archives and that each sum holds.

### Added

- Windows support. The crate builds and its suite passes on Windows, CI runs the suite there, and the release workflow builds a Windows zip, which a dry run of that workflow has built and checked. A path that is not valid Unicode shows with one escape per stray byte on Unix, as before, and one escape per unpaired surrogate on Windows. Usage lines name the binary westering on every platform, including a Windows build or a renamed copy. The Windows release binary links the C runtime statically, so it needs no Visual C++ redistributable, and the release workflow refuses a binary that imports a C runtime DLL.
- An Agent Skill at skills/westering/SKILL.md and a README section on using westering from an AI agent.
- Documentation pages under docs/, install, command line reference with exit codes, bring your own trace, terminal demo, and FAQ, plus an mdBook handbook under book/ built from the same pages.
- Session records for all six scripted scenarios under examples/scenarios/, checked by examples/check.sh.
- Crate level documentation with a runnable example.
- Package metadata for crates.io and cargo binstall, with the test corpus and contract kept out of the package.
- CONTRIBUTING.md, SECURITY.md, and issue and pull request templates.
- Release plumbing drafts, install.sh, a release workflow for macOS and Linux archives with SHA256SUMS and build provenance, a handbook workflow, dependabot, and cargo-deny configuration.
- CI runs with --locked and adds a docs build, the examples check, a package check, a minimum Rust version job, a macOS test job, and cargo-deny.
- scripts/check_console_blocks.py reruns every console block in the README, the docs, and the examples page, and CI runs it on every pull request.
- Tests for install.sh that run it against stand ins for curl and uname, covering archive selection, the version sources, the curl flags, checksum refusal, the runtime probe and the install directory. install.sh now works without HOME when --to is given, and refuses with one line when neither is set.
- Release archives for Linux are static musl builds that run on any distribution. A release tag must match the Cargo.toml version, and a tag with a prerelease suffix publishes a prerelease.
