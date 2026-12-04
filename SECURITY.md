# Security policy

## Scope and trust model

westering runs offline as a local command line tool and Rust library. It opens no network sockets, reads only the file paths handed to it on the command line, and writes nothing but its JSON document or help text to standard output and its refusal text to standard error. Trace and fixture files are untrusted input. The reader refuses documents nested past a fixed ceiling. The command line tool runs it on a worker thread with a 512 MiB stack sized for that ceiling, so a deeply nested file is refused instead of crashing the process. If the system refuses to create that thread, the tool runs on its main thread instead, where a file near the ceiling can exhaust the smaller stack. The library readers, such as `json::parse`, `trace::load_trace`, `judgment::load_fixture_file` and `FixturePlayer::new`, run on the caller's thread, so a program that hands them untrusted documents should call them from a thread with a stack of the same size, or a document near the ceiling can exhaust a smaller stack before the refusal.

## Supported versions

No release has been published yet. Security fixes land on `main`, and once releases exist, on the latest release series.

## Reporting a vulnerability

Please report suspected vulnerabilities privately through GitHub Security Advisories at <https://github.com/david-engelmann/westering/security/advisories/new> rather than in a public issue. Include a minimal synthetic input that shows the problem and the commit you tested.
