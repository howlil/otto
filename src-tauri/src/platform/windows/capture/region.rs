use super::{
    mouse_trigger::{PendingHandoffGuard, begin_region_session},
    region_overlay::{
        RegionOverlay, paint_overlay, show_overlay_crosshair, show_overlay_rect,
        verify_capture_exclusion,
    },
    region_scroll::{RegionScrollCanvas, finalize_region_capture},
    region_scroll_worker::RegionScrollWorker,
    region_state::{SelectionAction, SelectionPhase, SelectionState},
};
use crate::agent::CapturedImageOutcome;
use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    ptr::null_mut,
    sync::atomic::{AtomicIsize, Ordering},
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
    UI::WindowsAndMessaging::{
        CallNextHookEx, DefWindowProcW, DispatchMessageW, GetCursorPos, GetMessageW, HHOOK,
        HTTRANSPARENT, KBDLLHOOKSTRUCT, KillTimer, MA_NOACTIVATEANDEAT, MSG, MSLLHOOKSTRUCT,
        PostMessageW, PostQuitMessage, SW_HIDE, SetTimer, SetWindowsHookExW, ShowWindow,
        TranslateMessage, UnhookWindowsHookEx, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_APP, WM_ERASEBKGND,
        WM_MOUSEACTIVATE, WM_NCACTIVATE, WM_NCCALCSIZE, WM_NCHITTEST, WM_NCPAINT, WM_PAINT,
        WM_TIMER,
    },
};

const WM_REGION_SYNC: u32 = WM_APP + 31;
const WM_REGION_FINISH: u32 = WM_APP + 32;
const WM_REGION_SCROLL_SYNC: u32 = WM_APP + 33;
const TIMER_DEADLINE_ID: usize = 1;
const TIMER_CANCEL_RELEASE_ID: usize = 2;
const SELECTION_DEADLINE_MS: u32 = 60_000;
const CANCEL_RELEASE_MS: u32 = 500;

static ACTIVE_REGION_HWND: AtomicIsize = AtomicIsize::new(0);

pub fn cancel_active_region_session() {
    let raw = ACTIVE_REGION_HWND.swap(0, Ordering::SeqCst);
    if raw != 0 {
        unsafe {
            PostMessageW(raw as HWND, WM_REGION_FINISH, 0, 0);
        }
    }
}

thread_local! {
    static ACTIVE_HWND: Cell<isize> = const { Cell::new(0) };
    static SELECTION_STATE: Cell<SelectionState> = const { Cell::new(SelectionState::new()) };
    static SYNC_QUEUED: Cell<bool> = const { Cell::new(false) };
    static CANCEL_TIMER_ARMED: Cell<bool> = const { Cell::new(false) };
    static PENDING_WHEEL_DELTA: Cell<i32> = const { Cell::new(0) };
    static SHOWN_ONCE: Cell<bool> = const { Cell::new(false) };
    static SCROLL_WORKER: RefCell<Option<RegionScrollWorker>> = const { RefCell::new(None) };
}

fn reset_session_locals() {
    SYNC_QUEUED.set(false);
    CANCEL_TIMER_ARMED.set(false);
    PENDING_WHEEL_DELTA.set(0);
    SHOWN_ONCE.set(false);
    SCROLL_WORKER.with(|slot| *slot.borrow_mut() = None);
}

struct SessionScope;

impl SessionScope {
    fn enter(hwnd: HWND) -> Self {
        ACTIVE_HWND.set(hwnd as isize);
        ACTIVE_REGION_HWND.store(hwnd as isize, Ordering::SeqCst);
        SELECTION_STATE.set(SelectionState::new());
        reset_session_locals();
        Self
    }
}

impl Drop for SessionScope {
    fn drop(&mut self) {
        let current = ACTIVE_HWND.get();
        let _ = ACTIVE_REGION_HWND.compare_exchange(current, 0, Ordering::SeqCst, Ordering::SeqCst);
        ACTIVE_HWND.set(0);
        reset_session_locals();
    }
}

struct HookGuard(HHOOK);

impl HookGuard {
    fn install(
        kind: i32,
        proc: unsafe extern "system" fn(i32, WPARAM, LPARAM) -> LRESULT,
        instance: *mut c_void,
    ) -> Result<Self, String> {
        let hook = unsafe { SetWindowsHookExW(kind, Some(proc), instance, 0) };
        if hook.is_null() {
            return Err("Windows rejected the input hook for area selection.".into());
        }
        Ok(Self(hook))
    }
}

impl Drop for HookGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                UnhookWindowsHookEx(self.0);
            }
        }
    }
}

struct SessionTimers(HWND);

impl Drop for SessionTimers {
    fn drop(&mut self) {
        if !self.0.is_null() {
            for id in [TIMER_CANCEL_RELEASE_ID, TIMER_DEADLINE_ID] {
                unsafe {
                    KillTimer(self.0, id);
                }
            }
        }
    }
}

fn dispatch_action(action: SelectionAction) {
    let raw = ACTIVE_HWND.get();
    if raw == 0 {
        return;
    }
    let hwnd = raw as HWND;
    if action.finish {
        unsafe {
            PostMessageW(hwnd, WM_REGION_FINISH, 0, 0);
        }
    } else if action.sync && !SYNC_QUEUED.replace(true) {
        unsafe {
            PostMessageW(hwnd, WM_REGION_SYNC, 0, 0);
        }
    }
}

unsafe extern "system" fn mouse_hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && lparam != 0 {
        let info = unsafe { &*(lparam as *const MSLLHOOKSTRUCT) };
        let mut state = SELECTION_STATE.get();
        let prev_ticks = state.wheel_ticks;
        let action = state.on_mouse_input(wparam as u32, info.pt.x, info.pt.y, info.mouseData);
        if state.wheel_ticks != prev_ticks {
            let delta = ((info.mouseData >> 16) as u16) as i16;
            PENDING_WHEEL_DELTA.set(PENDING_WHEEL_DELTA.get().saturating_add(i32::from(delta)));
        }
        SELECTION_STATE.set(state);
        dispatch_action(action);
        if action.swallow {
            return 1;
        }
    }
    unsafe { CallNextHookEx(null_mut(), code, wparam, lparam) }
}

unsafe extern "system" fn keyboard_hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && lparam != 0 {
        let info = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
        let mut state = SELECTION_STATE.get();
        let prev_ticks = state.wheel_ticks;
        let action = state.on_key(wparam as u32, info.vkCode);
        if state.wheel_ticks != prev_ticks {
            PENDING_WHEEL_DELTA.set(
                PENDING_WHEEL_DELTA
                    .get()
                    .saturating_add(i32::from(state.last_wheel_delta)),
            );
        }
        SELECTION_STATE.set(state);
        dispatch_action(action);
        if action.swallow {
            return 1;
        }
    }
    unsafe { CallNextHookEx(null_mut(), code, wparam, lparam) }
}

fn sync_scroll_worker(state: SelectionState) {
    let delta = PENDING_WHEEL_DELTA.replace(0);
    SCROLL_WORKER.with(|slot| {
        if let Some(worker) = slot.borrow().as_ref() {
            worker.sync_selection(state, delta);
        }
    });
}

fn pause_scroll_worker() {
    PENDING_WHEEL_DELTA.set(0);
    SCROLL_WORKER.with(|slot| {
        if let Some(worker) = slot.borrow().as_ref() {
            worker.pause();
        }
    });
}

fn apply_worker_scroll_update(hwnd: HWND) {
    let update = SCROLL_WORKER.with(|slot| {
        slot.borrow()
            .as_ref()
            .and_then(RegionScrollWorker::latest_visual_update)
    });
    let Some(update) = update else {
        return;
    };
    let mut state = SELECTION_STATE.get();
    if !is_scroll_phase(state.phase)
        || state.start_x != update.start_x
        || state.start_y != update.start_y
    {
        return;
    }
    if update.scrolled {
        state.scrolled = true;
    }
    let anchor_changed = state.update_scroll_anchor(update.visual_start_y);
    SELECTION_STATE.set(state);
    if anchor_changed && show_overlay_rect(hwnd, state.visual_rect()) {
        check_capture_exclusion(hwnd, &mut state);
    }
}

fn hide_and_quit(hwnd: HWND) {
    unsafe {
        ShowWindow(hwnd, SW_HIDE);
        PostQuitMessage(0);
    }
}

fn is_scroll_phase(phase: SelectionPhase) -> bool {
    matches!(
        phase,
        SelectionPhase::Dragging | SelectionPhase::HoldingTrigger
    )
}

fn check_capture_exclusion(hwnd: HWND, state: &mut SelectionState) {
    if !SHOWN_ONCE.replace(true) && !verify_capture_exclusion(hwnd) {
        state.phase = SelectionPhase::ProtectionFailed;
        SELECTION_STATE.set(*state);
        hide_and_quit(hwnd);
    }
}

unsafe extern "system" fn overlay_wnd_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_NCCALCSIZE | WM_NCPAINT | WM_NCACTIVATE => 0,
        WM_ERASEBKGND => 1,
        WM_MOUSEACTIVATE => MA_NOACTIVATEANDEAT as LRESULT,
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        WM_PAINT => {
            paint_overlay(hwnd);
            0
        }
        WM_REGION_SYNC => {
            SYNC_QUEUED.set(false);
            let mut state = SELECTION_STATE.get();
            match state.phase {
                SelectionPhase::Armed => {
                    pause_scroll_worker();
                    if show_overlay_crosshair(hwnd, state.current_x, state.current_y) {
                        check_capture_exclusion(hwnd, &mut state);
                    }
                }
                SelectionPhase::HoldingTrigger => {
                    sync_scroll_worker(state);
                    let rect = state.visual_rect();
                    let has_rect = rect.width() >= 2 && rect.height() >= 2;
                    let shown = if has_rect {
                        show_overlay_rect(hwnd, rect)
                    } else {
                        show_overlay_crosshair(hwnd, state.current_x, state.current_y)
                    };
                    if shown {
                        check_capture_exclusion(hwnd, &mut state);
                    }
                }
                SelectionPhase::Dragging => {
                    sync_scroll_worker(state);
                    if show_overlay_rect(hwnd, state.visual_rect()) {
                        check_capture_exclusion(hwnd, &mut state);
                    }
                }
                SelectionPhase::Cancelling => {
                    pause_scroll_worker();
                    unsafe { ShowWindow(hwnd, SW_HIDE) };
                    if !CANCEL_TIMER_ARMED.replace(true) {
                        unsafe { SetTimer(hwnd, TIMER_CANCEL_RELEASE_ID, CANCEL_RELEASE_MS, None) };
                    }
                }
                _ => {
                    pause_scroll_worker();
                    unsafe {
                        ShowWindow(hwnd, SW_HIDE);
                    }
                }
            }
            0
        }
        WM_REGION_SCROLL_SYNC => {
            apply_worker_scroll_update(hwnd);
            0
        }
        WM_REGION_FINISH => {
            hide_and_quit(hwnd);
            0
        }
        WM_TIMER => {
            let mut state = SELECTION_STATE.get();
            match wparam {
                TIMER_CANCEL_RELEASE_ID => {
                    unsafe {
                        KillTimer(hwnd, TIMER_CANCEL_RELEASE_ID);
                    }
                    CANCEL_TIMER_ARMED.set(false);
                    if state.on_cancel_release_timeout() {
                        SELECTION_STATE.set(state);
                        hide_and_quit(hwnd);
                    }
                }
                TIMER_DEADLINE_ID => {
                    unsafe {
                        KillTimer(hwnd, TIMER_DEADLINE_ID);
                    }
                    if state.on_deadline_timeout() {
                        SELECTION_STATE.set(state);
                        hide_and_quit(hwnd);
                    }
                }
                _ => {}
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

fn run_selection_session(
    trigger_guard: Option<PendingHandoffGuard>,
) -> Result<Option<(SelectionState, Option<RegionScrollCanvas>)>, String> {
    if super::automation_suspended() {
        return Err("Area selection is disabled during restricted mode.".into());
    }
    let overlay = RegionOverlay::create(overlay_wnd_proc)?;
    let _scope = SessionScope::enter(overlay.hwnd);
    let _session_active;
    let _mouse = HookGuard::install(WH_MOUSE_LL, mouse_hook_proc, overlay.instance)?;
    let _keyboard = HookGuard::install(WH_KEYBOARD_LL, keyboard_hook_proc, overlay.instance)?;
    let initial_state = match trigger_guard {
        Some(guard) => {
            let (active, handoff) = guard.claim();
            _session_active = active;
            let Some(handoff) = handoff else {
                return Ok(None);
            };
            SelectionState::from_mouse_trigger(handoff)
        }
        None => {
            _session_active = begin_region_session();
            let mut cursor: POINT = unsafe { std::mem::zeroed() };
            let _ = unsafe { GetCursorPos(&mut cursor) };
            SelectionState::armed_at(cursor.x, cursor.y)
        }
    };
    SELECTION_STATE.set(initial_state);
    if matches!(
        initial_state.phase,
        SelectionPhase::Selected | SelectionPhase::Cancelled
    ) {
        return Ok(
            (initial_state.phase == SelectionPhase::Selected).then_some((initial_state, None))
        );
    }
    let worker = RegionScrollWorker::start(overlay.hwnd, WM_REGION_SCROLL_SYNC);
    if is_scroll_phase(initial_state.phase) {
        worker.sync_selection(initial_state, i32::from(initial_state.last_wheel_delta));
    }
    SCROLL_WORKER.with(|slot| *slot.borrow_mut() = Some(worker));
    unsafe {
        SetTimer(overlay.hwnd, TIMER_DEADLINE_ID, SELECTION_DEADLINE_MS, None);
    }
    let _timers = SessionTimers(overlay.hwnd);
    SYNC_QUEUED.set(true);
    unsafe {
        PostMessageW(overlay.hwnd, WM_REGION_SYNC, 0, 0);
    }

    let mut message: MSG = unsafe { std::mem::zeroed() };
    while unsafe { GetMessageW(&mut message, null_mut(), 0, 0) } > 0 {
        unsafe {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }

    overlay.hide();
    let mut final_state = SELECTION_STATE.get();
    let (scroll_canvas, worker_scrolled) = SCROLL_WORKER
        .with(|slot| slot.borrow_mut().take())
        .map_or((None, false), RegionScrollWorker::finish);
    if worker_scrolled {
        final_state.scrolled = true;
    }

    match final_state.phase {
        SelectionPhase::Selected => Ok(Some((final_state, scroll_canvas))),
        SelectionPhase::Cancelled => Ok(None),
        SelectionPhase::TimedOut => {
            Err("Area selection timed out. Press the shortcut to try again.".into())
        }
        SelectionPhase::ProtectionFailed => {
            Err("Windows did not keep capture exclusion active on the selection overlay.".into())
        }
        _ => Ok(None),
    }
}

pub(super) fn capture_region() -> Result<CapturedImageOutcome, String> {
    finalize_region_capture(run_selection_session(None)?)
}

pub(super) fn capture_region_from_mouse_trigger(
    guard: PendingHandoffGuard,
) -> Result<CapturedImageOutcome, String> {
    finalize_region_capture(run_selection_session(Some(guard))?)
}
