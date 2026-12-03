use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::time::Duration;
use tauri::Emitter;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::{
    Input::KeyboardAndMouse::{
        MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, RegisterHotKey, UnregisterHotKey,
    },
    WindowsAndMessaging::{
        GetMessageW, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, WM_APP, WM_HOTKEY, WM_QUIT,
    },
};

const EXPAND_ID: i32 = 0x4f55;
const HIDE_ID: i32 = 0x4f56;
const COMMAND: u32 = WM_APP + 51;
const DEFAULT_EXPAND_SHORTCUT: &str = "Ctrl+Alt+O";
const DEFAULT_HIDE_SHORTCUT: &str = "Ctrl+Alt+H";

#[derive(Clone, Copy, PartialEq, Eq)]
enum HotkeySlot {
    Expand,
    Hide,
}

impl HotkeySlot {
    const fn id(self) -> i32 {
        match self {
            Self::Expand => EXPAND_ID,
            Self::Hide => HIDE_ID,
        }
    }
}

enum ShortcutCommand {
    Configure(
        HotkeySlot,
        String,
        mpsc::SyncSender<(Result<(), String>, String)>,
    ),
    Suspend(mpsc::SyncSender<Result<(), String>>),
    Resume(mpsc::SyncSender<(Result<(), String>, String, String)>),
}

pub struct ShellShortcut {
    changes: mpsc::Sender<ShortcutCommand>,
    thread: u32,
    current_expand: Mutex<String>,
    current_hide: Mutex<String>,
    active: Arc<AtomicBool>,
}

fn parse(value: &str) -> Result<(u32, u32), String> {
    let mut modifiers = MOD_NOREPEAT;
    let mut key = None;
    for part in value.split('+').map(str::trim) {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" => modifiers |= MOD_CONTROL,
            "alt" => modifiers |= MOD_ALT,
            "shift" => modifiers |= MOD_SHIFT,
            "win" => modifiers |= MOD_WIN,
            _ if part.len() == 1 && part.as_bytes()[0].is_ascii_alphanumeric() && key.is_none() => {
                key = Some(u32::from(part.as_bytes()[0].to_ascii_uppercase()));
            }
            _ => {
                return Err(
                    "Use modifiers and one letter or digit, for example Ctrl+Alt+O.".into(),
                );
            }
        }
    }
    if modifiers == MOD_NOREPEAT {
        return Err("Include Ctrl, Alt, Shift or Win.".into());
    }
    Ok((modifiers, key.ok_or("Choose a letter or digit.")?))
}

fn same_binding(left: &str, right: &str) -> bool {
    !left.is_empty() && !right.is_empty() && parse(left).ok() == parse(right).ok()
}

fn register(id: i32, value: &str) -> bool {
    parse(value).is_ok_and(|(modifiers, key)| unsafe {
        RegisterHotKey(std::ptr::null_mut(), id, modifiers, key) != 0
    })
}

fn unregister(id: i32) {
    unsafe {
        UnregisterHotKey(std::ptr::null_mut(), id);
    }
}

impl ShellShortcut {
    fn configure_slot(&self, slot: HotkeySlot, value: String) -> Result<(), String> {
        parse(&value)?;
        let target = match slot {
            HotkeySlot::Expand => &self.current_expand,
            HotkeySlot::Hide => &self.current_hide,
        };
        let mut current = target
            .lock()
            .map_err(|_| "Shortcut configuration is unavailable.")?;
        let (reply, result) = mpsc::sync_channel(1);
        self.changes
            .send(ShortcutCommand::Configure(slot, value, reply))
            .map_err(|_| "Shortcut service is unavailable.")?;
        if unsafe { PostThreadMessageW(self.thread, COMMAND, 0, 0) } == 0 {
            return Err("Shortcut service is unavailable.".into());
        }
        let (outcome, observed) = result
            .recv_timeout(Duration::from_secs(3))
            .map_err(|_| "Shortcut configuration timed out.")?;
        *current = observed;
        outcome
    }

    pub fn configure(&self, value: String) -> Result<(), String> {
        self.configure_slot(HotkeySlot::Expand, value)
    }

    pub fn configure_hide(&self, value: String) -> Result<(), String> {
        self.configure_slot(HotkeySlot::Hide, value)
    }

    pub fn suspend(&self) -> Result<(), String> {
        let (reply, result) = mpsc::sync_channel(1);
        self.changes
            .send(ShortcutCommand::Suspend(reply))
            .map_err(|_| "Shortcut service is unavailable.")?;
        if unsafe { PostThreadMessageW(self.thread, COMMAND, 0, 0) } == 0 {
            return Err("Shortcut service is unavailable.".into());
        }
        result
            .recv_timeout(Duration::from_secs(3))
            .map_err(|_| "Suspending shell shortcut timed out.".to_string())?
    }

    pub fn resume(&self) -> Result<(), String> {
        let mut expand = self
            .current_expand
            .lock()
            .map_err(|_| "Shortcut configuration is unavailable.")?;
        let mut hide = self
            .current_hide
            .lock()
            .map_err(|_| "Shortcut configuration is unavailable.")?;
        let (reply, result) = mpsc::sync_channel(1);
        self.changes
            .send(ShortcutCommand::Resume(reply))
            .map_err(|_| "Shortcut service is unavailable.")?;
        if unsafe { PostThreadMessageW(self.thread, COMMAND, 0, 0) } == 0 {
            return Err("Shortcut service is unavailable.".into());
        }
        let (outcome, observed_expand, observed_hide) = result
            .recv_timeout(Duration::from_secs(3))
            .map_err(|_| "Restoring shell shortcut timed out.")?;
        *expand = observed_expand;
        *hide = observed_hide;
        outcome
    }

    pub fn is_active(&self) -> bool {
        self.active.load(Ordering::SeqCst)
    }

    pub fn current(&self) -> String {
        self.current_expand
            .lock()
            .map(|value| value.clone())
            .unwrap_or_default()
    }

    pub fn current_hide(&self) -> String {
        self.current_hide
            .lock()
            .map(|value| value.clone())
            .unwrap_or_default()
    }
}

impl Drop for ShellShortcut {
    fn drop(&mut self) {
        unsafe {
            PostThreadMessageW(self.thread, WM_QUIT, 0, 0);
        }
    }
}

pub fn start(app: tauri::AppHandle, initially_suspended: bool) -> Result<ShellShortcut, String> {
    let (changes, receiver) = mpsc::channel::<ShortcutCommand>();
    let (ready, result) = mpsc::sync_channel(1);
    let active = Arc::new(AtomicBool::new(false));
    let thread_active = Arc::clone(&active);
    std::thread::spawn(move || {
        let mut message: MSG = unsafe { std::mem::zeroed() };
        unsafe {
            PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
        }
        let mut suspended = initially_suspended;
        let mut saved_expand = DEFAULT_EXPAND_SHORTCUT.to_string();
        let mut saved_hide = DEFAULT_HIDE_SHORTCUT.to_string();
        let mut current_expand = if !suspended && register(EXPAND_ID, &saved_expand) {
            saved_expand.clone()
        } else {
            String::new()
        };
        let mut current_hide = if !suspended && register(HIDE_ID, &saved_hide) {
            saved_hide.clone()
        } else {
            String::new()
        };
        thread_active.store(
            !suspended && (!current_expand.is_empty() || !current_hide.is_empty()),
            Ordering::SeqCst,
        );
        let _ = ready.send((
            unsafe { GetCurrentThreadId() },
            current_expand.clone(),
            current_hide.clone(),
        ));
        while unsafe { GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) } > 0 {
            if message.message == WM_HOTKEY && !suspended && thread_active.load(Ordering::SeqCst) {
                if message.wParam == EXPAND_ID as usize {
                    let _ = app.emit("otto-toggle-expanded", ());
                } else if message.wParam == HIDE_ID as usize {
                    let toggle_app = app.clone();
                    let _ = app.run_on_main_thread(move || {
                        let _ = crate::ipc::overlay::toggle_ui_hidden(&toggle_app);
                    });
                }
            }
            if message.message == COMMAND {
                while let Ok(command) = receiver.try_recv() {
                    match command {
                        ShortcutCommand::Configure(slot, value, reply) => {
                            let (current, saved, other) = match slot {
                                HotkeySlot::Expand => {
                                    (&mut current_expand, &mut saved_expand, &current_hide)
                                }
                                HotkeySlot::Hide => {
                                    (&mut current_hide, &mut saved_hide, &current_expand)
                                }
                            };
                            if suspended {
                                let _ = reply.send((
                                    Err("Shortcuts cannot be changed during restricted mode."
                                        .into()),
                                    current.clone(),
                                ));
                                continue;
                            }
                            if same_binding(&value, other) {
                                let _ = reply.send((
                                    Err("Shortcut already used by another Otto action.".into()),
                                    current.clone(),
                                ));
                                continue;
                            }
                            let outcome = if same_binding(current, &value)
                                || register_replacement(slot.id(), current, value)
                            {
                                if !current.is_empty() {
                                    *saved = current.clone();
                                }
                                Ok(())
                            } else {
                                Err("Shortcut unavailable. Choose another combination.".into())
                            };
                            let observed = current.clone();
                            thread_active.store(
                                !current_expand.is_empty() || !current_hide.is_empty(),
                                Ordering::SeqCst,
                            );
                            let _ = reply.send((outcome, observed));
                        }
                        ShortcutCommand::Suspend(reply) => {
                            if !current_expand.is_empty() {
                                saved_expand = current_expand.clone();
                                unregister(EXPAND_ID);
                                current_expand.clear();
                            }
                            if !current_hide.is_empty() {
                                saved_hide = current_hide.clone();
                                unregister(HIDE_ID);
                                current_hide.clear();
                            }
                            suspended = true;
                            thread_active.store(false, Ordering::SeqCst);
                            let _ = reply.send(Ok(()));
                        }
                        ShortcutCommand::Resume(reply) => {
                            suspended = false;
                            if current_expand.is_empty()
                                && !saved_expand.is_empty()
                                && register(EXPAND_ID, &saved_expand)
                            {
                                current_expand = saved_expand.clone();
                            }
                            if current_hide.is_empty()
                                && !saved_hide.is_empty()
                                && !same_binding(&saved_hide, &current_expand)
                                && register(HIDE_ID, &saved_hide)
                            {
                                current_hide = saved_hide.clone();
                            }
                            thread_active.store(
                                !current_expand.is_empty() || !current_hide.is_empty(),
                                Ordering::SeqCst,
                            );
                            let _ =
                                reply.send((Ok(()), current_expand.clone(), current_hide.clone()));
                        }
                    }
                }
            }
        }
        if !current_expand.is_empty() {
            unregister(EXPAND_ID);
        }
        if !current_hide.is_empty() {
            unregister(HIDE_ID);
        }
        thread_active.store(false, Ordering::SeqCst);
    });
    let (thread, current_expand, current_hide) = result
        .recv_timeout(Duration::from_secs(3))
        .map_err(|_| "Shell shortcut did not start.")?;
    Ok(ShellShortcut {
        changes,
        thread,
        current_expand: Mutex::new(current_expand),
        current_hide: Mutex::new(current_hide),
        active,
    })
}

fn register_replacement(id: i32, current: &mut String, value: String) -> bool {
    unregister(id);
    if register(id, &value) {
        *current = value;
        return true;
    }
    if !current.is_empty() && !register(id, current) {
        current.clear();
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_shortcuts_require_modified_single_keys() {
        assert_eq!(
            parse("Ctrl+Alt+O"),
            Ok((MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, u32::from(b'O')))
        );
        assert_eq!(
            parse("Ctrl+Alt+H"),
            Ok((MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, u32::from(b'H')))
        );
        for value in ["O", "Ctrl+", "Ctrl+O+P", "Ctrl+F12"] {
            assert!(parse(value).is_err());
        }
    }

    #[test]
    fn shell_shortcut_conflict_detection_normalizes_modifier_order() {
        assert!(same_binding("Ctrl+Alt+H", "alt+ctrl+h"));
        assert!(!same_binding("Ctrl+Alt+O", "Ctrl+Alt+H"));
        assert!(!same_binding("", "Ctrl+Alt+H"));
    }
}
