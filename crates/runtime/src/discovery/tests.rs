use super::*;

fn write_temp_file(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("minds-runtime-tests-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let path = dir.join(name);
    std::fs::write(&path, b"not an executable").expect("write temp file");
    path
}

#[test]
fn parse_version_accepts_plain_and_prefixed() {
    assert_eq!(
        parse_version("omp 19.4.6").map(|v| v.raw),
        Some("19.4.6".into())
    );
    assert_eq!(
        parse_version("19.4.6").map(|v| v.raw),
        Some("19.4.6".into())
    );
    assert_eq!(
        parse_version("v19.4.6").map(|v| v.raw),
        Some("19.4.6".into())
    );
}

#[test]
fn parse_version_accepts_the_slash_form_omp_prints() {
    // Verified against the installed runtime: `omp --version` prints
    // exactly this, with no whitespace between name and version.
    let parsed = parse_version("omp/19.4.6").expect("parses the real output");
    assert_eq!((parsed.major, parsed.minor, parsed.patch), (19, 4, 6));
    assert_eq!(parsed.raw, "19.4.6");
}

#[test]
fn parse_version_tolerates_suffixes_and_prose() {
    let parsed = parse_version("omp version 19.4.6-beta.1 (build 123)").expect("parses");
    assert_eq!((parsed.major, parsed.minor, parsed.patch), (19, 4, 6));
    assert_eq!(parsed.raw, "19.4.6-beta.1");
}

#[test]
fn parse_version_rejects_non_versions() {
    assert_eq!(parse_version("unknown"), None);
    assert_eq!(parse_version(""), None);
    assert_eq!(parse_version("omp version x.y.z"), None);
}

#[test]
fn numeric_prefix_requires_digits() {
    assert_eq!(numeric_prefix("12"), Some(12));
    assert_eq!(numeric_prefix("4-beta"), Some(4));
    assert_eq!(numeric_prefix(""), None);
    assert_eq!(numeric_prefix("beta"), None);
}

#[test]
fn binary_names_are_per_platform() {
    assert!(!binary_names().is_empty());
}

#[test]
fn locate_with_broken_override_fails_closed() {
    let path = write_temp_file("omp.exe");
    let info = locate_with(Some(&path), &[]);
    assert!(info.is_none(), "a non-executable override must not resolve");
}

#[test]
fn locate_with_missing_candidates_returns_none() {
    assert!(
        locate_with(
            None,
            &[(
                "Z:/definitely/missing/omp.exe".into(),
                DiscoverySource::SystemPath
            )]
        )
        .is_none()
    );
}

#[test]
fn locate_with_skips_unusable_candidates() {
    let broken = write_temp_file("omp2.exe");
    let candidates = vec![
        (broken, DiscoverySource::SystemPath),
        (
            "Z:/definitely/missing/omp.exe".into(),
            DiscoverySource::SystemPath,
        ),
    ];
    assert!(locate_with(None, &candidates).is_none());
}

#[test]
fn a_memo_answers_once_until_it_is_invalidated() {
    let scans = std::cell::Cell::new(0);
    let mut memo = Memo::default();
    let scan = || {
        scans.set(scans.get() + 1);
        None
    };

    assert!(memo.get_or_scan(scan).is_none());
    assert!(memo.get_or_scan(scan).is_none());
    assert_eq!(scans.get(), 1, "a cached answer must not probe again");

    memo.invalidate();
    assert!(memo.get_or_scan(scan).is_none());
    assert_eq!(scans.get(), 2, "a re-detect must scan the machine again");
}
