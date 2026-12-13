//! Memory store (ADR-0024). Each memory is one Markdown file under
//! `<root>/<scope>/<id>.md` — the user-readable, user-editable source of
//! truth. A SQLite FTS5 index per scope is derived from those files and can
//! always be rebuilt. Scopes are isolated: a search never crosses scopes
//! (OWASP LLM08, acceptance §4.13).

pub mod extract;

use std::path::{Path, PathBuf};

use rusqlite::{Connection, params};
use serde::Serialize;

/// Isolation boundary: one project (workspace) or the user's global scope.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Scope {
    Global,
    Project(String),
}

impl Scope {
    /// Filesystem-safe directory name for the scope.
    pub fn dir_name(&self) -> String {
        match self {
            Self::Global => "global".into(),
            Self::Project(id) => {
                let safe: String = id
                    .chars()
                    .map(|c| {
                        if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                            c
                        } else {
                            '_'
                        }
                    })
                    .collect();
                format!("project-{safe}")
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Memory {
    pub id: String,
    pub title: String,
    pub body: String,
    /// Invalidated memories stay on disk (auditable) but are not returned.
    pub invalid: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryHit {
    pub memory: Memory,
    pub score: f64,
}

/// A proposed write; `id = None` means add.
#[derive(Debug, Clone)]
pub struct MemoryDraft {
    pub id: Option<String>,
    pub title: String,
    pub body: String,
    pub invalidate: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum MemoryOp {
    Add { id: String },
    Update { id: String },
    Invalidate { id: String },
    Noop,
}

#[derive(Debug)]
pub enum MemoryError {
    Io(std::io::Error),
    Sql(rusqlite::Error),
    NotFound(String),
}

impl std::fmt::Display for MemoryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "io: {e}"),
            Self::Sql(e) => write!(f, "index: {e}"),
            Self::NotFound(id) => write!(f, "memory not found: {id}"),
        }
    }
}

impl std::error::Error for MemoryError {}
impl From<std::io::Error> for MemoryError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}
impl From<rusqlite::Error> for MemoryError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Sql(e)
    }
}

/// Markdown-backed store rooted at `root` (usually `<app_data>/memory`).
pub struct MemoryStore {
    root: PathBuf,
}

fn render_md(m: &Memory) -> String {
    format!(
        "---\nid: {}\ninvalid: {}\n---\n# {}\n\n{}\n",
        m.id,
        m.invalid,
        m.title.replace('\n', " "),
        m.body.trim_end()
    )
}

fn parse_md(text: &str) -> Option<Memory> {
    let text = text.replace("\r\n", "\n");
    let rest = text.strip_prefix("---\n")?;
    let (front, body) = rest.split_once("\n---\n")?;
    let mut id = None;
    let mut invalid = false;
    for line in front.lines() {
        if let Some(v) = line.strip_prefix("id: ") {
            id = Some(v.trim().to_string());
        } else if let Some(v) = line.strip_prefix("invalid: ") {
            invalid = v.trim() == "true";
        }
    }
    let body = body.trim_start();
    let (title, body) = match body.strip_prefix("# ") {
        Some(b) => b.split_once('\n').unwrap_or((b, "")),
        None => ("", body),
    };
    Some(Memory {
        id: id?,
        title: title.trim().to_string(),
        body: body.trim().to_string(),
        invalid,
    })
}

/// FTS5 query from free text: quoted terms OR-ed, so punctuation in user
/// input can never be interpreted as query syntax.
fn fts_query(q: &str) -> Option<String> {
    let terms: Vec<String> = q
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|t| !t.is_empty())
        .map(|t| format!("\"{t}\""))
        .collect();
    (!terms.is_empty()).then(|| terms.join(" OR "))
}

impl MemoryStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    fn scope_dir(&self, scope: &Scope) -> PathBuf {
        self.root.join(scope.dir_name())
    }

    /// All memories in a scope, read from the Markdown files.
    pub fn list(&self, scope: &Scope) -> Result<Vec<Memory>, MemoryError> {
        let dir = self.scope_dir(scope);
        let mut out = Vec::new();
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return Ok(out);
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("md") {
                continue;
            }
            if let Some(m) = std::fs::read_to_string(&path)
                .ok()
                .as_deref()
                .and_then(parse_md)
            {
                out.push(m);
            }
        }
        out.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(out)
    }

    /// Sync the scope's FTS index from Markdown incrementally: only files whose
    /// (mtime, size) changed are re-parsed; deleted files drop their rows. The
    /// Markdown stays the source of truth — deleting `.index.sqlite` rebuilds.
    fn index(&self, scope: &Scope) -> Result<Connection, MemoryError> {
        let dir = self.scope_dir(scope);
        std::fs::create_dir_all(&dir)?;
        let mut conn = Connection::open(dir.join(".index.sqlite"))?;
        // Legacy index (pre-incremental) has `mem` rows but no `files` table:
        // drop it so every file is indexed exactly once.
        let has_files: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'files')",
            [],
            |r| r.get(0),
        )?;
        if !has_files {
            conn.execute_batch("DROP TABLE IF EXISTS mem;")?;
        }
        conn.execute_batch(
            "CREATE VIRTUAL TABLE IF NOT EXISTS mem USING fts5(id UNINDEXED, title, body);\
             CREATE TABLE IF NOT EXISTS files(name TEXT PRIMARY KEY, mtime INTEGER NOT NULL, size INTEGER NOT NULL, mem_id TEXT);",
        )?;
        let mut seen: Vec<(String, i64, i64, PathBuf)> = Vec::new();
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("md") {
                    continue;
                }
                let Some(name) = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(str::to_string)
                else {
                    continue;
                };
                let Ok(meta) = entry.metadata() else { continue };
                let mtime = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_nanos() as i64);
                seen.push((name, mtime, meta.len() as i64, path));
            }
        }
        let tx = conn.transaction()?;
        {
            let known: std::collections::HashMap<String, (i64, i64, Option<String>)> = {
                let mut stmt = tx.prepare("SELECT name, mtime, size, mem_id FROM files")?;
                stmt.query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?, r.get(3)?))))?
                    .filter_map(Result::ok)
                    .collect()
            };
            let drop_row = |name: &str, mem_id: &Option<String>| -> Result<(), rusqlite::Error> {
                if let Some(id) = mem_id {
                    tx.execute("DELETE FROM mem WHERE id = ?1", params![id])?;
                }
                tx.execute("DELETE FROM files WHERE name = ?1", params![name])?;
                Ok(())
            };
            for (name, (_, _, mem_id)) in &known {
                if !seen.iter().any(|(n, ..)| n == name) {
                    drop_row(name, mem_id)?;
                }
            }
            for (name, mtime, size, path) in &seen {
                if let Some((m, s, mem_id)) = known.get(name) {
                    if m == mtime && s == size {
                        continue;
                    }
                    drop_row(name, mem_id)?;
                }
                let parsed = std::fs::read_to_string(path)
                    .ok()
                    .as_deref()
                    .and_then(parse_md)
                    .filter(|m| !m.invalid);
                if let Some(m) = &parsed {
                    tx.execute(
                        "INSERT INTO mem(id, title, body) VALUES (?1, ?2, ?3)",
                        params![m.id, m.title, m.body],
                    )?;
                }
                tx.execute(
                    "INSERT INTO files(name, mtime, size, mem_id) VALUES (?1, ?2, ?3, ?4)",
                    params![name, mtime, size, parsed.map(|m| m.id)],
                )?;
            }
        }
        tx.commit()?;
        Ok(conn)
    }

    /// Top-`k` valid memories in `scope` matching `q` (BM25).
    pub fn search(&self, q: &str, scope: &Scope, k: usize) -> Result<Vec<MemoryHit>, MemoryError> {
        let Some(query) = fts_query(q) else {
            return Ok(vec![]);
        };
        let conn = self.index(scope)?;
        let mut stmt = conn.prepare(
            "SELECT id, title, body, bm25(mem) FROM mem WHERE mem MATCH ?1 ORDER BY bm25(mem) LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![query, k as i64], |r| {
            Ok(MemoryHit {
                memory: Memory {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    body: r.get(2)?,
                    invalid: false,
                },
                score: -r.get::<_, f64>(3)?,
            })
        })?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    /// Apply a draft: add, update, invalidate, or noop when unchanged.
    pub fn upsert(&self, scope: &Scope, draft: MemoryDraft) -> Result<MemoryOp, MemoryError> {
        let dir = self.scope_dir(scope);
        std::fs::create_dir_all(&dir)?;
        let existing = match &draft.id {
            Some(id) => Some(
                self.list(scope)?
                    .into_iter()
                    .find(|m| &m.id == id)
                    .ok_or_else(|| MemoryError::NotFound(id.clone()))?,
            ),
            None => None,
        };
        let (memory, op) = match existing {
            None => {
                let id = new_id();
                (
                    Memory {
                        id: id.clone(),
                        title: draft.title,
                        body: draft.body,
                        invalid: false,
                    },
                    MemoryOp::Add { id },
                )
            }
            Some(mut m) if draft.invalidate => {
                if m.invalid {
                    return Ok(MemoryOp::Noop);
                }
                m.invalid = true;
                let id = m.id.clone();
                (m, MemoryOp::Invalidate { id })
            }
            Some(m) => {
                if m.title == draft.title.trim() && m.body == draft.body.trim() && !m.invalid {
                    return Ok(MemoryOp::Noop);
                }
                let id = m.id.clone();
                (
                    Memory {
                        id: id.clone(),
                        title: draft.title,
                        body: draft.body,
                        invalid: false,
                    },
                    MemoryOp::Update { id },
                )
            }
        };
        std::fs::write(dir.join(format!("{}.md", memory.id)), render_md(&memory))?;
        Ok(op)
    }
}

fn new_id() -> String {
    use std::sync::atomic::{AtomicU32, Ordering};
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    format!(
        "m{:x}{:04x}",
        nanos,
        SEQ.fetch_add(1, Ordering::Relaxed) & 0xffff
    )
}

/// Default store root under the app data directory.
pub fn default_memory_root(data_dir: &Path) -> PathBuf {
    data_dir.join("memory")
}

#[cfg(test)]
mod tests;
