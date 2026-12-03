use super::target::WindowTarget;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, RegisterHotKey, UnregisterHotKey,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Shortcut {
    pub(super) modifiers: u32,
    pub(super) key: u32,
}

pub(super) fn parse_shortcut(value: &str) -> Result<Shortcut, String> {
    let parts: Vec<&str> = value.split('+').map(str::trim).collect();
    if !(3..=4).contains(&parts.len()) {
        return Err("Use Ctrl+Shift+O or Ctrl+Alt+O (one letter key).".into());
    }
    let mut modifiers = MOD_NOREPEAT;
    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    for modifier in &parts[..parts.len() - 1] {
        if modifier.eq_ignore_ascii_case("ctrl") && !ctrl {
            ctrl = true;
            modifiers |= MOD_CONTROL;
        } else if modifier.eq_ignore_ascii_case("alt") && !alt {
            alt = true;
            modifiers |= MOD_ALT;
        } else if modifier.eq_ignore_ascii_case("shift") && !shift {
            shift = true;
            modifiers |= MOD_SHIFT;
        } else {
            return Err("Use unique Ctrl, Alt and Shift modifiers only.".into());
        }
    }
    if !ctrl || !(alt || shift) {
        return Err("A capture shortcut must include Ctrl and Alt or Shift.".into());
    }
    let key = parts[parts.len() - 1];
    if key.len() != 1 || !key.as_bytes()[0].is_ascii_alphabetic() {
        return Err("Choose one letter from A to Z for the capture key.".into());
    }
    Ok(Shortcut {
        modifiers,
        key: key.as_bytes()[0].to_ascii_uppercase() as u32,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CaptureSource {
    SelectedText,
    Region,
    Window,
    ScrollingWindow,
    FullScreen,
}

impl CaptureSource {
    pub(super) fn parse(value: &str) -> Result<Self, String> {
        match value {
            "selectedText" => Ok(Self::SelectedText),
            "region" => Ok(Self::Region),
            "window" => Ok(Self::Window),
            "scrollingWindow" => Ok(Self::ScrollingWindow),
            "fullScreen" => Ok(Self::FullScreen),
            _ => Err("Unknown capture source.".into()),
        }
    }
}

pub(super) enum CaptureIntent {
    SelectedText,
    Region,
    Window(WindowTarget),
    ScrollingWindow(WindowTarget),
    FullScreen,
}

pub(super) fn capture_intent(
    source: CaptureSource,
    hook_available: bool,
    find_window: impl FnOnce() -> Result<WindowTarget, String>,
) -> Result<CaptureIntent, String> {
    match source {
        CaptureSource::SelectedText => Ok(CaptureIntent::SelectedText),
        CaptureSource::Region => Ok(CaptureIntent::Region),
        CaptureSource::Window | CaptureSource::ScrollingWindow if !hook_available => {
            Err("Window focus tracking is unavailable.".to_string())
        }
        CaptureSource::Window => find_window().map(CaptureIntent::Window),
        CaptureSource::ScrollingWindow => find_window().map(CaptureIntent::ScrollingWindow),
        CaptureSource::FullScreen => Ok(CaptureIntent::FullScreen),
    }
}

fn register(hotkey_id: i32, shortcut: Shortcut) -> bool {
    unsafe {
        RegisterHotKey(
            std::ptr::null_mut(),
            hotkey_id,
            shortcut.modifiers,
            shortcut.key,
        ) != 0
    }
}

pub(super) fn update_hotkey_slot(
    hotkey_id: i32,
    slot: &mut Option<Shortcut>,
    others: &[Option<Shortcut>],
    requested: Shortcut,
) -> Result<(), String> {
    if others.contains(&Some(requested)) {
        return Err("Capture and quick-answer shortcuts must use different keys.".into());
    }
    if *slot == Some(requested) {
        return Ok(());
    }
    if slot.is_some() {
        unsafe { UnregisterHotKey(std::ptr::null_mut(), hotkey_id) };
    }
    if register(hotkey_id, requested) {
        *slot = Some(requested);
        return Ok(());
    }
    let restored = slot.filter(|old| register(hotkey_id, *old));
    *slot = restored;
    Err("Shortcut unavailable. The previous shortcut was kept when possible.".into())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HotkeySlotKind {
    Capture,
    Text,
    Preview,
    Insert,
    FollowUp,
}

#[derive(Default)]
pub(super) struct HotkeySlotSet {
    pub(super) capture: Option<Shortcut>,
    pub(super) text: Option<Shortcut>,
    pub(super) preview: Option<Shortcut>,
    pub(super) insert: Option<Shortcut>,
    pub(super) followup: Option<Shortcut>,
}

impl HotkeySlotSet {
    pub(super) fn any_active(&self) -> bool {
        self.capture.is_some()
            || self.text.is_some()
            || self.preview.is_some()
            || self.insert.is_some()
            || self.followup.is_some()
    }

    pub(super) fn set_saved(&mut self, kind: HotkeySlotKind, value: Option<Shortcut>) {
        match kind {
            HotkeySlotKind::Capture => self.capture = value,
            HotkeySlotKind::Text => self.text = value,
            HotkeySlotKind::Preview => self.preview = value,
            HotkeySlotKind::Insert => self.insert = value,
            HotkeySlotKind::FollowUp => self.followup = value,
        }
    }

    pub(super) fn update_slot(
        &mut self,
        kind: HotkeySlotKind,
        ids: [i32; 5],
        requested: Shortcut,
    ) -> Result<Option<Shortcut>, String> {
        let (id, others, target) = match kind {
            HotkeySlotKind::Capture => (
                ids[0],
                [self.text, self.preview, self.insert, self.followup],
                &mut self.capture,
            ),
            HotkeySlotKind::Text => (
                ids[1],
                [self.capture, self.preview, self.insert, self.followup],
                &mut self.text,
            ),
            HotkeySlotKind::Preview => (
                ids[2],
                [self.capture, self.text, self.insert, self.followup],
                &mut self.preview,
            ),
            HotkeySlotKind::Insert => (
                ids[3],
                [self.capture, self.text, self.preview, self.followup],
                &mut self.insert,
            ),
            HotkeySlotKind::FollowUp => (
                ids[4],
                [self.capture, self.text, self.preview, self.insert],
                &mut self.followup,
            ),
        };
        update_hotkey_slot(id, target, &others, requested)?;
        Ok(*target)
    }

    pub(super) fn suspend_all(&mut self, ids: [i32; 5], saved: &mut Self) {
        let active_slots = [
            (&mut self.capture, &mut saved.capture, ids[0]),
            (&mut self.text, &mut saved.text, ids[1]),
            (&mut self.preview, &mut saved.preview, ids[2]),
            (&mut self.insert, &mut saved.insert, ids[3]),
            (&mut self.followup, &mut saved.followup, ids[4]),
        ];
        for (active, backup, id) in active_slots {
            if let Some(shortcut) = active.take() {
                *backup = Some(shortcut);
                unsafe { UnregisterHotKey(std::ptr::null_mut(), id) };
            }
        }
    }

    pub(super) fn resume_all(&mut self, ids: [i32; 5], saved: &Self) {
        let pairs = [
            (&mut self.capture, saved.capture, ids[0]),
            (&mut self.text, saved.text, ids[1]),
            (&mut self.preview, saved.preview, ids[2]),
            (&mut self.insert, saved.insert, ids[3]),
            (&mut self.followup, saved.followup, ids[4]),
        ];
        for (active, backup, id) in pairs {
            if active.is_none()
                && let Some(shortcut) = backup
                && register(id, shortcut)
            {
                *active = Some(shortcut);
            }
        }
    }

    pub(super) fn unregister_all(&mut self, ids: [i32; 5]) {
        for (slot, id) in [
            (&mut self.capture, ids[0]),
            (&mut self.text, ids[1]),
            (&mut self.preview, ids[2]),
            (&mut self.insert, ids[3]),
            (&mut self.followup, ids[4]),
        ] {
            if slot.take().is_some() {
                unsafe { UnregisterHotKey(std::ptr::null_mut(), id) };
            }
        }
    }
}
