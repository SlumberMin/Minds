/// Whether `haystack` contains `needle`, case-insensitively.
///
/// Lowercasing both sides is the whole rule. It is not Unicode-aware folding —
/// which would need a case-folding table — but it handles the cases that matter
/// here, and a case-insensitive substring match is what a user means by "search".
pub fn matches(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }
    haystack.to_lowercase().contains(&needle.to_lowercase())
}

/// Cut `text` around the match so the hit shows why it matched.
///
/// The window is in **characters**, not bytes: a byte window over CJK text would
/// cut mid-codepoint and panic, and would show a third as much text.
pub fn excerpt(text: &str, needle: &str, radius: usize) -> (String, usize) {
    find_excerpt(text, &needle.to_lowercase(), radius)
        .unwrap_or_else(|| (text.chars().take(radius.saturating_mul(2)).collect(), 0))
}

/// Locate a lowercased query once and return a window in the original string.
pub(super) fn find_excerpt(text: &str, query: &str, radius: usize) -> Option<(String, usize)> {
    let lower = text.to_lowercase();
    let at = lower.find(query)?;
    let end = at + query.len();
    // Unicode lowercase can expand one input character into several, e.g.
    // İ → i + combining dot. Map both ends back before choosing the window.
    let (first, after) = if text.is_ascii() {
        (at, end)
    } else {
        let mut offset = 0;
        let mut first = 0;
        let mut after = 0;
        for ch in text.chars() {
            if offset >= end {
                break;
            }
            offset += ch.to_lowercase().map(char::len_utf8).sum::<usize>();
            after += 1;
            if offset <= at {
                first = after;
            }
        }
        (first, after)
    };
    let start = first.saturating_sub(radius);
    let mut chars = text.chars().skip(start);
    let mut body = String::new();
    if start > 0 {
        body.push('…');
    }
    let visible_at = first - start + usize::from(start > 0);
    body.extend(chars.by_ref().take((after - start).saturating_add(radius)));
    if chars.next().is_some() {
        body.push('…');
    }
    Some((body, visible_at))
}
