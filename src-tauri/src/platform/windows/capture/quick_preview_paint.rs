use super::{
    quick_preview_layout::scale_dip,
    quick_preview_measure::{FontSet, LayoutMetrics, encode_wide, ensure_fonts},
    quick_preview_state::{QuickPreviewController, QuickPreviewTone},
};
use std::{ffi::c_void, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Gdi::{
        BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateSolidBrush,
        DT_EDITCONTROL, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_TOP, DT_WORDBREAK,
        DeleteDC, DeleteObject, DrawTextW, Ellipse, EndPaint, FillRect, FrameRect, GetStockObject,
        IntersectClipRect, NULL_PEN, PAINTSTRUCT, RestoreDC, SRCCOPY, SaveDC, SelectObject,
        SetBkMode, SetTextColor, TRANSPARENT,
    },
    UI::WindowsAndMessaging::GetClientRect,
};

pub(super) const BORDER_COLOR: u32 = 0x0033_2D2B;
const BG_COLOR: u32 = 0x0014_1110;
const DIVIDER_COLOR: u32 = 0x0027_211F;
const TEXT_COLOR: u32 = 0x00FA_FAFA;
const MUTED_COLOR: u32 = 0x00A3_A3A3;
const SCROLL_TRACK_COLOR: u32 = 0x0026_2422;
const SCROLL_THUMB_COLOR: u32 = 0x0066_605B;
const DOT_WORKING_COLOR: u32 = 0x00FA_A560;
const DOT_ATTENTION_COLOR: u32 = 0x003B_B5F5;
const DOT_READY_COLOR: u32 = 0x0080_DE4A;
const DOT_ERROR_COLOR: u32 = 0x0071_71F8;
const DOT_STOPPED_COLOR: u32 = 0x00A3_A3A3;

fn status_dot_color(controller: &QuickPreviewController) -> u32 {
    if controller
        .notice
        .as_ref()
        .is_some_and(|notice| notice.is_error)
    {
        return DOT_ERROR_COLOR;
    }
    if controller.is_viewing_history_turn() {
        return DOT_READY_COLOR;
    }
    match controller.content.as_ref().map(|item| item.tone) {
        Some(QuickPreviewTone::Completed) => DOT_READY_COLOR,
        Some(QuickPreviewTone::Attention) => DOT_ATTENTION_COLOR,
        Some(QuickPreviewTone::Error) => DOT_ERROR_COLOR,
        Some(QuickPreviewTone::Stopped) => DOT_STOPPED_COLOR,
        _ => DOT_WORKING_COLOR,
    }
}

pub(super) fn paint_card(
    hwnd: HWND,
    controller: &QuickPreviewController,
    layout: LayoutMetrics,
    fonts_slot: &mut Option<FontSet>,
) {
    let dot_color = status_dot_color(controller);
    let status_label = controller.displayed_header();
    let body_text = controller.displayed_body().to_owned();
    let footer_text = controller.footer_text();
    let footer_is_error = controller
        .notice
        .as_ref()
        .is_some_and(|notice| notice.is_error);
    let scroll_offset = controller.scroll_offset_px;
    let max_scroll = controller.max_scroll_px;
    let fonts = ensure_fonts(fonts_slot, layout.dpi);
    let (header_font, body_font, footer_font) = (fonts.header, fonts.body, fonts.footer);

    unsafe {
        let mut paint: PAINTSTRUCT = std::mem::zeroed();
        let hdc = BeginPaint(hwnd, &mut paint);
        if hdc.is_null() {
            return;
        }
        let mut client: RECT = std::mem::zeroed();
        if GetClientRect(hwnd, &mut client) == 0 {
            EndPaint(hwnd, &paint);
            return;
        }
        let width = (client.right - client.left).max(1);
        let height = (client.bottom - client.top).max(1);
        let mem_dc = CreateCompatibleDC(hdc);
        let bitmap = CreateCompatibleBitmap(hdc, width, height);
        let (target_dc, old_bitmap) = if !mem_dc.is_null() && !bitmap.is_null() {
            let old = SelectObject(mem_dc, bitmap as _);
            (mem_dc, old)
        } else {
            (hdc, null_mut())
        };

        fill_rect_solid(target_dc, &client, BG_COLOR);
        frame_rect_solid(target_dc, &client, BORDER_COLOR);
        SetBkMode(target_dc, TRANSPARENT as i32);

        let dot_size = scale_dip(7, layout.dpi).max(5);
        let dot_top = layout.pad_y + (layout.header_height - dot_size) / 2;
        draw_status_dot(target_dc, layout.pad_x, dot_top, dot_size, dot_color);

        let mut header_rect = RECT {
            left: layout.pad_x + dot_size + scale_dip(7, layout.dpi),
            top: layout.pad_y,
            right: width - layout.pad_x,
            bottom: layout.pad_y + layout.header_height,
        };
        let header_wide = encode_wide(&status_label);
        let old_font = SelectObject(target_dc, header_font as _);
        SetTextColor(target_dc, MUTED_COLOR);
        DrawTextW(
            target_dc,
            header_wide.as_ptr(),
            header_wide.len() as i32,
            &mut header_rect,
            DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );

        if !body_text.trim().is_empty() && layout.body_height > 0 {
            let saved = SaveDC(target_dc);
            IntersectClipRect(
                target_dc,
                layout.pad_x,
                layout.body_top,
                layout.body_right,
                layout.body_top + layout.body_height,
            );
            let mut body_rect = RECT {
                left: layout.pad_x,
                top: layout.body_top - scroll_offset,
                right: layout.body_right,
                bottom: layout.body_top - scroll_offset + layout.body_content_height + 4,
            };
            let body_wide = encode_wide(&body_text);
            SelectObject(target_dc, body_font as _);
            SetTextColor(target_dc, TEXT_COLOR);
            DrawTextW(
                target_dc,
                body_wide.as_ptr(),
                body_wide.len() as i32,
                &mut body_rect,
                DT_LEFT | DT_TOP | DT_WORDBREAK | DT_NOPREFIX | DT_EDITCONTROL,
            );
            RestoreDC(target_dc, saved);

            if max_scroll > 0 {
                draw_scrollbar(target_dc, layout, scroll_offset, max_scroll);
            }
        }

        let divider_y = layout.footer_top - scale_dip(4, layout.dpi);
        fill_rect_solid(
            target_dc,
            &RECT {
                left: layout.pad_x,
                top: divider_y,
                right: width - layout.pad_x,
                bottom: divider_y + 1,
            },
            DIVIDER_COLOR,
        );

        let mut footer_rect = RECT {
            left: layout.pad_x,
            top: layout.footer_top,
            right: width - layout.pad_x,
            bottom: layout.footer_top + layout.footer_height,
        };
        let footer_wide = encode_wide(&footer_text);
        SelectObject(target_dc, footer_font as _);
        SetTextColor(
            target_dc,
            if footer_is_error {
                DOT_ERROR_COLOR
            } else {
                MUTED_COLOR
            },
        );
        DrawTextW(
            target_dc,
            footer_wide.as_ptr(),
            footer_wide.len() as i32,
            &mut footer_rect,
            DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );

        SelectObject(target_dc, old_font);
        if !mem_dc.is_null() && !bitmap.is_null() {
            BitBlt(hdc, 0, 0, width, height, mem_dc, 0, 0, SRCCOPY);
            SelectObject(mem_dc, old_bitmap);
        }
        if !bitmap.is_null() {
            DeleteObject(bitmap as _);
        }
        if !mem_dc.is_null() {
            DeleteDC(mem_dc);
        }
        EndPaint(hwnd, &paint);
    }
}

unsafe fn fill_rect_solid(dc: *mut c_void, rect: &RECT, color: u32) {
    let brush = unsafe { CreateSolidBrush(color) };
    if !brush.is_null() {
        unsafe {
            FillRect(dc, rect, brush);
            DeleteObject(brush as _);
        }
    }
}

unsafe fn frame_rect_solid(dc: *mut c_void, rect: &RECT, color: u32) {
    let brush = unsafe { CreateSolidBrush(color) };
    if !brush.is_null() {
        unsafe {
            FrameRect(dc, rect, brush);
            DeleteObject(brush as _);
        }
    }
}

unsafe fn draw_status_dot(dc: *mut c_void, left: i32, top: i32, size: i32, color: u32) {
    let brush = unsafe { CreateSolidBrush(color) };
    if !brush.is_null() {
        unsafe {
            let old_brush = SelectObject(dc, brush as _);
            let old_pen = SelectObject(dc, GetStockObject(NULL_PEN));
            Ellipse(dc, left, top, left + size, top + size);
            SelectObject(dc, old_pen);
            SelectObject(dc, old_brush);
            DeleteObject(brush as _);
        }
    }
}

unsafe fn draw_scrollbar(
    dc: *mut c_void,
    layout: LayoutMetrics,
    scroll_offset: i32,
    max_scroll: i32,
) {
    let track = RECT {
        left: layout.scrollbar_left,
        top: layout.body_top,
        right: layout.scrollbar_left + layout.scrollbar_width,
        bottom: layout.body_top + layout.body_height,
    };
    unsafe { fill_rect_solid(dc, &track, SCROLL_TRACK_COLOR) };
    let total_h = layout.body_content_height.max(1);
    let thumb_h = ((i64::from(layout.body_height) * i64::from(layout.body_height))
        / i64::from(total_h))
    .max(i64::from(scale_dip(18, layout.dpi)))
    .min(i64::from(layout.body_height)) as i32;
    let travel = (layout.body_height - thumb_h).max(0);
    let thumb_offset = if max_scroll > 0 {
        ((i64::from(scroll_offset) * i64::from(travel)) / i64::from(max_scroll)) as i32
    } else {
        0
    };
    let thumb = RECT {
        left: layout.scrollbar_left,
        top: layout.body_top + thumb_offset,
        right: layout.scrollbar_left + layout.scrollbar_width,
        bottom: layout.body_top + thumb_offset + thumb_h,
    };
    unsafe { fill_rect_solid(dc, &thumb, SCROLL_THUMB_COLOR) };
}
