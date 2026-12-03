use super::control_host::ControlHandler;
use std::{
    mem::size_of,
    ptr::{null, null_mut},
    sync::Arc,
};
use windows_sys::Win32::{
    Foundation::{HWND, POINT},
    UI::{
        Shell::{
            NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
            Shell_NotifyIconW,
        },
        WindowsAndMessaging::{
            AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, IDI_SHIELD, IDYES, LoadIconW,
            MB_DEFBUTTON2, MB_ICONQUESTION, MB_YESNO, MF_GRAYED, MF_SEPARATOR, MF_STRING,
            MessageBoxW, SetForegroundWindow, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_NONOTIFY,
            TPM_RETURNCMD, TrackPopupMenu, WM_APP,
        },
    },
};

pub(super) const WM_TRAY_CALLBACK: u32 = WM_APP + 71;
pub(super) const WM_TRAY_SYNC: u32 = WM_APP + 72;
const TRAY_ICON_ID: u32 = 0x4F54;
const MENU_RESTORE_ID: usize = 1001;
const MENU_QUIT_ID: usize = 1002;
const MENU_SHOW_UI_ID: usize = 1003;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayMode {
    Hidden,
    Restricted { failed: bool },
    UiHidden,
}

impl TrayMode {
    pub(super) fn encode(self) -> (usize, isize) {
        match self {
            Self::Hidden => (0, 0),
            Self::Restricted { failed } => (1, isize::from(failed)),
            Self::UiHidden => (2, 0),
        }
    }

    pub(super) fn decode(wparam: usize, lparam: isize) -> Self {
        match wparam {
            1 => Self::Restricted {
                failed: lparam != 0,
            },
            2 => Self::UiHidden,
            _ => Self::Hidden,
        }
    }
}

pub(super) fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

fn make_notify_data(hwnd: HWND, tip: &str) -> NOTIFYICONDATAW {
    let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = hwnd;
    data.uID = TRAY_ICON_ID;
    data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    data.uCallbackMessage = WM_TRAY_CALLBACK;
    data.hIcon = unsafe { LoadIconW(null_mut(), IDI_SHIELD) };
    for (dst, src) in data.szTip.iter_mut().zip(tip.encode_utf16().take(127)) {
        *dst = src;
    }
    data
}

pub(super) fn sync_tray_icon(
    hwnd: HWND,
    tray_visible: &mut bool,
    tray_mode: &mut TrayMode,
    mode: TrayMode,
) {
    let tip = match mode {
        TrayMode::Restricted { failed: true } => "Otto — Restricted Mode (Recovery Needed)",
        TrayMode::Restricted { failed: false } => "Otto — Restricted Mode",
        TrayMode::UiHidden => "Otto — Window Hidden (Click to Show)",
        TrayMode::Hidden => "Otto",
    };
    if mode != TrayMode::Hidden {
        let data = make_notify_data(hwnd, tip);
        let action = if *tray_visible { NIM_MODIFY } else { NIM_ADD };
        if unsafe { Shell_NotifyIconW(action, &data) } != 0 {
            *tray_visible = true;
            *tray_mode = mode;
        }
    } else if *tray_visible {
        let data = make_notify_data(hwnd, tip);
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &data);
        }
        *tray_visible = false;
        *tray_mode = TrayMode::Hidden;
    }
}

pub(super) fn show_tray_menu(hwnd: HWND, handler: Arc<dyn ControlHandler>, mode: TrayMode) {
    let (status_text, action_text, action_id) = match mode {
        TrayMode::Restricted { failed: true } => (
            "Otto — Restricted (Recovery Needed)",
            "Restore Normal Mode…",
            MENU_RESTORE_ID,
        ),
        TrayMode::Restricted { failed: false } => (
            "Otto — Restricted Mode",
            "Restore Normal Mode…",
            MENU_RESTORE_ID,
        ),
        TrayMode::UiHidden => ("Otto — Window Hidden", "Show Otto Window", MENU_SHOW_UI_ID),
        TrayMode::Hidden => return,
    };
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        return;
    }
    let status = wide(status_text);
    let action = wide(action_text);
    let quit = wide("Quit Otto");
    unsafe {
        AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, status.as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, action_id, action.as_ptr());
        AppendMenuW(menu, MF_STRING, MENU_QUIT_ID, quit.as_ptr());
    }
    let mut pt: POINT = unsafe { std::mem::zeroed() };
    unsafe {
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
    }
    let cmd = unsafe {
        TrackPopupMenu(
            menu,
            TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RETURNCMD | TPM_NONOTIFY,
            pt.x,
            pt.y,
            0,
            hwnd,
            null(),
        )
    } as usize;
    unsafe {
        DestroyMenu(menu);
    }
    if cmd == MENU_RESTORE_ID {
        let prompt = wide(
            "Leave restricted mode and restore Otto assistant hotkeys, window, and AI providers?",
        );
        let title = wide("Restore Otto Normal Mode");
        let answer = unsafe {
            MessageBoxW(
                null_mut(),
                prompt.as_ptr(),
                title.as_ptr(),
                MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
            )
        };
        if answer == IDYES {
            handler.on_tray_restore_confirmed();
        }
    } else if cmd == MENU_SHOW_UI_ID {
        handler.on_tray_show_ui();
    } else if cmd == MENU_QUIT_ID {
        handler.on_tray_quit();
    }
}
