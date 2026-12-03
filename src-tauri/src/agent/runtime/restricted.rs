use super::session::close_owned_transport;
use crate::agent::{AgentRuntime, CaptureSnapshot, MARKER_CLEAR_NOTICE, RunPhase, mutate};
use std::{
    sync::{Arc, atomic::Ordering},
    time::Duration,
};

pub(crate) const RESTRICTED_ERROR: &str =
    "Otto is in restricted mode. Assistant activity is disabled until explicitly restored.";

impl AgentRuntime {
    pub fn with_restricted_gate(mut self, gate: Arc<std::sync::atomic::AtomicBool>) -> Self {
        self.restricted = gate;
        self
    }

    pub fn is_restricted(&self) -> bool {
        self.restricted.load(Ordering::SeqCst)
    }

    pub(crate) fn ensure_not_restricted(&self) -> Result<(), String> {
        if self.is_restricted() {
            Err(RESTRICTED_ERROR.into())
        } else {
            Ok(())
        }
    }

    pub(crate) fn cancel_all_readiness_probes(&self) {
        self.cancel_run_readiness();
        if let Ok(mut probes) = self.readiness_probes.lock() {
            probes.cancel_all();
        }
    }

    pub(crate) fn abort_rate_limit_probes(&self) {
        if let Ok(mut tasks) = self.rate_limit_tasks.lock() {
            for (_, handle) in tasks.drain() {
                handle.abort();
            }
        }
        if let Ok(mut inflight) = self.rate_limit_probes.lock() {
            inflight.clear();
        }
    }

    pub(crate) async fn terminate_provider_transport(&self, close_timeout: Duration) {
        let mut guard = self.control.lock().await;
        let sender = guard.take();
        drop(guard);
        if let Some(sender) = sender {
            let _ = close_owned_transport(&sender, close_timeout).await;
            drop(sender);
        }
        let handle = self.provider_task.lock().await.take();
        if let Some(handle) = handle
            && !handle.is_finished()
        {
            handle.abort();
            let _ = tokio::time::timeout(Duration::from_millis(500), handle).await;
        }
    }

    pub async fn enter_restricted(&self, close_timeout: Duration) -> Result<(), String> {
        self.restricted.store(true, Ordering::SeqCst);
        self.cancel_all_readiness_probes();
        self.abort_rate_limit_probes();
        self.drop_queued_followup();
        self.clear_staged_capture();
        self.terminate_provider_transport(close_timeout).await;

        let current = self.snapshot();
        let was_active = matches!(
            current.status,
            RunPhase::Starting | RunPhase::Streaming | RunPhase::Stopping
        );
        let clear_failed = was_active
            && self
                .recovery
                .as_ref()
                .is_some_and(|marker| marker.clear_if(current.run_id).is_err());
        mutate(&self.updates, |state| {
            state.thread_id = None;
            state.pending_permission = None;
            state.queued_followup = None;
            state.capture = CaptureSnapshot::default();
            if matches!(
                state.status,
                RunPhase::Starting | RunPhase::Streaming | RunPhase::Stopping
            ) {
                state.status = RunPhase::Stopped;
                state.activity.clear();
                if clear_failed {
                    state.error = Some(MARKER_CLEAR_NOTICE.into());
                }
            }
        });
        if was_active {
            let _ = self.persist_current_snapshot(true);
        }
        Ok(())
    }

    pub fn exit_restricted(&self) {
        self.restricted.store(false, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn restricted_mode_blocks_inference_readiness_capture_and_warming() {
        let runtime = AgentRuntime::new();
        runtime
            .enter_restricted(Duration::from_millis(200))
            .await
            .unwrap();
        assert!(runtime.is_restricted());

        let ask = runtime
            .ask("hello".into(), "codex".into(), None, None)
            .await;
        assert!(ask.is_err());

        let probe = runtime
            .probe_provider_readiness(1, "codex", None, None, false)
            .await;
        assert!(probe.is_err());

        let staged = runtime.stage_quote("quoted".into(), None);
        assert!(staged.is_err());

        runtime.warm_active_provider().await;
        assert!(runtime.control.lock().await.is_none());

        runtime.exit_restricted();
        assert!(!runtime.is_restricted());
        assert!(runtime.stage_quote("quoted".into(), None).is_ok());
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn enter_restricted_terminates_tracked_provider_and_rate_limit_subprocesses() {
        use std::process::Stdio;
        use tokio::process::Command;
        use windows_sys::Win32::{
            Foundation::{CloseHandle, STILL_ACTIVE},
            System::Threading::{
                CREATE_NO_WINDOW, GetExitCodeProcess, OpenProcess,
                PROCESS_QUERY_LIMITED_INFORMATION,
            },
        };

        fn process_is_alive(pid: u32) -> bool {
            let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
            if handle.is_null() {
                return false;
            }
            let mut exit_code: u32 = 0;
            let ok = unsafe { GetExitCodeProcess(handle, &mut exit_code) };
            unsafe { CloseHandle(handle) };
            ok != 0 && exit_code == STILL_ACTIVE as u32
        }

        let runtime = AgentRuntime::new();
        let mut provider_cmd = Command::new("cmd.exe");
        provider_cmd
            .args(["/d", "/c", "ping.exe -n 30 127.0.0.1 >nul"])
            .creation_flags(CREATE_NO_WINDOW)
            .kill_on_drop(true)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let mut provider_child = provider_cmd.spawn().expect("spawn fake provider child");
        let provider_pid = provider_child.id().expect("provider pid");

        let mut probe_cmd = Command::new("cmd.exe");
        probe_cmd
            .args(["/d", "/c", "ping.exe -n 30 127.0.0.1 >nul"])
            .creation_flags(CREATE_NO_WINDOW)
            .kill_on_drop(true)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let mut probe_child = probe_cmd.spawn().expect("spawn fake probe child");
        let probe_pid = probe_child.id().expect("probe pid");

        assert!(process_is_alive(provider_pid));
        assert!(process_is_alive(probe_pid));

        let provider_handle = tokio::spawn(async move {
            let _ = provider_child.wait().await;
        });
        *runtime.provider_task.lock().await = Some(provider_handle);

        let probe_handle = tokio::spawn(async move {
            let _ = probe_child.wait().await;
        });
        runtime
            .rate_limit_tasks
            .lock()
            .unwrap()
            .insert(crate::agent::ProviderId::Codex, probe_handle);

        let started = std::time::Instant::now();
        runtime
            .enter_restricted(Duration::from_millis(200))
            .await
            .unwrap();
        assert!(started.elapsed() < Duration::from_secs(2));

        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while (process_is_alive(provider_pid) || process_is_alive(probe_pid))
            && std::time::Instant::now() < deadline
        {
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        assert!(!process_is_alive(provider_pid));
        assert!(!process_is_alive(probe_pid));
        assert!(runtime.provider_task.lock().await.is_none());
        assert!(runtime.rate_limit_tasks.lock().unwrap().is_empty());
    }
}
