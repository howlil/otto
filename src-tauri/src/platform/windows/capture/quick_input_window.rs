use super::{
    quick_preview_layout::{PreviewRect, compute_anchor_rect, scale_dip},
    quick_preview_paint::BORDER_COLOR,
    quick_preview_window::{apply_capture_protection, verify_capture_exclusion},
};
use std::{
    ffi::c_void,
    mem::size_of,
    ptr::{null, null_mut},
    sync::atomic::{AtomicU64, Ordering},
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::{Dwm as dwm, Gdi as gdi},
    System::LibraryLoader::GetModuleHandleW,
    UI::{Controls::SetWindowTheme, Input::KeyboardAndMouse as kb, WindowsAndMessaging as wm},
};

pub(super) const WM_QUICK_INPUT_SUBMIT: u32 = wm::WM_APP + 43;
pub(super) const WM_QUICK_INPUT_CANCEL: u32 = wm::WM_APP + 44;
pub(super) const WM_QUICK_INPUT_BLUR: u32 = wm::WM_APP + 45;
pub(super) const INPUT_WIDTH_DIP: i32 = 360;
pub(super) const INPUT_HEIGHT_DIP: i32 = 40;
pub(super) const INPUT_GAP_DIP: i32 = 8;

const INPUT_PAD_X_DIP: i32 = 12;
const INPUT_FONT_DIP: i32 = 13;
const CARD_ALPHA: u8 = 248;
const BG_COLOR: u32 = 0x0014_1110;
const TEXT_COLOR: u32 = 0x00FA_FAFA;
const EM_SETCUEBANNER: u32 = 0x1501;
const EMPTY_WIDE: [u16; 1] = [0];
const CUE_TEXT: &str = "Follow up in this session… (Enter to send · Esc)";

static INPUT_CLASS_SEQ: AtomicU64 = AtomicU64::new(1);

pub(super) fn compute_input_rect(
    anchor: Option<PreviewRect>,
    cursor: (i32, i32),
    width: i32,
    height: i32,
    work_area: PreviewRect,
    gap: i32,
    margin: i32,
) -> PreviewRect {
    let Some(preview) = anchor else {
        return compute_anchor_rect(cursor.0, cursor.1, width, height, work_area, gap, margin);
    };
    let (w, h) = (width.max(1), height.max(1));
    let min_l = work_area.left.saturating_add(margin);
    let max_l = work_area
        .right
        .saturating_sub(margin)
        .saturating_sub(w)
        .max(min_l);
    let left = preview
        .left
        .saturating_add(preview.width() / 2)
        .saturating_sub(w / 2)
        .clamp(min_l, max_l);
    let min_t = work_area.top.saturating_add(margin);
    let max_t = work_area
        .bottom
        .saturating_sub(margin)
        .saturating_sub(h)
        .max(min_t);
    let below = preview.bottom.saturating_add(gap);
    let top = if below.saturating_add(h) <= work_area.bottom.saturating_sub(margin) {
        below
    } else {
        preview.top.saturating_sub(gap).saturating_sub(h)
    }
    .clamp(min_t, max_t);
    PreviewRect {
        left,
        top,
        right: left.saturating_add(w),
        bottom: top.saturating_add(h),
    }
}

pub(super) fn input_system_dpi() -> i32 {
    unsafe {
        let dc = gdi::GetDC(null_mut());
        if dc.is_null() {
            return 96;
        }
        let dpi = gdi::GetDeviceCaps(dc, gdi::LOGPIXELSY as i32);
        gdi::ReleaseDC(null_mut(), dc);
        if dpi > 0 { dpi } else { 96 }
    }
}

pub(super) struct QuickInputWindow {
    pub(super) hwnd: HWND,
    pub(super) edit_hwnd: HWND,
    class_name: Vec<u16>,
    instance: *mut c_void,
    bg_brush: gdi::HBRUSH,
    font: gdi::HFONT,
    font_dpi: i32,
    prev_foreground: Option<HWND>,
}

impl QuickInputWindow {
    pub(super) fn create() -> Result<Self, String> {
        let instance = unsafe { GetModuleHandleW(null()) };
        let seq = INPUT_CLASS_SEQ.fetch_add(1, Ordering::Relaxed);
        let class_name: Vec<u16> = format!("OttoQuickInput-{}-{seq}\0", std::process::id())
            .encode_utf16()
            .collect();
        let mut class: wm::WNDCLASSW = unsafe { std::mem::zeroed() };
        class.lpfnWndProc = Some(input_wnd_proc);
        class.hInstance = instance;
        class.lpszClassName = class_name.as_ptr();
        if unsafe { wm::RegisterClassW(&class) } == 0 {
            return Err("Cannot initialize the quick follow-up input bar.".into());
        }
        let ex_style = wm::WS_EX_TOOLWINDOW | wm::WS_EX_TOPMOST | wm::WS_EX_LAYERED;
        let style = wm::WS_POPUP | wm::WS_CLIPCHILDREN;
        let hwnd = unsafe {
            wm::CreateWindowExW(
                ex_style,
                class_name.as_ptr(),
                EMPTY_WIDE.as_ptr(),
                style,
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
            unsafe { wm::UnregisterClassW(class_name.as_ptr(), instance) };
            return Err("Cannot create the quick follow-up input bar.".into());
        }
        let bg_brush = unsafe { gdi::CreateSolidBrush(BG_COLOR) };
        unsafe { wm::SetWindowLongPtrW(hwnd, wm::GWLP_USERDATA, bg_brush as isize) };
        configure_input_window(hwnd)?;
        let edit_hwnd = create_edit_child(hwnd, instance)?;
        let dpi = input_system_dpi();
        let font = create_input_font(dpi);
        if !font.is_null() {
            unsafe { wm::SendMessageW(edit_hwnd, wm::WM_SETFONT, font as WPARAM, 0) };
        }
        Ok(Self {
            hwnd,
            edit_hwnd,
            class_name,
            instance,
            bg_brush,
            font,
            font_dpi: dpi,
            prev_foreground: None,
        })
    }

    pub(super) fn show_at(
        &mut self,
        rect: PreviewRect,
        dpi: i32,
        capture_protected: bool,
        prev_foreground: Option<HWND>,
    ) -> bool {
        let protected_ok = apply_capture_protection(self.hwnd, capture_protected);
        if capture_protected && (!protected_ok || !verify_capture_exclusion(self.hwnd)) {
            self.hide_and_restore_focus(false);
            return false;
        }
        if prev_foreground.is_some() {
            self.prev_foreground = prev_foreground;
        }
        if dpi != self.font_dpi {
            let next_font = create_input_font(dpi);
            if !next_font.is_null() {
                unsafe { wm::SendMessageW(self.edit_hwnd, wm::WM_SETFONT, next_font as WPARAM, 0) };
                if !self.font.is_null() {
                    unsafe { gdi::DeleteObject(self.font as _) };
                }
                (self.font, self.font_dpi) = (next_font, dpi);
            }
        }
        let (w, h) = (rect.width().max(1), rect.height().max(1));
        let pad_x = scale_dip(INPUT_PAD_X_DIP, dpi);
        let edit_h = scale_dip(20, dpi).min((h - 4).max(1));
        unsafe {
            wm::SetWindowPos(
                self.hwnd,
                wm::HWND_TOPMOST,
                rect.left,
                rect.top,
                w,
                h,
                wm::SWP_NOOWNERZORDER,
            );
            wm::MoveWindow(
                self.edit_hwnd,
                pad_x,
                ((h - edit_h) / 2).max(1),
                (w - pad_x * 2).max(20),
                edit_h,
                1,
            );
            wm::ShowWindow(self.hwnd, wm::SW_SHOW);
            wm::SetForegroundWindow(self.hwnd);
            kb::SetFocus(self.edit_hwnd);
            gdi::InvalidateRect(self.hwnd, null(), 0);
            gdi::UpdateWindow(self.hwnd);
        }
        true
    }

    pub(super) fn hide_and_restore_focus(&mut self, restore: bool) {
        if unsafe { wm::IsWindowVisible(self.hwnd) != 0 } {
            unsafe { wm::ShowWindow(self.hwnd, wm::SW_HIDE) };
        }
        if let Some(target) = self.prev_foreground.take()
            && restore
            && unsafe { wm::IsWindow(target) != 0 }
        {
            unsafe { wm::SetForegroundWindow(target) };
        }
    }

    pub(super) fn read_trimmed_text(&self) -> String {
        let len = unsafe { wm::GetWindowTextLengthW(self.edit_hwnd) };
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; len as usize + 1];
        let written =
            unsafe { wm::GetWindowTextW(self.edit_hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        if written <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..written as usize])
            .trim()
            .to_owned()
    }

    pub(super) fn clear_text(&self) {
        unsafe { wm::SetWindowTextW(self.edit_hwnd, EMPTY_WIDE.as_ptr()) };
    }

    pub(super) fn set_capture_protection(&mut self, enabled: bool) -> bool {
        let ok = apply_capture_protection(self.hwnd, enabled);
        if enabled && (!ok || !verify_capture_exclusion(self.hwnd)) {
            self.hide_and_restore_focus(false);
            return false;
        }
        ok
    }
}

impl Drop for QuickInputWindow {
    fn drop(&mut self) {
        unsafe {
            if !self.hwnd.is_null() {
                wm::ShowWindow(self.hwnd, wm::SW_HIDE);
                wm::DestroyWindow(self.hwnd);
            }
            if !self.font.is_null() {
                gdi::DeleteObject(self.font as _);
            }
            if !self.bg_brush.is_null() {
                gdi::DeleteObject(self.bg_brush as _);
            }
            wm::UnregisterClassW(self.class_name.as_ptr(), self.instance);
        }
    }
}

fn set_dwm_attr<T>(hwnd: HWND, attr: i32, value: &T) {
    let _ = unsafe {
        dwm::DwmSetWindowAttribute(
            hwnd,
            attr as u32,
            (value as *const T).cast(),
            size_of::<T>() as u32,
        )
    };
}

fn configure_input_window(hwnd: HWND) -> Result<(), String> {
    if unsafe { wm::SetLayeredWindowAttributes(hwnd, 0, CARD_ALPHA, wm::LWA_ALPHA) } == 0 {
        return Err("Cannot configure the quick follow-up layer.".into());
    }
    set_dwm_attr(
        hwnd,
        dwm::DWMWA_WINDOW_CORNER_PREFERENCE,
        &dwm::DWMWCP_ROUND,
    );
    set_dwm_attr(hwnd, dwm::DWMWA_BORDER_COLOR, &BORDER_COLOR);
    set_dwm_attr(hwnd, dwm::DWMWA_EXCLUDED_FROM_PEEK, &1i32);
    let _ = unsafe { SetWindowTheme(hwnd, EMPTY_WIDE.as_ptr(), EMPTY_WIDE.as_ptr()) };
    let _ = apply_capture_protection(hwnd, true);
    Ok(())
}

fn create_edit_child(parent: HWND, instance: *mut c_void) -> Result<HWND, String> {
    let class_name: Vec<u16> = "EDIT\0".encode_utf16().collect();
    let style = wm::WS_CHILD | wm::WS_VISIBLE | (wm::ES_AUTOHSCROLL as u32) | (wm::ES_LEFT as u32);
    let edit_hwnd = unsafe {
        wm::CreateWindowExW(
            0,
            class_name.as_ptr(),
            EMPTY_WIDE.as_ptr(),
            style,
            0,
            0,
            100,
            20,
            parent,
            null_mut(),
            instance,
            null(),
        )
    };
    if edit_hwnd.is_null() {
        return Err("Cannot create the follow-up text input.".into());
    }
    let _ = unsafe { SetWindowTheme(edit_hwnd, EMPTY_WIDE.as_ptr(), EMPTY_WIDE.as_ptr()) };
    let cue: Vec<u16> = format!("{CUE_TEXT}\0").encode_utf16().collect();
    unsafe {
        wm::SendMessageW(edit_hwnd, EM_SETCUEBANNER, 1, cue.as_ptr() as LPARAM);
        let prev = wm::SetWindowLongPtrW(
            edit_hwnd,
            wm::GWLP_WNDPROC,
            edit_subclass_proc as *const () as usize as isize,
        );
        wm::SetWindowLongPtrW(edit_hwnd, wm::GWLP_USERDATA, prev);
    }
    Ok(edit_hwnd)
}

fn create_input_font(dpi: i32) -> gdi::HFONT {
    let face: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
    unsafe {
        gdi::CreateFontW(
            -scale_dip(INPUT_FONT_DIP, dpi).max(9),
            0,
            0,
            0,
            gdi::FW_NORMAL as i32,
            0,
            0,
            0,
            gdi::DEFAULT_CHARSET as u32,
            gdi::OUT_DEFAULT_PRECIS as u32,
            0,
            gdi::CLEARTYPE_QUALITY as u32,
            gdi::DEFAULT_PITCH as u32,
            face.as_ptr(),
        )
    }
}

fn post_parent(hwnd: HWND, msg: u32) -> LRESULT {
    let parent = unsafe { wm::GetParent(hwnd) };
    if !parent.is_null() {
        unsafe { wm::PostMessageW(parent, msg, 0, 0) };
    }
    0
}

unsafe extern "system" fn edit_subclass_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        wm::WM_KEYDOWN
            if wparam == usize::from(kb::VK_RETURN)
                && (unsafe { kb::GetKeyState(i32::from(kb::VK_SHIFT)) } as u16 & 0x8000) == 0 =>
        {
            return post_parent(hwnd, WM_QUICK_INPUT_SUBMIT);
        }
        wm::WM_KEYDOWN if wparam == usize::from(kb::VK_ESCAPE) => {
            return post_parent(hwnd, WM_QUICK_INPUT_CANCEL);
        }
        wm::WM_CHAR if wparam == 0x0D || wparam == 0x1B => return 0,
        _ => {}
    }
    let orig = unsafe { wm::GetWindowLongPtrW(hwnd, wm::GWLP_USERDATA) };
    if orig != 0 {
        let proc: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT =
            unsafe { std::mem::transmute(orig) };
        return unsafe { wm::CallWindowProcW(Some(proc), hwnd, message, wparam, lparam) };
    }
    unsafe { wm::DefWindowProcW(hwnd, message, wparam, lparam) }
}

unsafe extern "system" fn input_wnd_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        wm::WM_ERASEBKGND => 1,
        wm::WM_CTLCOLOREDIT => unsafe {
            gdi::SetTextColor(wparam as *mut c_void, TEXT_COLOR);
            gdi::SetBkColor(wparam as *mut c_void, BG_COLOR);
            wm::GetWindowLongPtrW(hwnd, wm::GWLP_USERDATA) as LRESULT
        },
        wm::WM_PAINT => {
            unsafe {
                let mut paint: gdi::PAINTSTRUCT = std::mem::zeroed();
                let hdc = gdi::BeginPaint(hwnd, &mut paint);
                if !hdc.is_null() {
                    let mut client: RECT = std::mem::zeroed();
                    if wm::GetClientRect(hwnd, &mut client) != 0 {
                        let bg = wm::GetWindowLongPtrW(hwnd, wm::GWLP_USERDATA) as gdi::HBRUSH;
                        if !bg.is_null() {
                            gdi::FillRect(hdc, &client, bg);
                        }
                        let border = gdi::CreateSolidBrush(BORDER_COLOR);
                        if !border.is_null() {
                            gdi::FrameRect(hdc, &client, border);
                            gdi::DeleteObject(border as _);
                        }
                    }
                    gdi::EndPaint(hwnd, &paint);
                }
            }
            0
        }
        wm::WM_ACTIVATE => {
            if (wparam & 0xFFFF) == 0 {
                unsafe { wm::PostMessageW(hwnd, WM_QUICK_INPUT_BLUR, 0, 0) };
            }
            0
        }
        _ => unsafe { wm::DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compute_input_rect_places_below_preview_flips_above_near_bottom_and_falls_back_to_cursor() {
        let work = PreviewRect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        };
        let preview = PreviewRect {
            left: 700,
            top: 300,
            right: 1060,
            bottom: 480,
        };
        let below = compute_input_rect(Some(preview), (100, 100), 360, 40, work, 8, 12);
        assert_eq!(below.left, 700);
        assert_eq!(below.top, 488);
        assert_eq!(below.right, 1060);
        assert_eq!(below.bottom, 528);

        let low_preview = PreviewRect {
            left: 1700,
            top: 860,
            right: 1910,
            bottom: 1010,
        };
        let above = compute_input_rect(Some(low_preview), (100, 100), 360, 40, work, 8, 12);
        assert_eq!(above.right, 1908);
        assert_eq!(above.left, 1548);
        assert_eq!(above.bottom, 852);
        assert_eq!(above.top, 812);

        let fallback = compute_input_rect(None, (960, 500), 360, 40, work, 8, 12);
        let expected = compute_anchor_rect(960, 500, 360, 40, work, 8, 12);
        assert_eq!(fallback, expected);
    }
}
