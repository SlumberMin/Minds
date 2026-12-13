//! No desktop project, app gateway, memory, tools or unattended approvals.
//! One fresh adapter and one final domain answer per isolated policy task.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail, ensure};
use minds_runtime::domain::{
    HostCommand, MessageRole, MessageStatus, NoticeLevel, RuntimeEvent, RuntimeQuery,
    RuntimeQueryResult, ThinkingLevel, TurnStatus, UsageReport,
};
use minds_runtime::{RuntimeAdapter, ShutdownMode, StuckDetector};
use minds_runtime_omp::{ApprovalMode, OmpAdapter, OmpLaunch};
use minds_tool_system::{
    NativeExecutor, PolicyMode, SharedGateway, ToolGateway, ToolPermissionManager, ToolRegistry,
};
use serde::{Deserialize, Serialize};

pub const TIMEOUT: Duration = Duration::from_secs(300);
pub const APPROVAL: ApprovalMode = ApprovalMode::AlwaysAsk;
pub const FLAGS: &[&str] = &[
    "--no-session",
    "--no-tools",
    "--no-extensions",
    "--no-skills",
    "--no-rules",
    "--no-context-files",
    "--no-lsp",
    "--no-prewalk",
    "--no-judge",
    "--no-spotlight",
    "--no-pty",
];

pub struct Live {
    executable: PathBuf,
    pub version: String,
    template: tempfile::TempPath,
}

impl Live {
    pub fn discover() -> Result<Self> {
        let runtime = minds_runtime::locate().context("找不到可用的 OMP")?;
        Ok(Self {
            executable: std::path::absolute(runtime.path)?,
            version: runtime.version.context("OMP 版本未知")?.raw,
            template: write_template()?,
        })
    }

    pub fn run(&self, cwd: &Path, prefix: &str, text: &str) -> Result<Observed> {
        let launch = launch(self.executable.clone(), cwd, prefix);
        let (kept, removed) = minds_runtime_omp::filter_user_arguments(&launch.extra_args);
        ensure!(removed.is_empty() && kept == FLAGS, "隔离参数未能完整传递");
        let mut adapter = OmpAdapter::start_with_template(
            launch,
            Some(self.version.clone()),
            Some(self.template.to_path_buf()),
        )
        .map_err(|error| anyhow::anyhow!("{error}"))?;
        let result = drive(&mut adapter, text);
        adapter.shutdown(ShutdownMode::Force)?;
        result
    }
}

fn write_template() -> Result<tempfile::TempPath> {
    let dir = std::path::absolute(std::env::temp_dir())?;
    let path = tempfile::Builder::new()
        .prefix("minds-eval-")
        .suffix(".md")
        .tempfile_in(dir)?
        .into_temp_path();
    std::fs::write(&path, OmpAdapter::MINDS_TEMPLATE)?;
    Ok(path)
}

fn launch(executable: PathBuf, cwd: &Path, prefix: &str) -> OmpLaunch {
    // None would register the adapter's standalone native tools.
    let empty = ToolGateway::new(
        ToolRegistry::new(),
        Arc::new(NativeExecutor::new()),
        ToolPermissionManager::new(PolicyMode::ReadOnly),
    );
    OmpLaunch {
        executable,
        approval_mode: APPROVAL,
        cwd: Some(cwd.to_owned()),
        provider: None,
        model: None,
        session_id: None,
        extra_args: FLAGS.iter().map(|s| s.to_string()).collect(),
        replay_history: false,
        switch_to: None,
        tool_gateway: Some(SharedGateway(Arc::new(empty))),
        append_system_prompt: Some(prefix.to_owned()),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Model {
    pub provider: String,
    pub id: String,
    pub name: String,
    #[serde(deserialize_with = "Option::deserialize")]
    pub thinking: Option<ThinkingLevel>,
    pub thinking_levels: Vec<ThinkingLevel>,
}

pub struct Observed {
    pub model: Model,
    pub answer: String,
    pub usage: Option<UsageReport>,
    pub session: Counts,
    pub stalls: usize,
}

/// A completed turn alone does not establish that tools were absent. Check
/// the session counters too, without persisting any session identifier.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Counts {
    pub user_messages: i64,
    pub assistant_messages: i64,
    pub tool_calls: i64,
    pub tool_results: i64,
}

impl Counts {
    pub fn check(&self) -> Result<()> {
        ensure!(
            self.user_messages == 1
                && self.assistant_messages == 1
                && self.tool_calls == 0
                && self.tool_results == 0,
            "会话统计与单问单答、零工具模式不符"
        );
        Ok(())
    }
}

fn drive(adapter: &mut dyn RuntimeAdapter, text: &str) -> Result<Observed> {
    let events = adapter.take_events().context("运行时缺少事件流")?;
    let deadline = Instant::now() + TIMEOUT;
    let mut model = None;
    let mut started = None;
    let mut current = None;
    let mut answer = String::new();
    let mut complete = false;
    let mut completed_turn = None;
    let mut detector = StuckDetector::default();
    let mut stalls = 0;
    loop {
        let remaining = deadline
            .checked_duration_since(Instant::now())
            .context("运行超时")?;
        let event = events
            .recv_timeout(remaining)
            .context("运行超时或事件流中断")?;
        stalls += usize::from(detector.observe(&event).is_some());
        match event {
            RuntimeEvent::ModelChanged {
                provider,
                model_id,
                model_name,
                thinking_level,
                thinking_levels,
            } => {
                ensure!(
                    !provider.trim().is_empty() && !model_id.trim().is_empty(),
                    "模型标识缺失"
                );
                let actual = Model {
                    provider,
                    id: model_id,
                    name: model_name,
                    thinking: thinking_level,
                    thinking_levels,
                };
                if let Some(previous) = &model {
                    ensure!(previous == &actual, "回合中模型参数发生变化");
                } else {
                    model = Some(actual);
                    adapter.submit(HostCommand::Prompt {
                        text: text.to_owned(),
                        images: vec![],
                    })?;
                }
            }
            RuntimeEvent::TurnStarted { turn_id } => {
                ensure!(model.is_some() && started.is_none(), "未提交或启动额外回合");
                started = Some(turn_id);
            }
            RuntimeEvent::MessageUpdated {
                message_id,
                role: MessageRole::Assistant,
                patch,
            } => {
                ensure!(started.is_some(), "回合开始前出现助手消息");
                ensure!(completed_turn.is_none(), "回合结束后又收到助手消息");
                ensure!(patch.status != Some(MessageStatus::Error), "助手消息失败");
                complete = patch.status == Some(MessageStatus::Complete);
                if current.as_ref() != Some(&message_id) {
                    current = Some(message_id);
                    answer.clear();
                }
                if let Some(body) = patch.replace_text {
                    answer = body;
                } else if let Some(delta) = patch.append_text {
                    answer.push_str(&delta);
                }
                ensure!(answer.len() <= 1024 * 1024, "助手消息过长");
            }
            RuntimeEvent::TurnYielded {
                turn_id,
                status,
                usage,
            } => {
                ensure!(started.as_ref() == Some(&turn_id), "回合标识不一致");
                ensure!(status == TurnStatus::Completed, "回合未完成（{status:?}）");
                ensure!(
                    current.is_some() && complete,
                    "没有完整助手消息，不能计入实跑"
                );
                ensure!(completed_turn.is_none(), "隔离任务收到重复回合");
                completed_turn = Some(usage);
            }
            // A turn may finish before the session is quiet. Keep rejecting
            // background tool/UI events until the adapter reports settlement.
            RuntimeEvent::SessionSettled if completed_turn.is_some() => {
                let RuntimeQueryResult::Stats(stats) = adapter
                    .query(RuntimeQuery::SessionStats)
                    .context("无法确认会话工具与消息统计")?
                else {
                    bail!("缺少会话统计");
                };
                ensure!(Instant::now() <= deadline, "获取会话统计超时");
                let session = Counts {
                    user_messages: stats.user_messages,
                    assistant_messages: stats.assistant_messages,
                    tool_calls: stats.tool_calls,
                    tool_results: stats.tool_results,
                };
                session.check()?;
                return Ok(Observed {
                    model: model.context("缺少实际模型")?,
                    answer,
                    usage: completed_turn.flatten(),
                    session,
                    stalls,
                });
            }
            RuntimeEvent::Notice { notice } if notice.level != NoticeLevel::Info => {
                bail!(
                    "隔离运行时警告或错误（{}）",
                    notice.code.as_deref().unwrap_or("unknown")
                );
            }
            RuntimeEvent::UiRequested { .. }
            | RuntimeEvent::ToolCall { .. }
            | RuntimeEvent::Subagent { .. } => {
                bail!("隔离模式遇到交互、工具或子代理请求，已中止且未授权")
            }
            RuntimeEvent::Stopped { .. } => bail!("运行时提前停止"),
            _ => {}
        }
    }
}

#[cfg(test)]
#[path = "live_tests.rs"]
mod tests;
