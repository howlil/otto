use crate::agent::{AgentRuntime, StagedCaptureSnapshot};
#[cfg(windows)]
use crate::agent::{CapturedImage, CapturedImageOutcome};
#[cfg(windows)]
use crate::platform::windows::capture::QuickPreviewOverlay;
#[cfg(windows)]
use std::time::Duration;
#[cfg(windows)]
use tauri::Manager;
use tauri::State;

#[cfg(windows)]
const DEFAULT_CAPTURE_DEADLINE: Duration = Duration::from_secs(12);
#[cfg(windows)]
const REGION_CAPTURE_DEADLINE: Duration = Duration::from_secs(65);
#[cfg(windows)]
const WINDOW_CAPTURE_PROMPT: &str = "Analyze the captured application window. Describe what is visible and answer any apparent question without modifying files.";
#[cfg(windows)]
const SCROLLING_CAPTURE_PROMPT: &str = "Analyze the captured scrolling window. Describe what is visible and answer any apparent question without modifying files.";
#[cfg(windows)]
const FULLSCREEN_CAPTURE_PROMPT: &str = "Analyze the captured full screen. Describe what is visible and answer any apparent question without modifying files.";
#[cfg(windows)]
const REGION_CAPTURE_PROMPT: &str = "Analyze the captured screen area. Describe what is visible and answer any apparent question without modifying files.";

#[cfg(windows)]
fn dispatch_image_with_options<F>(
    app: &tauri::AppHandle,
    deadline: Duration,
    prompt: &'static str,
    capture: F,
) -> Result<(), String>
where
    F: FnOnce() -> Result<CapturedImageOutcome, String> + Send + 'static,
{
    let runtime = app.state::<AgentRuntime>();
    let (request_id, reservation) = runtime.begin_capture()?;
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let runtime = handle.state::<AgentRuntime>();
        if let Err(reason) = runtime
            .capture_hotkey(request_id, reservation, deadline, prompt, capture)
            .await
        {
            runtime.capture_error_for(request_id, &reason);
        }
    });
    Ok(())
}

#[cfg(windows)]
pub(crate) fn dispatch_image<F>(app: &tauri::AppHandle, capture: F) -> Result<(), String>
where
    F: FnOnce() -> Result<CapturedImage, String> + Send + 'static,
{
    dispatch_image_with_options(
        app,
        DEFAULT_CAPTURE_DEADLINE,
        WINDOW_CAPTURE_PROMPT,
        move || capture().map(CapturedImageOutcome::Captured),
    )
}

#[cfg(windows)]
pub(crate) fn dispatch_scrolling_image<F>(app: &tauri::AppHandle, capture: F) -> Result<(), String>
where
    F: FnOnce() -> Result<CapturedImage, String> + Send + 'static,
{
    dispatch_image_with_options(
        app,
        DEFAULT_CAPTURE_DEADLINE,
        SCROLLING_CAPTURE_PROMPT,
        move || capture().map(CapturedImageOutcome::Captured),
    )
}

#[cfg(windows)]
pub(crate) fn dispatch_fullscreen_image<F>(app: &tauri::AppHandle, capture: F) -> Result<(), String>
where
    F: FnOnce() -> Result<CapturedImage, String> + Send + 'static,
{
    dispatch_image_with_options(
        app,
        DEFAULT_CAPTURE_DEADLINE,
        FULLSCREEN_CAPTURE_PROMPT,
        move || capture().map(CapturedImageOutcome::Captured),
    )
}

#[cfg(windows)]
pub(crate) fn dispatch_region_image<F>(app: &tauri::AppHandle, capture: F) -> Result<(), String>
where
    F: FnOnce() -> Result<CapturedImageOutcome, String> + Send + 'static,
{
    dispatch_image_with_options(app, REGION_CAPTURE_DEADLINE, REGION_CAPTURE_PROMPT, capture)
}

#[cfg(windows)]
pub(crate) fn dispatch_text<F>(app: &tauri::AppHandle, capture: F) -> Result<(), String>
where
    F: FnOnce() -> Result<String, String> + Send + 'static,
{
    let runtime = app.state::<AgentRuntime>();
    let (request_id, reservation) = runtime.begin_capture()?;
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let runtime = handle.state::<AgentRuntime>();
        if let Err(reason) = runtime
            .selected_text_hotkey(request_id, reservation, capture)
            .await
        {
            runtime.capture_error_for(request_id, &reason);
        }
    });
    Ok(())
}

#[cfg(windows)]
pub(crate) fn report_error(app: &tauri::AppHandle, reason: &str) {
    app.state::<AgentRuntime>().capture_error(reason);
}

#[tauri::command]
pub fn agent_configure_capture_shortcut(
    app: tauri::AppHandle,
    shortcut: String,
) -> Result<(), String> {
    #[cfg(windows)]
    {
        app.state::<crate::platform::windows::capture::CaptureHotkeys>()
            .configure(&shortcut)?;
        app.state::<AgentRuntime>().clear_capture_error();
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (app, shortcut);
        Err("Screen capture shortcuts require Windows.".into())
    }
}

#[tauri::command]
pub fn agent_configure_capture_source(app: tauri::AppHandle, source: String) -> Result<(), String> {
    #[cfg(windows)]
    {
        app.state::<crate::platform::windows::capture::CaptureHotkeys>()
            .configure_source(&source)?;
        app.state::<AgentRuntime>().clear_capture_error();
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (app, source);
        Err("Screen capture requires Windows.".into())
    }
}

#[tauri::command]
pub fn agent_configure_capture_mouse_trigger(
    app: tauri::AppHandle,
    trigger: String,
) -> Result<(), String> {
    #[cfg(windows)]
    {
        app.state::<crate::platform::windows::capture::CaptureHotkeys>()
            .configure_mouse_trigger(&trigger)?;
        app.state::<AgentRuntime>().clear_capture_error();
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (app, trigger);
        Err("Mouse capture triggers require Windows.".into())
    }
}

#[tauri::command]
pub fn agent_configure_text_capture_shortcut(
    app: tauri::AppHandle,
    shortcut: String,
) -> Result<(), String> {
    #[cfg(windows)]
    {
        app.state::<crate::platform::windows::capture::CaptureHotkeys>()
            .configure_text_shortcut(&shortcut)?;
        app.state::<AgentRuntime>().clear_capture_error();
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (app, shortcut);
        Err("Screen capture shortcuts require Windows.".into())
    }
}

#[tauri::command]
pub fn agent_configure_capture_auto_send(
    runtime: State<'_, AgentRuntime>,
    auto_send: bool,
) -> Result<(), String> {
    runtime.set_capture_auto_send(auto_send);
    Ok(())
}

#[tauri::command]
pub fn agent_stage_image(
    runtime: State<'_, AgentRuntime>,
    png_base64: String,
    label: Option<String>,
) -> Result<StagedCaptureSnapshot, String> {
    runtime.stage_image_base64(&png_base64, label)
}

#[tauri::command]
pub fn agent_clear_staged_capture(runtime: State<'_, AgentRuntime>) {
    runtime.clear_staged_capture();
}

#[tauri::command]
pub fn agent_remove_staged_capture(runtime: State<'_, AgentRuntime>, id: u64) {
    runtime.remove_staged_capture(id);
}

#[tauri::command]
pub fn agent_update_staged_text(
    runtime: State<'_, AgentRuntime>,
    id: u64,
    text: String,
) -> Result<StagedCaptureSnapshot, String> {
    runtime.update_staged_text(id, text)
}

#[tauri::command]
pub fn agent_stage_quote(
    runtime: State<'_, AgentRuntime>,
    text: String,
    label: Option<String>,
) -> Result<StagedCaptureSnapshot, String> {
    runtime.stage_quote(text, label)
}

#[tauri::command]
pub fn agent_stage_history_context(
    runtime: State<'_, AgentRuntime>,
    conversation_id: String,
    message_ids: Option<Vec<String>>,
) -> Result<StagedCaptureSnapshot, String> {
    runtime.stage_history_context(conversation_id, message_ids)
}

#[tauri::command]
pub fn agent_staged_image_preview(
    runtime: State<'_, AgentRuntime>,
    id: u64,
) -> Result<String, String> {
    runtime.get_staged_image_preview(id)
}

#[tauri::command]
pub async fn agent_capture_now(
    app: tauri::AppHandle,
    source: Option<String>,
) -> Result<(), String> {
    if super::lifecycle::is_restricted(&app) {
        return Err("Screen capture is disabled during restricted mode.".into());
    }
    #[cfg(windows)]
    {
        tauri::async_runtime::spawn_blocking(move || {
            let hotkeys = app.state::<crate::platform::windows::capture::CaptureHotkeys>();
            match source {
                Some(source) => hotkeys.trigger_source(&source),
                None => hotkeys.trigger(),
            }
        })
        .await
        .map_err(|_| "Capture request could not be dispatched.".to_string())?
    }
    #[cfg(not(windows))]
    {
        let _ = (app, source);
        Err("Screen capture requires Windows.".into())
    }
}

#[tauri::command]
pub async fn agent_insert_text(
    app: tauri::AppHandle,
    text: String,
    format: Option<String>,
) -> Result<(), String> {
    if super::lifecycle::is_restricted(&app) {
        return Err("Text insertion is disabled during restricted mode.".into());
    }
    #[cfg(windows)]
    {
        let mode = crate::platform::windows::capture::InsertFormat::parse(format.as_deref());
        let result = tauri::async_runtime::spawn_blocking(move || {
            crate::platform::windows::capture::insert_text_at_caret_with_format(&text, mode)
        })
        .await
        .map_err(|_| "Text insertion could not be dispatched.".to_string())?;
        if result.is_ok() {
            app.state::<QuickPreviewOverlay>().on_insert_succeeded();
        }
        result
    }
    #[cfg(not(windows))]
    {
        let _ = (app, text, format);
        Err("Text insertion requires Windows.".into())
    }
}

#[tauri::command]
pub fn agent_capture_target_title() -> Result<String, String> {
    #[cfg(windows)]
    {
        crate::platform::windows::capture::capture_target_title()
    }
    #[cfg(not(windows))]
    {
        Err("Window target lookup requires Windows.".into())
    }
}
