//! Read-only, aggregate-only measurement for #20. Never print a command,
//! conversation, workspace, file path or session id.
use minds_runtime_omp::SessionIndex;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader};

#[derive(Default)]
struct Counts {
    files: usize,
    unreadable: usize,
    malformed: usize,
    unmatched: usize,
    samples: [usize; 6],
    failures: [usize; 6],
}

fn patterns(command: &str) -> [bool; 6] {
    let lower = command.to_ascii_lowercase();
    let trimmed = lower.trim_start();
    [
        true,
        lower.contains("python -c"),
        command.matches("&&").count() >= 2,
        command.chars().count() > 500,
        command.contains("2>&1"),
        trimmed.starts_with("cd "),
    ]
}

impl Counts {
    fn read(&mut self, reader: impl BufRead) {
        self.files += 1;
        let mut calls = HashMap::new();
        for line in reader.lines() {
            let Ok(line) = line else {
                self.unreadable += 1;
                break;
            };
            let Ok(entry) = serde_json::from_str::<Value>(&line) else {
                self.malformed += 1;
                continue;
            };
            if entry["type"] != "message" {
                continue;
            }
            let message = &entry["message"];
            if message["role"] == "assistant" {
                for call in message["content"].as_array().into_iter().flatten() {
                    if call["type"] == "toolCall"
                        && call["name"] == "bash"
                        && let (Some(id), Some(command)) =
                            (call["id"].as_str(), call["arguments"]["command"].as_str())
                    {
                        calls.insert(id.to_owned(), patterns(command));
                    }
                }
            } else if message["role"] == "toolResult" && message["toolName"] == "bash" {
                let Some(flags) = message["toolCallId"]
                    .as_str()
                    .and_then(|id| calls.remove(id))
                else {
                    self.unmatched += 1;
                    continue;
                };
                let Some(failed) = message["isError"].as_bool() else {
                    self.unmatched += 1;
                    continue;
                };
                for (index, present) in flags.into_iter().enumerate() {
                    self.samples[index] += usize::from(present);
                    self.failures[index] += usize::from(present && failed);
                }
            }
        }
        self.unmatched += calls.len();
    }

    fn report(&self) -> Value {
        let mut rows = json!({});
        for (i, key) in [
            "all",
            "pythonInline",
            "longChain",
            "over500",
            "mergedStderr",
            "startsCd",
        ]
        .into_iter()
        .enumerate()
        {
            let (n, failed) = (self.samples[i], self.failures[i]);
            rows[key] =
                json!({"calls":n,"failed":failed,"rate":(n>0).then(||failed as f64/n as f64)});
        }
        json!({"files":self.files,"readErrors":self.unreadable,"malformed":self.malformed,"unmatched":self.unmatched,"groups":rows})
    }
}

fn main() -> Result<(), &'static str> {
    let since = std::env::args()
        .nth(1)
        .ok_or("provide a UTC cutoff YYYY-MM-DDTHH:MM:SS.sssZ")?;
    if since.len() != 24 || !since.ends_with('Z') || !since.is_ascii() {
        return Err("expected YYYY-MM-DDTHH:MM:SS.sssZ");
    }
    let mut before = Counts::default();
    let mut after = Counts::default();
    let mut unknown = 0;
    for session in SessionIndex::new().refresh_default().sessions {
        if session.timestamp.len() != 24 || !session.timestamp.ends_with('Z') {
            unknown += 1;
            continue;
        }
        let bucket = if session.timestamp < since {
            &mut before
        } else {
            &mut after
        };
        match std::fs::File::open(session.path) {
            Ok(file) => bucket.read(BufReader::new(file)),
            Err(_) => bucket.unreadable += 1,
        }
    }
    println!(
        "{}",
        json!({"before":before.report(),"since":after.report(),"unknownStart":unknown})
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairs_by_id_and_discards_text_even_for_out_of_order_errors() {
        let mut counts = Counts::default();
        let events = [
            json!({"role":"assistant","content":[
                {"type":"toolCall","name":"bash","id":"a","arguments":{"command":"cd folder && x && y"}},
                {"type":"toolCall","name":"bash","id":"b","arguments":{"command":"python -c private 2>&1"}}
            ]}),
            json!({"role":"toolResult","toolName":"bash","toolCallId":"b","isError":true}),
            json!({"role":"toolResult","toolName":"bash","toolCallId":"a","isError":false}),
        ];
        let lines = events
            .map(|message| json!({"type":"message","message":message}).to_string())
            .join("\n");
        counts.read(lines.as_bytes());
        assert_eq!(counts.samples, [2, 1, 1, 0, 1, 1]);
        assert_eq!(counts.failures, [1, 1, 0, 0, 1, 0]);
        assert!(!counts.report().to_string().contains("private"));
        assert!(counts.report()["groups"]["over500"]["rate"].is_null());
    }
}
