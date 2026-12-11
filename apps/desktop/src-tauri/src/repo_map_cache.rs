//! Background repo-map cache for L5 context (architecture §2 S5): the first
//! request for a workspace starts a build on a worker thread and returns
//! nothing, so the OMP turn is never blocked; later turns read the cache.
//!
//! A filesystem watcher per root drops the cached map when a source file
//! changes, so the next turn rebuilds it in the background. Build output and
//! VCS folders are ignored. If the watcher cannot start, the cache simply
//! stays until restart (the previous behaviour).

use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use notify::{Config, Event, RecommendedWatcher, RecursiveMode, Watcher};

const MAP_TOKENS: usize = 400;
const IGNORED: &[&str] = &["target", ".git", "node_modules", "dist", ".turbo"];

#[derive(Default)]
struct Cache {
    ready: HashMap<PathBuf, Arc<String>>,
    building: HashSet<PathBuf>,
    /// Edits seen while a build was running: its result is already stale.
    dirty: HashSet<PathBuf>,
    watchers: HashMap<PathBuf, RecommendedWatcher>,
}

fn cache() -> &'static Mutex<Cache> {
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    CACHE.get_or_init(Mutex::default)
}

/// True when an event path matters for the map (not build output / VCS).
fn relevant(root: &Path, path: &Path) -> bool {
    let relative = path.strip_prefix(root).unwrap_or(path);
    !relative.components().any(|c| match c {
        Component::Normal(name) => IGNORED.iter().any(|i| name == *i),
        _ => false,
    })
}

fn invalidate(root: &Path) {
    if let Ok(mut guard) = cache().lock() {
        guard.ready.remove(root);
        if guard.building.contains(root) {
            guard.dirty.insert(root.to_path_buf());
        }
    }
}

fn watch(root: &Path) -> Option<RecommendedWatcher> {
    let owned = root.to_path_buf();
    let mut watcher = RecommendedWatcher::new(
        move |result: notify::Result<Event>| {
            if let Ok(event) = result
                && event.paths.iter().any(|p| relevant(&owned, p))
            {
                invalidate(&owned);
            }
        },
        Config::default(),
    )
    .map_err(|e| crate::logging::warn("context", &format!("repo-map watcher: {e}")))
    .ok()?;
    watcher
        .watch(root, RecursiveMode::Recursive)
        .map_err(|e| crate::logging::warn("context", &format!("repo-map watch: {e}")))
        .ok()?;
    Some(watcher)
}

fn spawn_build(root: PathBuf) {
    std::thread::spawn(move || {
        let map = minds_code_intel::StructuralIndex::build(&root).render_map(&[], MAP_TOKENS);
        if let Ok(mut guard) = cache().lock() {
            guard.building.remove(&root);
            // An edit during the build: drop the result, next turn rebuilds.
            if !guard.dirty.remove(&root) {
                guard.ready.insert(root, Arc::new(map));
            }
        }
    });
}

/// Cached map for `root`, or `None` while a background build runs.
pub fn get_or_spawn(root: &Path) -> Option<Arc<String>> {
    let mut guard = cache().lock().ok()?;
    if let Some(map) = guard.ready.get(root) {
        return Some(Arc::clone(map));
    }
    if !guard.watchers.contains_key(root)
        && let Some(watcher) = watch(root)
    {
        guard.watchers.insert(root.to_path_buf(), watcher);
    }
    if guard.building.insert(root.to_path_buf()) {
        spawn_build(root.to_path_buf());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_build_output_and_vcs() {
        let root = Path::new("/repo");
        assert!(relevant(root, Path::new("/repo/src/main.rs")));
        assert!(!relevant(root, Path::new("/repo/target/debug/x.o")));
        assert!(!relevant(root, Path::new("/repo/.git/index")));
        assert!(!relevant(root, Path::new("/repo/web/node_modules/a/b.js")));
    }

    #[test]
    fn invalidate_marks_running_build_dirty() {
        let root = PathBuf::from("/repo-dirty-test");
        {
            let mut g = cache().lock().expect("lock");
            g.ready.insert(root.clone(), Arc::new("old".into()));
            g.building.insert(root.clone());
        }
        invalidate(&root);
        let g = cache().lock().expect("lock");
        assert!(!g.ready.contains_key(&root));
        assert!(g.dirty.contains(&root));
    }
}
