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

/// How many checkpoints to keep per path before the oldest is dropped.
const MAX_PER_PATH: usize = 20;

/// One saved state of a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Checkpoint {
    /// Monotonic id, used to address the snapshot on disk.
    pub id: u64,
    /// The file's path, relative to the workspace.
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

    /// Snapshot `contents` as the state before a save of `path`.
    ///
    /// Returns the checkpoint, or `None` when writing it failed — a failed
    /// checkpoint must never stop the save the user asked for.
    pub fn record(&self, path: &str, contents: &[u8]) -> Option<Checkpoint> {
        let mut index = self.index();
        index.next_id += 1;
        let id = index.next_id;
        let snapshot = self.directory.join(format!("{id}.snapshot"));
        std::fs::write(&snapshot, contents).ok()?;

        let checkpoint = Checkpoint {
            id,
            path: path.to_string(),
            taken_at: unix_now(),
            bytes: contents.len() as u64,
        };
        index.checkpoints.push(checkpoint.clone());
        self.prune(&mut index, path);
        self.write_index(&index).ok()?;
        Some(checkpoint)
    }

    /// Drop the oldest entries for `path` beyond the retention limit.
    fn prune(&self, index: &mut CheckpointIndex, path: &str) {
        let matching: Vec<usize> = index
            .checkpoints
            .iter()
            .enumerate()
            .filter(|(_, entry)| entry.path == path)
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

    /// Checkpoints for one path, newest first.
    pub fn for_path(&self, path: &str) -> Vec<Checkpoint> {
        let mut found: Vec<Checkpoint> = self
            .index()
            .checkpoints
            .into_iter()
            .filter(|entry| entry.path == path)
            .collect();
        found.reverse();
        found
    }

    /// Every path that has at least one checkpoint, with its newest one.
    pub fn latest_by_path(&self) -> BTreeMap<String, Checkpoint> {
        let mut latest = BTreeMap::new();
        for entry in self.index().checkpoints {
            latest.insert(entry.path.clone(), entry);
        }
        latest
    }

    /// The contents of one snapshot.
    pub fn contents(&self, id: u64) -> Option<Vec<u8>> {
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

    #[test]
    fn records_a_snapshot_and_reads_it_back() {
        let (directory, store) = temp_store("round-trip");
        let checkpoint = store.record("src/a.ts", b"original").expect("recorded");
        assert_eq!(checkpoint.path, "src/a.ts");
        assert_eq!(
            store.contents(checkpoint.id).as_deref(),
            Some(b"original".as_slice())
        );
        let found = store.for_path("src/a.ts");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, checkpoint.id);
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn newest_checkpoint_comes_first() {
        let (directory, store) = temp_store("order");
        store.record("a.ts", b"one");
        store.record("a.ts", b"two");
        let found = store.for_path("a.ts");
        assert_eq!(
            store.contents(found[0].id).as_deref(),
            Some(b"two".as_slice())
        );
        let _ = std::fs::remove_dir_all(&directory);
    }

    /// Retention: an editor open for a long time must not fill the disk.
    #[test]
    fn keeps_only_the_most_recent_checkpoints() {
        let (directory, store) = temp_store("prune");
        for index in 0..(MAX_PER_PATH + 5) {
            store.record("a.ts", format!("v{index}").as_bytes());
        }
        let found = store.for_path("a.ts");
        assert_eq!(found.len(), MAX_PER_PATH);
        // The newest survived, the oldest did not.
        assert_eq!(
            store.contents(found[0].id).as_deref(),
            Some(format!("v{}", MAX_PER_PATH + 4).as_bytes())
        );
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn pruning_one_path_does_not_touch_another() {
        let (directory, store) = temp_store("prune-scope");
        for index in 0..(MAX_PER_PATH + 3) {
            store.record("a.ts", format!("a{index}").as_bytes());
        }
        store.record("b.ts", b"b");
        assert_eq!(store.for_path("b.ts").len(), 1);
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn latest_by_path_reports_one_entry_per_file() {
        let (directory, store) = temp_store("latest");
        store.record("a.ts", b"one");
        store.record("a.ts", b"two");
        store.record("b.ts", b"b");
        let latest = store.latest_by_path();
        assert_eq!(latest.len(), 2);
        assert_eq!(
            store.contents(latest["a.ts"].id).as_deref(),
            Some(b"two".as_slice())
        );
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn forgetting_a_checkpoint_removes_its_snapshot() {
        let (directory, store) = temp_store("forget");
        let checkpoint = store.record("a.ts", b"x").expect("recorded");
        assert!(store.forget(checkpoint.id));
        assert!(store.contents(checkpoint.id).is_none());
        assert!(store.for_path("a.ts").is_empty());
        let _ = std::fs::remove_dir_all(&directory);
    }

    /// A corrupt index must not stop the next save from being recorded.
    #[test]
    fn a_corrupt_index_reads_as_empty_and_recovers() {
        let (directory, store) = temp_store("corrupt");
        std::fs::create_dir_all(&directory).expect("mkdir");
        std::fs::write(directory.join("checkpoints.json"), "{ not json").expect("write");
        assert!(store.index().checkpoints.is_empty());
        assert!(store.record("a.ts", b"x").is_some());
        let _ = std::fs::remove_dir_all(&directory);
    }
}
