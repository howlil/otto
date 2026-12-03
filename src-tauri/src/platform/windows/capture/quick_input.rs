use super::{
    quick_input_window::{
        INPUT_GAP_DIP, INPUT_HEIGHT_DIP, INPUT_WIDTH_DIP, QuickInputWindow, compute_input_rect,
        input_system_dpi,
    },
    quick_preview_layout::{PreviewRect, SCREEN_MARGIN_DIP, scale_dip},
    quick_preview_measure::monitor_work_area_at,
    quick_preview_window::current_cursor,
};
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowRect, IsWindowVisible},
};

#[derive(Default)]
pub(super) struct InputEffects {
    pub(super) open: bool,
    pub(super) close: bool,
    pub(super) capture_protection: Option<bool>,
}

impl InputEffects {
    pub(super) fn apply(
        self,
        preview_hwnd: HWND,
        quick_input: &mut QuickInputState,
        capture_protected: bool,
    ) -> bool {
        let protected_ok = match self.capture_protection {
            Some(enabled) => quick_input.set_capture_protection(enabled),
            None => true,
        };
        if self.close {
            quick_input.close(false);
        } else if self.open {
            quick_input.open_for_preview(preview_hwnd, capture_protected);
        }
        protected_ok
    }
}

fn visible_window_rect(hwnd: HWND) -> Option<PreviewRect> {
    if unsafe { IsWindowVisible(hwnd) == 0 } {
        return None;
    }
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    (unsafe { GetWindowRect(hwnd, &mut rect) } != 0).then_some(PreviewRect {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    })
}

pub(super) struct QuickInputState {
    window: Option<QuickInputWindow>,
    visible: bool,
    capture_protected: bool,
}

impl QuickInputState {
    pub(super) fn new() -> Self {
        Self {
            window: QuickInputWindow::create().ok(),
            visible: false,
            capture_protected: true,
        }
    }

    pub(super) fn open_for_preview(&mut self, preview_hwnd: HWND, capture_protected: bool) {
        self.open(
            visible_window_rect(preview_hwnd),
            current_cursor(),
            capture_protected,
        );
    }

    pub(super) fn open(
        &mut self,
        anchor: Option<PreviewRect>,
        cursor: (i32, i32),
        capture_protected: bool,
    ) {
        self.capture_protected = capture_protected;
        if self.window.is_none() {
            self.window = QuickInputWindow::create().ok();
        }
        let Some(window) = self.window.as_mut() else {
            return;
        };
        let prev_foreground = if self.visible {
            None
        } else {
            let fg = unsafe { GetForegroundWindow() };
            (!fg.is_null() && fg != window.hwnd && fg != window.edit_hwnd).then_some(fg)
        };
        let dpi = input_system_dpi();
        let width = scale_dip(INPUT_WIDTH_DIP, dpi);
        let height = scale_dip(INPUT_HEIGHT_DIP, dpi);
        let gap = scale_dip(INPUT_GAP_DIP, dpi);
        let margin = scale_dip(SCREEN_MARGIN_DIP, dpi);
        let work_area = match anchor {
            Some(rect) => monitor_work_area_at(
                rect.left.saturating_add(rect.width() / 2),
                rect.top.saturating_add(rect.height() / 2),
            ),
            None => monitor_work_area_at(cursor.0, cursor.1),
        };
        let rect = compute_input_rect(anchor, cursor, width, height, work_area, gap, margin);
        if !self.visible {
            window.clear_text();
        }
        self.visible = window.show_at(rect, dpi, capture_protected, prev_foreground);
    }

    pub(super) fn close(&mut self, restore_focus: bool) {
        if !self.visible {
            return;
        }
        self.visible = false;
        if let Some(window) = self.window.as_mut() {
            window.clear_text();
            window.hide_and_restore_focus(restore_focus);
        }
    }

    pub(super) fn set_capture_protection(&mut self, enabled: bool) -> bool {
        self.capture_protected = enabled;
        if let Some(window) = self.window.as_mut() {
            let ok = window.set_capture_protection(enabled);
            if !ok && enabled {
                self.visible = false;
            }
            return ok;
        }
        true
    }

    pub(super) fn take_submission(&mut self) -> Option<String> {
        if !self.visible {
            return None;
        }
        let text = self
            .window
            .as_ref()
            .map(QuickInputWindow::read_trimmed_text)
            .unwrap_or_default();
        self.close(true);
        (!text.is_empty()).then_some(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::windows::capture::quick_preview_window::verify_capture_exclusion;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetWindowLongPtrW, GetWindowTextLengthW, WS_EX_APPWINDOW, WS_EX_LAYERED,
        WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
    };

    #[test]
    fn quick_input_window_is_interactive_tool_window_untitled_and_respects_capture_protection() {
        let mut window = QuickInputWindow::create().expect("quick input window creates");
        assert_eq!(unsafe { GetWindowTextLengthW(window.hwnd) }, 0);

        let ex_style = unsafe { GetWindowLongPtrW(window.hwnd, GWL_EXSTYLE) } as u32;
        let required = WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED;
        assert_eq!(ex_style & required, required);
        assert_eq!(ex_style & WS_EX_APPWINDOW, 0);
        assert_eq!(ex_style & WS_EX_NOACTIVATE, 0);
        assert_eq!(ex_style & WS_EX_TRANSPARENT, 0);

        assert!(window.set_capture_protection(true));
        assert!(verify_capture_exclusion(window.hwnd));

        assert!(window.set_capture_protection(false));
        assert!(!verify_capture_exclusion(window.hwnd));

        assert!(window.set_capture_protection(true));
        assert!(verify_capture_exclusion(window.hwnd));
    }
}
