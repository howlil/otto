use super::{
    region_scroll_match::{FrameProfile, fp_max_diff},
    scroll::RgbaFrame,
};

const STATIC_ROW_DIFF: u32 = 2;
pub(super) const FINGERPRINT_BUCKETS: usize = 16;
pub(super) const MIN_BAND_HEIGHT: usize = 32;
pub(super) const VERTICAL_ACTIVE_BUCKET_DIFF: u16 = 6;
const PIXEL_CHANGE_THRESHOLD: u8 = 18;
const MIN_CHANGED_PIXELS_PER_ROW: usize = 2;
const PANE_BG_CHANNEL_TOLERANCE: u8 = 12;
const PANE_BG_MATCH_PCT: usize = 60;
const STATIC_BARRIER_ROWS: usize = 12;
const BLIP_GAP_ROWS: usize = 8;
const MIN_SUBSTANTIAL_CHANGED_ROWS: usize = 16;
const SCROLLBAR_GUARD_PX: usize = 24;

pub(super) fn frame_row(f: &RgbaFrame, y: usize) -> &[u8] {
    let stride = f.width * 4;
    let start = y * stride;
    &f.pixels[start..start + stride]
}

pub(super) fn frames_differ_quick(
    prev: &RgbaFrame,
    next: &RgbaFrame,
    selection_span: Option<(usize, usize)>,
) -> bool {
    if prev.width == 0 || prev.height == 0 || prev.width != next.width || prev.height != next.height
    {
        return false;
    }
    let (c0, c1) = match selection_span {
        Some((l, r)) if r.min(prev.width).saturating_sub(l.min(prev.width)) >= 32 => {
            (l.min(prev.width), r.min(prev.width))
        }
        _ => (0, prev.width),
    };
    span_has_any_change(prev, next, c0, c1, 48)
}

pub(super) fn resolve_column_span(
    prev: &RgbaFrame,
    next: &RgbaFrame,
    selection_span: Option<(usize, usize)>,
    anchor_x: Option<usize>,
) -> Option<(usize, usize)> {
    let w = prev.width;
    if let Some((sx0, sx1)) = selection_span {
        let left = sx0.min(w);
        let mut right = sx1.min(w);
        if right.saturating_sub(left) >= 32 {
            if right + SCROLLBAR_GUARD_PX >= w
                && right.saturating_sub(left) > SCROLLBAR_GUARD_PX * 3
            {
                right = right.saturating_sub(SCROLLBAR_GUARD_PX);
            }
            if span_has_any_change(prev, next, left, right, 72) {
                return Some((left, right));
            }
        }
    }
    active_column_span(prev, next, anchor_x)
}

fn span_has_any_change(
    prev: &RgbaFrame,
    next: &RgbaFrame,
    c0: usize,
    c1: usize,
    samples: usize,
) -> bool {
    let y_step = (prev.height / samples).max(1);
    let mut y = 0;
    while y < prev.height {
        if row_has_change(prev, y, next, y, c0, c1) {
            return true;
        }
        y += y_step;
    }
    false
}

fn active_column_span(
    prev: &RgbaFrame,
    next: &RgbaFrame,
    anchor_x: Option<usize>,
) -> Option<(usize, usize)> {
    let (w, h) = (prev.width, prev.height);
    if w == 0 || h == 0 {
        return None;
    }
    let buckets = w.clamp(1, 64);
    let (bw, y_step) = ((w / buckets).max(1), (h / 64).max(1));
    let mut active = [0_usize; 64];
    for (b, slot) in active.iter_mut().enumerate().take(buckets) {
        let c0 = b * bw;
        let c1 = if b + 1 == buckets {
            w
        } else {
            ((b + 1) * bw).min(w)
        };
        let x_step = ((c1 - c0) / 4).max(1);
        let (mut sum, mut count, mut changed) = (0_u64, 0_u64, 0_usize);
        let mut y = 0;
        while y < h {
            let (ra, rb) = (frame_row(prev, y), frame_row(next, y));
            let mut x = c0;
            while x < c1 {
                let i = x * 4;
                let dr = ra[i].abs_diff(rb[i]);
                let dg = ra[i + 1].abs_diff(rb[i + 1]);
                let db = ra[i + 2].abs_diff(rb[i + 2]);
                sum += u64::from(dr) + u64::from(dg) + u64::from(db);
                count += 3;
                if dr.max(dg).max(db) >= PIXEL_CHANGE_THRESHOLD {
                    changed += 1;
                }
                x += x_step;
            }
            y += y_step;
        }
        if (count > 0 && (sum / count) as u32 > STATIC_ROW_DIFF) || changed >= 4 {
            *slot = changed.max(1);
        }
    }
    let anchor_bucket = anchor_x.map(|ax| (ax.min(w.saturating_sub(1)) / bw).min(buckets - 1));
    let (mut best_span, mut best_score, mut best_has_anchor) = (None, 0_usize, false);
    let mut i = 0;
    while i < buckets {
        if active[i] == 0 {
            i += 1;
            continue;
        }
        let start_b = i;
        let mut end_b = i;
        let mut score = 0_usize;
        let mut gap = 0_usize;
        while i < buckets {
            if active[i] > 0 {
                end_b = i;
                score += active[i];
                gap = 0;
            } else {
                gap += 1;
                if gap >= 2 {
                    break;
                }
            }
            i += 1;
        }
        let has_anchor = anchor_bucket
            .is_some_and(|ab| ab >= start_b.saturating_sub(1) && ab <= (end_b + 1).min(buckets));
        let take = best_span.is_none()
            || (has_anchor && !best_has_anchor && score >= 8)
            || (has_anchor == best_has_anchor && score > best_score);
        if take {
            best_span = Some((start_b, end_b));
            best_score = score;
            best_has_anchor = has_anchor;
        }
    }
    let (start_b, end_b) = best_span?;
    let start = start_b * bw;
    let mut end = if end_b + 1 == buckets {
        w
    } else {
        ((end_b + 1) * bw).min(w)
    };
    if end <= start {
        return None;
    }
    if end - start > SCROLLBAR_GUARD_PX * 3 {
        end -= SCROLLBAR_GUARD_PX;
    }
    if end - start < 16 {
        return Some((0, w.saturating_sub(SCROLLBAR_GUARD_PX).max(w / 2)));
    }
    Some((start, end))
}

pub(super) fn row_has_change(
    a: &RgbaFrame,
    ay: usize,
    b: &RgbaFrame,
    by: usize,
    c0: usize,
    c1: usize,
) -> bool {
    let span = c1.saturating_sub(c0);
    if span == 0 || ay >= a.height || by >= b.height {
        return false;
    }
    let (ra, rb) = (frame_row(a, ay), frame_row(b, by));
    let step = (span / 160).max(1);
    let (mut sum, mut count, mut changed) = (0_u64, 0_u64, 0_usize);
    let mut x = c0;
    while x < c1 {
        let i = x * 4;
        let dr = ra[i].abs_diff(rb[i]);
        let dg = ra[i + 1].abs_diff(rb[i + 1]);
        let db = ra[i + 2].abs_diff(rb[i + 2]);
        sum += u64::from(dr) + u64::from(dg) + u64::from(db);
        count += 3;
        if dr.max(dg).max(db) >= PIXEL_CHANGE_THRESHOLD {
            changed += 1;
            if changed >= MIN_CHANGED_PIXELS_PER_ROW {
                return true;
            }
        }
        x += step;
    }
    count > 0 && (sum / count) as u32 > STATIC_ROW_DIFF
}

fn row_diff_mean(a: &RgbaFrame, ay: usize, b: &RgbaFrame, by: usize, c0: usize, c1: usize) -> u32 {
    let (ra, rb, span) = (frame_row(a, ay), frame_row(b, by), c1.saturating_sub(c0));
    if span == 0 {
        return u32::MAX;
    }
    let step = (span / 96).max(1);
    let (mut sum, mut count) = (0_u64, 0_u64);
    let mut x = c0;
    while x < c1 {
        let i = x * 4;
        sum += u64::from(ra[i].abs_diff(rb[i]))
            + u64::from(ra[i + 1].abs_diff(rb[i + 1]))
            + u64::from(ra[i + 2].abs_diff(rb[i + 2]));
        count += 3;
        x += step;
    }
    (sum / count.max(1)) as u32
}

fn row_matches_pane_bg(
    f: &RgbaFrame,
    y: usize,
    ref_start: usize,
    ref_end: usize,
    c0: usize,
    c1: usize,
) -> bool {
    let span = c1.saturating_sub(c0);
    if span == 0 {
        return false;
    }
    let ra = frame_row(f, y);
    let step = (span / 64).max(1);
    let mut r = ref_start;
    while r < ref_end {
        let rb = frame_row(f, r);
        let (mut matched, mut total) = (0_usize, 0_usize);
        let mut x = c0;
        while x < c1 {
            let i = x * 4;
            let diff = ra[i]
                .abs_diff(rb[i])
                .max(ra[i + 1].abs_diff(rb[i + 1]))
                .max(ra[i + 2].abs_diff(rb[i + 2]));
            if diff <= PANE_BG_CHANNEL_TOLERANCE {
                matched += 1;
            }
            total += 1;
            x += step;
        }
        if total > 0 && (matched * 100) / total >= PANE_BG_MATCH_PCT {
            return true;
        }
        r += 1;
    }
    false
}

fn fp_pair_flat(
    pfp: &[[u16; FINGERPRINT_BUCKETS]],
    nfp: &[[u16; FINGERPRINT_BUCKETS]],
    a: usize,
    b: usize,
) -> bool {
    fp_max_diff(&pfp[a], &pfp[b]) < VERTICAL_ACTIVE_BUCKET_DIFF
        && fp_max_diff(&nfp[a], &nfp[b]) < VERTICAL_ACTIVE_BUCKET_DIFF
}

pub(super) fn detect_scroll_band(
    prev: &RgbaFrame,
    next: &RgbaFrame,
    prev_profile: &FrameProfile,
    next_profile: &FrameProfile,
    anchor_y: Option<usize>,
) -> Option<(usize, usize)> {
    let (h, c0, c1) = (prev.height, prev_profile.c0, prev_profile.c1);
    if h < MIN_BAND_HEIGHT || c1 <= c0 {
        return None;
    }
    let mut changed = vec![false; h];
    for (y, flag) in changed.iter_mut().enumerate() {
        *flag = row_has_change(prev, y, next, y, c0, c1);
    }

    let mut segments: Vec<(usize, usize, usize, usize)> = Vec::new();
    let mut y = 0;
    while y < h {
        if !changed[y] {
            y += 1;
            continue;
        }
        let seg_start = y;
        let mut seg_end = y;
        let mut count = 0_usize;
        let mut gap_rows = 0_usize;
        let mut gap_edges = 0_usize;
        while y < h {
            if changed[y] {
                seg_end = y;
                count += 1;
                gap_rows = 0;
                gap_edges = 0;
            } else {
                gap_rows += 1;
                if gap_rows >= 2 && (prev_profile.vert_active[y] || next_profile.vert_active[y]) {
                    gap_edges += 1;
                }
                if (gap_rows >= BLIP_GAP_ROWS && gap_edges >= 2) || gap_edges >= STATIC_BARRIER_ROWS
                {
                    break;
                }
            }
            y += 1;
        }
        segments.push((seg_start, seg_end + 1, count, gap_edges));
    }
    if segments.is_empty() {
        return None;
    }
    let has_substantial = segments.iter().any(|s| s.2 >= MIN_SUBSTANTIAL_CHANGED_ROWS);
    let mut merged: Vec<(usize, usize, usize)> = Vec::new();
    for &(start, end, count, _) in &segments {
        if has_substantial && count < MIN_SUBSTANTIAL_CHANGED_ROWS {
            continue;
        }
        if let Some(last) = merged.last_mut() {
            let barrier_edges = (last.1..start)
                .filter(|&r| prev_profile.vert_active[r] || next_profile.vert_active[r])
                .count();
            if barrier_edges < STATIC_BARRIER_ROWS {
                last.1 = end;
                last.2 += count;
                continue;
            }
        }
        merged.push((start, end, count));
    }
    let mut best_seg: Option<(usize, usize, usize, bool)> = None;
    for &(seg_start, seg_end, count) in &merged {
        let contains_anchor =
            anchor_y.is_some_and(|ay| ay >= seg_start.saturating_sub(64) && ay <= seg_end + 64);
        let take = best_seg.is_none_or(|(_, _, best_count, best_anchor)| {
            (contains_anchor && !best_anchor && count >= MIN_SUBSTANTIAL_CHANGED_ROWS)
                || (contains_anchor == best_anchor && count > best_count)
        });
        if take {
            best_seg = Some((seg_start, seg_end, count, contains_anchor));
        }
    }

    let (first_changed, last_changed_end, _, _) = best_seg?;
    let (pfp, nfp) = (&prev_profile.fps, &next_profile.fps);

    let mut top = first_changed;
    let top_ref_end = (first_changed + 16).min(last_changed_end);
    while top > 0 {
        let cand = top - 1;
        let flat = if top < first_changed {
            fp_pair_flat(pfp, nfp, cand, top)
        } else {
            cand > 0 && fp_pair_flat(pfp, nfp, cand, cand - 1)
        };
        if !flat
            || row_diff_mean(prev, cand, next, cand, c0, c1) > STATIC_ROW_DIFF
            || !row_matches_pane_bg(prev, cand, first_changed, top_ref_end, c0, c1)
        {
            break;
        }
        top = cand;
    }

    let mut bottom = last_changed_end;
    let bot_ref_start = last_changed_end.saturating_sub(16).max(first_changed);
    while bottom < h {
        let cand = bottom;
        let flat = if bottom > last_changed_end {
            fp_pair_flat(pfp, nfp, cand, cand - 1)
        } else {
            cand + 1 < h && fp_pair_flat(pfp, nfp, cand, cand + 1)
        };
        if !flat
            || row_diff_mean(prev, cand, next, cand, c0, c1) > STATIC_ROW_DIFF
            || !row_matches_pane_bg(prev, cand, bot_ref_start, last_changed_end, c0, c1)
        {
            break;
        }
        bottom += 1;
    }

    if bottom.saturating_sub(top) < MIN_BAND_HEIGHT {
        return None;
    }
    Some((top, bottom))
}
