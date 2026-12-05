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
/// standard output.
fn refused(args: &[&str]) {
    let out = run_cli_at_root(args);
    assert_eq!(out.code, 2, "args {args:?}, stdout {}", out.stdout);
    assert_eq!(out.stdout, "", "args {args:?}");
    assert!(
        out.stderr.starts_with("error: "),
        "args {args:?}, stderr {}",
        out.stderr
    );
}

#[test]
fn a_degenerate_token_refuses_ahead_of_a_help_token_behind_it() {
    // CLI-17. At the root, with an empty value, ahead of the version
    // token, and at every subcommand.
    refused(&["--=x", "--help"]);
    refused(&["--=", "--help"]);
    refused(&["--=x", "--version"]);
    refused(&["--=x", "-h"]);
    for subcommand in ["detect", "import", "intervene", "mcp"] {
        refused(&[subcommand, "--=x", "--help"]);
        refused(&[subcommand, "--=", "-h"]);
    }
    refused(&["detect", "--trace", "t.json", "--=x", "--help"]);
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
