//! Regression fixtures shared across the disk, RPC and streaming projections.
use std::io::Write;

use minds_runtime::prompt::wrap;
use serde_json::{Value, json};

use super::*;
use crate::branch_tree::{BranchTree, read_tree};
use crate::history::history_events;
use crate::translate::Translator;

fn replay(entries: &[Value]) -> OfflineHistory {
    read_lines(entries.iter().map(|entry| Ok(entry.to_string())))
}

fn messages(events: &[RuntimeEvent]) -> Vec<(MessageRole, &str)> {
    events
        .iter()
        .filter_map(|event| match event {
            RuntimeEvent::MessageUpdated { role, patch, .. } => {
                Some((*role, patch.replace_text.as_deref()?))
            }
            _ => None,
        })
        .collect()
}

fn message(id: &str, parent: Option<&str>, body: Value) -> Value {
    json!({"type":"message", "id":id, "parentId":parent, "message":body})
}

fn read_both(entries: &[Value]) -> (BranchTree, OfflineHistory) {
    // Exercise each public reader independently on the same synthetic file.
    let path = std::env::temp_dir().join(format!(
        "minds-replay-{}-{}.jsonl",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let mut file = std::fs::File::create_new(&path).unwrap();
    for entry in entries {
        writeln!(file, "{entry}").unwrap();
    }
    write!(file, "{{").unwrap();
    drop(file);
    let tree = read_tree(&path).unwrap();
    let history = read_session_file(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(tree.malformed_lines, 1);
    assert_eq!(history.malformed_lines, 1);
    (tree, history)
}

#[test]
fn reopening_at_either_leaf_replays_only_its_messages_tools_and_usage() {
    let raw = "<task-contract>用户贴的内容</task-contract>";
    let question = message(
        "u",
        None,
        json!({"role":"user","content":[
            {"type":"text","text":wrap("内部指引", raw)},
            {"type":"image","mimeType":"image/png","data":"YWJj"}
        ]}),
    );
    let old = message(
        "old",
        Some("u"),
        json!({"role":"assistant","content":[
        {"type":"text","text":"old"},
        {"type":"toolCall","id":"c","name":"read","arguments":{}}
    ],"usage":{"input":31,"output":7}}),
    );
    let result = message(
        "result",
        Some("old"),
        json!({"role":"toolResult","toolCallId":"c",
        "toolName":"read","content":[{"type":"text","text":"result"}]}),
    );
    let new = message(
        "new",
        Some("change"),
        json!({"role":"assistant","content":"new",
        "usage":{"input":10,"output":4,"cacheRead":6,"cacheWrite":2,"cost":{"total":0.25}}}),
    );
    let mut entries = [
        json!({"type":"session","leafId":"new"}),
        // Written out of order, including a state node and a repeated entry.
        new.clone(),
        question,
        new,
        json!({"type":"model_change","id":"change","parentId":"u"}),
        old,
        result,
    ];
    let (tree, history) = read_both(&entries);
    assert_eq!(tree.nodes.len(), 4);
    assert_eq!(tree.orphans, 0);
    assert_eq!(tree.leaf_id.as_deref(), Some("new"));
    let active: Vec<_> = tree
        .nodes
        .iter()
        .filter(|n| n.on_active_path)
        .map(|n| (n.preview.as_str(), n.depth))
        .collect();
    assert_eq!(active, [(raw, 0), ("new", 1)]);
    assert_eq!(history.events.len(), 2);
    assert_eq!(
        messages(&history.events),
        [(MessageRole::User, raw), (MessageRole::Assistant, "new")]
    );
    let usage = history.usage.unwrap();
    assert_eq!(usage.total_tokens, 22);
    assert_eq!(usage.cache_read_tokens, Some(6));
    assert_eq!(usage.cost.total, 0.25);

    entries[0]["leafId"] = json!("result");
    let (tree, history) = read_both(&entries);
    assert_eq!(tree.leaf_id.as_deref(), Some("result"));
    assert_eq!(history.events.len(), 4);
    assert_eq!(
        messages(&history.events),
        [(MessageRole::User, raw), (MessageRole::Assistant, "old")]
    );
    assert!(
        matches!(&history.events[3], RuntimeEvent::ToolCall{event} if event.phase == ToolCallPhase::Finished)
    );
    assert_eq!(history.usage.unwrap().total_tokens, 38);
}

#[test]
fn last_entry_and_late_writes_select_the_same_branch_as_the_tree() {
    let mut entries = vec![
        message("u", None, json!({"role":"user","content":"hi"})),
        message("a", Some("u"), json!({"role":"assistant","content":"A"})),
        message("b", Some("u"), json!({"role":"assistant","content":"B"})),
        json!({"type":"title_change","id":"t","parentId":"b"}),
    ];
    let (tree, history) = read_both(&entries);
    assert_eq!(tree.leaf_id.as_deref(), Some("b"));
    assert_eq!(
        messages(&history.events),
        [(MessageRole::User, "hi"), (MessageRole::Assistant, "B")]
    );
    assert!(history.usage.is_none());
    entries.push(json!({"type":"model_usage","id":"x","parentId":"b","activeLeafId":"a"}));
    assert_eq!(messages(&replay(&entries).events)[1].1, "A");
    entries[4]["activeLeafId"] = json!("gone");
    assert_eq!(messages(&replay(&entries).events)[1].1, "B");
    entries[4]["activeLeafId"] = Value::Null;
    assert!(replay(&entries).events.is_empty());
}

#[test]
fn missing_parents_and_cycles_do_not_leak_an_unrelated_branch() {
    let mut entries = [
        message("unrelated", None, json!({"role":"user","content":"other"})),
        message("a", Some("missing"), json!({"role":"user","content":"hi"})),
        message(
            "b",
            Some("a"),
            json!({"role":"assistant","content":"B","usage":{"totalTokens":13}}),
        ),
    ];
    assert_eq!(replay(&entries).events.len(), 2);
    entries[1]["parentId"] = json!("b");
    let history = replay(&entries);
    assert_eq!(history.events.len(), 2);
    assert_eq!(history.usage.unwrap().total_tokens, 13);
}

#[test]
fn only_user_text_is_restored_in_each_projection() {
    let raw = "用户输入\n<task-contract>保留</task-contract>\n";
    let encoded = wrap("内部", raw);
    let translator = Translator::new();
    let pasted = "<task-contract>\n手写\n</task-contract>\n\n正文";
    let legacy = "<task-contract>\n任务类型：review\n目标：你好\n完成前必须有证据的声明：FileChanged\n工具调用预算：40 次\n时间预算：15 分钟\n</task-contract>\n\n你好";
    for (text, expected) in [
        (encoded.as_str(), raw),
        (raw, raw),
        (pasted, pasted),
        (legacy, "你好"),
    ] {
        for content in [
            json!(text),
            json!([{"type":"text","text":text},{"type":"image","data":"dA=="}]),
        ] {
            let user = json!({"role":"user","content":content});
            let assistant = json!({"role":"assistant","content":[{"type":"text","text":text}]});
            let disk = replay(&[
                message("u", None, user.clone()),
                message("a", Some("u"), assistant.clone()),
            ]);
            let rpc = history_events(
                &[user, assistant].map(|v| omp_rpc::AgentMessage::from_value(v).unwrap()),
            );
            for events in [&disk.events, &rpc] {
                assert_eq!(
                    messages(events),
                    [
                        (MessageRole::User, expected),
                        (MessageRole::Assistant, text)
                    ]
                );
            }
        }
        for (role, visible) in [
            (MessageRole::User, expected),
            (MessageRole::Assistant, text),
        ] {
            let end = translator.message_complete("m", role, text);
            assert_eq!(messages(&end.events), [(role, visible)]);
            let delta = translator.message_delta("m", role, Some(text), None);
            assert!(
                matches!(&delta.events[0], RuntimeEvent::MessageUpdated { patch, .. }
                if patch.append_text.as_deref() == Some(visible))
            );
        }
    }
}

#[test]
fn flat_legacy_messages_are_not_lost_to_unrelated_metadata() {
    let history = replay(&[
        json!({"type":"session","id":"s"}),
        json!({"type":"model_change","id":"m","parentId":null}),
        json!({"type":"message","message":{"role":"user","content":"hello"}}),
        json!({"type":"message","message":{"role":"assistant","content":"hi"}}),
    ]);
    assert_eq!(
        messages(&history.events),
        [(MessageRole::User, "hello"), (MessageRole::Assistant, "hi")]
    );
}

#[test]
fn tool_output_quoting_a_prompt_is_never_unwrapped() {
    let encoded = wrap("内部", "你好");
    let call = json!({"role":"assistant","content":[
        {"type":"toolCall","id":"read","name":"read","arguments":{}}
    ]});
    let result = json!({"role":"toolResult","toolCallId":"read","toolName":"read",
        "content":[{"type":"text","text":encoded}]});
    let disk = replay(&[
        message("a", None, call.clone()),
        message("t", Some("a"), result.clone()),
    ]);
    let rpc =
        history_events(&[call, result].map(|v| omp_rpc::AgentMessage::from_value(v).unwrap()));
    for events in [&disk.events, &rpc] {
        assert!(matches!(&events[1], RuntimeEvent::ToolCall{event}
            if event.output.as_deref() == Some(encoded.as_str())));
    }
}
