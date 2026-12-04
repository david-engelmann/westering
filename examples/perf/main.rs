//! Performance measurement for `westering detect` on large
//! synthetic traces.
//!
//! Two commands.
//!
//! `generate <shape> <events> <path>` writes one synthetic trace.
//!
//! `measure [--bin PATH] [--sizes LIST] [--shapes LIST] [--runs N]
//! [--cap SECONDS] [--dir PATH] [--keep]` writes every trace in turn,
//! runs the binary over it, and prints one Markdown table row per
//! trace with the best wall time of the runs, the peak resident
//! memory of one more run, the detection count, and a checksum of
//! the output bytes, so two binaries can be compared byte for byte
//! at every size. A run past the cap is stopped and the larger sizes
//! of its shape are skipped.
//!
//! Build the release binary first, then run this example with
//! `cargo run --release --example perf -- measure`.

mod shapes;

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use shapes::{SHAPES, trace_json};

struct Options {
    bin: PathBuf,
    sizes: Vec<usize>,
    shapes: Vec<String>,
    runs: usize,
    cap: Duration,
    dir: PathBuf,
    keep: bool,
}

fn usage() -> ! {
    eprintln!(
        "usage: perf generate <shape> <events> <path>\n       perf measure [--bin PATH] [--sizes LIST] [--shapes LIST] [--runs N] [--cap SECONDS] [--dir PATH] [--keep]\nshapes: {}",
        SHAPES.join(", ")
    );
    std::process::exit(2);
}

fn parse_list<T: std::str::FromStr>(text: &str) -> Vec<T> {
    text.split(',')
        .map(|item| item.trim().parse().unwrap_or_else(|_| usage()))
        .collect()
}

fn parse_options(args: &[String]) -> Options {
    let mut options = Options {
        bin: PathBuf::from("target/release/westering"),
        sizes: vec![1_000, 10_000, 100_000, 1_000_000],
        shapes: SHAPES.iter().map(|name| name.to_string()).collect(),
        runs: 3,
        cap: Duration::from_secs(120),
        dir: PathBuf::from("target/perf"),
        keep: false,
    };
    let mut at = 0;
    while at < args.len() {
        let flag = args[at].as_str();
        if flag == "--keep" {
            options.keep = true;
            at += 1;
            continue;
        }
        let value = args.get(at + 1).unwrap_or_else(|| usage());
        match flag {
            "--bin" => options.bin = PathBuf::from(value),
            "--sizes" => options.sizes = parse_list(value),
            "--shapes" => options.shapes = parse_list(value),
            "--runs" => options.runs = value.parse().unwrap_or_else(|_| usage()),
            "--cap" => options.cap = Duration::from_secs(value.parse().unwrap_or_else(|_| usage())),
            "--dir" => options.dir = PathBuf::from(value),
            _ => usage(),
        }
        at += 2;
    }
    for name in &options.shapes {
        if !SHAPES.contains(&name.as_str()) {
            usage();
        }
    }
    if options.runs == 0 {
        usage();
    }
    options
}

/// The first line a command prints, or the word unknown when
/// it cannot run.
fn command_line(program: &str, args: &[&str]) -> String {
    Command::new(program)
        .args(args)
        .output()
        .ok()
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .map(|text| text.lines().next().unwrap_or("").trim().to_string())
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| "unknown".to_string())
}

fn print_machine() {
    if cfg!(target_os = "macos") {
        let cpu = command_line("sysctl", &["-n", "machdep.cpu.brand_string"]);
        let bytes = command_line("sysctl", &["-n", "hw.memsize"]);
        let memory = bytes
            .parse::<u64>()
            .map(|value| format!("{} GiB", value / (1 << 30)))
            .unwrap_or(bytes);
        let version = command_line("sw_vers", &["-productVersion"]);
        let load = command_line("sysctl", &["-n", "vm.loadavg"]);
        println!("machine: {cpu}, {memory} memory, macOS {version}, load average {load}");
    } else {
        let system = command_line("uname", &["-srm"]);
        println!("machine: {system}");
    }
}

/// FNV-1a over the output bytes, enough to tell two outputs apart.
fn checksum(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

fn spawn_detect(bin: &Path, trace: &Path, out: &Path) -> Child {
    let file = std::fs::File::create(out).expect("output file opens");
    Command::new(bin)
        .args(["detect", "--trace"])
        .arg(trace)
        .stdout(file)
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap_or_else(|error| panic!("{} does not run, {error}", bin.display()))
}

/// The wall time of one run, or None when the run passed the cap
/// and was stopped. The wait polls every tenth of a millisecond.
fn timed_run(bin: &Path, trace: &Path, out: &Path, cap: Duration) -> Option<Duration> {
    let started = Instant::now();
    let mut child = spawn_detect(bin, trace, out);
    loop {
        if let Some(status) = child.try_wait().expect("child is waited on") {
            let elapsed = started.elapsed();
            assert!(status.success(), "detect exited with {status}");
            return Some(elapsed);
        }
        if started.elapsed() > cap {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(Duration::from_micros(100));
    }
}

/// Peak resident memory of one run in MiB, read from the system
/// time command, or None where that command is missing.
fn peak_rss_mib(bin: &Path, trace: &Path) -> Option<f64> {
    let flag = if cfg!(target_os = "macos") {
        "-l"
    } else {
        "-v"
    };
    let output = Command::new("/usr/bin/time")
        .arg(flag)
        .arg(bin)
        .args(["detect", "--trace"])
        .arg(trace)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stderr);
    for line in text.lines() {
        let line = line.trim();
        if let Some(number) = line.strip_suffix("maximum resident set size") {
            let bytes: f64 = number.trim().parse().ok()?;
            return Some(bytes / (1024.0 * 1024.0));
        }
        if let Some(number) = line.strip_prefix("Maximum resident set size (kbytes):") {
            let kib: f64 = number.trim().parse().ok()?;
            return Some(kib / 1024.0);
        }
    }
    None
}

fn measure(options: &Options) {
    assert!(
        options.bin.is_file(),
        "{} is missing, build it with cargo build --release",
        options.bin.display()
    );
    std::fs::create_dir_all(&options.dir).expect("measurement directory is created");
    print_machine();
    println!(
        "binary: {}, best of {} runs, cap {} s",
        options.bin.display(),
        options.runs,
        options.cap.as_secs()
    );
    println!();
    println!(
        "| Shape | Events | Trace MiB | Detections | Best seconds | Peak RSS MiB | Output checksum |"
    );
    println!("| --- | ---: | ---: | ---: | ---: | ---: | --- |");
    for name in &options.shapes {
        let mut capped = false;
        for &events in &options.sizes {
            if capped {
                println!("| {name} | {events} | | | skipped | | |");
                continue;
            }
            let text = trace_json(name, events).expect("shape is known");
            let trace = options.dir.join(format!("{name}-{events}.json"));
            let out = options.dir.join(format!("{name}-{events}.out.json"));
            std::fs::write(&trace, &text).expect("trace is written");
            let size = text.len() as f64 / (1024.0 * 1024.0);
            drop(text);
            let mut best: Option<Duration> = None;
            for _ in 0..options.runs {
                match timed_run(&options.bin, &trace, &out, options.cap) {
                    Some(elapsed) => {
                        best = Some(best.map_or(elapsed, |held| held.min(elapsed)));
                    }
                    None => {
                        capped = true;
                        break;
                    }
                }
            }
            if capped {
                println!(
                    "| {name} | {events} | {size:.1} | | over {} | | |",
                    options.cap.as_secs()
                );
            } else {
                let bytes = std::fs::read(&out).expect("output is read");
                let detections = String::from_utf8_lossy(&bytes)
                    .matches("\"shape\": ")
                    .count();
                let rss = peak_rss_mib(&options.bin, &trace)
                    .map(|mib| format!("{mib:.1}"))
                    .unwrap_or_else(|| "n/a".to_string());
                let seconds = best.expect("one run finished").as_secs_f64();
                println!(
                    "| {name} | {events} | {size:.1} | {detections} | {seconds:.4} | {rss} | {} |",
                    checksum(&bytes)
                );
            }
            if !options.keep {
                let _ = std::fs::remove_file(&trace);
                let _ = std::fs::remove_file(&out);
            }
        }
    }
    if cfg!(target_os = "macos") {
        println!();
        println!(
            "load average at the end {}",
            command_line("sysctl", &["-n", "vm.loadavg"])
        );
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("generate") if args.len() == 4 => {
            let events: usize = args[2].parse().unwrap_or_else(|_| usage());
            let text = trace_json(&args[1], events).unwrap_or_else(|| usage());
            std::fs::write(&args[3], text).expect("trace is written");
        }
        Some("measure") => measure(&parse_options(&args[1..])),
        _ => usage(),
    }
}
