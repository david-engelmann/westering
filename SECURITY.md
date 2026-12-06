# Security policy

## Scope and trust model

westering runs offline as a local command line tool, as an MCP server over standard input and output, and as a Rust library. It opens no network sockets, reads only the files and directories handed to it, on its command line or in a tool call of `westering mcp`, and writes nothing but its JSON document, its help text, its version line or its MCP response lines to standard output and its refusal text to standard error. The MCP server reads any file or directory a tool call names that the user who starts it can read, by an absolute path or by a path from the directory the client starts it in. A client that relays the tool calls of a model therefore lets the model choose those files. A file that reads as a trace or a log has its trace id returned in the result, or for an OpenTelemetry export its `westering.trace_id` attribute or OTel `traceId` hex when present, or otherwise for a log its file name without the extension, and its tool names and calls as well when a stall is found. A refusal can name the path and tell whether the file could be read, and a refusal of a fixtures directory can name a file in it, a top level field of that file, an unknown field inside `response` or an unexpected `response.kind` value. Trace and fixture files are untrusted input. The reader refuses documents nested past a fixed ceiling. The command line tool runs it on a worker thread with a 512 MiB stack sized for that ceiling, so a deeply nested file is refused instead of crashing the process. If the system refuses to create that thread, the tool runs on its main thread instead, where a file near the ceiling can exhaust the smaller stack. The library readers, such as `json::parse`, `trace::load_trace`, `judgment::load_fixture_file`, `FixturePlayer::new`, `import::load_log`, `import::import_log`, `import::sniff_file`, `import::load_auto` and `otel::load_otel`, run on the caller's thread, so a program that hands them untrusted documents should call them from a thread with a stack of the same size, or a document near the ceiling can exhaust a smaller stack before the refusal.

## Supported versions

The 0.2.x series is supported. Security fixes land on `main` and in a new release of the latest series.

## Reporting a vulnerability

Please report suspected vulnerabilities privately through GitHub Security Advisories at <https://github.com/david-engelmann/westering/security/advisories/new> rather than in a public issue. Include a minimal synthetic input that shows the problem and the commit you tested.
