use super::RpcError;
use minds_runtime::domain::ThinkingLevel;
use minds_runtime_omp::OmpLaunch;

/// An empty conversation has no durable model selection yet. Only accept
/// individual selectors here, never a user-supplied list of launch flags.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ResumeModel {
    provider: String,
    model_id: String,
    thinking_level: Option<ThinkingLevel>,
}

impl ResumeModel {
    pub(super) fn validate(&self) -> Result<(), RpcError> {
        for selector in [&self.provider, &self.model_id] {
            if selector.is_empty()
                || selector.len() > 1024
                || selector.starts_with('-')
                || selector.trim() != selector
                || selector.chars().any(char::is_control)
            {
                return Err(RpcError::from("无法恢复当前模型，请重新选择。".to_owned()));
            }
        }
        Ok(())
    }

    pub(super) fn apply(&self, launch: &mut OmpLaunch) {
        launch.provider = Some(self.provider.clone());
        launch.model = Some(self.model_id.clone());
        if let Some(level) = self.thinking_level {
            let value = serde_json::to_value(level).expect("unit enum");
            launch.extra_args = vec![
                "--thinking".into(),
                value.as_str().expect("level name").into(),
            ];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconnect_accepts_only_valid_model_selectors() {
        let mut choice = ResumeModel {
            provider: "local".into(),
            model_id: "test/model".into(),
            thinking_level: Some(ThinkingLevel::Low),
        };
        assert!(choice.validate().is_ok());
        for invalid in ["", "--model", " bad", "x\ny", "a\0b"] {
            choice.model_id = invalid.into();
            assert!(choice.validate().is_err());
        }
        assert!(
            serde_json::from_str::<ResumeModel>(
                r#"{"provider":"x","modelId":"model","thinkingLevel":"unknown"}"#
            )
            .is_err()
        );
    }

    #[test]
    #[ignore = "requires an isolated OMP directory and a local reasoning model fixture"]
    fn reconnect_keeps_confirmed_thinking_level() {
        use minds_runtime::{
            RuntimeAdapter,
            domain::{RuntimeEvent, RuntimeQuery, RuntimeQueryResult},
        };
        use minds_runtime_omp::{ApprovalMode, OmpAdapter};
        let dir = std::env::temp_dir().join(format!("minds-switch-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        let mut launch = OmpLaunch {
            executable: std::env::var_os("MINDS_SMOKE_OMP")
                .expect("explicit fixture")
                .into(),
            provider: Some("offline-local".into()),
            model: Some("local-placeholder".into()),
            session_id: Some(uuid::Uuid::new_v4().to_string()),
            cwd: Some(dir.clone()),
            approval_mode: ApprovalMode::AlwaysAsk,
            extra_args: vec![],
            replay_history: false,
            switch_to: None,
            tool_gateway: None,
            append_system_prompt: None,
        };
        let mut runtime = OmpAdapter::start(launch.clone(), None).unwrap();
        let events = runtime.take_events().unwrap();
        for level in [ThinkingLevel::High, ThinkingLevel::Low] {
            assert_eq!(
                runtime
                    .query(RuntimeQuery::SetThinkingLevel(level))
                    .unwrap(),
                RuntimeQueryResult::ThinkingLevel(level)
            );
        }
        drop(runtime);
        drop(events);
        let choice = ResumeModel {
            provider: "offline-local".into(),
            model_id: "local-placeholder".into(),
            thinking_level: Some(ThinkingLevel::Low),
        };
        choice.apply(&mut launch);
        launch.approval_mode = ApprovalMode::Yolo;
        let mut resumed = OmpAdapter::start(launch, None).unwrap();
        let events = resumed.take_events().unwrap();
        loop {
            match events
                .recv_timeout(std::time::Duration::from_secs(15))
                .unwrap()
            {
                RuntimeEvent::ModelChanged {
                    thinking_level,
                    model_id,
                    ..
                } => {
                    assert_eq!(model_id, "local-placeholder");
                    assert_eq!(thinking_level, Some(ThinkingLevel::Low));
                    break;
                }
                RuntimeEvent::Stopped { .. } => panic!("runtime stopped before model confirmation"),
                _ => {}
            }
        }
        drop(resumed);
        let _ = std::fs::remove_dir(dir);
    }
}
