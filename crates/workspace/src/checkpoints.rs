//! File checkpoints: what a file looked like before Minds saved it.
//!
//! The gap this fills is narrow and concrete. An agent edits three files, the
//! user edits one more, and something is wrong — but Git has no commit to go
//! back to, and the editor's own undo died with the last reload. A checkpoint
//! taken immediately before each save gives one-step-back per path, which is the
//! granularity that matches how editing actually goes wrong.
//!
//! Deliberately not a shadow Git repository: that would be a second history of
//! the user's work with its own retention rules, and `git` already exists when
//! the user wants real history.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::normalise_relative;

/// How many checkpoints to keep per path before the oldest is dropped.
const MAX_PER_PATH: usize = 20;

/// One saved state of a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Checkpoint {
    /// Monotonic id, used to address the snapshot on disk.
    pub id: u64,
    /// Stable identity of the workspace that owns this snapshot: its canonical
    /// root path, which survives restarts (unlike the registry's `ws-N` id).
    /// Old records have no owner and keep the empty string: they are still
    /// shown so the user can recognise them, but are never restored into a
    /// workspace they cannot be proven to belong to.
    #[serde(default)]
    pub workspace: String,
    /// The file's normalised path, relative to the workspace.
    pub path: String,
    /// Unix seconds, for display and ordering.
    pub taken_at: u64,
    /// Bytes written, so the UI can say how large the snapshot is.
    pub bytes: u64,
}

/// Every checkpoint of one workspace.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckpointIndex {
    pub next_id: u64,
    /// Newest last, one entry per snapshot.
    pub checkpoints: Vec<Checkpoint>,
}

/// Where snapshots live: `<directory>/<id>.snapshot`.
///
/// The index is a JSON file next to them; a snapshot whose index entry was lost
/// is simply unreachable, which is the safe failure for a feature whose purpose
/// is recovery.
#[derive(Debug, Clone)]
pub struct CheckpointStore {
    directory: PathBuf,
}

impl CheckpointStore {
    /// Open (or create) the store under `directory`.
    pub fn new(directory: &Path) -> Self {
        let _ = std::fs::create_dir_all(directory);
        Self {
            directory: directory.to_path_buf(),
        }
    }

    fn index_path(&self) -> PathBuf {
        self.directory.join("checkpoints.json")
    }

    /// Read the index, or an empty one.
    ///
    /// A corrupt index reads as empty rather than failing: checkpoints are a
    /// convenience, and refusing to save a file because the history is broken
    /// would be the worst possible trade.
    pub fn index(&self) -> CheckpointIndex {
        std::fs::read_to_string(self.index_path())
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }

    fn write_index(&self, index: &CheckpointIndex) -> std::io::Result<()> {
        let json = serde_json::to_string_pretty(index)
            .map_err(|error| std::io::Error::other(error.to_string()))?;
        let temp = self.index_path().with_extension("json.tmp");
        std::fs::write(&temp, json)?;
        std::fs::rename(temp, self.index_path())
    }

    /// Snapshot `contents` as the state before a save of `path` in `workspace`.
    ///
    /// `workspace` is the canonical root path, stable across restarts. The path
    /// is normalised so `./a.ts` and `a.ts` share one history. Returns the
    /// checkpoint, or `None` when writing it failed — a failed checkpoint must
    /// never stop the save the user asked for.
    pub fn record(&self, workspace: &str, path: &str, contents: &[u8]) -> Option<Checkpoint> {
        let path = normalise_relative(path).ok()?;
        let mut index = self.index();
        index.next_id += 1;
        let id = index.next_id;
        let snapshot = self.directory.join(format!("{id}.snapshot"));
        std::fs::write(&snapshot, contents).ok()?;

        let checkpoint = Checkpoint {
            id,
            workspace: workspace.to_string(),
            path: path.clone(),
            taken_at: unix_now(),
            bytes: contents.len() as u64,
        };
        index.checkpoints.push(checkpoint.clone());
        self.prune(&mut index, workspace, &path);
        self.write_index(&index).ok()?;
        Some(checkpoint)
    }

    /// Drop the oldest entries for one workspace path beyond the retention limit.
    fn prune(&self, index: &mut CheckpointIndex, workspace: &str, path: &str) {
        let matching: Vec<usize> = index
            .checkpoints
            .iter()
            .enumerate()
            .filter(|(_, entry)| entry.workspace == workspace && entry.path == path)
            .map(|(position, _)| position)
            .collect();
        if matching.len() <= MAX_PER_PATH {
            return;
        }
        let excess = matching.len() - MAX_PER_PATH;
        let mut removed: Vec<u64> = Vec::new();
        // Oldest first: `matching` is in insertion order.
        for position in matching.into_iter().take(excess) {
            removed.push(index.checkpoints[position].id);
        }
        index
            .checkpoints
            .retain(|entry| !removed.contains(&entry.id));
        for id in removed {
            let _ = std::fs::remove_file(self.directory.join(format!("{id}.snapshot")));
        }
    }

    /// Checkpoints for one workspace path, newest first.
    pub fn for_path(&self, workspace: &str, path: &str) -> Vec<Checkpoint> {
        let Ok(path) = normalise_relative(path) else {
            return Vec::new();
        };
        let mut found: Vec<Checkpoint> = self
            .index()
            .checkpoints
            .into_iter()
            .filter(|entry| entry.workspace == workspace && entry.path == path)
            .collect();
        found.reverse();
        found
    }

    /// Every path in one workspace that has a checkpoint, with its newest one.
    pub fn latest_by_path(&self, workspace: &str) -> BTreeMap<String, Checkpoint> {
        let mut latest = BTreeMap::new();
        for entry in self.index().checkpoints {
            if entry.workspace == workspace {
                latest.insert(entry.path.clone(), entry);
            }
        }
        latest
    }

    /// The contents of one snapshot, only if its index entry belongs to the
    /// given workspace and path. Restoring by id alone would let a user copy a
    /// checkpoint id from one project and write its content into another.
    pub fn contents_for(&self, id: u64, workspace: &str, path: &str) -> Option<Vec<u8>> {
        let Ok(path) = normalise_relative(path) else {
            return None;
        };
        let owned = self
            .index()
            .checkpoints
            .into_iter()
            .any(|entry| entry.id == id && entry.workspace == workspace && entry.path == path);
        if !owned {
            return None;
        }
        std::fs::read(self.directory.join(format!("{id}.snapshot"))).ok()
    }

    /// Remove one checkpoint.
    pub fn forget(&self, id: u64) -> bool {
        let mut index = self.index();
        let before = index.checkpoints.len();
        index.checkpoints.retain(|entry| entry.id != id);
        if index.checkpoints.len() == before {
            return false;
        }
        let _ = std::fs::remove_file(self.directory.join(format!("{id}.snapshot")));
        self.write_index(&index).is_ok()
    }
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_store(name: &str) -> (PathBuf, CheckpointStore) {
        let directory =
            std::env::temp_dir().join(format!("minds-ckpt-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        (directory.clone(), CheckpointStore::new(&directory))
    }

    const WS: &str = "C:/projects/alpha";

    #[test]
    fn records_a_snapshot_and_reads_it_back() {
        let (directory, store) = temp_store("round-trip");
        let checkpoint = store.record(WS, "src/a.ts", b"original").expect("recorded");
        assert_eq!(checkpoint.path, "src/a.ts");
        assert_eq!(checkpoint.workspace, WS);
        assert_eq!(
            store.contents_for(checkpoint.id, WS, "src/a.ts").as_deref(),
            Some(b"original".as_slice())
        );
        let found = store.for_path(WS, "src/a.ts");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, checkpoint.id);
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn newest_checkpoint_comes_first() {
        let (directory, store) = temp_store("order");
        store.record(WS, "a.ts", b"one");
        store.record(WS, "a.ts", b"two");
        let found = store.for_path(WS, "a.ts");
        assert_eq!(
            store.contents_for(found[0].id, WS, "a.ts").as_deref(),
            Some(b"two".as_slice())
        );
        let _ = std::fs::remove_dir_all(&directory);
    }

    /// Two projects with the same relative path must not share a history, and
    /// a checkpoint id from one must not be restorable into the other.
    #[test]
    fn workspaces_with_the_same_path_are_isolated() {
        let (directory, store) = temp_store("isolation");
        let other = "C:/projects/beta";
        let alpha = store
            .record(WS, "README.md", b"alpha content")
            .expect("alpha");
        let beta = store
            .record(other, "README.md", b"beta content")
            .expect("beta");

        assert_eq!(store.for_path(WS, "README.md").len(), 1);
        assert_eq!(store.for_path(other, "README.md").len(), 1);
        assert_eq!(store.for_path(WS, "README.md")[0].id, alpha.id);
        assert_eq!(store.for_path(other, "README.md")[0].id, beta.id);

        // The id is global, but ownership is checked before contents are read.
        assert_eq!(
            store.contents_for(alpha.id, WS, "README.md").as_deref(),
            Some(b"alpha content".as_slice())
        );
        assert!(store.contents_for(alpha.id, other, "README.md").is_none());
        assert!(store.contents_for(beta.id, WS, "README.md").is_none());
        // A different path in the same workspace cannot reach it either.
        assert!(store.contents_for(alpha.id, WS, "OTHER.md").is_none());
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn paths_are_normalised_before_comparison() {
        let (directory, store) = temp_store("normalise");
        store.record(WS, "./src/a.ts", b"one");
        store.record(WS, "src/a.ts", b"two");
        // One history, not two entries for the same file.
        assert_eq!(store.for_path(WS, "src/a.ts").len(), 2);
        assert_eq!(store.for_path(WS, "./src/a.ts").len(), 2);
        let _ = std::fs::remove_dir_all(&directory);
    }

    /// Retention: an editor open for a long time must not fill the disk.
    #[test]
    fn keeps_only_the_most_recent_checkpoints() {
        let (directory, store) = temp_store("prune");
        for index in 0..(MAX_PER_PATH + 5) {
            store.record(WS, "a.ts", format!("v{index}").as_bytes());
        }
        let found = store.for_path(WS, "a.ts");
        assert_eq!(found.len(), MAX_PER_PATH);
        // The newest survived, the oldest did not.
        assert_eq!(
            store.contents_for(found[0].id, WS, "a.ts").as_deref(),
            Some(format!("v{}", MAX_PER_PATH + 4).as_bytes())
        );
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn pruning_one_path_does_not_touch_another() {
        let (directory, store) = temp_store("prune-scope");
        for index in 0..(MAX_PER_PATH + 3) {
            store.record(WS, "a.ts", format!("a{index}").as_bytes());
        }
        store.record(WS, "b.ts", b"b");
        assert_eq!(store.for_path(WS, "b.ts").len(), 1);
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn latest_by_path_reports_one_entry_per_file() {
        let (directory, store) = temp_store("latest");
        store.record(WS, "a.ts", b"one");
        store.record(WS, "a.ts", b"two");
        store.record(WS, "b.ts", b"b");
        let latest = store.latest_by_path(WS);
        assert_eq!(latest.len(), 2);
        assert_eq!(
            store.contents_for(latest["a.ts"].id, WS, "a.ts").as_deref(),
            Some(b"two".as_slice())
        );
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn forgetting_a_checkpoint_removes_its_snapshot() {
        let (directory, store) = temp_store("forget");
        let checkpoint = store.record(WS, "a.ts", b"x").expect("recorded");
        assert!(store.forget(checkpoint.id));
        assert!(store.contents_for(checkpoint.id, WS, "a.ts").is_none());
        assert!(store.for_path(WS, "a.ts").is_empty());
        let _ = std::fs::remove_dir_all(&directory);
    }

    /// A corrupt index must not stop the next save from being recorded.
    #[test]
    fn a_corrupt_index_reads_as_empty_and_recovers() {
        let (directory, store) = temp_store("corrupt");
        std::fs::create_dir_all(&directory).expect("mkdir");
        std::fs::write(directory.join("checkpoints.json"), "{ not json").expect("write");
        assert!(store.index().checkpoints.is_empty());
        assert!(store.record(WS, "a.ts", b"x").is_some());
        let _ = std::fs::remove_dir_all(&directory);
    }

    /// Old snapshots have no `workspace` key. They must still deserialize so
    /// their content is not silently dropped, but cannot be restored into a
    /// workspace that cannot be proven to own them.
    #[test]
    fn legacy_records_without_owner_are_kept_but_not_restorable() {
        let (directory, store) = temp_store("legacy");
        std::fs::create_dir_all(&directory).expect("mkdir");
        std::fs::write(directory.join("1.snapshot"), b"old content").expect("snapshot");
        std::fs::write(
            directory.join("checkpoints.json"),
            r#"{"nextId":1,"checkpoints":[{"id":1,"path":"a.ts","takenAt":1,"bytes":11}]}"#,
        )
        .expect("index");
        assert_eq!(store.index().checkpoints.len(), 1);
        assert!(store.index().checkpoints[0].workspace.is_empty());
        assert!(store.contents_for(1, WS, "a.ts").is_none());
        let _ = std::fs::remove_dir_all(&directory);
    }
}
