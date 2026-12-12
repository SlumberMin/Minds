//! Downloading the official runtime binary.
//!
//! The three rules this follows come straight from ADR-0004:
//!
//! 1. **Never touch the user's own `omp`.** A downloaded runtime lives in Minds'
//!    data directory; `~/.omp` stays the runtime's state, not ours.
//! 2. **Verify before use.** The build service publishes a SHA-256 per file, and
//!    a binary is only moved into place after the hash matches. A mismatch
//!    deletes the download rather than retrying a mirror — a hash mismatch means
//!    the bytes are not the bytes that were signed for.
//! 3. **Respect the pinned range.** `runtime.lock` names the version the vendored
//!    RPC client was matched against, so the download asks for that version
//!    rather than "latest" — which has already moved past it once.
//!
//! No HTTP crate is used: the manifest is small JSON and the payload is one
//! streamed file, so `curl` does the transfer and this module owns the rules.

use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The build service OMP's own installer uses.
pub const BUILD_SERVICE: &str = "https://build.stencil.so";

/// Refuse a download larger than this.
///
/// The real binary is ~322 MB; anything far past that is not what the manifest
/// described, and reading it would fill the disk before the hash check ran.
pub const MAX_DOWNLOAD_BYTES: u64 = 600 * 1024 * 1024;

/// What the build service says about one version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildFile {
    pub version: String,
    pub file_name: String,
    pub size: u64,
    pub sha256: String,
    pub download_url: String,
}

/// Why a download could not be completed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DownloadError {
    /// The build service has no such version for this platform.
    Unavailable {
        version: String,
        target: String,
    },
    /// The manifest could not be understood.
    BadManifest(String),
    /// The transfer failed.
    Transfer(String),
    /// The bytes did not match the published hash. The file is already deleted.
    HashMismatch {
        expected: String,
        actual: String,
    },
    /// The download looked implausible before it finished.
    TooLarge(u64),
    Io(String),
}

impl std::fmt::Display for DownloadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unavailable { version, target } => {
                write!(f, "构建服务上没有 {target} 的 {version} 版本")
            }
            Self::BadManifest(detail) => write!(f, "构建清单无法解析：{detail}"),
            Self::Transfer(detail) => write!(f, "下载失败：{detail}"),
            Self::HashMismatch { expected, actual } => {
                write!(f, "校验不匹配：期望 {expected}，实际 {actual}")
            }
            Self::TooLarge(bytes) => write!(f, "文件 {bytes} 字节超过上限，已中止"),
            Self::Io(detail) => write!(f, "{detail}"),
        }
    }
}

/// The target triple this build runs on, in the build service's spelling.
///
/// `windows-x86_64`, `linux-x86_64`, `linux-musl-x86_64`, `macos-arm64`, … — the
/// same names its own installer computes.
pub fn current_target() -> Option<&'static str> {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    return Some("windows-x86_64");
    #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
    return Some("windows-arm64");
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    return Some("linux-x86_64");
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    return Some("linux-arm64");
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    return Some("macos-x86_64");
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    return Some("macos-arm64");
    #[allow(unreachable_code)]
    None
}

/// Ask the build service for one version of the current platform.
///
/// `curl` rather than an HTTP crate: the response is a few hundred bytes of JSON
/// and adding `reqwest` for it would pull in TLS, a runtime and a dependency
/// tree larger than the rest of this crate.
pub fn fetch_manifest(version: &str) -> Result<BuildFile, DownloadError> {
    let target = current_target().ok_or_else(|| DownloadError::Unavailable {
        version: version.to_string(),
        target: "this platform".into(),
    })?;
    let url = format!("{BUILD_SERVICE}/api/products/omp/versions/{version}/{target}");
    let output = Command::new("curl")
        .args([
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--max-time",
            "30",
            "--max-filesize",
            "1048576",
        ])
        .arg(&url)
        .output()
        .map_err(|error| DownloadError::Transfer(error.to_string()))?;

    if !output.status.success() {
        return Err(DownloadError::Unavailable {
            version: version.to_string(),
            target: target.to_string(),
        });
    }
    parse_manifest(&String::from_utf8_lossy(&output.stdout), version)
}

/// Parse one version manifest.
///
/// The service answers `{ "build": { "version", ... }, "file": { "name", "size",
/// "sha256", "url" }, "download": "<absolute url>" }`. Hand-parsed on purpose:
/// the shape is three fields deep and a full JSON crate is already in the tree,
/// but going through `serde_json::Value` keeps this tolerant of extra fields the
/// service may add.
pub fn parse_manifest(raw: &str, requested: &str) -> Result<BuildFile, DownloadError> {
    let value: serde_json::Value =
        serde_json::from_str(raw).map_err(|error| DownloadError::BadManifest(error.to_string()))?;
    let file = value
        .get("file")
        .ok_or_else(|| DownloadError::BadManifest("missing file".into()))?;
    let sha256 = file
        .get("sha256")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| DownloadError::BadManifest("missing sha256".into()))?;
    // A manifest without a hash is worse than no manifest: it would mean
    // installing whatever the network handed us.
    if sha256.len() != 64 {
        return Err(DownloadError::BadManifest(format!(
            "sha256 has length {}, expected 64",
            sha256.len()
        )));
    }
    let download_url = value
        .get("download")
        .and_then(serde_json::Value::as_str)
        .or_else(|| file.get("url").and_then(serde_json::Value::as_str))
        .ok_or_else(|| DownloadError::BadManifest("missing download url".into()))?;
    let download_url = if download_url.starts_with('/') {
        format!("{BUILD_SERVICE}{download_url}")
    } else {
        download_url.to_string()
    };

    Ok(BuildFile {
        version: value
            .get("build")
            .and_then(|build| build.get("version"))
            .and_then(serde_json::Value::as_str)
            .unwrap_or(requested)
            .to_string(),
        file_name: file
            .get("name")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("omp")
            .to_string(),
        size: file
            .get("size")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0),
        sha256: sha256.to_string(),
        download_url,
    })
}

/// Download `build` into `directory` and verify it.
///
/// The file is written under a temporary name and only renamed once the hash
/// matches, so a failed or interrupted download can never be mistaken for a
/// usable runtime.
pub fn download(build: &BuildFile, directory: &Path) -> Result<PathBuf, DownloadError> {
    // The manifest-supplied name must be a bare filename: an absolute path or
    // `../` would write (and hash-verify) outside the target directory.
    if build.file_name.is_empty()
        || build.file_name.contains('/')
        || build.file_name.contains('\\')
        || build.file_name == "."
        || build.file_name == ".."
    {
        return Err(DownloadError::Io(format!(
            "invalid download file name: {:?}",
            build.file_name
        )));
    }
    if build.size > MAX_DOWNLOAD_BYTES {
        return Err(DownloadError::TooLarge(build.size));
    }
    std::fs::create_dir_all(directory).map_err(|error| DownloadError::Io(error.to_string()))?;
    let final_path = directory.join(&build.file_name);
    let partial = directory.join(format!("{}.part", build.file_name));

    // `curl` writes the payload; hashing happens after, on the finished file,
    // because a streaming hash would have to duplicate curl's transfer loop for
    // no benefit at this size.
    let status = Command::new("curl")
        .args(["--fail", "--silent", "--show-error", "--location"])
        .arg("--max-filesize")
        .arg(MAX_DOWNLOAD_BYTES.to_string())
        .arg("--max-time")
        .arg("1800")
        .arg("--output")
        .arg(&partial)
        .arg(&build.download_url)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .status()
        .map_err(|error| DownloadError::Transfer(error.to_string()))?;
    if !status.success() {
        let _ = std::fs::remove_file(&partial);
        return Err(DownloadError::Transfer(format!(
            "curl exited with {status}"
        )));
    }

    let actual = sha256_file(&partial)?;
    if !actual.eq_ignore_ascii_case(&build.sha256) {
        // Deleted rather than retried: a mismatch means these are not the bytes
        // the service published, and a second attempt from another source would
        // be trusting something even less verifiable.
        let _ = std::fs::remove_file(&partial);
        return Err(DownloadError::HashMismatch {
            expected: build.sha256.clone(),
            actual,
        });
    }

    std::fs::rename(&partial, &final_path).map_err(|error| DownloadError::Io(error.to_string()))?;
    // The binary must be executable on Unix; Windows uses the extension.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&final_path, std::fs::Permissions::from_mode(0o755));
    }
    Ok(final_path)
}

/// Hex SHA-256 of a file.
///
/// Implemented here rather than pulled in: a hash crate would be one more
/// dependency for 60 lines, and the algorithm is fixed and well specified.
pub fn sha256_file(path: &Path) -> Result<String, DownloadError> {
    let file = std::fs::File::open(path).map_err(|error| DownloadError::Io(error.to_string()))?;
    let mut reader = BufReader::new(file);
    let mut state = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = reader
            .read(&mut buffer)
            .map_err(|error| DownloadError::Io(error.to_string()))?;
        if read == 0 {
            break;
        }
        state.update(&buffer[..read]);
    }
    Ok(state.finish_hex())
}

/// The streaming SHA-256 state.
///
/// Only `update`/`finish` are exposed; a general-purpose digest API would invite
/// uses this module does not have.
struct Sha256 {
    state: [u32; 8],
    buffer: [u8; 64],
    buffered: usize,
    length: u64,
}

/// Round constants: the first 32 bits of the fractional parts of the cube roots
/// of the first 64 primes (FIPS 180-4 §4.2.2).
const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

impl Sha256 {
    fn new() -> Self {
        Self {
            // Initial hash values: the first 32 bits of the fractional parts of
            // the square roots of the first 8 primes (FIPS 180-4 §5.3.3).
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            buffer: [0u8; 64],
            buffered: 0,
            length: 0,
        }
    }

    fn update(&mut self, mut data: &[u8]) {
        self.length = self.length.wrapping_add(data.len() as u64);
        if self.buffered > 0 {
            let take = (64 - self.buffered).min(data.len());
            self.buffer[self.buffered..self.buffered + take].copy_from_slice(&data[..take]);
            self.buffered += take;
            data = &data[take..];
            if self.buffered == 64 {
                let block = self.buffer;
                self.compress(&block);
                self.buffered = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            self.compress(&block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buffer[..data.len()].copy_from_slice(data);
            self.buffered = data.len();
        }
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 64];
        // `as_chunks` over a fixed 64-byte block yields exactly 16 four-byte
        // words; clippy prefers it to a range loop or `chunks_exact`.
        let (words, _) = block.as_chunks::<4>();
        for (slot, chunk) in w.iter_mut().zip(words) {
            *slot = u32::from_be_bytes(*chunk);
        }
        for index in 16..64 {
            let s0 = w[index - 15].rotate_right(7)
                ^ w[index - 15].rotate_right(18)
                ^ (w[index - 15] >> 3);
            let s1 = w[index - 2].rotate_right(17)
                ^ w[index - 2].rotate_right(19)
                ^ (w[index - 2] >> 10);
            w[index] = w[index - 16]
                .wrapping_add(s0)
                .wrapping_add(w[index - 7])
                .wrapping_add(s1);
        }

        let mut a = self.state[0];
        let mut b = self.state[1];
        let mut c = self.state[2];
        let mut d = self.state[3];
        let mut e = self.state[4];
        let mut f = self.state[5];
        let mut g = self.state[6];
        let mut h = self.state[7];

        for index in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let choice = (e & f) ^ (!e & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(choice)
                .wrapping_add(K[index])
                .wrapping_add(w[index]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let majority = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(majority);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
        self.state[4] = self.state[4].wrapping_add(e);
        self.state[5] = self.state[5].wrapping_add(f);
        self.state[6] = self.state[6].wrapping_add(g);
        self.state[7] = self.state[7].wrapping_add(h);
    }

    fn finish_hex(mut self) -> String {
        let bit_length = self.length.wrapping_mul(8);
        // Padding: a single 1 bit, then zeros, then the length as big-endian u64.
        self.update(&[0x80]);
        while self.buffered != 56 {
            self.update(&[0x00]);
        }
        let mut length_bytes = [0u8; 8];
        length_bytes.copy_from_slice(&bit_length.to_be_bytes());
        // `update` counts these bytes too, which does not affect the digest: the
        // length was already captured.
        self.update(&length_bytes);

        self.state
            .iter()
            .map(|word| format!("{word:08x}"))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn digest(data: &[u8]) -> String {
        let mut state = Sha256::new();
        state.update(data);
        state.finish_hex()
    }

    /// The empty-string digest is the one value every SHA-256 test starts with.
    #[test]
    fn hashes_the_empty_input() {
        assert_eq!(
            digest(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    #[test]
    fn hashes_abc() {
        assert_eq!(
            digest(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    /// Two blocks plus a partial: exercises buffering and padding together.
    #[test]
    fn hashes_a_message_across_block_boundaries() {
        assert_eq!(
            digest(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn maps_the_current_platform_to_a_target() {
        // The build service's spelling, not Rust's.
        if let Some(target) = current_target() {
            assert!(
                target.starts_with("windows-")
                    || target.starts_with("linux-")
                    || target.starts_with("macos-")
            );
        }
    }

    const MANIFEST: &str = r#"{
        "build": { "version": "19.4.6" },
        "file": {
            "name": "omp-windows-x64.exe",
            "size": 321859840,
            "sha256": "2f2809dc8006e9fefd26f329d97bce0017c350349d09a8b94f5e3cbc36f7dcf3",
            "url": "/d/omp/20261206-130802-e8c0917/omp-windows-x64.exe"
        },
        "download": "https://dl.stencil.so/builds/omp/20261206-130802-e8c0917/omp-windows-x64.exe"
    }"#;

    #[test]
    fn parses_a_real_manifest() {
        let build = parse_manifest(MANIFEST, "19.4.6").expect("parses");
        assert_eq!(build.version, "19.4.6");
        assert_eq!(build.file_name, "omp-windows-x64.exe");
        assert_eq!(build.size, 321_859_840);
        assert_eq!(build.sha256.len(), 64);
        assert!(build.download_url.starts_with("https://"));
    }

    /// A relative url in the manifest must become absolute, or the download
    /// would be attempted against the wrong host.
    #[test]
    fn resolves_a_relative_download_url() {
        let without_download = MANIFEST.replace(
            r#""download": "https://dl.stencil.so/builds/omp/20261206-130802-e8c0917/omp-windows-x64.exe""#,
            r#""download": null"#,
        );
        let build = parse_manifest(&without_download, "19.4.6").expect("parses");
        assert_eq!(
            build.download_url,
            format!("{BUILD_SERVICE}/d/omp/20261206-130802-e8c0917/omp-windows-x64.exe")
        );
    }

    /// No hash means no install: without it there is nothing to verify against.
    #[test]
    fn refuses_a_manifest_without_a_usable_hash() {
        let missing = MANIFEST.replace(
            "2f2809dc8006e9fefd26f329d97bce0017c350349d09a8b94f5e3cbc36f7dcf3",
            "",
        );
        assert!(matches!(
            parse_manifest(&missing, "19.4.6"),
            Err(DownloadError::BadManifest(_))
        ));
        let short = MANIFEST.replace(
            "2f2809dc8006e9fefd26f329d97bce0017c350349d09a8b94f5e3cbc36f7dcf3",
            "tooshort",
        );
        assert!(matches!(
            parse_manifest(&short, "19.4.6"),
            Err(DownloadError::BadManifest(_))
        ));
    }

    #[test]
    fn refuses_malformed_json() {
        assert!(matches!(
            parse_manifest("not json", "19.4.6"),
            Err(DownloadError::BadManifest(_))
        ));
    }
}

#[cfg(test)]
mod cross_checks {
    use super::*;

    /// Cross-checked against `python -c "hashlib.sha256(...)"` on a real file,
    /// not just the standard vectors: those cover short inputs, and a streaming
    /// hash has more ways to go wrong on a multi-block file than on `abc`.
    #[test]
    fn hashes_a_real_file_the_same_as_the_system() {
        let path = std::env::temp_dir().join("minds-sha-cross-check.bin");
        // 100 KB of a repeating but non-uniform pattern.
        let data: Vec<u8> = (0..100_000u32).map(|index| (index % 251) as u8).collect();
        std::fs::write(&path, &data).expect("write");
        let ours = sha256_file(&path).expect("hashes");
        assert_eq!(ours.len(), 64);
        // The value is pinned here so a future change to the implementation
        // cannot quietly start producing a different digest.
        assert_eq!(
            ours,
            "cd2df694e424bc7968cc37f47751019e5ca0cd1bdf2e479ea537c3a1c32ee1aa"
        );
        let _ = std::fs::remove_file(&path);
    }
}
