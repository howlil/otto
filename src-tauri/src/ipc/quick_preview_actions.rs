#[cfg(windows)]
use super::quick_preview::{is_busy_phase, latest_assistant_answer};
#[cfg(windows)]
use crate::{
    agent::{AgentRuntime, Snapshot},
    platform::windows::capture::{QuickPreviewAction, QuickPreviewOverlay},
};
#[cfg(windows)]
use tauri::Manager;

#[cfg(windows)]
pub(super) fn select_answer_for_quick_insert(
    snapshot: &Snapshot,
    viewed_answer: Option<String>,
) -> Result<String, String> {
    if is_busy_phase(snapshot.status) {
        return Err("Wait for the answer to finish before inserting.".into());
    }
    viewed_answer
        .filter(|text| !text.trim().is_empty())
        .or_else(|| latest_assistant_answer(snapshot).map(str::to_owned))
        .ok_or_else(|| "There is no completed answer to insert.".into())
}

#[cfg(windows)]
pub(crate) fn toggle_quick_preview(app: &tauri::AppHandle) {
    if super::lifecycle::is_restricted(app) {
        return;
    }
    app.state::<QuickPreviewOverlay>().toggle();
}

#[cfg(windows)]
pub(crate) fn open_quick_followup(app: &tauri::AppHandle) {
    if super::lifecycle::is_restricted(app) {
        return;
    }
    app.state::<QuickPreviewOverlay>().open_follow_up_input();
}

#[cfg(windows)]
pub(crate) fn trigger_quick_insert(app: &tauri::AppHandle) {
    if super::lifecycle::is_restricted(app) {
        return;
    }
    let snapshot = app.state::<AgentRuntime>().snapshot();
    let viewed = app.state::<QuickPreviewOverlay>().viewed_answer();
    let answer = match select_answer_for_quick_insert(&snapshot, viewed) {
        Ok(text) => text,
        Err(reason) => {
            app.state::<QuickPreviewOverlay>().on_insert_failed(reason);
            return;
        }
    };
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        match crate::platform::windows::capture::insert_text_at_caret(&answer) {
            Ok(()) => handle.state::<QuickPreviewOverlay>().on_insert_succeeded(),
            Err(reason) => handle
                .state::<QuickPreviewOverlay>()
                .on_insert_failed(reason),
        }
    });
}

#[cfg(windows)]
pub(crate) fn handle_quick_preview_action(app: &tauri::AppHandle, action: QuickPreviewAction) {
    if super::lifecycle::is_restricted(app) {
        return;
    }
    let snapshot = app.state::<AgentRuntime>().snapshot();
    let overlay = app.state::<QuickPreviewOverlay>();
    if is_busy_phase(snapshot.status) {
        overlay.show_notice("Wait for the current answer to finish.".into(), true);
        return;
    }
    let provider = snapshot.provider.as_str().to_owned();
    let model = snapshot.model.clone();
    let thinking_effort = snapshot.thinking_effort.clone();
    match action {
        QuickPreviewAction::ExplainSimpler => {
            if latest_assistant_answer(&snapshot).is_none() {
                overlay.show_notice("No answer to simplify yet.".into(), true);
                return;
            }
            overlay.show_notice("Asking for a simpler explanation…".into(), false);
            let handle = app.clone();
            tauri::async_runtime::spawn(async move {
                let result = handle
                    .state::<AgentRuntime>()
                    .ask_with_guidance(
                        "Explain the previous answer more simply, step by step, with a short concrete example.".into(),
                        provider,
                        model,
                        thinking_effort,
                        Some("step_by_step".into()),
                        None,
                        false,
                    )
                    .await;
                if let Err(error) = result {
                    handle
                        .state::<QuickPreviewOverlay>()
                        .show_notice(error, true);
                }
            });
        }
        QuickPreviewAction::Retry => {
            overlay.show_notice("Retrying answer…".into(), false);
            let handle = app.clone();
            tauri::async_runtime::spawn(async move {
                let result = handle
                    .state::<AgentRuntime>()
                    .retry_last_turn(provider, model, thinking_effort, None, None)
                    .await;
                if let Err(error) = result {
                    handle
                        .state::<QuickPreviewOverlay>()
                        .show_notice(error, true);
                }
            });
        }
        QuickPreviewAction::NewTopic => {
            let handle = app.clone();
            tauri::async_runtime::spawn(async move {
                match handle.state::<AgentRuntime>().new_session().await {
                    Ok(()) => handle
                        .state::<QuickPreviewOverlay>()
                        .show_notice("Started a new topic.".into(), false),
                    Err(error) => handle
                        .state::<QuickPreviewOverlay>()
                        .show_notice(error, true),
                }
            });
        }
        QuickPreviewAction::FollowUp(text) => {
            let prompt = text.trim().to_owned();
            if prompt.is_empty() {
                return;
            }
            overlay.show_notice("Sending follow-up…".into(), false);
            let handle = app.clone();
            tauri::async_runtime::spawn(async move {
                let result = handle
                    .state::<AgentRuntime>()
                    .ask_with_guidance(prompt, provider, model, thinking_effort, None, None, false)
                    .await;
                if let Err(error) = result {
                    handle
                        .state::<QuickPreviewOverlay>()
                        .show_notice(error, true);
                }
            });
        }
    }
}
