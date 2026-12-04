pub mod memory {
    pub const MIB: u64 = 1024 * 1024;
    pub const DEFAULT_SOFT_RSS_BYTES: u64 = 180 * MIB;
    pub const DEFAULT_HARD_RSS_BYTES: u64 = 216 * MIB;

    /// Container cgroup memory budget detected at boot to keep steady-state + burst RSS
    /// safely inside constrained container ceilings (e.g. `--memory=256m`).
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct ContainerMemoryBudget {
        pub limit_bytes: Option<u64>,
        pub constrained_256m: bool,
        pub soft_rss_bytes: u64,
        pub hard_rss_bytes: u64,
        pub bt_in_flight_mem_budget_mib: usize,
        pub bt_write_queue_max_mib: usize,
        pub bt_read_cache_mib: usize,
        pub bt_rss_hard_ceiling_mib: usize,
        pub heavy_slot_permits: usize,
        pub medium_slot_permits: usize,
    }

    impl ContainerMemoryBudget {
        /// Detect container memory limit from Linux cgroup v2 (`/sys/fs/cgroup/memory.max`)
        /// or cgroup v1 (`/sys/fs/cgroup/memory/memory.limit_in_bytes`), falling back to
        /// unconstrained defaults on non-Linux hosts.
        pub fn detect() -> Self {
            let raw = std::fs::read_to_string("/sys/fs/cgroup/memory.max")
                .ok()
                .or_else(|| {
                    std::fs::read_to_string("/sys/fs/cgroup/memory/memory.limit_in_bytes").ok()
                });
            let limit_bytes = raw.as_deref().and_then(Self::parse_cgroup_limit_str);
            Self::from_cgroup_limit(limit_bytes)
        }

        pub fn parse_cgroup_limit_str(raw: &str) -> Option<u64> {
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("max") {
                return None;
            }
            let parsed = trimmed.parse::<u64>().ok()?;
            if parsed == 0 || parsed >= 1024 * 1024 * MIB {
                None
            } else {
                Some(parsed)
            }
        }

        pub fn from_cgroup_limit(limit_bytes: Option<u64>) -> Self {
            let constrained_256m = limit_bytes.is_some_and(|b| b <= 384 * MIB);
            let (soft_rss_bytes, hard_rss_bytes) = match limit_bytes {
                Some(limit) if limit <= 384 * MIB => {
                    let soft = (limit.saturating_mul(70) / 100).min(DEFAULT_SOFT_RSS_BYTES);
                    let hard = (limit.saturating_mul(84) / 100).min(DEFAULT_HARD_RSS_BYTES);
                    (soft.max(64 * MIB), hard.max(96 * MIB))
                }
                Some(limit) => (
                    (limit.saturating_mul(70) / 100).max(DEFAULT_SOFT_RSS_BYTES),
                    (limit.saturating_mul(84) / 100).max(DEFAULT_HARD_RSS_BYTES),
                ),
                None => (DEFAULT_SOFT_RSS_BYTES, DEFAULT_HARD_RSS_BYTES),
            };

            if constrained_256m {
                Self {
                    limit_bytes,
                    constrained_256m: true,
                    soft_rss_bytes,
                    hard_rss_bytes,
                    bt_in_flight_mem_budget_mib: 32,
                    bt_write_queue_max_mib: 24,
                    bt_read_cache_mib: 8,
                    bt_rss_hard_ceiling_mib: 200,
                    heavy_slot_permits: 1,
                    medium_slot_permits: 1,
                }
            } else {
                Self {
                    limit_bytes,
                    constrained_256m: false,
                    soft_rss_bytes,
                    hard_rss_bytes,
                    bt_in_flight_mem_budget_mib: 96,
                    bt_write_queue_max_mib: 64,
                    bt_read_cache_mib: 32,
                    bt_rss_hard_ceiling_mib: 512,
                    heavy_slot_permits: 1,
                    medium_slot_permits: 2,
                }
            }
        }
    }

    impl Default for ContainerMemoryBudget {
        fn default() -> Self {
            Self::detect()
        }
    }
}

pub mod admission {
    use super::memory::ContainerMemoryBudget;
    use crate::core_types::{MonarrError, Result};
    use serde::Serialize;
    use std::sync::Arc;
    use tokio::sync::{OwnedSemaphorePermit, Semaphore};

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum AdmissionTier {
        Heavy,
        Medium,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum AdmissionKind {
        TorrentVerify,
        DiskProbe,
    }

    impl AdmissionKind {
        pub fn tier(&self) -> AdmissionTier {
            match self {
                Self::TorrentVerify | Self::DiskProbe => AdmissionTier::Medium,
            }
        }
    }

    #[derive(Debug, Clone, Serialize)]
    pub struct AdmissionSnapshot {
        pub heavy_available: usize,
        pub medium_available: usize,
        pub torrent_verify_available: usize,
        pub disk_probe_available: usize,
    }

    #[derive(Debug)]
    pub struct AdmissionPermit {
        _tier_permit: OwnedSemaphorePermit,
        _kind_permit: Option<OwnedSemaphorePermit>,
    }

    #[derive(Clone)]
    pub struct SharedAdmissionController {
        inner: Arc<SharedAdmissionInner>,
    }

    struct SharedAdmissionInner {
        heavy: Arc<Semaphore>,
        medium: Arc<Semaphore>,
        torrent_verify: Arc<Semaphore>,
        disk_probe: Arc<Semaphore>,
    }

    impl SharedAdmissionController {
        pub fn new(budget: &ContainerMemoryBudget) -> Self {
            let heavy_permits = budget.heavy_slot_permits.max(1);
            let medium_permits = budget.medium_slot_permits.max(1);
            Self {
                inner: Arc::new(SharedAdmissionInner {
                    heavy: Arc::new(Semaphore::new(heavy_permits)),
                    medium: Arc::new(Semaphore::new(medium_permits)),
                    torrent_verify: Arc::new(Semaphore::new(medium_permits)),
                    disk_probe: Arc::new(Semaphore::new(2)),
                }),
            }
        }

        pub fn detect() -> Self {
            Self::new(&ContainerMemoryBudget::detect())
        }

        pub async fn acquire(&self, kind: AdmissionKind) -> Result<AdmissionPermit> {
            let kind_sem = self.kind_semaphore(kind);
            let kind_permit = match kind_sem {
                Some(sem) => Some(
                    sem.acquire_owned()
                        .await
                        .map_err(|_| MonarrError::Internal("kind admission semaphore closed".into()))?,
                ),
                None => None,
            };
            let tier_sem = match kind.tier() {
                AdmissionTier::Heavy => Arc::clone(&self.inner.heavy),
                AdmissionTier::Medium => Arc::clone(&self.inner.medium),
            };
            let tier_permit = tier_sem
                .acquire_owned()
                .await
                .map_err(|_| MonarrError::Internal("tier admission semaphore closed".into()))?;
            Ok(AdmissionPermit {
                _tier_permit: tier_permit,
                _kind_permit: kind_permit,
            })
        }

        pub fn try_acquire(&self, kind: AdmissionKind) -> Option<AdmissionPermit> {
            let kind_permit = match self.kind_semaphore(kind) {
                Some(sem) => Some(sem.try_acquire_owned().ok()?),
                None => None,
            };
            let tier_sem = match kind.tier() {
                AdmissionTier::Heavy => Arc::clone(&self.inner.heavy),
                AdmissionTier::Medium => Arc::clone(&self.inner.medium),
            };
            let tier_permit = tier_sem.try_acquire_owned().ok()?;
            Some(AdmissionPermit {
                _tier_permit: tier_permit,
                _kind_permit: kind_permit,
            })
        }

        pub fn snapshot(&self) -> AdmissionSnapshot {
            AdmissionSnapshot {
                heavy_available: self.inner.heavy.available_permits(),
                medium_available: self.inner.medium.available_permits(),
                torrent_verify_available: self.inner.torrent_verify.available_permits(),
                disk_probe_available: self.inner.disk_probe.available_permits(),
            }
        }

        fn kind_semaphore(&self, kind: AdmissionKind) -> Option<Arc<Semaphore>> {
            match kind {
                AdmissionKind::TorrentVerify => Some(Arc::clone(&self.inner.torrent_verify)),
                AdmissionKind::DiskProbe => Some(Arc::clone(&self.inner.disk_probe)),
            }
        }
    }

    impl Default for SharedAdmissionController {
        fn default() -> Self {
            Self::detect()
        }
    }
}
