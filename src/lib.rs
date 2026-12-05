//! Finds where an AI agent got stuck in a recorded trace or tool call log, looping on the same calls or fixated on one tool, and replays scripted scenarios offline to test which rescue, from a nudge to a fork, clears a stall.
//!
//! The crate behind the `westering` command line tool. It has these
//! parts.
//!
//! - [`trace`] reads a recorded trace file and refuses a malformed
//!   one with one error line.
//! - [`import`] reads an OpenAI or Anthropic tool call log, or an
//!   OpenTelemetry trace export, as a trace, deriving the progress
//!   of each call from the recorded results.
//! - [`detect`](mod@detect) finds looping and tool fixation stalls
//!   inside the runs of calls that made no progress, each with its
//!   evidence span.
//! - [`otel`] reads OpenTelemetry trace exports in OTLP JSON under
//!   the GenAI and OpenInference conventions, and writes a trace,
//!   its detections and a session as OTLP JSON for any
//!   OpenTelemetry backend.
//! - [`ladder`] and [`sandbox`] answer a stall with the next rung of
//!   the graded ladder and run the six scripted scenarios, and
//!   [`judgment`] plays back recorded severity and recovery answers.
//! - [`json`] holds the JSON value every document is made of, its
//!   reader, and its two printers. The command line prints with the
//!   pretty printer.
//!
//! Everything is deterministic and offline.
//!
//! # Examples
//!
//! Load the committed looping example and run the detectors over
//! it. The run of four identical calls from step 1 to step 4 is
//! caught as looping.
//!
//! ```
//! use std::path::Path;
//!
//! use westering::json::Value;
//!
//! let trace = westering::load_trace(Path::new("examples/looping_trace.json")).unwrap();
//! let detections = westering::detect(&trace);
//! assert_eq!(detections.len(), 1);
//! let found = &detections[0];
//! assert_eq!(found.get("shape"), Some(&Value::Str("looping".to_string())));
//! let span = found.get("evidence_span").unwrap();
//! assert_eq!(span.get("start_step"), Some(&Value::int(1)));
//! assert_eq!(span.get("end_step"), Some(&Value::int(4)));
//! ```
//!
//! Run the nudge scenario and read which rung cleared the stall.
//!
//! ```
//! use westering::json::Value;
//!
//! let record = westering::run_session("loop-clears-on-nudge", None).unwrap();
//! let cleared_by = record.get("cleared_by").unwrap();
//! assert_eq!(cleared_by, &Value::Str("nudge".to_string()));
//! assert_eq!(westering::scenario_names().len(), 6);
//! ```
//!
//! Parse a document and print it with both printers. Keys print in
//! sorted order.
//!
//! ```
//! use westering::json;
//!
//! let value = json::parse(r#"{"pattern": ["grep"], "end_step": 4}"#).unwrap();
//! assert_eq!(
//!     json::to_compact_string(&value),
//!     r#"{"end_step": 4, "pattern": ["grep"]}"#
//! );
//! assert_eq!(
//!     json::to_pretty_string(&value),
//!     "{\n  \"end_step\": 4,\n  \"pattern\": [\n    \"grep\"\n  ]\n}"
//! );
//! ```

#![warn(missing_docs)]
// A refusal is an error and never a panic, so the panic lints are
// on for every build but the test harness. Launch slice PANIC-1.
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

pub mod detect;
pub mod import;
pub mod json;
pub mod judgment;
pub mod ladder;
pub mod otel;
pub mod sandbox;
pub mod trace;

#[doc(hidden)]
pub mod pyjson;

pub use detect::{detect, detect_from};
pub use judgment::{
    CONFIDENCE_THRESHOLD, FixtureLoadError, FixturePlayer, JudgmentError, JudgmentSource,
    check_answer, trusted, validate_fixture,
};
pub use ladder::{LadderError, apply_rung, build_intervention, next_rung};
pub use sandbox::{RunSessionError, Scenario, run_session, scenario_names, scenarios};
pub use trace::{Event, LoadTraceError, Trace, TraceError, load_trace};
