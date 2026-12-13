/// The newest runtime this app downloaded, if any.
///
/// Newest rather than fixed: a user who downloaded 19.4.6 then 19.4.8 should get
/// the latter, and the directory name is the version.
pub(crate) fn latest_downloaded_runtime(base: &std::path::Path) -> Option<std::path::PathBuf> {
    let runtimes = base.join("runtimes");
    let mut candidates: Vec<(String, std::path::PathBuf)> = std::fs::read_dir(&runtimes)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let directory = entry.path();
            if !directory.is_dir() {
                return None;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let binary = find_binary(&directory)?;
            Some((name, binary))
        })
        .collect();
    // Version strings sort lexicographically only for single-digit components, so
    // compare numerically and fall back to the name.
    candidates.sort_by(|left, right| compare_versions(&left.0, &right.0));
    candidates.pop().map(|(_, path)| path)
}

/// The runtime binary inside a download directory.
fn find_binary(directory: &std::path::Path) -> Option<std::path::PathBuf> {
    let entries = std::fs::read_dir(directory).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with("omp") && (name.ends_with(".exe") || !name.contains('.')) {
            return Some(path);
        }
    }
    None
}

/// Compare `MAJOR.MINOR.PATCH` strings; unparsable parts compare as zero.
fn compare_versions(left: &str, right: &str) -> std::cmp::Ordering {
    let parse = |value: &str| -> Vec<u64> {
        value
            .split('.')
            .map(|part| part.parse::<u64>().unwrap_or(0))
            .collect()
    };
    let left_parts = parse(left);
    let right_parts = parse(right);
    for index in 0..left_parts.len().max(right_parts.len()) {
        let a = left_parts.get(index).copied().unwrap_or(0);
        let b = right_parts.get(index).copied().unwrap_or(0);
        match a.cmp(&b) {
            std::cmp::Ordering::Equal => {}
            other => return other,
        }
    }
    std::cmp::Ordering::Equal
}
