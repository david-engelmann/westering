//! An offline policy lab for a graded stall rescue ladder. It reads recorded traces of agent work, detects looping and fixation stalls, and replays scripted scenarios against the ladder, recording which rung clears the stall.
//!
//! The crate behind the `westering` command line tool. It has three
//! parts.
//!
//! - [`trace`] reads a recorded trace file and refuses a malformed
//!   one with one error line.
//! - [`detect`](mod@detect) finds looping and tool fixation stalls
//!   inside the runs of calls that made no progress, each with its
//!   evidence span.
//! - [`ladder`] and [`sandbox`] answer a stall with the next rung of
//!   the graded ladder and run the six scripted scenarios, and
//!   [`judgment`] plays back recorded severity and recovery answers.
//!
//! Everything is deterministic and offline. Documents are values of
//! [`pyjson::Value`] and print with sorted keys.
//!
//! # Example
//!
//! Run the nudge scenario and read which rung cleared the stall.
//!
//! ```
//! let record = westering::run_session("loop-clears-on-nudge", None).unwrap();
//! let cleared_by = record.get("cleared_by").unwrap();
//! assert_eq!(cleared_by, &westering::pyjson::Value::Str("nudge".to_string()));
//! assert_eq!(westering::scenario_names().len(), 6);
//! ```

pub mod detect;
pub mod judgment;
pub mod ladder;
pub mod pyjson;
pub mod sandbox;
pub mod trace;

pub use detect::detect;
pub use judgment::{
    CONFIDENCE_THRESHOLD, FixturePlayer, JudgmentError, check_answer, trusted, validate_fixture,
};
pub use ladder::{LadderError, apply_rung, build_intervention, next_rung};
pub use sandbox::{Scenario, run_session, scenario_names, scenarios};
pub use trace::{Event, Trace, TraceError, load_trace};
