use super::{
    quick_preview_layout::{
        MAX_PREVIEW_HEIGHT_DIP, MAX_PREVIEW_WIDTH_DIP, MIN_PREVIEW_WIDTH_DIP,
        PREVIEW_FOOTER_HEIGHT_DIP, PREVIEW_HEADER_HEIGHT_DIP, PREVIEW_PADDING_X_DIP,
        PREVIEW_PADDING_Y_DIP, PreviewRect, scale_dip,
    },
    quick_preview_state::QuickPreviewController,
};
use std::{ffi::c_void, mem::size_of, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::{POINT, RECT},
    Graphics::Gdi::{
        CLEARTYPE_QUALITY, CreateCompatibleDC, CreateFontW, DEFAULT_CHARSET, DEFAULT_PITCH,
        DT_CALCRECT, DT_EDITCONTROL, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_TOP, DT_WORDBREAK,
        DeleteDC, DeleteObject, DrawTextW, FW_NORMAL, FW_SEMIBOLD, GetDC, GetDeviceCaps,
        GetMonitorInfoW, HFONT, LOGPIXELSY, MONITOR_DEFAULTTONEAREST, MONITORINFO,
        MonitorFromPoint, OUT_DEFAULT_PRECIS, ReleaseDC, SelectObject,
    },
};

#[derive(Clone, Copy)]
pub(super) struct LayoutMetrics {
    pub(super) dpi: i32,
    pub(super) width: i32,
    pub(super) height: i32,
    pub(super) pad_x: i32,
    pub(super) pad_y: i32,
    pub(super) header_height: i32,
    pub(super) body_top: i32,
    pub(super) body_height: i32,
    pub(super) body_content_height: i32,
    pub(super) body_right: i32,
    pub(super) footer_top: i32,
    pub(super) footer_height: i32,
    pub(super) scrollbar_left: i32,
    pub(super) scrollbar_width: i32,
}

impl Default for LayoutMetrics {
    fn default() -> Self {
        Self {
            dpi: 96,
            width: 240,
            height: 76,
            pad_x: PREVIEW_PADDING_X_DIP,
            pad_y: PREVIEW_PADDING_Y_DIP,
            header_height: PREVIEW_HEADER_HEIGHT_DIP,
            body_top: 34,
            body_height: 0,
            body_content_height: 0,
            body_right: 226,
            footer_top: 46,
            footer_height: PREVIEW_FOOTER_HEIGHT_DIP,
            scrollbar_left: 230,
            scrollbar_width: 3,
        }
    }
}

pub(super) struct FontSet {
    pub(super) dpi: i32,
    pub(super) header: HFONT,
    pub(super) body: HFONT,
    pub(super) footer: HFONT,
}

impl FontSet {
    pub(super) fn create(dpi: i32) -> Self {
        Self {
            dpi,
            header: create_ui_font(scale_dip(12, dpi), FW_SEMIBOLD as i32),
            body: create_ui_font(scale_dip(13, dpi), FW_NORMAL as i32),
            footer: create_ui_font(scale_dip(11, dpi), FW_NORMAL as i32),
        }
    }
}

impl Drop for FontSet {
    fn drop(&mut self) {
        unsafe {
            if !self.header.is_null() {
                DeleteObject(self.header as _);
            }
            if !self.body.is_null() {
                DeleteObject(self.body as _);
            }
            if !self.footer.is_null() {
                DeleteObject(self.footer as _);
            }
        }
    }
}

pub(super) fn encode_wide(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

pub(super) fn ensure_fonts(fonts: &mut Option<FontSet>, dpi: i32) -> &FontSet {
    if fonts.as_ref().is_none_or(|current| current.dpi != dpi) {
        *fonts = Some(FontSet::create(dpi));
    }
    fonts.as_ref().unwrap()
}

pub(super) fn monitor_work_area_at(x: i32, y: i32) -> PreviewRect {
    let monitor = unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) };
    if !monitor.is_null() {
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            rcMonitor: RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
            rcWork: RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
            dwFlags: 0,
        };
        if unsafe { GetMonitorInfoW(monitor, &mut info) } != 0 {
            return PreviewRect {
                left: info.rcWork.left,
                top: info.rcWork.top,
                right: info.rcWork.right,
                bottom: info.rcWork.bottom,
            };
        }
    }
    PreviewRect {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1040,
    }
}

fn system_dpi() -> i32 {
    unsafe {
        let dc = GetDC(null_mut());
        if dc.is_null() {
            return 96;
        }
        let dpi = GetDeviceCaps(dc, LOGPIXELSY as i32);
        ReleaseDC(null_mut(), dc);
        if dpi > 0 { dpi } else { 96 }
    }
}

fn create_ui_font(height_px: i32, weight: i32) -> HFONT {
    let face: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
    unsafe {
        CreateFontW(
            -height_px.max(9),
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            0,
            CLEARTYPE_QUALITY as u32,
            DEFAULT_PITCH as u32,
            face.as_ptr(),
        )
    }
}

fn measure_single_line_width(dc: *mut c_void, font: HFONT, text: &str) -> i32 {
    if text.is_empty() {
        return 0;
    }
    let wide = encode_wide(text);
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    unsafe {
        let old = SelectObject(dc, font as _);
        DrawTextW(
            dc,
            wide.as_ptr(),
            wide.len() as i32,
            &mut rect,
            DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
        );
        SelectObject(dc, old);
    }
    rect.right - rect.left
}

fn measure_wrapped_text(dc: *mut c_void, font: HFONT, text: &str, max_width: i32) -> (i32, i32) {
    if text.is_empty() || max_width <= 0 {
        return (0, 0);
    }
    let wide = encode_wide(text);
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: max_width,
        bottom: 0,
    };
    unsafe {
        let old = SelectObject(dc, font as _);
        DrawTextW(
            dc,
            wide.as_ptr(),
            wide.len() as i32,
            &mut rect,
            DT_CALCRECT | DT_LEFT | DT_TOP | DT_WORDBREAK | DT_NOPREFIX | DT_EDITCONTROL,
        );
        SelectObject(dc, old);
    }
    (rect.right - rect.left, rect.bottom - rect.top)
}

fn with_measure_dc<T>(fallback: T, measure: impl FnOnce(*mut c_void) -> T) -> T {
    unsafe {
        let screen_dc = GetDC(null_mut());
        if screen_dc.is_null() {
            return fallback;
        }
        let dc = CreateCompatibleDC(screen_dc);
        let result = if dc.is_null() {
            fallback
        } else {
            let value = measure(dc);
            DeleteDC(dc);
            value
        };
        ReleaseDC(null_mut(), screen_dc);
        result
    }
}

pub(super) fn compute_layout(
    controller: &mut QuickPreviewController,
    fonts_slot: &mut Option<FontSet>,
) -> LayoutMetrics {
    let dpi = system_dpi();
    let max_width = scale_dip(MAX_PREVIEW_WIDTH_DIP, dpi);
    let min_width = scale_dip(MIN_PREVIEW_WIDTH_DIP, dpi);
    let max_height = scale_dip(MAX_PREVIEW_HEIGHT_DIP, dpi);
    let pad_x = scale_dip(PREVIEW_PADDING_X_DIP, dpi);
    let pad_y = scale_dip(PREVIEW_PADDING_Y_DIP, dpi);
    let header_height = scale_dip(PREVIEW_HEADER_HEIGHT_DIP, dpi);
    let footer_height = scale_dip(PREVIEW_FOOTER_HEIGHT_DIP, dpi);
    let body_gap = scale_dip(6, dpi);
    let footer_gap = scale_dip(8, dpi);
    let scrollbar_width = scale_dip(3, dpi).max(2);
    let scrollbar_gutter = scale_dip(8, dpi);
    let dot_space = scale_dip(16, dpi);
    let brand_space = scale_dip(36, dpi);

    let header_label = controller.displayed_header();
    let body_text = controller.displayed_body().to_owned();

    let (header_font, body_font, footer_font) = {
        let fonts = ensure_fonts(fonts_slot, dpi);
        (fonts.header, fonts.body, fonts.footer)
    };
    let (header_w, body_measured_w, body_measured_h) = with_measure_dc((min_width, 0, 0), |dc| {
        let hw =
            measure_single_line_width(dc, header_font, &header_label) + dot_space + brand_space;
        let max_text_w = (max_width - pad_x * 2 - scrollbar_gutter).max(60);
        let (bw, bh) = measure_wrapped_text(dc, body_font, &body_text, max_text_w);
        (hw, bw, bh)
    });

    let has_body = !body_text.trim().is_empty();
    let chrome_height = pad_y * 2
        + header_height
        + footer_gap
        + footer_height
        + if has_body { body_gap } else { 0 };
    let max_body_height = (max_height - chrome_height).max(scale_dip(48, dpi));
    let body_height = if has_body {
        body_measured_h.min(max_body_height)
    } else {
        0
    };
    let max_scroll = if has_body {
        (body_measured_h - body_height).max(0)
    } else {
        0
    };
    controller.sync_scroll_bounds(max_scroll);

    let footer_text = controller.footer_text();
    let footer_w = with_measure_dc(min_width, |dc| {
        measure_single_line_width(dc, footer_font, &footer_text)
    });

    let content_inner_w = header_w.max(footer_w).max(if has_body {
        body_measured_w + if max_scroll > 0 { scrollbar_gutter } else { 0 }
    } else {
        0
    });
    let width = (content_inner_w + pad_x * 2).clamp(min_width, max_width);
    let height = (chrome_height + body_height).min(max_height);
    let body_top = pad_y + header_height + if has_body { body_gap } else { 0 };
    let footer_top = height - pad_y - footer_height;
    let scrollbar_left = width - pad_x / 2 - scrollbar_width;
    let body_right = if max_scroll > 0 {
        scrollbar_left - scale_dip(5, dpi)
    } else {
        width - pad_x
    };

    LayoutMetrics {
        dpi,
        width,
        height,
        pad_x,
        pad_y,
        header_height,
        body_top,
        body_height,
        body_content_height: body_measured_h,
        body_right,
        footer_top,
        footer_height,
        scrollbar_left,
        scrollbar_width,
    }
}
