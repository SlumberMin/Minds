//! Turning a failed start into something a user can act on.
//!
//! OMP reports most startup problems on **stderr** and then exits 0, so a host
//! that only reads stdout sees "the runtime stopped" with no reason. The first
//! thing this module does is classify what stderr said; the mapping below was
//! written against the messages OMP 19.4.6 actually prints (captured with
//! providers removed).
//!
//! Every variant carries an `action`, because "something went wrong" is not a
//! usable message: the user needs to know whether to install, configure, sign in
//! or retry.

/// A startup failure the host can explain and act on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupProblem {
    /// No model provider is configured.
    MissingProvider { detail: String },
    /// The installed runtime is older or newer than `runtime.lock` allows.
    VersionMismatch {
        found: String,
        expected: String,
        detail: String,
    },
    /// The executable could not be run at all.
    NotExecutable { path: String, detail: String },
    /// Credentials exist but were rejected.
    AuthRejected { detail: String },
    /// The runtime refused one of the arguments the host passed.
    RejectedArguments { detail: String },
    /// Something we have no specific guidance for.
    Unknown { detail: String },
}

impl StartupProblem {
    /// A one-line cause for the UI.
    pub fn summary(&self) -> String {
        match self {
            Self::MissingProvider { .. } => "还没有配置模型 Provider".to_string(),
            Self::VersionMismatch {
                found, expected, ..
            } if found != "unknown" => {
                format!("OMP 版本 {found} 与锁定范围 {expected} 不匹配")
            }
            Self::VersionMismatch { .. } => "OMP 版本可能不匹配".to_string(),
            Self::NotExecutable { path, .. } => format!("无法运行 {path}"),
            Self::AuthRejected { .. } => "模型凭证被拒绝".to_string(),
            Self::RejectedArguments { .. } => "Runtime 拒绝了启动参数".to_string(),
            Self::Unknown { .. } => "Runtime 启动失败".to_string(),
        }
    }

    /// What the user should do next. Always concrete; never "check the logs".
    pub fn action(&self) -> String {
        match self {
            Self::MissingProvider { .. } => {
                "运行 `omp setup` 完成登录，或在 ~/.omp/agent/models.yml 里配置一个 Provider。"
                    .to_string()
            }
            Self::VersionMismatch { expected, .. } if !expected.is_empty() => {
                format!(
                    "安装锁定范围内的版本（`bun install -g @oh-my-pi/pi-coding-agent@{expected}`）。"
                )
            }
            Self::VersionMismatch { .. } => "升级或重装 OMP 后重试。".to_string(),
            Self::NotExecutable { .. } => {
                "确认运行时已安装，或用环境变量 MINDS_OMP_BIN 指定可执行文件路径。".to_string()
            }
            Self::AuthRejected { .. } => {
                "检查 Provider 的 API key 是否有效，或重新运行 `omp setup` 登录。".to_string()
            }
            Self::RejectedArguments { .. } => {
                "这是 Minds 传参的问题，不是配置问题；请把下面的原文发给我们。".to_string()
            }
            Self::Unknown { .. } => "重试一次；若仍然失败，请把下面的原文发给我们。".to_string(),
        }
    }

    /// The raw text, kept so a bug report has something to work with.
    pub fn detail(&self) -> &str {
        match self {
            Self::MissingProvider { detail }
            | Self::NotExecutable { detail, .. }
            | Self::AuthRejected { detail }
            | Self::RejectedArguments { detail }
            | Self::Unknown { detail } => detail,
            Self::VersionMismatch { detail, .. } => detail,
        }
    }

    /// Combined message for a single-line notice.
    pub fn notice(&self) -> String {
        format!("{}。{}", self.summary(), self.action())
    }
}

/// Classify what the runtime said on stderr (and, failing that, stdout).
///
/// Matching is on distinctive substrings, not the whole message, so a
/// reworded-but-equivalent message still lands in the right bucket. When
/// nothing matches, the raw text is preserved in `Unknown` rather than dropped.
pub fn classify_startup_failure(stderr: &str, stdout: &str) -> StartupProblem {
    let haystack = if stderr.trim().is_empty() {
        stdout
    } else {
        stderr
    };
    let detail = haystack.trim().to_string();

    // Exact wording observed from OMP 19.4.6 with no provider configured.
    if haystack.contains("No default model selected")
        || haystack.contains("Set an API key environment variable")
        || haystack.contains("create") && haystack.contains("models.yml")
    {
        return StartupProblem::MissingProvider { detail };
    }
    if haystack.contains("401")
        || haystack.contains("403")
        || haystack.contains("Unauthorized")
        || haystack.contains("invalid_api_key")
        || haystack.contains("authentication")
    {
        return StartupProblem::AuthRejected { detail };
    }
    if haystack.contains("unknown flag") || haystack.contains("Run `omp --help`") {
        // A flag this adapter passes is not supported: that is a version problem,
        // not a user problem, so it is reported as a mismatch.
        return StartupProblem::VersionMismatch {
            found: "unknown".to_string(),
            expected: String::new(),
            detail,
        };
    }
    // Verbatim from OMP 19.4.6:
    // `Error: Session id "demo-session" is not a lowercase UUID.`
    if haystack.contains("is not a lowercase UUID")
        || haystack.contains("invalid session id")
        || haystack.contains("Invalid session id")
    {
        return StartupProblem::RejectedArguments { detail };
    }

    StartupProblem::Unknown { detail }
}

/// Classify a failure to even spawn the process.
pub fn classify_spawn_failure(path: &str, message: &str) -> StartupProblem {
    StartupProblem::NotExecutable {
        path: path.to_string(),
        detail: message.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Captured verbatim from OMP 19.4.6 with `models.yml` removed.
    const NO_PROVIDER: &str = "No default model selected. Use /login, set an API key environment variable, or select a local model with /model or --model.\n\nSet an API key environment variable:\n  ANTHROPIC_API_KEY, OPENAI_API_KEY, GEMINI_API_KEY, etc.\n\nOr create C:\\Users\\x\\.omp\\agent\\models.yml";

    #[test]
    fn recognises_the_real_missing_provider_message() {
        let problem = classify_startup_failure(NO_PROVIDER, "");
        assert!(matches!(problem, StartupProblem::MissingProvider { .. }));
        assert!(problem.action().contains("omp setup"));
        assert!(problem.notice().contains("模型 Provider"));
    }

    #[test]
    fn recognises_the_models_yml_hint_alone() {
        let problem = classify_startup_failure("Or create /home/u/.omp/agent/models.yml", "");
        assert!(matches!(problem, StartupProblem::MissingProvider { .. }));
    }

    #[test]
    fn recognises_rejected_credentials() {
        for text in [
            "error: 401 Unauthorized",
            "invalid_api_key provided",
            "authentication failed",
        ] {
            assert!(
                matches!(
                    classify_startup_failure(text, ""),
                    StartupProblem::AuthRejected { .. }
                ),
                "{text} should be an auth problem"
            );
        }
    }

    #[test]
    fn an_unknown_flag_is_reported_as_a_version_mismatch() {
        // A flag the adapter passes but this runtime lacks means the pair is
        // wrong. The raw stderr stays available via detail() instead of being
        // stuffed into the expected-version slot (and an install command).
        let problem = classify_startup_failure("Error: unknown flag: --no-ui-context", "");
        assert!(matches!(problem, StartupProblem::VersionMismatch { .. }));
        assert!(
            problem.detail().contains("unknown flag"),
            "{}",
            problem.detail()
        );
        assert!(problem.action().contains("升级或重装"));
        assert!(!problem.action().contains("unknown flag"));
    }

    #[test]
    fn falls_back_to_stdout_when_stderr_is_empty() {
        let problem = classify_startup_failure("", NO_PROVIDER);
        assert!(matches!(problem, StartupProblem::MissingProvider { .. }));
    }

    #[test]
    fn unknown_failures_keep_the_raw_text() {
        let problem = classify_startup_failure("something entirely new", "");
        assert_eq!(problem.detail(), "something entirely new");
        assert!(problem.action().contains("重试"));
    }

    #[test]
    fn a_spawn_failure_names_the_path() {
        let problem = classify_spawn_failure("/usr/bin/omp", "permission denied");
        assert_eq!(problem.summary(), "无法运行 /usr/bin/omp");
        assert!(problem.action().contains("MINDS_OMP_BIN"));
    }

    #[test]
    fn an_empty_stderr_and_stdout_is_still_classified() {
        let problem = classify_startup_failure("", "");
        assert!(matches!(problem, StartupProblem::Unknown { .. }));
    }

    /// Captured verbatim: OMP validates `--session-id` before opening the RPC
    /// channel and exits 0, which used to look like a bare crash.
    #[test]
    fn a_non_uuid_session_id_is_a_rejected_argument() {
        let text = "Error: Session id \"demo-session\" is not a lowercase UUID.\n--session-id opens the session carrying a lowercase UUID, or starts one under it; `--fork` and `--no-session` only start one.";
        let problem = classify_startup_failure(text, "");
        assert!(matches!(problem, StartupProblem::RejectedArguments { .. }));
        assert!(problem.notice().contains("UUID") || problem.detail().contains("UUID"));
    }
}
