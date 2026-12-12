//! Web tools: fetch and search.

/// Fetch a URL and extract its readable content.
/// Hard cap on a fetched body; beyond this the page is not worth the memory.
const MAX_FETCH_BYTES: usize = 2 * 1024 * 1024;

/// Reject URLs that point at non-public destinations.
///
/// This checks the literal host: `localhost` and IP literals in loopback,
/// private, link-local, or unspecified ranges are refused, as are embedded
/// credentials. A DNS name that *resolves* to a private address can still
/// slip through (TOCTOU between resolution here and inside reqwest); fully
/// closing that needs a connecting-IP check in the transport, which reqwest
/// does not expose cleanly — the literal check covers the direct cases
/// (metadata endpoints are IP literals).
fn validate_fetch_url(url: &str) -> Result<reqwest::Url, String> {
    let parsed = reqwest::Url::parse(url).map_err(|e| format!("invalid URL: {e}"))?;
    match parsed.scheme() {
        "http" | "https" => {}
        scheme => return Err(format!("unsupported URL scheme: {scheme}")),
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("URLs with embedded credentials are not fetched".into());
    }
    let Some(host) = parsed.host_str() else {
        return Err("URL has no host".into());
    };
    if host.eq_ignore_ascii_case("localhost") {
        return Err("refusing to fetch a loopback URL".into());
    }
    if let Ok(ip) = host.parse::<std::net::IpAddr>() {
        let blocked = match ip {
            std::net::IpAddr::V4(v4) => {
                v4.is_loopback()
                    || v4.is_private()
                    || v4.is_link_local()
                    || v4.is_unspecified()
                    || v4.is_multicast()
                    || v4.is_broadcast()
            }
            std::net::IpAddr::V6(v6) => {
                v6.is_loopback() || v6.is_unspecified() || v6.is_multicast()
            }
        };
        if blocked {
            return Err("refusing to fetch a non-public IP URL".into());
        }
    }
    Ok(parsed)
}

pub async fn fetch_url(url: &str, prompt: Option<&str>) -> Result<String, String> {
    let parsed = validate_fetch_url(url)?;
    let client = reqwest::Client::builder()
        .user_agent("Minds/0.1 (WebFetch)")
        .timeout(std::time::Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::limited(5))
        .build()
        .map_err(|e| format!("failed to build HTTP client: {e}"))?;

    let mut response = client
        .get(parsed)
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

    let mut bytes: Vec<u8> = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|e| format!("failed to read response: {e}"))?
    {
        if bytes.len() + chunk.len() > MAX_FETCH_BYTES {
            return Err(format!("response exceeds {MAX_FETCH_BYTES} bytes"));
        }
        bytes.extend_from_slice(&chunk);
    }
    let body = String::from_utf8_lossy(&bytes).into_owned();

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
