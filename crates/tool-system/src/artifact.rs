//! Artifacts — binary or large content that should not be inlined in tool results.
//!
//! Screenshots, resized images, generated PDFs, and large text outputs are stored
//! as artifacts. The tool result references them by id; the UI can preview or
//! download them. This keeps the model context small and the wire protocol clean.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// A reference to a binary or large file produced by a tool.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Artifact {
    /// Unique identifier for this artifact.
    pub id: String,
    /// Human-readable filename.
    pub name: String,
    /// MIME type, e.g. "image/png", "application/pdf".
    pub mime_type: String,
    /// Size in bytes.
    pub size: usize,
    /// Absolute path to the artifact file on disk.
    pub path: PathBuf,
    /// When the artifact was created.
    pub created_at: DateTime<Utc>,
}

/// Manages artifact storage in temporary and permanent directories.
///
/// Temporary artifacts are cleaned up periodically; permanent artifacts survive
/// until explicitly deleted. Tools that produce artifacts should decide which
/// category applies based on whether the user is likely to want the file later.
pub struct ArtifactStore {
    temp_dir: PathBuf,
    permanent_dir: PathBuf,
}

impl ArtifactStore {
    /// Create a new store with the given directories.
    ///
    /// The directories are created lazily on first use.
    pub fn new(temp_dir: PathBuf, permanent_dir: PathBuf) -> Self {
        Self {
            temp_dir,
            permanent_dir,
        }
    }

    /// Store raw bytes as a temporary artifact.
    pub fn create_temp(
        &self,
        name: &str,
        mime_type: &str,
        data: &[u8],
    ) -> Result<Artifact, ArtifactError> {
        self.create(name, mime_type, data, &self.temp_dir)
    }

    /// Store raw bytes as a permanent artifact.
    pub fn create_permanent(
        &self,
        name: &str,
        mime_type: &str,
        data: &[u8],
    ) -> Result<Artifact, ArtifactError> {
        self.create(name, mime_type, data, &self.permanent_dir)
    }

    /// Store a file as an artifact by copying it.
    pub fn create_from_path(
        &self,
        name: &str,
        mime_type: &str,
        source: &Path,
        permanent: bool,
    ) -> Result<Artifact, ArtifactError> {
        let data = fs::read(source).map_err(|e| ArtifactError::Io(e.to_string()))?;
        if permanent {
            self.create_permanent(name, mime_type, &data)
        } else {
            self.create_temp(name, mime_type, &data)
        }
    }

    fn create(
        &self,
        name: &str,
        mime_type: &str,
        data: &[u8],
        base_dir: &Path,
    ) -> Result<Artifact, ArtifactError> {
        fs::create_dir_all(base_dir).map_err(|e| ArtifactError::Io(e.to_string()))?;

        let id = Uuid::new_v4().to_string();
        let extension = mime_to_extension(mime_type);
        // The display name is caller-supplied and may contain path separators;
        // only its final component may reach the filesystem.
        let safe_name = name
            .rsplit(['/', '\\'])
            .next()
            .filter(|part| !part.is_empty() && *part != "." && *part != "..")
            .unwrap_or("artifact");
        let filename = if extension.is_empty() {
            format!("{id}-{safe_name}")
        } else {
            format!("{id}-{safe_name}.{extension}")
        };
        let path = base_dir.join(&filename);

        let mut file = fs::File::create(&path).map_err(|e| ArtifactError::Io(e.to_string()))?;
        file.write_all(data)
            .map_err(|e| ArtifactError::Io(e.to_string()))?;

        Ok(Artifact {
            id,
            name: name.to_string(),
            mime_type: mime_type.to_string(),
            size: data.len(),
            path,
            created_at: Utc::now(),
        })
    }

    /// Remove an artifact by id, searching both directories.
    pub fn remove(&self, id: &str) -> Result<(), ArtifactError> {
        for dir in [&self.temp_dir, &self.permanent_dir] {
            if let Ok(entries) = fs::read_dir(dir) {
                for entry in entries.flatten() {
                    if entry.file_name().to_string_lossy().starts_with(id) {
                        fs::remove_file(entry.path())
                            .map_err(|e| ArtifactError::Io(e.to_string()))?;
                        return Ok(());
                    }
                }
            }
        }
        Err(ArtifactError::NotFound(id.to_string()))
    }

    /// Clean up temporary artifacts older than the given duration.
    ///
    /// Returns the number of artifacts removed.
    pub fn cleanup_temp(&self, older_than: std::time::Duration) -> Result<usize, ArtifactError> {
        let cutoff = Utc::now() - chrono::Duration::from_std(older_than).unwrap();
        let mut removed = 0;

        if let Ok(entries) = fs::read_dir(&self.temp_dir) {
            for entry in entries.flatten() {
                if let Ok(metadata) = entry.metadata()
                    && let Ok(modified) = metadata.modified()
                {
                    let modified_dt: DateTime<Utc> = modified.into();
                    if modified_dt < cutoff {
                        let _ = fs::remove_file(entry.path());
                        removed += 1;
                    }
                }
            }
        }

        Ok(removed)
    }

    pub fn temp_dir(&self) -> &Path {
        &self.temp_dir
    }

    pub fn permanent_dir(&self) -> &Path {
        &self.permanent_dir
    }
}

/// Errors that can occur during artifact operations.
#[derive(Debug, thiserror::Error)]
pub enum ArtifactError {
    #[error("I/O error: {0}")]
    Io(String),
    #[error("artifact not found: {0}")]
    NotFound(String),
}

/// Map a MIME type to a file extension.
fn mime_to_extension(mime: &str) -> &'static str {
    match mime {
        "image/png" => "png",
        "image/jpeg" | "image/jpg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/svg+xml" => "svg",
        "application/pdf" => "pdf",
        "text/plain" => "txt",
        "text/html" => "html",
        "text/markdown" => "md",
        "application/json" => "json",
        "application/zip" => "zip",
        "audio/mpeg" => "mp3",
        "audio/wav" => "wav",
        "video/mp4" => "mp4",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_store() -> (ArtifactStore, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let temp = dir.path().join("temp");
        let perm = dir.path().join("permanent");
        (ArtifactStore::new(temp, perm), dir)
    }

    #[test]
    fn create_temp_artifact() {
        let (store, _dir) = temp_store();
        let artifact = store
            .create_temp("test.png", "image/png", b"fake png data")
            .unwrap();

        assert_eq!(artifact.name, "test.png");
        assert_eq!(artifact.mime_type, "image/png");
        assert_eq!(artifact.size, 13);
        assert!(artifact.path.exists());
        assert!(artifact.path.to_string_lossy().contains("temp"));
    }

    #[test]
    fn create_permanent_artifact() {
        let (store, _dir) = temp_store();
        let artifact = store
            .create_permanent("report.pdf", "application/pdf", b"fake pdf")
            .unwrap();

        assert!(artifact.path.exists());
        assert!(artifact.path.to_string_lossy().contains("permanent"));
    }

    #[test]
    fn remove_artifact() {
        let (store, _dir) = temp_store();
        let artifact = store
            .create_temp("test.txt", "text/plain", b"hello")
            .unwrap();

        assert!(artifact.path.exists());
        store.remove(&artifact.id).unwrap();
        assert!(!artifact.path.exists());
    }

    #[test]
    fn remove_nonexistent_artifact_fails() {
        let (store, _dir) = temp_store();
        assert!(store.remove("nonexistent").is_err());
    }

    #[test]
    fn mime_to_extension_maps_correctly() {
        assert_eq!(mime_to_extension("image/png"), "png");
        assert_eq!(mime_to_extension("application/pdf"), "pdf");
        assert_eq!(mime_to_extension("unknown/type"), "");
    }
}
