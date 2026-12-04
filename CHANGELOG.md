# Changelog

All notable changes to westering are listed here. The format follows Keep a Changelog, and the crate follows semantic versioning once a release is published.

## Unreleased

### Changed

- README rebuilt around one first screen, the mechanism, a run with real captured output, the scope table, the sibling tools, and the docs index. The status section no longer carries a round ledger.
- AGENTS.md now carries plain contributor guidance.
- Source comments describe what the code does, without reference to an earlier implementation.

### Added

- An Agent Skill at skills/westering/SKILL.md and a README section on using westering from an AI agent.
- Documentation pages under docs/, install, command line reference with exit codes, bring your own trace, terminal demo, and FAQ, plus an mdBook handbook under book/ built from the same pages.
- Session records for all six scripted scenarios under examples/scenarios/, checked by examples/check.sh.
- Crate level documentation with a runnable example.
- Package metadata for crates.io and cargo binstall, with the test corpus and contract kept out of the package.
- CONTRIBUTING.md, SECURITY.md, and issue and pull request templates.
- Release plumbing drafts, install.sh, a release workflow for macOS and Linux archives with SHA256SUMS and build provenance, a handbook workflow, dependabot, and cargo-deny configuration.
- CI runs with --locked and adds a docs build, the examples check, a package check, a minimum Rust version job, a macOS test job, and cargo-deny.
