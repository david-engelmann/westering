#!/usr/bin/env python3
"""Rerun every console block in the docs and compare the output.

A console block is a fenced block tagged console. Each line that
starts with a dollar sign and a space is a command, and the lines
after it, up to the next command or the end of the block, are the
text the command printed, standard output and standard error
together. Each command runs through bash at the repository root,
with target/debug first on PATH so a bare westering is the binary
built from this tree. The script exits 1 when any command prints
text that differs from its block, and 0 when every block matches.

Before it checks the docs, the script proves on a planted
mismatch that it can fail, so a broken comparison cannot pass the
gate. Build the binary first with cargo build.
"""

import difflib
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FILES = ["README.md", "examples/README.md"] + sorted(
    os.path.join("docs", name)
    for name in os.listdir(os.path.join(ROOT, "docs"))
    if name.endswith(".md")
)
BLOCK = re.compile(r"^```console\n(.*?)^```", re.S | re.M)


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
    for match in BLOCK.finditer(text):
        line = text[: match.start()].count("\n") + 1
        for command, expected in commands(match.group(1)):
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


def main():
    binary = os.path.join(ROOT, "target", "debug", "westering")
    if not os.path.exists(binary):
        print("error: target/debug/westering is missing, run cargo build first")
        return 2
    env = dict(os.environ)
    env["PATH"] = os.path.dirname(binary) + os.pathsep + env.get("PATH", "")
    planted = "```console\n$ printf 'real'\nplanted\n```\n"
    if len(mismatches(planted, "planted", env)) != 1:
        print("error: the comparison passed a planted mismatch")
        return 2
    total = 0
    failures = []
    for name in FILES:
        with open(os.path.join(ROOT, name), encoding="utf-8") as handle:
            text = handle.read()
        total += sum(len(commands(m.group(1))) for m in BLOCK.finditer(text))
        failures.extend(mismatches(text, name, env))
    for failure in failures:
        print(failure)
    print(f"{total} commands checked, {len(failures)} differ")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
