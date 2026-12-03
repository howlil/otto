use super::{
    region_scroll_band::{
        FINGERPRINT_BUCKETS, MIN_BAND_HEIGHT, VERTICAL_ACTIVE_BUCKET_DIFF, frame_row,
        row_has_change,
    },
    scroll::RgbaFrame,
};

const TEXTURED_ROW_CONTRAST: u8 = 18;
const MAX_EXPLICIT_TRIMMED_DIFF: u32 = 5;
const MAX_PASSIVE_TRIMMED_DIFF: u32 = 2;
const MIN_EXPLICIT_INLIER_PCT: usize = 55;
const MIN_PASSIVE_INLIER_PCT: usize = 65;
const INLIER_ROW_ERROR_LIMIT: u32 = 12;
const BAD_PIXEL_CHANNEL_DIFF: u8 = 20;
const MIN_EXPLICIT_ACTIVE_ROWS: usize = 4;
const MIN_PASSIVE_ACTIVE_ROWS: usize = 10;
const MIN_PASSIVE_BAND_HEIGHT: usize = 64;
const MIN_EXPLICIT_DELTA: usize = 4;
const MIN_PASSIVE_DELTA: usize = 6;
const COARSE_CANDIDATE_COUNT: usize = 12;
const COARSE_PEAK_SPACING: usize = 3;

pub(super) struct FrameProfile {
    pub(super) c0: usize,
    pub(super) c1: usize,
    pub(super) fps: Vec<[u16; FINGERPRINT_BUCKETS]>,
    pub(super) vert_active: Vec<bool>,
    pub(super) contrasted: Vec<bool>,
}

pub(super) fn fp_max_diff(a: &[u16; FINGERPRINT_BUCKETS], b: &[u16; FINGERPRINT_BUCKETS]) -> u16 {
    let (mut mx, mut i) = (0_u16, 0);
    while i < FINGERPRINT_BUCKETS {
        mx = mx.max(a[i].abs_diff(b[i]));
        i += 1;
    }
    mx
}

pub(super) fn build_frame_profile(f: &RgbaFrame, c0: usize, c1: usize) -> FrameProfile {
    let span = c1.saturating_sub(c0).max(1);
    let bw = (span / FINGERPRINT_BUCKETS).max(1);
    let step = (bw / 4).max(1);
    let mut fps = Vec::with_capacity(f.height);
    let mut row_contrast = Vec::with_capacity(f.height);
    let mut contrasted = Vec::with_capacity(f.height);
    for y in 0..f.height {
        let row = frame_row(f, y);
        let mut buckets = [0_u16; FINGERPRINT_BUCKETS];
        let mut min_c = [255_u8; 3];
        let mut max_c = [0_u8; 3];
        for (bi, slot) in buckets.iter_mut().enumerate() {
            let s = c0 + bi * bw;
            if s >= c1 {
                break;
            }
            let e = (s + bw).min(c1);
            let (mut sum, mut count) = (0_u32, 0_u32);
            let mut x = s;
            while x < e {
                let i = x * 4;
                let (r, g, b) = (row[i], row[i + 1], row[i + 2]);
                min_c[0] = min_c[0].min(r);
                min_c[1] = min_c[1].min(g);
                min_c[2] = min_c[2].min(b);
                max_c[0] = max_c[0].max(r);
                max_c[1] = max_c[1].max(g);
                max_c[2] = max_c[2].max(b);
                sum += u32::from(r) + u32::from(g) + u32::from(b);
                count += 3;
                x += step;
            }
            *slot = sum.checked_div(count).unwrap_or(0) as u16;
        }
        let contrast = (max_c[0].saturating_sub(min_c[0]))
            .max(max_c[1].saturating_sub(min_c[1]))
            .max(max_c[2].saturating_sub(min_c[2]));
        fps.push(buckets);
        row_contrast.push(contrast);
        contrasted.push(contrast >= TEXTURED_ROW_CONTRAST);
    }
    let mut vert_active = vec![false; f.height];
    for y in 0..f.height.saturating_sub(1) {
        if row_has_change(f, y, f, y + 1, c0, c1)
            || fp_max_diff(&fps[y], &fps[y + 1]) >= VERTICAL_ACTIVE_BUCKET_DIFF
        {
            if row_contrast[y] > row_contrast[y + 1].saturating_add(12) {
                vert_active[y] = true;
            } else if row_contrast[y + 1] > row_contrast[y].saturating_add(12) {
                vert_active[y + 1] = true;
            } else {
                vert_active[y] = true;
                vert_active[y + 1] = true;
            }
        }
    }
    FrameProfile {
        c0,
        c1,
        fps,
        vert_active,
        contrasted,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct BandMatch {
    pub(super) top: usize,
    pub(super) bottom: usize,
    pub(super) delta_y: usize,
    pub(super) avg: u32,
    pub(super) inliers: usize,
    pub(super) inlier_pct: usize,
    pub(super) var: u32,
}

fn fp_score(a: &[u16; FINGERPRINT_BUCKETS], b: &[u16; FINGERPRINT_BUCKETS]) -> u32 {
    let mut sum = 0_u32;
    let mut mx = 0_u32;
    let mut i = 0;
    while i < FINGERPRINT_BUCKETS {
        let d = a[i].abs_diff(b[i]) as u32;
        sum += d;
        if d > mx {
            mx = d;
        }
        i += 1;
    }
    (sum / FINGERPRINT_BUCKETS as u32) + (mx / 4)
}

fn band_variance(fp: &[[u16; FINGERPRINT_BUCKETS]], start: usize, end: usize) -> u32 {
    if end <= start + 1 {
        return 0;
    }
    let step = ((end - start) / 32).max(1);
    let mut acc = 0_u32;
    let mut y = start;
    while y + step < end {
        acc = acc.saturating_add(fp_score(&fp[y], &fp[y + step]));
        y += step;
    }
    acc
}

fn row_match_error(
    a: &RgbaFrame,
    ay: usize,
    b: &RgbaFrame,
    by: usize,
    c0: usize,
    c1: usize,
) -> u32 {
    let (ra, rb, span) = (frame_row(a, ay), frame_row(b, by), c1.saturating_sub(c0));
    if span == 0 {
        return u32::MAX;
    }
    let step = (span / 128).max(1);
    let (mut sum, mut count, mut bad, mut samples) = (0_u64, 0_u64, 0_u64, 0_u64);
    let mut x = c0;
    while x < c1 {
        let i = x * 4;
        let dr = ra[i].abs_diff(rb[i]);
        let dg = ra[i + 1].abs_diff(rb[i + 1]);
        let db = ra[i + 2].abs_diff(rb[i + 2]);
        sum += u64::from(dr) + u64::from(dg) + u64::from(db);
        count += 3;
        samples += 1;
        if dr.max(dg).max(db) >= BAD_PIXEL_CHANNEL_DIFF {
            bad += 1;
        }
        x += step;
    }
    let mean = (sum / count.max(1)) as u32;
    let bad_pct = ((bad * 100) / samples.max(1)) as u32;
    mean.saturating_add(bad_pct / 4)
}

fn trimmed_mean_u32(diffs: &mut [u32], keep_num: usize, keep_den: usize) -> u32 {
    if diffs.is_empty() {
        return u32::MAX;
    }
    diffs.sort_unstable();
    let keep = ((diffs.len() * keep_num) / keep_den).max(1);
    let mut sum = 0_u64;
    let mut i = 0;
    while i < keep {
        sum += u64::from(diffs[i]);
        i += 1;
    }
    (sum / keep as u64) as u32
}

pub(super) fn find_band_overlap(
    prev: &RgbaFrame,
    next: &RgbaFrame,
    prev_profile: &FrameProfile,
    next_profile: &FrameProfile,
    bounds: (usize, usize),
    explicit_scroll: bool,
) -> Option<BandMatch> {
    let (c0, c1) = (prev_profile.c0, prev_profile.c1);
    if c1 <= c0 {
        return None;
    }
    let (top, bottom) = bounds;
    let band_h = bottom.saturating_sub(top);
    let min_band = if explicit_scroll {
        MIN_BAND_HEIGHT
    } else {
        MIN_PASSIVE_BAND_HEIGHT
    };
    if band_h < min_band {
        return None;
    }
    let min_ov = (band_h / 8).clamp(16, 96).min(band_h - 1);
    let min_step = if explicit_scroll {
        MIN_EXPLICIT_DELTA
    } else {
        MIN_PASSIVE_DELTA
    };
    let (min_d, max_d) = (min_step.min(band_h - min_ov), band_h - min_ov);
    if min_d > max_d {
        return None;
    }

    let min_active = if explicit_scroll {
        MIN_EXPLICIT_ACTIVE_ROWS
    } else {
        MIN_PASSIVE_ACTIVE_ROWS
    };
    let vact_count = (top..bottom)
        .filter(|&y| prev_profile.vert_active[y] || next_profile.vert_active[y])
        .count();
    let con_count = (top..bottom)
        .filter(|&y| prev_profile.contrasted[y] || next_profile.contrasted[y])
        .count();
    let (p_act, n_act, use_active) = if vact_count >= min_active {
        (&prev_profile.vert_active, &next_profile.vert_active, true)
    } else if con_count >= min_active && band_variance(&next_profile.fps, top, bottom) > 0 {
        (&prev_profile.contrasted, &next_profile.contrasted, true)
    } else if !explicit_scroll {
        return None;
    } else {
        (&prev_profile.vert_active, &next_profile.vert_active, false)
    };

    let (pfp, nfp) = (&prev_profile.fps, &next_profile.fps);
    let mut eval = Vec::with_capacity(96);
    let mut coarse: Vec<(u32, u32, usize, usize)> = Vec::with_capacity(max_d - min_d + 1);
    for dy in min_d..=max_d {
        let ov = band_h - dy;
        let step = (ov / 64).max(1);
        eval.clear();
        let mut off = 0;
        while off < ov {
            let py = top + dy + off;
            let ny = top + off;
            if !use_active || p_act[py] || n_act[ny] {
                eval.push(fp_score(&pfp[py], &nfp[ny]));
            }
            off += step;
        }
        let coarse_min = (min_active / step).max(MIN_EXPLICIT_ACTIVE_ROWS);
        if use_active && eval.len() < coarse_min {
            continue;
        }
        let total = eval.len().max(1);
        let inl = eval
            .iter()
            .filter(|&&d| d <= INLIER_ROW_ERROR_LIMIT)
            .count();
        let inl_pct = (inl * 100) / total;
        let avg60 = trimmed_mean_u32(&mut eval, 3, 5);
        let avg80 = trimmed_mean_u32(&mut eval, 4, 5);
        coarse.push((avg60, avg80, usize::MAX - inl_pct, dy));
    }
    coarse.sort_unstable();
    let mut candidates: Vec<usize> = Vec::with_capacity(COARSE_CANDIDATE_COUNT);
    for &(_, _, _, dy) in &coarse {
        if candidates
            .iter()
            .all(|&picked| picked.abs_diff(dy) >= COARSE_PEAK_SPACING)
        {
            candidates.push(dy);
            if candidates.len() >= COARSE_CANDIDATE_COUNT {
                break;
            }
        }
    }
    if candidates.len() < COARSE_CANDIDATE_COUNT {
        for &(_, _, _, dy) in &coarse {
            if !candidates.contains(&dy) {
                candidates.push(dy);
                if candidates.len() >= COARSE_CANDIDATE_COUNT {
                    break;
                }
            }
        }
    }

    let max_avg = if explicit_scroll {
        MAX_EXPLICIT_TRIMMED_DIFF
    } else {
        MAX_PASSIVE_TRIMMED_DIFF
    };
    let min_inlier = if explicit_scroll {
        MIN_EXPLICIT_INLIER_PCT
    } else {
        MIN_PASSIVE_INLIER_PCT
    };

    let mut eval_candidate = |dy: usize| -> Option<BandMatch> {
        if dy < min_d || dy > max_d {
            return None;
        }
        let ov = band_h - dy;
        let step = (ov / 96).max(1);
        eval.clear();
        let mut off = 0;
        while off < ov {
            let py = top + dy + off;
            let ny = top + off;
            if !use_active || p_act[py] || n_act[ny] {
                eval.push(row_match_error(prev, py, next, ny, c0, c1));
            }
            off += step;
        }
        if use_active && eval.len() < min_active {
            return None;
        }
        let total = eval.len().max(1);
        let mut inliers = 0_usize;
        for &d in &eval {
            if d <= INLIER_ROW_ERROR_LIMIT {
                inliers += 1;
            }
        }
        let inlier_pct = (inliers * 100) / total;
        let avg = trimmed_mean_u32(&mut eval, 3, 5);
        if avg > max_avg || inlier_pct < min_inlier {
            return None;
        }
        let var = band_variance(nfp, top, top + ov);
        if use_active && var == 0 {
            return None;
        }
        Some(BandMatch {
            top,
            bottom,
            delta_y: dy,
            avg,
            inliers,
            inlier_pct,
            var,
        })
    };

    let mut best: Option<BandMatch> = None;
    let mut tested = vec![false; max_d - min_d + 1];
    for &peak in &candidates {
        let lo = peak.saturating_sub(2).max(min_d);
        let hi = (peak + 2).min(max_d);
        for dy in lo..=hi {
            let slot = dy - min_d;
            if tested[slot] {
                continue;
            }
            tested[slot] = true;
            if let Some(cand) = eval_candidate(dy)
                && is_better_match(cand, best)
            {
                best = Some(cand);
            }
        }
    }
    best.map(|mut winner| {
        let lo = winner.delta_y.saturating_sub(2).max(min_d);
        let hi = (winner.delta_y + 2).min(max_d);
        let mut best_full = full_overlap_error(prev, next, top, band_h, winner.delta_y, c0, c1);
        for dy in lo..=hi {
            if dy == winner.delta_y {
                continue;
            }
            let err = full_overlap_error(prev, next, top, band_h, dy, c0, c1);
            if err < best_full
                && let Some(cand) = eval_candidate(dy)
            {
                best_full = err;
                winner = cand;
            }
        }
        winner
    })
}

fn full_overlap_error(
    prev: &RgbaFrame,
    next: &RgbaFrame,
    top: usize,
    band_h: usize,
    dy: usize,
    c0: usize,
    c1: usize,
) -> u64 {
    let ov = band_h.saturating_sub(dy);
    if ov == 0 {
        return u64::MAX;
    }
    let step = (ov / 160).max(1);
    let (mut sum, mut count) = (0_u64, 0_u64);
    let mut off = 0;
    while off < ov {
        sum += u64::from(row_match_error(
            prev,
            top + dy + off,
            next,
            top + off,
            c0,
            c1,
        ));
        count += 1;
        off += step;
    }
    (sum * 100) / count.max(1)
}

fn is_better_match(cand: BandMatch, best: Option<BandMatch>) -> bool {
    best.is_none_or(|cur| {
        if cand.avg + 1 < cur.avg {
            return true;
        }
        if cand.avg > cur.avg + 1 {
            return false;
        }
        if cand.inlier_pct > cur.inlier_pct + 15 && cand.inliers * 2 >= cur.inliers {
            return true;
        }
        if cur.inlier_pct > cand.inlier_pct + 15 && cur.inliers * 2 >= cand.inliers {
            return false;
        }
        if cand.inliers > cur.inliers + 2 {
            return true;
        }
        if cur.inliers > cand.inliers + 2 {
            return false;
        }
        cand.inlier_pct > cur.inlier_pct + 4
            || (cand.inlier_pct.abs_diff(cur.inlier_pct) <= 4
                && (cand.var > cur.var || (cand.var == cur.var && cand.delta_y < cur.delta_y)))
    })
}
