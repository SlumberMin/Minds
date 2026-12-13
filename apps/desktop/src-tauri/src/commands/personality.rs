//! Minds preferences are structured app data. The rendered instructions
//! replace the default personality only for sessions started by Minds.
use serde::{Deserialize, Serialize};
use std::{path::Path, sync::Mutex};
use tauri::Manager;

static SAVE: Mutex<()> = Mutex::new(());
const STYLES: [&str; 5] = ["concise", "friendly", "minimal", "thorough", "reviewer"];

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

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonalitySaveArgs {
    pub style: String,
    pub no_emojis: bool,
    pub explain_why: bool,
    pub proactive: bool,
    pub comment_lang: String,
    pub review_level: String,
}

impl Default for PersonalitySaveArgs {
    fn default() -> Self {
        Self {
            style: "concise".into(),
            no_emojis: true,
            explain_why: true,
            proactive: false,
            comment_lang: "follow".into(),
            review_level: "standard".into(),
        }
    }
}

impl PersonalitySaveArgs {
    fn validate(&self) -> Result<(), PersonalityError> {
        if STYLES.contains(&self.style.as_str())
            && matches!(self.comment_lang.as_str(), "english" | "chinese" | "follow")
            && matches!(
                self.review_level.as_str(),
                "relaxed" | "standard" | "strict"
            )
        {
            Ok(())
        } else {
            Err(PersonalityError {
                code: "invalid-preference".into(),
                message: "未知的风格、注释语言或审查级别。".into(),
            })
        }
    }
    fn review(&self) -> &'static str {
        match self.review_level.as_str() {
            "strict" => "审查兼顾正确性、风险、性能与风格。",
            "relaxed" => "审查聚焦正确性和重要风险。",
            _ => "审查关注正确性、风险和性能。",
        }
    }

    pub(crate) fn render(&self) -> String {
        let mut rules = vec![match self.style.as_str() {
            "friendly" => "语气自然温和，避免套话。",
            "minimal" => "尽量用最少文字给出结论。",
            "thorough" => "交代关键取舍和适用条件。",
            "reviewer" => "采用审查视角，先报告问题，不主动改代码。",
            _ => "简洁直答。",
        }];
        if self.no_emojis {
            rules.push("不用表情。");
        }
        if self.explain_why {
            rules.push("简述关键决定的理由。");
        }
        if self.proactive {
            rules.push("必要时另提一条建议，不擅自扩大修改。");
        }
        rules.push(match self.comment_lang.as_str() {
            "chinese" => "代码注释用中文。",
            "english" => "代码注释用英文。",
            _ => "注释跟随对话语言。",
        });
        rules.push(self.review());
        rules.concat()
    }
}

fn failure(e: impl std::fmt::Display) -> PersonalityError {
    PersonalityError {
        code: "preference-io".into(),
        message: format!("无法读写 Minds 人格偏好：{e}"),
    }
}

pub(crate) fn load(dir: &Path) -> Result<PersonalitySaveArgs, PersonalityError> {
    let bytes = match std::fs::read(dir.join("personality.json")) {
        Ok(v) => v,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(PersonalitySaveArgs::default());
        }
        Err(e) => return Err(failure(e)),
    };
    let prefs: PersonalitySaveArgs = serde_json::from_slice(&bytes).map_err(failure)?;
    prefs.validate()?;
    Ok(prefs)
}

fn save(dir: &Path, args: &PersonalitySaveArgs) -> Result<(), PersonalityError> {
    args.validate()?;
    let _guard = SAVE.lock().map_err(failure)?;
    std::fs::create_dir_all(dir).map_err(failure)?;
    let file = dir.join("personality.json");
    let mut record: serde_json::Map<String, serde_json::Value> = match std::fs::read(&file) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(failure)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => serde_json::Map::new(),
        Err(e) => return Err(failure(e)),
    };
    if let serde_json::Value::Object(fields) = serde_json::to_value(args).map_err(failure)? {
        record.extend(fields);
    }
    let tmp = file.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(&record).map_err(failure)?).map_err(failure)?;
    std::fs::rename(&tmp, file).map_err(failure)
}

#[tauri::command]
pub fn personality_snapshot(
    app: tauri::AppHandle,
) -> Result<PersonalitySnapshot, PersonalityError> {
    let args = load(&app.path().app_data_dir().map_err(failure)?)?;
    Ok(PersonalitySnapshot {
        review_level: args.review().into(),
        style: args.style,
        styles: STYLES.map(str::to_owned).into(),
        identity: "Minds".into(),
        prefs: PersonalityPrefs {
            no_emojis: args.no_emojis,
            explain_why: args.explain_why,
            proactive: args.proactive,
            comment_lang: args.comment_lang,
        },
        review_level_key: args.review_level,
        anti_sycophancy: String::new(),
        language: String::new(),
    })
}

#[tauri::command]
pub fn personality_save(
    app: tauri::AppHandle,
    args: PersonalitySaveArgs,
) -> Result<(), PersonalityError> {
    save(&app.path().app_data_dir().map_err(failure)?, &args)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_preferences_round_trip_without_touching_omp_or_losing_unknown_fields() {
        let path = std::env::temp_dir().join(format!("minds-prefs-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&path).unwrap();
        let legacy = path.join("PERSONALITY.md");
        std::fs::write(&legacy, "custom").unwrap();
        let file = path.join("personality.json");
        std::fs::write(&file, r#"{"future":9}"#).unwrap();
        for flags in 0..8 {
            for lang in ["chinese", "english", "follow"] {
                let args = PersonalitySaveArgs {
                    no_emojis: flags & 1 == 1,
                    explain_why: flags & 2 == 2,
                    proactive: flags & 4 == 4,
                    comment_lang: lang.into(),
                    ..Default::default()
                };
                save(&path, &args).unwrap();
                assert_eq!(load(&path).unwrap(), args);
            }
        }
        assert_eq!(std::fs::read_to_string(&legacy).unwrap(), "custom");
        let json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(json["future"], 9);
        let before = std::fs::read(&file).unwrap();
        assert!(
            save(
                &path,
                &PersonalitySaveArgs {
                    style: "missing".into(),
                    ..Default::default()
                }
            )
            .is_err()
        );
        assert_eq!(std::fs::read(&file).unwrap(), before);
        std::fs::remove_dir_all(path).unwrap();
    }
}
