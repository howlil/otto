#[cfg(windows)]
use crate::platform::windows::{
    capture,
    control_host::{ControlHandler, ControlWireRequest, LifecycleControlHost, TrayMode},
    memory, otto_os, overlay, shell_shortcut,
};
use crate::{
    agent::AgentRuntime,
    lifecycle::{
        LifecycleCoordinator, LifecycleEffects, LifecyclePhase, LifecycleSnapshot,
        RestoreAuthorization, SubsystemStatus,
    },
};
use serde::Serialize;
use std::{fmt::Display, future::Future, pin::Pin, time::Duration};
use tauri::{AppHandle, Emitter, Manager, State};

pub const LIFECYCLE_CHANGED_EVENT: &str = "otto-lifecycle-changed";
#[cfg(windows)]
const DISPLAY_CHANGED_EVENT: &str = "otto-display-changed";
const RESTRICTED_CLOSE_TIMEOUT: Duration = Duration::from_secs(3);

type EffectsFuture<'a> = Pin<Box<dyn Future<Output = Result<SubsystemStatus, String>> + Send + 'a>>;

fn rec<T, E: Display>(err: &mut Vec<String>, label: &str, result: Result<T, E>) {
    if let Err(error) = result {
        err.push(format!("{label}: {error}"));
    }
}

fn finish(
    err: Vec<String>,
    event: &str,
    status: SubsystemStatus,
) -> Result<SubsystemStatus, String> {
    if err.is_empty() {
        return Ok(status);
    }
    let message = err.join("; ");
    crate::diagnostics::record("lifecycle", event, Some(&message));
    Err(message)
}

pub struct AppLifecycleEffects {
    app: AppHandle,
}

impl AppLifecycleEffects {
    pub fn new(app: AppHandle) -> Self {
        Self { app }
    }
}

#[cfg(windows)]
fn suspend_windows_surfaces(app: &AppHandle, suspend_webview: bool) -> Vec<String> {
    let mut err = Vec::new();
    capture::set_automation_suspended(true);
    capture::cancel_active_region_session();
    if let Some(watch) = app.try_state::<otto_os::OttoOsWatch>() {
        watch.set_paused(true);
    }
    if let Some(shortcut) = app.try_state::<shell_shortcut::ShellShortcut>() {
        rec(&mut err, "shell shortcut", shortcut.suspend());
    }
    if let Some(hotkeys) = app.try_state::<capture::CaptureHotkeys>() {
        rec(&mut err, "capture hotkeys", hotkeys.suspend());
    }
    if let Some(preview) = app.try_state::<capture::QuickPreviewOverlay>() {
        rec(&mut err, "quick preview", preview.set_restricted(true));
    }
    if let Some(win) = app.get_webview_window("main") {
        rec(
            &mut err,
            "hide main window",
            overlay::hide_overlay_window(&win),
        );
        if suspend_webview {
            rec(&mut err, "suspend webview", memory::suspend_webview(&win));
        }
    }
    err
}

impl LifecycleEffects for AppLifecycleEffects {
    fn enforce_restricted<'a>(&'a self) -> EffectsFuture<'a> {
        Box::pin(async move {
            #[cfg(windows)]
            let mut err = suspend_windows_surfaces(&self.app, true);
            #[cfg(not(windows))]
            let mut err = Vec::new();
            if let Some(rt) = self.app.try_state::<AgentRuntime>() {
                rec(
                    &mut err,
                    "agent runtime",
                    rt.enter_restricted(RESTRICTED_CLOSE_TIMEOUT).await,
                );
            }
            finish(err, "enforce_restricted_failed", self.observe_subsystems())
        })
    }

    fn restore_normal<'a>(&'a self) -> EffectsFuture<'a> {
        Box::pin(async move {
            let mut err = Vec::new();
            #[cfg(windows)]
            {
                capture::set_automation_suspended(false);
                if let Some(rt) = self.app.try_state::<AgentRuntime>() {
                    rt.exit_restricted();
                }
                if let Some(shortcut) = self.app.try_state::<shell_shortcut::ShellShortcut>() {
                    rec(&mut err, "shell shortcut", shortcut.resume());
                }
                if let Some(hotkeys) = self.app.try_state::<capture::CaptureHotkeys>() {
                    rec(&mut err, "capture hotkeys", hotkeys.resume());
                }
                if let Some(preview) = self.app.try_state::<capture::QuickPreviewOverlay>() {
                    rec(&mut err, "quick preview", preview.set_restricted(false));
                }
                super::overlay::clear_ui_hidden_flag(&self.app);
                if let Some(watch) = self.app.try_state::<otto_os::OttoOsWatch>() {
                    watch.set_paused(false);
                }
                if let Some(win) = self.app.get_webview_window("main") {
                    rec(&mut err, "resume webview", memory::resume_webview(&win));
                    if let Some(state) = self.app.try_state::<super::notch::NotchHostState>() {
                        match state.restore_visibility(&win) {
                            Ok(true) => rec(
                                &mut err,
                                "restore main window",
                                overlay::show_overlay_window_no_activate(&win),
                            ),
                            Ok(false) => {}
                            Err(error) => err.push(format!("restore main window: {error}")),
                        }
                    }
                }
            }
            #[cfg(not(windows))]
            if let Some(rt) = self.app.try_state::<AgentRuntime>() {
                rt.exit_restricted();
            }
            finish(err, "restore_normal_failed", self.observe_subsystems())
        })
    }

    fn shutdown_all<'a>(&'a self) -> EffectsFuture<'a> {
        Box::pin(async move {
            #[cfg(windows)]
            {
                let _ = suspend_windows_surfaces(&self.app, false);
                if let Some(host) = self.app.try_state::<LifecycleControlHost>() {
                    host.sync_tray_mode(TrayMode::Hidden);
                }
            }
            if let Some(rt) = self.app.try_state::<AgentRuntime>() {
                rt.shutdown().await;
            }
            Ok(self.observe_subsystems())
        })
    }

    fn observe_subsystems(&self) -> SubsystemStatus {
        let a = &self.app;
        let agent_restricted = a
            .try_state::<AgentRuntime>()
            .is_some_and(|r| r.is_restricted());
        #[cfg(windows)]
        {
            let (hk, fg, ms) =
                a.try_state::<capture::CaptureHotkeys>()
                    .map_or((false, false, false), |h| {
                        (
                            h.hotkeys_active(),
                            h.foreground_hook_active(),
                            h.mouse_hook_active(),
                        )
                    });
            SubsystemStatus {
                main_window_visible: a
                    .get_webview_window("main")
                    .is_some_and(|w| overlay::is_window_visible(&w)),
                webview_suspended: memory::is_webview_suspended(),
                shell_hotkey_active: a
                    .try_state::<shell_shortcut::ShellShortcut>()
                    .is_some_and(|s| s.is_active()),
                capture_hotkeys_active: hk,
                foreground_hook_active: fg,
                mouse_trigger_hook_active: ms,
                quick_preview_visible: a
                    .try_state::<capture::QuickPreviewOverlay>()
                    .is_some_and(|p| p.is_visible()),
                otto_os_watch_paused: a
                    .try_state::<otto_os::OttoOsWatch>()
                    .is_none_or(|w| w.is_paused()),
                agent_restricted,
                automation_suspended: capture::automation_suspended(),
            }
        }
        #[cfg(not(windows))]
        SubsystemStatus {
            agent_restricted,
            automation_suspended: agent_restricted,
            ..SubsystemStatus::default()
        }
    }

    fn on_snapshot_changed(&self, snapshot: &LifecycleSnapshot) {
        let detail = match &snapshot.last_error {
            Some(error) => {
                format!(
                    "phase={:?} gen={} err={error}",
                    snapshot.phase, snapshot.generation
                )
            }
            None => format!("phase={:?} gen={}", snapshot.phase, snapshot.generation),
        };
        crate::diagnostics::record("lifecycle", "transition", Some(&detail));
        #[cfg(windows)]
        sync_tray_for_phase(&self.app, snapshot.phase);
        let _ = self.app.emit(LIFECYCLE_CHANGED_EVENT, snapshot.clone());
    }
}

#[cfg(windows)]
fn sync_tray_for_phase(app: &AppHandle, phase: LifecyclePhase) {
    if let Some(host) = app.try_state::<LifecycleControlHost>() {
        let mode = match phase {
            LifecyclePhase::EnteringRestricted
            | LifecyclePhase::Restricted
            | LifecyclePhase::Restoring => TrayMode::Restricted { failed: false },
            LifecyclePhase::Failed => TrayMode::Restricted { failed: true },
            LifecyclePhase::Normal if super::overlay::is_ui_hidden(app) => TrayMode::UiHidden,
            LifecyclePhase::Normal | LifecyclePhase::ShuttingDown => TrayMode::Hidden,
        };
        host.sync_tray_mode(mode);
    }
}

#[cfg(windows)]
pub fn sync_tray_indicator(app: &AppHandle) {
    let phase = app
        .try_state::<LifecycleCoordinator>()
        .map_or(LifecyclePhase::Normal, |c| c.snapshot().phase);
    sync_tray_for_phase(app, phase);
}

pub fn is_restricted(app: &AppHandle) -> bool {
    app.try_state::<LifecycleCoordinator>()
        .is_some_and(|c| c.is_restricted())
}

pub async fn shutdown_runtime(app: &AppHandle) {
    let effects = AppLifecycleEffects::new(app.clone());
    if let Some(coordinator) = app.try_state::<LifecycleCoordinator>() {
        coordinator.shutdown(&effects).await;
    } else if let Some(runtime) = app.try_state::<AgentRuntime>() {
        runtime.shutdown().await;
    }
}

#[tauri::command]
pub fn lifecycle_status(
    app: AppHandle,
    coordinator: State<'_, LifecycleCoordinator>,
) -> LifecycleSnapshot {
    coordinator.snapshot_with_observed(&AppLifecycleEffects::new(app))
}

#[tauri::command]
pub async fn lifecycle_enter_restricted(
    app: AppHandle,
    coordinator: State<'_, LifecycleCoordinator>,
    reason: Option<String>,
) -> Result<LifecycleSnapshot, String> {
    coordinator
        .enter_restricted(reason, &AppLifecycleEffects::new(app))
        .await
}

#[tauri::command]
pub async fn lifecycle_restore_normal(
    app: AppHandle,
    coordinator: State<'_, LifecycleCoordinator>,
    authorization: RestoreAuthorization,
) -> Result<LifecycleSnapshot, String> {
    coordinator
        .restore_normal(authorization, &AppLifecycleEffects::new(app))
        .await
}

#[cfg(windows)]
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CliWireResponse {
    ok: bool,
    snapshot: Option<LifecycleSnapshot>,
    error: Option<String>,
}

#[cfg(windows)]
impl CliWireResponse {
    fn ok(snapshot: LifecycleSnapshot) -> Self {
        Self {
            ok: true,
            snapshot: Some(snapshot),
            error: None,
        }
    }

    fn from_result(
        result: Result<LifecycleSnapshot, String>,
        coordinator: &LifecycleCoordinator,
        effects: &AppLifecycleEffects,
    ) -> Self {
        match result {
            Ok(snapshot) => Self::ok(snapshot),
            Err(error) => Self {
                ok: false,
                snapshot: Some(coordinator.snapshot_with_observed(effects)),
                error: Some(error),
            },
        }
    }
}

#[cfg(windows)]
pub struct AppControlHandler {
    app: AppHandle,
}

#[cfg(windows)]
impl AppControlHandler {
    pub fn new(app: AppHandle) -> Self {
        Self { app }
    }
}

#[cfg(windows)]
impl ControlHandler for AppControlHandler {
    fn handle_wire_request(&self, request: ControlWireRequest) -> String {
        use tauri::async_runtime::block_on;
        let app = self.app.clone();
        let coord = app.state::<LifecycleCoordinator>().inner().clone();
        let fx = AppLifecycleEffects::new(app.clone());
        let response = match request.action.as_str() {
            "status" => CliWireResponse::ok(coord.snapshot_with_observed(&fx)),
            "enter_restricted" => CliWireResponse::from_result(
                block_on(coord.enter_restricted(request.reason, &fx)),
                &coord,
                &fx,
            ),
            "restore_normal" => {
                let auth = RestoreAuthorization {
                    explicit_user_confirmation: request.authorize,
                    expected_generation: None,
                    source: Some("cli".into()),
                };
                CliWireResponse::from_result(block_on(coord.restore_normal(auth, &fx)), &coord, &fx)
            }
            "quit" => {
                let snapshot = block_on(coord.shutdown(&fx));
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(50));
                    app.exit(0);
                });
                CliWireResponse::ok(snapshot)
            }
            _ => CliWireResponse {
                ok: false,
                snapshot: None,
                error: Some("Unknown lifecycle command.".into()),
            },
        };
        serde_json::to_string(&response).unwrap_or_else(|_| r#"{"ok":false}"#.into())
    }

    fn on_power_resume(&self) {
        crate::diagnostics::record("lifecycle", "power_resume", None);
        let app = self.app.clone();
        tauri::async_runtime::spawn(async move {
            let coord = app.state::<LifecycleCoordinator>().inner().clone();
            let _ = coord
                .reverify_after_power_resume(&AppLifecycleEffects::new(app.clone()))
                .await;
            let verify_app = app.clone();
            let _ = app.run_on_main_thread(move || {
                super::overlay::reverify_capture_protection(&verify_app);
            });
        });
    }

    fn on_session_unlock(&self) {
        let app = self.app.clone();
        let restricted = is_restricted(&app);
        let state = if restricted { "restricted" } else { "normal" };
        crate::diagnostics::record("lifecycle", "session_unlock", Some(state));
        if restricted {
            tauri::async_runtime::spawn(async move {
                let coord = app.state::<LifecycleCoordinator>().inner().clone();
                let _ = coord
                    .reverify_after_power_resume(&AppLifecycleEffects::new(app))
                    .await;
            });
            return;
        }
        let _ = self.app.run_on_main_thread(move || {
            if let Some(win) = app.get_webview_window("main")
                && overlay::is_window_visible(&win)
            {
                let _ = overlay::show_overlay_window_no_activate(&win);
            }
            super::overlay::reverify_capture_protection(&app);
        });
    }

    fn on_display_changed(&self) {
        crate::diagnostics::record("lifecycle", "display_changed", None);
        let _ = self.app.emit(DISPLAY_CHANGED_EVENT, ());
    }

    fn on_tray_restore_confirmed(&self) {
        let app = self.app.clone();
        tauri::async_runtime::spawn(async move {
            let coord = app.state::<LifecycleCoordinator>().inner().clone();
            let auth = RestoreAuthorization {
                explicit_user_confirmation: true,
                expected_generation: None,
                source: Some("tray".into()),
            };
            let _ = coord
                .restore_normal(auth, &AppLifecycleEffects::new(app))
                .await;
        });
    }

    fn on_tray_show_ui(&self) {
        let app = self.app.clone();
        let _ = self.app.run_on_main_thread(move || {
            let _ = super::overlay::set_ui_hidden(&app, false);
        });
    }

    fn on_tray_quit(&self) {
        let app = self.app.clone();
        tauri::async_runtime::spawn(async move {
            shutdown_runtime(&app).await;
            app.exit(0);
        });
    }
}

#[cfg(windows)]
pub use super::lifecycle_cli::try_handle_cli_control;
