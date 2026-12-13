use super::*;

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("minds-mem-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn draft(title: &str, body: &str) -> MemoryDraft {
    MemoryDraft {
        id: None,
        title: title.into(),
        body: body.into(),
        invalidate: false,
    }
}

#[test]
fn add_search_update_invalidate() {
    let root = tmp("crud");
    let store = MemoryStore::new(&root);
    let s = Scope::Project("minds".into());
    let MemoryOp::Add { id } = store
        .upsert(
            &s,
            draft("构建", "use CARGO_BUILD_JOBS=1 to avoid pagefile"),
        )
        .unwrap()
    else {
        panic!("expected add");
    };
    let hits = store.search("cargo pagefile", &s, 5).unwrap();
    assert_eq!(hits.len(), 1);
    let same = MemoryDraft {
        id: Some(id.clone()),
        ..draft("构建", "use CARGO_BUILD_JOBS=1 to avoid pagefile")
    };
    assert_eq!(store.upsert(&s, same).unwrap(), MemoryOp::Noop);
    let upd = MemoryDraft {
        id: Some(id.clone()),
        ..draft("构建", "jobs=1 always")
    };
    assert_eq!(
        store.upsert(&s, upd).unwrap(),
        MemoryOp::Update { id: id.clone() }
    );
    let inv = MemoryDraft {
        id: Some(id.clone()),
        invalidate: true,
        ..draft("", "")
    };
    assert_eq!(store.upsert(&s, inv).unwrap(), MemoryOp::Invalidate { id });
    assert!(store.search("jobs", &s, 5).unwrap().is_empty());
    assert_eq!(
        store.list(&s).unwrap().len(),
        1,
        "invalidated memory stays on disk"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn scopes_are_isolated() {
    let root = tmp("iso");
    let store = MemoryStore::new(&root);
    let a = Scope::Project("a".into());
    let b = Scope::Project("b".into());
    store
        .upsert(&a, draft("secret", "token lives in vault"))
        .unwrap();
    assert!(store.search("token vault", &b, 5).unwrap().is_empty());
    assert!(
        store
            .search("token vault", &Scope::Global, 5)
            .unwrap()
            .is_empty()
    );
    assert_eq!(store.search("token vault", &a, 5).unwrap().len(), 1);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn query_syntax_is_neutralized() {
    let root = tmp("fts");
    let store = MemoryStore::new(&root);
    let s = Scope::Global;
    store.upsert(&s, draft("x", "alpha beta")).unwrap();
    assert!(store.search("alpha\" OR body:*", &s, 5).is_ok());
    assert!(store.search("***", &s, 5).unwrap().is_empty());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn index_syncs_external_edits_and_deletes() {
    let root = tmp("sync");
    let store = MemoryStore::new(&root);
    let scope = Scope::Global;
    let dir = root.join(scope.dir_name());
    std::fs::create_dir_all(&dir).expect("dir");
    let file = dir.join("ext.md");
    std::fs::write(
        &file,
        "---\nid: ext\ninvalid: false\n---\n# alpha\n\nzebra notes\n",
    )
    .expect("w");
    assert_eq!(store.search("zebra", &scope, 5).expect("s").len(), 1);
    // Unchanged file: still exactly one row, no duplicates.
    assert_eq!(store.search("zebra", &scope, 5).expect("s").len(), 1);
    std::fs::write(
        &file,
        "---\nid: ext\ninvalid: false\n---\n# alpha\n\nquokka notes, longer\n",
    )
    .expect("w");
    assert!(store.search("zebra", &scope, 5).expect("s").is_empty());
    assert_eq!(store.search("quokka", &scope, 5).expect("s").len(), 1);
    std::fs::remove_file(&file).expect("rm");
    assert!(store.search("quokka", &scope, 5).expect("s").is_empty());
}

#[test]
fn legacy_index_is_rebuilt_without_duplicates() {
    let root = tmp("legacy");
    let store = MemoryStore::new(&root);
    let scope = Scope::Global;
    let dir = root.join(scope.dir_name());
    std::fs::create_dir_all(&dir).expect("dir");
    std::fs::write(
        dir.join("old.md"),
        "---\nid: old\ninvalid: false\n---\n# legacy\n\npelican\n",
    )
    .expect("w");
    {
        let conn = Connection::open(dir.join(".index.sqlite")).expect("open");
        conn.execute_batch(
            "CREATE VIRTUAL TABLE mem USING fts5(id UNINDEXED, title, body);\
             INSERT INTO mem(id, title, body) VALUES ('old', 'legacy', 'pelican');",
        )
        .expect("legacy");
    }
    assert_eq!(store.search("pelican", &scope, 5).expect("s").len(), 1);
}

#[test]
fn scope_dir_is_path_safe() {
    assert_eq!(Scope::Project("../etc".into()).dir_name(), "project-___etc");
}

#[test]
fn markdown_roundtrip() {
    let m = Memory {
        id: "m1".into(),
        title: "T".into(),
        body: "line1\nline2".into(),
        invalid: false,
    };
    assert_eq!(parse_md(&render_md(&m)), Some(m));
}
