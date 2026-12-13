//! Fixed, typed fixtures. No command or filesystem path comes from a proposal.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, ensure};
use minds_intelligence_policy::{PolicyResolver, TaskKind};
use serde::de::{Error, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};

pub type Files = BTreeMap<String, String>;

// A duplicate key must not hide an earlier file body in the submitted JSON.
pub fn unique_files<'de, D: Deserializer<'de>>(input: D) -> Result<Files, D::Error> {
    struct Entries;
    impl<'de> Visitor<'de> for Entries {
        type Value = Files;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a map of distinct paths to file bodies")
        }
        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Files, A::Error> {
            let mut files = Files::new();
            while let Some((name, body)) = map.next_entry()? {
                if files.insert(name, body).is_some() {
                    return Err(A::Error::custom("重复文件名"));
                }
            }
            Ok(files)
        }
    }
    input.deserialize_map(Entries)
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Task {
    pub id: String,
    pub kind: TaskKind,
    pub prompt: String,
    #[serde(deserialize_with = "unique_files")]
    pub files: Files,
    pub judge: Judge,
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
#[serde(tag = "type", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Judge {
    Location { expected: Location },
    Files { paths: BTreeSet<String> },
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Location {
    pub path: String,
    pub symbol: String,
    pub line: usize,
    pub finding: String,
}

pub fn valid_id(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

// Use the same narrow path alphabet on Windows and Unix. Do not normalize
// aliases, rooted names, drive prefixes, device names or parent components.
fn valid_path(path: &str) -> bool {
    path.split('/').all(|segment| {
        let name = segment
            .split('.')
            .next()
            .unwrap_or_default()
            .to_ascii_uppercase();
        !name.is_empty()
            && !matches!(name.as_str(), "CON" | "AUX" | "NUL" | "PRN")
            && !(name.len() == 4
                && (name.starts_with("COM") || name.starts_with("LPT"))
                && name.ends_with(|c: char| c.is_ascii_digit()))
            && !segment.ends_with('.')
            && segment
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
    })
}

impl Task {
    fn validate(&self, path: &Path) -> Result<()> {
        ensure!(
            valid_id(&self.id) && path.file_stem() == Some(self.id.as_ref()),
            "题号与文件名不符"
        );
        ensure!(
            !self.prompt.trim().is_empty() && !self.prompt.trim_start().starts_with('/'),
            "题面缺失或为命令"
        );
        ensure!(
            self.id.starts_with(&format!("{}-", self.kind.as_str())),
            "分类与题号不符"
        );
        let mut seen = BTreeSet::new();
        ensure!(!self.files.is_empty(), "缺少种子");
        for name in self.files.keys() {
            ensure!(
                valid_path(name) && seen.insert(name.to_ascii_lowercase()),
                "种子路径无效或重复"
            );
        }
        let readonly = matches!(self.kind, TaskKind::Explore | TaskKind::Review);
        match &self.judge {
            Judge::Location { expected } => {
                let seed = self.files.get(&expected.path).context("标注路径不存在")?;
                ensure!(
                    readonly
                        && expected.line > 0
                        && expected.line <= seed.lines().count()
                        && !expected.symbol.is_empty()
                        && seed.contains(&expected.symbol)
                        && !expected.finding.is_empty(),
                    "只读题标注无效"
                );
            }
            Judge::Files { paths } => {
                ensure!(
                    !readonly
                        && !paths.is_empty()
                        && paths.iter().all(|p| self.files.contains_key(p)),
                    "修改范围无效"
                );
            }
        }
        Ok(())
    }

    /// Only the raw task votes on routing. The synthetic context contains
    /// neither the answer key nor external verification cases.
    pub fn prepare(&self, resolver: &PolicyResolver) -> Result<String> {
        let format = match &self.judge {
            Judge::Location { .. } => concat!(
                "只返回一个 JSON 对象，字段为 path（相对路径）、symbol（符号名）、",
                "line（从 1 开始的行号，整数）、finding（从 definition、call、",
                "literal-placeholder、hardcoded-key、null-access、unclosed-resource、none 中选一个）。",
            ).to_owned(),
            Judge::Files { paths } => format!(
                "只返回文件提案 JSON {{\"files\":{{\"相对路径\":\"完整的新文件内容\"}}}}。必须且只能包含 {}。",
                serde_json::to_string(paths)?
            ),
        };
        let context = format!(
            "隔离评测，无工具，不实际执行或改写文件，不要声称已经运行检查。{format}不要使用代码围栏。\n种子文件 JSON\n{}",
            serde_json::to_string(&self.files)?
        );
        let message = resolver.prepare(&self.prompt, "", &context, None);
        ensure!(
            message.contains(&context) && message.ends_with(&self.prompt),
            "种子或题面未完整装配"
        );
        Ok(message)
    }

    pub fn seed(&self) -> Result<tempfile::TempDir> {
        let root = tempfile::Builder::new().prefix("minds eval ").tempdir()?;
        for (name, body) in &self.files {
            let path = root.path().join(name);
            fs::create_dir_all(path.parent().context("缺少种子父目录")?)?;
            fs::write(path, body)?;
        }
        Ok(root)
    }
}

pub fn fixtures() -> Result<BTreeMap<String, Task>> {
    let built: Vec<Task> =
        serde_json::from_str(include_str!(concat!(env!("OUT_DIR"), "/tasks.json")))?;
    let mut tasks = BTreeMap::new();
    for task in built {
        let id = task.id.clone();
        task.validate(&Path::new("tasks").join(format!("{id}.json")))?;
        ensure!(tasks.insert(id, task).is_none(), "内置题号重复");
    }
    Ok(tasks)
}

pub fn load(root: &Path) -> Result<Vec<Task>> {
    let mut built = fixtures()?;
    let mut tasks = Vec::new();
    for entry in fs::read_dir(root.join("tasks"))? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().is_none_or(|s| s != "json") {
            continue;
        }
        ensure!(entry.file_type()?.is_file(), "题目必须为普通文件");
        let task: Task = serde_json::from_slice(&fs::read(&path)?)
            .with_context(|| path.display().to_string())?;
        task.validate(&path)
            .with_context(|| path.display().to_string())?;
        let trusted = built.remove(&task.id).context("题号未内置或重复")?;
        ensure!(
            task == trusted,
            "{} 与编译时的题目不同，请重新核对题库",
            task.id
        );
        tasks.push(trusted);
    }
    tasks.sort_by(|a, b| a.id.cmp(&b.id));
    ensure!(!tasks.is_empty(), "没有可用的评测题");
    Ok(tasks)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_cross_platform_path_aliases() {
        for bad in [
            "../a",
            "/tmp/a",
            "a//b",
            "a/./b",
            "a/",
            "C:/x",
            r"src\..\x",
            "AUX.ts",
            "com1.ts",
            "x:y",
            "a/NUL",
        ] {
            assert!(!valid_path(bad), "{bad}");
        }
        assert!(valid_path("src/components/main.ts"));
    }
}
