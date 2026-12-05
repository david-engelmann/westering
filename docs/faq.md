# FAQ

This page answers the questions people ask first about what westering does and does not do.

## Does westering watch a live agent?

No. It reads recorded traces and tool call logs and runs scripted scenarios in a local sandbox. No code path touches a live agent, the network, the clock, or randomness. A test in the suite scans the crate source for the usual ways in, sockets, the system clock, spawned processes, environment reads, sleeps and random number sources, and fails when one appears. It is a scan for those markers, so review still matters for a use it does not name.

## Can I run my own scenario through the ladder?

Not yet. `intervene` takes only the six committed scenario names. The [ladder page](ladder.md) lists them. `detect` does take any trace you write, as [bring your own trace](bring-your-own-trace.md) shows.

## Where does the progress flag come from?

In a native trace you set it. Each event carries a `progress` boolean, and the detectors only look inside runs of calls that made no progress. A tool call log records no progress, so when detect reads one it derives the flag from the recorded results under the rule `--progress` names, as the [importing agent logs](import.md) page describes. An OpenTelemetry trace export reads the same way, each tool span's flag derived from its result under that rule, and a span with status code 2 makes no progress, as the [observability](observability.md) page describes.

## Why does the ladder stop at fork?

The last rung, kill, belongs to [arvin](https://github.com/david-engelmann/arvin). Westering never builds or calls it.

## Does westering call a model?

No. The two judgment points, severity and recovery, read recorded answers from fixture files. See [judgment fixtures](judgment-fixtures.md).

## Is the output stable?

Yes. The same input always prints the same bytes, keys are sorted, and `examples/check.sh` checks the committed outputs against a fresh run.

## What do the exit codes mean?

0 for success, 2 for a refusal, 1 for an internal failure, and 120 for a standard output failure at exit. The [command line reference](cli.md) has the details.
