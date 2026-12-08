use chrono::Utc;
use monarr_bt_core::{
    EventBus, Module, ModuleDescriptor, ModuleId, ModuleState, MonarrError, MonarrEvent, Result,
};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{Mutex as AsyncMutex, RwLock};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;
use tracing::{error, info, warn};

/// Bounded auto-restart supervision policy for long-lived daemon modules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModuleRestartPolicy {
    pub enabled: bool,
    pub max_restarts: u32,
    pub base_backoff: Duration,
    pub max_backoff: Duration,
    pub stable_reset_after: Duration,
}

impl ModuleRestartPolicy {
    pub const fn disabled() -> Self {
        Self {
            enabled: false,
            max_restarts: 0,
            base_backoff: Duration::from_secs(2),
            max_backoff: Duration::from_secs(60),
            stable_reset_after: Duration::from_secs(120),
        }
    }

    pub const fn bounded_default() -> Self {
        Self {
            enabled: true,
            max_restarts: 5,
            base_backoff: Duration::from_secs(2),
            max_backoff: Duration::from_secs(60),
            stable_reset_after: Duration::from_secs(120),
        }
    }
}

impl Default for ModuleRestartPolicy {
    fn default() -> Self {
        Self::disabled()
    }
}

struct RegisteredModule {
    module: Arc<dyn Module>,
    enabled: bool,
    state: ModuleState,
    last_error: Option<String>,
    cancel: Option<CancellationToken>,
    task: Option<JoinHandle<()>>,
    generation: u64,
    restart_policy: ModuleRestartPolicy,
}

#[inline]
fn module_bit(id: ModuleId) -> u64 {
    let idx = id as u32;
    debug_assert!(idx < 64, "ModuleId discriminant exceeds 64-bit bitset");
    1u64.checked_shl(idx).unwrap_or(0)
}

/// Manages lifecycle and runtime enable/disable toggling for registered daemon modules.
#[derive(Clone)]
pub struct ModuleRegistry {
    modules: Arc<RwLock<BTreeMap<ModuleId, RegisteredModule>>>,
    compiled_bits: Arc<AtomicU64>,
    enabled_bits: Arc<AtomicU64>,
    toggle_lock: Arc<AsyncMutex<()>>,
    events: EventBus,
    root_cancel: CancellationToken,
}

impl ModuleRegistry {
    pub fn new(events: EventBus, root_cancel: CancellationToken) -> Self {
        Self {
            modules: Arc::new(RwLock::new(BTreeMap::new())),
            compiled_bits: Arc::new(AtomicU64::new(0)),
            enabled_bits: Arc::new(AtomicU64::new(0)),
            toggle_lock: Arc::new(AsyncMutex::new(())),
            events,
            root_cancel,
        }
    }

    pub async fn register(&self, module: Arc<dyn Module>, enabled: bool) {
        self.register_with_policy(module, enabled, ModuleRestartPolicy::disabled())
            .await;
    }

    pub async fn register_with_policy(
        &self,
        module: Arc<dyn Module>,
        enabled: bool,
        restart_policy: ModuleRestartPolicy,
    ) {
        let id = module.id();
        let bit = module_bit(id);
        let state = if enabled {
            ModuleState::Starting
        } else {
            ModuleState::Disabled
        };
        let mut map = self.modules.write().await;
        map.insert(
            id,
            RegisteredModule {
                module,
                enabled,
                state,
                last_error: None,
                cancel: None,
                task: None,
                generation: 0,
                restart_policy,
            },
        );
        self.compiled_bits.fetch_or(bit, Ordering::SeqCst);
        if enabled {
            self.enabled_bits.fetch_or(bit, Ordering::SeqCst);
        } else {
            self.enabled_bits.fetch_and(!bit, Ordering::SeqCst);
        }
    }

    pub fn is_compiled_sync(&self, id: ModuleId) -> bool {
        (self.compiled_bits.load(Ordering::Acquire) & module_bit(id)) != 0
    }

    pub fn is_enabled_sync(&self, id: ModuleId) -> bool {
        (self.enabled_bits.load(Ordering::Acquire) & module_bit(id)) != 0
    }

    pub fn require_enabled(&self, id: ModuleId) -> Result<()> {
        if self.is_enabled_sync(id) {
            Ok(())
        } else if self.is_compiled_sync(id) {
            Err(MonarrError::ModuleDisabled(id))
        } else {
            Err(MonarrError::ModuleNotCompiled(id))
        }
    }

    pub fn require_any_enabled(&self, ids: &[ModuleId]) -> Result<()> {
        if ids.is_empty() {
            return Ok(());
        }
        let mut first_compiled: Option<ModuleId> = None;
        for &id in ids {
            if self.is_enabled_sync(id) {
                return Ok(());
            }
            if first_compiled.is_none() && self.is_compiled_sync(id) {
                first_compiled = Some(id);
            }
        }
        match first_compiled {
            Some(id) => Err(MonarrError::ModuleDisabled(id)),
            None => Err(MonarrError::ModuleNotCompiled(ids[0])),
        }
    }

    pub async fn is_enabled(&self, id: ModuleId) -> bool {
        self.is_enabled_sync(id)
    }

    pub async fn start_enabled(&self) {
        let ids: Vec<ModuleId> = {
            let map = self.modules.read().await;
            map.iter()
                .filter(|(_, m)| m.enabled)
                .map(|(id, _)| *id)
                .collect()
        };
        for id in ids {
            let _ = self.set_enabled(id, true).await;
        }
    }

    pub async fn set_enabled(&self, id: ModuleId, enabled: bool) -> Result<ModuleDescriptor> {
        let _toggle_guard = self.toggle_lock.lock().await;
        let bit = module_bit(id);
        let mut map = self.modules.write().await;
        let entry = map.get_mut(&id).ok_or(MonarrError::ModuleNotCompiled(id))?;

        entry.enabled = enabled;
        if enabled {
            self.enabled_bits.fetch_or(bit, Ordering::SeqCst);
            if entry.task.as_ref().is_some_and(|h| !h.is_finished()) {
                return Ok(Self::describe_entry(id, entry));
            }
            entry.generation = entry.generation.wrapping_add(1);
            let my_gen = entry.generation;
            let policy = entry.restart_policy;
            let child_cancel = self.root_cancel.child_token();
            let module = Arc::clone(&entry.module);
            let modules_ref = Arc::clone(&self.modules);
            let events = self.events.clone();
            entry.state = ModuleState::Running;
            entry.last_error = None;
            entry.cancel = Some(child_cancel.clone());

            events.publish(MonarrEvent::ModuleStateChanged {
                module: id,
                state: ModuleState::Running,
                detail: None,
                at: Utc::now(),
            });

            let handle = tokio::spawn(async move {
                let mut attempts: u32 = 0;
                loop {
                    info!(module = %id, attempt = attempts, "starting module");
                    let started_at = Instant::now();
                    let run_res = module.run(child_cancel.clone()).await;
                    let elapsed = started_at.elapsed();

                    let delay_opt = {
                        let mut m = modules_ref.write().await;
                        let Some(reg) = m.get_mut(&id) else {
                            return;
                        };
                        if reg.generation != my_gen {
                            return;
                        }

                        if child_cancel.is_cancelled() || !reg.enabled {
                            match run_res {
                                Ok(()) => {
                                    info!(module = %id, "module stopped cleanly");
                                    reg.state = if reg.enabled {
                                        ModuleState::Stopping
                                    } else {
                                        ModuleState::Disabled
                                    };
                                }
                                Err(e) => {
                                    error!(module = %id, error = %e, "module exited with error");
                                    let err_msg = e.to_string();
                                    reg.last_error = Some(err_msg.clone());
                                    if !reg.enabled {
                                        reg.state = ModuleState::Disabled;
                                    } else {
                                        reg.state = ModuleState::Failed;
                                        events.publish(MonarrEvent::ModuleStateChanged {
                                            module: id,
                                            state: ModuleState::Failed,
                                            detail: Some(err_msg),
                                            at: Utc::now(),
                                        });
                                    }
                                }
                            }
                            return;
                        }

                        if !policy.stable_reset_after.is_zero()
                            && elapsed >= policy.stable_reset_after
                        {
                            attempts = 0;
                        }

                        if policy.enabled && attempts < policy.max_restarts {
                            attempts = attempts.saturating_add(1);
                            let exp = attempts.saturating_sub(1).min(16);
                            let base = policy.base_backoff.max(Duration::from_millis(1));
                            let max_b = policy.max_backoff.max(base);
                            let delay = base.saturating_mul(1u32 << exp).min(max_b);
                            let countdown = format!(
                                "restarting in {}s (attempt {}/{})",
                                delay.as_secs(),
                                attempts,
                                policy.max_restarts
                            );
                            match &run_res {
                                Ok(()) => {
                                    warn!(module = %id, detail = %countdown, "module exited cleanly; scheduling restart");
                                    reg.last_error = None;
                                }
                                Err(e) => {
                                    error!(module = %id, error = %e, detail = %countdown, "module exited with error; scheduling restart");
                                    reg.last_error = Some(e.to_string());
                                }
                            }
                            reg.state = ModuleState::Degraded;
                            events.publish(MonarrEvent::ModuleStateChanged {
                                module: id,
                                state: ModuleState::Degraded,
                                detail: Some(countdown),
                                at: Utc::now(),
                            });
                            Some(delay)
                        } else {
                            match run_res {
                                Ok(()) => {
                                    warn!(module = %id, "module exited cleanly before cancellation; marking degraded");
                                    reg.state = ModuleState::Degraded;
                                    events.publish(MonarrEvent::ModuleStateChanged {
                                        module: id,
                                        state: ModuleState::Degraded,
                                        detail: Some(
                                            "module exited unexpectedly before cancellation"
                                                .to_string(),
                                        ),
                                        at: Utc::now(),
                                    });
                                }
                                Err(e) => {
                                    error!(module = %id, error = %e, "module exited with error");
                                    let err_msg = e.to_string();
                                    reg.state = ModuleState::Failed;
                                    reg.last_error = Some(err_msg.clone());
                                    events.publish(MonarrEvent::ModuleStateChanged {
                                        module: id,
                                        state: ModuleState::Failed,
                                        detail: Some(err_msg),
                                        at: Utc::now(),
                                    });
                                }
                            }
                            None
                        }
                    };

                    let Some(delay) = delay_opt else {
                        return;
                    };

                    tokio::select! {
                        _ = child_cancel.cancelled() => {
                            let mut m = modules_ref.write().await;
                            if let Some(reg) = m.get_mut(&id) {
                                if reg.generation == my_gen {
                                    reg.state = if reg.enabled {
                                        ModuleState::Stopping
                                    } else {
                                        ModuleState::Disabled
                                    };
                                }
                            }
                            return;
                        }
                        _ = tokio::time::sleep(delay) => {}
                    }

                    let mut m = modules_ref.write().await;
                    let Some(reg) = m.get_mut(&id) else {
                        return;
                    };
                    if reg.generation != my_gen || !reg.enabled || child_cancel.is_cancelled() {
                        if reg.generation == my_gen && !reg.enabled {
                            reg.state = ModuleState::Disabled;
                        }
                        return;
                    }
                    reg.state = ModuleState::Running;
                    reg.last_error = None;
                    events.publish(MonarrEvent::ModuleStateChanged {
                        module: id,
                        state: ModuleState::Running,
                        detail: Some(format!(
                            "restarted (attempt {attempts}/{})",
                            policy.max_restarts
                        )),
                        at: Utc::now(),
                    });
                }
            });
            entry.task = Some(handle);
        } else {
            self.enabled_bits.fetch_and(!bit, Ordering::SeqCst);
            entry.generation = entry.generation.wrapping_add(1);
            if let Some(tok) = entry.cancel.take() {
                tok.cancel();
            }
            if let Some(mut handle) = entry.task.take() {
                drop(map);
                if tokio::time::timeout(Duration::from_secs(5), &mut handle)
                    .await
                    .is_err()
                {
                    warn!(module = %id, "module did not stop within 5s timeout; aborting task");
                    handle.abort();
                    let _ = handle.await;
                }
                let mut map = self.modules.write().await;
                if let Some(entry) = map.get_mut(&id) {
                    entry.state = ModuleState::Disabled;
                    self.events.publish(MonarrEvent::ModuleStateChanged {
                        module: id,
                        state: ModuleState::Disabled,
                        detail: None,
                        at: Utc::now(),
                    });
                    return Ok(Self::describe_entry(id, entry));
                }
                return Err(MonarrError::ModuleNotCompiled(id));
            }
            entry.state = ModuleState::Disabled;
            self.events.publish(MonarrEvent::ModuleStateChanged {
                module: id,
                state: ModuleState::Disabled,
                detail: None,
                at: Utc::now(),
            });
        }

        Ok(Self::describe_entry(id, entry))
    }

    pub async fn list(&self) -> Vec<ModuleDescriptor> {
        let map = self.modules.read().await;
        ModuleId::ALL
            .iter()
            .map(|id| match map.get(id) {
                Some(entry) => Self::describe_entry(*id, entry),
                None => ModuleDescriptor {
                    id: *id,
                    display_name: id.as_str().to_string(),
                    description: "Not compiled in this binary build".to_string(),
                    compiled: false,
                    enabled: false,
                    state: ModuleState::NotCompiled,
                    last_error: None,
                },
            })
            .collect()
    }

    pub async fn shutdown_all(&self, timeout: Duration) {
        self.root_cancel.cancel();
        let _toggle_guard = self.toggle_lock.lock().await;
        self.enabled_bits.store(0, Ordering::SeqCst);
        let handles: Vec<(ModuleId, JoinHandle<()>)> = {
            let mut map = self.modules.write().await;
            map.iter_mut()
                .filter_map(|(id, reg)| {
                    reg.enabled = false;
                    reg.generation = reg.generation.wrapping_add(1);
                    reg.task.take().map(|h| (*id, h))
                })
                .collect()
        };
        let deadline = tokio::time::Instant::now() + timeout;
        for (id, mut h) in handles {
            if h.is_finished() {
                let _ = h.await;
                continue;
            }
            if tokio::time::timeout_at(deadline, &mut h).await.is_err() {
                if !h.is_finished() {
                    warn!(module = %id, "module did not finish within shutdown timeout; aborting");
                    h.abort();
                }
                let _ = h.await;
            }
        }
    }

    fn describe_entry(id: ModuleId, entry: &RegisteredModule) -> ModuleDescriptor {
        ModuleDescriptor {
            id,
            display_name: entry.module.display_name().to_string(),
            description: entry.module.description().to_string(),
            compiled: true,
            enabled: entry.enabled,
            state: entry.state,
            last_error: entry.last_error.clone(),
        }
    }
}
