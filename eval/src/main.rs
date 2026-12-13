//! Default: offline judge and policy controls. Only --live may launch a runtime.

mod behavior;
mod controls;
mod experiment;
mod judge;
mod live;
mod metrics;
mod proposal;
mod report;
mod task;

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use minds_intelligence_policy::PolicyResolver;

use crate::report::Run;

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [mode, prompt] if mode == "--classify" || mode == "--policy" => {
            let policy = PolicyResolver::embedded();
            let kind = policy.resolve(prompt, None).contract.kind;
            if mode == "--classify" {
                println!("{}", kind.as_str());
            } else {
                println!(
                    "{}",
                    serde_json::json!({
                        "kind": kind,
                        "prefix": policy.stable_prefix(),
                        "prepared": policy.prepare(prompt, "", "", None),
                    })
                );
            }
            Ok(())
        }
        [mode, a, b] if mode == "--compare" => {
            let read = |path: &str| -> Result<Run> {
                serde_json::from_slice(&std::fs::read(path).with_context(|| path.to_owned())?)
                    .with_context(|| format!("{path} 缺少有效实跑元数据，旧数组与离线自检不可比较"))
            };
            experiment::print(&read(a)?, &read(b)?)
        }
        _ => run(Path::new("eval"), args),
    }
}

fn run(root: &Path, args: Vec<String>) -> Result<()> {
    let mut live = false;
    let mut limit = None;
    let mut repeat = 1;
    let mut filter = Vec::new();
    let mut output = None;
    let mut args = args.into_iter().peekable();
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--live" => live = true,
            "--tasks" => {
                let before = filter.len();
                while args.peek().is_some_and(|arg| !arg.starts_with("--")) {
                    filter.push(args.next().unwrap());
                }
                ensure!(filter.len() > before, "--tasks 缺少题号");
            }
            "--limit" => {
                let count: usize = args.next().context("--limit 缺少数值")?.parse()?;
                ensure!(count > 0, "--limit 必须为正整数");
                limit = Some(count);
            }
            "--repeat" => {
                repeat = args.next().context("--repeat 缺少数值")?.parse()?;
                ensure!(repeat > 0, "--repeat 必须为正整数");
            }
            "--output" => output = Some(PathBuf::from(args.next().context("--output 缺少路径")?)),
            _ => bail!("无效命令或参数 {flag}"),
        }
    }
    ensure!(
        live || (output.is_none() && repeat == 1),
        "--output 和多遍评测仅适用于 --live"
    );
    let mut tasks = task::load(root)?;
    for id in &filter {
        ensure!(tasks.iter().any(|t| &t.id == id), "未知题号 {id}");
    }
    tasks.retain(|task| filter.is_empty() || filter.contains(&task.id));
    if let Some(limit) = limit {
        tasks.truncate(limit);
    }
    let policy = PolicyResolver::embedded();
    controls::check(&tasks, &policy)?;
    let mut disagreements = 0;
    for task in &tasks {
        let routed = policy.resolve(&task.prompt, None).contract.kind;
        if routed != task.kind {
            println!("  {} 标注 {:?}，生产分类 {routed:?}", task.id, task.kind);
            disagreements += 1;
        }
    }
    println!("生产策略分类与标签分歧 {disagreements}/{}", tasks.len());
    if !live {
        behavior::check(tasks.iter().map(|t| t.id.as_str()))?;
        println!(
            "离线自检完成，{} 题已核对空白、正确、错误和越界对照，并验证内置种子及参考解。未调用模型，未生成模型成绩。",
            tasks.len()
        );
        return Ok(());
    }

    let path = output.unwrap_or_else(|| root.join("results.json"));
    ensure!(
        !path.try_exists()?,
        "{} 已存在，请用 --output 指定新文件",
        path.display()
    );
    let directory = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut file = tempfile::NamedTempFile::new_in(directory)?;
    println!(
        "--live 隔离策略评测，{} 题 × {repeat} 次。无宿主项目、宿主网关或工具，静态判定，不执行文件提案。",
        tasks.len()
    );
    let report = report::run_live(&tasks, repeat, &policy)?;
    serde_json::to_writer_pretty(file.as_file_mut(), &report)?;
    file.persist_noclobber(&path)?;
    metrics::print(&report.results);
    println!("实跑记录已保存到 {}", path.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_controls_leave_no_results_and_do_not_replace_an_existing_report() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("tasks");
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(
            dir.join("review-null.json"),
            include_str!("../tasks/review-null.json"),
        )
        .unwrap();
        let output = root.path().join("results.json");
        run(root.path(), vec![]).unwrap();
        assert!(!output.exists());
        std::fs::write(&output, "saved").unwrap();
        run(root.path(), vec![]).unwrap();
        assert_eq!(std::fs::read_to_string(output).unwrap(), "saved");
        assert!(run(root.path(), vec!["--tasks".into(), "missing".into()]).is_err());
        let path = dir.join("review-null.json");
        let seed = std::fs::read_to_string(&path).unwrap();
        let mut changed: serde_json::Value = serde_json::from_str(&seed).unwrap();
        changed["files"]["src/get.ts"] = "replacement".into();
        std::fs::write(&path, changed.to_string()).unwrap();
        assert!(task::load(root.path()).is_err());
        std::fs::write(&path, seed).unwrap();
        std::fs::write(dir.join("broken.json"), "{").unwrap();
        assert!(run(root.path(), vec![]).is_err());
    }

    #[test]
    fn production_policy_keeps_readonly_intent_and_passthrough_commands() {
        let policy = PolicyResolver::embedded();
        for (raw, expected) in [
            ("审查这次失败的构建，不要修改代码", "review"),
            ("帮我查一下今天最新的相关技术动态", "explore"),
            ("你好", "general"),
        ] {
            let text = policy.prepare(raw, "失败时可重试", "配置", None);
            assert_eq!(policy.resolve(raw, None).contract.kind.as_str(), expected);
            assert_eq!(text.matches(raw).count(), 1);
            assert!(!text.contains("FileChanged"));
        }
        assert_eq!(policy.prepare("/compact", "失败", "配置", None), "/compact");
    }
}
