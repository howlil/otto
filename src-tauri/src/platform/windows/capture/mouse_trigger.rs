use super::{
    mouse_trigger_state::{
        INJECTED_EVENT_MASK, MouseEvent, MouseTriggerDetector, TriggerDecision,
        needs_own_window_lookup, should_skip_fast_path,
    },
    target::window_pid,
};
use std::{
    ptr::{null, null_mut},
    sync::{
        LazyLock, Mutex,
        atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering},
    },
    time::Instant,
};
use windows_sys::Win32::{
    Foundation::{LPARAM, LRESULT, POINT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::{
        CallNextHookEx, GA_ROOT, GA_ROOTOWNER, GetAncestor, HHOOK, MSLLHOOKSTRUCT,
        PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx, WH_MOUSE_LL, WM_APP,
        WindowFromPoint,
    },
};

pub(super) use super::mouse_trigger_state::{
    MouseTriggerMode, PendingTriggerHandoff, TriggerButton,
};

pub(super) const WM_MOUSE_TRIGGER_FIRE: u32 = WM_APP + 20;

static DETECTOR: LazyLock<Mutex<MouseTriggerDetector>> =
    LazyLock::new(|| Mutex::new(MouseTriggerDetector::new()));
static TARGET_THREAD_ID: AtomicU32 = AtomicU32::new(0);
static ACTIVE_MODE: AtomicU8 = AtomicU8::new(MouseTriggerMode::Off as u8);
static HANDOFF_PENDING: AtomicBool = AtomicBool::new(false);
static ORPHAN_UP_PENDING: AtomicBool = AtomicBool::new(false);
static REGION_SESSION_ACTIVE: AtomicBool = AtomicBool::new(false);

fn sync_fast_flags(detector: &MouseTriggerDetector) {
    HANDOFF_PENDING.store(detector.has_pending_handoff(), Ordering::Release);
    ORPHAN_UP_PENDING.store(detector.has_orphan_up(), Ordering::Release);
}

pub(super) fn set_target_thread_id(thread_id: u32) {
    TARGET_THREAD_ID.store(thread_id, Ordering::Release);
}

pub(super) fn set_mode(mode: MouseTriggerMode) {
    ACTIVE_MODE.store(mode as u8, Ordering::Release);
    if let Ok(mut detector) = DETECTOR.lock() {
        detector.set_mode(mode);
        sync_fast_flags(&detector);
    }
}

pub(super) struct RegionSessionGuard;

impl Drop for RegionSessionGuard {
    fn drop(&mut self) {
        if let Ok(mut detector) = DETECTOR.lock() {
            detector.reset_clicks();
        }
        REGION_SESSION_ACTIVE.store(false, Ordering::SeqCst);
    }
}

pub(super) fn begin_region_session() -> RegionSessionGuard {
    if let Ok(mut detector) = DETECTOR.lock() {
        REGION_SESSION_ACTIVE.store(true, Ordering::SeqCst);
        detector.reset_clicks();
    } else {
        REGION_SESSION_ACTIVE.store(true, Ordering::SeqCst);
    }
    RegionSessionGuard
}

fn begin_region_session_with_handoff(
    id: u32,
) -> (RegionSessionGuard, Option<PendingTriggerHandoff>) {
    let handoff = if let Ok(mut detector) = DETECTOR.lock() {
        REGION_SESSION_ACTIVE.store(true, Ordering::SeqCst);
        detector.reset_clicks();
        let taken = detector.take_pending(id, Instant::now());
        sync_fast_flags(&detector);
        taken
    } else {
        REGION_SESSION_ACTIVE.store(true, Ordering::SeqCst);
        None
    };
    (RegionSessionGuard, handoff)
}

fn abandon_pending_handoff(id: u32) {
    if let Ok(mut detector) = DETECTOR.lock() {
        detector.abandon_pending(id, Instant::now());
        sync_fast_flags(&detector);
    }
}

pub(super) struct PendingHandoffGuard {
    id: u32,
    claimed: bool,
}

impl PendingHandoffGuard {
    pub(super) const fn new(id: u32) -> Self {
        Self { id, claimed: false }
    }

    pub(super) fn claim(mut self) -> (RegionSessionGuard, Option<PendingTriggerHandoff>) {
        self.claimed = true;
        begin_region_session_with_handoff(self.id)
    }
}

impl Drop for PendingHandoffGuard {
    fn drop(&mut self) {
        if !self.claimed {
            abandon_pending_handoff(self.id);
        }
    }
}

pub(super) struct MouseHookGuard(HHOOK);

impl MouseHookGuard {
    pub(super) fn install() -> Result<Self, String> {
        let instance = unsafe { GetModuleHandleW(null()) };
        let hook =
            unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(idle_mouse_hook_proc), instance, 0) };
        if hook.is_null() {
            return Err("Windows rejected the mouse capture trigger hook.".into());
        }
        Ok(Self(hook))
    }
}

impl Drop for MouseHookGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                UnhookWindowsHookEx(self.0);
            }
        }
    }
}

fn is_own_window_at(x: i32, y: i32) -> bool {
    let hwnd = unsafe { WindowFromPoint(POINT { x, y }) };
    if hwnd.is_null() {
        return false;
    }
    let own_pid = std::process::id();
    if window_pid(hwnd) == own_pid {
        return true;
    }
    let root = unsafe { GetAncestor(hwnd, GA_ROOT) };
    if !root.is_null() && window_pid(root) == own_pid {
        return true;
    }
    let owner = unsafe { GetAncestor(hwnd, GA_ROOTOWNER) };
    !owner.is_null() && window_pid(owner) == own_pid
}

unsafe extern "system" fn idle_mouse_hook_proc(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code >= 0 && lparam != 0 && !REGION_SESSION_ACTIVE.load(Ordering::Acquire) {
        let info = unsafe { &*(lparam as *const MSLLHOOKSTRUCT) };
        if (info.flags & INJECTED_EVENT_MASK) == 0 {
            let message = wparam as u32;
            let mode = MouseTriggerMode::from_u8(ACTIVE_MODE.load(Ordering::Acquire));
            let pending = HANDOFF_PENDING.load(Ordering::Acquire);
            let orphan = ORPHAN_UP_PENDING.load(Ordering::Acquire);
            if !should_skip_fast_path(message, mode, pending, orphan) {
                let own_window = if needs_own_window_lookup(message, mode, pending) {
                    is_own_window_at(info.pt.x, info.pt.y)
                } else {
                    false
                };
                let decision = if let Ok(mut detector) = DETECTOR.lock() {
                    let result = detector.on_event(MouseEvent {
                        message,
                        x: info.pt.x,
                        y: info.pt.y,
                        mouse_data: info.mouseData,
                        flags: info.flags,
                        own_window,
                        now: Instant::now(),
                    });
                    sync_fast_flags(&detector);
                    result
                } else {
                    TriggerDecision::PASS
                };
                if let Some(handoff_id) = decision.fired_handoff_id {
                    let thread_id = TARGET_THREAD_ID.load(Ordering::Acquire);
                    let posted = thread_id != 0
                        && unsafe {
                            PostThreadMessageW(
                                thread_id,
                                WM_MOUSE_TRIGGER_FIRE,
                                handoff_id as usize,
                                0,
                            ) != 0
                        };
                    if !posted {
                        abandon_pending_handoff(handoff_id);
                    }
                }
                if decision.swallow {
                    return 1;
                }
            }
        }
    }
    unsafe { CallNextHookEx(null_mut(), code, wparam, lparam) }
}
