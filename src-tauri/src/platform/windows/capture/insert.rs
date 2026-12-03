use super::{
    quick_preview_layout::{format_preview_body, is_markdown_fence_line},
    target::{select_capture_target, window_pid},
};
use std::{
    mem::size_of,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::{
        Input::KeyboardAndMouse::{
            GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
            KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MAPVK_VK_TO_VSC, MapVirtualKeyW, SendInput,
            VK_BACK, VK_CONTROL, VK_HOME, VK_LSHIFT, VK_LWIN, VK_MENU, VK_RETURN, VK_RWIN,
            VK_SHIFT,
        },
        WindowsAndMessaging::{
            GetForegroundWindow, GetWindowTextLengthW, GetWindowTextW, SetForegroundWindow,
        },
    },
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InsertFormat {
    #[default]
    Plain,
    RawMarkdown,
}

impl InsertFormat {
    pub fn parse(value: Option<&str>) -> Self {
        match value.map(str::trim) {
            Some("rawMarkdown") | Some("raw_markdown") | Some("markdown") => Self::RawMarkdown,
            _ => Self::Plain,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum NewlineMode {
    #[default]
    Enter,
    ShiftEnter,
}

const MAX_INSERT_UTF16_UNITS: usize = 32_000;
const FOCUS_SETTLE_DELAY: Duration = Duration::from_millis(80);
const MODIFIER_POLL_DELAY: Duration = Duration::from_millis(10);
const MODIFIER_WAIT_TIMEOUT: Duration = Duration::from_millis(700);
const MAX_KEY_PAIRS_PER_CHUNK: usize = 8;
const CHUNK_PACING_DELAY: Duration = Duration::from_millis(12);
const NEWLINE_PACING_DELAY: Duration = Duration::from_millis(20);
const INDENT_PROBE_DELAY: Duration = Duration::from_millis(6);
const INDENT_RESET_DELAY: Duration = Duration::from_millis(12);
const TAB_INDENT_SPACES: &str = "    ";

static INSERT_IN_PROGRESS: AtomicBool = AtomicBool::new(false);

struct InsertGuard;

impl InsertGuard {
    fn acquire() -> Result<Self, String> {
        if INSERT_IN_PROGRESS
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err("Text insertion is already in progress.".into());
        }
        Ok(Self)
    }
}

impl Drop for InsertGuard {
    fn drop(&mut self) {
        INSERT_IN_PROGRESS.store(false, Ordering::SeqCst);
    }
}

pub(crate) fn prepare_text_for_insertion(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    let mut rest = value;
    while !rest.is_empty() {
        let (line, line_ending, next) = split_next_line(rest);
        if is_markdown_fence_line(line) {
            if next.is_empty() {
                trim_trailing_line_ending(&mut output);
            }
        } else {
            append_prepared_line(&mut output, line);
            output.push_str(line_ending);
        }
        rest = next;
    }
    output
}

fn normalize_indentation(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    let mut rest = value;
    while !rest.is_empty() {
        let (line, line_ending, next) = split_next_line(rest);
        append_prepared_line(&mut output, line);
        output.push_str(line_ending);
        rest = next;
    }
    output
}

pub(crate) fn prepare_text_with_format(value: &str, format: InsertFormat) -> String {
    match format {
        InsertFormat::Plain => prepare_text_for_insertion(&format_preview_body(value)),
        InsertFormat::RawMarkdown => normalize_indentation(value),
    }
}

fn contains_word(haystack: &str, needle: &str) -> bool {
    haystack
        .split(|ch: char| !ch.is_alphanumeric())
        .any(|word| word == needle)
}

pub(super) fn newline_mode_for_window_title(title: &str) -> NewlineMode {
    const SUBSTRING_HINTS: [&str; 13] = [
        "chrome",
        "firefox",
        "brave",
        "opera",
        "vivaldi",
        "slack",
        "discord",
        "teams",
        "whatsapp",
        "telegram",
        "messenger",
        "signal",
        "wechat",
    ];
    const WORD_HINTS: [&str; 3] = ["edge", "arc", "line"];
    let lowered = title.to_lowercase();
    if SUBSTRING_HINTS.iter().any(|hint| lowered.contains(hint))
        || WORD_HINTS.iter().any(|hint| contains_word(&lowered, hint))
    {
        NewlineMode::ShiftEnter
    } else {
        NewlineMode::Enter
    }
}

fn window_title(hwnd: HWND) -> String {
    let len = unsafe { GetWindowTextLengthW(hwnd) };
    if len <= 0 {
        return String::new();
    }
    let mut buffer = vec![0u16; len.min(256) as usize + 1];
    let copied = unsafe { GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
    if copied <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buffer[..copied as usize])
}

fn trim_trailing_line_ending(output: &mut String) {
    if output.ends_with("\r\n") {
        output.truncate(output.len() - 2);
    } else if output.ends_with('\n') || output.ends_with('\r') {
        output.pop();
    }
}

fn append_prepared_line(output: &mut String, line: &str) {
    if line.bytes().all(|byte| byte == b' ' || byte == b'\t') {
        return;
    }
    let indent_end = line
        .bytes()
        .take_while(|&byte| byte == b' ' || byte == b'\t')
        .count();
    for &byte in &line.as_bytes()[..indent_end] {
        if byte == b'\t' {
            output.push_str(TAB_INDENT_SPACES);
        } else {
            output.push(' ');
        }
    }
    output.push_str(&line[indent_end..]);
}

fn split_next_line(input: &str) -> (&str, &str, &str) {
    for (index, byte) in input.bytes().enumerate() {
        if byte == b'\r' {
            let ending_len = if input.as_bytes().get(index + 1) == Some(&b'\n') {
                2
            } else {
                1
            };
            return (
                &input[..index],
                &input[index..index + ending_len],
                &input[index + ending_len..],
            );
        }
        if byte == b'\n' {
            return (&input[..index], "\n", &input[index + 1..]);
        }
    }
    (input, "", "")
}

fn modifier_keys_held() -> bool {
    const MODIFIERS: [i32; 5] = [
        VK_CONTROL as i32,
        VK_SHIFT as i32,
        VK_MENU as i32,
        VK_LWIN as i32,
        VK_RWIN as i32,
    ];
    MODIFIERS
        .iter()
        .any(|&vk| (unsafe { GetAsyncKeyState(vk) } as u16 & 0x8000) != 0)
}

fn wait_for_modifiers_released() -> Result<(), String> {
    let deadline = Instant::now() + MODIFIER_WAIT_TIMEOUT;
    while modifier_keys_held() {
        if Instant::now() >= deadline {
            return Err("Release the shortcut keys before inserting.".into());
        }
        thread::sleep(MODIFIER_POLL_DELAY);
    }
    Ok(())
}

pub(super) struct InputChunk {
    pub(super) inputs: Vec<INPUT>,
    pub(super) pause: Duration,
}

fn is_utf16_high_surrogate(unit: u16) -> bool {
    (0xD800..=0xDBFF).contains(&unit)
}

fn scan_code(virtual_key: u16) -> u16 {
    unsafe { MapVirtualKeyW(u32::from(virtual_key), MAPVK_VK_TO_VSC) as u16 }
}

fn push_virtual_key_pair(inputs: &mut Vec<INPUT>, virtual_key: u16, extra_flags: u32) {
    let scan = scan_code(virtual_key);
    push_key_pair(inputs, virtual_key, scan, extra_flags);
}

fn indent_probe_chunk() -> InputChunk {
    let mut inputs = Vec::with_capacity(2);
    push_key_pair(&mut inputs, 0, b' ' as u16, KEYEVENTF_UNICODE);
    InputChunk {
        inputs,
        pause: INDENT_PROBE_DELAY,
    }
}

fn indent_reset_chunk() -> InputChunk {
    let shift_scan = scan_code(VK_LSHIFT);
    let home_scan = scan_code(VK_HOME);
    let back_scan = scan_code(VK_BACK);
    let inputs = vec![
        keyboard_input(VK_LSHIFT, shift_scan, 0),
        keyboard_input(VK_HOME, home_scan, KEYEVENTF_EXTENDEDKEY),
        keyboard_input(VK_HOME, home_scan, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP),
        keyboard_input(VK_LSHIFT, shift_scan, KEYEVENTF_KEYUP),
        keyboard_input(VK_BACK, back_scan, 0),
        keyboard_input(VK_BACK, back_scan, KEYEVENTF_KEYUP),
    ];
    InputChunk {
        inputs,
        pause: INDENT_RESET_DELAY,
    }
}

fn push_shift_enter(inputs: &mut Vec<INPUT>) {
    let shift_scan = scan_code(VK_LSHIFT);
    let return_scan = scan_code(VK_RETURN);
    inputs.push(keyboard_input(VK_LSHIFT, shift_scan, 0));
    inputs.push(keyboard_input(VK_RETURN, return_scan, 0));
    inputs.push(keyboard_input(VK_RETURN, return_scan, KEYEVENTF_KEYUP));
    inputs.push(keyboard_input(VK_LSHIFT, shift_scan, KEYEVENTF_KEYUP));
}

#[cfg(test)]
pub(super) fn build_input_chunks(value: &str, max_pairs: usize) -> Result<Vec<InputChunk>, String> {
    build_input_chunks_with_mode(value, max_pairs, NewlineMode::Enter)
}

pub(super) fn build_input_chunks_with_mode(
    value: &str,
    max_pairs: usize,
    newline_mode: NewlineMode,
) -> Result<Vec<InputChunk>, String> {
    let units: Vec<u16> = value.encode_utf16().collect();
    if units.is_empty() {
        return Err("There is no answer to insert.".into());
    }
    if units.len() > MAX_INSERT_UTF16_UNITS {
        return Err("The answer is too long to insert safely. Copy it instead.".into());
    }
    let max_events = max_pairs.max(1).saturating_mul(2);
    let mut chunks = Vec::new();
    let mut current = Vec::with_capacity(max_events + 4);
    let mut units = units.into_iter().peekable();
    while let Some(unit) = units.next() {
        let is_newline = if unit == b'\r' as u16 {
            if units.peek() == Some(&(b'\n' as u16)) {
                units.next();
            }
            true
        } else {
            unit == b'\n' as u16
        };
        if is_newline {
            match newline_mode {
                NewlineMode::Enter => {
                    push_virtual_key_pair(&mut current, VK_RETURN, 0);
                    chunks.push(InputChunk {
                        inputs: std::mem::take(&mut current),
                        pause: NEWLINE_PACING_DELAY,
                    });
                    chunks.push(indent_probe_chunk());
                    chunks.push(indent_reset_chunk());
                }
                NewlineMode::ShiftEnter => {
                    push_shift_enter(&mut current);
                    chunks.push(InputChunk {
                        inputs: std::mem::take(&mut current),
                        pause: NEWLINE_PACING_DELAY,
                    });
                }
            }
            continue;
        }
        push_key_pair(&mut current, 0, unit, KEYEVENTF_UNICODE);
        let next_is_newline =
            matches!(units.peek(), Some(&u) if u == b'\r' as u16 || u == b'\n' as u16);
        if current.len() >= max_events && !next_is_newline && !is_utf16_high_surrogate(unit) {
            chunks.push(InputChunk {
                inputs: std::mem::take(&mut current),
                pause: CHUNK_PACING_DELAY,
            });
        }
    }
    if !current.is_empty() {
        chunks.push(InputChunk {
            inputs: current,
            pause: CHUNK_PACING_DELAY,
        });
    }
    Ok(chunks)
}

fn text_has_indented_lines(value: &str) -> bool {
    value
        .lines()
        .any(|line| line.starts_with(' ') || line.starts_with('\t'))
}

pub(crate) fn insert_text_at_caret(value: &str) -> Result<(), String> {
    insert_text_at_caret_with_format(value, InsertFormat::Plain)
}

pub(crate) fn insert_text_at_caret_with_format(
    value: &str,
    format: InsertFormat,
) -> Result<(), String> {
    if super::automation_suspended() {
        return Err("Text insertion is disabled during restricted mode.".into());
    }
    let _guard = InsertGuard::acquire()?;
    let prepared = prepare_text_with_format(value, format);
    if prepared.is_empty() {
        return Err("There is no answer to insert.".into());
    }
    let target = select_capture_target()?;
    let hwnd = target.handle as HWND;
    let title = window_title(hwnd);
    let newline_mode = if text_has_indented_lines(&prepared) {
        NewlineMode::Enter
    } else {
        newline_mode_for_window_title(&title)
    };
    let chunks = build_input_chunks_with_mode(&prepared, MAX_KEY_PAIRS_PER_CHUNK, newline_mode)?;
    let already_foreground = unsafe { GetForegroundWindow() } == hwnd;
    if !already_foreground {
        if super::automation_suspended() {
            return Err("Text insertion was cancelled for restricted mode.".into());
        }
        if unsafe { SetForegroundWindow(hwnd) } == 0 {
            return Err("Windows could not focus the destination app. Focus it and retry.".into());
        }
        thread::sleep(FOCUS_SETTLE_DELAY);
    }
    wait_for_modifiers_released()?;
    for (chunk_index, chunk) in chunks.iter().enumerate() {
        if super::automation_suspended() {
            return Err("Text insertion was cancelled for restricted mode.".into());
        }
        if unsafe { GetForegroundWindow() } != hwnd
            || !target.matches(hwnd as isize, window_pid(hwnd))
        {
            return Err("The destination app changed before insertion. Focus it and retry.".into());
        }
        let sent = unsafe {
            SendInput(
                chunk.inputs.len() as u32,
                chunk.inputs.as_ptr(),
                size_of::<INPUT>() as i32,
            )
        };
        if sent != chunk.inputs.len() as u32 {
            return Err(
                "Windows could not send the complete answer. Focus an editable field and retry."
                    .into(),
            );
        }
        if chunk_index + 1 < chunks.len() {
            thread::sleep(chunk.pause);
        }
    }
    Ok(())
}

fn push_key_pair(inputs: &mut Vec<INPUT>, virtual_key: u16, scan_code: u16, flags: u32) {
    inputs.push(keyboard_input(virtual_key, scan_code, flags));
    inputs.push(keyboard_input(
        virtual_key,
        scan_code,
        flags | KEYEVENTF_KEYUP,
    ));
}

fn keyboard_input(virtual_key: u16, scan_code: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: virtual_key,
                wScan: scan_code,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indented_code_is_never_sent_with_shift_enter_in_browser_editors() {
        assert!(text_has_indented_lines("int main() {\n    return 0;\n}"));
        assert!(!text_has_indented_lines("First line\nSecond line"));
    }

    #[test]
    fn insert_format_parses_plain_and_raw_markdown_variants() {
        assert_eq!(InsertFormat::parse(None), InsertFormat::Plain);
        assert_eq!(InsertFormat::parse(Some("")), InsertFormat::Plain);
        assert_eq!(InsertFormat::parse(Some("plain")), InsertFormat::Plain);
        assert_eq!(
            InsertFormat::parse(Some("rawMarkdown")),
            InsertFormat::RawMarkdown
        );
        assert_eq!(
            InsertFormat::parse(Some(" raw_markdown ")),
            InsertFormat::RawMarkdown
        );
        assert_eq!(
            InsertFormat::parse(Some("markdown")),
            InsertFormat::RawMarkdown
        );
    }

    #[test]
    fn prepare_text_with_format_strips_markdown_for_plain_and_preserves_raw_markdown() {
        let sample = "### Heading\nUse **bold**, __under__, and `code`.\n```rust\nfn main() {\n\tlet value = `ok`;\n}\n```";
        let plain = prepare_text_with_format(sample, InsertFormat::Plain);
        assert_eq!(
            plain,
            "Heading\nUse bold, under, and code.\nfn main() {\n    let value = `ok`;\n}"
        );

        let raw = prepare_text_with_format(sample, InsertFormat::RawMarkdown);
        assert_eq!(
            raw,
            "### Heading\nUse **bold**, __under__, and `code`.\n```rust\nfn main() {\n    let value = `ok`;\n}\n```"
        );
    }

    #[test]
    fn newline_mode_picks_shift_enter_for_browsers_and_chat_apps_and_enter_for_editors() {
        for chat_title in [
            "Inbox - Google Chrome",
            "ChatGPT - Microsoft Edge",
            "Docs - Mozilla Firefox",
            "Brave Browser",
            "Arc",
            "Opera",
            "Vivaldi",
            "Slack | #general",
            "Discord",
            "Microsoft Teams",
            "WhatsApp",
            "Telegram Desktop",
            "Messenger",
            "Signal",
            "WeChat",
            "LINE",
        ] {
            assert_eq!(
                newline_mode_for_window_title(chat_title),
                NewlineMode::ShiftEnter,
                "expected ShiftEnter for {chat_title}"
            );
        }

        for editor_title in [
            "Untitled - Notepad",
            "insert.rs - otto - Visual Studio Code",
            "architecture.rs - Visual Studio Code",
            "outline.md - Obsidian",
            "knowledge.md - Obsidian",
            "Document1 - Word",
            "",
        ] {
            assert_eq!(
                newline_mode_for_window_title(editor_title),
                NewlineMode::Enter,
                "expected Enter for {editor_title}"
            );
        }
    }

    #[test]
    fn shift_enter_mode_wraps_return_with_left_shift_and_skips_indent_reset() {
        let chunks = build_input_chunks_with_mode("A\nB", 8, NewlineMode::ShiftEnter).unwrap();
        assert_eq!(chunks.len(), 2);

        let first = &chunks[0].inputs;
        assert_eq!(first.len(), 6);
        unsafe {
            assert_eq!(first[0].Anonymous.ki.wScan, 'A' as u16);
            assert_eq!(first[0].Anonymous.ki.dwFlags, KEYEVENTF_UNICODE);
            assert_eq!(first[2].Anonymous.ki.wVk, VK_LSHIFT);
            assert_eq!(first[2].Anonymous.ki.dwFlags, 0);
            assert_eq!(first[3].Anonymous.ki.wVk, VK_RETURN);
            assert_eq!(first[3].Anonymous.ki.dwFlags, 0);
            assert_eq!(first[4].Anonymous.ki.wVk, VK_RETURN);
            assert_eq!(first[4].Anonymous.ki.dwFlags, KEYEVENTF_KEYUP);
            assert_eq!(first[5].Anonymous.ki.wVk, VK_LSHIFT);
            assert_eq!(first[5].Anonymous.ki.dwFlags, KEYEVENTF_KEYUP);
        }

        let second = &chunks[1].inputs;
        assert_eq!(second.len(), 2);
        unsafe {
            assert_eq!(second[0].Anonymous.ki.wScan, 'B' as u16);
            assert_eq!(second[0].Anonymous.ki.dwFlags, KEYEVENTF_UNICODE);
        }

        let has_home_or_back = chunks.iter().flat_map(|c| &c.inputs).any(|input| {
            let vk = unsafe { input.Anonymous.ki.wVk };
            vk == VK_HOME || vk == VK_BACK
        });
        assert!(!has_home_or_back);
    }
}
