//! Repository map (ADR-0023): tree-sitter tag extraction → symbol graph →
//! personalized PageRank → token-budgeted rendering. Borrows Aider's
//! `*-tags.scm` queries (Apache-2.0, registered in THIRD-PARTY-NOTICES).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tree_sitter::StreamingIterator;

/// Supported languages and their tag queries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Rust,
    TypeScript,
    JavaScript,
    Python,
}

impl Lang {
    pub fn from_path(path: &Path) -> Option<Self> {
        match path.extension().and_then(|e| e.to_str()) {
            Some("rs") => Some(Self::Rust),
            Some("ts" | "tsx" | "mts" | "cts") => Some(Self::TypeScript),
            Some("js" | "jsx" | "mjs" | "cjs") => Some(Self::JavaScript),
            Some("py" | "pyi") => Some(Self::Python),
            _ => None,
        }
    }

    fn language(self) -> tree_sitter::Language {
        match self {
            Self::Rust => tree_sitter_rust::LANGUAGE.into(),
            Self::TypeScript => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            Self::JavaScript => tree_sitter_javascript::LANGUAGE.into(),
            Self::Python => tree_sitter_python::LANGUAGE.into(),
        }
    }

    fn query_source(self) -> &'static str {
        match self {
            Self::Rust => include_str!("../queries/rust-tags.scm"),
            Self::TypeScript | Self::JavaScript => include_str!("../queries/javascript-tags.scm"),
            Self::Python => include_str!("../queries/python-tags.scm"),
        }
    }
}

/// One symbol definition found in a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Symbol {
    pub name: String,
    /// `function` / `class` / `method` / `interface` / `constant` …
    pub kind: String,
    pub file: PathBuf,
    pub line: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Reference {
    name: String,
    file: PathBuf,
}

/// All symbols and references extracted from one file.
#[derive(Debug, Clone, Default)]
struct FileTags {
    definitions: Vec<Symbol>,
    references: Vec<Reference>,
}

/// Compiled tags queries, built once per language (compiling a query per
/// file dominated build time: ~35s on this repo).
fn cached_query(lang: Lang) -> Option<&'static tree_sitter::Query> {
    use std::sync::OnceLock;
    static CACHE: [OnceLock<Option<tree_sitter::Query>>; 4] = [
        OnceLock::new(),
        OnceLock::new(),
        OnceLock::new(),
        OnceLock::new(),
    ];
    let slot = match lang {
        Lang::Rust => 0,
        Lang::TypeScript => 1,
        Lang::JavaScript => 2,
        Lang::Python => 3,
    };
    CACHE[slot]
        .get_or_init(|| tree_sitter::Query::new(&lang.language(), lang.query_source()).ok())
        .as_ref()
}

/// Extract definitions/references from source text with the language's
/// tags query. Non-matching captures are ignored (query predicates like
/// `#not-eq?` are evaluated by tree-sitter itself).
fn extract_tags(lang: Lang, path: &Path, source: &str) -> FileTags {
    let mut parser = tree_sitter::Parser::new();
    if parser.set_language(&lang.language()).is_err() {
        return FileTags::default();
    }
    let Some(tree) = parser.parse(source, None) else {
        return FileTags::default();
    };
    let Some(query) = cached_query(lang) else {
        return FileTags::default();
    };
    let mut cursor = tree_sitter::QueryCursor::new();
    let mut matches = cursor.matches(query, tree.root_node(), source.as_bytes());
    let mut tags = FileTags::default();
    while let Some(m) = matches.next() {
        let line = m
            .captures()
            .iter()
            .find(|c| query.capture_names()[c.index as usize].starts_with("definition."))
            .map_or(0, |c| c.node.start_position().row);
        let mut name: Option<String> = None;
        let mut kind: Option<String> = None;
        for capture in m.captures() {
            let cap_name = query.capture_names()[capture.index as usize];
            let text = capture
                .node
                .utf8_text(source.as_bytes())
                .unwrap_or_default()
                .to_string();
            if let Some(def_kind) = cap_name.strip_prefix("name.definition.") {
                name = Some(text);
                kind = Some(def_kind.to_string());
            } else if cap_name == "name.reference.call" {
                tags.references.push(Reference {
                    name: text,
                    file: path.to_path_buf(),
                });
            }
        }
        if let (Some(name), Some(kind)) = (name, kind) {
            tags.definitions.push(Symbol {
                name,
                kind,
                file: path.to_path_buf(),
                line: (line as u32) + 1,
            });
        }
    }
    tags
}

/// The built map: per-file tags plus the resolved reference graph.
#[derive(Debug, Clone, Default)]
pub struct RepoMap {
    files: BTreeMap<PathBuf, FileTags>,
}

/// File extensions the walker considers.
const SKIP_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    "dist",
    "build",
    "vendor",
    "coverage",
    ".tmp-shots",
];

impl RepoMap {
    /// Walk `root` (bounded) and extract tags from supported files.
    pub fn build(root: &Path) -> Self {
        let mut files = BTreeMap::new();
        let mut stack = vec![root.to_path_buf()];
        let mut visited = 0usize;
        'walk: while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                if path.is_dir() {
                    if !SKIP_DIRS.contains(&name) && !name.starts_with('.') {
                        stack.push(path);
                    }
                    continue;
                }
                let Some(lang) = Lang::from_path(&path) else {
                    continue;
                };
                visited += 1;
                if visited > 2000 {
                    break 'walk;
                }
                let Ok(source) = std::fs::read_to_string(&path) else {
                    continue;
                };
                let rel = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
                files.insert(rel.clone(), extract_tags(lang, &rel, &source));
            }
        }
        Self { files }
    }

    /// Files that reference `name` (call sites), for `find_references`.
    pub fn references_to(&self, name: &str) -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = self
            .files
            .values()
            .flat_map(|t| &t.references)
            .filter(|r| r.name == name)
            .map(|r| r.file.clone())
            .collect();
        out.sort();
        out.dedup();
        out
    }

    /// Definition sites of `name`, for `find_definition` (structural layer).
    pub fn definitions_of(&self, name: &str) -> Vec<&Symbol> {
        self.files
            .values()
            .flat_map(|t| &t.definitions)
            .filter(|d| d.name == name)
            .collect()
    }

    /// Number of files with extracted symbols.
    pub fn file_count(&self) -> usize {
        self.files
            .values()
            .filter(|t| !t.definitions.is_empty())
            .count()
    }

    /// All definitions, grouped by file.
    pub fn symbols(&self) -> Vec<&Symbol> {
        self.files.values().flat_map(|t| &t.definitions).collect()
    }

    /// Personalized PageRank over files (edges = references between files),
    /// seeded by `focus` files. Returns files best-first.
    pub fn rank(&self, focus: &[PathBuf]) -> Vec<PathBuf> {
        let files: Vec<PathBuf> = self.files.keys().cloned().collect();
        if files.is_empty() {
            return Vec::new();
        }
        let index: HashMap<&PathBuf, usize> =
            files.iter().enumerate().map(|(i, p)| (p, i)).collect();
        // name -> defining files
        let mut definers: HashMap<&str, Vec<usize>> = HashMap::new();
        for (path, tags) in &self.files {
            for def in &tags.definitions {
                if let Some(&i) = index.get(path) {
                    definers.entry(def.name.as_str()).or_default().push(i);
                }
            }
        }
        // adjacency: referenced file weights
        let mut edges: HashMap<usize, HashMap<usize, f64>> = HashMap::new();
        for (path, tags) in &self.files {
            let Some(&from) = index.get(path) else {
                continue;
            };
            for r in &tags.references {
                if let Some(targets) = definers.get(r.name.as_str()) {
                    for &to in targets {
                        *edges.entry(from).or_default().entry(to).or_insert(0.0) += 1.0;
                    }
                }
            }
        }
        let n = files.len();
        let mut rank = vec![1.0 / n as f64; n];
        let focus_set: HashSet<usize> =
            focus.iter().filter_map(|f| index.get(f).copied()).collect();
        let seed: Vec<f64> = (0..n)
            .map(|i| if focus_set.contains(&i) { 1.0 } else { 0.01 })
            .collect();
        let seed_sum: f64 = seed.iter().sum();
        let damping = 0.85;
        for _ in 0..30 {
            let mut next = vec![0.0; n];
            let mut dangling = 0.0;
            for (i, &r) in rank.iter().enumerate() {
                match edges.get(&i) {
                    Some(out) if !out.is_empty() => {
                        let total: f64 = out.values().sum();
                        for (&to, &w) in out {
                            next[to] += r * w / total;
                        }
                    }
                    _ => dangling += r,
                }
            }
            for (slot, &s) in next.iter_mut().zip(seed.iter()) {
                *slot = (1.0 - damping) * (s / seed_sum) + damping * (*slot + dangling / n as f64);
            }
            rank = next;
        }
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by(|&a, &b| {
            rank[b]
                .partial_cmp(&rank[a])
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        order.into_iter().map(|i| files[i].clone()).collect()
    }

    /// Render the map within a rough token budget (~4 chars per token),
    /// best files first; symbols within a file keep source order.
    pub fn render(&self, focus: &[PathBuf], token_budget: usize) -> String {
        let ranked = self.rank(focus);
        let budget_chars = token_budget.saturating_mul(4);
        let mut out = String::new();
        for file in &ranked {
            let Some(tags) = self.files.get(file) else {
                continue;
            };
            if tags.definitions.is_empty() {
                continue;
            }
            let mut block = format!("{}\n", file.display());
            for def in &tags.definitions {
                block.push_str(&format!("  {} {} :{}\n", def.kind, def.name, def.line));
            }
            if out.len() + block.len() > budget_chars && !out.is_empty() {
                break;
            }
            out.push_str(&block);
        }
        out.trim_end().to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("minds-repomap-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        dir
    }

    #[test]
    fn extracts_rust_definitions_and_references() {
        let dir = temp("rust");
        std::fs::write(dir.join("a.rs"), "pub fn alpha() {}\npub struct Beta;\n").expect("w");
        std::fs::write(dir.join("b.rs"), "fn main() { alpha(); }\n").expect("w");
        let map = RepoMap::build(&dir);
        let names: Vec<&str> = map.symbols().iter().map(|s| s.name.as_str()).collect();
        assert!(names.contains(&"alpha"), "{names:?}");
        assert!(names.contains(&"Beta"), "{names:?}");
        // b.rs references alpha, a.rs defines it: a.rs should rank first.
        let ranked = map.rank(&[]);
        assert_eq!(
            ranked.first().map(|p| p.to_string_lossy().into_owned()),
            Some("a.rs".into())
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn render_respects_budget() {
        let dir = temp("budget");
        for i in 0..20 {
            std::fs::write(
                dir.join(format!("f{i}.rs")),
                format!("pub fn f{i}() {{}}\n"),
            )
            .expect("w");
        }
        let map = RepoMap::build(&dir);
        let rendered = map.render(&[], 10);
        assert!(rendered.len() <= 10 * 4 + 40, "len={}", rendered.len());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
