use super::*;

/// `list_runtimes` must offer a real OMP first when one is installed, so the
/// renderer opens it rather than the demo script. The synthetic runtime is
/// always present as the fallback.
#[test]
fn list_runtimes_reports_omp_first_when_installed() {
    let runtimes = tauri::async_runtime::block_on(list_runtimes());
    assert!(!runtimes.is_empty(), "at least the synthetic runtime");
    assert!(
        runtimes
            .iter()
            .any(|runtime| runtime.id == "synthetic:demo"),
        "the synthetic runtime must always be available"
    );

    let installed = minds_runtime::locate().is_some();
    if installed {
        assert_eq!(
            runtimes[0].id, "omp",
            "an installed OMP must come first so the renderer prefers it"
        );
        assert!(runtimes[0].capabilities.approvals);
    } else {
        assert!(runtimes.iter().all(|runtime| runtime.id != "omp"));
    }
}

#[test]
fn only_yolo_stops_asking_the_runtime() {
    use minds_runtime::approval::PolicyMode;
    // Read-only has no runtime equivalent, so it asks for everything and the
    // host refuses the writes itself.
    assert_eq!(
        launch_mode(PolicyMode::ReadOnly),
        minds_runtime_omp::ApprovalMode::AlwaysAsk
    );
    assert_eq!(
        launch_mode(PolicyMode::AskBeforeWrite),
        minds_runtime_omp::ApprovalMode::AlwaysAsk
    );
    assert_eq!(
        launch_mode(PolicyMode::Yolo),
        minds_runtime_omp::ApprovalMode::Yolo
    );
}
