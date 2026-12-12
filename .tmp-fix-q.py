import pathlib

def patch(path, old, new, label):
    p = pathlib.Path(path)
    t = p.read_text(encoding="utf-8")
    assert t.count(old) == 1, f"{label}: count={t.count(old)} in {path}"
    p.write_text(t.replace(old, new, 1), encoding="utf-8")
    print("OK", label)

# eval judges: real diff against the seed snapshot + platform shell
patch(
    "eval/src/main.rs",
    """        Judge::ExitCode { command } => {
            let status = Command::new("sh")
                .arg("-c")
                .arg(command)
                .current_dir(work_dir)
                .status()
                .map_err(|e| e.to_string())?;
            Ok(status.success())
        }""",
    """        Judge::ExitCode { command } => {
            // `sh` does not exist on a stock Windows install; use cmd there,
            // matching the shell selection the hooks runner makes.
            let (program, flag) = if cfg!(windows) {
                ("cmd", "/C")
            } else {
                ("sh", "-c")
            };
            let status = Command::new(program)
                .arg(flag)
                .arg(command)
                .current_dir(work_dir)
                .status()
                .map_err(|e| e.to_string())?;
            Ok(status.success())
        }""",
    "eval exit-code platform shell",
)
patch(
    "eval/src/main.rs",
    """        Judge::DiffIncludes { path } => {
            // Check if the file exists and was modified.
            let full_path = work_dir.join(path);
            Ok(full_path.exists())
        }
        Judge::DiffExcludes { path } => {
            // Check if the file was NOT modified.
            let full_path = work_dir.join(path);
            // For now, just check if it exists (seed file).
            // A real implementation would compare against git or a snapshot.
            Ok(full_path.exists())
        }""",
    """        Judge::DiffIncludes { path } => {
            // Changed relative to the seed snapshot (or newly created).
            Ok(read_optional(work_dir.join(path)) != task.files.get(path).cloned())
        }
        Judge::DiffExcludes { path } => {
            // Untouched relative to the seed snapshot (still absent counts
            // as untouched; appearing counts as a change).
            Ok(read_optional(work_dir.join(path)) == task.files.get(path).cloned())
        }""",
    "eval diff judges real",
)
patch(
    "eval/src/main.rs",
    """fn judge_task(task: &Task, work_dir: &Path) -> Result<bool, String> {""",
    """fn read_optional(path: PathBuf) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

fn judge_task(task: &Task, work_dir: &Path) -> Result<bool, String> {""",
    "eval read_optional helper",
)

# frontend: unique local message ids
patch(
    "apps/desktop/src/features/conversation/model/conversation-store.ts",
    """/** Session currently held by this store, kept outside React state. */""",
    """let localMessageSeq = 0;

/** Session currently held by this store, kept outside React state. */""",
    "local seq counter",
)
patch(
    "apps/desktop/src/features/conversation/model/conversation-store.ts",
    """				messageId: `local-${Date.now()}``,""",
    """				messageId: `local-${Date.now()}-${++localMessageSeq}`,""",
    "unique local message id",
)
print("batch Q done")
