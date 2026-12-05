//! Command line slice, the degenerate long token. CLI-17.
//!
//! A token that begins with two dashes and an equals sign names the
//! empty long, a prefix of every long a parser holds, and the
//! argparse of Python 3.12.7 refuses it where its scan reaches it,
//! ahead of any help or version token behind it.

mod common;

use common::run_cli_at_root;

/// Help on standard output at status 0, under the usage line of the
/// parser it was asked of.
fn printed_help(args: &[&str], usage: &str) {
    let out = run_cli_at_root(args);
    assert_eq!(out.code, 0, "args {args:?}, stderr {}", out.stderr);
    assert_eq!(out.stderr, "", "args {args:?}");
    assert!(
        out.stdout.lines().any(|line| line.starts_with(usage)),
        "args {args:?}, stdout {}",
        out.stdout
    );
}

/// A refusal on standard error at status 2, with nothing printed on
/// standard output, whose first line is clap's own.
fn refused(args: &[&str], first_line: &str) {
    let out = run_cli_at_root(args);
    assert_eq!(out.code, 2, "args {args:?}, stdout {}", out.stdout);
    assert_eq!(out.stdout, "", "args {args:?}");
    assert_eq!(
        out.stderr.lines().next(),
        Some(first_line),
        "args {args:?}, stderr {}",
        out.stderr
    );
}

/// The line clap refuses the token with where it reads it as a
/// positional the parser does not take.
const UNEXPECTED: &str = "error: unexpected argument '--' found";

#[test]
fn a_degenerate_token_refuses_ahead_of_a_help_token_behind_it() {
    // CLI-17. At the root, with an empty value, ahead of the version
    // token, and at every subcommand.
    refused(&["--=x", "--help"], UNEXPECTED);
    refused(&["--=", "--help"], UNEXPECTED);
    refused(&["--=x", "--version"], UNEXPECTED);
    refused(&["--=x", "-h"], UNEXPECTED);
    for subcommand in ["detect", "import", "intervene"] {
        refused(&[subcommand, "--=x", "--help"], UNEXPECTED);
        refused(&[subcommand, "--=", "-h"], UNEXPECTED);
    }
    // The one long of mcp is --help, so clap reads the empty long as
    // that flag carrying the text after the equals sign.
    refused(
        &["mcp", "--=x", "--help"],
        "error: unexpected value 'x' for '--help' found; no more were expected",
    );
    refused(
        &["mcp", "--=", "-h"],
        "error: unexpected value '' for '--help' found; no more were expected",
    );
    refused(
        &["detect", "--trace", "t.json", "--=x", "--help"],
        UNEXPECTED,
    );
}

#[test]
fn a_help_token_ahead_of_a_degenerate_token_still_fires() {
    // CLI-17. The scan reaches the help token first.
    printed_help(&["--help", "--=x"], "Usage: westering <COMMAND>");
    printed_help(
        &["detect", "--help", "--=x"],
        "Usage: westering detect [OPTIONS] --trace <TRACE>",
    );
    printed_help(&["mcp", "--help", "--=x"], "Usage: westering mcp");
}
