use crate::types::{ModuleId, ModuleState, TransferBackendKind};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use tokio::sync::broadcast;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MonarrEvent {
    ModuleStateChanged {
        module: ModuleId,
        state: ModuleState,
        detail: Option<String>,
        at: DateTime<Utc>,
    },
    TransferAdded {
        info_hash: String,
        name: String,
        backend: TransferBackendKind,
        at: DateTime<Utc>,
    },
    TransferCompleted {
        info_hash: String,
        name: String,
        backend: TransferBackendKind,
        save_path: PathBuf,
        at: DateTime<Utc>,
    },
    TransferShareLimitReached {
        info_hash: String,
        name: String,
        backend: TransferBackendKind,
        reason: String,
        ratio: f64,
        seed_time_secs: u64,
        inactive_secs: u64,
        at: DateTime<Utc>,
    },
    GuardianAction {
        info_hash: String,
        action: String,
        dry_run: bool,
        reason: String,
        at: DateTime<Utc>,
    },
    ReleaseBlocklisted {
        info_hash: String,
        catalog_item_id: Option<String>,
        release_title: String,
        reason: String,
        at: DateTime<Utc>,
    },
}

const RECENT_HISTORY_CAP: usize = 64;

#[derive(Clone)]
pub struct EventBus {
    tx: broadcast::Sender<MonarrEvent>,
    recent: Arc<RwLock<VecDeque<MonarrEvent>>>,
}

impl EventBus {
    pub fn new(capacity: usize) -> Self {
        let (tx, _) = broadcast::channel(capacity.max(16));
        Self {
            tx,
            recent: Arc::new(RwLock::new(VecDeque::with_capacity(RECENT_HISTORY_CAP))),
        }
    }

    pub fn publish(&self, event: MonarrEvent) {
        if let Ok(mut buf) = self.recent.write() {
            if buf.len() >= RECENT_HISTORY_CAP {
                buf.pop_front();
            }
            buf.push_back(event.clone());
        }
        let _ = self.tx.send(event);
    }

    pub fn recent(&self, limit: usize) -> Vec<MonarrEvent> {
        if limit == 0 {
            return Vec::new();
        }
        let Ok(buf) = self.recent.read() else {
            return Vec::new();
        };
        buf.iter().rev().take(limit).cloned().collect()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<MonarrEvent> {
        self.tx.subscribe()
    }
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new(1024)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_history_is_newest_first_and_bounded() {
        let bus = EventBus::default();
        for idx in 0..(RECENT_HISTORY_CAP + 8) {
            bus.publish(MonarrEvent::TransferAdded {
                info_hash: format!("{idx:040x}"),
                name: format!("torrent-{idx}"),
                backend: TransferBackendKind::NativeBt,
                at: Utc::now(),
            });
        }
        let all = bus.recent(100);
        assert_eq!(all.len(), RECENT_HISTORY_CAP);
        assert_eq!(bus.recent(5).len(), 5);
        assert!(bus.recent(0).is_empty());
    }
}
