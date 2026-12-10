//! Web tools: fetch and search.

use omp_rpc::{HostTool, HostToolOutput};
use serde_json::{Map, Value, json};

use crate::{optional_string, require_string, string_param, optional_string_param};

/// Fetch content from a URL.
///
/// Downloads the page, extracts readable text, and optionally summarizes it
/// based on a prompt. Useful for reading documentation, articles, and APIs
/// without leaving the conversation.
pub fn web_fetch_tool() -> HostTool {
    HostTool::new(
        "WebFetch",
        "Fetch and extract readable content from a URL. Use for reading documentation, \
         articles, or any web page. Optionally provide a prompt to extract specific information.",
        parameters_schema(),
        |args, _ctx| {
            let url = require_string(&args, "url")?;
            let prompt = optional_string(&args, "prompt");

            // Run the async fetch on the tokio runtime.
            let result = tokio::task::block_in_place(|| {
                tokio::runtime::Handle::current().block_on(fetch_url(&url, prompt.as_deref()))
            });

            match result {
                Ok(content) => Ok(HostToolOutput::Text(content)),
                Err(err) => Ok(HostToolOutput::Text(format!("Error fetching URL: {err}"))),
            }
        },
    )
    .label("Fetch web page")
}

/// Search the web for information.
///
/// Returns a list of search results with titles, snippets, and URLs.
/// Uses a public search API (placeholder implementation).
pub fn web_search_tool() -> HostTool {
    HostTool::new(
        "WebSearch",
        "Search the web for current information. Returns titles, snippets, and URLs. \
         Use for finding recent news, documentation, or answers that may not be in training data.",
        search_parameters_schema(),
        |args, _ctx| {
            let query = require_string(&args, "query")?;

            // Placeholder: real implementation would call a search API.
            let results = json!({
                "query": query,
                "results": [
                    {
                        "title": format!("Search results for: {query}"),
                        "snippet": "Web search is not yet configured. Set up a search API key to enable this tool.",
                        "url": "https://example.com"
                    }
                ]
            });

            Ok(HostToolOutput::Text(serde_json::to_string_pretty(&results).unwrap()))
        },
    )
    .label("Search web")
}

fn parameters_schema() -> Map<String, Value> {
    let mut properties = Map::new();
    properties.insert("url".into(), string_param("The URL to fetch content from"));
    properties.insert(
        "prompt".into(),
        optional_string_param("Optional: describe what information to extract from the page"),
    );

    json!({
        "type": "object",
        "properties": properties,
        "required": ["url"]
    })
    .as_object()
    .unwrap()
    .clone()
}

fn search_parameters_schema() -> Map<String, Value> {
    let mut properties = Map::new();
    properties.insert(
        "query".into(),
        string_param("The search query (max 100 characters)"),
    );

    json!({
        "type": "object",
        "properties": properties,
        "required": ["query"]
    })
    .as_object()
    .unwrap()
    .clone()
}

/// Fetch a URL and extract its readable content.
async fn fetch_url(url: &str, prompt: Option<&str>) -> Result<String, String> {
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
