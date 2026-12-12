//! The shell's own settings file.
//!
//! Separate from OMP's configuration on purpose: this holds what Minds itself
//! remembers (which folders the user opened), and nothing here is ever read by
//! the runtime. Unknown keys are preserved on write so a newer build's settings
//! survive an older one opening the file.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// File name inside the platform config directory.
const FILE_NAME: &str = "settings.json";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellSettings {
    /// Absolute paths of the folders the user opened, newest last.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub workspaces: Vec<String>,

    /// `omp config list --json` output, cached.
    ///
    /// The schema (types and descriptions for ~688 keys) only changes when the
    /// runtime does, and fetching it costs ~750 ms because it boots Node. Values
    /// are *not* taken from here: those are read from `config.yml`, which holds
    /// only what the user changed and reads in 0.09 ms.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings_schema: Option<String>,

    /// Runtime version the cached schema came from, so an upgrade invalidates it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings_schema_version: Option<String>,

    /// The path rules, hooks and mode the host judges approval answers with
    /// (ADR-0012). Absent on installs that predate host-side review.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval_policy: Option<minds_runtime::approval::ApprovalPolicy>,
}

/// Serializes every settings write from this process (see `save`/`update`).
static SAVE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

impl ShellSettings {
    /// Read `settings.json` from `directory`, or defaults when it is missing.
    ///
    /// A corrupt file is treated as empty rather than fatal: settings are a
    /// convenience and must never keep the app from starting.
    pub fn load(directory: &Path) -> Self {
        let path = directory.join(FILE_NAME);
        std::fs::read_to_string(path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }

    /// Write the settings, creating the directory when needed.
    /// Production writes go through `update` (load-modify-save transaction);
    /// this direct form remains for tests.
    #[cfg(test)]
    pub fn save(&self, directory: &Path) -> std::io::Result<()> {
        let _guard = SAVE_LOCK.lock().expect("settings save lock");
        self.save_locked(directory)
    }

    /// Load, mutate, and save as one serialized transaction, so concurrent
    /// updaters cannot lose each other's changes to the same file. Returns
    /// the saved value.
    pub fn update(directory: &Path, mutate: impl FnOnce(&mut Self)) -> std::io::Result<Self> {
        let _guard = SAVE_LOCK.lock().expect("settings save lock");
        let mut settings = Self::load(directory);
        mutate(&mut settings);
        settings.save_locked(directory)?;
        Ok(settings)
    }

    fn save_locked(&self, directory: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(directory)?;
        let path = directory.join(FILE_NAME);
        let json = serde_json::to_string_pretty(self)
            .map_err(|error| std::io::Error::other(error.to_string()))?;
        // Written through a temp file so a crash mid-write cannot leave a
        // half-written settings file behind.
        let temp = path.with_extension(format!(
            "json.{}.tmp",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::write(&temp, json)?;
        std::fs::rename(temp, path)
    }

    /// Paths as the registry wants them.
    pub fn workspace_roots(&self) -> Vec<PathBuf> {
        self.workspaces.iter().map(PathBuf::from).collect()
    }

    /// Remember a folder, moving it to the end when it is already known.
    pub fn remember(&mut self, path: &Path) {
        let text = path.to_string_lossy().into_owned();
        self.workspaces.retain(|known| known != &text);
        self.workspaces.push(text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("minds-settings-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn settings_round_trip_through_the_file() {
        let dir = temp_dir("round-trip");
        let mut settings = ShellSettings::default();
        settings.remember(Path::new("/a/one"));
        settings.remember(Path::new("/b/two"));
        settings.save(&dir).expect("save");

        let loaded = ShellSettings::load(&dir);
        assert_eq!(loaded.workspaces, vec!["/a/one", "/b/two"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn remembering_the_same_folder_twice_keeps_one_entry() {
        let mut settings = ShellSettings::default();
        settings.remember(Path::new("/a/one"));
        settings.remember(Path::new("/a/one"));
        assert_eq!(settings.workspaces.len(), 1);
    }

    #[test]
    fn a_corrupt_file_reads_as_empty_instead_of_failing() {
        let dir = temp_dir("corrupt");
        std::fs::create_dir_all(&dir).expect("mkdir");
        std::fs::write(dir.join(FILE_NAME), "{ not json").expect("write");
        assert!(ShellSettings::load(&dir).workspaces.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unknown_keys_do_not_prevent_loading() {
        let dir = temp_dir("unknown-keys");
        std::fs::create_dir_all(&dir).expect("mkdir");
        std::fs::write(
            dir.join(FILE_NAME),
            r#"{"workspaces":["/a"],"fromTheFuture":true}"#,
        )
        .expect("write");
        assert_eq!(ShellSettings::load(&dir).workspaces, vec!["/a"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
