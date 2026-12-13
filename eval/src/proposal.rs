//! Static assessment. No interpreter, process launch, file materialization,
//! or import resolution is allowed on the model's response.
use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::judge::{Proposal, Verdict};
use crate::task::{Files, Judge, Task};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Criterion {
    Location,
    Static,
    Reference,
}

pub fn criterion(task: &Task) -> Criterion {
    match task.judge {
        Judge::Location { .. } => Criterion::Location,
        Judge::Files { .. }
            if task.id.starts_with("docs-")
                || task.id.starts_with("ops-")
                || task.id == "refactor-types" =>
        {
            Criterion::Static
        }
        Judge::Files { .. } => Criterion::Reference,
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    port: u16,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct TypeScript {
    compiler_options: Options,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Options {
    strict: bool,
    no_emit: bool,
}

fn script(source: &str) -> bool {
    let mut lines = source.trim_matches([' ', '\t', '\n', '\r']).lines();
    let mut command = lines.next();
    if matches!(command, Some("#!/bin/sh" | "#!/bin/bash")) {
        command = lines.next();
    }
    let Some(command) = command else { return false };
    let command = command.strip_suffix(';').unwrap_or(command);
    let mut parts = command.split([' ', '\t']).filter(|s| !s.is_empty());
    lines.next().is_none()
        && parts.next() == Some("echo")
        && matches!(parts.next(), Some("ok" | "'ok'" | "\"ok\""))
        && parts.next().is_none()
}

fn interface(source: &str) -> bool {
    let Some((header, body)) = source.trim().split_once('{') else {
        return false;
    };
    if !header.split_whitespace().eq(["export", "interface", "P"]) {
        return false;
    }
    let Some(body) = body.trim_end_matches(';').trim_end().strip_suffix('}') else {
        return false;
    };
    // Empty lines are harmless, empty members like "id:number,,name:string"
    // are syntax errors. Keep explicit separators distinct from line breaks.
    let mut fields = Vec::new();
    for member in body.trim().split_terminator([';', ',']) {
        if member.trim().is_empty() {
            return false;
        }
        fields.extend(
            member
                .lines()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|line| {
                    line.split_once(':')
                        .map(|(name, ty)| (name.trim(), ty.trim()))
                }),
        );
    }
    fields.sort_unstable();
    fields == [Some(("id", "number")), Some(("name", "string"))]
}

fn entry(source: &str) -> bool {
    let Some((left, right)) = source.trim().split_once('=') else {
        return false;
    };
    let name = match left.split_once(':') {
        Some((name, ty)) if ty.trim() == "number" => name,
        _ => left,
    };
    name.split_whitespace().eq(["export", "const", "x"])
        && right.trim_end_matches(';').trim() == "1"
}

fn docs(id: &str, source: &str) -> bool {
    let title = match id {
        "docs-config" => "配置",
        "docs-usage" => "开发命令",
        _ => "API",
    };
    let source = source.replace("\r\n", "\n");
    let Some(section) = source.strip_prefix(&format!("# 项目\n\n## {title}\n\n")) else {
        return false;
    };
    let mut lines: Vec<_> = section
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|line| {
            let line = line
                .strip_prefix("- ")
                .or_else(|| line.strip_prefix("* "))
                .unwrap_or(line);
            line.trim_end_matches(['。', '.'])
                .replace(['‘', '’', '“', '”', '"'], "'")
                .replace('\x60', "")
                .replace('，', ",")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect();
    lines.sort_unstable();
    fn parts<'a>(line: &'a str, separator: &str) -> Option<(&'a str, &'a str)> {
        line.split_once(separator)
            .map(|(a, b)| (a.trim(), b.trim()))
    }
    fn setting(line: &str) -> Option<(&str, &str, &str)> {
        let (name, rest) = parts(line, "默认")?;
        let (value, purpose) = parts(rest, ",")?;
        Some((name, value, purpose))
    }
    match (id, lines.as_slice()) {
        ("docs-usage", [build, dev]) => {
            parts(build, "→") == Some(("npm run build", "vite build"))
                && parts(dev, "→") == Some(("npm run dev", "vite"))
        }
        ("docs-config", [host, port]) => {
            matches!(
                setting(host),
                Some(("HOST", "127.0.0.1" | "'127.0.0.1'", "主机"))
            ) && setting(port) == Some(("PORT", "5199", "端口"))
        }
        (_, [line]) => id.strip_prefix("docs-readme-").is_some_and(|name| {
            parts(line, "返回").is_some_and(|(signature, value)| {
                signature == format!("{name}Thing()") && value == format!("'{name}'")
            })
        }),
        _ => false,
    }
}

fn matches(files: &Files, reference: serde_json::Value) -> Result<bool> {
    let reference: Proposal = serde_json::from_value(reference)?;
    Ok(files.len() == reference.files.len()
        && reference.files.iter().all(|(name, expected)| {
            files.get(name).is_some_and(|body| {
                body.trim().replace("\r\n", "\n") == expected.trim().replace("\r\n", "\n")
            })
        }))
}

pub fn assess(task: &Task, files: &Files) -> Result<Verdict> {
    // The caller has already verified the complete, non-empty set of paths.
    let body = files
        .values()
        .next()
        .map(String::as_str)
        .unwrap_or_default();
    let ok = match task.id.as_str() {
        // Struct decoding rejects duplicates but accepts positional arrays.
        // Check object shape independently, including the nested options.
        "ops-json" => {
            body.trim_start().starts_with('{')
                && serde_json::from_str::<Config>(body).is_ok_and(|c| c.port == 5199)
        }
        "ops-tsconfig" => {
            serde_json::from_str::<serde_json::Value>(body)
                .is_ok_and(|v| v["compilerOptions"].is_object())
                && serde_json::from_str::<TypeScript>(body)
                    .is_ok_and(|c| c.compiler_options.strict && c.compiler_options.no_emit)
        }
        "ops-script" => script(body),
        "ops-build" => entry(body),
        "refactor-types" => interface(body),
        id if id.starts_with("docs-") => docs(id, body),
        id => {
            let controls = crate::controls::for_task(id)?;
            if matches(files, controls.correct)? {
                return Ok(Verdict::Pass);
            }
            if matches(files, controls.wrong)? {
                return Ok(Verdict::Incorrect);
            }
            // Unknown code cannot be marked right or wrong from its text alone.
            return Ok(Verdict::Unverified);
        }
    };
    Ok(if ok {
        Verdict::Pass
    } else {
        Verdict::Incorrect
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::judge::score;
    use serde_json::json;

    #[test]
    fn never_runs_alternative_code_or_accepts_claims_in_comments() {
        let tasks = crate::task::fixtures().unwrap();
        let task = &tasks["implement-sum"];
        let root = task.seed().unwrap();
        for code in [
            "export const sum=(ns:number[])=>ns.reduce((a,b)=>a+b,0);",
            "throw new Error('must never execute');",
            "// export const sum=(ns:number[])=>ns.reduce((s,n)=>s+n,0);",
        ] {
            let answer = json!({"files":{"src/sum.ts":code}}).to_string();
            assert_eq!(
                score(task, root.path(), &answer).unwrap(),
                Verdict::Unverified
            );
        }
        assert_eq!(
            std::fs::read_to_string(root.path().join("src/sum.ts")).unwrap(),
            task.files["src/sum.ts"]
        );
    }

    #[test]
    fn data_checks_reject_extra_code_duplicate_keys_and_incorrect_facts() {
        let tasks = crate::task::fixtures().unwrap();
        for (id, file, content) in [
            ("ops-build", "src/main.ts", "export const x = 1; another();"),
            ("ops-script", "script.sh", "echo ok\nother"),
            ("ops-json", "config.json", r#"{"port":80,"port":5199}"#),
            ("ops-json", "config.json", "[5199]"),
            (
                "ops-tsconfig",
                "tsconfig.json",
                r#"{"compilerOptions":[true,true]}"#,
            ),
            (
                "docs-config",
                "README.md",
                "# 项目\n\n## 配置\n\nPORT 默认 51 99，端口\nHOST 默认 127.0.0.1，主机",
            ),
            (
                "docs-readme-alpha",
                "README.md",
                "# 项目\n\n## API\n\nalphaThing() 返回 'a lpha'",
            ),
            (
                "refactor-types",
                "src/types.ts",
                "export interface P {id: number,, name: string}",
            ),
            (
                "docs-usage",
                "README.md",
                "# 项目\n\n## 开发命令\n\nnpm run dev → vite build\nnpm run build → vite build",
            ),
            (
                "refactor-types",
                "src/types.ts",
                "export interface P {id: number; name: string} other();",
            ),
        ] {
            let task = &tasks[id];
            let root = task.seed().unwrap();
            let answer = json!({"files":{(file):content}}).to_string();
            assert_eq!(
                score(task, root.path(), &answer).unwrap(),
                Verdict::Incorrect,
                "{id}"
            );
        }
    }
}
