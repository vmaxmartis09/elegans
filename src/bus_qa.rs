use serde::Serialize;
use serde_json::json;
use std::collections::HashMap;
use std::fs;
use std::io::{self, Read};

#[derive(Serialize)]
struct ErrorBucket {
    kind: String,
    line: usize,
    count: usize,
}

fn is_network_error(lc: &str) -> bool {
    lc.contains(" 404 ")
        || lc.contains(" 500 ")
        || lc.contains(" 502 ")
        || lc.contains(" 503 ")
        || lc.contains(" 504 ")
        || lc.ends_with(" 404")
        || lc.ends_with(" 500")
        || lc.ends_with(" 502")
        || lc.ends_with(" 503")
        || lc.ends_with(" 504")
        || lc.contains("cors")
        || lc.contains("net::err_")
        || lc.contains("failed to fetch")
}

fn is_console_error(lc: &str) -> bool {
    lc.contains("error")
        || lc.contains("uncaught")
        || lc.contains("hydration")
        || lc.contains("exception")
        || lc.contains("typeerror")
        || lc.contains("referenceerror")
}

fn sample(counts: &HashMap<&str, (usize, usize)>) -> Vec<ErrorBucket> {
    counts
        .iter()
        .max_by_key(|(_, (count, line))| (*count, std::cmp::Reverse(*line)))
        .map(|(kind, (count, line))| ErrorBucket {
            kind: (*kind).to_owned(),
            line: *line,
            count: *count,
        })
        .into_iter()
        .collect()
}

pub fn run_qa_filter(args: &[String]) -> i32 {
    let raw = match args.first() {
        Some(f) => match fs::read_to_string(f) {
            Ok(s) => s,
            Err(e) => {
                let out = json!({
                    "st": "FAIL",
                    "error": format!("cannot read {f}: {e}"),
                    "console_err_count": 0,
                    "net_err_count": 0
                });
                println!("@fe:qa{}", out);
                return 1;
            }
        },
        None => {
            let mut s = String::new();
            let _ = io::stdin().read_to_string(&mut s);
            s
        }
    };

    if raw.trim().is_empty() {
        let out = json!({
            "st": "FAIL",
            "error": "empty QA log input",
            "console_err_count": 0,
            "net_err_count": 0
        });
        println!("@fe:qa{}", out);
        return 1;
    }

    let mut console_err_count = 0usize;
    let mut net_err_count = 0usize;
    let mut console_counts = HashMap::new();
    let mut net_counts = HashMap::new();

    for (index, line) in raw.lines().enumerate() {
        let lc = line.to_lowercase();
        let (total, counts, kind) = if is_network_error(&lc) {
            let kind = ["404", "500", "502", "503", "504"]
                .into_iter()
                .find(|status| lc.split_ascii_whitespace().any(|word| word == *status))
                .unwrap_or("network");
            (&mut net_err_count, &mut net_counts, kind)
        } else if is_console_error(&lc) {
            let kind = if lc.contains("hydration") {
                "hydration"
            } else {
                "console"
            };
            (&mut console_err_count, &mut console_counts, kind)
        } else {
            continue;
        };
        *total += 1;
        counts.entry(kind).or_insert((0, index + 1)).0 += 1;
    }

    let st = if console_err_count == 0 && net_err_count == 0 {
        "PASS"
    } else {
        "FAIL"
    };
    let out = json!({
        "st": st,
        "console_err_count": console_err_count,
        "net_err_count": net_err_count,
        "console_sample": sample(&console_counts),
        "net_sample": sample(&net_counts)
    });
    println!("@fe:qa{}", out);
    if st == "PASS" {
        0
    } else {
        1
    }
}
