//! Translation of `extension_ui_request` frames into domain UI requests.
//!
//! Kept separate from `translate.rs` because this is the part most likely to
//! change when OMP evolves: a new method, an extra field, a changed default.
//! Every branch here has a corresponding test built from the shapes documented
//! in `docs/rpc.md` §Extension UI Sub-Protocol.
//!
//! Rule: an unrecognised request is answered with `cancel` and reported as a
//! notice. Hanging would block the runtime's tool call forever (risk R7).

use minds_runtime::domain::{AskQuestion, RuntimeEvent, UiRequest};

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
            let classified =
                approval::classify_marked(&frame, pending, select.approval.unwrap_or(false));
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

#[cfg(test)]
mod tests;
