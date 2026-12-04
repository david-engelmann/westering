//! Synthetic trace shapes for the performance measurement.
//!
//! Every shape is a pure function of its name and its event count,
//! so the same arguments write the same bytes on every run and on
//! every machine. No shape reads a clock or draws a random number,
//! and every call text is plain ASCII with no character JSON has to
//! escape.

/// The shape names, in the order the measurement prints them.
pub const SHAPES: [&str; 8] = [
    "no_windows",
    "long_distinct",
    "short_windows",
    "long_identical",
    "near_cycles",
    "fixation_heavy",
    "loop_runs",
    "share_edge",
];

struct Ev {
    tool: String,
    call: String,
    progress: bool,
}

fn ev(tool: &str, call: String, progress: bool) -> Ev {
    Ev {
        tool: tool.to_string(),
        call,
        progress,
    }
}

/// The available tools and the events of one shape, exactly
/// `events` long.
fn build(name: &str, events: usize) -> Option<(Vec<String>, Vec<Ev>)> {
    let mut out: Vec<Ev> = Vec::with_capacity(events + 8);
    let tools: Vec<&str> = match name {
        // Distinct calls that all make progress, so no stall window
        // opens and the run costs the reader and the writer alone.
        "no_windows" => {
            let three = ["grep", "read", "edit"];
            for k in 0..events {
                let tool = three[k % 3];
                out.push(ev(tool, format!("{tool}(q={k})"), true));
            }
            three.to_vec()
        }
        // One stall window of distinct calls, three tools in turn,
        // every available tool used.
        "long_distinct" => {
            let three = ["grep", "read", "edit"];
            for k in 0..events {
                let tool = three[k % 3];
                out.push(ev(tool, format!("{tool}(q={k})"), false));
            }
            three.to_vec()
        }
        // Windows of eight calls closed by a progress call. Each
        // window holds a run of three identical grep calls and four
        // varied read calls, one looping and one fixation catch.
        "short_windows" => {
            let mut k = 0;
            while out.len() < events {
                for _ in 0..3 {
                    out.push(ev("grep", format!("grep(q={k})"), false));
                }
                for i in 0..4 {
                    out.push(ev("read", format!("read(f={k}.{i})"), false));
                }
                out.push(ev("edit", format!("edit(e={k})"), false));
                out.push(ev("test", format!("test(t={k})"), true));
                k += 1;
            }
            vec!["grep", "read", "edit", "test", "finish"]
        }
        // One call repeated through one stall window.
        "long_identical" => {
            for _ in 0..events {
                out.push(ev("grep", "grep(q=same)".to_string(), false));
            }
            vec!["grep", "read"]
        }
        // A cycle of four calls whose last call changes on every
        // turn, so no cycle ever repeats twice in a row.
        "near_cycles" => {
            let mut k = 0;
            while out.len() < events {
                out.push(ev("grep", "grep(q=a)".to_string(), false));
                out.push(ev("read", "read(f=b)".to_string(), false));
                out.push(ev("edit", "edit(e=c)".to_string(), false));
                out.push(ev("test", format!("test(t={k})"), false));
                k += 1;
            }
            vec!["grep", "read", "edit", "test", "finish"]
        }
        // Sixteen tools take turns in blocks of six varied calls in
        // one stall window while one available tool goes unused.
        "fixation_heavy" => {
            let names: Vec<String> = (0..16).map(|t| format!("tool{t:02}")).collect();
            let mut k = 0;
            while out.len() < events {
                let tool = &names[k % 16];
                for i in 0..6 {
                    out.push(ev(tool, format!("{tool}(q={k}.{i})"), false));
                }
                k += 1;
            }
            out.truncate(events);
            let mut available: Vec<String> = names;
            available.push("finish".to_string());
            return Some((available, out));
        }
        // Runs of three identical calls back to back in one stall
        // window, each run a looping catch of its own.
        "loop_runs" => {
            let three = ["grep", "read", "edit"];
            let mut k = 0;
            while out.len() < events {
                let tool = three[k % 3];
                for _ in 0..3 {
                    out.push(ev(tool, format!("{tool}(q={k})"), false));
                }
                k += 1;
            }
            three.to_vec()
        }
        // The fixation share at its edge. The first half repeats
        // three identical grep calls and one read call, a share of
        // exactly three quarters. The second half opens with a grep
        // call that differs and then repeats three varied grep calls
        // and one read call. Every span of four grep calls holds a
        // read call and both tools are the only available tools, so
        // no span qualifies, and a search that walks the second half
        // from each start in the first half does quadratic work.
        "share_edge" => {
            let blocks = events / 8;
            for _ in 0..blocks {
                for _ in 0..3 {
                    out.push(ev("grep", "grep(q=a)".to_string(), false));
                }
                out.push(ev("read", "read(f=a)".to_string(), false));
            }
            out.push(ev("grep", "grep(q=b)".to_string(), false));
            out.push(ev("read", "read(f=head)".to_string(), false));
            let mut m = 0;
            while out.len() < events {
                for i in 0..3 {
                    out.push(ev("grep", format!("grep(q={m}.{i})"), false));
                }
                out.push(ev("read", format!("read(f={m})"), false));
                m += 1;
            }
            vec!["grep", "read"]
        }
        _ => return None,
    };
    out.truncate(events);
    Some((tools.iter().map(|tool| tool.to_string()).collect(), out))
}

/// The trace document of one shape at one event count, one event
/// per line, or None for a name that is not a shape.
pub fn trace_json(name: &str, events: usize) -> Option<String> {
    let (tools, list) = build(name, events)?;
    let mut text = String::with_capacity(96 * events + 256);
    text.push_str(&format!(
        "{{\"trace_id\": \"perf-{name}-{events}\", \"goal\": \"Synthetic performance trace\", \"synthetic\": true, \"tools_available\": ["
    ));
    for (index, tool) in tools.iter().enumerate() {
        if index > 0 {
            text.push_str(", ");
        }
        text.push_str(&format!("\"{tool}\""));
    }
    text.push_str("], \"events\": [");
    for (step, item) in list.iter().enumerate() {
        if step > 0 {
            text.push(',');
        }
        text.push_str(&format!(
            "\n{{\"step\": {step}, \"tool\": \"{}\", \"call\": \"{}\", \"progress\": {}}}",
            item.tool, item.call, item.progress
        ));
    }
    text.push_str("\n]}\n");
    Some(text)
}
