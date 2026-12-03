pub const MAX_PREVIEW_WIDTH_DIP: i32 = 380;
pub const MIN_PREVIEW_WIDTH_DIP: i32 = 196;
pub const MAX_PREVIEW_HEIGHT_DIP: i32 = 240;
pub const CURSOR_GAP_DIP: i32 = 14;
pub const SCREEN_MARGIN_DIP: i32 = 12;
pub const PREVIEW_PADDING_X_DIP: i32 = 14;
pub const PREVIEW_PADDING_Y_DIP: i32 = 10;
pub const PREVIEW_HEADER_HEIGHT_DIP: i32 = 20;
pub const PREVIEW_FOOTER_HEIGHT_DIP: i32 = 20;
pub const SCROLL_STEP_DIP: i32 = 44;
const MAX_PREVIEW_BODY_CHARS: usize = 12_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PreviewRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl PreviewRect {
    pub const fn width(self) -> i32 {
        self.right.saturating_sub(self.left)
    }

    pub const fn height(self) -> i32 {
        self.bottom.saturating_sub(self.top)
    }
}

pub fn scale_dip(dip: i32, dpi: i32) -> i32 {
    let clamped_dpi = dpi.clamp(72, 384);
    ((i64::from(dip) * i64::from(clamped_dpi) + 48) / 96) as i32
}

pub fn compute_anchor_rect(
    cursor_x: i32,
    cursor_y: i32,
    width: i32,
    height: i32,
    work_area: PreviewRect,
    gap: i32,
    margin: i32,
) -> PreviewRect {
    let width = width.max(1);
    let height = height.max(1);
    let min_left = work_area.left.saturating_add(margin);
    let max_left = work_area
        .right
        .saturating_sub(margin)
        .saturating_sub(width)
        .max(min_left);
    let centered_left = cursor_x.saturating_sub(width / 2);
    let left = centered_left.clamp(min_left, max_left);

    let min_top = work_area.top.saturating_add(margin);
    let max_top = work_area
        .bottom
        .saturating_sub(margin)
        .saturating_sub(height)
        .max(min_top);
    let above_top = cursor_y.saturating_sub(gap).saturating_sub(height);
    let preferred_top = if above_top >= min_top {
        above_top
    } else {
        cursor_y.saturating_add(gap)
    };
    let top = preferred_top.clamp(min_top, max_top);

    PreviewRect {
        left,
        top,
        right: left.saturating_add(width),
        bottom: top.saturating_add(height),
    }
}

pub fn is_markdown_fence_line(line: &str) -> bool {
    let trimmed = line.trim_start_matches([' ', '\t']);
    trimmed.starts_with("```") || trimmed.starts_with("~~~")
}

pub fn format_preview_body(raw: &str) -> String {
    let normalized = raw.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines = Vec::new();
    let mut in_code_block = false;
    let mut consecutive_blank = 0usize;

    for raw_line in normalized.split('\n') {
        if is_markdown_fence_line(raw_line) {
            in_code_block = !in_code_block;
            continue;
        }
        let cleaned = if in_code_block {
            raw_line.trim_end().to_owned()
        } else {
            clean_prose_line(raw_line)
        };
        if cleaned.trim().is_empty() {
            if !lines.is_empty() && consecutive_blank == 0 {
                lines.push(String::new());
                consecutive_blank = 1;
            }
            continue;
        }
        consecutive_blank = 0;
        lines.push(cleaned);
    }

    while lines.last().is_some_and(|line| line.is_empty()) {
        lines.pop();
    }

    let joined = lines.join("\n");
    if joined.chars().count() <= MAX_PREVIEW_BODY_CHARS {
        return joined;
    }
    let mut truncated: String = joined.chars().take(MAX_PREVIEW_BODY_CHARS).collect();
    truncated.push('…');
    truncated
}

fn clean_prose_line(line: &str) -> String {
    let trimmed_end = line.trim_end();
    let indent_len = trimmed_end.len() - trimmed_end.trim_start_matches([' ', '\t']).len();
    let indent = &trimmed_end[..indent_len];
    let rest = &trimmed_end[indent_len..];

    let without_heading = strip_heading_prefix(rest);
    let with_bullet = replace_bullet_prefix(without_heading);
    let cleaned = strip_inline_emphasis(&with_bullet);
    if indent.is_empty() {
        cleaned
    } else {
        format!("{indent}{cleaned}")
    }
}

fn strip_heading_prefix(text: &str) -> &str {
    let hashes = text.bytes().take_while(|&byte| byte == b'#').count();
    if (1..=6).contains(&hashes) {
        let remainder = &text[hashes..];
        if let Some(stripped) = remainder.strip_prefix(' ') {
            return stripped.trim_start();
        }
    }
    text
}

fn replace_bullet_prefix(text: &str) -> String {
    if let Some(rest) = text.strip_prefix("- ").or_else(|| text.strip_prefix("* ")) {
        return format!("• {rest}");
    }
    text.to_owned()
}

fn strip_inline_emphasis(text: &str) -> String {
    text.replace("**", "").replace("__", "").replace('`', "")
}

pub(super) fn compact_prompt_snippet(prompt: &str, max_chars: usize) -> String {
    let normalized = prompt.split_whitespace().collect::<Vec<_>>().join(" ");
    if normalized.chars().count() <= max_chars {
        return normalized;
    }
    let head: String = normalized
        .chars()
        .take(max_chars.saturating_sub(1))
        .collect();
    format!("{}…", head.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anchor_places_above_cursor_and_flips_below_near_top_edge() {
        let work = PreviewRect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        };
        let above = compute_anchor_rect(960, 500, 360, 180, work, 14, 12);
        assert_eq!(above.left, 780);
        assert_eq!(above.bottom, 486);
        assert_eq!(above.top, 306);

        let flipped = compute_anchor_rect(960, 80, 360, 180, work, 14, 12);
        assert_eq!(flipped.top, 94);
        assert_eq!(flipped.bottom, 274);

        let clamped_left = compute_anchor_rect(20, 500, 360, 180, work, 14, 12);
        assert_eq!(clamped_left.left, 12);
        assert_eq!(clamped_left.right, 372);

        let clamped_right = compute_anchor_rect(1910, 500, 360, 180, work, 14, 12);
        assert_eq!(clamped_right.right, 1908);
        assert_eq!(clamped_right.left, 1548);
    }

    #[test]
    fn preview_body_strips_markdown_fences_and_cleans_light_syntax() {
        let raw =
            "### Answer\r\n- **First** `item`\r\n```rust\r\nlet x = 1;\r\n```\r\n\r\n\r\nDone";
        let formatted = format_preview_body(raw);
        assert_eq!(formatted, "Answer\n• First item\nlet x = 1;\n\nDone");
    }
}
