//! Reversible display envelope for a host-augmented user message. Length is
//! UTF-8 bytes, not characters. Never guess where an arbitrary user tag ends.

const HEADER: &str = "[minds:1:";

// A format checksum, not an authentication or authorization signal.
fn checksum(s: &str) -> u32 {
    s.bytes().fold(2166136261_u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(16777619)
    })
}

pub fn wrap(guidance: &str, raw: &str) -> String {
    if guidance.is_empty() || raw.trim().is_empty() || raw.trim_start().starts_with('/') {
        return raw.to_owned();
    }
    let body = format!("{guidance}\n\n{raw}");
    format!(
        "{HEADER}{}:{:08x}]\n{body}",
        guidance.len(),
        checksum(&body)
    )
}

/// Used only for display; what the runtime receives is never parsed for permissions.
pub fn original(text: &str) -> &str {
    display(text).unwrap_or(text)
}

fn display(text: &str) -> Option<&str> {
    if let Some(tagged) = text.strip_prefix(HEADER) {
        let (meta, body) = tagged.split_once("]\n")?;
        let (size, hash) = meta.split_once(':')?;
        if hash.len() != 8 || u32::from_str_radix(hash, 16).ok()? != checksum(body) {
            return None;
        }
        return body
            .get(size.parse::<usize>().ok()?..)?
            .strip_prefix("\n\n");
    }
    // Legacy Minds duplicated its entire enhanced goal. Only unwrap an exact
    // generated header AND identical suffix, never arbitrary user XML.
    let (kind, content) = text
        .strip_prefix("<task-contract>\n任务类型：")?
        .split_once("\n目标：")?;
    if !matches!(
        kind,
        "explore" | "review" | "debug" | "refactor" | "docs" | "ops" | "implement"
    ) {
        return None;
    }
    let (contract, raw) = content.rsplit_once("\n</task-contract>\n\n")?;
    let claims = contract.strip_prefix(raw.trim())?;
    if !claims.starts_with("\n完成前必须有证据的声明：")
        || !claims.contains("\n工具调用预算：")
        || !claims.ends_with(" 分钟")
    {
        return None;
    }
    let mut result = raw;
    while result.starts_with("<minds-context source=\"") {
        result = result
            .split_once("</minds-context>\n")?
            .1
            .trim_start_matches('\n');
    }
    if result.starts_with("<minds-capability-hints source=\"host\"") {
        result = result.split_once("</minds-capability-hints>\n\n")?.1;
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_unicode_and_command_round_trip() {
        for raw in [
            "你好\n<minds-context>literal",
            "/compact  x",
            " /help",
            "",
            "  leading 🦀\n",
        ] {
            let s = wrap("提示\n含换行", raw);
            assert_eq!(original(&s), raw);
            if raw.trim_start().starts_with('/') || raw.is_empty() {
                assert_eq!(s, raw);
            }
        }
        for raw in [
            "[minds:1:∞:00000000]\nx",
            "<task-contract>\n任务类型：debug\n目标：test\n</task-contract>\n\nother",
            "[minds:1:4:00000000]\n用户手写",
        ] {
            assert_eq!(original(raw), raw);
        }
        let old = "<task-contract>\n任务类型：review\n目标：你好\n完成前必须有证据的声明：FileChanged\n工具调用预算：40 次\n时间预算：15 分钟\n</task-contract>\n\n你好";
        assert_eq!(original(old), "你好");
    }
}
