#!/usr/bin/env python3
"""Rerun every console block in the docs and compare the output.

A console block is a fence of three or more backticks or three or
more tildes tagged console, closed by the first later fence of the
same character that is at least as long. Each line that
starts with a dollar sign and a space is a command, and the lines
after it, up to the next command or the end of the block, are the
text the command printed, standard output and standard error
together. Each command runs through bash at the repository root,
with target/debug first on PATH so a bare westering is the binary
built from this tree. The script exits 1 when any command prints
text that differs from its block, and 0 when every block matches.

Before it checks the docs, the script proves on a planted
mismatch in each fence character that it can fail, so a broken
comparison cannot pass the gate, and that a shorter fence inside a
block does not close it. The blocks name
./target/debug/westering, so the script asks Cargo for its target
directory and refuses to check anything when Cargo builds elsewhere.
Build the binary first with cargo build.
"""

import difflib
import json
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FILES = ["README.md", "examples/README.md"] + sorted(
    os.path.relpath(os.path.join(folder, name), ROOT)
    for folder, _, names in os.walk(os.path.join(ROOT, "docs"))
    for name in names
    if name.endswith(".md")
)
OPENING = re.compile(r"^(`{3,}|~{3,})console[ \t]*$")


def blocks(text):
    """Each console block of the text, with the line it opens on."""
    found = []
    lines = text.split("\n")
    i = 0
    while i < len(lines):
        opening = OPENING.match(lines[i])
        if not opening:
            i += 1
            continue
        fence = opening.group(1)
        closing = re.compile("^" + re.escape(fence[0]) + "{" + str(len(fence)) + r",}[ \t]*$")
        body = []
        j = i + 1
        while j < len(lines) and not closing.match(lines[j]):
            body.append(lines[j])
            j += 1
        found.append((i + 1, "\n".join(body) + "\n"))
        i = j + 1
    return found


def commands(block):
    """The commands of one block, each with the text it printed."""
    found = []
    for line in block.split("\n"):
        if line.startswith("$ "):
            found.append([line[2:], []])
        elif found:
            found[-1][1].append(line)
    return [(command, "\n".join(lines).rstrip("\n")) for command, lines in found]


def run(command, env):
    result = subprocess.run(
        ["bash", "-c", "{ " + command + "\n} 2>&1"],
        cwd=ROOT,
        env=env,
        capture_output=True,
    )
    return result.stdout.decode("utf-8", "replace").rstrip("\n")


def mismatches(text, label, env):
    """Every command in the text whose output differs from its block."""
    found = []
    for line, block in blocks(text):
        for command, expected in commands(block):
            actual = run(command, env)
            if actual != expected:
                diff = "\n".join(
                    difflib.unified_diff(
                        expected.split("\n"),
                        actual.split("\n"),
                        "block",
                        "run",
                        lineterm="",
                    )
                )
                found.append(f"{label}:{line} $ {command}\n{diff}")
    return found


def cargo_target_directory():
    """The target directory Cargo builds into for this workspace."""
    result = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--no-deps"],
        cwd=ROOT,
        capture_output=True,
    )
    if result.returncode != 0:
        return None
    return json.loads(result.stdout)["target_directory"]


def main():
    expected_target = os.path.join(ROOT, "target")
    configured = cargo_target_directory()
    if configured is None:
        print("error: cargo metadata failed, so the target directory is unknown")
        return 2
    if os.path.realpath(configured) != os.path.realpath(expected_target):
        print(
            f"error: Cargo builds into {configured}, but the console blocks"
            " name ./target/debug/westering, so unset CARGO_TARGET_DIR"
            " and build.target-dir to run this check"
        )
        return 2
    binary = os.path.join(expected_target, "debug", "westering")
    if not os.path.exists(binary):
        print("error: target/debug/westering is missing, run cargo build first")
        return 2
    env = dict(os.environ)
    env["PATH"] = os.path.dirname(binary) + os.pathsep + env.get("PATH", "")
    planted = (
        "```console\n$ printf 'real'\nplanted\n```\n"
        "~~~~console\n$ printf 'real'\n~~~\nplanted\n~~~~\n"
    )
    if len(mismatches(planted, "planted", env)) != 2:
        print("error: the comparison passed a planted mismatch")
        return 2
    # A shorter fence inside a block is block text, not its end, so
    # this block matches only when the closing rule reads lengths.
    nested = "~~~~console\n$ printf 'real\\n~~~'\nreal\n~~~\n~~~~\n"
    if mismatches(nested, "nested", env):
        print("error: a shorter fence closed a console block")
        return 2
    total = 0
    failures = []
    for name in FILES:
        with open(os.path.join(ROOT, name), encoding="utf-8") as handle:
            text = handle.read()
        total += sum(len(commands(block)) for _, block in blocks(text))
        failures.extend(mismatches(text, name, env))
    for failure in failures:
        print(failure)
    print(f"{total} commands checked, {len(failures)} differ")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
