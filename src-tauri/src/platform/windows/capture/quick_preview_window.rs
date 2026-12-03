use super::{
    quick_preview_hotkeys::PreviewHotkeyState,
    quick_preview_layout::{
        CURSOR_GAP_DIP, PreviewRect, SCREEN_MARGIN_DIP, compute_anchor_rect, scale_dip,
    },
    quick_preview_measure::{LayoutMetrics, monitor_work_area_at},
    quick_preview_paint::BORDER_COLOR,
};
use std::{
    ffi::c_void,
    mem::size_of,
    ptr::{null, null_mut},
    sync::atomic::{AtomicU64, Ordering},
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
    Graphics::{
        Dwm::{
            DWM_WINDOW_CORNER_PREFERENCE, DWMWA_BORDER_COLOR, DWMWA_EXCLUDED_FROM_PEEK,
            DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
        },
        Gdi::{InvalidateRect, UpdateWindow},
    },
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Controls::SetWindowTheme,
        WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, GetCursorPos, GetWindowDisplayAffinity, HWND_TOPMOST,
            IsWindowVisible, KillTimer, LWA_ALPHA, RegisterClassW, SW_HIDE, SW_SHOWNOACTIVATE,
            SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_NOREDRAW, SWP_NOSIZE,
            SetLayeredWindowAttributes, SetTimer, SetWindowDisplayAffinity, SetWindowPos,
            ShowWindow, UnregisterClassW, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
            WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
        },
    },
};

pub(super) const FOLLOW_CURSOR_TIMER_ID: usize = 0x4f61;
const FOLLOW_CURSOR_INTERVAL_MS: u32 = 24;
const EXCLUDE_FROM_CAPTURE: u32 = 0x11;
const NO_CAPTURE_RESTRICTION: u32 = 0;
const CARD_ALPHA: u8 = 246;
const EMPTY_WIDE: [u16; 1] = [0];

static PREVIEW_CLASS_SEQ: AtomicU64 = AtomicU64::new(1);

pub(super) struct PreviewWindow {
    pub(super) hwnd: HWND,
    class_name: Vec<u16>,
    instance: *mut c_void,
}

impl PreviewWindow {
    pub(super) fn create(
        wnd_proc: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
    ) -> Result<Self, String> {
        let instance = unsafe { GetModuleHandleW(null()) };
        let seq = PREVIEW_CLASS_SEQ.fetch_add(1, Ordering::Relaxed);
        let class_name: Vec<u16> = format!("OttoQuickPreview-{}-{seq}\0", std::process::id())
            .encode_utf16()
            .collect();
        let class = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: null_mut(),
            hCursor: null_mut(),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: class_name.as_ptr(),
        };
        if unsafe { RegisterClassW(&class) } == 0 {
            return Err("Cannot initialize the quick answer preview overlay.".into());
        }
        let ex_style =
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE;
        let hwnd = unsafe {
            CreateWindowExW(
                ex_style,
                class_name.as_ptr(),
                EMPTY_WIDE.as_ptr(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                instance,
                null(),
            )
        };
        if hwnd.is_null() {
            unsafe {
                UnregisterClassW(class_name.as_ptr(), instance);
            }
            return Err("Cannot create the quick answer preview overlay.".into());
        }
        configure_preview_window(hwnd)?;
        Ok(Self {
            hwnd,
            class_name,
            instance,
        })
    }
}

impl Drop for PreviewWindow {
    fn drop(&mut self) {
        unsafe {
            if !self.hwnd.is_null() {
                ShowWindow(self.hwnd, SW_HIDE);
                DestroyWindow(self.hwnd);
            }
            UnregisterClassW(self.class_name.as_ptr(), self.instance);
        }
    }
}

fn configure_preview_window(hwnd: HWND) -> Result<(), String> {
    if unsafe { SetLayeredWindowAttributes(hwnd, 0, CARD_ALPHA, LWA_ALPHA) } == 0 {
        return Err("Cannot configure the quick answer preview layer.".into());
    }
    let corner = DWMWCP_ROUND;
    let _ = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            (&raw const corner).cast(),
            size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
        )
    };
    let border = BORDER_COLOR;
    let _ = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR as u32,
            (&raw const border).cast(),
            size_of::<u32>() as u32,
        )
    };
    let excluded_from_peek = 1i32;
    let _ = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_EXCLUDED_FROM_PEEK as u32,
            (&raw const excluded_from_peek).cast(),
            size_of::<i32>() as u32,
        )
    };
    let _ = unsafe { SetWindowTheme(hwnd, EMPTY_WIDE.as_ptr(), EMPTY_WIDE.as_ptr()) };
    let _ = apply_capture_protection(hwnd, true);
    Ok(())
}

pub(super) fn apply_capture_protection(hwnd: HWND, enabled: bool) -> bool {
    let target = if enabled {
        EXCLUDE_FROM_CAPTURE
    } else {
        NO_CAPTURE_RESTRICTION
    };
    let mut current = 0u32;
    if unsafe { GetWindowDisplayAffinity(hwnd, &mut current) } != 0 && current == target {
        return true;
    }
    if unsafe { SetWindowDisplayAffinity(hwnd, target) } == 0 {
        return false;
    }
    let mut verified = 0u32;
    unsafe { GetWindowDisplayAffinity(hwnd, &mut verified) != 0 && verified == target }
}

pub(super) fn verify_capture_exclusion(hwnd: HWND) -> bool {
    let mut affinity = 0u32;
    unsafe {
        GetWindowDisplayAffinity(hwnd, &mut affinity) != 0 && affinity == EXCLUDE_FROM_CAPTURE
    }
}

pub(super) fn current_cursor() -> (i32, i32) {
    let mut point: POINT = unsafe { std::mem::zeroed() };
    if unsafe { GetCursorPos(&mut point) } != 0 {
        (point.x, point.y)
    } else {
        (240, 240)
    }
}

pub(super) fn sync_follow_timer(hwnd: HWND, should_track: bool, active: &mut bool) {
    if should_track == *active {
        return;
    }
    if should_track {
        let id = unsafe {
            SetTimer(
                hwnd,
                FOLLOW_CURSOR_TIMER_ID,
                FOLLOW_CURSOR_INTERVAL_MS,
                None,
            )
        };
        *active = id != 0;
    } else {
        unsafe { KillTimer(hwnd, FOLLOW_CURSOR_TIMER_ID) };
        *active = false;
    }
}

pub(super) fn repaint_now(hwnd: HWND) {
    unsafe {
        InvalidateRect(hwnd, null(), 0);
        UpdateWindow(hwnd);
    }
}

pub(super) fn hide_window_if_visible(hwnd: HWND) {
    if unsafe { IsWindowVisible(hwnd) != 0 } {
        unsafe { ShowWindow(hwnd, SW_HIDE) };
    }
}

pub(super) fn show_window_at(hwnd: HWND, rect: PreviewRect) {
    let already_visible = unsafe { IsWindowVisible(hwnd) != 0 };
    unsafe {
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            rect.left,
            rect.top,
            rect.width(),
            rect.height(),
            SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOREDRAW,
        );
        if !already_visible {
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
    }
    repaint_now(hwnd);
}

pub(super) fn move_window_to(hwnd: HWND, rect: PreviewRect) {
    unsafe {
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            rect.left,
            rect.top,
            0,
            0,
            SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOSIZE,
        );
    }
}

pub(super) enum WindowSyncPlan {
    Hide {
        capture_protected: bool,
    },
    Show {
        capture_protected: bool,
        rect: PreviewRect,
        scrollable: bool,
        has_multiple_turns: bool,
        track_cursor: bool,
    },
}

#[derive(Default)]
pub(super) struct PreviewThreadState {
    pub(super) hotkeys: PreviewHotkeyState,
    pub(super) follow_timer_active: bool,
}

pub(super) fn anchor_rect_for(cursor: (i32, i32), layout: LayoutMetrics) -> PreviewRect {
    let work_area = monitor_work_area_at(cursor.0, cursor.1);
    compute_anchor_rect(
        cursor.0,
        cursor.1,
        layout.width,
        layout.height,
        work_area,
        scale_dip(CURSOR_GAP_DIP, layout.dpi),
        scale_dip(SCREEN_MARGIN_DIP, layout.dpi),
    )
}

pub(super) fn hide_preview_window(hwnd: HWND, state: &mut PreviewThreadState) {
    hide_window_if_visible(hwnd);
    state.hotkeys.unregister_all(hwnd);
    sync_follow_timer(hwnd, false, &mut state.follow_timer_active);
}

pub(super) fn apply_sync_plan(hwnd: HWND, plan: WindowSyncPlan, state: &mut PreviewThreadState) {
    match plan {
        WindowSyncPlan::Hide { capture_protected } => {
            let _ = apply_capture_protection(hwnd, capture_protected);
            hide_preview_window(hwnd, state);
        }
        WindowSyncPlan::Show {
            capture_protected,
            rect,
            scrollable,
            has_multiple_turns,
            track_cursor,
        } => {
            let protected_ok = apply_capture_protection(hwnd, capture_protected);
            if capture_protected && (!protected_ok || !verify_capture_exclusion(hwnd)) {
                hide_preview_window(hwnd, state);
                return;
            }
            show_window_at(hwnd, rect);
            state
                .hotkeys
                .sync(hwnd, true, scrollable, has_multiple_turns);
            sync_follow_timer(hwnd, track_cursor, &mut state.follow_timer_active);
        }
    }
}
