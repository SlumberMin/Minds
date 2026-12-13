use super::*;
use minds_intelligence_policy::PolicyResolver;
use minds_runtime::RuntimeError;
use minds_runtime::domain::{MessagePatch, RuntimeDescriptor, SessionStats, UiRequest};
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, channel};

struct Replay {
    events: Option<Receiver<RuntimeEvent>>,
    commands: Mutex<Vec<HostCommand>>,
    stats: Option<SessionStats>,
}

impl RuntimeAdapter for Replay {
    fn descriptor(&self) -> &RuntimeDescriptor {
        unreachable!()
    }
    fn submit(&self, command: HostCommand) -> Result<(), RuntimeError> {
        self.commands.lock().unwrap().push(command);
        Ok(())
    }
    fn query(&self, query: RuntimeQuery) -> Result<RuntimeQueryResult, RuntimeError> {
        assert_eq!(query, RuntimeQuery::SessionStats);
        self.stats
            .clone()
            .map(RuntimeQueryResult::Stats)
            .ok_or_else(|| RuntimeError::Unsupported("no stats".into()))
    }
    fn take_events(&mut self) -> Option<Receiver<RuntimeEvent>> {
        self.events.take()
    }
    fn shutdown(&mut self, _mode: ShutdownMode) -> Result<(), RuntimeError> {
        Ok(())
    }
}

fn stats() -> SessionStats {
    SessionStats {
        session_id: "offline".into(),
        user_messages: 1,
        assistant_messages: 1,
        tool_calls: 0,
        tool_results: 0,
        total_messages: 2,
        input_tokens: 0,
        output_tokens: 0,
        cache_read_tokens: 0,
        cache_write_tokens: 0,
        total_tokens: 0,
        reasoning_tokens: 0,
        premium_requests: 0.0,
        cost: 0.0,
        context: None,
    }
}

fn replay(text: &str, events: Vec<RuntimeEvent>) -> Result<Observed> {
    replay_with_stats(text, events, Some(stats()))
}

fn replay_with_stats(
    text: &str,
    events: Vec<RuntimeEvent>,
    stats: Option<SessionStats>,
) -> Result<Observed> {
    let (tx, rx) = channel();
    tx.send(RuntimeEvent::ModelChanged {
        provider: "synthetic".into(),
        model_id: "test-1".into(),
        model_name: "offline".into(),
        thinking_level: Some(ThinkingLevel::Low),
        thinking_levels: vec![],
    })
    .unwrap();
    tx.send(RuntimeEvent::TurnStarted {
        turn_id: "1".into(),
    })
    .unwrap();
    for event in events {
        tx.send(event).unwrap();
    }
    drop(tx);
    let mut adapter = Replay {
        events: Some(rx),
        commands: Mutex::default(),
        stats,
    };
    let result = drive(&mut adapter, text);
    assert_eq!(
        adapter.commands.into_inner().unwrap(),
        [HostCommand::Prompt {
            text: text.into(),
            images: vec![]
        }]
    );
    result
}

fn yielded(status: TurnStatus) -> RuntimeEvent {
    RuntimeEvent::TurnYielded {
        turn_id: "1".into(),
        status,
        usage: None,
    }
}

fn message(role: MessageRole, body: &str) -> RuntimeEvent {
    RuntimeEvent::MessageUpdated {
        message_id: "1".into(),
        role,
        patch: MessagePatch {
            replace_text: Some(body.into()),
            status: Some(MessageStatus::Complete),
            ..Default::default()
        },
    }
}

#[test]
fn isolates_template_and_launch_without_starting_omp_or_reading_user_config() {
    let root = tempfile::tempdir().unwrap();
    let template = write_template().unwrap();
    assert!(template.is_absolute() && !template.starts_with(root.path()));
    assert_eq!(
        std::fs::read_to_string(template).unwrap(),
        OmpAdapter::MINDS_TEMPLATE
    );
    let prefix = PolicyResolver::embedded().stable_prefix();
    let init = launch("unused".into(), root.path(), &prefix);
    assert_eq!(init.approval_mode, ApprovalMode::AlwaysAsk);
    assert_eq!(init.append_system_prompt, Some(prefix));
    assert_eq!(init.cwd.as_deref(), Some(root.path()));
    assert!(!init.replay_history);
    assert!(
        init.tool_gateway
            .unwrap()
            .0
            .registry()
            .lock()
            .unwrap()
            .is_empty()
    );
    let (flags, removed) = minds_runtime_omp::filter_user_arguments(&init.extra_args);
    assert!(removed.is_empty());
    assert!(flags.contains(&"--no-session".to_owned()) && flags.contains(&"--no-tools".to_owned()));
}

#[test]
fn only_last_assistant_text_is_scored_after_completed_turn() {
    let tasks = crate::task::load(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap();
    let task = tasks.iter().find(|t| t.id == "review-null").unwrap();
    let text = task.prepare(&PolicyResolver::embedded()).unwrap();
    let answer = r#"{"path":"src/get.ts","symbol":"g","line":3,"finding":"null-access"}"#;
    let root = task.seed().unwrap();
    for (last, expected) in [
        (answer, crate::judge::Verdict::Pass),
        ("{}", crate::judge::Verdict::InvalidAnswer),
    ] {
        let observed = replay(
            &text,
            vec![
                message(MessageRole::Assistant, answer),
                RuntimeEvent::MessageUpdated {
                    message_id: "1".into(),
                    role: MessageRole::Assistant,
                    patch: MessagePatch {
                        append_text: Some("stale".into()),
                        append_reasoning: Some(answer.into()),
                        ..Default::default()
                    },
                },
                message(MessageRole::Assistant, last),
                message(MessageRole::User, answer),
                message(MessageRole::System, answer),
                yielded(TurnStatus::Completed),
                RuntimeEvent::SessionSettled,
            ],
        )
        .unwrap();
        assert_eq!(observed.answer, last);
        assert_eq!(observed.usage, None);
        assert_eq!(
            crate::judge::score(task, root.path(), &observed.answer).unwrap(),
            expected
        );
    }
}

#[test]
fn waits_for_settlement_and_rejects_tool_activity_even_after_a_yield() {
    use minds_runtime::domain::{ToolCallEvent, ToolCallPhase};
    let body = message(MessageRole::Assistant, "proposal");
    let end = yielded(TurnStatus::Completed);
    assert!(replay("test", vec![body.clone(), end.clone()]).is_err());
    let tool = RuntimeEvent::ToolCall {
        event: ToolCallEvent {
            call_id: "1".into(),
            phase: ToolCallPhase::Started,
            tool: "unexpected".into(),
            input: None,
            output: None,
            exit_code: None,
            error: None,
        },
    };
    assert!(
        replay(
            "test",
            vec![
                body.clone(),
                end.clone(),
                tool,
                RuntimeEvent::SessionSettled
            ]
        )
        .is_err()
    );
    let mut partial = body;
    if let RuntimeEvent::MessageUpdated { patch, .. } = &mut partial {
        patch.status = Some(MessageStatus::Streaming);
    }
    assert!(replay("test", vec![partial, end, RuntimeEvent::SessionSettled]).is_err());
}

#[test]
fn rejects_hidden_tool_activity_missing_statistics_and_mismatched_turns() {
    let reply = vec![
        message(MessageRole::Assistant, "proposal"),
        yielded(TurnStatus::Completed),
        RuntimeEvent::SessionSettled,
    ];
    for bad in [
        None,
        Some(SessionStats {
            tool_calls: 1,
            ..stats()
        }),
        Some(SessionStats {
            tool_results: 1,
            ..stats()
        }),
        Some(SessionStats {
            user_messages: 0,
            ..stats()
        }),
        Some(SessionStats {
            assistant_messages: 2,
            ..stats()
        }),
    ] {
        assert!(replay_with_stats("test", reply.clone(), bad).is_err());
    }
    let mut extra = reply.clone();
    extra.insert(
        0,
        RuntimeEvent::TurnStarted {
            turn_id: "2".into(),
        },
    );
    assert!(replay("test", extra).is_err());
    let mut mismatched = reply;
    if let RuntimeEvent::TurnYielded { turn_id, .. } = &mut mismatched[1] {
        *turn_id = "2".into();
    }
    assert!(replay("test", mismatched).is_err());
}

#[test]
fn no_approval_and_no_scoring_missing_failed_or_interrupted_turns() {
    assert!(replay("test", vec![yielded(TurnStatus::Completed)]).is_err());
    let partial = message(MessageRole::Assistant, "partial");
    for status in [TurnStatus::Failed, TurnStatus::Aborted] {
        assert!(replay("test", vec![partial.clone(), yielded(status)]).is_err());
    }
    assert!(replay("test", vec![partial]).is_err());
    let ask = RuntimeEvent::UiRequested {
        request: UiRequest::Confirm {
            request_id: "1".into(),
            title: "test".into(),
            message: None,
            timeout_ms: None,
        },
    };
    assert!(
        replay(
            "test",
            vec![
                ask,
                message(MessageRole::Assistant, "ignored"),
                yielded(TurnStatus::Completed)
            ]
        )
        .is_err()
    );
}
