use super::*;

#[test]
fn active_states_are_running_and_starting() {
    assert!(ExecutionState::Running.is_active());
    assert!(ExecutionState::Starting.is_active());
    assert!(!ExecutionState::Idle.is_active());
    assert!(!ExecutionState::Paused.is_active());
}

#[test]
fn waiting_on_user_covers_input_and_approval() {
    assert!(ExecutionState::AwaitingInput.is_waiting_on_user());
    assert!(ExecutionState::AwaitingApproval.is_waiting_on_user());
    assert!(!ExecutionState::Running.is_waiting_on_user());
}

#[test]
fn resumable_states_are_paused_and_rate_limited() {
    assert!(ExecutionState::Paused.is_resumable());
    assert!(ExecutionState::RateLimited.is_resumable());
    assert!(!ExecutionState::Running.is_resumable());
    assert!(!ExecutionState::Stopped.is_resumable());
}

#[test]
fn terminal_states_cannot_progress() {
    assert!(ExecutionState::Stopped.is_terminal());
    assert!(ExecutionState::Finished.is_terminal());
    assert!(ExecutionState::Failed.is_terminal());
    assert!(!ExecutionState::Running.is_terminal());
    assert!(!ExecutionState::Paused.is_terminal());
}

#[test]
fn execution_state_serde_round_trip() {
    let state = ExecutionState::AwaitingApproval;
    let json = serde_json::to_string(&state).expect("serialises");
    assert_eq!(json, "\"awaiting-approval\"");
    let back: ExecutionState = serde_json::from_str(&json).expect("deserialises");
    assert_eq!(back, state);
}
