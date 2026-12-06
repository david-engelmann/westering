//! Tests for HARD-1 and HARD-3 to HARD-14. Core safety, importer and
//! hygiene fixes from the prelaunch hardening slice and its amendments.

mod common;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use westering::import::{Format, LoadLogError, ProgressRule, load_auto, load_log};
use westering::json::{self, Value};
#[cfg(unix)]
use westering::judgment::FixtureLoadError;
use westering::judgment::{FixturePlayer, check_answer, trusted};
use westering::otel::{detect_request, load_otel};
use westering::pyjson::py_eq;

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(prefix: &str) -> Self {
        Self {
            path: common::temp_dir(prefix),
        }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&self.path, std::fs::Permissions::from_mode(0o755));
        }
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn run_with_closed_stdout_and_stderr(args: &[&str], stdin: &[u8]) -> i32 {
    let mut last = 0;
    for _ in 0..8 {
        let (out_reader, out_writer) = std::io::pipe().expect("stdout pipe opens");
        drop(out_reader);
        let (err_reader, err_writer) = std::io::pipe().expect("stderr pipe opens");
        drop(err_reader);
        let mut child = Command::new(env!("CARGO_BIN_EXE_westering"))
            .args(args)
            .current_dir(common::root())
            .stdin(Stdio::piped())
            .stdout(Stdio::from(out_writer))
            .stderr(Stdio::from(err_writer))
            .spawn()
            .expect("binary runs");
        let mut input = child.stdin.take().expect("stdin is piped");
        let _ = input.write_all(stdin);
        drop(input);
        let status = child.wait().expect("binary waits");
        last = status.code().unwrap_or(-1);
        if last != 0 {
            break;
        }
    }
    last
}

/// HARD-1. Closed standard error beside closed standard output
/// preserves exit status 1 on `westering mcp` and exit status 120
/// on `--version` and `detect` instead of panicking on `eprintln`.
#[test]
fn hard1_closed_stderr_beside_closed_stdout_preserves_exit_codes() {
    assert_eq!(
        run_with_closed_stdout_and_stderr(
            &["mcp"],
            b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\n",
        ),
        1
    );
    assert_eq!(run_with_closed_stdout_and_stderr(&["--version"], b""), 120);
    assert_eq!(
        run_with_closed_stdout_and_stderr(
            &["detect", "--trace", "examples/looping_trace.json"],
            b"",
        ),
        120
    );
}

/// HARD-3. `container_records` keeps unwrapped OpenAI Responses
/// items that carry array `output` or `input`, and Anthropic
/// `declared_tools` reads plain string names in `tools`.
#[test]
fn hard3_unwrapped_openai_responses_array_and_anthropic_string_tools() {
    let dir = TempDirGuard::new("hard3");

    let openai_path = dir.path().join("responses.jsonl");
    let openai_jsonl = concat!(
        "{\"type\":\"function_call\",\"call_id\":\"c1\",\"name\":\"search\",\"arguments\":{\"q\":\"alpha\"},\"output\":[{\"ignored\":true}]}\n",
        "{\"type\":\"function_call_output\",\"call_id\":\"c1\",\"output\":[{\"type\":\"output_text\",\"text\":\"hit\"}]}\n",
        "{\"type\":\"custom_tool_call\",\"call_id\":\"c2\",\"name\":\"patch\",\"input\":[{\"file\":\"a.rs\"}]}\n",
        "{\"type\":\"custom_tool_call_output\",\"call_id\":\"c2\",\"output\":\"applied\"}\n",
    );
    std::fs::write(&openai_path, openai_jsonl).expect("write openai jsonl");
    let trace = load_log(&openai_path, Format::Openai, ProgressRule::ToolResult)
        .expect("unwrapped Responses JSONL with array fields loads");
    assert_eq!(trace.events.len(), 2);
    assert_eq!(trace.events[0].tool, "search");
    assert!(trace.events[0].progress);
    assert_eq!(trace.events[1].tool, "patch");
    assert!(trace.events[1].progress);

    let anthropic_path = dir.path().join("claude_init.jsonl");
    let anthropic_jsonl = concat!(
        "{\"type\":\"system\",\"subtype\":\"init\",\"tools\":[\"Read\",\"Grep\",{\"name\":\"Bash\"}]}\n",
        "{\"message\":{\"role\":\"assistant\",\"content\":[{\"type\":\"tool_use\",\"id\":\"t1\",\"name\":\"Read\",\"input\":{\"path\":\"README.md\"}}]}}\n",
        "{\"message\":{\"role\":\"user\",\"content\":[{\"type\":\"tool_result\",\"tool_use_id\":\"t1\",\"content\":\"ok\"}]}}\n",
    );
    std::fs::write(&anthropic_path, anthropic_jsonl).expect("write anthropic jsonl");
    let trace = load_log(&anthropic_path, Format::Anthropic, ProgressRule::ToolResult)
        .expect("Anthropic log with string tools loads");
    assert_eq!(
        trace.tools_available,
        vec!["Read".to_string(), "Grep".to_string(), "Bash".to_string()]
    );
}

#[cfg(unix)]
fn run_cli_with_fifo(
    args_with_placeholder: &[&str],
    payload: &[u8],
    fifo: &Path,
) -> common::CliOutput {
    use std::io::Read;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};
    let payload_owned = payload.to_vec();
    let fifo_owned = fifo.to_path_buf();
    let writer_opened = Arc::new(AtomicBool::new(false));
    let writer_opened_flag = Arc::clone(&writer_opened);
    let writer = std::thread::spawn(move || {
        let mut handle = std::fs::OpenOptions::new()
            .write(true)
            .open(&fifo_owned)
            .expect("open fifo for write");
        writer_opened_flag.store(true, Ordering::Release);
        let _ = handle.write_all(&payload_owned);
    });
    let fifo_str = fifo.to_string_lossy().into_owned();
    let args: Vec<String> = args_with_placeholder
        .iter()
        .map(|arg| {
            if *arg == "{FIFO}" {
                fifo_str.clone()
            } else {
                (*arg).to_string()
            }
        })
        .collect();
    let mut child = Command::new(env!("CARGO_BIN_EXE_westering"))
        .args(&args)
        .current_dir(common::root())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("binary runs");
    let mut out_pipe = child.stdout.take().expect("stdout is piped");
    let mut err_pipe = child.stderr.take().expect("stderr is piped");
    let stdout_reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        out_pipe.read_to_end(&mut buf).expect("read stdout");
        String::from_utf8(buf).expect("stdout is UTF-8")
    });
    let stderr_reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        err_pipe.read_to_end(&mut buf).expect("read stderr");
        String::from_utf8(buf).expect("stderr is UTF-8")
    });
    let deadline = Instant::now() + Duration::from_secs(10);
    let status = loop {
        match child.try_wait().expect("poll child status") {
            Some(status) => break status,
            None if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                if !writer_opened.load(Ordering::Acquire) {
                    let _ = std::fs::File::open(fifo);
                }
                let _ = stdout_reader.join();
                let _ = stderr_reader.join();
                let _ = writer.join();
                panic!("FIFO command timed out after 10s");
            }
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    };
    let stdout = stdout_reader.join().expect("stdout reader finishes");
    let stderr = stderr_reader.join().expect("stderr reader finishes");
    if !writer_opened.load(Ordering::Acquire) {
        let _ = std::fs::File::open(fifo);
    }
    writer.join().expect("fifo writer thread finishes");
    common::CliOutput {
        code: status.code().unwrap_or(-1),
        stdout,
        stderr,
    }
}

/// HARD-4. `import::load_auto` reads a path once and works across
/// native traces, OpenAI/Anthropic logs and OTel exports, including
/// non-rewindable FIFOs under `detect --format auto` and `import`.
#[test]
fn hard4_load_auto_and_fifo_single_read() {
    let dir = TempDirGuard::new("hard4");
    let root = common::root();

    let (native_trace, native_spans) =
        load_auto(&root.join("examples/looping_trace.json"), None).expect("native loads via auto");
    assert_eq!(native_trace.trace_id, "trace-loop-001");
    assert!(native_spans.is_none());

    let (openai_trace, openai_spans) = load_auto(
        &root.join("examples/logs/openai_chat.json"),
        Some(ProgressRule::ToolResult),
    )
    .expect("openai loads via auto");
    assert!(!openai_trace.events.is_empty());
    assert!(openai_spans.is_none());

    let (otel_trace, otel_spans) =
        load_auto(&root.join("examples/otel/genai.json"), None).expect("otel loads via auto");
    let spans = otel_spans.expect("otel auto load returns spans");
    assert_eq!(spans.len(), otel_trace.events.len());

    match load_auto(&dir.path().join("missing.json"), None) {
        Err(LoadLogError::Import(err)) => {
            assert!(err.0.starts_with("log file cannot be read, "));
        }
        other => panic!("unexpected result: {other:?}"),
    }
    let bad_json = dir.path().join("bad.txt");
    std::fs::write(&bad_json, "not json at all").expect("write bad json");
    assert!(matches!(
        load_auto(&bad_json, None),
        Err(LoadLogError::Import(_))
    ));
    let other_json = dir.path().join("other.json");
    std::fs::write(&other_json, "{\"hello\":1}").expect("write unrecognized json");
    match load_auto(&other_json, None) {
        Err(LoadLogError::Import(err)) => {
            assert!(err.0.starts_with("log file is in no format auto reads, "));
        }
        other => panic!("unexpected result: {other:?}"),
    }
    assert!(matches!(
        load_auto(
            &root.join("examples/looping_trace.json"),
            Some(ProgressRule::CallResult)
        ),
        Err(LoadLogError::Import(_))
    ));

    #[cfg(unix)]
    {
        for (name, rel, args, expected_args) in [
            (
                "looping_trace.fifo",
                "examples/looping_trace.json",
                vec!["detect", "--trace", "{FIFO}", "--format", "auto"],
                vec![
                    "detect",
                    "--trace",
                    "examples/looping_trace.json",
                    "--format",
                    "auto",
                ],
            ),
            (
                "openai_chat.fifo",
                "examples/logs/openai_chat.json",
                vec!["import", "--trace", "{FIFO}"],
                vec!["import", "--trace", "examples/logs/openai_chat.json"],
            ),
            (
                "genai.fifo",
                "examples/otel/genai.json",
                vec![
                    "detect", "--trace", "{FIFO}", "--format", "auto", "--output", "otlp",
                ],
                vec![
                    "detect",
                    "--trace",
                    "examples/otel/genai.json",
                    "--format",
                    "auto",
                    "--output",
                    "otlp",
                ],
            ),
        ] {
            let fifo = dir.path().join(name);
            let status = Command::new("mkfifo")
                .arg(&fifo)
                .status()
                .expect("mkfifo runs");
            assert!(status.success(), "mkfifo failed for {}", fifo.display());
            let payload = std::fs::read(root.join(rel)).expect("read example payload");
            let fifo_out = run_cli_with_fifo(&args, &payload, &fifo);
            let direct_out = common::run_cli_at_root(&expected_args);
            assert_eq!(fifo_out.code, 0, "fifo stderr: {}", fifo_out.stderr);
            assert_eq!(fifo_out.stderr, "");
            assert_eq!(fifo_out.stdout, direct_out.stdout);
        }
    }
}

/// HARD-5 and HARD-10. `Value` allows moves and `&Value::Null` borrows,
/// `FixturePlayer::judge` checks request depth before cloning, and
/// `import` / `otel` readers document their recursive stack need.
#[test]
fn hard5_deep_judge_reader_docs_and_value_moves() {
    fn null_fallback(value: &Value) -> &Value {
        value.get("missing").unwrap_or(&Value::Null)
    }

    let moved = Value::object(vec![("k".to_string(), Value::Int("7".to_string()))]);
    assert_eq!(null_fallback(&moved), &Value::Null);
    let Value::Object(entries) = moved else {
        panic!("expected object");
    };
    assert_eq!(entries.len(), 1);

    let dir = TempDirGuard::new("hard5");
    let player = FixturePlayer::new(dir.path()).expect("empty fixtures dir loads");

    let handle = std::thread::Builder::new()
        .stack_size(512 * 1024)
        .spawn(move || {
            let mut obj_chain = Value::Str("leaf".to_string());
            for _ in 0..20_000 {
                obj_chain = Value::Object(vec![("next".to_string(), obj_chain)]);
            }
            assert_eq!(player.judge("severity", &obj_chain), None);
            let mut cur = obj_chain;
            while let Value::Object(mut entries) = cur {
                cur = entries.pop().map(|(_, child)| child).unwrap_or(Value::Null);
            }
        })
        .expect("worker spawns");
    handle
        .join()
        .expect("deep judge request refuses without cloning on 512 KiB stack");

    let root = common::root();
    let import_src = std::fs::read_to_string(root.join("src/import.rs")).expect("read import.rs");
    let otel_src = std::fs::read_to_string(root.join("src/otel.rs")).expect("read otel.rs");
    for (label, src, sig) in [
        ("import::load_log", import_src.as_str(), "pub fn load_log("),
        (
            "import::import_log",
            import_src.as_str(),
            "pub fn import_log(",
        ),
        (
            "import::sniff_file",
            import_src.as_str(),
            "pub fn sniff_file(",
        ),
        (
            "import::load_auto",
            import_src.as_str(),
            "pub fn load_auto(",
        ),
        ("otel::load_otel", otel_src.as_str(), "pub fn load_otel("),
    ] {
        let lines: Vec<&str> = src.lines().collect();
        let at = lines
            .iter()
            .position(|line| line.trim_start().starts_with(sig))
            .unwrap_or_else(|| panic!("{label} signature missing"));
        let mut doc: Vec<&str> = lines[..at]
            .iter()
            .rev()
            .take_while(|line| line.trim_start().starts_with("///"))
            .map(|line| line.trim_start().trim_start_matches("///").trim())
            .collect();
        doc.reverse();
        let prose = doc.join(" ");
        for needle in [
            "Reading recurses once per container on the deepest path",
            "a document near the ceiling needs a thread stack far larger than the default",
            "The command line runs on a thread with a stack of 512 MiB",
        ] {
            assert!(
                prose.contains(needle),
                "{label} missing {needle:?}: {prose:?}"
            );
        }
    }
}

/// HARD-6. `check_answer` refuses unknown points before checking
/// `abstention` or response kind, `trusted` requires `0.6..=1.0`,
/// and `FixturePlayer::new` refuses an unreadable directory.
#[test]
fn hard6_judgment_point_confidence_and_unreadable_dir() {
    let empty_kind = Value::object(vec![
        ("kind".to_string(), Value::Str(String::new())),
        ("confidence".to_string(), Value::Float(0.9)),
        ("choice".to_string(), Value::Str("recovering".to_string())),
    ]);
    let abstention = Value::object(vec![(
        "kind".to_string(),
        Value::Str("abstention".to_string()),
    )]);
    let score_ok = Value::object(vec![
        ("kind".to_string(), Value::Str("score".to_string())),
        ("score".to_string(), Value::Int("3".to_string())),
        ("confidence".to_string(), Value::Float(0.9)),
    ]);
    assert_eq!(check_answer("unknown", Some(empty_kind)), None);
    assert_eq!(check_answer("unknown", Some(abstention.clone())), None);
    assert_eq!(check_answer("unknown", Some(score_ok)), None);
    assert!(check_answer("severity", Some(abstention)).is_some());

    let with_conf = |c: f64| {
        Value::object(vec![
            ("kind".to_string(), Value::Str("score".to_string())),
            ("score".to_string(), Value::Int("3".to_string())),
            ("confidence".to_string(), Value::Float(c)),
        ])
    };
    assert!(!trusted(Some(&with_conf(1.5))));
    assert!(!trusted(Some(&with_conf(0.59))));
    assert!(!trusted(Some(&with_conf(-0.5))));
    assert!(trusted(Some(&with_conf(0.6))));
    assert!(trusted(Some(&with_conf(1.0))));

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let dir = TempDirGuard::new("hard6");
        std::fs::write(dir.path().join("a.json"), "{}").expect("write dummy");
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o000))
            .expect("chmod 000");
        if std::fs::read_dir(dir.path()).is_err() {
            match FixturePlayer::new(dir.path()) {
                Err(FixtureLoadError::Judgment(err)) => {
                    assert!(
                        err.0.starts_with("fixtures directory cannot be read, "),
                        "unexpected message: {}",
                        err.0
                    );
                }
                other => panic!("expected unreadable directory refusal, got {other:?}"),
            }
        }
    }
}

fn otel_attr_str(key: &str, value: &str) -> Value {
    Value::object(vec![
        ("key".to_string(), Value::Str(key.to_string())),
        (
            "value".to_string(),
            Value::object(vec![(
                "stringValue".to_string(),
                Value::Str(value.to_string()),
            )]),
        ),
    ])
}

fn otel_attr_empty(key: &str) -> Value {
    Value::object(vec![
        ("key".to_string(), Value::Str(key.to_string())),
        ("value".to_string(), Value::object(vec![])),
    ])
}

/// HARD-7. OTel skips empty `AnyValue` null attributes so fallbacks
/// apply, scans past blank `input.value` and non-text user messages,
/// and `detect_request` falls back to `write_trace` when `spans` is
/// shorter than `trace.events`.
#[test]
fn hard7_otel_null_attributes_goal_scan_and_mismatched_spans() {
    let dir = TempDirGuard::new("hard7");
    let otel_path = dir.path().join("fallback.json");
    let doc = Value::object(vec![(
        "resourceSpans".to_string(),
        Value::List(vec![Value::object(vec![(
            "scopeSpans".to_string(),
            Value::List(vec![Value::object(vec![(
                "spans".to_string(),
                Value::List(vec![
                    Value::object(vec![
                        (
                            "traceId".to_string(),
                            Value::Str("0123456789abcdef0123456789abcdef".to_string()),
                        ),
                        (
                            "spanId".to_string(),
                            Value::Str("0000000000000001".to_string()),
                        ),
                        ("name".to_string(), Value::Str("agent_root".to_string())),
                        (
                            "startTimeUnixNano".to_string(),
                            Value::Str("500".to_string()),
                        ),
                        (
                            "endTimeUnixNano".to_string(),
                            Value::Str("4500".to_string()),
                        ),
                        (
                            "attributes".to_string(),
                            Value::List(vec![
                                otel_attr_str("openinference.span.kind", "AGENT"),
                                otel_attr_str("input.value", "   \n  "),
                                otel_attr_str(
                                    "gen_ai.input.messages",
                                    "[{\"role\":\"user\",\"parts\":[{\"type\":\"tool_result\",\"content\":\"ignored\"}]},{\"role\":\"user\",\"parts\":[{\"type\":\"text\",\"content\":\"   \"}]},{\"role\":\"user\",\"parts\":[{\"type\":\"text\",\"content\":\"find the bug\"}]}]",
                                ),
                            ]),
                        ),
                    ]),
                    Value::object(vec![
                        (
                            "traceId".to_string(),
                            Value::Str("0123456789abcdef0123456789abcdef".to_string()),
                        ),
                        (
                            "spanId".to_string(),
                            Value::Str("1111111111111111".to_string()),
                        ),
                        ("name".to_string(), Value::Str("call_1".to_string())),
                        (
                            "startTimeUnixNano".to_string(),
                            Value::Str("1000".to_string()),
                        ),
                        (
                            "endTimeUnixNano".to_string(),
                            Value::Str("2000".to_string()),
                        ),
                        (
                            "attributes".to_string(),
                            Value::List(vec![
                                otel_attr_str("gen_ai.operation.name", "execute_tool"),
                                otel_attr_str("gen_ai.tool.name", "search"),
                                otel_attr_empty("gen_ai.tool.call.arguments"),
                                otel_attr_str("input.value", "{\"q\":\"fallback\"}"),
                                otel_attr_empty("gen_ai.tool.call.result"),
                                otel_attr_str("output.value", "same-out"),
                            ]),
                        ),
                    ]),
                    Value::object(vec![
                        (
                            "traceId".to_string(),
                            Value::Str("0123456789abcdef0123456789abcdef".to_string()),
                        ),
                        (
                            "spanId".to_string(),
                            Value::Str("2222222222222222".to_string()),
                        ),
                        ("name".to_string(), Value::Str("call_2".to_string())),
                        (
                            "startTimeUnixNano".to_string(),
                            Value::Str("3000".to_string()),
                        ),
                        (
                            "endTimeUnixNano".to_string(),
                            Value::Str("4000".to_string()),
                        ),
                        (
                            "attributes".to_string(),
                            Value::List(vec![
                                otel_attr_str("gen_ai.operation.name", "execute_tool"),
                                otel_attr_str("gen_ai.tool.name", "search"),
                                otel_attr_str("tool_call.function.arguments", "{\"q\":\"x\"}"),
                                otel_attr_empty("gen_ai.tool.call.result"),
                                otel_attr_str("output.value", "same-out"),
                            ]),
                        ),
                    ]),
                ]),
            )])]),
        )])]),
    )]);
    std::fs::write(&otel_path, json::to_compact_string(&doc)).expect("write otel file");

    let otel = load_otel(&otel_path, ProgressRule::ToolResult).expect("load otel");
    assert_eq!(otel.trace.goal, "find the bug");
    assert_eq!(otel.trace.events.len(), 2);
    assert_eq!(otel.trace.events[0].call, "search(q=\"fallback\")");
    assert_eq!(otel.trace.events[1].call, "search(q=\"x\")");
    assert!(otel.trace.events[0].progress);
    assert!(!otel.trace.events[1].progress);

    let genai = load_otel(
        &common::root().join("examples/otel/genai.json"),
        ProgressRule::ToolResult,
    )
    .expect("load genai example");
    let detections = westering::detect(&genai.trace);
    assert!(!detections.is_empty());
    let shorter = &genai.spans[..genai.spans.len() - 1];
    let req = detect_request(&genai.trace, Some(shorter), &detections);
    let spans = req
        .get("resourceSpans")
        .and_then(|v| v.as_list())
        .and_then(|rs| rs.first())
        .and_then(|r| r.get("scopeSpans"))
        .and_then(|v| v.as_list())
        .and_then(|ss| ss.first())
        .and_then(|s| s.get("spans"))
        .and_then(|v| v.as_list())
        .expect("request contains spans");
    assert_eq!(spans.len(), 1 + genai.trace.events.len() + detections.len());
}

/// HARD-8. `int_float_eq`, duplicate-key `py_eq`, wide `Value::object`,
/// `otel::declared_tools` and `tools_available` avoid quadratic blowups
/// and broken duplicate-key equality.
#[test]
fn hard8_linear_dedup_huge_int_float_and_duplicate_key_equality() {
    let huge = Value::Int("5".repeat(50_000));
    assert!(!py_eq(&huge, &Value::Float(1.0)));
    assert!(!py_eq(&Value::Int("5".to_string()), &Value::Float(5.5)));
    assert!(py_eq(&Value::Int("42".to_string()), &Value::Float(42.0)));

    let dup = Value::Object(vec![
        ("a".to_string(), Value::Int("1".to_string())),
        ("a".to_string(), Value::Int("2".to_string())),
    ]);
    let dup_same = Value::Object(vec![
        ("a".to_string(), Value::Int("2".to_string())),
        ("a".to_string(), Value::Int("2".to_string())),
    ]);
    let distinct = Value::Object(vec![
        ("a".to_string(), Value::Int("2".to_string())),
        ("b".to_string(), Value::Int("3".to_string())),
    ]);
    let single = Value::Object(vec![("a".to_string(), Value::Int("2".to_string()))]);
    assert!(!py_eq(&dup, &distinct));
    assert!(!py_eq(&distinct, &dup));
    assert!(!py_eq(&dup_same, &distinct));
    assert!(!py_eq(&distinct, &dup_same));
    assert!(py_eq(&dup, &single));
    assert!(py_eq(&single, &dup));

    let wide_entries: Vec<(String, Value)> = (0..2_000)
        .map(|i| (format!("k{}", i % 100), Value::Int(i.to_string())))
        .collect();
    let wide = Value::object(wide_entries);
    let Value::Object(pairs) = wide else {
        panic!("expected object");
    };
    assert_eq!(pairs.len(), 100);
    assert_eq!(pairs[0].0, "k0");
    assert_eq!(pairs[0].1, Value::Int("1900".to_string()));
    assert_eq!(pairs[99].0, "k99");
    assert_eq!(pairs[99].1, Value::Int("1999".to_string()));

    let dir = TempDirGuard::new("hard8");
    let mut attrs: Vec<Value> = (0..2_000)
        .map(|i| otel_attr_str(&format!("llm.tools.{i}.tool.name"), &format!("tool_{i}")))
        .collect();
    attrs.push(otel_attr_str("gen_ai.operation.name", "execute_tool"));
    attrs.push(otel_attr_str("gen_ai.tool.name", "tool_0"));
    let otel_path = dir.path().join("many_tools.json");
    let doc = Value::object(vec![(
        "resourceSpans".to_string(),
        Value::List(vec![Value::object(vec![(
            "scopeSpans".to_string(),
            Value::List(vec![Value::object(vec![(
                "spans".to_string(),
                Value::List(vec![Value::object(vec![
                    (
                        "traceId".to_string(),
                        Value::Str("0123456789abcdef0123456789abcdef".to_string()),
                    ),
                    (
                        "spanId".to_string(),
                        Value::Str("1111111111111111".to_string()),
                    ),
                    ("name".to_string(), Value::Str("call_0".to_string())),
                    (
                        "startTimeUnixNano".to_string(),
                        Value::Str("1000".to_string()),
                    ),
                    (
                        "endTimeUnixNano".to_string(),
                        Value::Str("2000".to_string()),
                    ),
                    ("attributes".to_string(), Value::List(attrs)),
                ])]),
            )])]),
        )])]),
    )]);
    std::fs::write(&otel_path, json::to_compact_string(&doc)).expect("write wide otel");
    let otel = load_otel(&otel_path, ProgressRule::ToolResult).expect("wide otel loads");
    assert_eq!(otel.trace.tools_available.len(), 2_000);
    assert_eq!(otel.trace.tools_available[0], "tool_0");
    assert_eq!(otel.trace.tools_available[1999], "tool_1999");

    let openai_path = dir.path().join("many_declared.json");
    let declared: Vec<Value> = (0..2_000)
        .map(|i| {
            Value::object(vec![
                ("type".to_string(), Value::Str("function".to_string())),
                (
                    "function".to_string(),
                    Value::object(vec![(
                        "name".to_string(),
                        Value::Str(format!("t_{}", i % 1000)),
                    )]),
                ),
            ])
        })
        .collect();
    let openai_doc = Value::object(vec![
        ("tools".to_string(), Value::List(declared)),
        (
            "messages".to_string(),
            Value::List(vec![
                Value::object(vec![
                    ("role".to_string(), Value::Str("assistant".to_string())),
                    (
                        "tool_calls".to_string(),
                        Value::List(vec![Value::object(vec![
                            ("id".to_string(), Value::Str("c1".to_string())),
                            (
                                "function".to_string(),
                                Value::object(vec![
                                    ("name".to_string(), Value::Str("t_0".to_string())),
                                    ("arguments".to_string(), Value::Str("{}".to_string())),
                                ]),
                            ),
                        ])]),
                    ),
                ]),
                Value::object(vec![
                    ("role".to_string(), Value::Str("tool".to_string())),
                    ("tool_call_id".to_string(), Value::Str("c1".to_string())),
                    ("content".to_string(), Value::Str("ok".to_string())),
                ]),
            ]),
        ),
    ]);
    std::fs::write(&openai_path, json::to_compact_string(&openai_doc)).expect("write wide openai");
    let imported = load_log(&openai_path, Format::Openai, ProgressRule::ToolResult)
        .expect("wide openai loads");
    assert_eq!(imported.tools_available.len(), 1_000);
    assert_eq!(imported.tools_available[0], "t_0");
    assert_eq!(imported.tools_available[999], "t_999");
}

/// HARD-9. `westering mcp` serves a request larger than 64 KiB and
/// continues serving subsequent requests normally after releasing
/// excess line buffer capacity.
#[test]
fn hard9_mcp_serves_large_inline_trace_then_ping() {
    let events: Vec<Value> = (0..2_500)
        .map(|step| {
            Value::object(vec![
                ("step".to_string(), Value::Int(step.to_string())),
                ("tool".to_string(), Value::Str("read_file".to_string())),
                (
                    "call".to_string(),
                    Value::Str(format!("read_file(path=\"src/file_{}.rs\")", step % 3)),
                ),
                ("progress".to_string(), Value::Bool(false)),
            ])
        })
        .collect();
    let big_req = Value::object(vec![
        ("jsonrpc".to_string(), Value::Str("2.0".to_string())),
        ("id".to_string(), Value::Int("1".to_string())),
        ("method".to_string(), Value::Str("tools/call".to_string())),
        (
            "params".to_string(),
            Value::object(vec![
                ("name".to_string(), Value::Str("detect".to_string())),
                (
                    "arguments".to_string(),
                    Value::object(vec![(
                        "trace".to_string(),
                        Value::object(vec![
                            ("trace_id".to_string(), Value::Str("big-inline".to_string())),
                            ("goal".to_string(), Value::Str("read files".to_string())),
                            (
                                "tools_available".to_string(),
                                Value::List(vec![Value::Str("read_file".to_string())]),
                            ),
                            ("events".to_string(), Value::List(events)),
                        ]),
                    )]),
                ),
            ]),
        ),
    ]);
    let big_line = json::to_compact_string(&big_req);
    assert!(big_line.len() > 100 * 1024);

    let input = format!("{big_line}\n{{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"ping\"}}\n");
    let mut child = Command::new(env!("CARGO_BIN_EXE_westering"))
        .arg("mcp")
        .current_dir(common::root())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("mcp spawns");
    child
        .stdin
        .take()
        .expect("stdin piped")
        .write_all(input.as_bytes())
        .expect("write mcp stdin");
    let output = child.wait_with_output().expect("mcp exits");
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty());
    let stdout = String::from_utf8(output.stdout).expect("utf8 stdout");
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 2);
    let first = json::parse(lines[0]).expect("parse first line");
    assert_eq!(first.get("id"), Some(&Value::Int("1".to_string())));
    assert_eq!(
        first.get("result").and_then(|r| r.get("isError")),
        Some(&Value::Bool(false))
    );
    let second = json::parse(lines[1]).expect("parse second line");
    assert_eq!(second.get("id"), Some(&Value::Int("2".to_string())));
    assert_eq!(second.get("result"), Some(&Value::object(vec![])));
}

fn code_only_source(source: &str) -> String {
    let bytes = source.as_bytes();
    let mut out = String::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            let mut depth = 1usize;
            i += 2;
            while i < bytes.len() && depth > 0 {
                if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                } else if i + 1 < bytes.len() && bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    depth -= 1;
                    i += 2;
                } else {
                    if bytes[i] == b'\n' {
                        out.push('\n');
                    }
                    i += 1;
                }
            }
            out.push(' ');
            continue;
        }
        // Raw strings: r"...", r#"..."#, br"...", br#"..."#.
        let raw_start = if i + 1 < bytes.len() && bytes[i] == b'b' && bytes[i + 1] == b'r' {
            Some(i + 2)
        } else if bytes[i] == b'r' {
            Some(i + 1)
        } else {
            None
        };
        if let Some(mut j) = raw_start {
            let prev_ident =
                i > 0 && (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_');
            if !prev_ident {
                let mut hashes = 0usize;
                while j < bytes.len() && bytes[j] == b'#' {
                    hashes += 1;
                    j += 1;
                }
                if j < bytes.len() && bytes[j] == b'"' {
                    j += 1;
                    while j < bytes.len() {
                        if bytes[j] == b'"' {
                            let mut close_hashes = 0usize;
                            while close_hashes < hashes
                                && j + 1 + close_hashes < bytes.len()
                                && bytes[j + 1 + close_hashes] == b'#'
                            {
                                close_hashes += 1;
                            }
                            if close_hashes == hashes {
                                j += 1 + hashes;
                                break;
                            }
                        }
                        if bytes[j] == b'\n' {
                            out.push('\n');
                        }
                        j += 1;
                    }
                    out.push(' ');
                    i = j;
                    continue;
                }
            }
        }
        let b_str = i + 1 < bytes.len()
            && bytes[i] == b'b'
            && bytes[i + 1] == b'"'
            && (i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_'));
        if bytes[i] == b'"' || b_str {
            if b_str {
                i += 2;
            } else {
                i += 1;
            }
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i += 2;
                    continue;
                }
                if bytes[i] == b'"' {
                    i += 1;
                    break;
                }
                if bytes[i] == b'\n' {
                    out.push('\n');
                }
                i += 1;
            }
            out.push(' ');
            continue;
        }
        // Char/byte literals like '"' or '\'' without eating lifetimes like 'a.
        let char_quote = if i + 1 < bytes.len()
            && bytes[i] == b'b'
            && bytes[i + 1] == b'\''
            && (i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_'))
        {
            Some(i + 1)
        } else if bytes[i] == b'\'' {
            Some(i)
        } else {
            None
        };
        if let Some(q) = char_quote {
            let mut k = q + 1;
            let closed = if k < bytes.len() && bytes[k] == b'\\' {
                k += 2;
                while k < bytes.len() && k - q <= 12 && bytes[k] != b'\'' && bytes[k] != b'\n' {
                    k += 1;
                }
                k < bytes.len() && bytes[k] == b'\''
            } else if k < bytes.len() && bytes[k] != b'\n' && bytes[k] != b'\'' {
                let ch_len = source[k..]
                    .chars()
                    .next()
                    .map(|c| c.len_utf8())
                    .unwrap_or(1);
                k += ch_len;
                k < bytes.len() && bytes[k] == b'\''
            } else {
                false
            };
            if closed {
                out.push(' ');
                i = k + 1;
                continue;
            }
        }
        let ch = source[i..].chars().next().expect("valid utf8 boundary");
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn extract_braced_block(code: &str, open_brace_index: usize) -> Result<String, String> {
    let bytes = code.as_bytes();
    if bytes.get(open_brace_index) != Some(&b'{') {
        return Err("expected opening brace".to_string());
    }
    let mut depth = 0usize;
    for (rel, &byte) in bytes[open_brace_index..].iter().enumerate() {
        match byte {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    let end = open_brace_index + rel + 1;
                    return Ok(code[open_brace_index..end].to_string());
                }
            }
            _ => {}
        }
    }
    Err("unterminated braced block".to_string())
}

fn extract_fn_body(code: &str, signature: &str) -> Result<String, String> {
    let mut from = 0usize;
    while let Some(offset) = code[from..].find(signature) {
        let pos = from + offset;
        let boundary_ok = pos == 0
            || !code.as_bytes()[pos - 1].is_ascii_alphanumeric()
                && code.as_bytes()[pos - 1] != b'_';
        if boundary_ok {
            let after_sig = pos + signature.len();
            if let Some(brace_rel) = code[after_sig..].find('{') {
                return extract_braced_block(code, after_sig + brace_rel);
            }
        }
        from = pos + signature.len();
    }
    Err(format!("missing function signature {signature}"))
}

fn extract_loop_body(fn_body: &str) -> Result<String, String> {
    let bytes = fn_body.as_bytes();
    let mut from = 0usize;
    while let Some(offset) = fn_body[from..].find("loop") {
        let pos = from + offset;
        let prev_ok = pos == 0
            || matches!(
                bytes[pos - 1],
                b' ' | b'\t' | b'\n' | b'\r' | b'{' | b';' | b':'
            );
        let after = &fn_body[pos + "loop".len()..];
        let trimmed = after.trim_start();
        if prev_ok && trimmed.starts_with('{') {
            let brace_offset = fn_body.len() - trimmed.len();
            return extract_braced_block(fn_body, brace_offset);
        }
        from = pos + "loop".len();
    }
    Err("missing loop block inside serve".to_string())
}

fn top_level_in_braced_block(block: &str) -> String {
    let inner = block
        .strip_prefix('{')
        .and_then(|rest| rest.strip_suffix('}'))
        .unwrap_or(block);
    let mut out = String::with_capacity(inner.len());
    let mut depth = 0usize;
    for ch in inner.chars() {
        match ch {
            '{' => {
                depth += 1;
                out.push(' ');
            }
            '}' => {
                depth = depth.saturating_sub(1);
                out.push(' ');
            }
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    out
}

fn compact_ws(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn check_main_calls_worker_exit_status(source: &str) -> Result<(), String> {
    let code = code_only_source(source);
    let body = extract_fn_body(&code, "fn main(")?;
    let compact = compact_ws(&body);
    if compact.contains("Ok(handle) => worker_exit_status(handle.join())") {
        Ok(())
    } else {
        Err("fn main() does not map worker handle.join() through worker_exit_status".to_string())
    }
}

fn check_serve_calls_release_excess_line_capacity(source: &str) -> Result<(), String> {
    let code = code_only_source(source);
    let body = extract_fn_body(&code, "fn serve(")?;
    let loop_body = extract_loop_body(&body)?;
    let top_level = top_level_in_braced_block(&loop_body);
    let compact = compact_ws(&top_level);
    let answer_pos = compact
        .find("answer_line(")
        .ok_or_else(|| "serve loop does not call answer_line".to_string())?;
    if compact[answer_pos..].contains("release_excess_line_capacity(&mut line)") {
        Ok(())
    } else {
        Err(
            "serve loop does not call release_excess_line_capacity(&mut line) at top level after answer_line"
                .to_string(),
        )
    }
}

/// HARD-14. Amendment to HARD-13. `main` maps the worker thread
/// join through `worker_exit_status` and `serve` calls
/// `release_excess_line_capacity` inside its request loop after
/// `answer_line`, with controls proving removed or relocated calls fail.
#[test]
fn hard14_main_and_mcp_serve_call_their_hardening_helpers() {
    let main_src =
        std::fs::read_to_string(common::root().join("src/main.rs")).expect("read src/main.rs");
    let mcp_src =
        std::fs::read_to_string(common::root().join("src/mcp.rs")).expect("read src/mcp.rs");

    check_main_calls_worker_exit_status(&main_src).expect("main calls worker_exit_status");
    check_serve_calls_release_excess_line_capacity(&mcp_src)
        .expect("mcp serve calls release_excess_line_capacity");

    // Control mutations on main.rs: replacing or commenting out the call fails.
    let main_replaced = main_src.replacen(
        "worker_exit_status(handle.join())",
        "handle.join().unwrap_or(2)",
        1,
    );
    assert_ne!(main_replaced, main_src);
    assert!(check_main_calls_worker_exit_status(&main_replaced).is_err());

    let main_commented = main_src.replacen(
        "Ok(handle) => worker_exit_status(handle.join()),",
        "// Ok(handle) => worker_exit_status(handle.join()),\n        Ok(handle) => handle.join().unwrap_or(1),",
        1,
    );
    assert_ne!(main_commented, main_src);
    assert!(check_main_calls_worker_exit_status(&main_commented).is_err());

    let main_block_commented = main_src.replacen(
        "Ok(handle) => worker_exit_status(handle.join()),",
        "/* '\"' Ok(handle) => worker_exit_status(handle.join()) */ Ok(handle) => handle.join().unwrap_or(1),",
        1,
    );
    assert_ne!(main_block_commented, main_src);
    assert!(check_main_calls_worker_exit_status(&main_block_commented).is_err());

    // Control mutations on mcp.rs: deleting, commenting, or relocating fails.
    let mcp_deleted = mcp_src.replacen("release_excess_line_capacity(&mut line);", "", 1);
    assert_ne!(mcp_deleted, mcp_src);
    assert!(check_serve_calls_release_excess_line_capacity(&mcp_deleted).is_err());

    let mcp_commented = mcp_src.replacen(
        "release_excess_line_capacity(&mut line);",
        "// release_excess_line_capacity(&mut line);",
        1,
    );
    assert_ne!(mcp_commented, mcp_src);
    assert!(check_serve_calls_release_excess_line_capacity(&mcp_commented).is_err());

    let mcp_before_loop = mcp_deleted.replacen(
        "loop {",
        "release_excess_line_capacity(&mut line);\n    loop {",
        1,
    );
    assert!(mcp_before_loop.contains("release_excess_line_capacity(&mut line);\n    loop {"));
    assert!(check_serve_calls_release_excess_line_capacity(&mcp_before_loop).is_err());

    let mcp_before_answer = mcp_deleted.replacen(
        "line.clear();",
        "line.clear();\n        release_excess_line_capacity(&mut line);",
        1,
    );
    assert!(
        mcp_before_answer
            .contains("line.clear();\n        release_excess_line_capacity(&mut line);")
    );
    assert!(check_serve_calls_release_excess_line_capacity(&mcp_before_answer).is_err());

    let mcp_inside_if_let = mcp_deleted.replacen(
        "if let Some(response) = answer_line(&line) {",
        "if let Some(response) = answer_line(&line) {\n            release_excess_line_capacity(&mut line);",
        1,
    );
    assert!(
        mcp_inside_if_let
            .contains("answer_line(&line) {\n            release_excess_line_capacity(&mut line);")
    );
    assert!(check_serve_calls_release_excess_line_capacity(&mcp_inside_if_let).is_err());
}
