use super::{
    quick_input::{InputEffects, QuickInputState},
    quick_input_window::{WM_QUICK_INPUT_BLUR, WM_QUICK_INPUT_CANCEL, WM_QUICK_INPUT_SUBMIT},
    quick_preview_commands::{PreviewCommand, apply_command},
    quick_preview_hotkeys::{
        HotkeyIntent, QuickPreviewAction, copy_text_to_clipboard, decode_hotkey,
    },
    quick_preview_layout::{SCROLL_STEP_DIP, scale_dip},
    quick_preview_measure::{FontSet, LayoutMetrics, compute_layout},
    quick_preview_paint::paint_card,
    quick_preview_state::{QuickPreviewController, QuickPreviewSnapshot},
    quick_preview_window::{
        FOLLOW_CURSOR_TIMER_ID, PreviewThreadState, PreviewWindow, WindowSyncPlan, anchor_rect_for,
        apply_capture_protection, apply_sync_plan, current_cursor, move_window_to, repaint_now,
        sync_follow_timer,
    },
};
use std::{
    cell::RefCell,
    ptr::null_mut,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender, SyncSender},
    },
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::Threading::GetCurrentThreadId,
    UI::WindowsAndMessaging::{
        DefWindowProcW, DispatchMessageW, GetMessageW, HTTRANSPARENT, MA_NOACTIVATEANDEAT, MSG,
        PM_NOREMOVE, PeekMessageW, PostThreadMessageW, TranslateMessage, WM_APP, WM_ERASEBKGND,
        WM_HOTKEY, WM_MOUSEACTIVATE, WM_NCACTIVATE, WM_NCHITTEST, WM_PAINT, WM_QUIT, WM_TIMER,
    },
};

const WM_PREVIEW_COMMAND: u32 = WM_APP + 41;

type ActionHandler = Arc<dyn Fn(QuickPreviewAction) + Send + Sync>;
type ViewedAnswerSlot = Arc<Mutex<Option<String>>>;

pub struct QuickPreviewOverlay {
    sender: Sender<PreviewCommand>,
    thread_id: u32,
    viewed_answer: ViewedAnswerSlot,
    visible: Arc<AtomicBool>,
}

impl QuickPreviewOverlay {
    #[cfg(test)]
    pub fn start() -> Self {
        Self::start_with_handler(Arc::new(|_| {}))
    }

    pub fn start_with_handler(handler: ActionHandler) -> Self {
        let ((sender, receiver), (ready_tx, ready_rx)) = (mpsc::channel(), mpsc::sync_channel(1));
        let (viewed_answer, visible) =
            (Arc::new(Mutex::new(None)), Arc::new(AtomicBool::new(false)));
        let (thread_viewed, thread_visible) = (Arc::clone(&viewed_answer), Arc::clone(&visible));
        std::thread::spawn(move || {
            run_preview_thread(receiver, ready_tx, thread_viewed, thread_visible, handler);
        });
        let thread_id = ready_rx.recv_timeout(Duration::from_secs(2)).unwrap_or(0);
        Self {
            sender,
            thread_id,
            viewed_answer,
            visible,
        }
    }

    pub fn is_visible(&self) -> bool {
        self.visible.load(Ordering::SeqCst)
    }

    fn send_ack<T>(
        &self,
        build: impl FnOnce(SyncSender<T>) -> PreviewCommand,
        default: T,
        timeout_message: &str,
    ) -> Result<T, String> {
        if self.thread_id == 0 {
            return Ok(default);
        }
        let (ack_tx, ack_rx) = mpsc::sync_channel(1);
        self.sender
            .send(build(ack_tx))
            .map_err(|_| "Quick preview service is unavailable.".to_string())?;
        if unsafe { PostThreadMessageW(self.thread_id, WM_PREVIEW_COMMAND, 0, 0) } == 0 {
            return Err("Quick preview service cannot receive updates.".into());
        }
        ack_rx
            .recv_timeout(Duration::from_secs(3))
            .map_err(|_| timeout_message.to_string())
    }

    pub fn set_restricted(&self, restricted: bool) -> Result<(), String> {
        self.send_ack(
            |ack| PreviewCommand::SetRestricted(restricted, ack),
            (),
            "Quick preview state transition timed out.",
        )
    }

    pub fn set_ui_hidden(&self, hidden: bool) -> Result<(), String> {
        self.send_ack(
            |ack| PreviewCommand::SetUiHidden(hidden, ack),
            (),
            "Quick preview visibility transition timed out.",
        )
    }

    pub fn set_capture_protection_verified(&self, enabled: bool) -> Result<bool, String> {
        self.send_ack(
            |ack| PreviewCommand::SetCaptureProtectionVerified(enabled, ack),
            true,
            "Quick preview capture protection verification timed out.",
        )
    }

    pub fn viewed_answer(&self) -> Option<String> {
        self.viewed_answer
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    pub fn update_snapshot(&self, s: Option<QuickPreviewSnapshot>) {
        self.send(PreviewCommand::Snapshot(s));
    }
    pub fn toggle(&self) {
        self.send(PreviewCommand::Toggle);
    }
    pub fn set_auto_show(&self, enabled: bool) {
        self.send(PreviewCommand::SetAutoShow(enabled));
    }
    pub fn set_follow_cursor(&self, enabled: bool) {
        self.send(PreviewCommand::SetFollowCursor(enabled));
    }
    pub fn set_notch_expanded(&self, expanded: bool) {
        self.send(PreviewCommand::SetNotchExpanded(expanded));
    }
    pub fn set_shortcut_labels(&self, toggle: Option<String>, insert: Option<String>) {
        self.send(PreviewCommand::SetShortcutLabels(toggle, insert));
    }
    pub fn on_insert_succeeded(&self) {
        self.send(PreviewCommand::InsertSucceeded);
    }
    pub fn on_insert_failed(&self, reason: String) {
        self.send(PreviewCommand::InsertFailed(reason));
    }
    pub fn show_notice(&self, text: String, is_error: bool) {
        self.send(PreviewCommand::Notice(text, is_error));
    }
    pub fn open_follow_up_input(&self) {
        self.send(PreviewCommand::OpenFollowUpInput);
    }
    fn send(&self, command: PreviewCommand) {
        if self.thread_id != 0 && self.sender.send(command).is_ok() {
            unsafe { PostThreadMessageW(self.thread_id, WM_PREVIEW_COMMAND, 0, 0) };
        }
    }
}
impl Drop for QuickPreviewOverlay {
    fn drop(&mut self) {
        if self.thread_id != 0 {
            unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0) };
        }
    }
}
pub(super) struct WindowRuntime {
    pub(super) controller: QuickPreviewController,
    layout: LayoutMetrics,
    pub(super) fonts: Option<FontSet>,
    viewed_answer: ViewedAnswerSlot,
    visible: Arc<AtomicBool>,
    action_handler: ActionHandler,
}

impl WindowRuntime {
    fn new(
        viewed_answer: ViewedAnswerSlot,
        visible: Arc<AtomicBool>,
        action_handler: ActionHandler,
    ) -> Self {
        Self {
            controller: QuickPreviewController::new(),
            layout: LayoutMetrics::default(),
            fonts: None,
            viewed_answer,
            visible,
            action_handler,
        }
    }
}

thread_local! {
    static PREVIEW_RUNTIME: RefCell<Option<WindowRuntime>> = const { RefCell::new(None) };
}

fn with_runtime<T>(action: impl FnOnce(&WindowRuntime) -> T) -> Option<T> {
    PREVIEW_RUNTIME.with(|slot| slot.try_borrow().ok()?.as_ref().map(action))
}

fn with_runtime_mut<T>(action: impl FnOnce(&mut WindowRuntime) -> T) -> Option<T> {
    PREVIEW_RUNTIME.with(|slot| slot.try_borrow_mut().ok()?.as_mut().map(action))
}

fn sync_viewed_answer(rt: &WindowRuntime) {
    let next = rt
        .controller
        .visible
        .then(|| rt.controller.displayed_raw_answer())
        .flatten();
    *rt.viewed_answer
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = next;
}

fn prepare_sync_plan(runtime: &mut WindowRuntime) -> WindowSyncPlan {
    sync_viewed_answer(runtime);
    let suppressed = runtime.controller.is_suppressed();
    runtime
        .visible
        .store(runtime.controller.visible && !suppressed, Ordering::SeqCst);
    let capture_protected = runtime.controller.capture_protected;
    if !runtime.controller.visible || suppressed {
        return WindowSyncPlan::Hide { capture_protected };
    }
    let layout = compute_layout(&mut runtime.controller, &mut runtime.fonts);
    runtime.layout = layout;
    let anchor = runtime.controller.anchor.unwrap_or_else(current_cursor);
    WindowSyncPlan::Show {
        capture_protected,
        rect: anchor_rect_for(anchor, layout),
        scrollable: runtime.controller.max_scroll_px > 0,
        has_multiple_turns: runtime.controller.turn_count() > 1,
        track_cursor: runtime.controller.should_track_cursor(),
    }
}

fn handle_hotkey(
    hwnd: HWND,
    wparam: WPARAM,
    state: &mut PreviewThreadState,
    quick_input: &mut QuickInputState,
) {
    if with_runtime(|rt| rt.controller.is_suppressed()).unwrap_or(true) {
        return;
    }
    let Some(intent) = decode_hotkey(wparam) else {
        return;
    };
    match intent {
        HotkeyIntent::Scroll(direction) => {
            let scrolled = with_runtime_mut(|rt| {
                let step = scale_dip(SCROLL_STEP_DIP, rt.layout.dpi);
                rt.controller.on_scroll(direction * step)
            });
            if scrolled.unwrap_or(false) {
                repaint_now(hwnd);
            }
        }
        HotkeyIntent::StepTurn(delta) => {
            let plan = with_runtime_mut(|rt| {
                rt.controller
                    .on_step_turn(delta)
                    .then(|| prepare_sync_plan(rt))
            })
            .flatten();
            if let Some(plan) = plan {
                apply_sync_plan(hwnd, plan, state);
            }
        }
        HotkeyIntent::CopyViewed => {
            let raw = with_runtime(|rt| rt.controller.displayed_raw_answer()).flatten();
            let (text, is_error) = match raw {
                Some(ans) => match copy_text_to_clipboard(&ans) {
                    Ok(()) => ("Copied to clipboard".into(), false),
                    Err(error) => (error, true),
                },
                None => ("Nothing to copy yet.".into(), true),
            };
            let plan = with_runtime_mut(|rt| {
                rt.controller
                    .on_notice(text, is_error)
                    .changed
                    .then(|| prepare_sync_plan(rt))
            })
            .flatten();
            if let Some(plan) = plan {
                apply_sync_plan(hwnd, plan, state);
            }
        }
        HotkeyIntent::Study(action) => {
            let handler = with_runtime(|rt| {
                rt.controller
                    .visible
                    .then(|| Arc::clone(&rt.action_handler))
            })
            .flatten();
            if let Some(handler) = handler {
                handler(action);
            }
        }
        HotkeyIntent::OpenFollowUpInput => {
            let protected = with_runtime(|rt| rt.controller.capture_protected).unwrap_or(true);
            quick_input.open_for_preview(hwnd, protected);
        }
    }
}

unsafe extern "system" fn preview_wnd_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_ERASEBKGND => 1,
        WM_NCACTIVATE => 0,
        WM_MOUSEACTIVATE => MA_NOACTIVATEANDEAT as LRESULT,
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        WM_PAINT => {
            with_runtime_mut(|rt| paint_card(hwnd, &rt.controller, rt.layout, &mut rt.fonts));
            0
        }
        WM_TIMER => {
            if wparam == FOLLOW_CURSOR_TIMER_ID {
                let cursor = current_cursor();
                if let Some(rect) = with_runtime_mut(|rt| {
                    rt.controller
                        .on_cursor_moved(cursor)
                        .then(|| anchor_rect_for(cursor, rt.layout))
                })
                .flatten()
                {
                    move_window_to(hwnd, rect);
                }
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

struct DrainedCommands {
    plan: Option<WindowSyncPlan>,
    effects: InputEffects,
    acks: Vec<SyncSender<()>>,
    protection_acks: Vec<SyncSender<bool>>,
}

fn drain_commands_into_plan(receiver: &Receiver<PreviewCommand>) -> DrainedCommands {
    let mut effects = InputEffects::default();
    let mut acks = Vec::new();
    let mut protection_acks = Vec::new();
    let plan = with_runtime_mut(|runtime| {
        let mut needs_sync = false;
        while let Ok(command) = receiver.try_recv() {
            if apply_command(
                command,
                runtime,
                &mut effects,
                &mut acks,
                &mut protection_acks,
            ) {
                needs_sync = true;
            }
        }
        needs_sync.then(|| prepare_sync_plan(runtime))
    })
    .flatten();
    DrainedCommands {
        plan,
        effects,
        acks,
        protection_acks,
    }
}

fn run_preview_thread(
    receiver: Receiver<PreviewCommand>,
    ready: mpsc::SyncSender<u32>,
    viewed_answer: ViewedAnswerSlot,
    visible: Arc<AtomicBool>,
    action_handler: ActionHandler,
) {
    let mut message: MSG = unsafe { std::mem::zeroed() };
    unsafe { PeekMessageW(&mut message, null_mut(), 0, 0, PM_NOREMOVE) };
    let Ok(window) = PreviewWindow::create(preview_wnd_proc) else {
        let _ = ready.send(0);
        return;
    };
    PREVIEW_RUNTIME.with(|slot| {
        *slot.borrow_mut() = Some(WindowRuntime::new(viewed_answer, visible, action_handler));
    });
    let mut thread_state = PreviewThreadState::default();
    let mut quick_input = QuickInputState::new();
    let thread_id = unsafe { GetCurrentThreadId() };
    let _ = ready.send(thread_id);

    while unsafe { GetMessageW(&mut message, null_mut(), 0, 0) } > 0 {
        match message.message {
            WM_PREVIEW_COMMAND => {
                let drained = drain_commands_into_plan(&receiver);
                if let Some(plan) = drained.plan {
                    apply_sync_plan(window.hwnd, plan, &mut thread_state);
                }
                let protected = with_runtime(|r| r.controller.capture_protected).unwrap_or(true);
                let input_ok = drained
                    .effects
                    .apply(window.hwnd, &mut quick_input, protected);
                if !drained.protection_acks.is_empty() {
                    let preview_ok = apply_capture_protection(window.hwnd, protected);
                    let verified = preview_ok && input_ok;
                    for ack in drained.protection_acks {
                        let _ = ack.send(verified);
                    }
                }
                for ack in drained.acks {
                    let _ = ack.send(());
                }
            }
            WM_HOTKEY => handle_hotkey(
                window.hwnd,
                message.wParam,
                &mut thread_state,
                &mut quick_input,
            ),
            WM_QUICK_INPUT_SUBMIT => {
                if !with_runtime(|rt| rt.controller.is_suppressed()).unwrap_or(true)
                    && let Some(text) = quick_input.take_submission()
                    && let Some((plan, handler)) = with_runtime_mut(|rt| {
                        let t = rt.controller.on_open_for_followup(current_cursor());
                        let plan = (t.changed || t.became_visible).then(|| prepare_sync_plan(rt));
                        (plan, Arc::clone(&rt.action_handler))
                    })
                {
                    if let Some(plan) = plan {
                        apply_sync_plan(window.hwnd, plan, &mut thread_state);
                    }
                    handler(QuickPreviewAction::FollowUp(text));
                }
            }
            WM_QUICK_INPUT_CANCEL => quick_input.close(true),
            WM_QUICK_INPUT_BLUR => quick_input.close(false),
            _ => unsafe {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            },
        }
    }

    quick_input.close(false);
    drop(quick_input);
    thread_state.hotkeys.unregister_all(window.hwnd);
    sync_follow_timer(window.hwnd, false, &mut thread_state.follow_timer_active);
    PREVIEW_RUNTIME.with(|slot| *slot.borrow_mut() = None);
    drop(window);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::windows::capture::{
        quick_preview_state::{QuickPreviewTone, QuickPreviewTurn},
        quick_preview_window::{hide_preview_window, verify_capture_exclusion},
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetForegroundWindow, GetWindowLongPtrW, GetWindowTextLengthW, IsWindowVisible,
        WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
        WS_EX_TRANSPARENT,
    };

    fn test_runtime() -> WindowRuntime {
        WindowRuntime::new(
            Arc::new(Mutex::new(None)),
            Arc::new(AtomicBool::new(false)),
            Arc::new(|_| {}),
        )
    }

    #[test]
    fn quick_preview_window_is_click_through_non_activating_untitled_and_respects_capture_protection()
     {
        let window = PreviewWindow::create(preview_wnd_proc).expect("quick preview window creates");
        let before_foreground = unsafe { GetForegroundWindow() };
        PREVIEW_RUNTIME.with(|slot| *slot.borrow_mut() = Some(test_runtime()));
        let mut thread_state = PreviewThreadState::default();

        let show_plan = PREVIEW_RUNTIME.with(|slot| {
            let mut borrow = slot.borrow_mut();
            let runtime = borrow.as_mut().unwrap();
            runtime.controller.on_set_auto_show(true);
            runtime.controller.on_snapshot(
                Some(QuickPreviewSnapshot {
                    run_id: 1,
                    tone: QuickPreviewTone::Completed,
                    status_label: "Answer ready".into(),
                    body: "Quick answer preview text".into(),
                    has_answer: true,
                    turns: vec![QuickPreviewTurn {
                        prompt: "Question".into(),
                        answer_raw: "Quick answer preview text".into(),
                        answer_body: "Quick answer preview text".into(),
                    }],
                }),
                (400, 400),
            );
            prepare_sync_plan(runtime)
        });
        apply_sync_plan(window.hwnd, show_plan, &mut thread_state);

        assert_eq!(unsafe { GetForegroundWindow() }, before_foreground);
        assert_ne!(unsafe { GetForegroundWindow() }, window.hwnd);
        assert_eq!(unsafe { GetWindowTextLengthW(window.hwnd) }, 0);
        assert_ne!(unsafe { IsWindowVisible(window.hwnd) }, 0);
        assert!(verify_capture_exclusion(window.hwnd));

        let ex_style = unsafe { GetWindowLongPtrW(window.hwnd, GWL_EXSTYLE) } as u32;
        let required =
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE;
        assert_eq!(ex_style & required, required);
        assert_eq!(ex_style & WS_EX_APPWINDOW, 0);

        let unprotected_plan = PREVIEW_RUNTIME.with(|slot| {
            let mut borrow = slot.borrow_mut();
            let runtime = borrow.as_mut().unwrap();
            runtime.controller.on_set_capture_protection(false);
            prepare_sync_plan(runtime)
        });
        apply_sync_plan(window.hwnd, unprotected_plan, &mut thread_state);
        assert!(!verify_capture_exclusion(window.hwnd));

        let protected_plan = PREVIEW_RUNTIME.with(|slot| {
            let mut borrow = slot.borrow_mut();
            let runtime = borrow.as_mut().unwrap();
            runtime.controller.on_set_capture_protection(true);
            prepare_sync_plan(runtime)
        });
        apply_sync_plan(window.hwnd, protected_plan, &mut thread_state);
        assert!(verify_capture_exclusion(window.hwnd));
        hide_preview_window(window.hwnd, &mut thread_state);
        PREVIEW_RUNTIME.with(|slot| *slot.borrow_mut() = None);
    }

    #[test]
    fn quick_preview_overlay_thread_paints_and_updates_without_refcell_reentrancy() {
        let overlay = QuickPreviewOverlay::start();
        assert_ne!(overlay.thread_id, 0);
        overlay.set_auto_show(true);
        overlay.set_follow_cursor(true);
        overlay.update_snapshot(Some(QuickPreviewSnapshot {
            run_id: 1,
            tone: QuickPreviewTone::Working,
            status_label: "Thinking…".into(),
            body: String::new(),
            has_answer: false,
            turns: Vec::new(),
        }));
        std::thread::sleep(Duration::from_millis(60));
        overlay.update_snapshot(Some(QuickPreviewSnapshot {
            run_id: 1,
            tone: QuickPreviewTone::Completed,
            status_label: "Answer ready".into(),
            body: "Rendered live on the dedicated Win32 preview thread.".into(),
            has_answer: true,
            turns: vec![QuickPreviewTurn {
                prompt: "Hello".into(),
                answer_raw: "Rendered live on the dedicated Win32 preview thread.".into(),
                answer_body: "Rendered live on the dedicated Win32 preview thread.".into(),
            }],
        }));
        std::thread::sleep(Duration::from_millis(60));
        assert_eq!(
            overlay.viewed_answer(),
            Some("Rendered live on the dedicated Win32 preview thread.".into())
        );
        overlay.show_notice("Copied to clipboard".into(), false);
        overlay.set_follow_cursor(false);
        std::thread::sleep(Duration::from_millis(40));
        overlay.toggle();
        overlay.toggle();
        overlay.on_insert_succeeded();
        std::thread::sleep(Duration::from_millis(40));
        assert_eq!(overlay.viewed_answer(), None);
        assert!(
            unsafe { PostThreadMessageW(overlay.thread_id, WM_PREVIEW_COMMAND, 0, 0) } != 0,
            "preview thread stayed alive without panicking"
        );
    }

    #[test]
    fn quick_preview_verifies_capture_protection_and_honors_ui_hidden() {
        let overlay = QuickPreviewOverlay::start();
        assert_ne!(overlay.thread_id, 0);
        assert!(overlay.set_capture_protection_verified(true).unwrap());
        assert!(overlay.set_capture_protection_verified(false).unwrap());
        assert!(overlay.set_capture_protection_verified(true).unwrap());

        overlay.set_auto_show(true);
        overlay.update_snapshot(Some(QuickPreviewSnapshot {
            run_id: 2,
            tone: QuickPreviewTone::Completed,
            status_label: "Answer ready".into(),
            body: "Hidden during presentation".into(),
            has_answer: true,
            turns: vec![QuickPreviewTurn {
                prompt: "Hi".into(),
                answer_raw: "Hidden during presentation".into(),
                answer_body: "Hidden during presentation".into(),
            }],
        }));
        std::thread::sleep(Duration::from_millis(60));
        assert!(overlay.is_visible());

        overlay.set_ui_hidden(true).unwrap();
        assert!(!overlay.is_visible());

        overlay.toggle();
        std::thread::sleep(Duration::from_millis(40));
        assert!(!overlay.is_visible());

        overlay.set_ui_hidden(false).unwrap();
        overlay.toggle();
        std::thread::sleep(Duration::from_millis(40));
        assert!(overlay.is_visible());
    }
}
