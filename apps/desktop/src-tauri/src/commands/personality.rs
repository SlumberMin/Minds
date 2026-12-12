//! Personality config commands. Reads/writes the layered agent personality
//! files (IDENTITY.md, styles/*.md, PREFERENCES.md, etc.) and composes them
//! into PERSONALITY.md — the same logic as `omp-style.sh` but in Rust so it
//! works on every platform without a shell.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use minds_runtime_omp::config_file;

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonalityError {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonalityPrefs {
    pub no_emojis: bool,
    pub explain_why: bool,
    pub proactive: bool,
    pub comment_lang: String,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonalitySnapshot {
    pub style: String,
    pub styles: Vec<String>,
    pub identity: String,
    pub prefs: PersonalityPrefs,
    pub review_level: String,
    pub review_level_key: String,
    pub anti_sycophancy: String,
    pub language: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonalitySaveArgs {
    pub style: String,
    pub no_emojis: bool,
    pub explain_why: bool,
    pub proactive: bool,
    pub comment_lang: String,
    pub review_level: String,
}

fn agent_dir() -> Result<PathBuf, PersonalityError> {
    config_file::config_directory().ok_or_else(|| PersonalityError {
        code: "no-config-dir".into(),
        message: "找不到 OMP 配置目录".into(),
    })
}

fn read_file_or(path: &Path, default: &str) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|_| default.into())
}

fn parse_prefs(text: &str) -> PersonalityPrefs {
    let mut prefs = PersonalityPrefs {
        no_emojis: true,
        explain_why: true,
        proactive: true,
        comment_lang: "english".into(),
    };
    for line in text.lines() {
        let lower = line.to_lowercase();
        if lower.starts_with("no emojis") || lower.starts_with("表情") {
            prefs.no_emojis = !lower.contains("用") || lower.contains("不用");
        } else if lower.starts_with("explain") || lower.starts_with("解释") {
            if lower.contains("skip") || lower.contains("无") {
                prefs.explain_why = false;
            }
        } else if lower.starts_with("proactively") || lower.starts_with("主动") {
            prefs.proactive = !lower.contains("不");
        } else if lower.contains("comment") && lower.contains("language") || lower.contains("注释")
        {
            if lower.contains("中文") || lower.contains("chinese") {
                prefs.comment_lang = "chinese".into();
            } else if lower.contains("跟随") || lower.contains("follow") {
                prefs.comment_lang = "follow".into();
            }
        }
    }
    prefs
}

fn format_prefs(args: &PersonalitySaveArgs) -> String {
    let emoji = if args.no_emojis {
        "No emojis."
    } else {
        "Emojis allowed."
    };
    let explain = if args.explain_why {
        "Explain \"why\" for key decisions."
    } else {
        "Skip explanations."
    };
    let proactive = if args.proactive {
        "Proactively suggest improvements."
    } else {
        "No proactive suggestions."
    };
    let lang = match args.comment_lang.as_str() {
        "chinese" => "Code comments in Chinese.",
        "follow" => "Code comments follow conversation language.",
        _ => "Code comments in English.",
    };
    format!("{emoji} {explain} {proactive} {lang}\n")
}

fn compose_personality(dir: &Path, style: &str, prefs_text: &str) -> Result<(), PersonalityError> {
    // The style name reaches a path join below; anything with a separator
    // would read arbitrary .md files into the system prompt.
    if style.contains('/')
        || style.contains('\\')
        || style == "."
        || style == ".."
        || style.is_empty()
    {
        return Err(PersonalityError {
            code: "invalid-style".into(),
            message: format!("无效的样式名称：{style}"),
        });
    }
    let mut content = String::new();

    let identity = read_file_or(&dir.join("IDENTITY.md"), "");
    content.push_str(&identity);
    content.push('\n');

    let style_content = read_file_or(&dir.join("styles").join(format!("{style}.md")), "");
    content.push_str(&style_content);
    content.push('\n');

    content.push_str(prefs_text);
    content.push('\n');

    let review = read_file_or(&dir.join("REVIEW_LEVEL.md"), "");
    content.push_str(&review);
    content.push('\n');

    let anti = read_file_or(&dir.join("ANTI_SYCOPHANCY.md"), "");
    content.push_str(&anti);
    content.push('\n');

    let lang = read_file_or(&dir.join("LANGUAGE.md"), "");
    content.push_str(&lang);
    content.push('\n');

    std::fs::write(dir.join("PERSONALITY.md"), &content).map_err(|e| PersonalityError {
        code: "write-failed".into(),
        message: format!("写入 PERSONALITY.md 失败: {e}"),
    })?;

    std::fs::write(dir.join("styles").join(".current-style"), style).map_err(|e| {
        PersonalityError {
            code: "write-failed".into(),
            message: format!("写入风格标记失败: {e}"),
        }
    })?;

    Ok(())
}

fn list_styles(dir: &Path) -> Vec<String> {
    let styles_dir = dir.join("styles");
    let mut styles = Vec::new();
    if let Ok(entries) = std::fs::read_dir(styles_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("md")
                && let Some(name) = path.file_stem().and_then(|n| n.to_str())
            {
                styles.push(name.to_string());
            }
        }
    }
    styles.sort();
    styles
}

fn parse_review_level_key(text: &str) -> String {
    let lower = text.to_lowercase();
    if lower.starts_with("strict") {
        "strict".into()
    } else if lower.starts_with("relaxed") {
        "relaxed".into()
    } else {
        "standard".into()
    }
}

#[tauri::command]
pub fn personality_snapshot() -> Result<PersonalitySnapshot, PersonalityError> {
    let dir = agent_dir()?;
    let style = read_file_or(&dir.join("styles").join(".current-style"), "concise")
        .trim()
        .to_string();
    let prefs_text = read_file_or(&dir.join("PREFERENCES.md"), "");
    let prefs = parse_prefs(&prefs_text);
    let review_text = read_file_or(&dir.join("REVIEW_LEVEL.md"), "");

    Ok(PersonalitySnapshot {
        style,
        styles: list_styles(&dir),
        identity: read_file_or(&dir.join("IDENTITY.md"), ""),
        prefs,
        review_level_key: parse_review_level_key(&review_text),
        review_level: review_text,
        anti_sycophancy: read_file_or(&dir.join("ANTI_SYCOPHANCY.md"), ""),
        language: read_file_or(&dir.join("LANGUAGE.md"), ""),
    })
}

#[tauri::command]
pub fn personality_save(args: PersonalitySaveArgs) -> Result<(), PersonalityError> {
    let dir = agent_dir()?;
    let prefs_text = format_prefs(&args);

    std::fs::write(dir.join("PREFERENCES.md"), &prefs_text).map_err(|e| PersonalityError {
        code: "write-failed".into(),
        message: format!("写入 PREFERENCES.md 失败: {e}"),
    })?;

    let review = match args.review_level.as_str() {
        "strict" => {
            "Strict: logic + security + performance + style.\nCite file:line. Severity: critical / warning / nit.\n"
        }
        "relaxed" => {
            "Relaxed: logic + security only. Skip performance and style.\nCite file:line for critical issues only.\n"
        }
        _ => {
            "Standard: logic + security + performance. Skip style nits.\nCite file:line. Severity: critical / warning / nit.\n"
        }
    };
    std::fs::write(dir.join("REVIEW_LEVEL.md"), review).map_err(|e| PersonalityError {
        code: "write-failed".into(),
        message: format!("写入 REVIEW_LEVEL.md 失败: {e}"),
    })?;

    compose_personality(&dir, &args.style, &prefs_text)?;
    Ok(())
}
