//! Capture the revision at build time, including when the binary is run
//! against fixtures copied to a different checkout.
use std::{fs, path::PathBuf, process::Command};

fn git(args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .arg("--no-optional-locks")
        .args(args)
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn main() {
    // Bind the executable's controls to the seeds and labels it was built
    // with. A copied task directory must not supply code to the offline tests.
    let mut fixtures = Vec::new();
    for entry in fs::read_dir("tasks").expect("task directory") {
        let entry = entry.expect("task");
        let path = entry.path();
        if path.extension().is_some_and(|s| s == "json") {
            assert!(entry.file_type().expect("task type").is_file());
            fixtures.push(fs::read_to_string(path).expect("read fixture"));
        }
    }
    fixtures.sort();
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo output"));
    fs::write(out.join("tasks.json"), format!("[{}]", fixtures.join(","))).expect("embed seeds");
    for path in [
        "src",
        "tasks",
        "../Cargo.toml",
        "../Cargo.lock",
        "../runtime.lock",
        "verify.mjs",
        "Cargo.toml",
        "build.rs",
        "controls.json",
        "../crates",
    ] {
        println!("cargo::rerun-if-changed={path}");
    }
    for name in [
        Some("HEAD".to_string()),
        git(&["symbolic-ref", "-q", "HEAD"]),
    ]
    .into_iter()
    .flatten()
    {
        if let Some(path) = git(&["rev-parse", "--git-path", &name]) {
            println!("cargo::rerun-if-changed={path}");
        }
    }
    if let Some(sha) = git(&["rev-parse", "--verify", "HEAD"]) {
        println!("cargo::rustc-env=EVAL_BUILD_SHA={sha}");
    }
    if let Some(status) = git(&[
        "status",
        "--porcelain",
        "--",
        "src",
        "tasks",
        "../Cargo.toml",
        "../Cargo.lock",
        "../runtime.lock",
        "verify.mjs",
        "Cargo.toml",
        "build.rs",
        "controls.json",
        "../crates",
    ]) {
        println!("cargo::rustc-env=EVAL_BUILD_DIRTY={}", !status.is_empty());
    }
}
