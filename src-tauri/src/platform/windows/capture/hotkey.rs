use super::{
    hotkey_config::{
        CaptureIntent, CaptureSource, HotkeySlotKind, HotkeySlotSet, Shortcut, capture_intent,
        parse_shortcut,
    },
    image::{capture_foreground, capture_full_screen, capture_scrolling, cleanup_startup_captures},
    mouse_trigger::{
        self, MouseHookGuard, MouseTriggerMode, PendingHandoffGuard, WM_MOUSE_TRIGGER_FIRE,
    },
    region::{capture_region, capture_region_from_mouse_trigger},
    selection::capture_selected_text,
    target::{LAST_EXTERNAL_WINDOW, WindowTarget, on_foreground, select_capture_target},
};
use crate::ipc::{agent_capture, quick_preview};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, Sender, SyncSender},
};
use std::time::Duration;
use windows_sys::Win32::{
    System::Threading::GetCurrentThreadId,
    UI::{
        Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
        WindowsAndMessaging::{
            EVENT_SYSTEM_FOREGROUND, GetForegroundWindow, GetMessageW, MSG, PM_NOREMOVE,
            PeekMessageW, PostThreadMessageW, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
            WM_APP, WM_HOTKEY, WM_QUIT,
        },
    },
};

const HOTKEY_ID: i32 = 0x4f54;
const TEXT_HOTKEY_ID: i32 = 0x4f55;
const PREVIEW_HOTKEY_ID: i32 = 0x4f56;
const INSERT_HOTKEY_ID: i32 = 0x4f57;
const FOLLOWUP_HOTKEY_ID: i32 = 0x4f62;
const ALL_HOTKEY_IDS: [i32; 5] = [
    HOTKEY_ID,
    TEXT_HOTKEY_ID,
    PREVIEW_HOTKEY_ID,
    INSERT_HOTKEY_ID,
    FOLLOWUP_HOTKEY_ID,
];
const WM_HOTKEY_CONFIG: u32 = WM_APP + 19;

static HOTKEYS_ACTIVE: AtomicBool = AtomicBool::new(false);
static FOREGROUND_HOOK_ACTIVE: AtomicBool = AtomicBool::new(false);
static MOUSE_HOOK_ACTIVE: AtomicBool = AtomicBool::new(false);

type HotkeyReply = SyncSender<Result<(), String>>;

pub(super) enum HotkeyChange {
    Slot(HotkeySlotKind, Shortcut, HotkeyReply),
    Source(CaptureSource, HotkeyReply),
    MouseTrigger(MouseTriggerMode, HotkeyReply),
    Trigger(HotkeyReply),
    TriggerSource(CaptureSource, HotkeyReply),
    Suspend(HotkeyReply),
    Resume(HotkeyReply),
}

pub struct CaptureHotkeys {
    pub(super) changes: Sender<HotkeyChange>,
    pub(super) thread_id: u32,
    pub(super) armed: Arc<AtomicBool>,
}

impl CaptureHotkeys {
    pub fn trigger(&self) -> Result<(), String> {
        self.request(HotkeyChange::Trigger)
    }

    pub fn trigger_source(&self, value: &str) -> Result<(), String> {
        let requested = CaptureSource::parse(value)?;
        self.request(|reply| HotkeyChange::TriggerSource(requested, reply))
    }

    fn configure_slot(&self, kind: HotkeySlotKind, value: &str) -> Result<(), String> {
        let requested = parse_shortcut(value)?;
        self.request(|reply| HotkeyChange::Slot(kind, requested, reply))
    }

    pub fn configure(&self, value: &str) -> Result<(), String> {
        self.configure_slot(HotkeySlotKind::Capture, value)
    }

    pub fn configure_text_shortcut(&self, value: &str) -> Result<(), String> {
        self.configure_slot(HotkeySlotKind::Text, value)
    }

    pub fn configure_preview_shortcut(&self, value: &str) -> Result<(), String> {
        self.configure_slot(HotkeySlotKind::Preview, value)
    }

    pub fn configure_insert_shortcut(&self, value: &str) -> Result<(), String> {
        self.configure_slot(HotkeySlotKind::Insert, value)
    }

    pub fn configure_followup_shortcut(&self, value: &str) -> Result<(), String> {
        self.configure_slot(HotkeySlotKind::FollowUp, value)
    }

    pub fn configure_source(&self, value: &str) -> Result<(), String> {
        let requested = CaptureSource::parse(value)?;
        self.request(|reply| HotkeyChange::Source(requested, reply))
    }

    pub fn configure_mouse_trigger(&self, value: &str) -> Result<(), String> {
        let requested = MouseTriggerMode::parse(value)?;
        self.request(|reply| HotkeyChange::MouseTrigger(requested, reply))
    }

    pub fn suspend(&self) -> Result<(), String> {
        self.armed.store(false, Ordering::SeqCst);
        self.request(HotkeyChange::Suspend)
    }

    pub fn resume(&self) -> Result<(), String> {
        self.request(HotkeyChange::Resume)
    }

    pub fn hotkeys_active(&self) -> bool {
        HOTKEYS_ACTIVE.load(Ordering::SeqCst)
    }

    pub fn foreground_hook_active(&self) -> bool {
        FOREGROUND_HOOK_ACTIVE.load(Ordering::SeqCst)
    }

    pub fn mouse_hook_active(&self) -> bool {
        MOUSE_HOOK_ACTIVE.load(Ordering::SeqCst)
    }

    fn request(&self, build: impl FnOnce(HotkeyReply) -> HotkeyChange) -> Result<(), String> {
        let (reply, result) = mpsc::sync_channel(1);
        if self.thread_id == 0 {
            return Err("The capture shortcut service did not start.".into());
        }
        self.changes
            .send(build(reply))
            .map_err(|_| "The capture shortcut service is unavailable.".to_string())?;
        if unsafe { PostThreadMessageW(self.thread_id, WM_HOTKEY_CONFIG, 0, 0) } == 0 {
            return Err("The capture shortcut service cannot receive updates.".into());
        }
        result
            .recv_timeout(Duration::from_secs(3))
            .map_err(|_| "Capture shortcut configuration timed out.".to_string())?
    }
}

impl Drop for CaptureHotkeys {
    fn drop(&mut self) {
        if self.thread_id != 0 {
            unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0) };
        }
    }
}

fn dispatch_capture(
    app: &tauri::AppHandle,
    source: CaptureSource,
    hook_available: bool,
) -> Result<(), String> {
    let intent = capture_intent(source, hook_available, select_capture_target)?;
    match intent {
        CaptureIntent::SelectedText => agent_capture::dispatch_text(app, capture_selected_text),
        CaptureIntent::Region => agent_capture::dispatch_region_image(app, capture_region),
        CaptureIntent::Window(window) => {
            agent_capture::dispatch_image(app, move || capture_foreground(window))
        }
        CaptureIntent::ScrollingWindow(window) => {
            agent_capture::dispatch_scrolling_image(app, move || capture_scrolling(window))
        }
        CaptureIntent::FullScreen => {
            agent_capture::dispatch_fullscreen_image(app, capture_full_screen)
        }
    }
}

fn update_mouse_trigger(
    current_mode: &mut MouseTriggerMode,
    hook_slot: &mut Option<MouseHookGuard>,
    requested: MouseTriggerMode,
) -> Result<(), String> {
    if requested == MouseTriggerMode::Off {
        mouse_trigger::set_mode(MouseTriggerMode::Off);
        *hook_slot = None;
        *current_mode = MouseTriggerMode::Off;
        return Ok(());
    }
    let previous_mode = *current_mode;
    mouse_trigger::set_mode(requested);
    if hook_slot.is_none() {
        match MouseHookGuard::install() {
            Ok(guard) => {
                *hook_slot = Some(guard);
            }
            Err(error) => {
                mouse_trigger::set_mode(previous_mode);
                return Err(error);
            }
        }
    }
    *current_mode = requested;
    Ok(())
}

fn install_foreground_hook() -> HWINEVENTHOOK {
    let hook = unsafe {
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            std::ptr::null_mut(),
            Some(on_foreground),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        )
    };
    if !hook.is_null() {
        let initial = unsafe { GetForegroundWindow() };
        if let Some(target) = WindowTarget::pin(initial)
            && let Ok(mut last) = LAST_EXTERNAL_WINDOW.lock()
        {
            *last = Some(target);
        }
    }
    hook
}

fn clear_last_external_window() {
    if let Ok(mut last) = LAST_EXTERNAL_WINDOW.lock() {
        *last = None;
    }
}

fn run_hotkeys(
    app: tauri::AppHandle,
    changes: Receiver<HotkeyChange>,
    ready: SyncSender<u32>,
    armed: Arc<AtomicBool>,
    initially_suspended: bool,
) {
    let mut message: MSG = unsafe { std::mem::zeroed() };
    unsafe { PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_NOREMOVE) };
    let thread_id = unsafe { GetCurrentThreadId() };
    mouse_trigger::set_target_thread_id(thread_id);
    let _ = ready.send(thread_id);
    let mut active = HotkeySlotSet::default();
    let mut saved = HotkeySlotSet::default();
    let mut source = CaptureSource::Window;
    let mut mouse_trigger_mode = MouseTriggerMode::Off;
    let mut saved_mouse_mode = MouseTriggerMode::Off;
    let mut mouse_hook: Option<MouseHookGuard> = None;
    let mut suspended = initially_suspended;
    let mut hook: HWINEVENTHOOK = if suspended {
        std::ptr::null_mut()
    } else {
        let installed = install_foreground_hook();
        if installed.is_null() {
            agent_capture::report_error(
                &app,
                "Windows focus tracking is unavailable. Window capture cannot be started.",
            );
        }
        installed
    };
    FOREGROUND_HOOK_ACTIVE.store(!hook.is_null(), Ordering::SeqCst);

    loop {
        if unsafe { GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) } <= 0 {
            break;
        }
        if message.message == WM_HOTKEY_CONFIG {
            while let Ok(change) = changes.try_recv() {
                match change {
                    HotkeyChange::Suspend(reply) => {
                        suspended = true;
                        armed.store(false, Ordering::SeqCst);
                        active.suspend_all(ALL_HOTKEY_IDS, &mut saved);
                        if mouse_trigger_mode != MouseTriggerMode::Off {
                            saved_mouse_mode = mouse_trigger_mode;
                        }
                        let _ = update_mouse_trigger(
                            &mut mouse_trigger_mode,
                            &mut mouse_hook,
                            MouseTriggerMode::Off,
                        );
                        if !hook.is_null() {
                            unsafe { UnhookWinEvent(hook) };
                            hook = std::ptr::null_mut();
                        }
                        clear_last_external_window();
                        HOTKEYS_ACTIVE.store(false, Ordering::SeqCst);
                        FOREGROUND_HOOK_ACTIVE.store(false, Ordering::SeqCst);
                        MOUSE_HOOK_ACTIVE.store(false, Ordering::SeqCst);
                        let _ = reply.send(Ok(()));
                    }
                    HotkeyChange::Resume(reply) => {
                        suspended = false;
                        if hook.is_null() {
                            hook = install_foreground_hook();
                        }
                        active.resume_all(ALL_HOTKEY_IDS, &saved);
                        if saved_mouse_mode != MouseTriggerMode::Off {
                            let _ = update_mouse_trigger(
                                &mut mouse_trigger_mode,
                                &mut mouse_hook,
                                saved_mouse_mode,
                            );
                        }
                        let any = active.any_active();
                        armed.store(any, Ordering::SeqCst);
                        HOTKEYS_ACTIVE.store(any, Ordering::SeqCst);
                        FOREGROUND_HOOK_ACTIVE.store(!hook.is_null(), Ordering::SeqCst);
                        MOUSE_HOOK_ACTIVE.store(mouse_hook.is_some(), Ordering::SeqCst);
                        let _ = reply.send(Ok(()));
                    }
                    HotkeyChange::Trigger(reply) => {
                        let result = if suspended {
                            Err("Screen capture is disabled during restricted mode.".into())
                        } else {
                            dispatch_capture(&app, source, !hook.is_null())
                        };
                        let _ = reply.send(result);
                    }
                    HotkeyChange::TriggerSource(requested, reply) => {
                        let result = if suspended {
                            Err("Screen capture is disabled during restricted mode.".into())
                        } else {
                            dispatch_capture(&app, requested, !hook.is_null())
                        };
                        let _ = reply.send(result);
                    }
                    HotkeyChange::Source(requested, reply) => {
                        source = requested;
                        let _ = reply.send(Ok(()));
                    }
                    HotkeyChange::MouseTrigger(requested, reply) => {
                        if suspended {
                            saved_mouse_mode = requested;
                            let _ = reply.send(Ok(()));
                            continue;
                        }
                        let result = update_mouse_trigger(
                            &mut mouse_trigger_mode,
                            &mut mouse_hook,
                            requested,
                        );
                        if result.is_ok() {
                            saved_mouse_mode = requested;
                        }
                        MOUSE_HOOK_ACTIVE.store(mouse_hook.is_some(), Ordering::SeqCst);
                        let _ = reply.send(result);
                    }
                    HotkeyChange::Slot(kind, requested, reply) => {
                        if suspended {
                            saved.set_saved(kind, Some(requested));
                            let _ = reply.send(Ok(()));
                            continue;
                        }
                        let result = active.update_slot(kind, ALL_HOTKEY_IDS, requested);
                        match &result {
                            Ok(observed) => saved.set_saved(kind, *observed),
                            Err(_)
                                if kind == HotkeySlotKind::Capture && active.capture.is_none() =>
                            {
                                agent_capture::report_error(
                                    &app,
                                    "Capture shortcut is unavailable. Choose another in Agent settings.",
                                );
                            }
                            Err(_) => {}
                        }
                        let any = active.any_active();
                        armed.store(any, Ordering::SeqCst);
                        HOTKEYS_ACTIVE.store(any, Ordering::SeqCst);
                        let _ = reply.send(result.map(|_| ()));
                    }
                }
            }
        }
        if message.message == WM_MOUSE_TRIGGER_FIRE && !suspended {
            let handoff_id = message.wParam as u32;
            let guard = PendingHandoffGuard::new(handoff_id);
            if mouse_trigger_mode != MouseTriggerMode::Off
                && let Err(reason) = agent_capture::dispatch_region_image(&app, move || {
                    capture_region_from_mouse_trigger(guard)
                })
            {
                agent_capture::report_error(&app, &reason);
            }
        }
        if message.message == WM_HOTKEY && !suspended && armed.load(Ordering::SeqCst) {
            if message.wParam == PREVIEW_HOTKEY_ID as usize {
                quick_preview::toggle_quick_preview(&app);
            } else if message.wParam == INSERT_HOTKEY_ID as usize {
                quick_preview::trigger_quick_insert(&app);
            } else if message.wParam == FOLLOWUP_HOTKEY_ID as usize {
                quick_preview::open_quick_followup(&app);
            } else {
                let active_source = if message.wParam == HOTKEY_ID as usize {
                    Some(source)
                } else if message.wParam == TEXT_HOTKEY_ID as usize {
                    Some(CaptureSource::SelectedText)
                } else {
                    None
                };
                if let Some(active_source) = active_source
                    && let Err(reason) = dispatch_capture(&app, active_source, !hook.is_null())
                {
                    agent_capture::report_error(&app, &reason);
                }
            }
        }
    }
    mouse_trigger::set_mode(MouseTriggerMode::Off);
    mouse_trigger::set_target_thread_id(0);
    drop(mouse_hook);
    active.unregister_all(ALL_HOTKEY_IDS);
    if !hook.is_null() {
        unsafe { UnhookWinEvent(hook) };
    }
    HOTKEYS_ACTIVE.store(false, Ordering::SeqCst);
    FOREGROUND_HOOK_ACTIVE.store(false, Ordering::SeqCst);
    MOUSE_HOOK_ACTIVE.store(false, Ordering::SeqCst);
}

pub fn start_hotkey(app: tauri::AppHandle, initially_suspended: bool) -> CaptureHotkeys {
    std::thread::spawn(|| {
        cleanup_startup_captures();
    });
    let (changes, receiver) = mpsc::channel();
    let (ready, thread_id) = mpsc::sync_channel(1);
    let armed = Arc::new(AtomicBool::new(false));
    let hotkey_gate = Arc::clone(&armed);
    std::thread::spawn(move || run_hotkeys(app, receiver, ready, hotkey_gate, initially_suspended));
    CaptureHotkeys {
        changes,
        thread_id: thread_id.recv_timeout(Duration::from_secs(2)).unwrap_or(0),
        armed,
    }
}
