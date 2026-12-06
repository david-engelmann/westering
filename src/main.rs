//! Command line entry point, the westering binary.
//!
//! Subcommands
//!   detect     run the stall detectors over a trace file or a log
//!   import     print the native trace a tool call log imports to
//!   intervene  run a scripted sandbox session
//!   mcp        serve detect and intervene as tools over the Model
//!              Context Protocol
//!
//! The root also takes the version flag.
//!
//! The argument parsing is clap. Before clap sees the arguments,
//! a preprocess walks them with the argparse scan rules the
//! command line keeps. It joins onto their flags the values that
//! scan takes, fires help where that scan fires it, and
//! duplicates a separator token that scan refuses, so the
//! command line keeps one behaviour, the same subcommands and
//! flags, misuse at exit status 2, help at exit status 0, and
//! unambiguous long flag abbreviations still executing. Help text and malformed invocation error text are
//! clap's own forms. The documents the tool emits and the one
//! error line discipline for its own refusals are unchanged. An
//! internal failure outside the tool's own refusals answers at
//! status 1, and a standard output failure that surfaces only at
//! its exit flush answers at status 120. Errors in main ride on
//! anyhow. The library's error types derive thiserror.

// The binary answers every failure with one error line and never
// with a panic, so the panic lints are on for every build but the
// unit test harness. Launch slice PANIC-1.
#![cfg_attr(
    not(test),
    warn(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing,
        clippy::unreachable
    )
)]

use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Args, CommandFactory, Parser, Subcommand};

use westering::import::{self, Format, LoadLogError, ProgressRule};
use westering::json::{self, Value};
use westering::otel::{self, ToolSpan};
use westering::pyjson::decimal_digit_value;
use westering::{
    FixtureLoadError, FixturePlayer, JudgmentSource, LoadTraceError, RunSessionError, Trace,
    detect, load_trace, run_session, scenario_names, scenarios,
};

mod mcp;

#[derive(Parser)]
#[command(
    about = "Finds where an AI agent got stuck in a recorded trace or tool call log, looping on the same calls or fixated on one tool, and replays scripted scenarios offline to test which rescue, from a nudge to a fork, clears a stall.",
    bin_name = "westering",
    version,
    subcommand_required = true,
    infer_long_args = true,
    disable_help_subcommand = true
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Run the stall detectors over a trace file or a tool call log.
    #[command(infer_long_args = true, args_override_self = true)]
    Detect(DetectArgs),
    /// Print the native trace a tool call log imports to.
    #[command(infer_long_args = true, args_override_self = true)]
    Import(ImportArgs),
    /// Run a scripted sandbox session.
    #[command(infer_long_args = true, args_override_self = true)]
    Intervene(InterveneArgs),
    /// Serve the Model Context Protocol over standard input and output.
    #[command(infer_long_args = true, args_override_self = true)]
    Mcp,
}

#[derive(Args)]
struct DetectArgs {
    /// Path to a trace file or a tool call log.
    #[arg(long)]
    trace: PathBuf,
    /// How to read the file.
    #[arg(long, default_value = "trace", value_parser = format_value_parser())]
    format: String,
    /// The rule that marks a logged call as progress, tool-result when not named.
    #[arg(long, value_parser = progress_value_parser())]
    progress: Option<String>,
    /// The output form, json for the document or otlp for an OpenTelemetry trace export request.
    #[arg(long, default_value = "json", value_parser = output_value_parser())]
    output: String,
}

#[derive(Args)]
struct ImportArgs {
    /// Path to a trace file or a tool call log.
    #[arg(long)]
    trace: PathBuf,
    /// How to read the file.
    #[arg(long, default_value = "auto", value_parser = format_value_parser())]
    format: String,
    /// The rule that marks a logged call as progress, tool-result when not named.
    #[arg(long, value_parser = progress_value_parser())]
    progress: Option<String>,
    /// The output form, json for the document or otlp for an OpenTelemetry trace export request.
    #[arg(long, default_value = "json", value_parser = output_value_parser())]
    output: String,
}

#[derive(Args)]
struct InterveneArgs {
    /// The scripted scenario to run.
    #[arg(long, value_parser = scenario_value_parser())]
    scenario: String,
    /// Path to a directory of recorded judgment fixtures.
    #[arg(long)]
    fixtures: Option<PathBuf>,
    /// The output form, json for the session record or otlp for an OpenTelemetry trace export request.
    #[arg(long, default_value = "json", value_parser = output_value_parser())]
    output: String,
}

fn scenario_value_parser() -> clap::builder::PossibleValuesParser {
    clap::builder::PossibleValuesParser::new(scenario_names())
}

/// How the detect input is read, the native trace reader, the
/// importer in one log format, or the sniff that picks one of the
/// two for a file.
#[derive(Clone, Copy, Debug, PartialEq)]
enum ReadAs {
    Native,
    Log(Format),
    Auto,
}

/// The format names in the order the command line and the MCP
/// schema list them, each with the reading it names. The clap
/// parsers, the MCP input schema, and the MCP refusal text all read
/// this one table, so the names cannot drift apart.
const FORMATS: [(&str, ReadAs); 5] = [
    ("trace", ReadAs::Native),
    ("openai", ReadAs::Log(Format::Openai)),
    ("anthropic", ReadAs::Log(Format::Anthropic)),
    ("otel", ReadAs::Log(Format::Otel)),
    ("auto", ReadAs::Auto),
];

/// The progress rule names, each with the rule it names, read by
/// the same three surfaces as the format table.
const PROGRESS_RULES: [(&str, ProgressRule); 2] = [
    ("tool-result", ProgressRule::ToolResult),
    ("call-result", ProgressRule::CallResult),
];

/// The format names in table order.
fn format_names() -> Vec<&'static str> {
    FORMATS.iter().map(|(name, _)| *name).collect()
}

/// The progress rule names in table order.
fn progress_names() -> Vec<&'static str> {
    PROGRESS_RULES.iter().map(|(name, _)| *name).collect()
}

/// The reading a format name names, or None for a name outside
/// the table.
fn read_as_named(name: &str) -> Option<ReadAs> {
    FORMATS
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, read_as)| *read_as)
}

/// The rule a progress rule name names, or None for a name outside
/// the table.
fn progress_named(name: &str) -> Option<ProgressRule> {
    PROGRESS_RULES
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, rule)| *rule)
}

fn format_value_parser() -> clap::builder::PossibleValuesParser {
    clap::builder::PossibleValuesParser::new(format_names())
}

fn progress_value_parser() -> clap::builder::PossibleValuesParser {
    clap::builder::PossibleValuesParser::new(progress_names())
}

/// The output forms the detect, import and intervene commands take,
/// the JSON document and the OTLP/JSON request.
const OUTPUTS: [&str; 2] = ["json", "otlp"];

fn output_value_parser() -> clap::builder::PossibleValuesParser {
    clap::builder::PossibleValuesParser::new(OUTPUTS)
}

/// Whether an output flag names the OTLP/JSON request.
fn otlp(output: &str) -> bool {
    output == "otlp"
}

/// An internal failure outside the tool's own refusals, such as a
/// document nested past a reader ceiling.
///
/// The binary carries the failure in its own type and main
/// answers it with status 1 and one error line, where every
/// other refusal answers with status 2.
#[derive(Debug)]
struct Uncaught(String);

impl std::fmt::Display for Uncaught {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Uncaught {}

/// A standard output failure discovered only when the output
/// buffer is flushed as the tool exits.
///
/// The tool holds printed output in a buffer of 8192 bytes, so
/// a failure under a smaller output is never discovered during
/// the run. It surfaces at the shutdown flush, so the binary
/// carries the failure in its own type and main answers it with
/// status 120 and one error line.
#[derive(Debug)]
struct FailedFlush(String);

impl std::fmt::Display for FailedFlush {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for FailedFlush {}

/// The size of the buffer the tool holds its printed
/// output in, in bytes. A printed output of this size or more
/// is written through as it is printed, so a failure under it
/// surfaces during the run, and a smaller output is flushed
/// only as the tool exits.
const STDOUT_BUFFER_BYTES: usize = 8192;

fn print_out(text: &str) -> anyhow::Result<()> {
    let stdout = std::io::stdout();
    let mut lock = stdout.lock();
    lock.write_all(text.as_bytes())
        .and_then(|()| lock.flush())
        .map_err(|error| {
            let message = format!("stdout: {}", error);
            if text.len() < STDOUT_BUFFER_BYTES {
                anyhow::Error::new(FailedFlush(message))
            } else {
                anyhow::Error::new(Uncaught(message))
            }
        })
}

/// The document the detect command prints for a trace, its id and
/// its detections.
fn detect_document(trace: &Trace) -> Value {
    Value::object(vec![
        ("trace_id".to_string(), Value::Str(trace.trace_id.clone())),
        ("detections".to_string(), Value::List(detect(trace))),
    ])
}

/// Read a trace file as the detect command reads it. A refusal
/// carries the text of its one error line, and a document nested
/// past the reader ceiling is an internal failure.
fn read_trace_file(path: &Path) -> anyhow::Result<Trace> {
    load_trace(path).map_err(|error| match error {
        LoadTraceError::Trace(refusal) => anyhow::Error::new(refusal),
        LoadTraceError::TooDeep(display) => anyhow::Error::new(Uncaught(format!(
            "trace file is nested too deeply, {}",
            display
        ))),
    })
}

/// The refusal of a progress rule beside the trace format.
const PROGRESS_ON_TRACE: &str =
    "progress applies only to an imported format, not to the trace format";

/// The refusal of the auto format on an inline document, which has
/// no file for the sniff to read.
const AUTO_INLINE: &str = "format auto reads a file, so it takes path and not trace";

/// Where the detect input comes from, a file the command line or
/// the MCP tool names, or a document the MCP tool carries inline.
enum Input<'a> {
    File(&'a Path),
    Inline(&'a Value),
}

/// Answer a log file failure on the error path. A refusal answers
/// at status 2, and a log nested past the reader ceiling is an
/// internal failure at status 1, as a trace file nested too deeply
/// is.
fn log_failure(error: LoadLogError) -> anyhow::Error {
    match error {
        LoadLogError::Import(refusal) => anyhow::Error::new(refusal),
        LoadLogError::TooDeep(display) => anyhow::Error::new(Uncaught(format!(
            "log file is nested too deeply, {}",
            display
        ))),
    }
}

/// Read the detect input the way the format names, the one reader
/// the detect command, the import command, and the MCP detect tool
/// all use.
///
/// The auto format takes a file alone, and a progress rule beside
/// the trace format is refused, both before anything is read. Under
/// auto the file is sniffed first, a native trace is read by the
/// trace reader, where a progress rule is refused as beside the
/// trace format, a log is read by the importer in the format
/// sniffed, and a file of neither kind is refused. An imported
/// format runs under the rule tool-result when none is named. A file
/// read under the otel format answers the tool span of each event
/// beside the trace, so a stall span can join the trace it was found
/// in, and every other input answers none.
fn read_trace_input(
    input: Input<'_>,
    read_as: ReadAs,
    progress: Option<ProgressRule>,
) -> anyhow::Result<(Trace, Option<Vec<ToolSpan>>)> {
    if read_as == ReadAs::Auto && matches!(input, Input::Inline(_)) {
        return Err(anyhow::anyhow!(AUTO_INLINE));
    }
    if read_as == ReadAs::Native && progress.is_some() {
        return Err(anyhow::anyhow!(PROGRESS_ON_TRACE));
    }
    let rule = progress.unwrap_or(ProgressRule::ToolResult);
    match (read_as, input) {
        (ReadAs::Native, Input::File(path)) => Ok((read_trace_file(path)?, None)),
        (ReadAs::Native, Input::Inline(document)) => Ok((Trace::from_dict(document)?, None)),
        (ReadAs::Log(format), Input::File(path)) => read_log_file(path, format, rule),
        (ReadAs::Log(format), Input::Inline(document)) => Ok((
            import::import_log(&json::to_compact_string(document), format, rule, "inline")?,
            None,
        )),
        (ReadAs::Auto, Input::File(path)) => import::load_auto(path, progress).map_err(log_failure),
        (ReadAs::Auto, Input::Inline(_)) => Err(anyhow::anyhow!(AUTO_INLINE)),
    }
}

/// Import a log file in a format, keeping the tool spans of an
/// OpenTelemetry export.
fn read_log_file(
    path: &Path,
    format: Format,
    rule: ProgressRule,
) -> anyhow::Result<(Trace, Option<Vec<ToolSpan>>)> {
    if format == Format::Otel {
        let read = otel::load_otel(path, rule).map_err(log_failure)?;
        return Ok((read.trace, Some(read.spans)));
    }
    Ok((
        import::load_log(path, format, rule).map_err(log_failure)?,
        None,
    ))
}

/// The reading and the rule the command line flags name. The clap
/// parsers take only the names in the two tables, so a name outside
/// them never arrives here, and one would be refused in the words
/// the MCP tool refuses it with.
fn flags_reading(
    format: &str,
    progress: Option<&str>,
) -> anyhow::Result<(ReadAs, Option<ProgressRule>)> {
    let read_as = read_as_named(format)
        .ok_or_else(|| anyhow::anyhow!("format must be one of {}", spoken_list(&format_names())))?;
    let rule = match progress {
        None => None,
        Some(name) => Some(progress_named(name).ok_or_else(|| {
            anyhow::anyhow!("progress must be one of {}", spoken_list(&progress_names()))
        })?),
    };
    Ok((read_as, rule))
}

/// The items joined with commas and a final and.
fn spoken_list(items: &[&str]) -> String {
    match items.split_last() {
        None => String::new(),
        Some((last, [])) => (*last).to_string(),
        Some((last, rest)) => format!("{} and {}", rest.join(", "), last),
    }
}

/// The native trace document the import command prints, the four
/// fields the trace reader holds, so detect reads it back to the
/// same trace.
fn trace_document(trace: &Trace) -> Value {
    Value::object(vec![
        ("trace_id".to_string(), Value::Str(trace.trace_id.clone())),
        ("goal".to_string(), Value::Str(trace.goal.clone())),
        (
            "tools_available".to_string(),
            Value::List(
                trace
                    .tools_available
                    .iter()
                    .map(|tool| Value::Str(tool.clone()))
                    .collect(),
            ),
        ),
        (
            "events".to_string(),
            Value::List(trace.events.iter().map(|event| event.to_value()).collect()),
        ),
    ])
}

/// Run a scripted session as the intervene command runs it, with
/// the recorded judgments of a fixtures directory when one is
/// named, and answer the session record.
fn intervene_document(scenario: &str, fixtures: Option<&Path>) -> anyhow::Result<Value> {
    let player = match fixtures {
        Some(directory) => Some(FixturePlayer::new(directory).map_err(|error| match error {
            FixtureLoadError::Judgment(refusal) => anyhow::Error::new(refusal),
            FixtureLoadError::TooDeep(display) => anyhow::Error::new(Uncaught(format!(
                "fixture file is nested too deeply, {}",
                display
            ))),
        })?),
        None => None,
    };
    let judgments: Option<&dyn JudgmentSource> =
        player.as_ref().map(|item| item as &dyn JudgmentSource);
    run_session(scenario, judgments).map_err(|error| match error {
        RunSessionError::UnknownScenario(name) => {
            anyhow::anyhow!("unknown scenario {}", name)
        }
        RunSessionError::Ladder(refusal) => anyhow::Error::new(Uncaught(refusal.0.clone())),
    })
}

/// The text the detect and intervene commands print for a
/// document, the pretty form followed by one newline.
fn document_text(document: &Value) -> String {
    json::to_pretty_string(document) + "\n"
}

fn cmd_detect(args: &DetectArgs) -> anyhow::Result<i32> {
    let (read_as, rule) = flags_reading(&args.format, args.progress.as_deref())?;
    let (trace, spans) = read_trace_input(Input::File(&args.trace), read_as, rule)?;
    let document = if otlp(&args.output) {
        otel::detect_request(&trace, spans.as_deref(), &detect(&trace))
    } else {
        detect_document(&trace)
    };
    print_out(&document_text(&document))?;
    Ok(0)
}

fn cmd_import(args: &ImportArgs) -> anyhow::Result<i32> {
    let (read_as, rule) = flags_reading(&args.format, args.progress.as_deref())?;
    let (trace, _) = read_trace_input(Input::File(&args.trace), read_as, rule)?;
    let document = if otlp(&args.output) {
        otel::trace_request(&trace)
    } else {
        trace_document(&trace)
    };
    print_out(&document_text(&document))?;
    Ok(0)
}

fn cmd_intervene(args: &InterveneArgs) -> anyhow::Result<i32> {
    let record = intervene_document(&args.scenario, args.fixtures.as_deref())?;
    let document = match scenarios()
        .iter()
        .find(|scenario| scenario.name == args.scenario)
    {
        Some(scenario) if otlp(&args.output) => otel::session_request(scenario, &record),
        _ => record,
    };
    print_out(&document_text(&document))?;
    Ok(0)
}

/// The exit status an error from a command answers with.
///
/// An internal failure outside the tool's own refusals answers
/// at status 1. A standard output failure discovered only at the
/// exit flush answers with status 120. Every other refusal the tool makes answers with
/// status 2.
fn refusal_status(error: &anyhow::Error) -> u8 {
    if error.downcast_ref::<FailedFlush>().is_some() {
        return 120;
    }
    if error.downcast_ref::<Uncaught>().is_some() {
        return 1;
    }
    2
}

/// Whether the token after its dash reads as a negative number
/// under the argparse pattern, one run of decimal digits, or a
/// run of digits, a point, and another run. The digit set is the
/// full Unicode decimal set, as argparse's pattern reads it.
fn is_negative_number(token: &str) -> bool {
    let Some(body) = token.strip_prefix('-') else {
        return false;
    };
    let digit = |ch: char| decimal_digit_value(ch).is_some();
    if !body.is_empty() && body.chars().all(digit) {
        return true;
    }
    match body.split_once('.') {
        Some((whole, fraction)) => {
            whole.chars().all(digit) && !fraction.is_empty() && fraction.chars().all(digit)
        }
        None => false,
    }
}

/// Whether the negative number pattern matches the token, where
/// the pattern's end anchor also matches just before one
/// trailing newline, as argparse's pattern does.
fn negative_number_matches(token: &str) -> bool {
    is_negative_number(token) || token.strip_suffix('\n').is_some_and(is_negative_number)
}

/// Whether a token reads as a positional string rather than as
/// an option, the classification argparse makes when it
/// meets the token. A bare word and a lone dash are positional.
/// A dash token carrying a space reads as positional whatever
/// its prefix, the one exception being the short help family,
/// whose letter after the dash decides ahead of the space rule,
/// as argparse refuses a help token with a trailing
/// word in a value position rather than consuming it. A dash
/// token without a space is positional only when it matches
/// the negative number pattern. Any long token without a space
/// is an option.
fn reads_as_positional(token: &str) -> bool {
    if token == "--" {
        return false;
    }
    if !token.starts_with('-') || token == "-" {
        return true;
    }
    if token.chars().nth(1) == Some('h') {
        return false;
    }
    if token.contains(' ') {
        return true;
    }
    if token.starts_with("--") {
        return false;
    }
    negative_number_matches(token)
}

/// One subcommand of the command line, with the long flags the
/// derive model declares for it.
///
/// The flag tables of the preprocess come from clap's own model
/// of the derive structs, read through the command factory, so
/// the derive model stays the one owner of the flag set and this
/// layer restates none of it.
struct SubcommandSpec {
    name: String,
    value_flags: Vec<String>,
    longs: Vec<String>,
    /// The value flags that declare a fixed set of possible
    /// values, with the values clap's own model declares for
    /// them. argparse validates such a value when it
    /// consumes it, so the walk below validates it at the same
    /// moment rather than after a later help token has fired.
    choices: Vec<(String, Vec<String>)>,
}

fn subcommand_specs() -> Vec<SubcommandSpec> {
    Cli::command()
        .get_subcommands()
        .map(|sub| {
            let mut value_flags: Vec<String> = Vec::new();
            let mut longs: Vec<String> = Vec::new();
            let mut choices: Vec<(String, Vec<String>)> = Vec::new();
            for arg in sub.get_arguments() {
                let Some(long) = arg.get_long() else {
                    continue;
                };
                let name = format!("--{}", long);
                if !longs.contains(&name) {
                    longs.push(name.clone());
                }
                if matches!(arg.get_action(), clap::ArgAction::Set) {
                    value_flags.push(name.clone());
                    let possible: Vec<String> = arg
                        .get_possible_values()
                        .iter()
                        .map(|value| value.get_name().to_string())
                        .collect();
                    if !possible.is_empty() {
                        choices.push((name, possible));
                    }
                }
            }
            if !longs.iter().any(|long| long == "--help") {
                longs.push("--help".to_string());
            }
            SubcommandSpec {
                name: sub.get_name().to_string(),
                value_flags,
                longs,
                choices,
            }
        })
        .collect()
}

/// Whether a value handed to one of a subcommand's flags
/// violates the fixed set that flag declares. A flag outside
/// the choices table declares no set and takes any value, as
/// argparse takes it.
fn choice_violation(spec: &SubcommandSpec, flag: &str, value: &str) -> bool {
    spec.choices
        .iter()
        .find(|(name, _)| name == flag)
        .is_some_and(|(_, values)| !values.iter().any(|item| item == value))
}

/// How a token reads as a help token, or at the root as a version
/// token, on the current parser.
enum HelpRead {
    /// Not a token of that action.
    No,
    /// The action fires.
    Fire,
    /// A token of that action carrying an explicit value, an error
    /// in both parsers. The scan carries the token in the form clap
    /// refuses in its own voice, and nothing later can fire help or
    /// version.
    Refuse(OsString),
}

/// Read a token as a help token against the long flags of the
/// parser the scan stands on. argparse fires help when
/// its scan reaches the token, ahead of extra tokens it has
/// already collected, and it refuses a help token that carries an
/// explicit value, ahead of any help token that follows. A short
/// help token fires when its bundle continues with anything but
/// an equals sign or a dash, the two continuations the parser
/// reads as an explicit value arriving with the token.
fn help_read(token: &str, longs: &[String]) -> HelpRead {
    action_read(token, longs, "--help", 'h')
}

/// Read a token as a version token against the root longs, by the
/// rules help_read reads a help token with. argparse's version
/// action fires where the scan reaches it, ahead of extra tokens
/// already collected, and refuses a version token carrying an
/// explicit value, as it does the help action. The walk reads a
/// version token at the root alone, since the version flag stands
/// on the root command alone.
fn version_read(token: &str, longs: &[String]) -> HelpRead {
    action_read(token, longs, "--version", 'V')
}

/// Read a token as a token of the action whose long spelling and
/// short letter are given. A long token fires when its name is a
/// prefix of that long and of no other long in the set, and it is
/// refused as written when it carries a value. A short token whose
/// letter after the dash is the action's fires unless its next
/// character is an equals sign or a dash, which it is refused for,
/// carried in the long form with its value.
fn action_read(token: &str, longs: &[String], long: &str, short: char) -> HelpRead {
    if token.starts_with("--") {
        let name = token.split('=').next().unwrap_or(token);
        if name.len() > 2 {
            let matches: Vec<&String> = longs
                .iter()
                .filter(|known| known.starts_with(name))
                .collect();
            if let [only] = matches.as_slice()
                && *only == long
            {
                if token.contains('=') {
                    return HelpRead::Refuse(OsString::from(token));
                }
                return HelpRead::Fire;
            }
        }
        return HelpRead::No;
    }
    if token.starts_with('-') && token.chars().nth(1) == Some(short) {
        return match token.chars().nth(2) {
            None => HelpRead::Fire,
            Some('=') => HelpRead::Refuse(OsString::from(format!("{}={}", long, &token[3..]))),
            Some('-') => HelpRead::Refuse(OsString::from(format!("{}={}", long, &token[2..]))),
            Some(_) => HelpRead::Fire,
        };
    }
    HelpRead::No
}

/// The outcome of the preprocessed argument walk.
enum Preprocess {
    /// Hand these arguments to clap.
    Run(Vec<OsString>),
    /// Print the help of the named subcommand parser, or of the
    /// top level parser when the name is absent, at status 0.
    FireHelp(Option<String>),
    /// Print the version at status 0.
    FireVersion,
}

/// The long flags the walk reads help and version tokens against
/// on the root, held by hand at the help long and the version long.
///
/// The root command declares no long but --help and --version, so
/// the hand set holds those two in the order clap builds them. The
/// set stands in one named place so the guard pin in the unit tests
/// below reads the same construction the walk reads, and the
/// contract states the pin that proves the hand set and the
/// derived set equal.
fn root_longs() -> Vec<String> {
    vec!["--help".to_string(), "--version".to_string()]
}

/// Walk the arguments with argparse's scan rules and prepare
/// them for clap.
///
/// At the root the walk reads a version token as it reads a help
/// token, firing it where the scan reaches it and refusing it when
/// it carries a value, after the help read, so a bundle fires the
/// action of its first letter.
///
/// argparse consumes its arguments from the left. A
/// value flag takes the next token when that token reads as a
/// positional string, and this walk joins such a value onto its
/// flag in the equals form. A flag that declares a fixed set of
/// values has its value validated as it is consumed, in the
/// joined form and the attached form alike, and a value outside
/// the set is an error the parser exits on at once, so the walk
/// stops there and hands the invocation to clap untouched rather
/// than letting a later help token fire over it. A value flag
/// that meets an option token is an error the parser exits on
/// at once, as are a word the subcommand slot cannot take and a
/// help token carrying an explicit value, and past any of those
/// this walk hands the arguments to clap untouched, since clap
/// refuses the same invocation in its own voice. Help fires
/// where the scan reaches it, ahead of extra tokens already
/// collected, and this walk answers a fired help token itself.
/// A separator token ends the scan. argparse refuses
/// a separator that follows an otherwise complete invocation,
/// where clap accepts it silently, so this walk duplicates the
/// separator and clap refuses the copy as an unexpected
/// argument in its own voice.
fn preprocess(tokens: &[OsString]) -> Preprocess {
    let specs = subcommand_specs();
    let root_longs = root_longs();
    let mut out: Vec<OsString> = Vec::new();
    let mut current: Option<&SubcommandSpec> = None;
    let mut pending: Option<(&SubcommandSpec, String)> = None;
    let mut blocked = false;
    let mut separator: Option<usize> = None;
    for token in tokens {
        if separator.is_some() || blocked {
            out.push(token.clone());
            continue;
        }
        let text = token.to_string_lossy().into_owned();
        if let Some((spec, flag_name)) = pending.take() {
            if text == "--" {
                separator = Some(out.len());
                out.push(token.clone());
            } else if reads_as_positional(&text) {
                if choice_violation(spec, &flag_name, &text) {
                    blocked = true;
                    out.push(token.clone());
                } else {
                    // The pending flag was the last token pushed, so
                    // the value joins onto it in place.
                    match out.last_mut() {
                        Some(flag) => {
                            flag.push("=");
                            flag.push(token);
                        }
                        None => out.push(token.clone()),
                    }
                }
            } else {
                blocked = true;
                out.push(token.clone());
            }
            continue;
        }
        if text == "--" {
            separator = Some(out.len());
            out.push(token.clone());
            continue;
        }
        // A token that begins with two dashes and an equals sign
        // names the empty long, a prefix of every long the parser
        // holds, and argparse refuses it where its scan reaches it,
        // as ambiguous among those longs or, where help is the one
        // long, as help carrying an explicit value. No help or
        // version token behind it fires, so the walk hands the rest
        // to clap untouched, and clap refuses the token in its own
        // voice at the same status.
        if text.starts_with("--=") {
            blocked = true;
            out.push(token.clone());
            continue;
        }
        let longs: &[String] = match current {
            Some(spec) => &spec.longs,
            None => &root_longs,
        };
        match help_read(&text, longs) {
            HelpRead::Fire => {
                return Preprocess::FireHelp(current.map(|spec| spec.name.clone()));
            }
            HelpRead::Refuse(replacement) => {
                blocked = true;
                out.push(replacement);
                continue;
            }
            HelpRead::No => {}
        }
        if current.is_none() {
            match version_read(&text, &root_longs) {
                HelpRead::Fire => return Preprocess::FireVersion,
                HelpRead::Refuse(replacement) => {
                    blocked = true;
                    out.push(replacement);
                    continue;
                }
                HelpRead::No => {}
            }
        }
        let Some(spec) = current else {
            if let Some(found) = specs.iter().find(|spec| spec.name == text) {
                current = Some(found);
                out.push(token.clone());
                continue;
            }
            if reads_as_positional(&text) {
                blocked = true;
            }
            out.push(token.clone());
            continue;
        };
        if text.starts_with("--") {
            let name = text.split('=').next().unwrap_or(&text);
            let matched: Vec<&String> = spec
                .value_flags
                .iter()
                .filter(|flag| flag.starts_with(name))
                .collect();
            if let [only] = matched.as_slice() {
                let canonical = (*only).clone();
                match text.split_once('=') {
                    Some((_, value)) => {
                        if choice_violation(spec, &canonical, value) {
                            blocked = true;
                        }
                    }
                    None => {
                        pending = Some((spec, canonical));
                    }
                }
                out.push(token.clone());
                continue;
            }
        }
        out.push(token.clone());
    }
    if let Some(index) = separator {
        out.insert(index + 1, OsString::from("--"));
    }
    Preprocess::Run(out)
}

/// Answer a clap error the way the command line answers it.
///
/// An error clap prints to standard error, a malformed
/// invocation, is printed there and answered with its own exit
/// code. An error clap prints to standard output is the help
/// text, and help output takes the failed write discipline of
/// every document the tool prints, because help goes to the
/// same buffered standard output the documents do. The help is rendered and passed through print_out, so a
/// standard output that cannot take the bytes answers at the
/// status the failure family carries, 120 under a small output
/// and 1 under a larger one, with the tool's one error line,
/// rather than exiting 0 over a print whose failure was
/// discarded.
fn answer_clap_error(error: clap::Error) -> u8 {
    if error.use_stderr() {
        let code = error.exit_code();
        let _ = error.print();
        return code as u8;
    }
    let text = error.render().to_string();
    match print_out(&text) {
        Ok(()) => error.exit_code() as u8,
        Err(failure) => {
            let _ = writeln!(std::io::stderr(), "error: {}", failure);
            refusal_status(&failure)
        }
    }
}

/// Answer a fired help or version token by handing clap the one
/// invocation that displays it, so the text is clap's own and it
/// passes through the failed write discipline of answer_clap_error.
fn answer_display(argv: Vec<OsString>) -> u8 {
    match Cli::try_parse_from(argv) {
        Ok(_) => 0,
        Err(error) => answer_clap_error(error),
    }
}

/// Map a worker thread join outcome to its process exit status,
/// turning a worker thread panic into exit status 1.
fn worker_exit_status(outcome: std::thread::Result<u8>) -> u8 {
    outcome.unwrap_or(1)
}

fn main() -> ExitCode {
    // The reader accepts documents nested thousands of
    // containers deep before its own ceiling refuses them, and
    // the reader, writer, and value walks recurse once per
    // container on the deepest path. The
    // binary therefore runs on a worker thread with a stack sized
    // for that depth, so a document at the ceiling is refused or
    // carried on the tool's own terms and never on the stack's.
    let status = match std::thread::Builder::new()
        .stack_size(512 * 1024 * 1024)
        .spawn(run)
    {
        Ok(handle) => worker_exit_status(handle.join()),
        Err(_) => run(),
    };
    ExitCode::from(status)
}

fn run() -> u8 {
    let mut args = std::env::args_os();
    let program = args.next().unwrap_or_else(|| OsString::from("westering"));
    let rest: Vec<OsString> = args.collect();
    let joined = match preprocess(&rest) {
        Preprocess::Run(joined) => joined,
        Preprocess::FireHelp(subcommand) => {
            let mut argv = vec![program];
            if let Some(name) = subcommand {
                argv.push(OsString::from(name));
            }
            argv.push(OsString::from("--help"));
            return answer_display(argv);
        }
        Preprocess::FireVersion => {
            return answer_display(vec![program, OsString::from("--version")]);
        }
    };
    let cli = match Cli::try_parse_from(std::iter::once(program).chain(joined)) {
        Ok(cli) => cli,
        Err(error) => return answer_clap_error(error),
    };
    let outcome = match &cli.command {
        Command::Detect(args) => cmd_detect(args),
        Command::Import(args) => cmd_import(args),
        Command::Intervene(args) => cmd_intervene(args),
        Command::Mcp => mcp::serve(),
    };
    match outcome {
        Ok(code) => code as u8,
        Err(error) => {
            let _ = writeln!(std::io::stderr(), "error: {}", error);
            refusal_status(&error)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Derive the root long set from the built command in the
    /// same manner subcommand_specs derives the long set of a
    /// subcommand, collecting the long of every argument the root
    /// command carries and completing the set with the help long
    /// where it stands absent.
    fn derived_root_longs() -> Vec<String> {
        let mut command = Cli::command();
        command.build();
        let mut longs: Vec<String> = Vec::new();
        for arg in command.get_arguments() {
            let Some(long) = arg.get_long() else {
                continue;
            };
            let name = format!("--{}", long);
            if !longs.contains(&name) {
                longs.push(name);
            }
        }
        if !longs.iter().any(|long| long == "--help") {
            longs.push("--help".to_string());
        }
        longs
    }

    /// The root command declares no long but --help and --version,
    /// and the hand set the walk reads on the root holds those two.
    /// A long added to the root command breaks the first assertion,
    /// and an edit to the hand set alone breaks the second, so
    /// neither change leaves the hand set standing behind the
    /// parser in silence. The derivation completes the set with
    /// the help long where it stands absent, so the guard runs
    /// one way and the help long's own presence on the root stands
    /// pinned by the corpus help cases rather than by this pin.
    //
    // Altered by the launch slice command line wiring, CLI-5. The
    // root command gained the version flag, so the derived set and
    // the expected list gained the version long after the help
    // long, and the pin's name, which said the set held the help
    // long alone, moved with it. The guard is otherwise unchanged.
    #[test]
    fn root_long_set_is_the_help_and_version_longs() {
        let derived = derived_root_longs();
        assert_eq!(derived, vec!["--help".to_string(), "--version".to_string()]);
        assert_eq!(root_longs(), derived);
    }

    /// Collect the help short of every command in the tree,
    /// walking the root command and every subcommand in turn and
    /// finding on each the argument whose long is the help long.
    fn collect_help_shorts(command: &clap::Command, shorts: &mut Vec<Option<char>>) {
        let arg = command
            .get_arguments()
            .find(|arg| arg.get_long() == Some("help"))
            .expect("every command must have a --help argument");
        shorts.push(arg.get_short());
        for subcommand in command.get_subcommands() {
            collect_help_shorts(subcommand, shorts);
        }
    }

    /// The two reads of the walk test the second character of a
    /// token against the letter h in every context they reach,
    /// because the help argument of every command in the tree
    /// carries the short h. A help short customized to another
    /// letter on any command breaks this pin, and a command
    /// carrying no help argument breaks it, so neither change
    /// leaves the reads standing behind the parser in silence.
    #[test]
    fn help_short_of_every_command_is_h() {
        let mut command = Cli::command();
        command.build();
        let mut shorts: Vec<Option<char>> = Vec::new();
        collect_help_shorts(&command, &mut shorts);
        // The count moved from three to four when the launch slice
        // MCP server added the mcp subcommand, MCP-14, the root and
        // the three subcommands. It moved from four to five when the
        // launch slice command line wiring added the import
        // subcommand, CLI-5, the root and the four subcommands.
        assert_eq!(shorts.len(), 5, "the count of the commands in the tree");
        assert!(
            shorts.iter().all(|short| *short == Some('h')),
            "every help short is the letter h, got {shorts:?}"
        );
    }

    /// Run the walk over a token stream and answer the token
    /// list it hands to clap, in text form. A stream on which
    /// help fires fails here instead of answering, so a pin
    /// expecting a run reads a fired help as a failure.
    fn walk_run(tokens: &[&str]) -> Vec<String> {
        let owned: Vec<OsString> = tokens.iter().map(OsString::from).collect();
        match preprocess(&owned) {
            Preprocess::Run(out) => out
                .iter()
                .map(|token| token.to_string_lossy().into_owned())
                .collect(),
            Preprocess::FireHelp(name) => {
                panic!("expected a run and the walk fired help for {name:?}")
            }
            // Added by the launch slice command line wiring, CLI-5,
            // the walk's outcome gaining the fired version.
            Preprocess::FireVersion => panic!("expected a run and the walk fired version"),
        }
    }

    /// Run the walk over a token stream and answer the name of
    /// the parser whose help it fires, or no name for the root.
    /// A stream the walk hands to clap fails here instead.
    fn walk_fires(tokens: &[&str]) -> Option<String> {
        let owned: Vec<OsString> = tokens.iter().map(OsString::from).collect();
        match preprocess(&owned) {
            Preprocess::FireHelp(name) => name,
            Preprocess::Run(out) => {
                panic!("expected fired help and the walk ran {out:?}")
            }
            // Added by the launch slice command line wiring, CLI-5,
            // the walk's outcome gaining the fired version.
            Preprocess::FireVersion => panic!("expected fired help and the walk fired version"),
        }
    }

    /// Assert the walk hands the expected token list to clap.
    fn expect_run(tokens: &[&str], expected: &[&str]) {
        let expected: Vec<String> = expected.iter().map(|item| item.to_string()).collect();
        assert_eq!(walk_run(tokens), expected);
    }

    /// Assert the walk fires the help of the expected parser,
    /// or of the root when the name is absent.
    fn expect_fires(tokens: &[&str], expected: Option<&str>) {
        assert_eq!(walk_fires(tokens).as_deref(), expected);
    }

    /// A subcommand word at the root selects that subcommand's
    /// tables, so a help token behind it fires that parser's
    /// help under its name and never the root's.
    #[test]
    fn walk_recognizes_a_subcommand_and_reads_its_tables() {
        expect_fires(
            &["intervene", "--scenario=loop-clears-on-nudge", "--help"],
            Some("intervene"),
        );
    }

    /// A root word naming no subcommand reads as a positional
    /// and blocks the walk, so the subcommand word and the help
    /// token behind it pass through untouched.
    #[test]
    fn walk_blocks_on_a_root_word_that_names_no_subcommand() {
        expect_run(&["word", "detect", "--help"], &["word", "detect", "--help"]);
    }

    /// A root token shaped as an option blocks nothing, so the
    /// walk still recognizes the subcommand behind it and joins
    /// the value behind that.
    #[test]
    fn walk_passes_a_root_option_token_without_blocking() {
        expect_run(
            &["--bogus", "detect", "--trace", "trace.json"],
            &["--bogus", "detect", "--trace=trace.json"],
        );
    }

    /// Recognition is by the whole word, so an abbreviated
    /// subcommand word reads as a positional and blocks, and
    /// the help token behind it never fires.
    #[test]
    fn walk_blocks_on_an_abbreviated_subcommand_word() {
        expect_run(&["det", "--help"], &["det", "--help"]);
    }

    /// The long help spelling at the root fires the root help.
    #[test]
    fn walk_fires_root_help_on_the_long_spelling() {
        expect_fires(&["--help"], None);
    }

    /// An abbreviated long naming the one root long uniquely
    /// fires the root help, as argparse's scan fires
    /// an unambiguous abbreviation.
    #[test]
    fn walk_fires_root_help_on_an_abbreviated_long() {
        expect_fires(&["--he"], None);
    }

    /// The shortest abbreviation of the help long still names
    /// it uniquely on the root and fires.
    #[test]
    fn walk_fires_root_help_on_the_shortest_abbreviation() {
        expect_fires(&["--h"], None);
    }

    /// A help long carrying an explicit value is refused, the
    /// token carried as written and the walk handing it to clap,
    /// and the block it sets keeps the help token behind it from
    /// firing, which separates the refusal from a no reading on
    /// this pin's own stream.
    #[test]
    fn walk_refuses_root_help_carrying_a_value() {
        expect_run(&["--help=x", "--help"], &["--help=x", "--help"]);
    }

    /// The refusal of a valued help token runs on the
    /// abbreviated spelling the same way, and the block it
    /// sets keeps the help token behind it from firing.
    #[test]
    fn walk_refuses_an_abbreviated_help_carrying_a_value() {
        expect_run(&["--h=x", "--help"], &["--h=x", "--help"]);
    }

    /// The short help spelling at the root fires the root help.
    #[test]
    fn walk_fires_root_help_on_the_short_spelling() {
        expect_fires(&["-h"], None);
    }

    /// A short bundle continuing past the h with a letter fires
    /// as the short help spelling does.
    #[test]
    fn walk_fires_root_help_on_a_short_bundle() {
        expect_fires(&["-hx"], None);
    }

    /// A short help token carrying a value after an equals sign
    /// is refused, and the walk carries it in the long form
    /// clap refuses in its own voice, and the block it sets
    /// keeps the help token behind it from firing.
    #[test]
    fn walk_refuses_short_help_with_an_equals_value() {
        expect_run(&["-h=x", "--help"], &["--help=x", "--help"]);
    }

    /// A short help token continuing with a dash reads as a
    /// help token carrying a value and is refused in the same
    /// carried form, under the same block.
    #[test]
    fn walk_refuses_short_help_with_a_dash_value() {
        expect_run(&["-h-x", "--help"], &["--help=-x", "--help"]);
    }

    /// A long token extending past the help long names no long
    /// on the root and reads as no help, and it blocks nothing,
    /// so the subcommand behind it is still recognized.
    #[test]
    fn walk_reads_no_help_in_a_longer_long_token() {
        expect_fires(&["--helpme", "detect", "--help"], Some("detect"));
    }

    /// Help at the root fires where the scan reaches it, ahead
    /// of a subcommand word standing later in the stream.
    #[test]
    fn walk_fires_root_help_before_any_subcommand() {
        expect_fires(&["-h", "detect"], None);
    }

    /// The long help spelling behind detect fires the detect
    /// help under its name.
    #[test]
    fn walk_fires_detect_help_and_names_it() {
        expect_fires(&["detect", "--help"], Some("detect"));
    }

    /// The short help spelling behind intervene fires the
    /// intervene help under its name.
    #[test]
    fn walk_fires_intervene_help_and_names_it() {
        expect_fires(&["intervene", "-h"], Some("intervene"));
    }

    /// An abbreviated help long fires behind a subcommand as it
    /// fires at the root, against the subcommand's own longs.
    #[test]
    fn walk_fires_help_on_an_abbreviation_behind_detect() {
        expect_fires(&["detect", "--he"], Some("detect"));
    }

    /// The shortest abbreviation fires behind intervene, whose
    /// long set carries two value flags beside the help long
    /// and neither of them starts with the letter h.
    #[test]
    fn walk_fires_help_on_the_shortest_abbreviation_behind_intervene() {
        expect_fires(&["intervene", "--h"], Some("intervene"));
    }

    /// A valued help token behind a subcommand is refused and
    /// carried as written, and the block it sets keeps the
    /// help token behind it from firing.
    #[test]
    fn walk_refuses_help_carrying_a_value_behind_intervene() {
        expect_run(
            &["intervene", "--help=x", "--help"],
            &["intervene", "--help=x", "--help"],
        );
    }

    /// A short help token carrying a value behind detect is
    /// refused and carried in the long form, under the same
    /// block.
    #[test]
    fn walk_refuses_short_help_behind_detect_and_carries_the_long_form() {
        expect_run(
            &["detect", "-h=y", "--help"],
            &["detect", "--help=y", "--help"],
        );
    }

    /// A short token that is no help token behind a subcommand
    /// passes as it stands and blocks nothing, so help behind
    /// it still fires.
    #[test]
    fn walk_passes_a_short_no_read_token_behind_a_subcommand() {
        expect_fires(&["detect", "-x", "--help"], Some("detect"));
    }

    /// A word value standing after its flag joins onto the
    /// flag with an equals sign.
    #[test]
    fn walk_joins_a_word_value_onto_its_flag() {
        expect_run(
            &["detect", "--trace", "trace.json"],
            &["detect", "--trace=trace.json"],
        );
    }

    /// The join is made on the flag token as written, so an
    /// abbreviated flag keeps its abbreviation in the joined
    /// token while the canonical name serves the validation.
    #[test]
    fn walk_joins_a_value_onto_the_flag_as_it_was_written() {
        expect_run(
            &["intervene", "--scen", "loop-clears-on-nudge"],
            &["intervene", "--scen=loop-clears-on-nudge"],
        );
    }

    /// A lone dash reads as a positional and joins as a value.
    #[test]
    fn walk_joins_a_lone_dash_value() {
        expect_run(&["detect", "--trace", "-"], &["detect", "--trace=-"]);
    }

    /// An empty token reads as a positional and joins as an
    /// empty value.
    #[test]
    fn walk_joins_an_empty_value() {
        expect_run(&["detect", "--trace", ""], &["detect", "--trace="]);
    }

    /// A subcommand word in a value position is a value like
    /// any word, for a flag declaring no fixed set.
    #[test]
    fn walk_joins_a_subcommand_word_as_a_value() {
        expect_run(
            &["detect", "--trace", "intervene"],
            &["detect", "--trace=intervene"],
        );
    }

    /// After a join the walk continues, and the next value
    /// flag in the stream takes its own value the same way.
    #[test]
    fn walk_continues_after_a_join_and_joins_the_next_flag() {
        expect_run(
            &[
                "intervene",
                "--scenario",
                "loop-clears-on-nudge",
                "--fixtures",
                "dir",
            ],
            &[
                "intervene",
                "--scenario=loop-clears-on-nudge",
                "--fixtures=dir",
            ],
        );
    }

    /// A scenario value inside the declared set joins onto
    /// its flag.
    #[test]
    fn walk_joins_a_scenario_value_inside_the_set() {
        expect_run(
            &["intervene", "--scenario", "loop-needs-fork"],
            &["intervene", "--scenario=loop-needs-fork"],
        );
    }

    /// A scenario value outside the declared set is validated
    /// as it is consumed and blocks the walk, the flag and the
    /// value standing separate in the handed over stream.
    #[test]
    fn walk_blocks_on_a_scenario_value_outside_the_set() {
        expect_run(
            &["intervene", "--scenario", "detect"],
            &["intervene", "--scenario", "detect"],
        );
    }

    /// The block on a violating value is real, so a help token
    /// behind the value does not fire.
    #[test]
    fn walk_blocks_on_a_scenario_value_outside_the_set_and_stays_blocked() {
        expect_run(
            &["intervene", "--scenario", "detect", "--help"],
            &["intervene", "--scenario", "detect", "--help"],
        );
    }

    /// An attached scenario value inside the set is validated
    /// and passes, the walk staying open behind it.
    #[test]
    fn walk_passes_an_attached_scenario_value_inside_the_set() {
        expect_fires(
            &["intervene", "--scenario=loop-clears-on-nudge", "--help"],
            Some("intervene"),
        );
    }

    /// An attached scenario value outside the set blocks the
    /// walk as a separate value does, and help behind it does
    /// not fire.
    #[test]
    fn walk_blocks_on_an_attached_scenario_value_outside_the_set() {
        expect_run(
            &["intervene", "--scenario=nope", "--help"],
            &["intervene", "--scenario=nope", "--help"],
        );
    }

    /// The attached form resolves its flag by prefix before it
    /// validates, so an abbreviated choices flag validates its
    /// value against the set. The value here stands outside
    /// the set, so the block it raises can arise only if the
    /// abbreviated flag was resolved to the choices flag and
    /// its value validated, and the help token behind it does
    /// not fire.
    #[test]
    fn walk_validates_an_attached_value_under_an_abbreviated_flag() {
        expect_run(
            &["intervene", "--scen=nope", "--help"],
            &["intervene", "--scen=nope", "--help"],
        );
    }

    /// The attached value is read after the first equals sign,
    /// so a value carrying a further equals sign stands
    /// outside the set and blocks.
    #[test]
    fn walk_blocks_on_an_attached_value_carrying_a_further_equals() {
        expect_run(
            &["intervene", "--scenario=loop-clears-on-nudge=x", "--help"],
            &["intervene", "--scenario=loop-clears-on-nudge=x", "--help"],
        );
    }

    /// A flag token standing where a value is owed reads as
    /// no value and blocks the walk, the pending flag standing
    /// unjoined in the handed over stream.
    #[test]
    fn walk_blocks_when_a_flag_token_follows_a_pending_flag() {
        expect_run(
            &["detect", "--trace", "--fixtures"],
            &["detect", "--trace", "--fixtures"],
        );
    }

    /// The block keeps the second flag from taking a pending
    /// of its own, so the word behind it is not joined to it.
    #[test]
    fn walk_blocks_and_the_second_flag_takes_no_value() {
        expect_run(
            &["intervene", "--scenario", "--fixtures", "dir"],
            &["intervene", "--scenario", "--fixtures", "dir"],
        );
    }

    /// A long help token in a value position never fires, as
    /// PR-43 states, and blocks the walk instead.
    #[test]
    fn walk_blocks_on_a_long_help_token_in_a_value_position() {
        expect_run(
            &["intervene", "--scenario", "--help"],
            &["intervene", "--scenario", "--help"],
        );
    }

    /// A short help token in a value position blocks the same
    /// way, the help family's letter keeping it from reading
    /// as a value at all.
    #[test]
    fn walk_blocks_on_a_short_help_token_in_a_value_position() {
        expect_run(
            &["intervene", "--scenario", "-h"],
            &["intervene", "--scenario", "-h"],
        );
    }

    /// A separator closes the walk and is duplicated after
    /// its recorded position in the handed over stream, so
    /// clap refuses the copy as an unexpected argument.
    #[test]
    fn walk_duplicates_a_separator_behind_a_subcommand() {
        expect_run(&["detect", "--", "x"], &["detect", "--", "--", "x"]);
    }

    /// The separator arm runs at the root the same way, and a
    /// subcommand word after the separator is not recognized.
    #[test]
    fn walk_duplicates_a_separator_at_the_root() {
        expect_run(&["--", "detect"], &["--", "--", "detect"]);
    }

    /// A help token after a separator passes through with the
    /// rest of the stream and never fires.
    #[test]
    fn walk_passes_a_help_token_after_a_separator_without_firing() {
        expect_run(
            &["detect", "--", "--help"],
            &["detect", "--", "--", "--help"],
        );
    }

    /// A separator standing where a value is owed closes the
    /// walk in the pending arm, the flag standing unjoined
    /// and the duplication landing after the separator.
    #[test]
    fn walk_closes_on_a_separator_in_a_value_position() {
        expect_run(
            &["intervene", "--fixtures", "--", "y"],
            &["intervene", "--fixtures", "--", "--", "y"],
        );
    }

    /// Only the first separator records a position, so a
    /// second one passes through and the duplication stands
    /// once.
    #[test]
    fn walk_duplicates_only_the_first_separator() {
        expect_run(&["detect", "--", "--"], &["detect", "--", "--", "--"]);
    }

    /// A separator met after a block passes through once and
    /// is never duplicated, the walk already standing closed
    /// in the other way.
    #[test]
    fn walk_carries_a_separator_after_a_block_once() {
        expect_run(&["word", "--", "x"], &["word", "--", "x"]);
    }

    /// A help token met after a block does not fire, the whole
    /// remainder of the stream passing through untouched.
    #[test]
    fn walk_does_not_fire_help_after_a_block() {
        expect_run(&["--help=x", "--help"], &["--help=x", "--help"]);
    }

    /// The same pass through holds inside a subcommand, where
    /// a separator after a pending arm block stands once.
    #[test]
    fn walk_carries_a_separator_after_a_block_inside_a_subcommand_once() {
        expect_run(
            &["detect", "--trace", "--fixtures", "--"],
            &["detect", "--trace", "--fixtures", "--"],
        );
    }

    /// An integer negative reads as a value under the matcher
    /// and joins onto its flag.
    #[test]
    fn walk_joins_an_integer_negative_value() {
        expect_run(&["detect", "--trace", "-1"], &["detect", "--trace=-1"]);
    }

    /// A dotted negative with digits on both sides of the
    /// point reads as a value and joins.
    #[test]
    fn walk_joins_a_dotted_negative_value() {
        expect_run(&["detect", "--trace", "-1.5"], &["detect", "--trace=-1.5"]);
    }

    /// The whole part of the dotted form may stand empty, so
    /// a negative carrying only a fraction reads as a value.
    #[test]
    fn walk_joins_a_negative_with_an_empty_whole_part() {
        expect_run(&["detect", "--trace", "-.5"], &["detect", "--trace=-.5"]);
    }

    /// The fraction part may not stand empty, so a negative
    /// ending at the point reads as no value and blocks.
    #[test]
    fn walk_blocks_on_a_negative_with_an_empty_fraction() {
        expect_run(&["detect", "--trace", "-1."], &["detect", "--trace", "-1."]);
    }

    /// A second point in the token ends the match, the
    /// fraction run taking digits alone, and the token blocks.
    #[test]
    fn walk_blocks_on_a_negative_with_a_second_point() {
        expect_run(
            &["detect", "--trace", "-1.5.6"],
            &["detect", "--trace", "-1.5.6"],
        );
    }

    /// The pattern's end anchor forgives one trailing
    /// newline, so a negative carrying one reads as a value.
    #[test]
    fn walk_joins_a_negative_with_one_trailing_newline() {
        expect_run(&["detect", "--trace", "-1\n"], &["detect", "--trace=-1\n"]);
    }

    /// Two trailing newlines stand past the anchor's
    /// forgiveness and the token blocks.
    #[test]
    fn walk_blocks_on_a_negative_with_two_trailing_newlines() {
        expect_run(
            &["detect", "--trace", "-1\n\n"],
            &["detect", "--trace", "-1\n\n"],
        );
    }

    /// The matcher's digit class is the full Unicode decimal
    /// set, so a negative written in Arabic-Indic digits reads
    /// as a value and joins.
    #[test]
    fn walk_joins_a_negative_in_unicode_decimal_digits() {
        expect_run(&["detect", "--trace", "-١٢"], &["detect", "--trace=-١٢"]);
    }

    /// A dash token carrying a space reads as a value
    /// whatever its prefix, here a short dash token.
    #[test]
    fn walk_joins_a_short_dash_value_carrying_a_space() {
        expect_run(&["detect", "--trace", "-x y"], &["detect", "--trace=-x y"]);
    }

    /// The space rule runs ahead of the long rule as well, so
    /// a long dash token carrying a space joins as a value.
    #[test]
    fn walk_joins_a_long_dash_value_carrying_a_space() {
        expect_run(
            &["intervene", "--fixtures", "--a b"],
            &["intervene", "--fixtures=--a b"],
        );
    }

    /// The one exception to the space rule stands ahead of
    /// it, and a token of the help family carrying a space
    /// never reads as a value and blocks in the pending arm.
    #[test]
    fn walk_blocks_on_a_help_family_token_carrying_a_space() {
        expect_run(
            &["detect", "--trace", "-h y"],
            &["detect", "--trace", "-h y"],
        );
    }

    /// A long token uniquely prefixing one value flag of the
    /// subcommand is read as that flag and stands pending
    /// under it, the join keeping the abbreviation as written.
    #[test]
    fn walk_reads_a_unique_flag_prefix_as_the_flag() {
        expect_run(&["detect", "--tr", "a.json"], &["detect", "--tr=a.json"]);
    }

    /// A long token naming no value flag of the subcommand
    /// passes as it stands and blocks nothing.
    #[test]
    fn walk_passes_a_long_token_naming_no_value_flag() {
        expect_fires(&["detect", "--bogus", "--help"], Some("detect"));
    }

    /// The match runs from the flag toward the token, so a
    /// token longer than the flag it extends matches nothing
    /// and passes unblocked.
    #[test]
    fn walk_passes_a_token_longer_than_the_flag_it_extends() {
        expect_fires(&["detect", "--tracex", "--help"], Some("detect"));
    }

    /// The degenerate attached token carries the name of two
    /// dashes alone, and that name prefixes all three value flags
    /// detect carries, so argparse refuses it as ambiguous where
    /// its scan reaches it, and the walk blocks there and hands
    /// the rest to clap, so the help token behind it never fires.
    /// This pin is the check on that reading.
    //
    // Comment corrected by the launch slice command line wiring,
    // CLI-5. It said the name prefixes the one value flag detect
    // carries and its attached arm runs, which held while detect
    // carried --trace alone. The assertion was unchanged then.
    //
    // Assertion altered by the degenerate long token slice,
    // CLI-17, a named consequence of that obligation. It asserted
    // the help behind the token fired, the behaviour CLI-17
    // retires because argparse 3.12.7 refuses the token first and
    // exits 2. The token and every token after it now pass as
    // written.
    #[test]
    fn walk_passes_the_degenerate_attached_token_behind_detect() {
        expect_run(&["detect", "--=x", "--help"], &["detect", "--=x", "--help"]);
    }

    /// Behind intervene the same token prefixes two value
    /// flags, so argparse refuses it as ambiguous the same way
    /// and the walk blocks there the same way.
    //
    // Assertion altered by the degenerate long token slice,
    // CLI-17, for the reason the detect pin above records.
    #[test]
    fn walk_passes_the_degenerate_attached_token_behind_intervene() {
        expect_run(
            &["intervene", "--=x", "--help"],
            &["intervene", "--=x", "--help"],
        );
    }

    /// Assert the walk fires the version.
    fn expect_version(tokens: &[&str]) {
        let owned: Vec<OsString> = tokens.iter().map(OsString::from).collect();
        match preprocess(&owned) {
            Preprocess::FireVersion => {}
            Preprocess::FireHelp(name) => {
                panic!("expected fired version and the walk fired help for {name:?}")
            }
            Preprocess::Run(out) => panic!("expected fired version and the walk ran {out:?}"),
        }
    }

    /// CLI-5. A long token that prefixes the format flag alone
    /// behind detect reads as that flag and takes its value.
    #[test]
    fn walk_reads_the_format_prefix_behind_detect_as_the_flag() {
        expect_run(&["detect", "--f", "openai"], &["detect", "--f=openai"]);
    }

    /// CLI-5. A long token that prefixes the progress flag alone
    /// behind detect reads as that flag and takes its value.
    #[test]
    fn walk_reads_the_progress_prefix_behind_detect_as_the_flag() {
        expect_run(
            &["detect", "--p", "call-result"],
            &["detect", "--p=call-result"],
        );
    }

    /// CLI-5. A format value outside the declared set is
    /// validated as it is consumed and blocks the walk, so the
    /// help token behind it does not fire.
    #[test]
    fn walk_blocks_on_a_format_value_outside_the_set() {
        expect_run(
            &["detect", "--format", "json", "--help"],
            &["detect", "--format", "json", "--help"],
        );
    }

    /// CLI-5. The attached form of an abbreviated progress flag is
    /// validated against its set the same way.
    #[test]
    fn walk_blocks_on_an_attached_progress_value_outside_the_set() {
        expect_run(
            &["detect", "--p=tool_result", "--help"],
            &["detect", "--p=tool_result", "--help"],
        );
    }

    /// CLI-5. A format value inside the set behind import joins
    /// onto its flag and leaves the walk open, so the help token
    /// behind it fires the import help under its name.
    #[test]
    fn walk_fires_import_help_behind_a_format_value_inside_the_set() {
        expect_fires(&["import", "--f", "anthropic", "--help"], Some("import"));
    }

    /// CLI-5. Behind import a format value outside the set blocks
    /// as it does behind detect.
    #[test]
    fn walk_blocks_on_a_format_value_outside_the_set_behind_import() {
        expect_run(
            &["import", "--format", "nope", "-h"],
            &["import", "--format", "nope", "-h"],
        );
    }

    /// CLI-5. The long version spelling at the root fires version.
    #[test]
    fn walk_fires_version_on_the_long_spelling() {
        expect_version(&["--version"]);
    }

    /// CLI-5. The shortest abbreviation of the version long names
    /// it uniquely on the root and fires.
    #[test]
    fn walk_fires_version_on_the_shortest_abbreviation() {
        expect_version(&["--v"]);
    }

    /// CLI-5. The short version spelling fires, and so does a
    /// bundle continuing past the V with a letter or a space.
    #[test]
    fn walk_fires_version_on_the_short_spelling_and_its_bundles() {
        expect_version(&["-V"]);
        expect_version(&["-Vx"]);
        expect_version(&["-V x"]);
    }

    /// CLI-5. Version fires where the scan reaches it, ahead of
    /// extra tokens the scan already collected and ahead of a
    /// subcommand word standing later in the stream.
    #[test]
    fn walk_fires_version_ahead_of_collected_extras_and_a_later_subcommand() {
        expect_version(&["-x", "--bogus", "-V"]);
        expect_version(&["-V", "detect", "--trace", "t.json"]);
    }

    /// CLI-5. The help read runs first, so a bundle fires the
    /// action of its first letter.
    #[test]
    fn walk_fires_the_first_action_of_a_bundle() {
        expect_fires(&["-hV"], None);
        expect_version(&["-Vh"]);
    }

    /// CLI-5. A bundle whose later letter carries a value fires on
    /// its first letter, the reading the help read gives -hh=x,
    /// where argparse refuses both. The contract records the
    /// difference, and this pin holds the walk to the reading it
    /// states.
    #[test]
    fn walk_fires_a_bundle_whose_later_letter_carries_a_value() {
        expect_version(&["-Vh=x"]);
        expect_fires(&["-hh=x"], None);
    }

    /// CLI-5. A short version token carrying a value after an
    /// equals sign or a dash is refused, carried in the long form,
    /// and the block keeps a later help token from firing.
    #[test]
    fn walk_refuses_a_valued_short_version_token() {
        expect_run(&["-V=x", "--help"], &["--version=x", "--help"]);
        expect_run(&["-V-x", "-V"], &["--version=-x", "-V"]);
    }

    /// CLI-5. A long version token carrying a value is refused as
    /// written, in every abbreviation, under the same block.
    #[test]
    fn walk_refuses_a_valued_long_version_token() {
        expect_run(&["--v=x", "--help"], &["--v=x", "--help"]);
        expect_run(&["--version=", "-V"], &["--version=", "-V"]);
    }

    /// CLI-5. Behind a subcommand no token is a version token, so
    /// the walk passes it on for clap to refuse and blocks
    /// nothing.
    #[test]
    fn walk_reads_no_version_behind_a_subcommand() {
        expect_run(&["detect", "-V"], &["detect", "-V"]);
        expect_run(
            &["detect", "--version", "--trace", "t.json"],
            &["detect", "--version", "--trace=t.json"],
        );
        expect_fires(&["intervene", "--version", "--help"], Some("intervene"));
    }

    /// CLI-5. A version token after a block or after a separator
    /// never fires.
    #[test]
    fn walk_reads_no_version_after_a_block_or_a_separator() {
        expect_run(&["word", "-V"], &["word", "-V"]);
        expect_run(&["--", "-V"], &["--", "--", "-V"]);
    }

    /// CLI-3. The refusal of a file of neither kind names its path as
    /// the trace reader names it, a stray byte standing as its
    /// surrogate escape text, over plain text, a lone byte, a
    /// truncated sequence, and valid text beside stray bytes.
    #[cfg(unix)]
    #[test]
    fn the_neither_kind_refusal_names_a_path_as_the_trace_reader_does() {
        use std::os::unix::ffi::OsStrExt;
        let names: [&[u8]; 5] = [
            b"plain.json",
            b"missing/\xff\xfe.json",
            b"caf\xc3\xa9.json",
            b"cut\xe2\x82.json",
            b"a\x80b\xc3\xa9\xff",
        ];
        let named_by = |path: &Path| {
            import::no_format_refusal(path)
                .to_string()
                .strip_prefix("log file is in no format auto reads, ")
                .map(str::to_string)
                .expect("the refusal names the path last")
        };
        for name in names {
            let path = Path::new(std::ffi::OsStr::from_bytes(name));
            let refusal = load_trace(path)
                .err()
                .map(|error| error.to_string())
                .unwrap_or_default();
            let named = refusal
                .strip_prefix("trace file cannot be read, ")
                .unwrap_or_else(|| panic!("a missing file is refused, got {refusal}"));
            assert_eq!(named_by(path), named, "name {name:?}");
        }
        assert_eq!(
            named_by(Path::new(std::ffi::OsStr::from_bytes(b"x\xffy"))),
            "x\\udcffy"
        );
    }

    /// CLI-4. The two tables name each reading and rule once, in
    /// the order the help and the tool schema list them.
    //
    // Altered by the observability slice, OBS-6, a named consequence
    // of the otel format joining the table before auto. The two
    // lists and the spoken list name otel, and otel names its
    // reading.
    #[test]
    fn the_tables_name_each_reading_and_rule_once() {
        assert_eq!(
            format_names(),
            vec!["trace", "openai", "anthropic", "otel", "auto"]
        );
        assert_eq!(read_as_named("otel"), Some(ReadAs::Log(Format::Otel)));
        assert_eq!(progress_names(), vec!["tool-result", "call-result"]);
        assert_eq!(read_as_named("trace"), Some(ReadAs::Native));
        assert_eq!(read_as_named("openai"), Some(ReadAs::Log(Format::Openai)));
        assert_eq!(
            read_as_named("anthropic"),
            Some(ReadAs::Log(Format::Anthropic))
        );
        assert_eq!(read_as_named("auto"), Some(ReadAs::Auto));
        assert_eq!(read_as_named("Trace"), None);
        assert_eq!(
            progress_named("call-result"),
            Some(ProgressRule::CallResult)
        );
        assert_eq!(progress_named("tool_result"), None);
        assert_eq!(
            spoken_list(&format_names()),
            "trace, openai, anthropic, otel and auto"
        );
    }

    /// HARD-1 and HARD-13. A panicked worker thread outcome maps to
    /// exit status 1 while normal statuses pass through untouched.
    #[test]
    fn hard1_worker_panic_returns_status_1() {
        assert_eq!(worker_exit_status(Ok(0)), 0);
        assert_eq!(worker_exit_status(Ok(2)), 2);
        assert_eq!(worker_exit_status(Ok(120)), 120);
        assert_eq!(worker_exit_status(Err(Box::new("simulated panic"))), 1);
    }
}
