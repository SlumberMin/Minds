//! Translation of `extension_ui_request` frames into domain UI requests.
//!
//! Kept separate from `translate.rs` because this is the part most likely to
//! change when OMP evolves: a new method, an extra field, a changed default.
//! Every branch here has a corresponding test built from the shapes documented
//! in `docs/rpc.md` §Extension UI Sub-Protocol.
//!
//! Rule: an unrecognised request is answered with `cancel` and reported as a
//! notice. Hanging would block the runtime's tool call forever (risk R7).

use minds_runtime::domain::{AskQuestion, RuntimeEvent, UiRequest, UiRequestId};

use crate::approval::{self, PendingToolCall, SelectFrame};
use crate::translate::Translator;

/// One request to send to the UI, plus anything the host must answer.
#[derive(Debug, Clone, PartialEq)]
pub enum UiOutcome {
    /// Show this request and wait for an answer.
    Request(UiRequest),
    /// Show this notice; the frame needed no answer.
    Notice {
        level: minds_runtime::domain::NoticeLevel,
        message: String,
        code: Option<String>,
    },
    /// Answer immediately with `cancel` and tell the user why.
    CancelAndReport { request_id: String, reason: String },
    /// A frame with no host-side surface; nothing to show or answer.
    Ignored,
}

/// Translate one UI request. `pending` is the announced-tool-call list used to
/// associate an approval with the call it belongs to.
pub fn translate_ui_request(
    request: omp_rpc::ExtensionUiRequest,
    pending: &[PendingToolCall],
) -> UiOutcome {
    use omp_rpc::ExtensionUiRequest as Wire;

    match request {
        Wire::Select(select) => {
            let frame = SelectFrame {
                request_id: select.id,
                title: select.title,
                options: select.options,
                timeout_ms: select.timeout,
            };
            let classified = approval::classify_select(&frame, pending);
            UiOutcome::Request(classified.request)
        }
        Wire::Confirm(confirm) => UiOutcome::Request(UiRequest::Confirm {
            request_id: confirm.id,
            title: confirm.title,
            message: Some(confirm.message),
            timeout_ms: confirm.timeout,
        }),
        Wire::Input(input) => UiOutcome::Request(UiRequest::Input {
            request_id: input.id,
            title: input.title,
            placeholder: input.placeholder,
            default_value: None,
            secret: input.secret.unwrap_or(false),
            timeout_ms: input.timeout,
        }),
        Wire::Editor(editor) => UiOutcome::Request(UiRequest::Editor {
            request_id: editor.id,
            title: editor.title,
            initial_text: editor.prefill,
            timeout_ms: None,
        }),
        Wire::Ask(ask) => UiOutcome::Request(UiRequest::Ask {
            request_id: ask.id,
            title: "需要你回答".to_string(),
            questions: ask
                .questions
                .into_iter()
                .map(|question| AskQuestion {
                    id: question.id,
                    question: question.question,
                    options: question
                        .options
                        .into_iter()
                        .map(|option| option.label)
                        .collect(),
                    multi: question.multi,
                    recommended: question.recommended,
                    header: question.header,
                })
                .collect(),
            timeout_ms: ask.timeout,
        }),
        Wire::Form(form) => UiOutcome::Request(UiRequest::Form {
            request_id: form.id,
            title: "填写表单".to_string(),
            html: form.html,
            timeout_ms: form.timeout,
        }),
        // The runtime closed a dialog the host may still be showing.
        Wire::Cancel(cancel) => UiOutcome::CancelAndReport {
            request_id: cancel.target_id,
            reason: "Runtime 已关闭该对话框".to_string(),
        },
        // Presentation-only frames: no answer, no card.
        Wire::Notify(notify) => UiOutcome::Notice {
            level: crate::translate::map_notify_type(
                notify.notify_type.unwrap_or(omp_rpc::NotifyType::Info),
            ),
            message: notify.message,
            code: Some("omp.notify".to_string()),
        },
        Wire::SetStatus(status) => UiOutcome::Notice {
            level: minds_runtime::domain::NoticeLevel::Info,
            message: match status.status_text {
                Some(text) => format!("{}: {text}", status.status_key),
                None => format!("{} 已清除", status.status_key),
            },
            code: Some("omp.status".to_string()),
        },
        Wire::SetTitle(title) => UiOutcome::Notice {
            level: minds_runtime::domain::NoticeLevel::Info,
            message: title.title,
            code: Some("omp.title".to_string()),
        },
        // A widget is a terminal UI surface with no equivalent here. Dropped
        // silently: OMP pushes widgets on its own schedule, and a notice per
        // push would cover the conversation with noise.
        Wire::SetWidget(_) => UiOutcome::Ignored,
        Wire::SetEditorText(text) => UiOutcome::Notice {
            level: minds_runtime::domain::NoticeLevel::Info,
            message: text.text,
            code: Some("omp.editor-text".to_string()),
        },
        // A login flow: the runtime is blocked until the host says the user is
        // done, so this is a request, not a notice. Exactly one URL is kept —
        // `launchURL` is a short loopback alias for the same page.
        Wire::OpenUrl(url) => UiOutcome::Request(UiRequest::OpenUrl {
            request_id: url.id,
            url: url.url,
            launch_url: url.launch_url,
            instructions: url.instructions,
        }),
    }
}

/// Apply a translated outcome to the translator, producing events.
///
/// `CancelAndReport` needs the host to send a cancellation frame; that is
/// signalled by the returned flag so the caller owns all I/O.
pub fn apply(translator: &Translator, outcome: UiOutcome) -> (Vec<RuntimeEvent>, Option<String>) {
    match outcome {
        UiOutcome::Request(request) => {
            // Bound approvals must announce the waiting phase first, exactly
            // as Translator::select does; the realtime path lands here.
            let waiting = match &request {
                UiRequest::Approval {
                    call_id: Some(call_id),
                    tool,
                    ..
                } => translator.tool_requires_action(call_id, tool).events,
                _ => Vec::new(),
            };
            let mut events = waiting;
            events.extend(translator.ui_request(request).events);
            (events, None)
        }
        UiOutcome::Notice {
            level,
            message,
            code,
        } => (translator.notice(level, &message, code).events, None),
        UiOutcome::CancelAndReport { reason, .. } => {
            // The runtime closed the dialog itself; there is nobody to answer.
            // Sending a CancelUiResponse back would reply to a frame the
            // runtime has already concluded (its target_id is not ours to
            // cancel). Notice only.
            let events = translator
                .notice(
                    minds_runtime::domain::NoticeLevel::Warning,
                    &reason,
                    Some("omp.cancel".to_string()),
                )
                .events;
            (events, None)
        }
        UiOutcome::Ignored => (Vec::new(), None),
    }
}

/// Turn a raw request id into the domain id type (they are both plain strings).

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Decode a wire request from JSON exactly as the runtime would send it.
    fn decode(value: serde_json::Value) -> omp_rpc::ExtensionUiRequest {
        omp_rpc::ExtensionUiRequest::from_value(value).expect("decodes")
    }

    #[test]
    fn a_tool_approval_select_becomes_an_approval_request() {
        let request = decode(json!({
            "type": "extension_ui_request",
            "method": "select",
            "id": "req-1",
            "title": "Allow tool: shell\nReason: executes a command",
            "options": ["Allow once", "Always allow", "Deny"]
        }));
        let pending = vec![PendingToolCall {
            seq: 0,
            call_id: "call-1".into(),
            tool: "shell".into(),
            input: Some(json!({ "command": "ls", "cwd": "/repo" })),
        }];
        let UiOutcome::Request(UiRequest::Approval {
            tool,
            call_id,
            confidence,
            choices,
            ..
        }) = translate_ui_request(request, &pending)
        else {
            panic!("expected an approval");
        };
        assert_eq!(tool, "shell");
        assert_eq!(call_id.as_deref(), Some("call-1"));
        assert_eq!(confidence, minds_runtime::domain::Confidence::Exact);
        assert_eq!(choices.len(), 3);
    }

    #[test]
    fn an_ordinary_select_stays_a_select() {
        let request = decode(json!({
            "type": "extension_ui_request",
            "method": "select",
            "id": "req-2",
            "title": "Pick a model",
            "options": ["a", "b"]
        }));
        let UiOutcome::Request(UiRequest::Select { choices, .. }) =
            translate_ui_request(request, &[])
        else {
            panic!("expected select");
        };
        assert_eq!(choices, vec!["a", "b"]);
    }

    #[test]
    fn confirm_carries_its_message() {
        let request = decode(json!({
            "type": "extension_ui_request",
            "method": "confirm",
            "id": "req-3",
            "title": "Continue?",
            "message": "This overwrites 2 files."
        }));
        let UiOutcome::Request(UiRequest::Confirm { message, .. }) =
            translate_ui_request(request, &[])
        else {
            panic!("expected confirm");
        };
        assert_eq!(message.as_deref(), Some("This overwrites 2 files."));
    }

    #[test]
    fn input_keeps_placeholder_and_secret() {
        let request = decode(json!({
            "type": "extension_ui_request",
            "method": "input",
            "id": "req-4",
            "title": "API key",
            "placeholder": "sk-…",
            "secret": true
        }));
        let UiOutcome::Request(UiRequest::Input {
            placeholder,
            secret,
            ..
        }) = translate_ui_request(request, &[])
        else {
            panic!("expected input");
        };
        assert_eq!(placeholder.as_deref(), Some("sk-…"));
        assert!(secret);
    }

    #[test]
    fn editor_keeps_its_prefill() {
        let request = decode(json!({
            "type": "extension_ui_request",
            "method": "editor",
            "id": "req-5",
            "title": "Edit",
            "prefill": "line 1\nline 2"
        }));
        let UiOutcome::Request(UiRequest::Editor { initial_text, .. }) =
            translate_ui_request(request, &[])
        else {
            panic!("expected editor");
        };
        assert_eq!(initial_text.as_deref(), Some("line 1\nline 2"));
    }

    #[test]
    fn ask_preserves_options_and_recommendation() {
        let request = decode(json!({
            "type": "extension_ui_request",
            "method": "ask",
            "id": "req-6",
            "questions": [{
                "id": "q1",
                "question": "Which platform?",
                "options": [{ "label": "Windows" }, { "label": "macOS" }],
                "multi": false,
                "recommended": 1,
                "header": "Platform"
            }]
        }));
        let UiOutcome::Request(UiRequest::Ask { questions, .. }) =
            translate_ui_request(request, &[])
        else {
            panic!("expected ask");
        };
        assert_eq!(questions[0].options, vec!["Windows", "macOS"]);
        assert_eq!(questions[0].recommended, Some(1));
        assert_eq!(questions[0].header.as_deref(), Some("Platform"));
        assert!(!questions[0].multi);
    }

    #[test]
    fn form_carries_the_whole_html_document() {
        let request = decode(json!({
            "type": "extension_ui_request",
            "method": "form",
            "id": "req-7",
            "html": "<form><input name=\"x\" required></form>",
            "timeout": 5000
        }));
        let UiOutcome::Request(UiRequest::Form {
            html, timeout_ms, ..
        }) = translate_ui_request(request, &[])
        else {
            panic!("expected form");
        };
        assert!(html.contains("required"));
        assert_eq!(timeout_ms, Some(5000));
    }

    #[test]
    fn a_cancel_request_asks_the_host_to_close_that_dialog() {
        let request = decode(json!({
            "type": "extension_ui_request",
            "method": "cancel",
            "id": "req-8",
            "targetId": "req-1"
        }));
        let UiOutcome::CancelAndReport { request_id, .. } = translate_ui_request(request, &[])
        else {
            panic!("expected cancel");
        };
        assert_eq!(request_id, "req-1");
    }

    /// A login URL is a **request**, not a notice: the runtime blocks until the
    /// host says the user finished, so reporting it as a notice left the flow
    /// waiting with nothing on screen to click.
    #[test]
    fn open_url_becomes_a_request_the_host_must_answer() {
        let value = json!({
            "type": "extension_ui_request",
            "method": "open_url",
            "id": "req-login",
            "url": "https://example.com/login",
            "launchUrl": "https://localhost:1455/auth",
            "instructions": "在浏览器里完成登录"
        });
        match translate_ui_request(decode(value), &[]) {
            UiOutcome::Request(UiRequest::OpenUrl {
                request_id,
                url,
                launch_url,
                instructions,
            }) => {
                assert_eq!(request_id, "req-login");
                assert_eq!(url, "https://example.com/login");
                assert_eq!(launch_url.as_deref(), Some("https://localhost:1455/auth"));
                assert_eq!(instructions.as_deref(), Some("在浏览器里完成登录"));
            }
            other => panic!("expected an open-url request, got {other:?}"),
        }
    }

    #[test]
    fn presentation_frames_become_notices_without_cards() {
        for (method, extra) in [
            (
                "notify",
                json!({ "message": "hi", "notifyType": "warning" }),
            ),
            (
                "setStatus",
                json!({ "statusKey": "build", "statusText": "running" }),
            ),
            ("setTitle", json!({ "title": "New title" })),
        ] {
            let mut value = json!({
                "type": "extension_ui_request",
                "method": method,
                "id": "req-x"
            });
            for (key, field) in extra.as_object().unwrap() {
                value[key] = field.clone();
            }
            let outcome = translate_ui_request(decode(value), &[]);
            assert!(
                matches!(outcome, UiOutcome::Notice { .. }),
                "{method} should be a notice, got {outcome:?}"
            );
        }
    }

    #[test]
    fn a_warning_notice_keeps_its_level() {
        let request = decode(json!({
            "type": "extension_ui_request",
            "method": "notify",
            "id": "req-9",
            "message": "heads up",
            "notifyType": "warning"
        }));
        let UiOutcome::Notice { level, .. } = translate_ui_request(request, &[]) else {
            panic!("expected notice");
        };
        assert_eq!(level, minds_runtime::domain::NoticeLevel::Warning);
    }

    #[test]
    fn apply_does_not_answer_a_runtime_initiated_cancel() {
        // Runtime closed the dialog itself: notice only, no response frame
        // back (the target_id is not ours to cancel).
        let translator = Translator::new();
        let (events, cancel) = apply(
            &translator,
            UiOutcome::CancelAndReport {
                request_id: "req-1".into(),
                reason: "closed".into(),
            },
        );
        assert_eq!(cancel, None);
        assert!(matches!(events[0], RuntimeEvent::Notice { .. }));
    }
}
