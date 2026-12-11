//! Rule-based memory extraction (ADR-0029). Only explicit instruction lines
//! in *user* messages become candidates; assistant and tool text never do,
//! so injected content cannot persist itself (OWASP LLM01).

const MARKERS: [&str; 3] = ["记住：", "记住:", "remember:"];

/// A proposed memory awaiting user approval.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub title: String,
    pub body: String,
}

fn strip_marker(line: &str) -> Option<&str> {
    let line = line.trim_start();
    for m in MARKERS {
        if line.len() >= m.len()
            && line.is_char_boundary(m.len())
            && line[..m.len()].eq_ignore_ascii_case(m)
        {
            let rest = line[m.len()..].trim();
            return (!rest.is_empty()).then_some(rest);
        }
    }
    None
}

fn title_of(body: &str) -> String {
    let t: String = body.chars().take(40).collect();
    if body.chars().count() > 40 {
        format!("{t}…")
    } else {
        t
    }
}

/// Extract deduplicated candidates from user messages, in order.
pub fn extract<'a>(user_messages: impl IntoIterator<Item = &'a str>) -> Vec<Candidate> {
    let mut out: Vec<Candidate> = Vec::new();
    for msg in user_messages {
        for line in msg.lines() {
            if let Some(body) = strip_marker(line)
                && !out.iter().any(|c| c.body == body)
            {
                out.push(Candidate {
                    title: title_of(body),
                    body: body.to_string(),
                });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_explicit_lines_only() {
        let c = extract([
            "随便聊聊\n记住：用 bun 不用 npm\n  Remember: tabs",
            "记住:用 bun 不用 npm",
        ]);
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].body, "用 bun 不用 npm");
        assert_eq!(c[1].body, "tabs");
    }

    #[test]
    fn ignores_empty_and_mid_line() {
        assert!(extract(["记住：   ", "请记住：x", "remember"]).is_empty());
    }

    #[test]
    fn long_body_gets_short_title() {
        let body = "a".repeat(60);
        let c = extract([format!("remember: {body}").as_str()]);
        assert!(c[0].title.ends_with('…'));
        assert_eq!(c[0].body, body);
    }
}
