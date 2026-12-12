//! Discovery of the `omp` executable.
//!
//! Resolution order:
//!
//! 1. an explicit override (env var `MINDS_OMP_BIN`) — fail-closed: if it is
//!    set but unusable, discovery returns `None` instead of silently falling
//!    back to some other binary;
//! 2. a runtime Minds downloaded itself (env var `MINDS_DOWNLOADED_OMP`), so a
//!    user with no system install is not sent back to the wizard on every launch;
//! 3. a `PATH` scan;
//! 4. well-known install locations used by the official installers.
//!
//! The version probe parses `omp --version` output tolerantly. Anything that
//! looks like a `MAJOR.MINOR.PATCH` token is accepted; unparseable output
//! still yields an `RuntimeInfo` with `version: None`.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Environment variable that overrides runtime discovery. Set it to the
/// absolute path of an `omp` executable to force Minds to use it.
pub const OVERRIDE_ENV_VAR: &str = "MINDS_OMP_BIN";

/// Where the shell says it downloaded a runtime, when it knows.
///
/// A process-global rather than an environment variable: `std::env::set_var` is
/// `unsafe` in Rust 2024 (another thread may be reading the environment), and
/// this crate forbids `unsafe`. The shell sets it once during single-threaded
/// startup, before any runtime thread exists.
static DOWNLOADED: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);

/// Tell discovery about a runtime the app downloaded itself.
///
/// Call once, before the first `locate`. It is preferred over a system install —
/// an update bundled with Minds should take effect — and ignored when the file is
/// missing, because the system install is still a valid answer.
pub fn set_downloaded_runtime(path: Option<PathBuf>) {
    if let Ok(mut slot) = DOWNLOADED.lock() {
        *slot = path;
    }
    // A scan that already ran (e.g. the warm-up thread) may have memoized a
    // result computed without the downloaded runtime; drop it so the next
    // locate() rescans with the new preference in effect.
    if let Ok(mut memo) = CACHE.lock() {
        memo.invalidate();
    }
}

fn downloaded_runtime() -> Option<PathBuf> {
    DOWNLOADED.lock().ok().and_then(|slot| slot.clone())
}

const PROBE_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiscoverySource {
    /// Explicitly requested via the override env var.
    Override,
    /// Found on `PATH`.
    SystemPath,
    /// Found in a well-known install location.
    KnownLocation,
    /// Downloaded by Minds itself into its data directory.
    Downloaded,
}

impl DiscoverySource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Override => "override",
            Self::SystemPath => "system-path",
            Self::KnownLocation => "known-location",
            Self::Downloaded => "downloaded",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeVersion {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
    /// The exact token the version was parsed from, e.g. `19.4.6-beta.1`.
    pub raw: String,
}

impl std::fmt::Display for RuntimeVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.raw)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeInfo {
    pub path: PathBuf,
    pub source: DiscoverySource,
    pub version: Option<RuntimeVersion>,
    pub raw_output: Option<String>,
}

/// Locate the `omp` executable, or `None` when no usable runtime is found.
///
/// Cached for the process lifetime: every probe spawns `omp --version`, which
/// costs about 0.6 s on Windows because it starts a whole Node runtime. The
/// host asks at least three times on a cold start (status dot, runtime list,
/// session factory), and without a cache that is most of the "connecting…" wait.
/// An explicit override is still honoured on every call.
///
/// `invalidate` drops the cache, so a runtime installed while the app is
/// running can be found without restarting it.
pub fn locate() -> Option<RuntimeInfo> {
    if let Some(explicit) = std::env::var_os(OVERRIDE_ENV_VAR) {
        let path = PathBuf::from(explicit);
        return if path.is_file() {
            probe(&path, DiscoverySource::Override)
        } else {
            None
        };
    }
    // A runtime this app downloaded, when the shell announced one.
    if let Some(path) = downloaded_runtime()
        && path.is_file()
        && let Some(info) = probe(&path, DiscoverySource::Downloaded)
    {
        return Some(info);
    }
    cached()
}

/// Forget what discovery concluded, so the next `locate` scans again.
///
/// The answer is cached for speed, which is wrong the moment the machine
/// changes underneath the app: a runtime installed by hand, or removed, must be
/// visible to a re-detect without a restart.
pub fn invalidate() {
    if let Ok(mut memo) = CACHE.lock() {
        memo.invalidate();
    }
}

/// Discovery's memo, as a value so its behaviour can be tested without
/// touching the process-wide environment.
#[derive(Default)]
struct Memo {
    value: Option<Option<RuntimeInfo>>,
}

impl Memo {
    fn get_or_scan(&mut self, scan: impl FnOnce() -> Option<RuntimeInfo>) -> Option<RuntimeInfo> {
        if self.value.is_none() {
            self.value = Some(scan());
        }
        self.value.clone().flatten()
    }

    fn invalidate(&mut self) {
        self.value = None;
    }
}

static CACHE: std::sync::Mutex<Memo> = std::sync::Mutex::new(Memo { value: None });

fn cached() -> Option<RuntimeInfo> {
    let mut memo = CACHE.lock().ok()?;
    memo.get_or_scan(|| locate_with(None, &candidate_paths()))
}

/// Pure core of discovery over injected candidates (unit-testable).
///
/// `explicit` is fail-closed: when set, it is probed and nothing else runs —
/// a broken override must not silently resolve to a different binary.
pub fn locate_with(
    explicit: Option<&Path>,
    candidates: &[(PathBuf, DiscoverySource)],
) -> Option<RuntimeInfo> {
    if let Some(path) = explicit {
        return if path.is_file() {
            probe(path, DiscoverySource::Override)
        } else {
            None
        };
    }
    // Probe every existing candidate in order: the first file present may
    // be a broken install, and giving up there would hide a working one
    // further down the list.
    candidates
        .iter()
        .filter(|(path, _)| path.is_file())
        .find_map(|(path, source)| probe(path, *source))
}

/// Ordered candidate list: `PATH` entries first, then well-known locations.
fn candidate_paths() -> Vec<(PathBuf, DiscoverySource)> {
    let mut candidates = Vec::new();
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            for name in binary_names() {
                candidates.push((dir.join(name), DiscoverySource::SystemPath));
            }
        }
    }
    for path in known_locations() {
        candidates.push((path, DiscoverySource::KnownLocation));
    }
    candidates
}

fn binary_names() -> &'static [&'static str] {
    if cfg!(windows) {
        &["omp.exe", "omp.cmd", "omp.bat"]
    } else {
        &["omp"]
    }
}

/// Install locations used by the official installers (omp.sh / bun / brew).
fn known_locations() -> Vec<PathBuf> {
    let mut locations = Vec::new();
    if cfg!(windows) {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            locations.push(PathBuf::from(local).join("omp").join("omp.exe"));
        }
    } else if let Some(home) = std::env::var_os("HOME") {
        locations.push(PathBuf::from(&home).join(".local/bin/omp"));
    }
    #[cfg(unix)]
    {
        locations.push(PathBuf::from("/usr/local/bin/omp"));
        locations.push(PathBuf::from("/opt/homebrew/bin/omp"));
    }
    locations
}

/// Probe a candidate binary by running `--version`.
pub fn probe(path: &Path, source: DiscoverySource) -> Option<RuntimeInfo> {
    match run_version(path) {
        Ok(output) => Some(RuntimeInfo {
            path: path.to_path_buf(),
            source,
            version: parse_version(&output),
            raw_output: Some(output),
        }),
        Err(_) => None,
    }
}

/// Run `<path> --version` with a timeout, returning its stdout.
///
/// Output is read only after the process has exited; `--version` output is a
/// single short line, so it never fills the pipe buffer while we poll.
fn run_version(path: &Path) -> std::io::Result<String> {
    let mut probe = Command::new(path);
    crate::console::hide_window(&mut probe);
    let mut child = probe
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;

    let mut stdout = child.stdout.take().expect("stdout was piped");
    let deadline = Instant::now() + PROBE_TIMEOUT;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "runtime version probe timed out",
            ));
        }
        std::thread::sleep(Duration::from_millis(10));
    };

    let mut output = String::new();
    stdout.read_to_string(&mut output)?;
    if !status.success() {
        return Err(std::io::Error::other(format!(
            "runtime version probe exited with {status}"
        )));
    }
    Ok(output)
}

/// Extract the first `MAJOR.MINOR.PATCH`-looking token from `--version`
/// output.
///
/// Tolerates `v` prefixes, pre-release suffixes, surrounding prose, and a
/// `name/version` prefix (`omp/19.4.6`, which is what OMP actually prints and
/// which has no whitespace to split on).
pub fn parse_version(raw: &str) -> Option<RuntimeVersion> {
    raw.split_whitespace().find_map(|token| {
        parse_version_token(token)
            // `name/1.2.3` and `name 1.2.3` both appear in the wild.
            .or_else(|| {
                token
                    .rsplit_once('/')
                    .and_then(|(_, rest)| parse_version_token(rest))
            })
    })
}

fn parse_version_token(token: &str) -> Option<RuntimeVersion> {
    let token = token.strip_prefix(['v', 'V']).unwrap_or(token);
    let mut parts = token.split('.');
    let major = numeric_prefix(parts.next()?)?;
    let minor = numeric_prefix(parts.next()?)?;
    let patch = numeric_prefix(parts.next()?)?;
    Some(RuntimeVersion {
        major,
        minor,
        patch,
        raw: token.to_string(),
    })
}

/// Parse a leading run of ASCII digits as a `u32`; empty runs fail.
fn numeric_prefix(part: &str) -> Option<u32> {
    let end = part
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(part.len());
    if end == 0 {
        return None;
    }
    part[..end].parse().ok()
}

#[cfg(test)]
mod tests {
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
}
