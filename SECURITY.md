# Security policy

## Scope and trust model

westering runs offline as a local command line tool and Rust library. It opens no network sockets, reads only the file paths handed to it on the command line, and writes nothing but its JSON document or help text to standard output and its refusal text to standard error. Trace and fixture files are untrusted input. The reader refuses documents nested past a fixed ceiling and runs on a worker thread with a stack sized for that ceiling, so a deeply nested file is refused instead of crashing the process.

## Supported versions

No release has been published yet. Security fixes land on `main`, and once releases exist, on the latest release series.

## Reporting a vulnerability

Please report suspected vulnerabilities privately through GitHub Security Advisories at <https://github.com/david-engelmann/westering/security/advisories/new> rather than in a public issue. Include a minimal synthetic input that shows the problem and the commit you tested.
