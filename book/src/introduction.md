# westering

This handbook explains westering, a tool that tells you when an AI agent is stuck and tests what gets it moving again.

Finds where an AI agent got stuck in a recorded trace or tool call log, looping on the same calls or fixated on one tool, and replays scripted scenarios offline to show which rescue, from a nudge to a fork, clears each stall.

Westering reads recorded traces of agent work and catches two stall shapes, looping and tool fixation, each with the span of steps that shows it. A graded ladder then answers a stall in a fixed order, a nudge, a sharper prompt, a smaller subtask, and a fork, and every scripted scenario prints as one JSON session record. Everything runs offline against synthetic input.

The pages in this handbook are the same pages as the `docs/` directory of the [repository](https://github.com/david-engelmann/westering), and every output block in them was captured from a real run of the binary.
