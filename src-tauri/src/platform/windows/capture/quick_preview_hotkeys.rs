use std::{ffi::c_void, mem::size_of, ptr::null_mut, time::Duration};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::Input::KeyboardAndMouse::{
        MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, RegisterHotKey, UnregisterHotKey, VK_DOWN, VK_LEFT,
        VK_RIGHT, VK_UP,
    },
};

pub(super) const SCROLL_UP_HOTKEY_ID: i32 = 0x4f58;
pub(super) const SCROLL_DOWN_HOTKEY_ID: i32 = 0x4f59;
pub(super) const TURN_PREV_HOTKEY_ID: i32 = 0x4f5a;
pub(super) const TURN_NEXT_HOTKEY_ID: i32 = 0x4f5b;
pub(super) const ACTION_SIMPLER_HOTKEY_ID: i32 = 0x4f5c;
pub(super) const ACTION_RETRY_HOTKEY_ID: i32 = 0x4f5d;
pub(super) const ACTION_COPY_HOTKEY_ID: i32 = 0x4f5e;
pub(super) const ACTION_NEW_HOTKEY_ID: i32 = 0x4f5f;
pub(super) const ACTION_FOLLOWUP_HOTKEY_ID: i32 = 0x4f60;

const STUDY_ACTION_BINDINGS: [(i32, u32); 5] = [
    (ACTION_SIMPLER_HOTKEY_ID, b'E' as u32),
    (ACTION_RETRY_HOTKEY_ID, b'R' as u32),
    (ACTION_COPY_HOTKEY_ID, b'C' as u32),
    (ACTION_NEW_HOTKEY_ID, b'N' as u32),
    (ACTION_FOLLOWUP_HOTKEY_ID, b'F' as u32),
];

const CF_UNICODETEXT: u32 = 13;
const GMEM_MOVEABLE: u32 = 0x0002;
const CLIPBOARD_OPEN_ATTEMPTS: usize = 5;

#[link(name = "user32")]
unsafe extern "system" {
    fn OpenClipboard(hwnd_new_owner: HWND) -> i32;
    fn CloseClipboard() -> i32;
    fn EmptyClipboard() -> i32;
    fn SetClipboardData(format: u32, mem: *mut c_void) -> *mut c_void;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GlobalAlloc(flags: u32, bytes: usize) -> *mut c_void;
    fn GlobalLock(mem: *mut c_void) -> *mut c_void;
    fn GlobalUnlock(mem: *mut c_void) -> i32;
    fn GlobalFree(mem: *mut c_void) -> *mut c_void;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QuickPreviewAction {
    ExplainSimpler,
    Retry,
    NewTopic,
    FollowUp(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum HotkeyIntent {
    Scroll(i32),
    StepTurn(isize),
    CopyViewed,
    Study(QuickPreviewAction),
    OpenFollowUpInput,
}

pub(super) fn decode_hotkey(id: usize) -> Option<HotkeyIntent> {
    match i32::try_from(id).ok()? {
        SCROLL_UP_HOTKEY_ID => Some(HotkeyIntent::Scroll(-1)),
        SCROLL_DOWN_HOTKEY_ID => Some(HotkeyIntent::Scroll(1)),
        TURN_PREV_HOTKEY_ID => Some(HotkeyIntent::StepTurn(-1)),
        TURN_NEXT_HOTKEY_ID => Some(HotkeyIntent::StepTurn(1)),
        ACTION_SIMPLER_HOTKEY_ID => Some(HotkeyIntent::Study(QuickPreviewAction::ExplainSimpler)),
        ACTION_RETRY_HOTKEY_ID => Some(HotkeyIntent::Study(QuickPreviewAction::Retry)),
        ACTION_COPY_HOTKEY_ID => Some(HotkeyIntent::CopyViewed),
        ACTION_NEW_HOTKEY_ID => Some(HotkeyIntent::Study(QuickPreviewAction::NewTopic)),
        ACTION_FOLLOWUP_HOTKEY_ID => Some(HotkeyIntent::OpenFollowUpInput),
        _ => None,
    }
}

#[derive(Default)]
pub(super) struct PreviewHotkeyState {
    scroll_active: bool,
    turn_nav_active: bool,
    study_actions_active: bool,
    study_slots: [bool; 5],
}

impl PreviewHotkeyState {
    pub(super) fn sync(
        &mut self,
        hwnd: HWND,
        visible: bool,
        scrollable: bool,
        has_multiple_turns: bool,
    ) {
        sync_hotkey_pair(
            hwnd,
            visible && scrollable,
            &mut self.scroll_active,
            SCROLL_UP_HOTKEY_ID,
            u32::from(VK_UP),
            SCROLL_DOWN_HOTKEY_ID,
            u32::from(VK_DOWN),
        );
        sync_hotkey_pair(
            hwnd,
            visible && has_multiple_turns,
            &mut self.turn_nav_active,
            TURN_PREV_HOTKEY_ID,
            u32::from(VK_LEFT),
            TURN_NEXT_HOTKEY_ID,
            u32::from(VK_RIGHT),
        );
        self.sync_study_actions(hwnd, visible);
    }

    pub(super) fn unregister_all(&mut self, hwnd: HWND) {
        self.sync(hwnd, false, false, false);
    }

    fn sync_study_actions(&mut self, hwnd: HWND, should_register: bool) {
        if should_register == self.study_actions_active {
            return;
        }
        if should_register {
            for (index, &(id, vk)) in STUDY_ACTION_BINDINGS.iter().enumerate() {
                if !self.study_slots[index] {
                    let ok = unsafe {
                        RegisterHotKey(hwnd, id, MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, vk) != 0
                    };
                    self.study_slots[index] = ok;
                }
            }
            self.study_actions_active = true;
            return;
        }
        for (index, &(id, _)) in STUDY_ACTION_BINDINGS.iter().enumerate() {
            if self.study_slots[index] {
                unsafe {
                    UnregisterHotKey(hwnd, id);
                }
                self.study_slots[index] = false;
            }
        }
        self.study_actions_active = false;
    }
}

fn sync_hotkey_pair(
    hwnd: HWND,
    should_register: bool,
    active: &mut bool,
    first_id: i32,
    first_vk: u32,
    second_id: i32,
    second_vk: u32,
) {
    if should_register == *active {
        return;
    }
    if should_register {
        let first_ok =
            unsafe { RegisterHotKey(hwnd, first_id, MOD_CONTROL | MOD_SHIFT, first_vk) != 0 };
        let second_ok =
            unsafe { RegisterHotKey(hwnd, second_id, MOD_CONTROL | MOD_SHIFT, second_vk) != 0 };
        if first_ok && second_ok {
            *active = true;
            return;
        }
        if first_ok {
            unsafe { UnregisterHotKey(hwnd, first_id) };
        }
        if second_ok {
            unsafe { UnregisterHotKey(hwnd, second_id) };
        }
        return;
    }
    unsafe {
        UnregisterHotKey(hwnd, first_id);
        UnregisterHotKey(hwnd, second_id);
    }
    *active = false;
}

struct ClipboardGuard;

impl Drop for ClipboardGuard {
    fn drop(&mut self) {
        unsafe {
            CloseClipboard();
        }
    }
}

pub(super) fn copy_text_to_clipboard(text: &str) -> Result<(), String> {
    if super::automation_suspended() {
        return Err("Clipboard writes are disabled during restricted mode.".into());
    }
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    wide.push(0);
    let byte_len = wide
        .len()
        .checked_mul(size_of::<u16>())
        .ok_or_else(|| "Text is too large to copy.".to_string())?;

    let mut opened = false;
    for attempt in 0..CLIPBOARD_OPEN_ATTEMPTS {
        if unsafe { OpenClipboard(null_mut()) } != 0 {
            opened = true;
            break;
        }
        if attempt + 1 < CLIPBOARD_OPEN_ATTEMPTS {
            std::thread::sleep(Duration::from_millis(8));
        }
    }
    if !opened {
        return Err("Clipboard is busy right now.".into());
    }
    let _guard = ClipboardGuard;

    if unsafe { EmptyClipboard() } == 0 {
        return Err("Could not clear the clipboard.".into());
    }
    let handle = unsafe { GlobalAlloc(GMEM_MOVEABLE, byte_len) };
    if handle.is_null() {
        return Err("Could not allocate clipboard memory.".into());
    }
    let ptr = unsafe { GlobalLock(handle) };
    if ptr.is_null() {
        unsafe {
            GlobalFree(handle);
        }
        return Err("Could not lock clipboard memory.".into());
    }
    unsafe {
        std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr.cast::<u16>(), wide.len());
        GlobalUnlock(handle);
    }
    if unsafe { SetClipboardData(CF_UNICODETEXT, handle) }.is_null() {
        unsafe {
            GlobalFree(handle);
        }
        return Err("Could not copy text to the clipboard.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_hotkey_maps_scroll_turn_and_study_bindings() {
        assert_eq!(
            decode_hotkey(SCROLL_UP_HOTKEY_ID as usize),
            Some(HotkeyIntent::Scroll(-1))
        );
        assert_eq!(
            decode_hotkey(SCROLL_DOWN_HOTKEY_ID as usize),
            Some(HotkeyIntent::Scroll(1))
        );
        assert_eq!(
            decode_hotkey(TURN_PREV_HOTKEY_ID as usize),
            Some(HotkeyIntent::StepTurn(-1))
        );
        assert_eq!(
            decode_hotkey(TURN_NEXT_HOTKEY_ID as usize),
            Some(HotkeyIntent::StepTurn(1))
        );
        assert_eq!(
            decode_hotkey(ACTION_SIMPLER_HOTKEY_ID as usize),
            Some(HotkeyIntent::Study(QuickPreviewAction::ExplainSimpler))
        );
        assert_eq!(
            decode_hotkey(ACTION_RETRY_HOTKEY_ID as usize),
            Some(HotkeyIntent::Study(QuickPreviewAction::Retry))
        );
        assert_eq!(
            decode_hotkey(ACTION_COPY_HOTKEY_ID as usize),
            Some(HotkeyIntent::CopyViewed)
        );
        assert_eq!(
            decode_hotkey(ACTION_NEW_HOTKEY_ID as usize),
            Some(HotkeyIntent::Study(QuickPreviewAction::NewTopic))
        );
        assert_eq!(
            decode_hotkey(ACTION_FOLLOWUP_HOTKEY_ID as usize),
            Some(HotkeyIntent::OpenFollowUpInput)
        );
        assert_eq!(decode_hotkey(0x9999), None);
        assert_eq!(decode_hotkey(usize::MAX), None);
    }
}
