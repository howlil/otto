use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

pub const UI_VISIBILITY_CHANGED_EVENT: &str = "otto-ui-visibility-changed";

#[derive(Default)]
pub struct OverlayVisibilityState {
    hidden: AtomicBool,
}

impl OverlayVisibilityState {
    pub fn is_hidden(&self) -> bool {
        self.hidden.load(Ordering::SeqCst)
    }

    pub fn set_hidden_flag(&self, hidden: bool) {
        self.hidden.store(hidden, Ordering::SeqCst);
    }
}

pub fn is_ui_hidden(app: &AppHandle) -> bool {
    app.try_state::<OverlayVisibilityState>()
        .is_some_and(|state| state.is_hidden())
}

pub fn clear_ui_hidden_flag(app: &AppHandle) {
    if let Some(state) = app.try_state::<OverlayVisibilityState>() {
        let was_hidden = state.is_hidden();
        state.set_hidden_flag(false);
        #[cfg(windows)]
        if let Some(preview) =
            app.try_state::<crate::platform::windows::capture::QuickPreviewOverlay>()
        {
            let _ = preview.set_ui_hidden(false);
        }
        if was_hidden {
            let _ = app.emit(UI_VISIBILITY_CHANGED_EVENT, false);
        }
    }
}

pub fn set_ui_hidden(app: &AppHandle, hidden: bool) -> Result<bool, String> {
    if super::lifecycle::is_restricted(app) {
        return Err("Window visibility cannot be changed while restricted mode is active.".into());
    }
    let Some(state) = app.try_state::<OverlayVisibilityState>() else {
        return Err("Window visibility state is unavailable.".into());
    };
    #[cfg(windows)]
    {
        use crate::platform::windows::{capture, overlay};
        if hidden {
            capture::cancel_active_region_session();
            if let Some(preview) = app.try_state::<capture::QuickPreviewOverlay>() {
                preview.set_ui_hidden(true)?;
            }
            if let Some(window) = app.get_webview_window("main") {
                overlay::hide_overlay_window(&window)
                    .map_err(|_| "Windows could not hide Otto's window.".to_string())?;
            }
            state.set_hidden_flag(true);
            super::lifecycle::sync_tray_indicator(app);
            let _ = app.emit(UI_VISIBILITY_CHANGED_EVENT, true);
            return Ok(true);
        }

        state.set_hidden_flag(false);
        if let Some(preview) = app.try_state::<capture::QuickPreviewOverlay>() {
            let _ = preview.set_ui_hidden(false);
        }
        if let Some(window) = app.get_webview_window("main") {
            let should_show = match app.try_state::<super::notch::NotchHostState>() {
                Some(host) => host.restore_visibility(&window)?,
                None => true,
            };
            if should_show {
                overlay::show_overlay_window_no_activate(&window)
                    .map_err(|_| "Windows could not restore Otto's window.".to_string())?;
            } else {
                let _ = overlay::ensure_capture_protection(&window);
            }
        }
        super::lifecycle::sync_tray_indicator(app);
        let _ = app.emit(UI_VISIBILITY_CHANGED_EVENT, false);
        Ok(false)
    }
    #[cfg(not(windows))]
    {
        let _ = (state, hidden);
        Err("Temporary window hide requires Windows.".into())
    }
}

pub fn toggle_ui_hidden(app: &AppHandle) -> Result<bool, String> {
    let next = !is_ui_hidden(app);
    set_ui_hidden(app, next)
}

#[cfg(windows)]
pub fn reverify_capture_protection(app: &AppHandle) {
    if super::lifecycle::is_restricted(app) {
        return;
    }
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    if let Ok(observed) = crate::platform::windows::overlay::ensure_capture_protection(&window)
        && let Some(preview) =
            app.try_state::<crate::platform::windows::capture::QuickPreviewOverlay>()
    {
        let _ = preview.set_capture_protection_verified(observed);
    }
}

#[tauri::command]
pub fn overlay_protection_status(window: WebviewWindow) -> Result<bool, String> {
    #[cfg(windows)]
    {
        crate::platform::windows::overlay::capture_protection_status(&window)
            .map_err(|_| "Windows capture protection status is unavailable.".into())
    }
    #[cfg(not(windows))]
    {
        let _ = window;
        Ok(false)
    }
}

#[tauri::command]
pub fn overlay_set_capture_protection(
    window: WebviewWindow,
    enabled: bool,
) -> Result<bool, String> {
    #[cfg(windows)]
    {
        let observed = crate::platform::windows::overlay::set_capture_protection(&window, enabled)
            .map_err(|_| "Windows could not change capture protection. Try again.".to_string())?;
        let secondary_ok = window
            .app_handle()
            .state::<crate::platform::windows::capture::QuickPreviewOverlay>()
            .set_capture_protection_verified(observed)
            .unwrap_or(false);
        if observed && !secondary_ok {
            return Err(
                "Windows applied main capture protection, but secondary overlays could not verify exclusion."
                    .into(),
            );
        }
        Ok(observed)
    }
    #[cfg(not(windows))]
    {
        let _ = (window, enabled);
        Err("Capture protection requires Windows.".into())
    }
}

#[tauri::command]
pub fn overlay_ui_hidden(state: State<'_, OverlayVisibilityState>) -> bool {
    state.is_hidden()
}

#[tauri::command]
pub fn overlay_set_ui_hidden(app: AppHandle, hidden: bool) -> Result<bool, String> {
    set_ui_hidden(&app, hidden)
}

#[tauri::command]
pub fn overlay_set_memory_mode(window: WebviewWindow, low: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        if !low && super::lifecycle::is_restricted(window.app_handle()) {
            return Ok(());
        }
        crate::platform::windows::memory::set_webview_low_memory(&window, low)
            .map_err(|_| "Windows memory mode could not be updated.".into())
    }
    #[cfg(not(windows))]
    {
        let _ = (window, low);
        Ok(())
    }
}
