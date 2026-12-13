use super::*;

/// The stats projection must not silently reorder wire fields: the stats
/// come from their own command, so a mix-up surfaces only as wrong numbers.
#[test]
fn stats_from_wire_keeps_every_field_in_place() {
    let wire = omp_rpc::SessionStats {
        tokens_missing_calls: None,
        session_id: "sess-1".into(),
        user_messages: 3,
        assistant_messages: 4,
        tool_calls: 7,
        tool_results: 7,
        total_messages: 14,
        tokens: omp_rpc::TokenUsage {
            input: 100,
            output: 20,
            cache_read: 300,
            cache_write: 40,
            total: 460,
            reasoning: 5,
        },
        premium_requests: 1.5,
        cost: 0.25,
        session_file: None,
        credits: None,
        aiu: None,
        routed_models: None,
        edit_rejections: None,
        context_usage: Some(omp_rpc::ContextUsage {
            tokens: 460,
            context_window: 200_000,
            percent: 0.23,
        }),
    };
    let stats = stats_from_wire(&wire);
    assert_eq!(stats.session_id, "sess-1");
    assert_eq!(stats.user_messages, 3);
    assert_eq!(stats.assistant_messages, 4);
    assert_eq!(stats.tool_calls, 7);
    assert_eq!(stats.tool_results, 7);
    assert_eq!(stats.total_messages, 14);
    assert_eq!(stats.input_tokens, 100);
    assert_eq!(stats.output_tokens, 20);
    assert_eq!(stats.cache_read_tokens, 300);
    assert_eq!(stats.cache_write_tokens, 40);
    assert_eq!(stats.total_tokens, 460);
    assert_eq!(stats.reasoning_tokens, 5);
    assert_eq!(stats.premium_requests, 1.5);
    assert_eq!(stats.cost, 0.25);
    let context = stats.context.expect("context passes through");
    assert_eq!(context.context_window, 200_000);
    assert_eq!(context.percent, 0.23);
}

#[test]
fn providers_from_wire_keeps_login_state() {
    let wire = vec![
        omp_rpc::LoginProvider {
            id: "anthropic".into(),
            name: "Anthropic".into(),
            available: true,
            authenticated: false,
        },
        omp_rpc::LoginProvider {
            id: "openai".into(),
            name: "OpenAI".into(),
            available: false,
            authenticated: true,
        },
    ];
    let providers = providers_from_wire(&wire);
    assert_eq!(providers.len(), 2);
    assert_eq!(providers[0].id, "anthropic");
    assert!(!providers[0].authenticated);
    assert!(providers[1].authenticated);
    assert!(!providers[1].available);
}

#[test]
fn the_command_uses_rpc_ui_not_rpc() {
    let launch = OmpLaunch {
        executable: std::path::PathBuf::from("omp"),
        approval_mode: ApprovalMode::AlwaysAsk,
        cwd: None,
        provider: None,
        model: None,
        session_id: None,
        extra_args: Vec::new(),
        replay_history: true,
        switch_to: None,
        tool_gateway: None,
        append_system_prompt: None,
    };
    let command = launch.command();
    let args: Vec<_> = command
        .get_args()
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect();
    assert!(args.contains(&"--mode".to_string()));
    let mode = args
        .iter()
        .position(|argument| argument == "--mode")
        .map(|index| args[index + 1].clone());
    // `rpc` emits no tool approvals, so the whole write path would fail closed.
    assert_eq!(mode.as_deref(), Some("rpc-ui"));
}

/// A data URL carries its own base64 and mime type; both must survive,
/// because the runtime has no other way to know what the bytes are.
#[test]
fn a_data_url_image_becomes_wire_base64() {
    let images = vec![minds_runtime::domain::ImageRef {
        source: "data:image/png;base64,iVBORw0KGgo=".into(),
        mime_type: None,
    }];
    let wire = translate_images(&images)
        .expect("translates")
        .expect("some");
    assert_eq!(wire.len(), 1);
    assert_eq!(wire[0].data.as_deref(), Some("iVBORw0KGgo="));
    assert_eq!(wire[0].mime_type.as_deref(), Some("image/png"));
    assert!(wire[0].url.is_none());
}

#[test]
fn an_http_image_is_sent_as_a_url() {
    let images = vec![minds_runtime::domain::ImageRef {
        source: "https://example.com/cat.png".into(),
        mime_type: Some("image/png".into()),
    }];
    let wire = translate_images(&images)
        .expect("translates")
        .expect("some");
    assert_eq!(wire[0].url.as_deref(), Some("https://example.com/cat.png"));
    assert!(wire[0].data.is_none());
}

/// A local path is not read here, and saying so is better than sending a
/// payload the runtime cannot use.
#[test]
fn a_local_path_is_refused_with_a_reason() {
    let images = vec![minds_runtime::domain::ImageRef {
        source: "C:/tmp/cat.png".into(),
        mime_type: None,
    }];
    let error = translate_images(&images).expect_err("must refuse");
    assert!(error.contains("本地图片路径"));
}

#[test]
fn no_images_means_no_field_on_the_wire() {
    assert_eq!(translate_images(&[]).expect("ok"), None);
}

#[test]
fn the_command_passes_provider_model_and_session() {
    let launch = OmpLaunch {
        executable: std::path::PathBuf::from("omp"),
        approval_mode: ApprovalMode::AlwaysAsk,
        cwd: Some(std::path::PathBuf::from("/repo")),
        provider: Some("anthropic".into()),
        model: Some("claude".into()),
        session_id: Some("7f3c2b1a-9d4e-4f5a-8b6c-1d2e3f4a5b6c".into()),
        extra_args: Vec::new(),
        replay_history: true,
        switch_to: None,
        tool_gateway: None,
        append_system_prompt: None,
    };
    let args: Vec<_> = launch
        .command()
        .get_args()
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect();
    assert!(
        args.windows(2)
            .any(|pair| pair == ["--provider", "anthropic"])
    );
    assert!(args.windows(2).any(|pair| pair == ["--model", "claude"]));
    assert!(
        args.windows(2)
            .any(|pair| { pair == ["--session-id", "7f3c2b1a-9d4e-4f5a-8b6c-1d2e3f4a5b6c"] })
    );
}

/// Verified against OMP 19.4.6: a non-UUID `--session-id` makes it print
/// `Session id "x" is not a lowercase UUID.` and exit before the handshake,
/// which the host would otherwise report as a bare crash.
#[test]
fn a_non_uuid_session_id_is_not_passed_to_the_runtime() {
    let launch = OmpLaunch {
        executable: std::path::PathBuf::from("omp"),
        approval_mode: ApprovalMode::AlwaysAsk,
        cwd: None,
        provider: None,
        model: None,
        session_id: Some("demo-session".into()),
        extra_args: Vec::new(),
        replay_history: true,
        switch_to: None,
        tool_gateway: None,
        append_system_prompt: None,
    };
    let args: Vec<_> = launch
        .command()
        .get_args()
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect();
    assert!(
        !args.iter().any(|argument| argument == "--session-id"),
        "a non-UUID id must be dropped rather than handed to omp: {args:?}"
    );
}

#[test]
fn only_lowercase_uuids_are_accepted_as_session_ids() {
    assert!(is_lowercase_uuid("7f3c2b1a-9d4e-4f5a-8b6c-1d2e3f4a5b6c"));
    for rejected in [
        "demo-session",
        "",
        "7F3C2B1A-9D4E-4F5A-8B6C-1D2E3F4A5B6C",
        "7f3c2b1a-9d4e-4f5a-8b6c-1d2e3f4a5b6",
        "7f3c2b1a9d4e4f5a8b6c1d2e3f4a5b6c",
    ] {
        assert!(!is_lowercase_uuid(rejected), "{rejected} must be rejected");
    }
}

#[test]
fn referenced_env_names_only_collects_env_shaped_apikeys() {
    let providers: serde_json::Map<String, serde_json::Value> = serde_json::from_str(
        r#"{"openai":{"apiKey":"OPENAI_API_KEY"},"local":{"apiKey":"sk-literal"},"x":{"apiKey":"My_Key"}}"#,
    )
    .unwrap();
    let names = referenced_env_names(&providers);
    assert!(names.contains("OPENAI_API_KEY"));
    assert!(!names.contains("sk-literal"));
    assert!(!names.contains("My_Key"));
}

#[test]
fn user_arguments_cannot_override_the_mode() {
    let (kept, removed) = filter_user_arguments(&[
        "--mode".into(),
        "json".into(),
        "--verbose".into(),
        "--config=/etc/x".into(),
    ]);
    assert_eq!(kept, vec!["--verbose".to_string()]);
    assert_eq!(
        removed,
        vec![
            "--mode".to_string(),
            "json".to_string(),
            "--config=/etc/x".to_string()
        ]
    );
}

#[test]
fn the_deny_list_covers_every_alternate_mode() {
    for mode in ["--print", "-p", "--interactive", "--acp", "--rpc-ui"] {
        assert!(DENIED_ARGUMENTS.contains(&mode), "{mode} must be denied");
    }
}

#[test]
fn a_missing_executable_fails_before_spawning() {
    let launch = OmpLaunch {
        executable: std::path::PathBuf::from("Z:/definitely/missing/omp"),
        approval_mode: ApprovalMode::AlwaysAsk,
        cwd: None,
        provider: None,
        model: None,
        session_id: None,
        extra_args: Vec::new(),
        replay_history: true,
        switch_to: None,
        tool_gateway: None,
        append_system_prompt: None,
    };
    match OmpAdapter::start(launch, None) {
        Ok(_) => panic!("must not spawn with a missing executable"),
        Err(error) => assert!(matches!(error, StartError::Spawn(_))),
    }
}

#[test]
fn the_command_always_states_an_approval_mode() {
    // OMP's own default auto-approves writes (verified against the real
    // runtime: a write tool ran with no approval frame). Inheriting that
    // default would silently bypass every approval in Minds, so the flag is
    // always passed, even for the ask modes that are OMP's own default.
    for mode in [
        ApprovalMode::AlwaysAsk,
        ApprovalMode::AlwaysAskCached,
        ApprovalMode::Write,
        ApprovalMode::Yolo,
    ] {
        let launch = OmpLaunch {
            approval_mode: mode,
            executable: std::path::PathBuf::from("omp"),
            cwd: None,
            provider: None,
            model: None,
            session_id: None,
            extra_args: Vec::new(),
            replay_history: true,
            switch_to: None,
            tool_gateway: None,
            append_system_prompt: None,
        };
        let args: Vec<_> = launch
            .command()
            .get_args()
            .map(|argument| argument.to_string_lossy().into_owned())
            .collect();
        let position = args
            .iter()
            .position(|argument| argument == "--approval-mode")
            .unwrap_or_else(|| panic!("--approval-mode must always be passed"));
        assert_eq!(args[position + 1], mode.as_str());
    }
}

#[test]
fn the_default_mode_asks_before_writing() {
    // `write` is the product default in the setup wizard (ADR-0007): reads
    // are free, writes need a human.
    assert_eq!(ApprovalMode::Write.as_str(), "write");
}

#[test]
fn descriptors_claim_approval_support() {
    let descriptor = OmpLaunch::descriptor(Some("19.4.6".into()));
    assert!(descriptor.capabilities.approvals);
    assert!(descriptor.capabilities.ui_requests);
    // OMP has no session-list command; the index layer supplies it (risk R1).
    assert!(!descriptor.capabilities.session_list);
}
