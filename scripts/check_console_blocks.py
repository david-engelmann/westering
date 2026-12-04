#!/usr/bin/env python3
"""Rerun every console block in the docs and compare the output.

A fence is a line of three or more backticks or three or more
tildes, indented by at most three spaces, and it closes at the first
later fence of the same character that is at least as long and
carries nothing after it. A console block is a fenced block whose
info string begins with the word console, and its lines lose the
indentation of the opening fence. Lines inside any other fenced
block are never commands, so a console fence shown inside an example
block does not run. Line endings are read as LF. Each line that
starts with a dollar sign and a space is a command, and the lines
after it, up to the next command or the end of the block, are the
text the command printed, standard output and standard error
together. Each command runs through bash at the repository root,
with target/debug first on PATH so a bare westering is the binary
built from this tree. The script exits 1 when any command prints
text that differs from its block, and 0 when every block matches.

Before it checks the docs, the script proves on planted blocks that
it catches a mismatch in each fence form it reads and that it reads
fence lengths, fence characters, nesting and line endings as stated, so a broken
comparison cannot pass the gate. The blocks name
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
FENCE = re.compile(r"^( {0,3})(`{3,}|~{3,})(.*)$")


def blocks(text):
    """Each console block of the text, with the line it opens on.

    Every fenced block is scanned so that its lines are skipped, and
    only a block whose info string begins with console is returned.
    """
    found = []
    lines = text.replace("\r\n", "\n").split("\n")
    i = 0
    while i < len(lines):
        opening = FENCE.match(lines[i])
        if not opening:
            i += 1
            continue
        indent, fence, info = opening.groups()
        if fence[0] == "`" and "`" in info:
            i += 1
            continue
        closing = re.compile(
            r"^ {0,3}" + re.escape(fence[0]) + "{" + str(len(fence)) + r",}[ \t]*$"
        )
        body = []
        j = i + 1
        while j < len(lines) and not closing.match(lines[j]):
            line = lines[j]
            strip = min(len(indent), len(line) - len(line.lstrip(" ")))
            body.append(line[strip:])
            j += 1
        words = info.split()
        if words and words[0] == "console":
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
    # Each planted block prints real and claims planted, so each one
    # the reader finds is a mismatch. The four forms must each be found.
    planted = (
        "```console\n$ printf 'real'\nplanted\n```\n"
        "~~~console\n$ printf 'real'\nplanted\n~~~\n"
        "  ```console\n  $ printf 'real'\n  planted\n  ```\n"
        "``` console title\n$ printf 'real'\nplanted\n```\n"
    )
    if len(mismatches(planted, "planted", env)) != 4:
        print("error: the comparison passed a planted mismatch")
        return 2
    # Blocks that match only when a shorter fence and a fence of the
    # other character stay inside the block as its text.
    inside = (
        "~~~~console\n$ printf 'real\\n~~~'\nreal\n~~~\n~~~~\n"
        "```console\n$ printf 'real\\n~~~'\nreal\n~~~\n```\n"
    )
    if mismatches(inside, "inside", env):
        print("error: a shorter fence or a fence of the other character closed a block")
        return 2
    # A block written with CRLF line endings matches only when the
    # endings are read as LF, since its closing fence ends in CR.
    crlf = "```console\r\n$ echo real\r\nreal\r\n```\r\n"
    if mismatches(crlf, "crlf", env):
        print("error: a block with CRLF line endings did not read as LF")
        return 2
    # A run of two backticks opens no block, and a console fence
    # shown inside another fenced block never runs.
    inert = (
        "``console\n$ printf 'real'\nplanted\n``\n"
        "````markdown\n```console\n$ printf 'real'\nplanted\n```\n````\n"
    )
    if mismatches(inert, "inert", env):
        print("error: a block that is not a console block ran")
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
