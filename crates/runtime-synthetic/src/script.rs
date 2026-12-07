//! The event-script format shared with `packages/runtime-contract/fixtures/`.
//!
//! A script is a JSON timeline of domain events interleaved with expectations
//! on host commands. It contains no adapter wire format, which is why the TS
//! replay port and this crate can execute the same file.
//!
//! See `docs/architecture/runtime-adapter.md` §3.6.

use minds_runtime::domain::{HostCommand, RuntimeDescriptor, RuntimeEvent, UiRequestId};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventScript {
    pub name: String,
    pub description: String,
    pub runtime: RuntimeDescriptor,
    pub steps: Vec<ScriptStep>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum ScriptStep {
    /// Wait for the host to submit a matching command before continuing.
    Expect {
        #[serde(rename = "match")]
        matcher: ExpectMatch,
    },
    /// Pause the timeline.
    Delay { ms: u64 },
    /// Emit a domain event.
    Emit { event: RuntimeEvent },
    /// Inject a failure.
    Fault { fault: ScriptFault },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum ExpectMatch {
    Prompt { text_contains: Option<String> },
    Steer { text_contains: Option<String> },
    Abort,
    AnswerUi { request_id: Option<UiRequestId> },
    SwitchModel { model_id: Option<String> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ScriptFault {
    /// Emit `stopped { crashed }` and end the stream.
    Crash,
    /// Stop progressing until the adapter is shut down.
    Hang,
    /// Emit an `unknown` event and keep going.
    UnknownEvent,
}

impl ExpectMatch {
    /// Does this matcher accept `command`? Pure, mirrored in TS.
    pub fn accepts(&self, command: &HostCommand) -> bool {
        match (self, command) {
            (Self::Prompt { text_contains }, HostCommand::Prompt { text, .. })
            | (Self::Steer { text_contains }, HostCommand::Steer { text }) => text_contains
                .as_ref()
                .is_none_or(|needle| text.contains(needle)),
            (Self::Abort, HostCommand::Abort) => true,
            (Self::AnswerUi { request_id }, HostCommand::AnswerUi { answer }) => request_id
                .as_ref()
                .is_none_or(|expected| answer.request_id() == expected),
            (
                Self::SwitchModel { model_id },
                HostCommand::SwitchModel {
                    model_id: actual, ..
                },
            ) => model_id.as_ref().is_none_or(|expected| expected == actual),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use minds_runtime::domain::{ImageRef, UiAnswer};

    #[test]
    fn prompt_matcher_honours_optional_substring() {
        let any = ExpectMatch::Prompt {
            text_contains: None,
        };
        let specific = ExpectMatch::Prompt {
            text_contains: Some("deploy".into()),
        };
        let command = HostCommand::Prompt {
            text: "please deploy staging".into(),
            images: vec![],
        };
        assert!(any.accepts(&command));
        assert!(specific.accepts(&command));
        assert!(!specific.accepts(&HostCommand::Prompt {
            text: "run tests".into(),
            images: vec![],
        }));
    }

    #[test]
    fn matchers_do_not_cross_command_kinds() {
        let abort = ExpectMatch::Abort;
        assert!(!abort.accepts(&HostCommand::Prompt {
            text: "".into(),
            images: vec![ImageRef {
                source: "x".into(),
                mime_type: None,
            }],
        }));
        assert!(abort.accepts(&HostCommand::Abort));
    }

    #[test]
    fn answer_matcher_checks_the_request_id() {
        let matcher = ExpectMatch::AnswerUi {
            request_id: Some("r1".into()),
        };
        let matching = HostCommand::AnswerUi {
            answer: UiAnswer::Cancel {
                request_id: "r1".into(),
            },
        };
        let other = HostCommand::AnswerUi {
            answer: UiAnswer::Cancel {
                request_id: "r2".into(),
            },
        };
        assert!(matcher.accepts(&matching));
        assert!(!matcher.accepts(&other));
    }
}
