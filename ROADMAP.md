# Roadmap

Westering is an offline tool for recorded traces and scripted scenarios, and its released versions, 0.1.0, 0.2.0 and 0.2.1, stand on crates.io and as prebuilt binaries for Linux, macOS and Windows. It reads recorded traces, agent tool call logs from Claude Code and Codex sessions and from the OpenAI and Anthropic APIs, and OpenTelemetry trace exports, and detects looping and tool fixation stalls with the steps that show each one, which it can also write back as OpenTelemetry spans. It runs six scripted sandbox scenarios through the four rung ladder of nudge, sharper prompt, smaller subtask and fork, plays back recorded severity and recovery judgments from fixture files, and serves detect and intervene to an AI client as an MCP server. Everything runs offline against files and scripted test agents.

This page names the open directions the repository already describes. It makes no promises and carries no dates. Any change in these directions lands as every change here does, with its obligations written into CONTRACT.md before the code.

## Open directions

More recorded log formats. Detect and import read the native trace format and the OpenAI and Anthropic tool call logs today, which covers Claude Code logs, Codex logs and saved API messages. They also read OpenTelemetry trace exports under the GenAI and OpenInference conventions, which covers any agent an OpenTelemetry stack already traces. Another agent's log format would enter the same way, as a reader that turns its tool calls into a trace, with progress derived under the same two rules.

Scenarios of your own. `intervene` takes only the six committed scenario names, as the [FAQ](https://github.com/david-engelmann/westering/blob/main/docs/faq.md) says. Running a scenario a user writes through the ladder is not supported.

Decision models at the judgment points. Today the two judgment points, severity and recovery, read recorded answers from fixture files. No decision model is adopted. The rest of this page states the frame any candidate model would have to fit.

## Decision models in westering

Judgment enters after a detector fires, and the detectors stay deterministic.

Looping and tool fixation are pattern questions over a recorded trace, and the detectors answer them with rules and evidence spans. No model decides whether a stall happened. What rules cannot settle is what the stall means and how the session is likely to respond. Two judgment points follow from that. The first is severity. A score call can rate how deep a detected stall is, which informs how much of the ladder the session is likely to need. The second is recovery. After a rung fires in the sandbox, a choice call over recovering, still stalled, and getting worse can judge the post-intervention trace, which is the signal the ladder records about its own effect.

What the model decides stays inside the ladder's fixed shape. The escalation order is a rule, nudge before sharper prompt, and a model answer never reorders it, never skips a rung, and never fires one. The rungs themselves fire on the deterministic policy the contract sets, using the model's severity score as one input among the detector's facts. A model abstention or a confidence below the threshold set in the contract leaves the policy to run on detector facts alone, which is how it ran before the model existed.

What stays deterministic is the whole safety frame. Westering rescues automatically and cavalry records human rescues, and a decision model advises inside that line without blurring it. The last rung of the ladder belongs to arvin and is never reimplemented or invoked from here. Every exercise of the ladder happens against scripted test agents in a local sandbox. No code path touches a live agent.

Any candidate is evaluated against a comparison model, and both are evaluated against the same recorded fixtures before either is adopted at a decision point, and the deterministic core of this repo never depends on a provider being reachable.

Tests stay offline. Live answers are captured once, in a bounded recording session, as request and response fixture pairs built from synthetic traces, and the suite plays those fixtures back through a fixture player. No test calls the network. A schema test pins the fixture shape so a provider response that changes shape fails loudly in the recording session instead of silently in a later run.

The live call budget is set as an envelope. Trivial verification is capped at 5 calls. Fixture recording is capped at 150 calls in all, in one designated session. A comparison evaluation is capped at 300 calls per model when a decision point is being adopted. Every call carries synthetic state only, every session is recorded with its call count in the pull request that uses it, and raising the envelope is a contract change recorded in this repo, never a silent overrun.
