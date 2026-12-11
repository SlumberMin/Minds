//! Structured test-report tally parsers.
//!
//! Only structured summaries count as evidence (§6.1): vitest JSON reporter
//! output and `cargo test` per-binary result lines. Free-text output is
//! deliberately not parsed — a tally we cannot structure stays `None`,
//! which the gate degrades to `Missing` rather than `Contradicted`.

/// Tally from a structured test report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tally {
    pub passed: u32,
    pub failed: u32,
}

/// Parse the vitest JSON reporter's summary object
/// (`{"numPassedTests": n, "numFailedTests": n, ...}`).
pub fn parse_vitest_summary(json_text: &str) -> Option<Tally> {
    let value: serde_json::Value = serde_json::from_str(json_text).ok()?;
    Some(Tally {
        passed: value.get("numPassedTests")?.as_u64()? as u32,
        failed: value.get("numFailedTests")?.as_u64()? as u32,
    })
}

/// Sum `cargo test` result lines (`test result: ok. 12 passed; 0 failed; ...`).
/// Returns `None` when no result line is present.
pub fn parse_cargo_test_output(output: &str) -> Option<Tally> {
    let mut total = Tally {
        passed: 0,
        failed: 0,
    };
    let mut found = false;
    for line in output.lines() {
        let Some(rest) = line.trim().strip_prefix("test result:") else {
            continue;
        };
        // Drop the leading "ok."/"FAILED." verdict word before splitting.
        let rest = rest.trim().split_once('.').map_or(rest, |(_, tail)| tail);
        found = true;
        for part in rest.split([',', ';']) {
            let part = part.trim();
            if let Some(n) = part.strip_suffix("passed") {
                total.passed += n.trim().parse().unwrap_or(0);
            } else if let Some(n) = part.strip_suffix("failed") {
                total.failed += n.trim().parse().unwrap_or(0);
            }
        }
    }
    found.then_some(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vitest_summary_parses() {
        let tally = parse_vitest_summary(r#"{"numPassedTests":42,"numFailedTests":1}"#);
        assert_eq!(
            tally,
            Some(Tally {
                passed: 42,
                failed: 1
            })
        );
        assert_eq!(parse_vitest_summary("not json"), None);
    }

    #[test]
    fn cargo_lines_sum_across_binaries() {
        let out = "running 3 tests\ntest result: ok. 3 passed; 0 failed; 0 ignored\n\
                   test result: FAILED. 10 passed; 2 failed; 0 ignored\n";
        assert_eq!(
            parse_cargo_test_output(out),
            Some(Tally {
                passed: 13,
                failed: 2
            })
        );
        assert_eq!(parse_cargo_test_output("no results here"), None);
    }
}
