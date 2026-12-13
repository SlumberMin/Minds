use std::path::PathBuf;

pub(super) struct TempDir(pub(super) PathBuf);

impl TempDir {
    pub(super) fn new() -> Self {
        let path = std::env::temp_dir().join(format!("minds-tools-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn bridge_fixture_matches_serialized_tool_dtos() {
    use super::{RecipeSummary, ToolExecutionRecord, ToolPermissionRecord};
    use minds_tool_system::{
        AuditEntry, AuditStatus, ExecutionPolicy, ExecutorRef, Platform, RecipeResult,
        RuleDecision, ScriptRuntime, ToolAnnotations, ToolCategory, ToolManifest, ToolResult,
        recipe::{StepResult, StepStatus},
    };
    use serde_json::{Value, json};

    let fixture: Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../src/features/tools/api/tools-fixture.json"
    )))
    .unwrap();
    let manifest = ToolManifest {
        id: "count".into(),
        name: "Count".into(),
        description: "fixture".into(),
        version: "1".into(),
        category: ToolCategory::Developer,
        pack_id: None,
        input_schema: json!({"type":"object"}),
        output_schema: None,
        executor: ExecutorRef::Script {
            runtime: ScriptRuntime::NodeJs,
            entry: "count.js".into(),
        },
        platform: vec![Platform::Windows, Platform::MacOS, Platform::Linux],
        dependencies: vec![],
        annotations: ToolAnnotations {
            read_only_hint: true,
            ..Default::default()
        },
        execution: ExecutionPolicy::default(),
    };
    let execution = ToolExecutionRecord::from(AuditEntry {
        id: i64::MAX,
        timestamp: "2026-12-13T00:00:00Z".parse().unwrap(),
        session_id: "B".into(),
        tool_id: "count".into(),
        args_hash: "sha256".into(),
        status: AuditStatus::TimedOut,
        duration_ms: 50,
        error_code: None,
    });
    let permission = ToolPermissionRecord {
        tool_id: "count".into(),
        decision: RuleDecision::Ask,
        reason: None,
    };
    let failure = ToolResult::error("permission_denied", "denied", 0);
    let summary = RecipeSummary {
        id: "actual-id".into(),
        name: "example".into(),
        description: "test".into(),
        version: "1".into(),
        step_count: 3,
    };
    let recipe = RecipeResult {
        step_results: vec![
            StepResult {
                step_id: "first".into(),
                status: StepStatus::Success,
                output: Some(ToolResult::text("done", 1)),
            },
            StepResult {
                step_id: "second".into(),
                status: StepStatus::Skipped,
                output: None,
            },
            StepResult {
                step_id: "last".into(),
                status: StepStatus::Error("failed".into()),
                output: None,
            },
        ],
    };
    assert_eq!(
        fixture,
        json!({
            "manifest":manifest,"execution":execution,"permission":permission,
            "failure":failure,"summary":summary,"recipe":recipe
        })
    );
}
