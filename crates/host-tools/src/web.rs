//! Web tools: fetch and search.

/// Fetch a URL and extract its readable content.
pub async fn fetch_url(url: &str, prompt: Option<&str>) -> Result<String, String> {
    let client = reqwest::Client::builder()
        .user_agent("Minds/0.1 (WebFetch)")
        .build()
        .map_err(|e| format!("failed to build HTTP client: {e}"))?;

    let response = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("request failed: {e}"))?;

    if !response.status().is_success() {
        return Err(format!("HTTP {}", response.status()));
    }

    let content_type = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_lowercase();

    let body = response
        .text()
        .await
        .map_err(|e| format!("failed to read response: {e}"))?;

    // For HTML, extract readable text; for other types, return as-is.
    let extracted = if content_type.contains("html") {
        extract_html_text(&body)
    } else {
        body
    };

    // If a prompt was given, include it as context for the caller.
    if let Some(prompt) = prompt {
        Ok(format!(
            "Content from {url}:\n\n{extracted}\n\n---\nPrompt: {prompt}\n(Extract relevant information from the content above)",
        ))
    } else {
        Ok(extracted)
    }
}

/// Extract readable text from HTML.
///
/// Strips tags, scripts, and styles. A proper implementation would use a DOM
/// parser, but this is good enough for most documentation pages.
fn extract_html_text(html: &str) -> String {
    // Remove script and style blocks.
    let mut text = html.to_string();
    for tag in &["script", "style", "nav", "footer", "header"] {
        let pattern = format!(r"(?s)<{tag}[^>]*>.*?</{tag}>");
        if let Ok(re) = regex::Regex::new(&pattern) {
            text = re.replace_all(&text, "").to_string();
        }
    }

    // Replace block-level tags with newlines.
    for tag in &["p", "div", "br", "h1", "h2", "h3", "h4", "h5", "h6", "li"] {
        text = text.replace(&format!("<{tag}"), &format!("\n<{tag}"));
    }

    // Strip all remaining tags.
    if let Ok(re) = regex::Regex::new(r"<[^>]+>") {
        text = re.replace_all(&text, "").to_string();
    }

    // Decode common HTML entities.
    text = text
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"");

    // Collapse whitespace.
    let lines: Vec<&str> = text
        .lines()
        .map(|line| line.trim())
        .filter(|line| !line.is_empty())
        .collect();

    lines.join("\n")
}
