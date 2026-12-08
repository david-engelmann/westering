# Privacy and terms

This page says what westering does with your data and on what terms you may use it.

## Privacy

westering collects no data about you or your runs. It runs on your own machine, reads only the files it is given and its standard input, and writes only to its standard output and standard error. It opens no network connection, sends no telemetry, keeps no log of its own, and never calls a model or touches a running agent. The MCP server that `westering mcp` starts speaks only over standard input and output to the client that started it.

Tests in the suite hold the code to this page. One scans the crate source for sockets, the system clock, spawned processes, environment reads, sleeps and random number sources and fails when one appears, another fails when the source calls the file system for anything but reading a file or a directory, and a third fails when the crate depends on anything but anyhow, clap and thiserror.

Fetching westering is another matter. `cargo install` downloads the crate from crates.io, the install script and the release archives download from GitHub, and GitHub Pages serves this handbook, so those services see the requests you make to them under their own privacy policies.

## Terms of use

westering is free software under the [MIT License](https://github.com/david-engelmann/westering/blob/main/LICENSE). You may use, copy, change and share it under that license, which provides it as is, without warranty of any kind. There is no account, no hosted service and no fee.
