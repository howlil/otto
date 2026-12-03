use std::{
    io,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use tauri::WebviewWindow;
use webview2_com::{
    Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL, COREWEBVIEW2_PROCESS_FAILED_KIND,
        COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED,
        COREWEBVIEW2_PROCESS_FAILED_KIND_FRAME_RENDER_PROCESS_EXITED,
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE, ICoreWebView2,
        ICoreWebView2_3, ICoreWebView2_19,
    },
    ProcessFailedEventHandler, TrySuspendCompletedHandler,
};
use windows::core::Interface;
use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};

const MEMORY_LEVEL_NORMAL: i32 = 0;
const MEMORY_LEVEL_LOW: i32 = 1;
const SUSPEND_TIMEOUT: Duration = Duration::from_millis(1500);
const MAX_CRASH_RELOADS: usize = 3;
const CRASH_RECOVERY_WINDOW: Duration = Duration::from_secs(60);

static WEBVIEW_SUSPENDED: AtomicBool = AtomicBool::new(false);
static CRASH_DIALOG_SHOWN: AtomicBool = AtomicBool::new(false);

#[derive(Default)]
struct CrashRecoveryBudget {
    reloads: Vec<Instant>,
}

impl CrashRecoveryBudget {
    fn allow_reload(&mut self, now: Instant) -> bool {
        self.reloads
            .retain(|&ts| now.saturating_duration_since(ts) < CRASH_RECOVERY_WINDOW);
        if self.reloads.len() >= MAX_CRASH_RELOADS {
            return false;
        }
        self.reloads.push(now);
        true
    }
}

fn notify_webview_crash() {
    if CRASH_DIALOG_SHOWN.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        let text: Vec<u16> =
            "Otto's UI engine crashed and could not recover automatically.\n\nPlease restart Otto to continue."
                .encode_utf16()
                .chain(Some(0))
                .collect();
        let title: Vec<u16> = "Otto UI engine crashed"
            .encode_utf16()
            .chain(Some(0))
            .collect();
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                text.as_ptr(),
                title.as_ptr(),
                MB_OK | MB_ICONERROR,
            );
        }
    });
}

fn handle_process_failed(
    kind: COREWEBVIEW2_PROCESS_FAILED_KIND,
    sender: Option<ICoreWebView2>,
    budget: &Mutex<CrashRecoveryBudget>,
) {
    let detail = format!("kind={}", kind.0);
    if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED {
        crate::diagnostics::record("webview", "browser_process_exited", Some(&detail));
        notify_webview_crash();
        return;
    }
    crate::diagnostics::record("webview", "process_failed", Some(&detail));
    if matches!(
        kind,
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED
            | COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE
            | COREWEBVIEW2_PROCESS_FAILED_KIND_FRAME_RENDER_PROCESS_EXITED
    ) {
        let allowed = budget
            .lock()
            .ok()
            .is_some_and(|mut state| state.allow_reload(Instant::now()));
        if allowed {
            crate::diagnostics::record("webview", "process_reload", Some(&detail));
            if let Some(core) = sender {
                let _ = unsafe { core.Reload() };
            }
        } else {
            crate::diagnostics::record("webview", "recovery_exhausted", Some(&detail));
            notify_webview_crash();
        }
    }
}

pub fn install_process_failed_handler(window: &WebviewWindow) {
    let budget = Arc::new(Mutex::new(CrashRecoveryBudget::default()));
    let _ = window.with_webview(move |webview| {
        let controller = webview.controller();
        let Ok(core) = (unsafe { controller.CoreWebView2() }) else {
            return;
        };
        let handler = ProcessFailedEventHandler::create(Box::new(move |sender, args| {
            let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND(0);
            if let Some(args) = args {
                let _ = unsafe { args.ProcessFailedKind(&mut kind) };
            }
            handle_process_failed(kind, sender, &budget);
            Ok(())
        }));
        let mut token = 0i64;
        let _ = unsafe { core.add_ProcessFailed(&handler, &mut token) };
    });
}

fn target_memory_level(low: bool) -> COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL {
    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL(if low {
        MEMORY_LEVEL_LOW
    } else {
        MEMORY_LEVEL_NORMAL
    })
}

pub fn is_webview_suspended() -> bool {
    WEBVIEW_SUSPENDED.load(Ordering::SeqCst)
}

pub fn set_webview_low_memory(window: &WebviewWindow, low: bool) -> io::Result<()> {
    let level = target_memory_level(low);
    window
        .with_webview(move |webview| {
            let controller = webview.controller();
            if let Ok(core) = unsafe { controller.CoreWebView2() }
                && let Ok(wv19) = core.cast::<ICoreWebView2_19>()
            {
                let _ = unsafe { wv19.SetMemoryUsageTargetLevel(level) };
            }
        })
        .map_err(io::Error::other)
}

pub fn suspend_webview(window: &WebviewWindow) -> io::Result<bool> {
    let (tx, rx) = mpsc::sync_channel::<bool>(1);
    let tx = Arc::new(std::sync::Mutex::new(Some(tx)));
    let fallback_tx = Arc::clone(&tx);
    window
        .with_webview(move |webview| {
            let controller = webview.controller();
            let _ = unsafe { controller.SetIsVisible(false) };
            let Ok(core) = (unsafe { controller.CoreWebView2() }) else {
                if let Some(sender) = fallback_tx.lock().ok().and_then(|mut s| s.take()) {
                    let _ = sender.send(false);
                }
                return;
            };
            if let Ok(wv19) = core.cast::<ICoreWebView2_19>() {
                let _ = unsafe { wv19.SetMemoryUsageTargetLevel(target_memory_level(true)) };
            }
            if let Ok(wv3) = core.cast::<ICoreWebView2_3>() {
                let callback_tx = Arc::clone(&fallback_tx);
                let handler = TrySuspendCompletedHandler::create(Box::new(move |hr, succeeded| {
                    let ok = hr.is_ok() && succeeded;
                    WEBVIEW_SUSPENDED.store(ok, Ordering::SeqCst);
                    if let Some(sender) = callback_tx.lock().ok().and_then(|mut s| s.take()) {
                        let _ = sender.send(ok);
                    }
                    Ok(())
                }));
                if unsafe { wv3.TrySuspend(&handler) }.is_ok() {
                    return;
                }
            }
            if let Some(sender) = fallback_tx.lock().ok().and_then(|mut s| s.take()) {
                let _ = sender.send(false);
            }
        })
        .map_err(io::Error::other)?;
    let suspended = rx.recv_timeout(SUSPEND_TIMEOUT).unwrap_or(false);
    WEBVIEW_SUSPENDED.store(suspended, Ordering::SeqCst);
    Ok(suspended)
}

pub fn resume_webview(window: &WebviewWindow) -> io::Result<()> {
    let (tx, rx) = mpsc::sync_channel::<()>(1);
    window
        .with_webview(move |webview| {
            let controller = webview.controller();
            if let Ok(core) = unsafe { controller.CoreWebView2() } {
                if let Ok(wv3) = core.cast::<ICoreWebView2_3>() {
                    let _ = unsafe { wv3.Resume() };
                }
                if let Ok(wv19) = core.cast::<ICoreWebView2_19>() {
                    let _ = unsafe { wv19.SetMemoryUsageTargetLevel(target_memory_level(false)) };
                }
            }
            let _ = unsafe { controller.SetIsVisible(true) };
            let _ = unsafe { controller.NotifyParentWindowPositionChanged() };
            WEBVIEW_SUSPENDED.store(false, Ordering::SeqCst);
            let _ = tx.send(());
        })
        .map_err(io::Error::other)?;
    let _ = rx.recv_timeout(SUSPEND_TIMEOUT);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_target_level_maps_normal_and_low_flags() {
        assert_eq!(target_memory_level(false).0, MEMORY_LEVEL_NORMAL);
        assert_eq!(target_memory_level(true).0, MEMORY_LEVEL_LOW);
    }

    #[test]
    fn crash_recovery_budget_limits_reloads_and_resets_after_window() {
        let start = Instant::now();
        let mut budget = CrashRecoveryBudget::default();
        assert!(budget.allow_reload(start));
        assert!(budget.allow_reload(start + Duration::from_secs(10)));
        assert!(budget.allow_reload(start + Duration::from_secs(20)));
        assert!(!budget.allow_reload(start + Duration::from_secs(30)));
        assert!(!budget.allow_reload(start + Duration::from_secs(59)));
        assert!(budget.allow_reload(start + Duration::from_secs(60)));
        assert!(!budget.allow_reload(start + Duration::from_secs(65)));
        let after_reset = start + Duration::from_secs(121);
        assert!(budget.allow_reload(after_reset));
        assert!(budget.allow_reload(after_reset + Duration::from_secs(1)));
        assert!(budget.allow_reload(after_reset + Duration::from_secs(2)));
        assert!(!budget.allow_reload(after_reset + Duration::from_secs(3)));
    }
}
