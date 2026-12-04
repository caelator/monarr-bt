use crate::core_types::{DeletePolicy, MonarrError, Result};
use crate::db::Database;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[cfg(unix)]
use std::os::unix::fs::MetadataExt;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileIdentity {
    pub dev: u64,
    pub ino: u64,
    pub nlink: u64,
    pub size_bytes: u64,
    pub modified_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteOutcome {
    pub path: PathBuf,
    pub deleted: bool,
    pub policy_applied: DeletePolicy,
    pub reason: String,
    pub nlink_before: u64,
}

#[derive(Clone)]
pub struct StorageEngine {
    db: Database,
}

impl StorageEngine {
    pub fn new(db: Database) -> Self {
        Self { db }
    }

    pub fn inspect_file(path: &Path) -> Result<FileIdentity> {
        let meta = fs::metadata(path).map_err(|e| {
            MonarrError::Storage(format!("stat failed for '{}': {e}", path.display()))
        })?;
        let modified_at = meta
            .modified()
            .ok()
            .map(DateTime::<Utc>::from)
            .unwrap_or_else(Utc::now);

        #[cfg(unix)]
        let (dev, ino, nlink) = (meta.dev(), meta.ino(), meta.nlink());

        #[cfg(not(unix))]
        let (dev, ino, nlink) = (0u64, 0u64, 1u64);

        Ok(FileIdentity {
            dev,
            ino,
            nlink,
            size_bytes: meta.len(),
            modified_at,
        })
    }

    /// Evaluate and execute file deletion according to the operator's `DeletePolicy`.
    /// Under `SafeHardlink`, refuses to unlink files that share an inode (`nlink > 1`)
    /// or are referenced by multiple DB records.
    pub async fn delete_with_policy(
        &self,
        path: &Path,
        policy: DeletePolicy,
        dry_run: bool,
    ) -> Result<DeleteOutcome> {
        let path_owned = path.to_path_buf();
        let id_opt = tokio::task::spawn_blocking(move || -> Result<Option<FileIdentity>> {
            if !path_owned.exists() {
                return Ok(None);
            }
            Self::inspect_file(&path_owned).map(Some)
        })
        .await
        .map_err(|e| MonarrError::Storage(format!("delete_with_policy stat task failed: {e}")))??;

        let Some(id) = id_opt else {
            let _ = self.db.remove_inode(path).await;
            return Ok(DeleteOutcome {
                path: path.to_path_buf(),
                deleted: false,
                policy_applied: policy,
                reason: "file already absent".into(),
                nlink_before: 0,
            });
        };

        match policy {
            DeletePolicy::TorrentOnly => Ok(DeleteOutcome {
                path: path.to_path_buf(),
                deleted: false,
                policy_applied: policy,
                reason: "policy=torrent_only preserves file on disk".into(),
                nlink_before: id.nlink,
            }),
            DeletePolicy::SafeHardlink => {
                let db_siblings = if id.ino != 0 {
                    self.db.find_inodes_by_dev_ino(id.dev, id.ino).await?
                } else {
                    Vec::new()
                };
                if id.nlink > 1 || db_siblings.len() > 1 {
                    return Ok(DeleteOutcome {
                        path: path.to_path_buf(),
                        deleted: false,
                        policy_applied: policy,
                        reason: format!(
                            "protected by safe_hardlink policy (nlink={}, indexed_links={})",
                            id.nlink,
                            db_siblings.len()
                        ),
                        nlink_before: id.nlink,
                    });
                }
                if dry_run {
                    return Ok(DeleteOutcome {
                        path: path.to_path_buf(),
                        deleted: false,
                        policy_applied: policy,
                        reason: "dry_run: eligible for deletion (nlink=1)".into(),
                        nlink_before: id.nlink,
                    });
                }
                let rm_path = path.to_path_buf();
                tokio::task::spawn_blocking(move || fs::remove_file(&rm_path))
                    .await
                    .map_err(|e| {
                        MonarrError::Storage(format!("delete_with_policy remove task failed: {e}"))
                    })??;
                self.db.remove_inode(path).await?;
                Ok(DeleteOutcome {
                    path: path.to_path_buf(),
                    deleted: true,
                    policy_applied: policy,
                    reason: "deleted unshared file (nlink=1)".into(),
                    nlink_before: id.nlink,
                })
            }
            DeletePolicy::ForceDelete => {
                if dry_run {
                    return Ok(DeleteOutcome {
                        path: path.to_path_buf(),
                        deleted: false,
                        policy_applied: policy,
                        reason: format!(
                            "dry_run: force_delete would unlink path (nlink={})",
                            id.nlink
                        ),
                        nlink_before: id.nlink,
                    });
                }
                let rm_path = path.to_path_buf();
                tokio::task::spawn_blocking(move || fs::remove_file(&rm_path))
                    .await
                    .map_err(|e| {
                        MonarrError::Storage(format!("delete_with_policy remove task failed: {e}"))
                    })??;
                self.db.remove_inode(path).await?;
                Ok(DeleteOutcome {
                    path: path.to_path_buf(),
                    deleted: true,
                    policy_applied: policy,
                    reason: format!("force_delete unlinked path (nlink was {})", id.nlink),
                    nlink_before: id.nlink,
                })
            }
        }
    }
}
