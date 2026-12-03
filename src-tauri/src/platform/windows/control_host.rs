pub use super::control_tray::TrayMode;
use super::control_tray::{WM_TRAY_CALLBACK, WM_TRAY_SYNC, show_tray_menu, sync_tray_icon, wide};
use serde::{Deserialize, Serialize};
use std::{
    cell::RefCell,
    ffi::c_void,
    fs,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    sync::{Arc, mpsc},
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId},
    UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowW, GetMessageW,
        MSG, PM_NOREMOVE, PeekMessageW, PostMessageW, PostThreadMessageW, RegisterClassW,
        RegisterWindowMessageW, SMTO_ABORTIFHUNG, SendMessageTimeoutW, TranslateMessage,
        UnregisterClassW, WM_COPYDATA, WM_LBUTTONUP, WM_POWERBROADCAST, WM_QUIT, WM_RBUTTONUP,
        WNDCLASSW, WS_POPUP,
    },
};

#[link(name = "wtsapi32")]
unsafe extern "system" {
    fn WTSRegisterSessionNotification(hwnd: HWND, dw_flags: u32) -> i32;
    fn WTSUnRegisterSessionNotification(hwnd: HWND) -> i32;
}

const CONTROL_CLASS_NAME: &str = "OttoLifecycleControlWindow";
const COPYDATA_MAGIC: usize = 0x4F54_544F;
const PBT_APMRESUMEAUTOMATIC: usize = 0x0012;
const PBT_APMRESUMESUSPEND: usize = 0x0007;
const NOTIFY_FOR_THIS_SESSION: u32 = 0;
const WM_WTSSESSION_CHANGE: u32 = 0x02B1;
const WTS_SESSION_UNLOCK: usize = 0x8;
const WM_DISPLAYCHANGE: u32 = 0x007E;

#[repr(C)]
struct CopyDataStruct {
    dw_data: usize,
    cb_data: u32,
    lp_data: *mut c_void,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlWireRequest {
    pub action: String,
    pub reason: Option<String>,
    pub authorize: bool,
    pub reply_file: String,
}

pub trait ControlHandler: Send + Sync + 'static {
    fn handle_wire_request(&self, request: ControlWireRequest) -> String;
    fn on_power_resume(&self);
    fn on_session_unlock(&self);
    fn on_display_changed(&self);
    fn on_tray_restore_confirmed(&self);
    fn on_tray_show_ui(&self);
    fn on_tray_quit(&self);
}

struct HostThreadRuntime {
    handler: Arc<dyn ControlHandler>,
    tray_visible: bool,
    tray_mode: TrayMode,
    taskbar_created_msg: u32,
}

thread_local! {
    static HOST_RUNTIME: RefCell<Option<HostThreadRuntime>> = const { RefCell::new(None) };
}

fn current_handler() -> Option<Arc<dyn ControlHandler>> {
    HOST_RUNTIME.with(|slot| slot.borrow().as_ref().map(|rt| Arc::clone(&rt.handler)))
}

pub struct LifecycleControlHost {
    thread_id: u32,
    hwnd: isize,
}

impl LifecycleControlHost {
    pub fn start(
        handler: Arc<dyn ControlHandler>,
        initially_restricted: bool,
    ) -> Result<Self, String> {
        let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<(u32, isize), String>>(1);
        std::thread::spawn(move || {
            run_control_thread(handler, initially_restricted, ready_tx);
        });
        let (thread_id, hwnd) = ready_rx
            .recv_timeout(Duration::from_secs(3))
            .map_err(|_| "Lifecycle control host did not start.".to_string())??;
        Ok(Self { thread_id, hwnd })
    }

    pub fn sync_tray_mode(&self, mode: TrayMode) {
        if self.hwnd != 0 {
            let (wparam, lparam) = mode.encode();
            unsafe {
                PostMessageW(self.hwnd as HWND, WM_TRAY_SYNC, wparam, lparam);
            }
        }
    }
}

impl Drop for LifecycleControlHost {
    fn drop(&mut self) {
        if self.thread_id != 0 {
            unsafe {
                PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0);
            }
        }
    }
}

fn valid_reply_path(raw: &str) -> Option<PathBuf> {
    let path = PathBuf::from(raw);
    let temp = std::env::temp_dir();
    let file_name = path.file_name()?.to_str()?;
    if !file_name.starts_with("otto-ctl-") || !file_name.ends_with(".json") {
        return None;
    }
    let parent = path.parent()?;
    if parent != Path::new(&temp) {
        return None;
    }
    Some(path)
}

unsafe extern "system" fn control_wnd_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_COPYDATA => {
            if lparam == 0 {
                return 0;
            }
            let data = unsafe { &*(lparam as *const CopyDataStruct) };
            if data.dw_data != COPYDATA_MAGIC || data.lp_data.is_null() || data.cb_data == 0 {
                return 0;
            }
            if data.cb_data > 64 * 1024 {
                return 0;
            }
            let bytes = unsafe {
                std::slice::from_raw_parts(data.lp_data as *const u8, data.cb_data as usize)
            };
            let Ok(request) = serde_json::from_slice::<ControlWireRequest>(bytes) else {
                return 0;
            };
            let Some(reply_path) = valid_reply_path(&request.reply_file) else {
                return 0;
            };
            let Some(handler) = current_handler() else {
                return 0;
            };
            let response = handler.handle_wire_request(request);
            let _ = fs::write(&reply_path, response.as_bytes());
            1
        }
        WM_POWERBROADCAST => {
            if (wparam == PBT_APMRESUMEAUTOMATIC || wparam == PBT_APMRESUMESUSPEND)
                && let Some(handler) = current_handler()
            {
                handler.on_power_resume();
            }
            1
        }
        WM_WTSSESSION_CHANGE => {
            if wparam == WTS_SESSION_UNLOCK
                && let Some(handler) = current_handler()
            {
                handler.on_session_unlock();
            }
            0
        }
        WM_DISPLAYCHANGE => {
            if let Some(handler) = current_handler() {
                handler.on_display_changed();
            }
            0
        }
        WM_TRAY_SYNC => {
            let mode = TrayMode::decode(wparam, lparam);
            HOST_RUNTIME.with(|slot| {
                if let Some(rt) = slot.borrow_mut().as_mut() {
                    sync_tray_icon(hwnd, &mut rt.tray_visible, &mut rt.tray_mode, mode);
                }
            });
            0
        }
        WM_TRAY_CALLBACK => {
            let event = (lparam as u32) & 0xFFFF;
            if event == WM_RBUTTONUP || event == WM_LBUTTONUP {
                let info = HOST_RUNTIME.with(|slot| {
                    slot.borrow()
                        .as_ref()
                        .map(|rt| (Arc::clone(&rt.handler), rt.tray_mode))
                });
                if let Some((handler, mode)) = info {
                    if event == WM_LBUTTONUP && mode == TrayMode::UiHidden {
                        handler.on_tray_show_ui();
                    } else {
                        show_tray_menu(hwnd, handler, mode);
                    }
                }
            }
            0
        }
        _ => {
            let recreate_mode = HOST_RUNTIME.with(|slot| {
                slot.borrow().as_ref().and_then(|rt| {
                    (rt.taskbar_created_msg != 0 && message == rt.taskbar_created_msg)
                        .then_some(rt.tray_visible.then_some(rt.tray_mode))
                })
            });
            if let Some(maybe_mode) = recreate_mode {
                if let Some(mode) = maybe_mode {
                    let mut visible = false;
                    let mut next_mode = mode;
                    sync_tray_icon(hwnd, &mut visible, &mut next_mode, mode);
                    HOST_RUNTIME.with(|slot| {
                        if let Some(rt) = slot.borrow_mut().as_mut() {
                            rt.tray_visible = visible;
                            rt.tray_mode = next_mode;
                        }
                    });
                    crate::diagnostics::record("tray", "taskbar_recreated", None);
                }
                return 0;
            }
            unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
        }
    }
}

fn run_control_thread(
    handler: Arc<dyn ControlHandler>,
    initially_restricted: bool,
    ready: mpsc::SyncSender<Result<(u32, isize), String>>,
) {
    let mut message: MSG = unsafe { std::mem::zeroed() };
    unsafe { PeekMessageW(&mut message, null_mut(), 0, 0, PM_NOREMOVE) };
    let instance = unsafe { GetModuleHandleW(null()) };
    let class_name = wide(CONTROL_CLASS_NAME);
    let mut class: WNDCLASSW = unsafe { std::mem::zeroed() };
    class.lpfnWndProc = Some(control_wnd_proc);
    class.hInstance = instance;
    class.lpszClassName = class_name.as_ptr();
    unsafe {
        RegisterClassW(&class);
    }
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class_name.as_ptr(),
            class_name.as_ptr(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            instance,
            null(),
        )
    };
    if hwnd.is_null() {
        let _ = ready.send(Err("Could not create lifecycle control window.".into()));
        return;
    }
    let taskbar_msg_name = wide("TaskbarCreated");
    let taskbar_created_msg = unsafe { RegisterWindowMessageW(taskbar_msg_name.as_ptr()) };
    let wts_registered =
        unsafe { WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) } != 0;
    HOST_RUNTIME.with(|slot| {
        let mut rt = HostThreadRuntime {
            handler,
            tray_visible: false,
            tray_mode: TrayMode::Hidden,
            taskbar_created_msg,
        };
        if initially_restricted {
            sync_tray_icon(
                hwnd,
                &mut rt.tray_visible,
                &mut rt.tray_mode,
                TrayMode::Restricted { failed: false },
            );
        }
        *slot.borrow_mut() = Some(rt);
    });
    let thread_id = unsafe { GetCurrentThreadId() };
    let _ = ready.send(Ok((thread_id, hwnd as isize)));
    while unsafe { GetMessageW(&mut message, null_mut(), 0, 0) } > 0 {
        unsafe {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    HOST_RUNTIME.with(|slot| {
        if let Some(mut rt) = slot.borrow_mut().take() {
            sync_tray_icon(
                hwnd,
                &mut rt.tray_visible,
                &mut rt.tray_mode,
                TrayMode::Hidden,
            );
        }
    });
    unsafe {
        if wts_registered {
            WTSUnRegisterSessionNotification(hwnd);
        }
        DestroyWindow(hwnd);
        UnregisterClassW(class_name.as_ptr(), instance);
    }
}

pub fn send_cli_command(
    action: &str,
    reason: Option<String>,
    authorize: bool,
) -> Result<String, String> {
    let class_name = wide(CONTROL_CLASS_NAME);
    let target = unsafe { FindWindowW(class_name.as_ptr(), null()) };
    if target.is_null() {
        return Err("No running Otto instance was found in this Windows session.".into());
    }
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let reply_path =
        std::env::temp_dir().join(format!("otto-ctl-{}-{nonce}.json", std::process::id()));
    let wire = ControlWireRequest {
        action: action.to_owned(),
        reason,
        authorize,
        reply_file: reply_path.to_string_lossy().into_owned(),
    };
    let payload =
        serde_json::to_vec(&wire).map_err(|_| "Could not encode control command.".to_string())?;
    let cds = CopyDataStruct {
        dw_data: COPYDATA_MAGIC,
        cb_data: payload.len() as u32,
        lp_data: payload.as_ptr() as *mut c_void,
    };
    let mut delivery: usize = 0;
    let sent = unsafe {
        SendMessageTimeoutW(
            target,
            WM_COPYDATA,
            0,
            (&raw const cds) as LPARAM,
            SMTO_ABORTIFHUNG,
            10_000,
            &mut delivery,
        )
    };
    if sent == 0 || delivery == 0 {
        let _ = fs::remove_file(&reply_path);
        return Err("Running Otto instance did not accept the lifecycle command.".into());
    }
    let body = fs::read_to_string(&reply_path)
        .map_err(|_| "Running Otto instance did not return a response.".to_string())?;
    let _ = fs::remove_file(&reply_path);
    Ok(body)
}
