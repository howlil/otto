use super::store::LifecycleStore;
use serde::{Deserialize, Serialize};
use std::{
    future::Future,
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use tokio::sync::{Mutex, watch};

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LifecyclePhase {
    Normal,
    EnteringRestricted,
    Restricted,
    Restoring,
    ShuttingDown,
    Failed,
}

impl LifecyclePhase {
    pub const fn allows_assistant_activity(self) -> bool {
        matches!(self, Self::Normal)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubsystemStatus {
    pub main_window_visible: bool,
    pub webview_suspended: bool,
    pub shell_hotkey_active: bool,
    pub capture_hotkeys_active: bool,
    pub foreground_hook_active: bool,
    pub mouse_trigger_hook_active: bool,
    pub quick_preview_visible: bool,
    pub otto_os_watch_paused: bool,
    pub agent_restricted: bool,
    pub automation_suspended: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LifecycleSnapshot {
    pub phase: LifecyclePhase,
    pub restricted: bool,
    pub generation: u64,
    pub transition_count: u64,
    pub reason: Option<String>,
    pub last_error: Option<String>,
    pub recovered_fail_safe: bool,
    pub subsystems: SubsystemStatus,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreAuthorization {
    pub explicit_user_confirmation: bool,
    pub expected_generation: Option<u64>,
    pub source: Option<String>,
}

pub trait LifecycleEffects: Send + Sync {
    fn enforce_restricted<'a>(&'a self) -> BoxFuture<'a, Result<SubsystemStatus, String>>;
    fn restore_normal<'a>(&'a self) -> BoxFuture<'a, Result<SubsystemStatus, String>>;
    fn shutdown_all<'a>(&'a self) -> BoxFuture<'a, Result<SubsystemStatus, String>>;
    fn observe_subsystems(&self) -> SubsystemStatus;
    fn on_snapshot_changed(&self, _snapshot: &LifecycleSnapshot) {}
}

pub struct LifecycleCoordinator {
    store: Arc<LifecycleStore>,
    restricted_gate: Arc<AtomicBool>,
    transition_lock: Arc<Mutex<()>>,
    updates: watch::Sender<LifecycleSnapshot>,
    _retain: watch::Receiver<LifecycleSnapshot>,
}

impl Clone for LifecycleCoordinator {
    fn clone(&self) -> Self {
        Self {
            store: Arc::clone(&self.store),
            restricted_gate: Arc::clone(&self.restricted_gate),
            transition_lock: Arc::clone(&self.transition_lock),
            updates: self.updates.clone(),
            _retain: self._retain.clone(),
        }
    }
}

impl LifecycleCoordinator {
    pub fn new(store: LifecycleStore) -> Self {
        let loaded = store.load();
        let initial_restricted = !loaded.initial_phase.allows_assistant_activity();
        let restricted_gate = Arc::new(AtomicBool::new(initial_restricted));
        let initial = LifecycleSnapshot {
            phase: loaded.initial_phase,
            restricted: initial_restricted,
            generation: 1,
            transition_count: 0,
            reason: loaded.reason,
            last_error: loaded.last_error,
            recovered_fail_safe: loaded.recovered_fail_safe,
            subsystems: SubsystemStatus {
                agent_restricted: initial_restricted,
                automation_suspended: initial_restricted,
                ..SubsystemStatus::default()
            },
        };
        let (updates, retain) = watch::channel(initial);
        Self {
            store: Arc::new(store),
            restricted_gate,
            transition_lock: Arc::new(Mutex::new(())),
            updates,
            _retain: retain,
        }
    }

    pub fn restricted_gate(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.restricted_gate)
    }

    pub fn is_restricted(&self) -> bool {
        self.restricted_gate.load(Ordering::SeqCst)
    }

    pub fn snapshot(&self) -> LifecycleSnapshot {
        self.updates.borrow().clone()
    }

    pub fn snapshot_with_observed(&self, effects: &dyn LifecycleEffects) -> LifecycleSnapshot {
        let mut snap = self.snapshot();
        snap.subsystems = effects.observe_subsystems();
        snap
    }

    pub async fn enter_restricted(
        &self,
        reason: Option<String>,
        effects: &dyn LifecycleEffects,
    ) -> Result<LifecycleSnapshot, String> {
        let _guard = self.transition_lock.lock().await;
        let current = self.snapshot();
        if current.phase == LifecyclePhase::ShuttingDown {
            return Err("Otto is shutting down.".into());
        }
        let normalized_reason = reason
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
            .or_else(|| current.reason.clone())
            .or_else(|| Some("User requested restricted mode".into()));

        if current.phase == LifecyclePhase::Restricted {
            let subsystems = effects.observe_subsystems();
            let next = self.publish(effects, |snap| {
                snap.subsystems = subsystems;
            });
            return Ok(next);
        }

        self.restricted_gate.store(true, Ordering::SeqCst);
        let persist_enter = self.store.save(
            LifecyclePhase::EnteringRestricted,
            normalized_reason.as_deref(),
        );
        self.publish(effects, |snap| {
            snap.phase = LifecyclePhase::EnteringRestricted;
            snap.restricted = true;
            snap.generation = snap.generation.saturating_add(1);
            snap.transition_count = snap.transition_count.saturating_add(1);
            snap.reason = normalized_reason.clone();
            snap.last_error = None;
        });

        let effect_result = effects.enforce_restricted().await;
        match (persist_enter, effect_result) {
            (Ok(()), Ok(subsystems)) => {
                if let Err(persist_err) = self
                    .store
                    .save(LifecyclePhase::Restricted, normalized_reason.as_deref())
                {
                    let failed_subsystems = effects.observe_subsystems();
                    self.publish(effects, |snap| {
                        snap.phase = LifecyclePhase::Failed;
                        snap.restricted = true;
                        snap.last_error = Some(persist_err.clone());
                        snap.subsystems = failed_subsystems;
                    });
                    return Err(persist_err);
                }
                let next = self.publish(effects, |snap| {
                    snap.phase = LifecyclePhase::Restricted;
                    snap.restricted = true;
                    snap.last_error = None;
                    snap.recovered_fail_safe = false;
                    snap.subsystems = subsystems;
                });
                Ok(next)
            }
            (Err(error), _) | (_, Err(error)) => {
                let _ = self
                    .store
                    .save(LifecyclePhase::Failed, normalized_reason.as_deref());
                let subsystems = effects.observe_subsystems();
                self.publish(effects, |snap| {
                    snap.phase = LifecyclePhase::Failed;
                    snap.restricted = true;
                    snap.last_error = Some(error.clone());
                    snap.subsystems = subsystems;
                });
                Err(error)
            }
        }
    }

    pub async fn restore_normal(
        &self,
        auth: RestoreAuthorization,
        effects: &dyn LifecycleEffects,
    ) -> Result<LifecycleSnapshot, String> {
        let _guard = self.transition_lock.lock().await;
        let current = self.snapshot();
        if current.phase == LifecyclePhase::ShuttingDown {
            return Err("Otto is shutting down.".into());
        }
        if current.phase == LifecyclePhase::Normal {
            let subsystems = effects.observe_subsystems();
            let next = self.publish(effects, |snap| {
                snap.subsystems = subsystems;
            });
            return Ok(next);
        }
        if !auth.explicit_user_confirmation {
            return Err("Explicit user authorization is required to leave restricted mode.".into());
        }
        if let Some(expected) = auth.expected_generation
            && expected != current.generation
        {
            return Err(
                "Restricted-mode authorization is stale. Retry with the current session state."
                    .into(),
            );
        }

        let _ = self
            .store
            .save(LifecyclePhase::Restoring, current.reason.as_deref());
        self.publish(effects, |snap| {
            snap.phase = LifecyclePhase::Restoring;
            snap.restricted = true;
            snap.generation = snap.generation.saturating_add(1);
            snap.transition_count = snap.transition_count.saturating_add(1);
            snap.last_error = None;
        });

        match effects.restore_normal().await {
            Ok(subsystems) => {
                if let Err(persist_err) = self.store.save(LifecyclePhase::Normal, None) {
                    let _ = effects.enforce_restricted().await;
                    self.restricted_gate.store(true, Ordering::SeqCst);
                    let _ = self
                        .store
                        .save(LifecyclePhase::Failed, current.reason.as_deref());
                    let failed_subsystems = effects.observe_subsystems();
                    self.publish(effects, |snap| {
                        snap.phase = LifecyclePhase::Failed;
                        snap.restricted = true;
                        snap.last_error = Some(persist_err.clone());
                        snap.subsystems = failed_subsystems;
                    });
                    return Err(persist_err);
                }
                self.restricted_gate.store(false, Ordering::SeqCst);
                let next = self.publish(effects, |snap| {
                    snap.phase = LifecyclePhase::Normal;
                    snap.restricted = false;
                    snap.reason = None;
                    snap.last_error = None;
                    snap.recovered_fail_safe = false;
                    snap.subsystems = subsystems;
                });
                Ok(next)
            }
            Err(error) => {
                self.restricted_gate.store(true, Ordering::SeqCst);
                let _ = effects.enforce_restricted().await;
                let _ = self
                    .store
                    .save(LifecyclePhase::Failed, current.reason.as_deref());
                let subsystems = effects.observe_subsystems();
                self.publish(effects, |snap| {
                    snap.phase = LifecyclePhase::Failed;
                    snap.restricted = true;
                    snap.last_error = Some(error.clone());
                    snap.subsystems = subsystems;
                });
                Err(error)
            }
        }
    }

    pub async fn reverify_after_power_resume(
        &self,
        effects: &dyn LifecycleEffects,
    ) -> Result<LifecycleSnapshot, String> {
        let _guard = self.transition_lock.lock().await;
        let current = self.snapshot();
        if current.phase.allows_assistant_activity()
            || current.phase == LifecyclePhase::ShuttingDown
        {
            return Ok(current);
        }
        self.restricted_gate.store(true, Ordering::SeqCst);
        match effects.enforce_restricted().await {
            Ok(subsystems) => {
                let next = self.publish(effects, |snap| {
                    snap.restricted = true;
                    snap.subsystems = subsystems;
                });
                Ok(next)
            }
            Err(error) => {
                let subsystems = effects.observe_subsystems();
                self.publish(effects, |snap| {
                    snap.phase = LifecyclePhase::Failed;
                    snap.restricted = true;
                    snap.last_error = Some(error.clone());
                    snap.subsystems = subsystems;
                });
                Err(error)
            }
        }
    }

    pub async fn shutdown(&self, effects: &dyn LifecycleEffects) -> LifecycleSnapshot {
        let _guard = self.transition_lock.lock().await;
        let current = self.snapshot();
        if current.phase == LifecyclePhase::ShuttingDown {
            return current;
        }
        let was_restricted = !current.phase.allows_assistant_activity();
        self.restricted_gate.store(true, Ordering::SeqCst);
        if !was_restricted {
            let _ = self.store.save(LifecyclePhase::Normal, None);
        }
        self.publish(effects, |snap| {
            snap.phase = LifecyclePhase::ShuttingDown;
            snap.restricted = true;
            snap.generation = snap.generation.saturating_add(1);
            snap.transition_count = snap.transition_count.saturating_add(1);
        });
        let subsystems = match effects.shutdown_all().await {
            Ok(subsystems) => subsystems,
            Err(error) => {
                let observed = effects.observe_subsystems();
                return self.publish(effects, |snap| {
                    snap.last_error = Some(error);
                    snap.subsystems = observed;
                });
            }
        };
        self.publish(effects, |snap| {
            snap.subsystems = subsystems;
        })
    }

    fn publish(
        &self,
        effects: &dyn LifecycleEffects,
        mutate: impl FnOnce(&mut LifecycleSnapshot),
    ) -> LifecycleSnapshot {
        let mut next = self.updates.borrow().clone();
        mutate(&mut next);
        let _ = self.updates.send(next.clone());
        effects.on_snapshot_changed(&next);
        next
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    struct FakeEffects {
        enforce_calls: AtomicUsize,
        restore_calls: AtomicUsize,
        shutdown_calls: AtomicUsize,
        fail_enforce: AtomicBool,
        fail_restore: AtomicBool,
        restricted_active: AtomicBool,
    }

    impl FakeEffects {
        fn new() -> Self {
            Self {
                enforce_calls: AtomicUsize::new(0),
                restore_calls: AtomicUsize::new(0),
                shutdown_calls: AtomicUsize::new(0),
                fail_enforce: AtomicBool::new(false),
                fail_restore: AtomicBool::new(false),
                restricted_active: AtomicBool::new(false),
            }
        }
    }

    impl LifecycleEffects for FakeEffects {
        fn enforce_restricted<'a>(&'a self) -> BoxFuture<'a, Result<SubsystemStatus, String>> {
            Box::pin(async move {
                self.enforce_calls.fetch_add(1, Ordering::SeqCst);
                if self.fail_enforce.load(Ordering::SeqCst) {
                    return Err("simulated suspend failure".into());
                }
                self.restricted_active.store(true, Ordering::SeqCst);
                Ok(self.observe_subsystems())
            })
        }

        fn restore_normal<'a>(&'a self) -> BoxFuture<'a, Result<SubsystemStatus, String>> {
            Box::pin(async move {
                self.restore_calls.fetch_add(1, Ordering::SeqCst);
                if self.fail_restore.load(Ordering::SeqCst) {
                    return Err("simulated restore failure".into());
                }
                self.restricted_active.store(false, Ordering::SeqCst);
                Ok(self.observe_subsystems())
            })
        }

        fn shutdown_all<'a>(&'a self) -> BoxFuture<'a, Result<SubsystemStatus, String>> {
            Box::pin(async move {
                self.shutdown_calls.fetch_add(1, Ordering::SeqCst);
                self.restricted_active.store(true, Ordering::SeqCst);
                Ok(self.observe_subsystems())
            })
        }

        fn observe_subsystems(&self) -> SubsystemStatus {
            let restricted = self.restricted_active.load(Ordering::SeqCst);
            SubsystemStatus {
                main_window_visible: !restricted,
                webview_suspended: restricted,
                shell_hotkey_active: !restricted,
                capture_hotkeys_active: !restricted,
                foreground_hook_active: !restricted,
                mouse_trigger_hook_active: false,
                quick_preview_visible: false,
                otto_os_watch_paused: restricted,
                agent_restricted: restricted,
                automation_suspended: restricted,
            }
        }
    }

    #[tokio::test]
    async fn enter_restricted_is_idempotent_and_restore_requires_explicit_authorization() {
        let coordinator = LifecycleCoordinator::new(LifecycleStore::memory());
        let effects = FakeEffects::new();

        let first = coordinator
            .enter_restricted(Some("exam".into()), &effects)
            .await
            .unwrap();
        assert_eq!(first.phase, LifecyclePhase::Restricted);
        assert!(first.restricted);
        assert!(coordinator.is_restricted());
        assert_eq!(effects.enforce_calls.load(Ordering::SeqCst), 1);

        let second = coordinator
            .enter_restricted(Some("exam".into()), &effects)
            .await
            .unwrap();
        assert_eq!(second.phase, LifecyclePhase::Restricted);
        assert_eq!(effects.enforce_calls.load(Ordering::SeqCst), 1);

        let rejected = coordinator
            .restore_normal(
                RestoreAuthorization {
                    explicit_user_confirmation: false,
                    expected_generation: Some(first.generation),
                    source: Some("auto".into()),
                },
                &effects,
            )
            .await;
        assert!(rejected.is_err());
        assert!(coordinator.is_restricted());
        assert_eq!(effects.restore_calls.load(Ordering::SeqCst), 0);

        let stale = coordinator
            .restore_normal(
                RestoreAuthorization {
                    explicit_user_confirmation: true,
                    expected_generation: Some(first.generation + 99),
                    source: Some("stale".into()),
                },
                &effects,
            )
            .await;
        assert!(stale.is_err());
        assert!(coordinator.is_restricted());

        let restored = coordinator
            .restore_normal(
                RestoreAuthorization {
                    explicit_user_confirmation: true,
                    expected_generation: Some(first.generation),
                    source: Some("user".into()),
                },
                &effects,
            )
            .await
            .unwrap();
        assert_eq!(restored.phase, LifecyclePhase::Normal);
        assert!(!restored.restricted);
        assert!(!coordinator.is_restricted());
        assert_eq!(effects.restore_calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn partial_failures_preserve_most_restrictive_state_and_allow_recovery() {
        let coordinator = LifecycleCoordinator::new(LifecycleStore::memory());
        let effects = FakeEffects::new();
        effects.fail_enforce.store(true, Ordering::SeqCst);

        let err = coordinator
            .enter_restricted(Some("lock".into()), &effects)
            .await
            .unwrap_err();
        assert!(err.contains("simulated suspend failure"));
        assert_eq!(coordinator.snapshot().phase, LifecyclePhase::Failed);
        assert!(coordinator.is_restricted());

        effects.fail_enforce.store(false, Ordering::SeqCst);
        let recovered = coordinator
            .enter_restricted(Some("lock".into()), &effects)
            .await
            .unwrap();
        assert_eq!(recovered.phase, LifecyclePhase::Restricted);
        assert!(coordinator.is_restricted());

        effects.fail_restore.store(true, Ordering::SeqCst);
        let restore_err = coordinator
            .restore_normal(
                RestoreAuthorization {
                    explicit_user_confirmation: true,
                    expected_generation: None,
                    source: Some("user".into()),
                },
                &effects,
            )
            .await
            .unwrap_err();
        assert!(restore_err.contains("simulated restore failure"));
        assert_eq!(coordinator.snapshot().phase, LifecyclePhase::Failed);
        assert!(coordinator.is_restricted());
    }

    #[tokio::test]
    async fn concurrent_enter_requests_serialize_without_duplicate_enforcement() {
        let coordinator = Arc::new(LifecycleCoordinator::new(LifecycleStore::memory()));
        let effects = Arc::new(FakeEffects::new());
        let mut handles = Vec::new();
        for _ in 0..8 {
            let c = Arc::clone(&coordinator);
            let e = Arc::clone(&effects);
            handles.push(tokio::spawn(async move {
                c.enter_restricted(Some("concurrent".into()), e.as_ref())
                    .await
            }));
        }
        for handle in handles {
            let snap = handle.await.unwrap().unwrap();
            assert_eq!(snap.phase, LifecyclePhase::Restricted);
        }
        assert_eq!(effects.enforce_calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn shutdown_blocks_further_transitions_and_persists_restricted_when_active() {
        let path = std::env::temp_dir().join(format!(
            "otto-lifecycle-shutdown-{}.json",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let coordinator = LifecycleCoordinator::new(LifecycleStore::file(path.clone()));
        let effects = FakeEffects::new();

        coordinator
            .enter_restricted(Some("session".into()), &effects)
            .await
            .unwrap();
        let shut = coordinator.shutdown(&effects).await;
        assert_eq!(shut.phase, LifecyclePhase::ShuttingDown);
        assert!(coordinator.is_restricted());
        assert!(
            coordinator
                .restore_normal(
                    RestoreAuthorization {
                        explicit_user_confirmation: true,
                        expected_generation: None,
                        source: None,
                    },
                    &effects,
                )
                .await
                .is_err()
        );

        let restarted = LifecycleCoordinator::new(LifecycleStore::file(path.clone()));
        assert_eq!(restarted.snapshot().phase, LifecyclePhase::Restricted);
        assert!(restarted.is_restricted());
        assert!(restarted.snapshot().recovered_fail_safe);
        let _ = std::fs::remove_file(&path);
    }

    #[tokio::test]
    async fn power_resume_never_restores_restricted_mode() {
        let coordinator = LifecycleCoordinator::new(LifecycleStore::memory());
        let effects = FakeEffects::new();
        coordinator
            .enter_restricted(Some("exam".into()), &effects)
            .await
            .unwrap();
        let after = coordinator
            .reverify_after_power_resume(&effects)
            .await
            .unwrap();
        assert_eq!(after.phase, LifecyclePhase::Restricted);
        assert!(coordinator.is_restricted());
        assert_eq!(effects.enforce_calls.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn repeated_transition_cycles_remain_deterministic_and_idempotent() {
        let coordinator = LifecycleCoordinator::new(LifecycleStore::memory());
        let effects = FakeEffects::new();
        for cycle in 1..=20u64 {
            let restricted = coordinator
                .enter_restricted(Some(format!("cycle-{cycle}")), &effects)
                .await
                .unwrap();
            assert_eq!(restricted.phase, LifecyclePhase::Restricted);
            assert!(restricted.restricted);
            let again = coordinator
                .enter_restricted(Some(format!("cycle-{cycle}")), &effects)
                .await
                .unwrap();
            assert_eq!(again.generation, restricted.generation);

            let restored = coordinator
                .restore_normal(
                    RestoreAuthorization {
                        explicit_user_confirmation: true,
                        expected_generation: Some(restricted.generation),
                        source: Some("stress".into()),
                    },
                    &effects,
                )
                .await
                .unwrap();
            assert_eq!(restored.phase, LifecyclePhase::Normal);
            assert!(!restored.restricted);
            assert!(restored.generation > restricted.generation);
        }
        assert_eq!(effects.enforce_calls.load(Ordering::SeqCst), 20);
        assert_eq!(effects.restore_calls.load(Ordering::SeqCst), 20);
    }
}
