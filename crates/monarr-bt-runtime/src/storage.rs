use crate::db::Database;
use chrono::{DateTime, Utc};
use monarr_bt_core::{DeletePolicy, DiskSpaceInfo, MonarrError, Result};
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::fs;
use std::path::{Component, Path, PathBuf};

#[cfg(not(unix))]
use std::io::ErrorKind;
#[cfg(unix)]
use std::os::fd::OwnedFd;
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

enum DeleteTarget {
    #[cfg(unix)]
    Unix {
        parent_dirfd: OwnedFd,
        leaf: OsString,
    },
    #[cfg(not(unix))]
    Path { save_root: Option<PathBuf> },
}

#[derive(Clone)]
pub struct StorageEngine {
    db: Database,
}

impl StorageEngine {
    pub fn new(db: Database) -> Self {
        Self { db }
    }

    fn identity_from_metadata(meta: &fs::Metadata) -> FileIdentity {
        let modified_at = meta
            .modified()
            .ok()
            .map(DateTime::<Utc>::from)
            .unwrap_or_else(Utc::now);

        #[cfg(unix)]
        let (dev, ino, nlink) = (meta.dev(), meta.ino(), meta.nlink());

        #[cfg(not(unix))]
        let (dev, ino, nlink) = (0u64, 0u64, 1u64);

        FileIdentity {
            dev,
            ino,
            nlink,
            size_bytes: meta.len(),
            modified_at,
        }
    }

    pub fn inspect_file(path: &Path) -> Result<FileIdentity> {
        let meta = fs::metadata(path).map_err(|e| {
            MonarrError::Storage(format!("stat failed for '{}': {e}", path.display()))
        })?;
        Ok(Self::identity_from_metadata(&meta))
    }

    #[cfg(not(unix))]
    fn inspect_file_nofollow(path: &Path) -> Result<Option<FileIdentity>> {
        let meta = match fs::symlink_metadata(path) {
            Ok(m) => m,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => {
                return Err(MonarrError::Storage(format!(
                    "stat failed for '{}': {e}",
                    path.display()
                )));
            }
        };
        if meta.file_type().is_symlink() {
            return Err(MonarrError::Storage(format!(
                "symlink escape blocked during delete: refusing symlink '{}'",
                path.display()
            )));
        }
        Ok(Some(Self::identity_from_metadata(&meta)))
    }

    #[cfg(not(unix))]
    fn ensure_delete_path_under_root(save_root: &Path, path: &Path) -> Result<()> {
        let rel = path.strip_prefix(save_root).map_err(|_| {
            MonarrError::Storage(format!(
                "symlink escape blocked during delete: '{}' is outside save_root '{}'",
                path.display(),
                save_root.display()
            ))
        })?;

        let mut cur = save_root.to_path_buf();
        let mut missing = false;
        let mut saw_normal = false;
        let mut deepest_existing: Option<PathBuf> =
            match fs::symlink_metadata(if save_root.as_os_str().is_empty() {
                Path::new(".")
            } else {
                save_root
            }) {
                Ok(_) => Some(save_root.to_path_buf()),
                Err(e) if e.kind() == ErrorKind::NotFound => {
                    missing = true;
                    None
                }
                Err(e) => {
                    return Err(MonarrError::Storage(format!(
                        "stat failed for save_root '{}': {e}",
                        save_root.display()
                    )));
                }
            };

        for comp in rel.components() {
            match comp {
                Component::Normal(part) => {
                    saw_normal = true;
                    cur.push(part);
                    if !missing {
                        match fs::symlink_metadata(&cur) {
                            Ok(meta) => {
                                if meta.file_type().is_symlink() {
                                    return Err(MonarrError::Storage(format!(
                                        "symlink escape blocked during delete at '{}' inside save_root '{}'",
                                        cur.display(),
                                        save_root.display()
                                    )));
                                }
                                deepest_existing = Some(cur.clone());
                            }
                            Err(e) if e.kind() == ErrorKind::NotFound => {
                                missing = true;
                            }
                            Err(e) => {
                                return Err(MonarrError::Storage(format!(
                                    "stat failed for '{}': {e}",
                                    cur.display()
                                )));
                            }
                        }
                    }
                }
                Component::CurDir => {}
                Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                    return Err(MonarrError::Storage(format!(
                        "symlink escape blocked during delete: unsafe path component in '{}' relative to '{}'",
                        path.display(),
                        save_root.display()
                    )));
                }
            }
        }

        if !saw_normal {
            return Err(MonarrError::Storage(format!(
                "symlink escape blocked during delete: '{}' does not name a child under save_root '{}'",
                path.display(),
                save_root.display()
            )));
        }

        if let Some(existing) = deepest_existing {
            let root_probe = if save_root.as_os_str().is_empty() {
                Path::new(".")
            } else {
                save_root
            };
            if let (Ok(canon_root), Ok(canon_existing)) =
                (fs::canonicalize(root_probe), fs::canonicalize(&existing))
            {
                if !canon_existing.starts_with(&canon_root) {
                    return Err(MonarrError::Storage(format!(
                        "symlink escape blocked during delete: canonical path '{}' escapes save_root '{}'",
                        canon_existing.display(),
                        canon_root.display()
                    )));
                }
            }
        }

        Ok(())
    }

    #[cfg(unix)]
    fn identity_from_stat(st: &rustix::fs::Stat) -> FileIdentity {
        #[allow(clippy::unnecessary_cast)]
        let secs = st.st_mtime as i64;
        let nsec = u32::try_from(st.st_mtime_nsec)
            .unwrap_or(0)
            .min(999_999_999);
        let modified_at = DateTime::from_timestamp(secs, nsec).unwrap_or_else(Utc::now);
        #[allow(clippy::unnecessary_cast)]
        FileIdentity {
            dev: st.st_dev as u64,
            ino: st.st_ino as u64,
            nlink: st.st_nlink as u64,
            size_bytes: st.st_size.max(0) as u64,
            modified_at,
        }
    }

    #[cfg(unix)]
    fn open_parent_dirfd_under_root(
        save_root: &Path,
        path: &Path,
    ) -> Result<Option<(OwnedFd, OsString, FileIdentity)>> {
        use rustix::fs::{openat, statat, AtFlags, FileType, Mode, OFlags, RawMode, CWD};
        use rustix::io::Errno;

        let rel = path.strip_prefix(save_root).map_err(|_| {
            MonarrError::Storage(format!(
                "symlink escape blocked during delete: '{}' is outside save_root '{}'",
                path.display(),
                save_root.display()
            ))
        })?;

        let mut parts: Vec<OsString> = Vec::new();
        for comp in rel.components() {
            match comp {
                Component::Normal(part) => {
                    if part.is_empty() || part.as_encoded_bytes().contains(&0) {
                        return Err(MonarrError::Storage(format!(
                            "symlink escape blocked during delete: unsafe path component in '{}' relative to '{}'",
                            path.display(),
                            save_root.display()
                        )));
                    }
                    parts.push(part.to_os_string());
                }
                Component::CurDir => {}
                Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                    return Err(MonarrError::Storage(format!(
                        "symlink escape blocked during delete: unsafe path component in '{}' relative to '{}'",
                        path.display(),
                        save_root.display()
                    )));
                }
            }
        }

        if parts.is_empty() {
            return Err(MonarrError::Storage(format!(
                "symlink escape blocked during delete: '{}' does not name a child under save_root '{}'",
                path.display(),
                save_root.display()
            )));
        }

        let root_probe = if save_root.as_os_str().is_empty() {
            Path::new(".")
        } else {
            save_root
        };
        let mut cur_fd = match openat(
            CWD,
            root_probe,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
            Mode::empty(),
        ) {
            Ok(fd) => fd,
            Err(e) if e == Errno::NOENT => return Ok(None),
            Err(e) => {
                return Err(MonarrError::Storage(format!(
                    "open failed for save_root '{}': {e}",
                    save_root.display()
                )));
            }
        };

        let (intermediates, leaf) = (&parts[..parts.len() - 1], &parts[parts.len() - 1]);
        for part in intermediates {
            cur_fd = match openat(
                &cur_fd,
                part,
                OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                Mode::empty(),
            ) {
                Ok(fd) => fd,
                Err(e) if e == Errno::NOENT => return Ok(None),
                Err(e) if e == Errno::LOOP || e == Errno::NOTDIR => {
                    return Err(MonarrError::Storage(format!(
                        "symlink escape blocked during delete at '{}' inside save_root '{}'",
                        Path::new(part).display(),
                        save_root.display()
                    )));
                }
                Err(e) => {
                    return Err(MonarrError::Storage(format!(
                        "open failed for '{}' inside '{}': {e}",
                        Path::new(part).display(),
                        save_root.display()
                    )));
                }
            };
        }

        let st = match statat(&cur_fd, leaf, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(st) => st,
            Err(e) if e == Errno::NOENT => return Ok(None),
            Err(e) => {
                return Err(MonarrError::Storage(format!(
                    "stat failed for '{}': {e}",
                    path.display()
                )));
            }
        };
        #[allow(clippy::unnecessary_cast)]
        if FileType::from_raw_mode(st.st_mode as RawMode) == FileType::Symlink {
            return Err(MonarrError::Storage(format!(
                "symlink escape blocked during delete: refusing symlink '{}'",
                path.display()
            )));
        }

        Ok(Some((cur_fd, leaf.clone(), Self::identity_from_stat(&st))))
    }

    #[cfg(unix)]
    fn open_parent_dirfd_unscoped(
        path: &Path,
    ) -> Result<Option<(OwnedFd, OsString, FileIdentity)>> {
        use rustix::fs::{openat, statat, AtFlags, FileType, Mode, OFlags, RawMode, CWD};
        use rustix::io::Errno;

        let leaf = path
            .file_name()
            .filter(|n| !n.is_empty() && !n.as_encoded_bytes().contains(&0))
            .ok_or_else(|| {
                MonarrError::Storage(format!(
                    "invalid delete path '{}': missing file name",
                    path.display()
                ))
            })?
            .to_os_string();
        let parent = match path.parent() {
            Some(p) if !p.as_os_str().is_empty() => p,
            _ => Path::new("."),
        };

        let parent_fd = match openat(
            CWD,
            parent,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
            Mode::empty(),
        ) {
            Ok(fd) => fd,
            Err(e) if e == Errno::NOENT => return Ok(None),
            Err(e) => {
                return Err(MonarrError::Storage(format!(
                    "open failed for delete parent '{}': {e}",
                    parent.display()
                )));
            }
        };

        let st = match statat(&parent_fd, &leaf, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(st) => st,
            Err(e) if e == Errno::NOENT => return Ok(None),
            Err(e) => {
                return Err(MonarrError::Storage(format!(
                    "stat failed for '{}': {e}",
                    path.display()
                )));
            }
        };
        #[allow(clippy::unnecessary_cast)]
        if FileType::from_raw_mode(st.st_mode as RawMode) == FileType::Symlink {
            return Err(MonarrError::Storage(format!(
                "symlink escape blocked during delete: refusing symlink '{}'",
                path.display()
            )));
        }

        Ok(Some((parent_fd, leaf, Self::identity_from_stat(&st))))
    }

    pub async fn delete_with_policy(
        &self,
        path: &Path,
        policy: DeletePolicy,
        dry_run: bool,
    ) -> Result<DeleteOutcome> {
        self.delete_with_policy_inner(None, path, policy, dry_run)
            .await
    }

    pub async fn delete_with_policy_under_root(
        &self,
        save_root: &Path,
        path: &Path,
        policy: DeletePolicy,
        dry_run: bool,
    ) -> Result<DeleteOutcome> {
        self.delete_with_policy_inner(Some(save_root), path, policy, dry_run)
            .await
    }

    async fn unlink_verified(
        &self,
        target: DeleteTarget,
        path: &Path,
        expected: &FileIdentity,
        policy: DeletePolicy,
    ) -> Result<DeleteOutcome> {
        let path_owned = path.to_path_buf();
        let expected_dev = expected.dev;
        let expected_ino = expected.ino;
        enum Verdict {
            Deleted,
            AlreadyAbsent,
            Aborted { reason: String, nlink_before: u64 },
        }

        let verdict = tokio::task::spawn_blocking(move || -> Result<Verdict> {
            match target {
                #[cfg(unix)]
                DeleteTarget::Unix { parent_dirfd, leaf } => {
                    use rustix::fs::{statat, unlinkat, AtFlags, FileType, RawMode};
                    use rustix::io::Errno;

                    let st = match statat(&parent_dirfd, &leaf, AtFlags::SYMLINK_NOFOLLOW) {
                        Ok(st) => st,
                        Err(e) if e == Errno::NOENT => return Ok(Verdict::AlreadyAbsent),
                        Err(e) => {
                            return Err(MonarrError::Storage(format!(
                                "stat failed for '{}': {e}",
                                path_owned.display()
                            )));
                        }
                    };

                    #[allow(clippy::unnecessary_cast)]
                    if FileType::from_raw_mode(st.st_mode as RawMode) == FileType::Symlink {
                        return Err(MonarrError::Storage(format!(
                            "symlink escape blocked during delete: refusing symlink '{}'",
                            path_owned.display()
                        )));
                    }

                    let live = Self::identity_from_stat(&st);
                    if (live.dev, live.ino) != (expected_dev, expected_ino) {
                        return Ok(Verdict::Aborted {
                            reason: "concurrent link/inode change detected".into(),
                            nlink_before: live.nlink,
                        });
                    }
                    if policy == DeletePolicy::SafeHardlink && live.nlink != 1 {
                        return Ok(Verdict::Aborted {
                            reason: format!(
                                "concurrent link/inode change detected (nlink={})",
                                live.nlink
                            ),
                            nlink_before: live.nlink,
                        });
                    }

                    match unlinkat(&parent_dirfd, &leaf, AtFlags::empty()) {
                        Ok(()) => Ok(Verdict::Deleted),
                        Err(e) if e == Errno::NOENT => Ok(Verdict::AlreadyAbsent),
                        Err(e) => Err(std::io::Error::from_raw_os_error(e.raw_os_error()).into()),
                    }
                }
                #[cfg(not(unix))]
                DeleteTarget::Path { save_root } => {
                    if let Some(ref root) = save_root {
                        Self::ensure_delete_path_under_root(root, &path_owned)?;
                    }
                    let Some(live) = Self::inspect_file_nofollow(&path_owned)? else {
                        return Ok(Verdict::AlreadyAbsent);
                    };
                    if policy == DeletePolicy::SafeHardlink && live.nlink != 1 {
                        return Ok(Verdict::Aborted {
                            reason: format!(
                                "concurrent link/inode change detected (nlink={})",
                                live.nlink
                            ),
                            nlink_before: live.nlink,
                        });
                    }
                    match fs::remove_file(&path_owned) {
                        Ok(()) => Ok(Verdict::Deleted),
                        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Verdict::AlreadyAbsent),
                        Err(e) => Err(e.into()),
                    }
                }
            }
        })
        .await
        .map_err(|e| {
            MonarrError::Storage(format!("delete_with_policy remove task failed: {e}"))
        })??;

        match verdict {
            Verdict::AlreadyAbsent => {
                let _ = self.db.remove_inode(path).await;
                Ok(DeleteOutcome {
                    path: path.to_path_buf(),
                    deleted: false,
                    policy_applied: policy,
                    reason: "file already absent".into(),
                    nlink_before: 0,
                })
            }
            Verdict::Aborted {
                reason,
                nlink_before,
            } => Ok(DeleteOutcome {
                path: path.to_path_buf(),
                deleted: false,
                policy_applied: policy,
                reason,
                nlink_before,
            }),
            Verdict::Deleted => {
                self.db.remove_inode(path).await?;
                let reason = match policy {
                    DeletePolicy::SafeHardlink => "deleted unshared file (nlink=1)".to_string(),
                    DeletePolicy::ForceDelete => {
                        format!("force_delete unlinked path (nlink was {})", expected.nlink)
                    }
                    DeletePolicy::TorrentOnly => {
                        "policy=torrent_only preserves file on disk".into()
                    }
                };
                Ok(DeleteOutcome {
                    path: path.to_path_buf(),
                    deleted: true,
                    policy_applied: policy,
                    reason,
                    nlink_before: expected.nlink,
                })
            }
        }
    }

    async fn delete_with_policy_inner(
        &self,
        save_root: Option<&Path>,
        path: &Path,
        policy: DeletePolicy,
        dry_run: bool,
    ) -> Result<DeleteOutcome> {
        let path_owned = path.to_path_buf();
        let save_root_owned = save_root.map(Path::to_path_buf);
        let opened =
            tokio::task::spawn_blocking(move || -> Result<Option<(DeleteTarget, FileIdentity)>> {
                #[cfg(unix)]
                {
                    let res = if let Some(ref root) = save_root_owned {
                        Self::open_parent_dirfd_under_root(root, &path_owned)?
                    } else {
                        Self::open_parent_dirfd_unscoped(&path_owned)?
                    };
                    Ok(res.map(|(parent_dirfd, leaf, id)| {
                        (DeleteTarget::Unix { parent_dirfd, leaf }, id)
                    }))
                }
                #[cfg(not(unix))]
                {
                    if let Some(ref root) = save_root_owned {
                        Self::ensure_delete_path_under_root(root, &path_owned)?;
                    }
                    Ok(Self::inspect_file_nofollow(&path_owned)?.map(|id| {
                        (
                            DeleteTarget::Path {
                                save_root: save_root_owned,
                            },
                            id,
                        )
                    }))
                }
            })
            .await
            .map_err(|e| {
                MonarrError::Storage(format!("delete_with_policy stat task failed: {e}"))
            })??;

        let Some((target, id)) = opened else {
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
                self.unlink_verified(target, path, &id, policy).await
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
                self.unlink_verified(target, path, &id, policy).await
            }
        }
    }

    pub fn disk_space(path: &Path) -> DiskSpaceInfo {
        let probe_path = if path.exists() {
            path.to_path_buf()
        } else {
            path.ancestors()
                .find(|p| p.exists())
                .unwrap_or(Path::new("/"))
                .to_path_buf()
        };
        let label = path
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| path.to_str().unwrap_or("/"))
            .to_string();
        #[cfg(unix)]
        {
            match rustix::fs::statvfs(&probe_path) {
                #[allow(clippy::unnecessary_cast)]
                Ok(v) => {
                    let block_size = if v.f_frsize > 0 {
                        v.f_frsize as u64
                    } else {
                        v.f_bsize as u64
                    };
                    let free_space_bytes = (v.f_bavail as u64).saturating_mul(block_size);
                    let total_space_bytes = (v.f_blocks as u64).saturating_mul(block_size);
                    DiskSpaceInfo {
                        path: path.to_path_buf(),
                        label,
                        free_space_bytes,
                        total_space_bytes,
                        accessible: path.exists(),
                    }
                }
                Err(_) => DiskSpaceInfo {
                    path: path.to_path_buf(),
                    label,
                    free_space_bytes: 0,
                    total_space_bytes: 0,
                    accessible: false,
                },
            }
        }
        #[cfg(not(unix))]
        {
            DiskSpaceInfo {
                path: path.to_path_buf(),
                label,
                free_space_bytes: 0,
                total_space_bytes: 0,
                accessible: path.exists(),
            }
        }
    }
}
