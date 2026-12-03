use crate::agent::conversation as history;
use crate::agent::*;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;
use tokio::sync::{MutexGuard, mpsc, oneshot, watch};
use tokio::time::timeout;

impl AgentRuntime {
    pub async fn warm_active_provider(&self) {
        if self.is_restricted() {
            return;
        }
        let mut guard = self.control.lock().await;
        if self.is_restricted() || guard.as_ref().is_some_and(|sender| !sender.is_closed()) {
            return;
        }
        let current = self.snapshot();
        if !matches!(current.status, RunPhase::Idle | RunPhase::Completed)
            || current.thread_id.is_some()
            || current.capture.phase != "idle"
            || !current.provider.capabilities().warm_standby
        {
            return;
        }
        let selected = self.selected_runtime.lock().unwrap().clone();
        let target_model = selected.model.or(current.model.clone());
        let target_effort = selected.thinking_effort.or(current.thinking_effort.clone());
        if !matches!(
            self.cached_readiness_for(current.provider, target_model.as_deref()),
            super::cache::CacheHit::Fresh(_) | super::cache::CacheHit::Stale(_)
        ) {
            return;
        }
        let Ok(cwd) = std::fs::canonicalize(resolve_workspace_path(&current.cwd)) else {
            return;
        };
        if !cwd.is_dir() {
            return;
        }
        let canonical_cwd = cwd.to_string_lossy().into_owned();
        if current.cwd != canonical_cwd
            && current.status == RunPhase::Idle
            && current.messages.is_empty()
        {
            mutate(&self.updates, |s| {
                if s.run_id == current.run_id && s.status == RunPhase::Idle && s.messages.is_empty()
                {
                    s.cwd = canonical_cwd;
                }
            });
        }
        let initial = Control::Warm {
            cwd,
            model: target_model,
            thinking_effort: target_effort,
        };
        let (tx, task) = spawn_provider_run(current.provider, self.updates.clone(), initial, false);
        *guard = Some(tx);
        *self.provider_task.lock().await = Some(task);
    }

    pub async fn new_session(&self) -> Result<(), String> {
        self.new_session_with_timeout(Duration::from_secs(5)).await
    }

    pub async fn shutdown(&self) {
        self.restricted.store(true, Ordering::SeqCst);
        self.cancel_all_readiness_probes();
        self.abort_rate_limit_probes();
        self.clear_staged_capture();
        self.clear_turn_contexts();
        self.drop_queued_followup();
        self.terminate_provider_transport(Duration::from_secs(2))
            .await;
    }

    pub(crate) async fn new_session_with_timeout(
        &self,
        close_timeout: Duration,
    ) -> Result<(), String> {
        let mut guard = self.control.lock().await;
        self.new_session_locked(&mut guard, close_timeout).await
    }

    pub(crate) async fn new_session_locked(
        &self,
        guard: &mut MutexGuard<'_, Option<mpsc::Sender<Control>>>,
        close_timeout: Duration,
    ) -> Result<(), String> {
        let current = self.snapshot();
        ensure_session_can_reset(&current)?;
        if let Some(sender) = guard.as_ref().filter(|sender| !sender.is_closed()) {
            close_owned_transport(sender, close_timeout).await?;
        }
        self.persist_current_snapshot(current.status != RunPhase::Completed)?;
        let mut active_id = self
            .conversation
            .id
            .lock()
            .map_err(|_| "Conversation history is unavailable.")?;
        self.rotate_session_locked(guard, &current, &mut active_id);
        Ok(())
    }

    pub(crate) fn rotate_session_locked(
        &self,
        guard: &mut MutexGuard<'_, Option<mpsc::Sender<Control>>>,
        current: &Snapshot,
        active_id: &mut String,
    ) {
        **guard = None;
        *self.selected_runtime.lock().unwrap() = ModelSelection::default();
        self.clear_session_guidance();
        self.clear_turn_contexts();
        if let Ok(mut staged) = self.staged_capture.lock() {
            staged.clear();
        }
        if let Ok(mut queue) = self.followup_queue.lock() {
            queue.item = None;
            queue.watching_run_id = None;
        }
        let clear_failed = self
            .recovery
            .as_ref()
            .is_some_and(|marker| marker.clear_if(current.run_id).is_err());
        self.next_run_id
            .fetch_max(current.run_id, Ordering::Relaxed);
        let run_id = self.next_run_id.fetch_add(1, Ordering::Relaxed) + 1;
        let next_conversation = history::new_id();
        *active_id = next_conversation.clone();
        mutate(&self.updates, |s| {
            s.run_id = run_id;
            s.status = RunPhase::Idle;
            s.provider = current.provider;
            s.conversation_id = next_conversation;
            s.thread_id = None;
            s.model = None;
            s.thinking_effort = None;
            s.usage = None;
            s.messages.clear();
            s.turn_attachments.clear();
            s.continuity = None;
            s.activity.clear();
            s.capture = CaptureSnapshot::default();
            s.queued_followup = None;
            s.pending_permission = None;
            s.turn_timing = None;
            s.error = clear_failed.then(|| MARKER_CLEAR_NOTICE.into());
        });
    }
}

pub(super) async fn wait_for_terminal_run(mut watcher: watch::Receiver<Snapshot>, run_id: u64) {
    loop {
        {
            let state = watcher.borrow();
            if (state.run_id == run_id
                && matches!(
                    state.status,
                    RunPhase::Completed | RunPhase::Stopped | RunPhase::Failed
                ))
                || state.run_id > run_id
            {
                return;
            }
        }
        if watcher.changed().await.is_err() {
            return;
        }
    }
}

pub(super) fn spawn_provider_run(
    selected: ProviderId,
    updates: watch::Sender<Snapshot>,
    initial: Control,
    ephemeral: bool,
) -> (mpsc::Sender<Control>, tokio::task::JoinHandle<()>) {
    let (tx, rx) = mpsc::channel(4);
    if !ephemeral {
        let events = crate::agent::events::ProviderEvents::new(updates);
        let handle = tokio::spawn(async move {
            selected.run(rx, events, initial).await;
        });
        return (tx, handle);
    }
    let run_id = match &initial {
        Control::Ask { run_id, .. } => *run_id,
        _ => 0,
    };
    let watcher = updates.subscribe();
    let events = crate::agent::events::ProviderEvents::new_ephemeral(updates);
    let close_tx = tx.clone();
    let handle = tokio::spawn(async move {
        let (done_tx, done_rx) = oneshot::channel::<()>();
        let waiter = async {
            tokio::select! {
                _ = done_rx => {}
                _ = wait_for_terminal_run(watcher, run_id) => {
                    let _ = close_owned_transport(&close_tx, Duration::from_secs(5)).await;
                }
            }
        };
        tokio::join!(
            async {
                selected.run(rx, events, initial).await;
                let _ = done_tx.send(());
            },
            waiter
        );
    });
    (tx, handle)
}

pub(super) async fn close_owned_transport(
    sender: &mpsc::Sender<Control>,
    close_timeout: Duration,
) -> Result<(), String> {
    let (finished, mut closed) = oneshot::channel();
    let claimed = Arc::new(AtomicBool::new(false));
    sender
        .try_send(Control::Close {
            claimed: Arc::clone(&claimed),
            finished,
        })
        .map_err(|_| "Agent provider is busy. Try again.".to_string())?;
    match timeout(close_timeout, &mut closed).await {
        Ok(Ok(())) => Ok(()),
        Ok(Err(_)) => Err("Agent closed unexpectedly; session was not reset.".into()),
        Err(_) if !claimed.swap(true, Ordering::SeqCst) => {
            Err("Agent did not accept session close; session was not reset.".into())
        }
        Err(_) => Err("Agent is still closing; session was not reset.".into()),
    }
}

pub(crate) fn ensure_session_can_reset(current: &Snapshot) -> Result<(), String> {
    if matches!(
        current.status,
        RunPhase::Starting | RunPhase::Streaming | RunPhase::Stopping
    ) {
        return Err("Stop the current request before starting a new session.".into());
    }
    if !matches!(current.capture.phase.as_str(), "idle" | "failed") {
        return Err("Finish screen capture before starting a new session.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn warm_active_provider_skips_without_cached_readiness_or_with_existing_thread() {
        let runtime = AgentRuntime::new();
        runtime.warm_active_provider().await;
        assert!(runtime.control.lock().await.is_none());

        let ready = ProviderReadiness {
            status: "ready".into(),
            message: "Ready".into(),
            recovery: String::new(),
            image_input: true,
            image_transport: true,
            model: Some("m1".into()),
            models: vec![ModelOption {
                id: "m1".into(),
                display_name: "M1".into(),
                image_input: true,
                context_window: None,
                thinking_efforts: vec![],
                default_thinking_effort: None,
            }],
            thinking_effort: None,
            thinking_efforts: vec![],
            rate_limits: vec![],
            stale: false,
        };
        runtime
            .readiness_cache
            .store(ProviderId::Opencode, None, &ready, None);
        mutate(&runtime.updates, |s| {
            s.provider = ProviderId::Opencode;
        });
        runtime.warm_active_provider().await;
        assert!(runtime.control.lock().await.is_none());

        runtime
            .readiness_cache
            .store(ProviderId::Codex, None, &ready, None);
        mutate(&runtime.updates, |s| {
            s.provider = ProviderId::Codex;
            s.thread_id = Some("existing-thread".into());
        });
        runtime.warm_active_provider().await;
        assert!(runtime.control.lock().await.is_none());
    }
}
