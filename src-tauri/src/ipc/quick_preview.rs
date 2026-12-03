#[cfg(windows)]
pub(crate) use super::quick_preview_actions::{
    handle_quick_preview_action, open_quick_followup, toggle_quick_preview, trigger_quick_insert,
};
use crate::agent::{ActivityKind, AgentRuntime, ChatMessage, RunPhase, Snapshot};
#[cfg(windows)]
use crate::platform::windows::capture::{
    QuickPreviewOverlay, QuickPreviewSnapshot, QuickPreviewTone, QuickPreviewTurn,
    format_preview_body,
};
#[cfg(windows)]
use std::time::{Duration, Instant};
#[cfg(windows)]
use tauri::Manager;

#[cfg(windows)]
const MAX_PREVIEW_TURNS: usize = 20;

#[cfg(windows)]
pub(super) fn is_busy_phase(status: RunPhase) -> bool {
    matches!(
        status,
        RunPhase::Starting | RunPhase::Streaming | RunPhase::Stopping
    )
}

#[cfg(windows)]
fn belongs_to_run(message: &ChatMessage, run_id: u64) -> bool {
    message.role == "assistant"
        && message
            .id
            .split_once(':')
            .is_some_and(|(id, role)| role == "assistant" && id.parse::<u64>() == Ok(run_id))
}

#[cfg(windows)]
fn current_run_answer(snapshot: &Snapshot) -> Option<&str> {
    snapshot
        .messages
        .last()
        .filter(|message| belongs_to_run(message, snapshot.run_id))
        .map(|message| message.text.as_str())
        .filter(|text| !text.trim().is_empty())
}

#[cfg(windows)]
pub(super) fn latest_assistant_answer(snapshot: &Snapshot) -> Option<&str> {
    snapshot
        .messages
        .iter()
        .rev()
        .find(|message| message.role == "assistant" && !message.text.trim().is_empty())
        .map(|message| message.text.as_str())
}

#[cfg(windows)]
fn build_preview_turns(messages: &[ChatMessage]) -> Vec<QuickPreviewTurn> {
    let mut turns = Vec::new();
    let mut last_user_prompt = String::new();
    for message in messages {
        if message.role == "user" {
            last_user_prompt = message.text.trim().to_owned();
        } else if message.role == "assistant" && !message.text.trim().is_empty() {
            let answer_raw = message.text.clone();
            let answer_body = format_preview_body(&answer_raw);
            if !answer_body.is_empty() {
                turns.push(QuickPreviewTurn {
                    prompt: std::mem::take(&mut last_user_prompt),
                    answer_raw,
                    answer_body,
                });
            }
        }
    }
    if turns.len() > MAX_PREVIEW_TURNS {
        turns.drain(..turns.len() - MAX_PREVIEW_TURNS);
    }
    turns
}

#[cfg(windows)]
fn active_status_label(snapshot: &Snapshot) -> &'static str {
    match snapshot
        .activity
        .iter()
        .rev()
        .find(|item| !item.done)
        .map(|item| item.kind)
    {
        Some(ActivityKind::Search) => "Searching…",
        Some(ActivityKind::Read) => "Reading context…",
        Some(ActivityKind::Edit | ActivityKind::Command | ActivityKind::Other) => "Working…",
        _ => "Thinking…",
    }
}

#[cfg(windows)]
fn project_quick_preview_snapshot(snapshot: &Snapshot) -> Option<QuickPreviewSnapshot> {
    let turns = build_preview_turns(&snapshot.messages);
    if let Some(permission) = &snapshot.pending_permission {
        let summary = if permission.summary.trim().is_empty()
            || permission.summary.trim() == permission.title.trim()
        {
            permission.title.clone()
        } else {
            format!("{}\n{}", permission.title, permission.summary)
        };
        return Some(QuickPreviewSnapshot {
            run_id: snapshot.run_id,
            tone: QuickPreviewTone::Attention,
            status_label: format!("{} needs permission", permission.engine),
            body: format_preview_body(&summary),
            has_answer: false,
            turns,
        });
    }
    match snapshot.status {
        RunPhase::Starting => Some(QuickPreviewSnapshot {
            run_id: snapshot.run_id,
            tone: QuickPreviewTone::Working,
            status_label: active_status_label(snapshot).into(),
            body: String::new(),
            has_answer: false,
            turns,
        }),
        RunPhase::Streaming => {
            if let Some(text) = current_run_answer(snapshot) {
                let body = format_preview_body(text);
                Some(QuickPreviewSnapshot {
                    run_id: snapshot.run_id,
                    tone: QuickPreviewTone::Streaming,
                    status_label: "Answering…".into(),
                    has_answer: !body.is_empty(),
                    body,
                    turns,
                })
            } else {
                Some(QuickPreviewSnapshot {
                    run_id: snapshot.run_id,
                    tone: QuickPreviewTone::Working,
                    status_label: active_status_label(snapshot).into(),
                    body: String::new(),
                    has_answer: false,
                    turns,
                })
            }
        }
        RunPhase::Stopping => {
            let body = current_run_answer(snapshot)
                .map(format_preview_body)
                .unwrap_or_default();
            Some(QuickPreviewSnapshot {
                run_id: snapshot.run_id,
                tone: QuickPreviewTone::Working,
                status_label: "Stopping…".into(),
                has_answer: !body.is_empty(),
                body,
                turns,
            })
        }
        RunPhase::Completed => {
            let text = latest_assistant_answer(snapshot)?;
            let body = format_preview_body(text);
            Some(QuickPreviewSnapshot {
                run_id: snapshot.run_id,
                tone: QuickPreviewTone::Completed,
                status_label: "Answer ready".into(),
                has_answer: !body.is_empty(),
                body,
                turns,
            })
        }
        RunPhase::Stopped => {
            let body = current_run_answer(snapshot)
                .or_else(|| latest_assistant_answer(snapshot))
                .map(format_preview_body)
                .unwrap_or_default();
            Some(QuickPreviewSnapshot {
                run_id: snapshot.run_id,
                tone: QuickPreviewTone::Stopped,
                status_label: "Stopped".into(),
                has_answer: !body.is_empty(),
                body,
                turns,
            })
        }
        RunPhase::Failed => Some(QuickPreviewSnapshot {
            run_id: snapshot.run_id,
            tone: QuickPreviewTone::Error,
            status_label: "Error".into(),
            body: snapshot
                .error
                .clone()
                .unwrap_or_else(|| "Request failed.".into()),
            has_answer: false,
            turns,
        }),
        RunPhase::Idle => {
            let text = latest_assistant_answer(snapshot)?;
            let body = format_preview_body(text);
            Some(QuickPreviewSnapshot {
                run_id: 0,
                tone: QuickPreviewTone::Completed,
                status_label: "Answer ready".into(),
                has_answer: !body.is_empty(),
                body,
                turns,
            })
        }
    }
}

#[cfg(windows)]
pub(crate) fn start_quick_preview_observer(app: tauri::AppHandle, runtime: &AgentRuntime) {
    let mut updates = runtime.subscribe_updates();
    tauri::async_runtime::spawn(async move {
        let initial = project_quick_preview_snapshot(&updates.borrow_and_update());
        app.state::<QuickPreviewOverlay>().update_snapshot(initial);
        let min_interval = Duration::from_millis(40);
        let mut last_sent: Option<Instant> = None;
        while updates.changed().await.is_ok() {
            let immediate = {
                let state = updates.borrow();
                !matches!(state.status, RunPhase::Streaming)
                    || last_sent.is_none_or(|ts| ts.elapsed() >= min_interval)
            };
            if !immediate
                && let Some(ts) = last_sent
                && let Some(wait) = min_interval.checked_sub(ts.elapsed())
            {
                tokio::time::sleep(wait).await;
            }
            let projected = project_quick_preview_snapshot(&updates.borrow_and_update());
            last_sent = Some(Instant::now());
            app.state::<QuickPreviewOverlay>()
                .update_snapshot(projected);
        }
    });
}

#[tauri::command]
pub fn agent_configure_quick_preview(app: tauri::AppHandle, enabled: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        app.state::<QuickPreviewOverlay>().set_auto_show(enabled);
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (app, enabled);
        Ok(())
    }
}

#[tauri::command]
pub fn agent_configure_quick_preview_follow_cursor(
    app: tauri::AppHandle,
    enabled: bool,
) -> Result<(), String> {
    #[cfg(windows)]
    {
        app.state::<QuickPreviewOverlay>()
            .set_follow_cursor(enabled);
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (app, enabled);
        Ok(())
    }
}

#[tauri::command]
pub fn agent_configure_quick_preview_shortcut(
    app: tauri::AppHandle,
    shortcut: String,
) -> Result<(), String> {
    #[cfg(windows)]
    {
        app.state::<crate::platform::windows::capture::CaptureHotkeys>()
            .configure_preview_shortcut(&shortcut)?;
        app.state::<QuickPreviewOverlay>()
            .set_shortcut_labels(Some(shortcut), None);
        app.state::<AgentRuntime>().clear_capture_error();
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (app, shortcut);
        Err("Quick answer preview shortcuts require Windows.".into())
    }
}

#[tauri::command]
pub fn agent_configure_insert_shortcut(
    app: tauri::AppHandle,
    shortcut: String,
) -> Result<(), String> {
    #[cfg(windows)]
    {
        app.state::<crate::platform::windows::capture::CaptureHotkeys>()
            .configure_insert_shortcut(&shortcut)?;
        app.state::<QuickPreviewOverlay>()
            .set_shortcut_labels(None, Some(shortcut));
        app.state::<AgentRuntime>().clear_capture_error();
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (app, shortcut);
        Err("Insert shortcuts require Windows.".into())
    }
}

#[tauri::command]
pub fn agent_configure_followup_shortcut(
    app: tauri::AppHandle,
    shortcut: String,
) -> Result<(), String> {
    #[cfg(windows)]
    {
        app.state::<crate::platform::windows::capture::CaptureHotkeys>()
            .configure_followup_shortcut(&shortcut)?;
        app.state::<AgentRuntime>().clear_capture_error();
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (app, shortcut);
        Err("Follow-up shortcuts require Windows.".into())
    }
}

#[tauri::command]
pub fn agent_set_notch_expanded(app: tauri::AppHandle, expanded: bool) {
    #[cfg(windows)]
    {
        app.state::<QuickPreviewOverlay>()
            .set_notch_expanded(expanded);
    }
    #[cfg(not(windows))]
    {
        let _ = (app, expanded);
    }
}

#[cfg(test)]
mod tests {
    #[cfg(windows)]
    use super::super::quick_preview_actions::select_answer_for_quick_insert;
    #[cfg(windows)]
    use super::*;
    #[cfg(windows)]
    use crate::agent::{CaptureSnapshot, ProviderId};
    #[cfg(windows)]
    use std::collections::BTreeMap;

    #[cfg(windows)]
    fn sample_agent_snapshot(status: RunPhase, messages: Vec<ChatMessage>) -> Snapshot {
        Snapshot {
            run_id: 2,
            seq: 1,
            status,
            provider: ProviderId::Codex,
            cwd: String::new(),
            conversation_id: "conv-1".into(),
            thread_id: None,
            model: None,
            thinking_effort: None,
            usage: None,
            rate_limits: Vec::new(),
            messages,
            turn_attachments: BTreeMap::new(),
            continuity: None,
            activity: Vec::new(),
            capture: CaptureSnapshot::default(),
            queued_followup: None,
            pending_permission: None,
            turn_timing: None,
            error: None,
        }
    }

    #[cfg(windows)]
    #[test]
    fn project_quick_preview_snapshot_pairs_multi_turn_prompts_and_answers() {
        let snapshot = sample_agent_snapshot(
            RunPhase::Completed,
            vec![
                ChatMessage {
                    id: "1:user".into(),
                    role: "user".into(),
                    text: "  What is RAII?  ".into(),
                },
                ChatMessage {
                    id: "1:assistant".into(),
                    role: "assistant".into(),
                    text: "**RAII** ties resources to scope.".into(),
                },
                ChatMessage {
                    id: "2:user".into(),
                    role: "user".into(),
                    text: "Give a Rust example".into(),
                },
                ChatMessage {
                    id: "2:assistant".into(),
                    role: "assistant".into(),
                    text: "```rs\nlet _guard = lock.lock();\n```".into(),
                },
            ],
        );

        let projected = project_quick_preview_snapshot(&snapshot).expect("snapshot projects");
        assert_eq!(projected.tone, QuickPreviewTone::Completed);
        assert_eq!(projected.turns.len(), 2);
        assert_eq!(projected.turns[0].prompt, "What is RAII?");
        assert_eq!(
            projected.turns[0].answer_raw,
            "**RAII** ties resources to scope."
        );
        assert_eq!(
            projected.turns[0].answer_body,
            format_preview_body("**RAII** ties resources to scope.")
        );
        assert_eq!(projected.turns[1].prompt, "Give a Rust example");
        assert_eq!(
            projected.turns[1].answer_raw,
            "```rs\nlet _guard = lock.lock();\n```"
        );
        assert_eq!(projected.body, projected.turns[1].answer_body);
    }

    #[cfg(windows)]
    #[test]
    fn select_answer_for_quick_insert_prefers_viewed_turn_when_not_busy() {
        let snapshot = sample_agent_snapshot(
            RunPhase::Completed,
            vec![ChatMessage {
                id: "2:assistant".into(),
                role: "assistant".into(),
                text: "Latest answer".into(),
            }],
        );
        assert_eq!(
            select_answer_for_quick_insert(&snapshot, Some("Earlier turn answer".into())),
            Ok("Earlier turn answer".into())
        );
        assert_eq!(
            select_answer_for_quick_insert(&snapshot, None),
            Ok("Latest answer".into())
        );

        let streaming = sample_agent_snapshot(RunPhase::Streaming, snapshot.messages.clone());
        assert!(
            select_answer_for_quick_insert(&streaming, Some("Earlier turn answer".into())).is_err()
        );
    }
}
