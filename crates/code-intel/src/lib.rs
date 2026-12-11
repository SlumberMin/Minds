//! Code intelligence, structural layer (ADR-0023).
//!
//! `SymbolIndex` is the unified interface from the architecture (§4.11):
//! this structural implementation sits on `minds-repo-map` (tree-sitter
//! tags). The semantic layer (rust-analyzer / TS language service as
//! external processes) will implement the same trait later; callers
//! consult semantic first, structural as fallback.

use std::path::{Path, PathBuf};

use minds_repo_map::{RepoMap, Symbol};
use serde::Serialize;

/// How precise an answer is: exact structure vs language-server semantics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Precision {
    Structural,
    Semantic,
}

/// One reported location.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Location {
    pub file: PathBuf,
    pub line: u32,
}

pub trait SymbolIndex: Send + Sync {
    fn outline(&self, file: &Path) -> Vec<Symbol>;
    fn definition(&self, name: &str) -> Option<Location>;
    fn references(&self, name: &str) -> Vec<Location>;
    fn precision(&self) -> Precision;
}

/// Structural index backed by a built [`RepoMap`].
pub struct StructuralIndex {
    map: RepoMap,
}

impl StructuralIndex {
    pub fn new(map: RepoMap) -> Self {
        Self { map }
    }

    pub fn build(root: &Path) -> Self {
        Self {
            map: RepoMap::build(root),
        }
    }

    pub fn repo_map(&self) -> &RepoMap {
        &self.map
    }

    /// Render the repo map for `focus` files within a token budget.
    pub fn render_map(&self, focus: &[PathBuf], token_budget: usize) -> String {
        self.map.render(focus, token_budget)
    }
}

impl SymbolIndex for StructuralIndex {
    fn outline(&self, file: &Path) -> Vec<Symbol> {
        self.map
            .symbols()
            .into_iter()
            .filter(|s| s.file == file)
            .cloned()
            .collect()
    }

    fn definition(&self, name: &str) -> Option<Location> {
        self.map.definitions_of(name).first().map(|s| Location {
            file: s.file.clone(),
            line: s.line,
        })
    }

    fn references(&self, name: &str) -> Vec<Location> {
        self.map
            .references_to(name)
            .into_iter()
            .map(|file| Location { file, line: 0 })
            .collect()
    }

    fn precision(&self) -> Precision {
        Precision::Structural
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn structural_index_answers() {
        let dir = std::env::temp_dir().join(format!("minds-codeintel-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        std::fs::write(dir.join("a.rs"), "pub fn alpha() {}\n").expect("w");
        std::fs::write(dir.join("b.rs"), "fn main() { alpha(); }\n").expect("w");
        let idx = StructuralIndex::build(&dir);
        assert_eq!(idx.precision(), Precision::Structural);
        assert_eq!(idx.outline(Path::new("a.rs")).len(), 1);
        assert_eq!(idx.definition("alpha").unwrap().file, PathBuf::from("a.rs"));
        assert!(
            idx.references("alpha")
                .iter()
                .any(|l| l.file == Path::new("b.rs"))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
