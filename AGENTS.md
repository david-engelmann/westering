# AGENTS.md

Guidance for anyone, human or coding agent, who changes this repo. The repo annex below the marked line at the end of this file carries what is specific to westering. Everything above that line is general working practice.

## What this repo is

The README and CONTRACT.md define the question this repo answers and the boundary it holds against its neighbouring tools. Read both before changing anything. Where the contract and the code disagree, the contract is the spec and the code is the suspect, until a probe against the real tool or runtime the contract names settles which one is wrong.

## How changes are made

Work lands in small reviewed slices. A slice writes its obligations into CONTRACT.md first, then the build, then the tests, then any regenerated examples, then the docs. Every commit carries a Signed-off-by trailer.

## Contract first

Every slice states its obligations in CONTRACT.md before code is written, and each obligation is stated so it can fail. An obligation the code cannot violate is not an obligation. Where a reading rests on the behaviour of a real tool or runtime, probe that behaviour first and write the findings into the contract, so the obligations rest on evidence rather than on habit. Where a later slice retires a limit an earlier slice stated, the retirement is written as an amendment that names the earlier text, and the earlier text is left standing so the record shows both.

## Gates

The local gate is the full test suite plus formatting, lints with warnings denied, the docs build, and the rerun of every console block in the docs, run on the exact final head in the working tree and again from a fresh copy of the committed tree. Record each gate's exit code separately from its output, because a pipeline reports the last command in it and not the test run. CI must agree with the local gate on the same head. If CI and the local gate disagree, stop and find out why before anything else lands.

## Review

Every pull request gets an independent review of the actual diff, for fidelity to the contract's obligations and for the standards in this file. Automated review comments are advisory. Read every finding, fix what is valid, and note a one line reason for the rest.

## Tests

Every test must be able to fail for a real reason. A test that passes under both the claimed behaviour and its negation proves nothing and does not count as a pin. Every load bearing rule in a new obligation carries a discriminating content level pin, at the edges of the rule as well as at its core. When a fix repairs behaviour, validate the new pins against the pre fix code where that is possible. Existing tests are altered only for a named mechanical consequence of the change or a recorded correction, with the justification written where the alteration lands.

## Copy and typography

Public copy and contract prose carry no em dashes and no en dashes, and no colons and no semicolons in prose sentences. Verify character claims with a codepoint scan, because a shell grep for a Unicode character can match nothing and exit clean while the characters stand everywhere.

## Sanitization

Nothing real enters this repo. No real traces, transcripts, session data, names, addresses, paths from a working machine, or private operational detail, in code, tests, fixtures, examples, or prose. Every fixture is synthetic and written for this repo. Results measured against real data are reported as numbers only and are never committed.

## Git discipline

All work lands through pull requests. Main is protected and takes no direct pushes. One branch per slice and one live pull request per work unit. Commit early and often, and never hand off with uncommitted work.

## Honesty of record

Verify claims from the thing itself. A result is read from the file on disk or the real output of the binary, never from a summary. When a number is reported, it was counted from the artifact it describes. When something fails, the failure is stated plainly in the same report as the successes, with the evidence.

<!-- repo annex below this line -->

## Repo annex

This repo is westering. Its contract lives in CONTRACT.md and that file is the spec for every slice.

Boundary. Westering rescues automatically on its graded ladder. Cavalry, a sibling tool, records the rescues only a human could make, and westering never writes that record. Arvin, a separate tool, is the last rung both point at, and westering never reimplements that switch.

First slice. Stall detectors for two failure shapes, looping and tool fixation, plus the first two ladder rungs, nudge and sharper prompt, exercised only against test agents in local sandboxes and never against a live agent.

Identity exception. The maintainer identity in the required Signed-off-by trailer is the repo owner's public sign-off identity. It is permitted in commit metadata and in the instruction to carry that trailer, and the sanitization rule does not apply to it.
