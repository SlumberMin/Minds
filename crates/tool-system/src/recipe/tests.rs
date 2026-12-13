use super::*;
use crate::{
    ApprovalAnswer, ApprovalAsk, NativeExecutor, PolicyMode, ToolApprover, ToolPermissionManager,
    ToolResult,
};
use std::sync::Mutex;
use std::time::Duration;

#[test]
fn recipe_context_resolves_step_references() {
    let mut ctx = RecipeContext::new(HashMap::new());
    ctx.step_outputs
        .insert("step1".into(), json!({"value": "hello"}));

    let value = json!({"message": "$step1.output"});
    let resolved = ctx.resolve_value(&value);

    assert!(resolved["message"].as_str().unwrap().contains("hello"));
}

#[test]
fn recipe_context_resolves_input_references() {
    let mut inputs = HashMap::new();
    inputs.insert("name".into(), json!("world"));
    let ctx = RecipeContext::new(inputs);

    let value = json!({"greeting": "Hello $input.name"});
    let resolved = ctx.resolve_value(&value);

    assert_eq!(resolved["greeting"].as_str().unwrap(), "Hello world");
}

#[test]
fn recipe_to_manifest_creates_valid_tool() {
    let recipe = Recipe {
        id: "test".into(),
        name: "Test Recipe".into(),
        description: "A test recipe".into(),
        version: "0.1.0".into(),
        steps: vec![],
        inputs: vec![RecipeInput {
            name: "param1".into(),
            description: "A parameter".into(),
            required: true,
            default: None,
        }],
    };

    let manifest = recipe_to_manifest(&recipe);
    assert_eq!(manifest.id, "recipe_test");
    assert!(manifest.input_schema["required"].as_array().unwrap().len() == 1);
}

fn recipe(steps: &str) -> Recipe {
    Recipe::from_yaml(&format!(
        "id: demo\nname: Test\ndescription: test\nversion: '1'\nsteps:\n{steps}"
    ))
    .unwrap()
}

struct Answers(Mutex<Vec<ApprovalAnswer>>);
impl ToolApprover for Answers {
    fn ask(&self, ask: &ApprovalAsk, _: Duration) -> ApprovalAnswer {
        assert_eq!(ask.session_id, "live");
        self.0.lock().unwrap().pop().expect("unexpected approval")
    }
}

fn gateway(calls: Arc<Mutex<Vec<Value>>>, answers: Vec<ApprovalAnswer>) -> ToolGateway {
    let mut registry = ToolRegistry::new();
    let mut tool = recipe_to_manifest(&recipe("- {id: a, tool: count}"));
    tool.id = "count".into();
    tool.input_schema = json!({"type":"object","properties":{"n":{"type":"integer"}}});
    let mut slow = tool.clone();
    slow.id = "slow".into();
    slow.execution.timeout_ms = 30;
    registry.register(slow);
    registry.register(tool);
    let mut native = NativeExecutor::new();
    native.register("recipe_demo", move |args, ctx| {
        assert_eq!(ctx.session_id, "live");
        assert_eq!(ctx.workspace.as_deref(), Some(Path::new("here")));
        calls.lock().unwrap().push(args.clone());
        if args["wait"] == true {
            while !ctx.cancel.is_cancelled() {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        if args["fail"] == true {
            return Ok(ToolResult::error("failed", "boom", 1));
        }
        Ok(ToolResult::text("ran", 1))
    });
    let gateway = ToolGateway::new(
        registry,
        Arc::new(native),
        ToolPermissionManager::new(PolicyMode::default()),
    );
    gateway.set_approver(Arc::new(Answers(Mutex::new(answers))));
    gateway
}

fn ctx() -> ExecutionContext {
    ExecutionContext::new("live".into()).with_workspace("here".into())
}

#[test]
fn recipe_native_timeout_stops_the_chain_and_leaves_the_gateway_usable() {
    let calls = Arc::default();
    let gateway = gateway(Arc::clone(&calls), vec![ApprovalAnswer::Approved; 2]);
    let executor = RecipeExecutor::with_gateway(&gateway);
    let slow = recipe("- {id: a, tool: slow, args: {wait: true}}\n- {id: b, tool: count}");
    let err = executor.execute(&slow, HashMap::new(), &ctx()).unwrap_err();
    assert!(err.to_string().contains("timed out"));
    assert!(gateway.registry().try_lock().is_ok());
    let single = recipe("- {id: a, tool: count}");
    executor.execute(&single, HashMap::new(), &ctx()).unwrap();
    let calls = calls.lock().unwrap();
    assert_eq!(calls.iter().filter(|args| args["wait"] != true).count(), 1);
}

#[test]
fn recipe_validates_all_conditions_and_required_inputs_before_side_effects() {
    let calls = Arc::default();
    let gateway = gateway(Arc::clone(&calls), vec![]);
    let executor = RecipeExecutor::with_gateway(&gateway);
    for invalid in [
        "- {id: b, tool: count, condition: 'a.status == ok'}",
        "- {id: b, tool: count, condition: '$input.missing'}",
        "- {id: b, tool: count, condition: '$input.text'}",
        "- {id: a, tool: count}",
        "- {id: b, tool: count, args: []}",
        "inputs: [{name: required, description: input, required: true}]",
    ] {
        let recipe = recipe(&format!("- {{id: a, tool: count}}\n{invalid}"));
        let inputs = HashMap::from([("text".into(), json!("false"))]);
        assert!(matches!(
            executor.execute(&recipe, inputs, &ctx()),
            Err(ToolError::ValidationFailed(_))
        ));
    }
    assert!(calls.lock().unwrap().is_empty());
}

#[test]
fn explicit_null_or_malformed_conditions_are_never_treated_as_unconditional() {
    for condition in ["null", "[]", "{unknown: true}", "1"] {
        let yaml = format!("id: a\ntool: count\ncondition: {condition}");
        let error = serde_yml::from_str::<RecipeStep>(&yaml).unwrap_err();
        assert!(error.to_string().contains("不支持该条件"));
    }
    let original = recipe("- {id: a, tool: count}");
    let roundtrip = Recipe::from_yaml(&original.to_yaml().unwrap()).unwrap();
    assert!(roundtrip.steps[0].condition.is_none());
}

#[test]
fn recipe_aborts_when_its_session_is_lost_even_if_a_step_allows_errors() {
    let calls = Arc::default();
    let gateway = gateway(Arc::clone(&calls), vec![ApprovalAnswer::Approved]);
    let recipe = recipe("- {id: a, tool: count}\n- {id: b, tool: count, continue_on_error: true}");
    let result = RecipeExecutor::with_gateway(&gateway).execute_checked(
        &recipe,
        HashMap::new(),
        &ctx(),
        || {
            if calls.lock().unwrap().is_empty() {
                Ok(())
            } else {
                Err(ToolError::Cancelled)
            }
        },
    );
    assert!(matches!(result, Err(ToolError::Cancelled)));
    assert_eq!(calls.lock().unwrap().len(), 1);
}

#[test]
fn recipe_two_steps_reuse_outputs_skip_false_and_keep_typed_inputs() {
    let calls = Arc::default();
    let gateway = gateway(Arc::clone(&calls), vec![ApprovalAnswer::Approved; 2]);
    let recipe = recipe(
        r#"
- {id: a, tool: count, args: {n: "$input.n"}, condition: true}
- {id: skip, tool: missing, condition: false}
- {id: no, tool: count, condition: "$input.skip"}
- {id: b, tool: count, args: {text: "$a.output"}, condition: "$input.run"}
inputs: [{name: run, description: run, default: true}]
"#,
    );
    let inputs = HashMap::from([("n".into(), json!(7)), ("skip".into(), json!(false))]);
    let result = RecipeExecutor::with_gateway(&gateway)
        .execute(&recipe, inputs, &ctx())
        .unwrap();
    let steps = &serde_json::to_value(&result).unwrap()["stepResults"];
    assert_eq!(steps[1]["status"], "skipped");
    assert_eq!(steps[2]["status"], "skipped");
    let calls = calls.lock().unwrap();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0]["n"], 7);
    assert_eq!(
        serde_json::from_str::<Value>(calls[1]["text"].as_str().unwrap()).unwrap(),
        steps[0]["output"]
    );
}

#[test]
fn recipe_denial_timeout_invalid_args_and_failure_stop_before_next_step() {
    let calls = Arc::default();
    let gateway = gateway(
        Arc::clone(&calls),
        vec![
            ApprovalAnswer::Approved,
            ApprovalAnswer::Approved,
            ApprovalAnswer::TimedOut,
            ApprovalAnswer::Denied {
                reason: "no".into(),
            },
        ],
    );
    let executor = RecipeExecutor::with_gateway(&gateway);
    for (args, reason) in [
        ("{}", "no"),
        ("{}", "timed out"),
        ("{n: bad}", "integer"),
        ("{fail: true}", "boom"),
    ] {
        let r = recipe(&format!(
            "- {{id: a, tool: count, args: {args}}}\n- {{id: b, tool: count}}"
        ));
        let err = executor.execute(&r, HashMap::new(), &ctx()).unwrap_err();
        assert!(err.to_string().contains(reason), "{err}");
    }
    assert_eq!(calls.lock().unwrap().len(), 1);
    executor
        .execute(&recipe("- {id: a, tool: count}"), HashMap::new(), &ctx())
        .unwrap();
    assert_eq!(calls.lock().unwrap().len(), 2);
}

#[test]
fn recipe_continue_on_error_serializes_the_failure() {
    let calls = Arc::default();
    let gateway = gateway(Arc::clone(&calls), vec![ApprovalAnswer::Approved; 2]);
    let r = recipe(
        "- {id: a, tool: count, args: {fail: true}, continue_on_error: true}\n- {id: b, tool: count}",
    );
    let result = RecipeExecutor::with_gateway(&gateway)
        .execute(&r, HashMap::new(), &ctx())
        .unwrap();
    let encoded = serde_json::to_value(&result).unwrap();
    let steps = &encoded["stepResults"];
    assert_eq!(steps[0]["status"], "error");
    assert!(steps[0]["message"].as_str().unwrap().contains("boom"));
    assert_eq!(steps[1]["status"], "success");
    assert_eq!(calls.lock().unwrap().len(), 2);
    serde_json::from_value::<RecipeResult>(encoded).unwrap();
}
