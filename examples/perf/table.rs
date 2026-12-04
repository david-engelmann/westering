//! The Markdown table the measurement prints, one header and one row
//! per trace, with one column of best seconds and one of peak
//! resident memory for each binary measured.

/// The header line and the rule line for `count` binaries.
pub fn header(count: usize) -> (String, String) {
    let mut header = "| Shape | Events | Trace MiB | Detections |".to_string();
    let mut rule = "| --- | ---: | ---: | ---: |".to_string();
    for number in 1..=count {
        header.push_str(&format!(" Best s {number} |"));
        rule.push_str(" ---: |");
    }
    for number in 1..=count {
        header.push_str(&format!(" Peak RSS MiB {number} |"));
        rule.push_str(" ---: |");
    }
    header.push_str(" Output checksum |");
    rule.push_str(" --- |");
    (header, rule)
}

/// One row of measured cells. `seconds` and `rss` hold one cell per
/// binary, each written as a space, the text, and a closing bar.
pub fn row(
    name: &str,
    events: usize,
    size: f64,
    detections: &str,
    seconds: &str,
    rss: &str,
    agreed: &str,
) -> String {
    format!("| {name} | {events} | {size:.1} | {detections} |{seconds}{rss} {agreed} |")
}

/// The row of a size every binary skipped, with one cell for every
/// column of the header.
pub fn skipped_row(name: &str, events: usize, count: usize) -> String {
    format!(
        "| {name} | {events} | | |{}{} every binary skipped |",
        " skipped |".repeat(count),
        " |".repeat(count)
    )
}
