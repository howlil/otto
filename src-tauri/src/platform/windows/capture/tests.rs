use super::*;
use std::{
    fs,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, SystemTime},
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MOD_CONTROL, MOD_NOREPEAT,
    VK_BACK, VK_HOME, VK_LSHIFT, VK_RETURN,
};

#[test]
fn cleanup_removes_only_old_captures_from_confirmed_exited_processes() {
    let now = SystemTime::now();
    let nonce = now
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let directory =
        std::env::temp_dir().join(format!("otto-cleanup-test-{}-{nonce}", std::process::id()));
    fs::create_dir(&directory).unwrap();
    let old = now - Duration::from_secs(48 * 60 * 60);
    let dead_pid = u32::MAX - 1;
    let active_pid = u32::MAX - 2;
    let dead_file = directory.join(format!("{CAPTURE_FILE_PREFIX}{dead_pid}-{nonce}.png"));
    let active_file = directory.join(format!("{CAPTURE_FILE_PREFIX}{active_pid}-{nonce}.png"));
    let recent_file = directory.join(format!(
        "{CAPTURE_FILE_PREFIX}{dead_pid}-1234567890123456.png"
    ));
    let unrelated_file = directory.join(format!("user-{dead_pid}-{nonce}.png"));
    let invalid_file = directory.join(format!("{CAPTURE_FILE_PREFIX}{dead_pid}-invalid.png"));

    for path in [
        &dead_file,
        &active_file,
        &recent_file,
        &unrelated_file,
        &invalid_file,
    ] {
        let file = fs::File::create(path).unwrap();
        if path != &recent_file {
            file.set_times(fs::FileTimes::new().set_modified(old))
                .unwrap();
        }
    }

    let count = cleanup_orphan_captures(&directory, now, |pid| pid == active_pid);
    assert_eq!(count, 1);
    assert!(!dead_file.exists());
    assert!(active_file.exists());
    assert!(recent_file.exists());
    assert!(unrelated_file.exists());
    assert!(invalid_file.exists());
    assert_eq!(
        cleanup_orphan_captures(&directory, now, |pid| pid == active_pid),
        0
    );
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn capture_cleanup_rejects_unowned_or_ambiguous_names() {
    assert_eq!(
        capture_file_owner("otto-capture-42-1234567890123456.png"),
        Some(42)
    );
    for name in [
        "otto-42-1234567890123456.png",
        "otto-capture-0-1234567890123456.png",
        "otto-capture-42-invalid.png",
        "otto-capture-42-1234567890123456.txt",
        "otto-capture-42-1234567890123456.png.bak",
        "otto-capture-42-1234567890123456/../../secret.png",
    ] {
        assert_eq!(capture_file_owner(name), None, "accepted {name}");
    }
}

#[test]
fn capture_target_preflight_rejects_invalid_window_without_scheduling_work() {
    let unavailable = capture_intent(CaptureSource::Window, true, || {
        Err("Window target changed. Refocus the app and retry.".into())
    });
    assert!(
        unavailable
            .err()
            .expect("invalid target must fail")
            .contains("Window target changed")
    );

    let no_hook = capture_intent(CaptureSource::Window, false, || {
        panic!("No window lookup is allowed when foreground tracking is unavailable")
    });
    assert_eq!(
        no_hook.err().expect("missing hook must fail"),
        "Window focus tracking is unavailable."
    );

    let target = WindowTarget {
        handle: 17,
        pid: 31,
    };
    let selected = capture_intent(CaptureSource::Window, true, || Ok(target)).unwrap();
    assert!(matches!(selected, CaptureIntent::Window(actual) if actual == target));

    let scrolling = capture_intent(CaptureSource::ScrollingWindow, true, || Ok(target)).unwrap();
    assert!(matches!(scrolling, CaptureIntent::ScrollingWindow(actual) if actual == target));

    let full_screen = capture_intent(CaptureSource::FullScreen, false, || {
        panic!("Full-screen capture must not require a window target or foreground hook")
    });
    assert!(matches!(full_screen, Ok(CaptureIntent::FullScreen)));

    let selected_text = capture_intent(CaptureSource::SelectedText, false, || {
        panic!("Selected text must not require a window target or foreground hook")
    });
    assert!(matches!(selected_text, Ok(CaptureIntent::SelectedText)));

    let region = capture_intent(CaptureSource::Region, false, || {
        panic!("Region capture must not require a window target or foreground hook")
    });
    assert!(matches!(region, Ok(CaptureIntent::Region)));
}

#[test]
fn source_configuration_failure_preserves_capture_hotkey_state() {
    let (changes, _messages) = mpsc::channel();
    let gate = Arc::new(AtomicBool::new(true));
    let hotkeys = CaptureHotkeys {
        changes,
        thread_id: 0,
        armed: Arc::clone(&gate),
    };
    assert!(hotkeys.configure_source("fullScreen").is_err());
    assert!(gate.load(Ordering::SeqCst));
}

#[test]
fn unsupported_capture_source_never_selects_a_default() {
    assert_eq!(
        CaptureSource::parse("selectedText").unwrap(),
        CaptureSource::SelectedText
    );
    assert_eq!(
        CaptureSource::parse("window").unwrap(),
        CaptureSource::Window
    );
    assert_eq!(
        CaptureSource::parse("scrollingWindow").unwrap(),
        CaptureSource::ScrollingWindow
    );
    assert_eq!(
        CaptureSource::parse("fullScreen").unwrap(),
        CaptureSource::FullScreen
    );
    assert_eq!(
        CaptureSource::parse("region").unwrap(),
        CaptureSource::Region
    );
    assert!(CaptureSource::parse("screen").is_err());
    assert!(CaptureSource::parse("").is_err());
}

#[test]
fn selected_text_is_cleaned_and_bounded_without_breaking_utf8() {
    let cleaned = normalize_selected_text("\r\nQuestion?  \r\n\r\n\r\nAnswer\0\r\n").unwrap();
    assert_eq!(cleaned, "Question?\n\nAnswer");

    let bounded = normalize_selected_text(&"🙂".repeat(10_000)).unwrap();
    assert!(bounded.len() <= 24_000);
    assert!(bounded.is_char_boundary(bounded.len()));
    assert!(normalize_selected_text(" \r\n\0 ").is_err());
}

#[test]
fn text_insertion_builds_bounded_unicode_key_pairs() {
    let chunks = build_input_chunks("A🙂`", 8).unwrap();
    assert_eq!(chunks.len(), 1);
    let inputs = &chunks[0].inputs;
    assert_eq!(inputs.len(), 8);
    unsafe {
        assert_eq!(inputs[0].Anonymous.ki.wScan, 'A' as u16);
        assert_eq!(inputs[0].Anonymous.ki.dwFlags, KEYEVENTF_UNICODE);
        assert_eq!(
            inputs[1].Anonymous.ki.dwFlags,
            KEYEVENTF_UNICODE | KEYEVENTF_KEYUP
        );
        assert_eq!(inputs[6].Anonymous.ki.wScan, '`' as u16);
        assert_eq!(inputs[6].Anonymous.ki.dwFlags, KEYEVENTF_UNICODE);
    }
    assert!(build_input_chunks("", 8).is_err());
    assert!(build_input_chunks(&"a".repeat(32_001), 8).is_err());
}

#[test]
fn text_insertion_maps_line_breaks_to_enter_and_atomic_indent_reset() {
    let chunks = build_input_chunks("A\r\nB\nC\rD", 8).unwrap();
    assert_eq!(chunks.len(), 10);
    for enter_chunk_index in [0, 3, 6] {
        let enter_inputs = &chunks[enter_chunk_index].inputs;
        assert_eq!(enter_inputs.len(), 4);
        unsafe {
            assert_eq!(enter_inputs[2].Anonymous.ki.wVk, VK_RETURN);
            assert_eq!(enter_inputs[2].Anonymous.ki.dwFlags, 0);
            assert_eq!(enter_inputs[3].Anonymous.ki.wVk, VK_RETURN);
            assert_eq!(enter_inputs[3].Anonymous.ki.dwFlags, KEYEVENTF_KEYUP);
        }

        let probe_inputs = &chunks[enter_chunk_index + 1].inputs;
        assert_eq!(probe_inputs.len(), 2);
        unsafe {
            assert_eq!(probe_inputs[0].Anonymous.ki.wScan, ' ' as u16);
            assert_eq!(probe_inputs[0].Anonymous.ki.dwFlags, KEYEVENTF_UNICODE);
            assert_eq!(
                probe_inputs[1].Anonymous.ki.dwFlags,
                KEYEVENTF_UNICODE | KEYEVENTF_KEYUP
            );
        }

        let reset_inputs = &chunks[enter_chunk_index + 2].inputs;
        assert_eq!(reset_inputs.len(), 6);
        unsafe {
            assert_eq!(reset_inputs[0].Anonymous.ki.wVk, VK_LSHIFT);
            assert_eq!(reset_inputs[0].Anonymous.ki.dwFlags, 0);
            assert_eq!(reset_inputs[1].Anonymous.ki.wVk, VK_HOME);
            assert_eq!(reset_inputs[1].Anonymous.ki.dwFlags, KEYEVENTF_EXTENDEDKEY);
            assert_eq!(reset_inputs[2].Anonymous.ki.wVk, VK_HOME);
            assert_eq!(
                reset_inputs[2].Anonymous.ki.dwFlags,
                KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP
            );
            assert_eq!(reset_inputs[3].Anonymous.ki.wVk, VK_LSHIFT);
            assert_eq!(reset_inputs[3].Anonymous.ki.dwFlags, KEYEVENTF_KEYUP);
            assert_eq!(reset_inputs[4].Anonymous.ki.wVk, VK_BACK);
            assert_eq!(reset_inputs[4].Anonymous.ki.dwFlags, 0);
            assert_eq!(reset_inputs[5].Anonymous.ki.wVk, VK_BACK);
            assert_eq!(reset_inputs[5].Anonymous.ki.dwFlags, KEYEVENTF_KEYUP);
        }
    }
}

#[test]
fn unknown_foreground_never_falls_back_to_an_unrelated_window() {
    let last = WindowTarget {
        handle: 10,
        pid: 20,
    };
    let current = WindowTarget {
        handle: 30,
        pid: 40,
    };
    assert_eq!(
        choose_capture_target(0, 99, Some(current), Some(last)),
        None
    );
    assert_eq!(choose_capture_target(99, 99, None, Some(last)), Some(last));
    assert_eq!(
        choose_capture_target(40, 99, Some(current), Some(last)),
        Some(current)
    );
    assert_eq!(choose_capture_target(40, 99, None, Some(last)), None);
}

#[test]
fn captured_window_identity_must_not_change_process() {
    let pinned = WindowTarget {
        handle: 12,
        pid: 42,
    };
    assert!(pinned.matches(12, 42));
    assert!(!pinned.matches(12, 43));
    assert!(!pinned.matches(13, 42));
    assert!(!pinned.matches(12, 0));
}

#[test]
fn shortcuts_require_explicit_safe_modifiers_and_single_letter() {
    assert_eq!(parse_shortcut("Ctrl+Shift+O").unwrap().key, b'O' as u32);
    assert_eq!(
        parse_shortcut("ctrl+ALT+p").unwrap().modifiers,
        MOD_CONTROL | windows_sys::Win32::UI::Input::KeyboardAndMouse::MOD_ALT | MOD_NOREPEAT
    );
    for invalid in [
        "O",
        "Alt+O",
        "Ctrl+O",
        "Ctrl+Shift+1",
        "Ctrl+Ctrl+O",
        "Ctrl+Win+O",
        "",
    ] {
        assert!(parse_shortcut(invalid).is_err(), "accepted {invalid}");
    }
}

#[test]
fn dual_capture_shortcuts_reject_conflicting_key_bindings() {
    let visual = parse_shortcut("Ctrl+Shift+O").unwrap();
    let text = parse_shortcut("Ctrl+Shift+T").unwrap();
    let preview = parse_shortcut("Ctrl+Shift+P").unwrap();
    let insert = parse_shortcut("Ctrl+Shift+I").unwrap();
    let mut text_slot = Some(text);
    let err = update_hotkey_slot(
        0x4f55,
        &mut text_slot,
        &[Some(visual), Some(preview), Some(insert)],
        visual,
    )
    .unwrap_err();
    assert!(err.contains("different keys"));
    assert_eq!(text_slot, Some(text));
    assert!(
        update_hotkey_slot(
            0x4f55,
            &mut text_slot,
            &[Some(visual), Some(preview), Some(insert)],
            text,
        )
        .is_ok()
    );
    let mut insert_slot = Some(insert);
    assert!(
        update_hotkey_slot(
            0x4f57,
            &mut insert_slot,
            &[Some(visual), Some(text), Some(preview)],
            preview,
        )
        .is_err()
    );
    assert_eq!(insert_slot, Some(insert));
}

#[test]
fn text_insertion_strips_fences_normalizes_tabs_and_attaches_newlines() {
    let raw = "```ts\r\nconst x = 1;\r\n  return x;\r\n```\r\nDone";
    assert_eq!(
        prepare_text_for_insertion(raw),
        "const x = 1;\r\n  return x;\r\nDone"
    );

    let fenced_only = "```cpp\nint main() {\n\t   \n\treturn 0;\n}\n```\n";
    assert_eq!(
        prepare_text_for_insertion(fenced_only),
        "int main() {\n\n    return 0;\n}"
    );

    let chunks = build_input_chunks("ABCDEFGH\nKL", 4).unwrap();
    let lengths: Vec<usize> = chunks.iter().map(|chunk| chunk.inputs.len()).collect();
    assert_eq!(lengths, vec![8, 10, 2, 6, 4]);

    let emoji_chunks = build_input_chunks("AAA🙂B", 4).unwrap();
    let emoji_lengths: Vec<usize> = emoji_chunks
        .iter()
        .map(|chunk| chunk.inputs.len())
        .collect();
    assert_eq!(emoji_lengths, vec![10, 2]);
}

fn replay_inputs(inputs: &[INPUT], auto_indent: bool, smart_home: bool) -> String {
    let mut lines = vec![String::new()];
    let mut row = 0usize;
    let mut col = 0usize;
    let mut sel_start: Option<usize> = None;
    let mut shift_down = false;
    let mut pending_surrogate: Option<u16> = None;

    for event in inputs {
        let ki = unsafe { event.Anonymous.ki };
        let key_up = (ki.dwFlags & KEYEVENTF_KEYUP) != 0;
        if (ki.dwFlags & KEYEVENTF_UNICODE) != 0 {
            if key_up {
                continue;
            }
            if let Some(start) = sel_start.take() {
                let (lo, hi) = if start <= col {
                    (start, col)
                } else {
                    (col, start)
                };
                lines[row].replace_range(lo..hi, "");
                col = lo;
            }
            let unit = ki.wScan;
            let ch = if (0xD800..=0xDBFF).contains(&unit) {
                pending_surrogate = Some(unit);
                continue;
            } else if let Some(high) = pending_surrogate.take() {
                char::decode_utf16([high, unit]).next().unwrap().unwrap()
            } else {
                char::from_u32(u32::from(unit)).unwrap()
            };
            lines[row].insert(col, ch);
            col += ch.len_utf8();
            continue;
        }
        match ki.wVk {
            VK_LSHIFT => shift_down = !key_up,
            VK_RETURN if !key_up => {
                sel_start = None;
                let tail = lines[row].split_off(col);
                let prev = &lines[row];
                let indent = if auto_indent {
                    let base: String = prev
                        .chars()
                        .take_while(|c| *c == ' ' || *c == '\t')
                        .collect();
                    if prev.trim_end().ends_with('{') {
                        format!("{base}    ")
                    } else {
                        base
                    }
                } else {
                    String::new()
                };
                row += 1;
                col = indent.len();
                lines.insert(row, format!("{indent}{tail}"));
            }
            VK_HOME if !key_up => {
                assert_ne!(ki.dwFlags & KEYEVENTF_EXTENDEDKEY, 0);
                let target = if smart_home {
                    let first_non_ws = lines[row]
                        .char_indices()
                        .find(|(_, c)| *c != ' ' && *c != '\t')
                        .map(|(idx, _)| idx);
                    match first_non_ws {
                        None => 0,
                        Some(idx) if col == idx => 0,
                        Some(idx) => idx,
                    }
                } else {
                    0
                };
                if shift_down {
                    sel_start.get_or_insert(col);
                } else {
                    sel_start = None;
                }
                col = target;
            }
            VK_BACK if !key_up => {
                if let Some(start) = sel_start.take() {
                    let (lo, hi) = if start <= col {
                        (start, col)
                    } else {
                        (col, start)
                    };
                    lines[row].replace_range(lo..hi, "");
                    col = lo;
                } else if col > 0 {
                    let prev = lines[row][..col].char_indices().last().unwrap().0;
                    lines[row].remove(prev);
                    col = prev;
                } else if row > 0 {
                    let current = lines.remove(row);
                    row -= 1;
                    col = lines[row].len();
                    lines[row].push_str(&current);
                }
            }
            _ => {}
        }
    }
    assert!(!shift_down);
    lines.join("\n")
}

#[test]
fn multiline_code_insertion_preserves_exact_indentation_across_editor_behaviors() {
    let fenced_cpp = "```cpp\n#include <iostream>\n\nstatic std::string trim(const std::string& s) {\n    const std::string ws = \" \\t\\r\\n\";\n    if (s.empty()) return \"\";\n    return s;\n}\n\nint main() {\n    for (int i = 0; i < 3; ++i) {\n        if (i == 1) {\n            continue;\n        }\n    }\n    return 0;\n}\n```";
    let expected = "#include <iostream>\n\nstatic std::string trim(const std::string& s) {\n    const std::string ws = \" \\t\\r\\n\";\n    if (s.empty()) return \"\";\n    return s;\n}\n\nint main() {\n    for (int i = 0; i < 3; ++i) {\n        if (i == 1) {\n            continue;\n        }\n    }\n    return 0;\n}";
    let prepared = prepare_text_for_insertion(fenced_cpp);
    assert_eq!(prepared, expected);
    let flat_inputs: Vec<INPUT> = build_input_chunks(&prepared, 8)
        .unwrap()
        .into_iter()
        .flat_map(|chunk| chunk.inputs)
        .collect();
    assert_eq!(replay_inputs(&flat_inputs, true, true), expected);
    assert_eq!(replay_inputs(&flat_inputs, true, false), expected);
    assert_eq!(replay_inputs(&flat_inputs, false, false), expected);
}

#[test]
fn mouse_trigger_mode_parses_only_supported_values_and_preserves_hotkey_state_on_error() {
    assert_eq!(
        MouseTriggerMode::parse("off").unwrap(),
        MouseTriggerMode::Off
    );
    assert_eq!(
        MouseTriggerMode::parse("tripleLeft").unwrap(),
        MouseTriggerMode::TripleLeft
    );
    assert_eq!(
        MouseTriggerMode::parse("middleClick").unwrap(),
        MouseTriggerMode::MiddleClick
    );
    assert_eq!(
        MouseTriggerMode::parse("sideButton").unwrap(),
        MouseTriggerMode::SideButton
    );
    assert!(MouseTriggerMode::parse("doubleClick").is_err());
    assert!(MouseTriggerMode::parse("").is_err());

    let (changes, _messages) = mpsc::channel();
    let gate = Arc::new(AtomicBool::new(true));
    let hotkeys = CaptureHotkeys {
        changes,
        thread_id: 0,
        armed: Arc::clone(&gate),
    };
    assert!(hotkeys.configure_mouse_trigger("middleClick").is_err());
    assert!(gate.load(Ordering::SeqCst));
}

#[test]
fn automation_suspension_blocks_capture_insert_and_clipboard() {
    set_automation_suspended(true);
    let insert_err =
        insert_text_at_caret_with_format("test", insert::InsertFormat::Plain).unwrap_err();
    assert!(insert_err.contains("restricted mode"));
    let selection_err = selection::capture_selected_text().unwrap_err();
    assert!(selection_err.contains("restricted mode"));
    let clipboard_err = quick_preview_hotkeys::copy_text_to_clipboard("test").unwrap_err();
    assert!(clipboard_err.contains("restricted mode"));
    let region_err = region::capture_region().err().expect("region blocked");
    assert!(region_err.contains("restricted mode"));
    set_automation_suspended(false);
    assert!(!automation_suspended());
}

#[test]
fn quick_preview_restricted_mode_hides_and_blocks_updates() {
    let preview = QuickPreviewOverlay::start_with_handler(Arc::new(|_| {}));
    preview.set_restricted(true).unwrap();
    assert!(!preview.is_visible());
    preview.update_snapshot(Some(QuickPreviewSnapshot {
        run_id: 1,
        tone: QuickPreviewTone::Completed,
        status_label: "Answer ready".into(),
        body: "Restricted test".into(),
        has_answer: true,
        turns: Vec::new(),
    }));
    preview.toggle();
    std::thread::sleep(Duration::from_millis(40));
    assert!(!preview.is_visible());
    preview.set_restricted(false).unwrap();
    assert!(!preview.is_visible());
}

#[test]
fn blank_black_frame_detection_rejects_empty_and_all_black_and_accepts_dark_nonzero() {
    assert!(super::image::is_blank_black_frame(&[]));
    assert!(super::image::is_blank_black_frame(&[
        0, 0, 0, 255, 0, 0, 0, 255
    ]));
    assert!(super::image::is_blank_black_frame(&[0, 0, 0, 0]));
    assert!(!super::image::is_blank_black_frame(&[
        0, 0, 0, 255, 1, 0, 0, 255
    ]));
    assert!(!super::image::is_blank_black_frame(&[
        0, 0, 0, 255, 0, 1, 0, 255
    ]));
    assert!(!super::image::is_blank_black_frame(&[
        0, 0, 0, 255, 0, 0, 1, 255
    ]));

    let blank = super::scroll::RgbaFrame {
        width: 2,
        height: 2,
        pixels: vec![0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255],
    };
    let err = super::image::write_png_capture(&blank)
        .err()
        .expect("blank frame must be rejected");
    assert!(err.contains("blank or protected"));
}
