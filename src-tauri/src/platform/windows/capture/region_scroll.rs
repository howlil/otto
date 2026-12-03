use super::{
    image::{capture_monitor_bgra, capture_screen_rect, virtual_screen_bounds, write_png_capture},
    region_scroll_band::{detect_scroll_band, frame_row, frames_differ_quick, resolve_column_span},
    region_scroll_match::{BandMatch, FrameProfile, build_frame_profile, find_band_overlap},
    region_state::{RegionRect, SelectionState},
    scroll::RgbaFrame,
};
use crate::agent::CapturedImageOutcome;
use windows_sys::Win32::Graphics::Dwm::DwmFlush;

const MIN_CROP_EDGE: usize = 4;

#[derive(Clone, Copy, Debug)]
pub(super) struct ScrollSampleContext {
    pub(super) selection: Option<RegionRect>,
    pub(super) start_x: i32,
    pub(super) start_y: i32,
    pub(super) wheel_hint: i32,
    pub(super) explicit_scroll: bool,
}

struct ScrollBand {
    top: usize,
    bottom: usize,
    offset: i32,
    doc_start: i32,
    doc_end: i32,
    pixels: Vec<u8>,
}

pub(super) struct RegionScrollCanvas {
    monitor: RegionRect,
    max_height: usize,
    max_pixels: usize,
    bgra: bool,
    initial: RgbaFrame,
    latest: Option<RgbaFrame>,
    latest_profile: Option<FrameProfile>,
    band: Option<ScrollBand>,
}

impl RegionScrollCanvas {
    #[cfg(test)]
    pub(super) fn new(
        monitor: RegionRect,
        initial: RgbaFrame,
        max_height: usize,
        max_pixels: usize,
    ) -> Self {
        Self::with_format(monitor, initial, max_height, max_pixels, false)
    }

    pub(super) fn new_bgra(
        monitor: RegionRect,
        initial: RgbaFrame,
        max_height: usize,
        max_pixels: usize,
    ) -> Self {
        Self::with_format(monitor, initial, max_height, max_pixels, true)
    }

    fn with_format(
        monitor: RegionRect,
        initial: RgbaFrame,
        max_height: usize,
        max_pixels: usize,
        bgra: bool,
    ) -> Self {
        Self {
            monitor,
            max_height,
            max_pixels,
            bgra,
            initial,
            latest: None,
            latest_profile: None,
            band: None,
        }
    }

    fn latest_frame(&self) -> &RgbaFrame {
        self.latest.as_ref().unwrap_or(&self.initial)
    }

    pub(super) const fn monitor(&self) -> RegionRect {
        self.monitor
    }

    pub(super) fn has_scrolled(&self) -> bool {
        self.band.as_ref().is_some_and(|b| b.offset != 0)
    }

    pub(super) fn frame_differs(&self, next: &RgbaFrame, selection: Option<RegionRect>) -> bool {
        let sel_cols = selection.map(|rect| {
            let left = (rect.left - self.monitor.left).clamp(0, self.initial.width as i32) as usize;
            let right =
                (rect.right - self.monitor.left).clamp(0, self.initial.width as i32) as usize;
            (left, right)
        });
        frames_differ_quick(self.latest_frame(), next, sel_cols)
    }

    #[cfg(test)]
    pub(super) fn scrolled_offset(&self) -> i32 {
        self.band.as_ref().map_or(0, |b| b.offset)
    }

    pub(super) fn visual_anchor_y(&self, start_screen_y: i32) -> i32 {
        let Some(b) = &self.band else {
            return start_screen_y;
        };
        if self.initial.height == 0 {
            return start_screen_y;
        }
        let local_y =
            (start_screen_y - self.monitor.top).clamp(0, self.initial.height as i32) as usize;
        if (b.top..b.bottom).contains(&local_y) {
            (start_screen_y - b.offset).clamp(
                self.monitor.top + b.top as i32,
                self.monitor.top + b.bottom as i32,
            )
        } else {
            start_screen_y
        }
    }

    pub(super) fn push_frame(&mut self, next: RgbaFrame, ctx: ScrollSampleContext) -> bool {
        let (prev_w, prev_h) = {
            let prev = self.latest_frame();
            (prev.width, prev.height)
        };
        if next.width == 0 || next.height == 0 || next.width != prev_w || next.height != prev_h {
            return false;
        }
        let sel_cols = ctx.selection.map(|rect| {
            let left = (rect.left - self.monitor.left).clamp(0, prev_w as i32) as usize;
            let right = (rect.right - self.monitor.left).clamp(0, prev_w as i32) as usize;
            (left, right)
        });
        let anchor_x = Some((ctx.start_x - self.monitor.left).clamp(0, prev_w as i32) as usize);
        let anchor_y = Some((ctx.start_y - self.monitor.top).clamp(0, prev_h as i32) as usize);
        let Some((c0, c1)) = resolve_column_span(self.latest_frame(), &next, sel_cols, anchor_x)
        else {
            return false;
        };
        let cache_hit = self
            .latest_profile
            .as_ref()
            .is_some_and(|p| p.c0 == c0 && p.c1 == c1);
        if !cache_hit {
            let built = build_frame_profile(self.latest_frame(), c0, c1);
            self.latest_profile = Some(built);
        }
        let next_profile = build_frame_profile(&next, c0, c1);
        let prev = self.latest_frame();
        let prev_profile = self.latest_profile.as_ref().expect("profile initialized");
        let bounds = match &self.band {
            Some(b) => (b.top, b.bottom),
            None => {
                let Some(detected) =
                    detect_scroll_band(prev, &next, prev_profile, &next_profile, anchor_y)
                else {
                    return false;
                };
                detected
            }
        };
        let effective_explicit = ctx.explicit_scroll || self.band.is_some();
        let down = if ctx.wheel_hint <= 0 {
            find_band_overlap(
                prev,
                &next,
                prev_profile,
                &next_profile,
                bounds,
                effective_explicit,
            )
        } else {
            None
        };
        let up = if ctx.wheel_hint >= 0 {
            find_band_overlap(
                &next,
                prev,
                &next_profile,
                prev_profile,
                bounds,
                effective_explicit,
            )
        } else {
            None
        };
        let Some((m, signed_delta)) = choose_direction(down, up, ctx.wheel_hint) else {
            return false;
        };
        if signed_delta == 0 {
            return false;
        }
        self.apply_scroll_step(&next, m.top, m.bottom, signed_delta);
        self.latest = Some(next);
        self.latest_profile = Some(next_profile);
        true
    }

    fn apply_scroll_step(&mut self, next: &RgbaFrame, top: usize, bottom: usize, delta: i32) {
        let width = self.initial.width;
        let stride = width * 4;
        let b = self.band.get_or_insert_with(|| {
            let mut pixels = Vec::with_capacity((bottom - top) * stride);
            append_rows(&mut pixels, &self.initial, top, bottom);
            ScrollBand {
                top,
                bottom,
                offset: 0,
                doc_start: top as i32,
                doc_end: bottom as i32,
                pixels,
            }
        });
        let band_h = b.bottom.saturating_sub(b.top);
        if band_h == 0 || width == 0 {
            return;
        }
        let max_rows = self
            .max_height
            .min(self.max_pixels / width.max(1))
            .max(band_h);
        let next_off = b.offset + delta;
        let doc_top = b.top as i32 + next_off;
        let doc_bot = b.bottom as i32 + next_off;
        let cur_rows = (b.doc_end - b.doc_start) as usize;

        if delta > 0 && doc_bot > b.doc_end {
            let add = ((doc_bot - b.doc_end) as usize).min(band_h);
            let allow = add.min(max_rows.saturating_sub(cur_rows));
            if allow > 0 {
                let start = b.bottom - add;
                append_rows(&mut b.pixels, next, start, start + allow);
                b.doc_end += allow as i32;
            }
            b.offset = next_off.min(b.doc_end - b.bottom as i32);
        } else if delta < 0 && doc_top < b.doc_start {
            let add = ((b.doc_start - doc_top) as usize).min(band_h);
            let allow = add.min(max_rows.saturating_sub(cur_rows));
            if allow > 0 {
                let start = b.top + (add - allow);
                let mut pre = Vec::with_capacity(b.pixels.len() + allow * stride);
                append_rows(&mut pre, next, start, start + allow);
                pre.extend_from_slice(&b.pixels);
                b.pixels = pre;
                b.doc_start -= allow as i32;
            }
            b.offset = next_off.max(b.doc_start - b.top as i32);
        } else {
            b.offset = next_off.clamp(b.doc_start - b.top as i32, b.doc_end - b.bottom as i32);
            let off_rows = (b.top as i32 + b.offset - b.doc_start) as usize;
            for r in 0..band_h.min(cur_rows.saturating_sub(off_rows)) {
                let dst = (off_rows + r) * stride;
                b.pixels[dst..dst + stride].copy_from_slice(frame_row(next, b.top + r));
            }
        }
    }

    pub(super) fn crop_selection(&self, sx: i32, sy: i32, ex: i32, ey: i32) -> Option<RgbaFrame> {
        let b = self.band.as_ref()?;
        if b.offset == 0 || self.initial.width == 0 || self.initial.height == 0 {
            return None;
        }
        let x1 = (sx - self.monitor.left).clamp(0, self.initial.width as i32) as usize;
        let x2 = (ex - self.monitor.left).clamp(0, self.initial.width as i32) as usize;
        let (left, right) = if x1 <= x2 { (x1, x2) } else { (x2, x1) };
        let out_w = right.saturating_sub(left);
        if out_w < MIN_CROP_EDGE {
            return None;
        }
        let latest = self.latest_frame();
        let (h_top, h_body, h_bot) = (
            b.top,
            (b.doc_end - b.doc_start) as usize,
            latest.height.saturating_sub(b.bottom),
        );
        let map_y = |ly: usize, off: i32| -> usize {
            if ly < b.top {
                ly
            } else if ly < b.bottom {
                h_top + ((ly as i32 + off).clamp(b.doc_start, b.doc_end) - b.doc_start) as usize
            } else {
                h_top + h_body + (ly - b.bottom).min(h_bot)
            }
        };
        let u1 = map_y(
            (sy - self.monitor.top).clamp(0, self.initial.height as i32) as usize,
            0,
        );
        let u2 = map_y(
            (ey - self.monitor.top).clamp(0, latest.height as i32) as usize,
            b.offset,
        );
        let (u_top, u_bot) = if u1 <= u2 { (u1, u2) } else { (u2, u1) };
        let out_h = u_bot
            .saturating_sub(u_top)
            .min(self.max_height.min(self.max_pixels / out_w.max(1)));
        if out_h < MIN_CROP_EDGE {
            return None;
        }

        let (stride, b_left, b_right) = (self.initial.width * 4, left * 4, right * 4);
        let mut pixels = Vec::with_capacity(out_w * out_h * 4);
        for u in u_top..u_top + out_h {
            let slice = if u < h_top {
                &frame_row(&self.initial, u)[b_left..b_right]
            } else if u < h_top + h_body {
                let start = (u - h_top) * stride;
                &b.pixels[start + b_left..start + b_right]
            } else {
                &frame_row(latest, b.bottom + (u - h_top - h_body))[b_left..b_right]
            };
            pixels.extend_from_slice(slice);
        }
        if self.bgra {
            for pixel in pixels.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
                pixel[3] = 255;
            }
        }
        Some(RgbaFrame {
            width: out_w,
            height: out_h,
            pixels,
        })
    }
}

fn append_rows(target: &mut Vec<u8>, f: &RgbaFrame, start: usize, end: usize) {
    target.extend_from_slice(&f.pixels[start * f.width * 4..end * f.width * 4]);
}

fn choose_direction(
    down: Option<BandMatch>,
    up: Option<BandMatch>,
    wheel_hint: i32,
) -> Option<(BandMatch, i32)> {
    if wheel_hint < 0 {
        return down.map(|d| (d, d.delta_y as i32));
    }
    if wheel_hint > 0 {
        return up.map(|u| (u, -(u.delta_y as i32)));
    }
    match (down, up) {
        (Some(d), None) => Some((d, d.delta_y as i32)),
        (None, Some(u)) => Some((u, -(u.delta_y as i32))),
        (Some(d), Some(u)) => {
            if d.avg < u.avg || (d.avg == u.avg && d.inlier_pct >= u.inlier_pct) {
                Some((d, d.delta_y as i32))
            } else {
                Some((u, -(u.delta_y as i32)))
            }
        }
        (None, None) => None,
    }
}

pub(super) fn finalize_region_capture(
    selection: Option<(SelectionState, Option<RegionScrollCanvas>)>,
) -> Result<CapturedImageOutcome, String> {
    let Some((final_state, scroll_canvas)) = selection else {
        return Ok(CapturedImageOutcome::Cancelled);
    };
    let _ = unsafe { DwmFlush() };
    if let Some(mut canvas) = scroll_canvas {
        let selection_rect = Some(final_state.current_rect());
        let explicit_scroll = final_state.wheel_ticks > 0;
        if let Ok(final_frame) = capture_monitor_bgra(canvas.monitor())
            && (final_state.scrolled
                || canvas.has_scrolled()
                || canvas.frame_differs(&final_frame, selection_rect))
        {
            canvas.push_frame(
                final_frame,
                ScrollSampleContext {
                    selection: selection_rect,
                    start_x: final_state.start_x,
                    start_y: final_state.start_y,
                    wheel_hint: i32::from(final_state.last_wheel_delta),
                    explicit_scroll,
                },
            );
        }
        if canvas.has_scrolled()
            && let Some(cropped) = canvas.crop_selection(
                final_state.start_x,
                final_state.start_y,
                final_state.current_x,
                final_state.current_y,
            )
        {
            return write_png_capture(&cropped).map(CapturedImageOutcome::Captured);
        }
    }
    let clamped = final_state.current_rect().clamp_to(virtual_screen_bounds());
    if !clamped.meets_minimum() {
        return Ok(CapturedImageOutcome::Cancelled);
    }
    capture_screen_rect(clamped.left, clamped.top, clamped.width(), clamped.height())
        .map(CapturedImageOutcome::Captured)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic_document(width: usize, total_height: usize) -> Vec<u8> {
        let mut pixels = vec![0_u8; width * total_height * 4];
        for y in 0..total_height {
            for x in 0..width {
                let index = (y * width + x) * 4;
                let band = ((y / 14) * 41 + (x / 12) * 23) % 251;
                pixels[index] = ((y * 5 + band) % 256) as u8;
                pixels[index + 1] = ((y * 9 + x + band) % 256) as u8;
                pixels[index + 2] = ((y * 13 + band * 2) % 256) as u8;
                pixels[index + 3] = 255;
            }
        }
        pixels
    }

    fn render_monitor_frame(
        doc: &[u8],
        width: usize,
        viewport_height: usize,
        scroll_offset_y: usize,
        header: usize,
        footer: usize,
        sidebar_width: usize,
    ) -> RgbaFrame {
        let mut pixels = vec![0_u8; width * viewport_height * 4];
        for y in 0..viewport_height {
            for x in 0..width {
                let dst = (y * width + x) * 4;
                if x < sidebar_width {
                    pixels[dst..dst + 4].copy_from_slice(&[35, 38, 44, 255]);
                } else if x >= width - 12 {
                    let thumb_top = (scroll_offset_y / 3).min(viewport_height.saturating_sub(30));
                    let shade = if (thumb_top..thumb_top + 24).contains(&y) {
                        190
                    } else {
                        28
                    };
                    pixels[dst..dst + 4].copy_from_slice(&[shade, shade, shade, 255]);
                } else if y < header {
                    pixels[dst..dst + 4].copy_from_slice(&[20, 22, 26, 255]);
                } else if y >= viewport_height - footer {
                    pixels[dst..dst + 4].copy_from_slice(&[16, 18, 22, 255]);
                } else {
                    let doc_y = scroll_offset_y + (y - header);
                    let src = (doc_y * width + x) * 4;
                    pixels[dst..dst + 4].copy_from_slice(&doc[src..src + 4]);
                }
            }
        }
        RgbaFrame {
            width,
            height: viewport_height,
            pixels,
        }
    }

    fn render_sparse_text_browser_frame(
        width: usize,
        viewport_height: usize,
        scroll_offset_y: usize,
        hover_card_y: Option<(usize, usize)>,
    ) -> RgbaFrame {
        let header = 32;
        let footer = 16;
        let mut pixels = vec![255_u8; width * viewport_height * 4];
        for y in 0..viewport_height {
            for x in 0..width {
                let dst = (y * width + x) * 4;
                if y < header {
                    let v = if y == header - 1 { 180 } else { 32 };
                    pixels[dst..dst + 4].copy_from_slice(&[v, v, v, 255]);
                } else if y >= viewport_height - footer {
                    pixels[dst..dst + 4].copy_from_slice(&[28, 30, 34, 255]);
                } else {
                    let doc_y = scroll_offset_y + (y - header);
                    let in_hover = hover_card_y.is_some_and(|(hy0, hy1)| {
                        (hy0..hy1).contains(&y) && (100..260).contains(&x)
                    });
                    if in_hover {
                        pixels[dst..dst + 4].copy_from_slice(&[228, 236, 248, 255]);
                    }
                    if doc_y >= 48 {
                        let line_index = (doc_y - 48) / 22;
                        let line_y = (doc_y - 48) % 22;
                        let line_width = 70 + ((line_index * 37) % 140);
                        let is_glyph = (4..12).contains(&line_y)
                            && (100..100 + line_width).contains(&x)
                            && !(x + line_index * 13 + line_y * 7).is_multiple_of(5);
                        if is_glyph {
                            pixels[dst..dst + 4].copy_from_slice(&[24, 26, 30, 255]);
                        }
                    }
                }
            }
        }
        RgbaFrame {
            width,
            height: viewport_height,
            pixels,
        }
    }

    fn explicit_ctx(
        start_x: i32,
        start_y: i32,
        end_x: i32,
        end_y: i32,
        wheel_hint: i32,
    ) -> ScrollSampleContext {
        ScrollSampleContext {
            selection: Some(RegionRect::from_points(start_x, start_y, end_x, end_y)),
            start_x,
            start_y,
            wheel_hint,
            explicit_scroll: true,
        }
    }

    #[test]
    fn scrolling_down_keeps_x1y1_anchored_at_initial_content_and_stitches_to_x2y2() {
        let (width, viewport_height, header, footer, sidebar) = (320, 240, 28, 20, 48);
        let doc = synthetic_document(width, 700);
        let monitor = RegionRect {
            left: 0,
            top: 0,
            right: width as i32,
            bottom: viewport_height as i32,
        };
        let f0 = render_monitor_frame(&doc, width, viewport_height, 0, header, footer, sidebar);
        let f1 = render_monitor_frame(&doc, width, viewport_height, 80, header, footer, sidebar);
        let f2 = render_monitor_frame(&doc, width, viewport_height, 160, header, footer, sidebar);

        let ctx = explicit_ctx(80, 70, 260, 190, -120);
        let mut canvas = RegionScrollCanvas::new(monitor, f0, 4096, 24_000_000);
        assert_eq!(canvas.visual_anchor_y(70), 70);
        assert!(canvas.push_frame(f1, ctx));
        assert_eq!(canvas.scrolled_offset(), 80);
        assert_eq!(canvas.visual_anchor_y(70), 28);
        assert!(canvas.push_frame(f2, ctx));
        assert_eq!(canvas.scrolled_offset(), 160);
        assert_eq!(canvas.visual_anchor_y(70), 28);

        let (start_x, start_y, end_x, end_y) = (80, 70, 260, 190);
        let cropped = canvas
            .crop_selection(start_x, start_y, end_x, end_y)
            .expect("scrolled region crop succeeds");

        let expected_w = (end_x - start_x) as usize;
        let expected_doc_start = start_y as usize - header;
        let expected_h = ((end_y as usize - header) + 160) - expected_doc_start;
        assert_eq!(cropped.width, expected_w);
        assert_eq!(cropped.height, expected_h);

        for row in 0..expected_h {
            let doc_y = expected_doc_start + row;
            for col in 0..expected_w {
                let doc_x = start_x as usize + col;
                let actual = (row * expected_w + col) * 4;
                let expected = (doc_y * width + doc_x) * 4;
                assert_eq!(
                    &cropped.pixels[actual..actual + 4],
                    &doc[expected..expected + 4],
                    "mismatch at stitched row {row}, col {col}"
                );
            }
        }
    }

    #[test]
    fn scrolling_down_then_partially_back_up_crops_exact_net_document_span() {
        let (width, viewport_height, header, footer) = (280, 220, 24, 16);
        let doc = synthetic_document(width, 600);
        let monitor = RegionRect {
            left: 100,
            top: 50,
            right: 100 + width as i32,
            bottom: 50 + viewport_height as i32,
        };
        let f0 = render_monitor_frame(&doc, width, viewport_height, 0, header, footer, 0);
        let f1 = render_monitor_frame(&doc, width, viewport_height, 90, header, footer, 0);
        let f2 = render_monitor_frame(&doc, width, viewport_height, 40, header, footer, 0);

        let down_ctx = explicit_ctx(120, 50 + 80, 320, 50 + 180, -120);
        let up_ctx = explicit_ctx(120, 50 + 80, 320, 50 + 180, 120);
        let mut canvas = RegionScrollCanvas::new(monitor, f0, 4096, 24_000_000);
        assert!(canvas.push_frame(f1, down_ctx));
        assert_eq!(canvas.scrolled_offset(), 90);
        assert!(canvas.push_frame(f2, up_ctx));
        assert_eq!(canvas.scrolled_offset(), 40);
        assert_eq!(canvas.visual_anchor_y(50 + 80), 50 + 40);

        let cropped = canvas
            .crop_selection(120, 50 + 80, 320, 50 + 180)
            .expect("net scroll crop succeeds");
        assert_eq!(cropped.width, 200);
        assert_eq!(cropped.height, (180 + 40) - 80);
    }

    #[test]
    fn sparse_text_page_with_top_margin_and_hover_highlight_stitches_full_taller_than_screen_span()
    {
        let (width, viewport_height) = (400, 260);
        let monitor = RegionRect {
            left: 0,
            top: 0,
            right: width as i32,
            bottom: viewport_height as i32,
        };
        let f0 = render_sparse_text_browser_frame(width, viewport_height, 0, Some((150, 178)));
        let f1 = render_sparse_text_browser_frame(width, viewport_height, 95, Some((150, 178)));
        let f2 = render_sparse_text_browser_frame(width, viewport_height, 190, Some((150, 178)));
        let f3 = render_sparse_text_browser_frame(width, viewport_height, 285, Some((150, 178)));

        let start_y = 56;
        let end_y = 220;
        let ctx = explicit_ctx(90, start_y, 330, end_y, -120);
        let mut canvas = RegionScrollCanvas::new(monitor, f0, 4096, 24_000_000);
        assert!(canvas.push_frame(f1, ctx));
        assert_eq!(canvas.scrolled_offset(), 95);
        assert!(canvas.visual_anchor_y(start_y) <= start_y);
        assert!(canvas.push_frame(f2, ctx));
        assert_eq!(canvas.scrolled_offset(), 190);
        assert!(canvas.push_frame(f3, ctx));
        assert_eq!(canvas.scrolled_offset(), 285);
        assert!(canvas.visual_anchor_y(start_y) <= start_y);

        let cropped = canvas
            .crop_selection(90, start_y, 330, end_y)
            .expect("sparse browser scroll stitches cleanly");
        assert_eq!(cropped.width, 240);
        assert_eq!(cropped.height, (end_y - start_y + 285) as usize);
        assert!(cropped.height > viewport_height);
    }

    #[test]
    fn downward_wheel_hint_never_reverses_offset_to_push_x1y1_downward() {
        let (width, viewport_height, header, footer) = (280, 220, 24, 16);
        let doc = synthetic_document(width, 600);
        let monitor = RegionRect {
            left: 0,
            top: 0,
            right: width as i32,
            bottom: viewport_height as i32,
        };
        let f0 = render_monitor_frame(&doc, width, viewport_height, 100, header, footer, 0);
        let f1 = render_monitor_frame(&doc, width, viewport_height, 40, header, footer, 0);

        let ctx = explicit_ctx(40, 60, 240, 180, -120);
        let mut canvas = RegionScrollCanvas::new(monitor, f0, 4096, 24_000_000);
        assert!(!canvas.push_frame(f1, ctx));
        assert_eq!(canvas.scrolled_offset(), 0);
        assert_eq!(canvas.visual_anchor_y(60), 60);
    }

    fn render_hackerrank_split_pane_frame(
        width: usize,
        viewport_height: usize,
        scroll_offset_y: usize,
        tick: usize,
        bgra: bool,
    ) -> RgbaFrame {
        let (header, footer, pane_left, pane_right) = (50, 30, 20, 260);
        let mut pixels = vec![255_u8; width * viewport_height * 4];
        let set_px = |buf: &mut [u8], x: usize, y: usize, r: u8, g: u8, b: u8| {
            let i = (y * width + x) * 4;
            if bgra {
                buf[i] = b;
                buf[i + 1] = g;
                buf[i + 2] = r;
                buf[i + 3] = 0;
            } else {
                buf[i] = r;
                buf[i + 1] = g;
                buf[i + 2] = b;
                buf[i + 3] = 255;
            }
        };
        for y in 0..viewport_height {
            for x in 0..width {
                if y < header {
                    let shade = if y == header - 1 {
                        185
                    } else if (8..18).contains(&y)
                        && (30 + (tick * 4) % 12..44 + (tick * 4) % 12).contains(&x)
                    {
                        220
                    } else if (24..34).contains(&y) && (40..220).contains(&x) && x % 4 != 0 {
                        210
                    } else {
                        34
                    };
                    set_px(
                        &mut pixels,
                        x,
                        y,
                        shade,
                        shade.saturating_add(4),
                        shade.saturating_add(8),
                    );
                } else if y >= viewport_height - footer {
                    let clock = (viewport_height - 20..viewport_height - 10).contains(&y)
                        && (180..210).contains(&x)
                        && (x + tick).is_multiple_of(3);
                    let shade = if clock { 225 } else { 26 };
                    set_px(&mut pixels, x, y, shade, shade, shade.saturating_add(4));
                } else if x >= pane_right + 10 {
                    let caret = (120..136).contains(&y) && x == pane_right + 40 && tick % 2 == 1;
                    if caret {
                        set_px(&mut pixels, x, y, 240, 240, 240);
                    } else {
                        let line = ((y - header) % 18) < 8
                            && (pane_right + 28..width - 20).contains(&x)
                            && x % 5 != 0;
                        let shade = if line { 180 } else { 30 };
                        set_px(&mut pixels, x, y, shade, shade, shade.saturating_add(6));
                    }
                } else if (pane_left..pane_right).contains(&x) {
                    let doc_y = scroll_offset_y + (y - header);
                    let hover = (170..194).contains(&y) && (45..220).contains(&x);
                    let (mut r, mut g, mut b) = if hover {
                        (236, 242, 250)
                    } else {
                        (255, 255, 255)
                    };
                    if (pane_left + 4..pane_left + 7).contains(&x) {
                        (r, g, b) = (212, 216, 224);
                    }
                    if (35..95).contains(&doc_y) {
                        let line_idx = (doc_y - 35) / 15;
                        let ly = (doc_y - 35) % 15;
                        let lw = 110 + ((line_idx * 29) % 85);
                        if (3..10).contains(&ly)
                            && (pane_left + 16..pane_left + 16 + lw).contains(&x)
                            && !(x + line_idx * 7 + ly * 3).is_multiple_of(4)
                        {
                            (r, g, b) = (44, 48, 54);
                        }
                    } else if (110..420).contains(&doc_y) || (490..800).contains(&doc_y) {
                        let t_top = if doc_y < 450 { 110 } else { 490 };
                        let ty = doc_y - t_top;
                        let in_cols = (pane_left + 26..pane_right - 18).contains(&x);
                        let is_vborder = x == pane_left + 26
                            || x == pane_left + 27
                            || x == pane_left + 124
                            || x == pane_left + 125
                            || x == pane_right - 18
                            || x == pane_right - 19;
                        let is_hborder = in_cols && (ty % 90 < 2 || ty >= 308);
                        if is_vborder || is_hborder {
                            (r, g, b) = (175, 178, 184);
                        } else if in_cols {
                            let cell_idx = (doc_y / 90) + 1;
                            let cell_y = ty % 90;
                            let glyph = (36..50).contains(&cell_y)
                                && ((pane_left + 44..pane_left + 44 + 42 + (cell_idx * 11) % 24)
                                    .contains(&x)
                                    || (pane_left + 142
                                        ..pane_left + 142 + 38 + (cell_idx * 17) % 24)
                                        .contains(&x))
                                && !(x + cell_idx * 5 + cell_y * 3).is_multiple_of(3);
                            if glyph {
                                (r, g, b) = (18, 22, 26);
                            }
                        }
                    } else if doc_y >= 425 {
                        let line_idx = (doc_y - 425) / 16;
                        let ly = (doc_y - 425) % 16;
                        let lw = 90 + ((line_idx * 31) % 110);
                        if (4..11).contains(&ly)
                            && (pane_left + 16..pane_left + 16 + lw).contains(&x)
                            && !(x + line_idx * 11 + ly * 5).is_multiple_of(4)
                        {
                            (r, g, b) = (36, 40, 46);
                        }
                    }
                    set_px(&mut pixels, x, y, r, g, b);
                } else {
                    set_px(&mut pixels, x, y, 244, 245, 248);
                }
            }
        }
        RgbaFrame {
            width,
            height: viewport_height,
            pixels,
        }
    }

    #[test]
    fn hackerrank_vertical_table_left_border_spinner_and_split_pane_stitches_and_anchors_x1y1() {
        let (width, viewport_height) = (520, 360);
        let monitor = RegionRect {
            left: 0,
            top: 0,
            right: width as i32,
            bottom: viewport_height as i32,
        };
        let f0 = render_hackerrank_split_pane_frame(width, viewport_height, 0, 0, true);
        let f1 = render_hackerrank_split_pane_frame(width, viewport_height, 15, 1, true);
        let f2 = render_hackerrank_split_pane_frame(width, viewport_height, 90, 2, true);
        let f3 = render_hackerrank_split_pane_frame(width, viewport_height, 220, 3, true);
        let f4 = render_hackerrank_split_pane_frame(width, viewport_height, 400, 4, true);

        let (start_x, start_y, end_x, end_y) = (22, 62, 255, 315);
        let ctx = explicit_ctx(start_x, start_y, end_x, end_y, -120);
        let mut canvas = RegionScrollCanvas::new_bgra(monitor, f0, 4096, 24_000_000);
        assert!(canvas.push_frame(f1, ctx));
        assert_eq!(canvas.scrolled_offset(), 15);
        assert_eq!(canvas.visual_anchor_y(start_y), 50);
        assert!(canvas.push_frame(f2, ctx));
        assert_eq!(canvas.scrolled_offset(), 90);
        assert!(canvas.push_frame(f3, ctx));
        assert_eq!(canvas.scrolled_offset(), 220);
        assert!(canvas.push_frame(f4, ctx));
        assert_eq!(canvas.scrolled_offset(), 400);
        assert_eq!(canvas.visual_anchor_y(start_y), 50);

        let cropped = canvas
            .crop_selection(start_x, start_y, end_x, end_y)
            .expect("hackerrank bgra scroll stitches cleanly");
        assert_eq!(cropped.width, (end_x - start_x) as usize);
        assert_eq!(cropped.height, (end_y - start_y + 400) as usize);
        assert!(cropped.height > viewport_height);
        assert_eq!(cropped.pixels[3], 255);
        let border_px = &cropped.pixels[2 * 4..2 * 4 + 4];
        assert_eq!(border_px, &[212, 216, 224, 255]);
    }

    #[test]
    fn passive_touchpad_scroll_stitches_without_wheel_events_and_ignores_static_flicker() {
        let (width, viewport_height) = (520, 360);
        let monitor = RegionRect {
            left: 0,
            top: 0,
            right: width as i32,
            bottom: viewport_height as i32,
        };
        let f0 = render_hackerrank_split_pane_frame(width, viewport_height, 0, 0, false);
        let f_static = render_hackerrank_split_pane_frame(width, viewport_height, 0, 1, false);
        let f1 = render_hackerrank_split_pane_frame(width, viewport_height, 65, 2, false);
        let f2 = render_hackerrank_split_pane_frame(width, viewport_height, 155, 3, false);

        let passive_ctx = ScrollSampleContext {
            selection: Some(RegionRect::from_points(22, 62, 255, 315)),
            start_x: 22,
            start_y: 62,
            wheel_hint: 0,
            explicit_scroll: false,
        };
        let mut canvas = RegionScrollCanvas::new(monitor, f0, 4096, 24_000_000);
        assert!(!canvas.push_frame(f_static, passive_ctx));
        assert_eq!(canvas.scrolled_offset(), 0);

        assert!(canvas.push_frame(f1, passive_ctx));
        assert_eq!(canvas.scrolled_offset(), 65);
        assert_eq!(canvas.visual_anchor_y(62), 50);
        assert!(canvas.push_frame(f2, passive_ctx));
        assert_eq!(canvas.scrolled_offset(), 155);

        let cropped = canvas
            .crop_selection(22, 62, 255, 315)
            .expect("passive touchpad scroll stitches cleanly");
        assert_eq!(cropped.height, (315 - 62 + 155) as usize);
        assert!(cropped.height > viewport_height);
    }
}
