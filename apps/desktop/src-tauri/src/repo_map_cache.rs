//! Background repo-map cache for L5 context (architecture §2 S5): the first
//! request for a workspace starts a build on a worker thread and returns
//! nothing, so the OMP turn is never blocked; later turns read the cache.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

const MAP_TOKENS: usize = 400;

#[derive(Default)]
struct Cache {
    ready: HashMap<PathBuf, Arc<String>>,
    building: HashSet<PathBuf>,
}

fn cache() -> &'static Mutex<Cache> {
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    CACHE.get_or_init(Mutex::default)
}

/// Cached map for `root`, or `None` while a background build runs.
pub fn get_or_spawn(root: &Path) -> Option<Arc<String>> {
    let mut guard = cache().lock().ok()?;
    if let Some(map) = guard.ready.get(root) {
        return Some(Arc::clone(map));
    }
    if guard.building.insert(root.to_path_buf()) {
        let root = root.to_path_buf();
        std::thread::spawn(move || {
            let map = minds_code_intel::StructuralIndex::build(&root).render_map(&[], MAP_TOKENS);
            if let Ok(mut guard) = cache().lock() {
                guard.building.remove(&root);
                guard.ready.insert(root, Arc::new(map));
            }
        });
    }
    None
}
