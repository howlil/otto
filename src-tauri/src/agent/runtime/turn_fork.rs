use super::{
    owner::SessionTurnContext,
    prompt::validate_prompt,
    run::TurnRequest,
    session::close_owned_transport,
    turn_controls::{TurnOptions, ensure_turn_editable},
};
use crate::agent::{
    AcceptedRun, AgentRuntime, ContextContinuity, MessageAttachmentSummary, ModelSelection,
    ProviderId, RunPhase, model::default_workspace_path, mutate,
};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    time::Duration,
};

const CONTINUE_STOPPED_PROMPT: &str =
    "Continue directly from where you stopped without repeating earlier text.";

impl AgentRuntime {
    pub async fn fork_and_edit_turn(
        &self,
        message_id: String,
        text: String,
        options: TurnOptions,
    ) -> Result<AcceptedRun, String> {
        self.ensure_not_restricted()?;
        let TurnOptions {
            provider,
            model,
            thinking_effort,
            mode,
            profile,
        } = options;
        let text = validate_prompt(&text)?;
        let guidance = self.resolve_guidance(mode, profile)?;
        let selected = ProviderId::parse(&provider).ok_or("Selected provider is unavailable.")?;
        ensure_turn_editable(&self.snapshot())?;
        let (target_idx, prior_ctx) = self.prepare_fork_branch(&message_id, selected).await?;
        self.ask_with_context(TurnRequest {
            text,
            cwd: default_workspace_path().to_string_lossy().into_owned(),
            provider,
            selection: ModelSelection {
                model,
                thinking_effort,
            },
            capture: prior_ctx.image,
            selected_text: prior_ctx.selected_text,
            extra_context: prior_ctx.extra_context,
            attachments: prior_ctx.attachments,
            guidance,
            truncate_messages_to: Some(target_idx),
            consume_staged: false,
        })
        .await
    }

    pub async fn continue_stopped_turn(&self, options: TurnOptions) -> Result<AcceptedRun, String> {
        let TurnOptions {
            provider,
            model,
            thinking_effort,
            mode,
            profile,
        } = options;
        let guidance = self.resolve_guidance(mode, profile)?;
        let current = self.snapshot();
        ensure_turn_editable(&current)?;
        let has_partial_answer = current.status == RunPhase::Stopped
            && current.messages.last().is_some_and(|message| {
                message.role == "assistant" && !message.text.trim().is_empty()
            });
        if !has_partial_answer {
            return Err("Only a stopped partial answer can be continued.".into());
        }
        self.ask_with_context(TurnRequest {
            text: CONTINUE_STOPPED_PROMPT.into(),
            cwd: default_workspace_path().to_string_lossy().into_owned(),
            provider,
            selection: ModelSelection {
                model,
                thinking_effort,
            },
            capture: None,
            selected_text: None,
            extra_context: None,
            attachments: Vec::new(),
            guidance,
            truncate_messages_to: None,
            consume_staged: false,
        })
        .await
    }

    async fn prepare_fork_branch(
        &self,
        message_id: &str,
        selected: ProviderId,
    ) -> Result<(usize, SessionTurnContext), String> {
        let mut guard = self.control.lock().await;
        let current = self.snapshot();
        ensure_turn_editable(&current)?;
        if current.provider != selected {
            return Err(
                "Select the provider in Agent Settings before requesting an answer.".into(),
            );
        }
        let target_idx = current
            .messages
            .iter()
            .position(|message| message.id == message_id && message.role == "user")
            .ok_or("Selected prompt is no longer in this conversation.")?;
        let prior_ctx = self.turn_context_for(message_id).unwrap_or_default();
        selected.validate(prior_ctx.image.is_some())?;
        let kept_messages = current.messages[..target_idx].to_vec();
        let kept_ids: HashSet<String> = kept_messages
            .iter()
            .map(|message| message.id.clone())
            .collect();
        let kept_attachments: BTreeMap<String, Vec<MessageAttachmentSummary>> = current
            .turn_attachments
            .iter()
            .filter(|(id, _)| kept_ids.contains(*id))
            .map(|(id, items)| (id.clone(), items.clone()))
            .collect();
        let kept_contexts: HashMap<String, SessionTurnContext> = self
            .session_turn_contexts
            .lock()
            .map(|map| {
                map.iter()
                    .filter(|(id, _)| kept_ids.contains(*id))
                    .map(|(id, ctx)| (id.clone(), ctx.clone()))
                    .collect()
            })
            .unwrap_or_default();
        self.persist_current_snapshot(current.status != RunPhase::Completed)?;
        if let Some(sender) = guard.as_ref().filter(|tx| !tx.is_closed()) {
            close_owned_transport(sender, Duration::from_secs(5)).await?;
        }
        *guard = None;
        let next_conversation_id = crate::agent::conversation::new_id();
        {
            let mut active_id = self
                .conversation
                .id
                .lock()
                .map_err(|_| "Conversation history is unavailable.".to_string())?;
            *active_id = next_conversation_id.clone();
        }
        self.clear_session_guidance();
        self.drop_queued_followup();
        if let Ok(mut contexts) = self.session_turn_contexts.lock() {
            *contexts = kept_contexts;
        }
        let kept_count = kept_messages.len();
        let continuity = (kept_count > 0).then(|| ContextContinuity {
            mode: "reconstructed".into(),
            included_messages: kept_count.min(12),
            total_messages: kept_count,
        });
        mutate(&self.updates, |state| {
            state.conversation_id = next_conversation_id;
            state.thread_id = None;
            state.usage = None;
            state.messages = kept_messages;
            state.turn_attachments = kept_attachments;
            state.continuity = continuity;
            state.activity.clear();
            state.queued_followup = None;
            state.pending_permission = None;
            state.turn_timing = None;
            state.error = None;
            if state.capture.phase == "failed" {
                state.capture.phase = "idle".into();
                state.capture.error = None;
            }
            state.status = RunPhase::Idle;
        });
        Ok((target_idx, prior_ctx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::{ChatMessage, PendingPermissionSnapshot, UsageSnapshot};

    fn test_options(provider: ProviderId) -> TurnOptions {
        TurnOptions {
            provider: provider.as_str().into(),
            model: None,
            thinking_effort: None,
            mode: None,
            profile: None,
        }
    }

    fn seed_two_turn_conversation(runtime: &AgentRuntime, status: RunPhase) {
        mutate(&runtime.updates, |state| {
            state.status = status;
            state.thread_id = Some("native-thread-1".into());
            state.usage = Some(UsageSnapshot {
                context_tokens: Some(150),
                session_tokens: 150,
                input_tokens: 100,
                cached_input_tokens: 0,
                output_tokens: 50,
                reasoning_output_tokens: None,
                model_context_window: Some(128_000),
            });
            state.messages = vec![
                ChatMessage {
                    id: "1:user".into(),
                    role: "user".into(),
                    text: "First prompt".into(),
                },
                ChatMessage {
                    id: "1:assistant".into(),
                    role: "assistant".into(),
                    text: "First answer".into(),
                },
                ChatMessage {
                    id: "2:user".into(),
                    role: "user".into(),
                    text: "Second prompt".into(),
                },
                ChatMessage {
                    id: "2:assistant".into(),
                    role: "assistant".into(),
                    text: "Second answer".into(),
                },
            ];
            state.turn_attachments.insert(
                "1:user".into(),
                vec![MessageAttachmentSummary {
                    kind: "selectedText".into(),
                    label: "Selected text".into(),
                    preview: "first excerpt".into(),
                    ephemeral: true,
                }],
            );
            state.turn_attachments.insert(
                "2:user".into(),
                vec![MessageAttachmentSummary {
                    kind: "selectedText".into(),
                    label: "Later text".into(),
                    preview: "second excerpt".into(),
                    ephemeral: true,
                }],
            );
            state.queued_followup = Some("Pending followup".into());
            state.pending_permission = Some(PendingPermissionSnapshot {
                request_id: "perm-1".into(),
                run_id: 2,
                engine: "Codex".into(),
                title: "Command".into(),
                summary: "echo hi".into(),
            });
        });
        runtime.record_turn_context(
            "1:user".into(),
            SessionTurnContext {
                selected_text: Some("first selected".into()),
                ..SessionTurnContext::default()
            },
        );
        runtime.record_turn_context(
            "2:user".into(),
            SessionTurnContext {
                selected_text: Some("second selected".into()),
                ..SessionTurnContext::default()
            },
        );
    }

    #[tokio::test]
    async fn fork_and_edit_turn_rejects_unknown_non_user_or_active_run() {
        let runtime = AgentRuntime::new();
        let provider = runtime.snapshot().provider;
        seed_two_turn_conversation(&runtime, RunPhase::Completed);

        let missing = runtime
            .fork_and_edit_turn("99:user".into(), "Edited".into(), test_options(provider))
            .await;
        assert_eq!(
            missing.err().as_deref(),
            Some("Selected prompt is no longer in this conversation.")
        );

        let assistant = runtime
            .fork_and_edit_turn(
                "1:assistant".into(),
                "Edited".into(),
                test_options(provider),
            )
            .await;
        assert_eq!(
            assistant.err().as_deref(),
            Some("Selected prompt is no longer in this conversation.")
        );

        mutate(&runtime.updates, |state| {
            state.status = RunPhase::Streaming;
        });
        let active = runtime
            .fork_and_edit_turn("1:user".into(), "Edited".into(), test_options(provider))
            .await;
        assert_eq!(
            active.err().as_deref(),
            Some("An answer is already running.")
        );
    }

    #[tokio::test]
    async fn prepare_fork_branch_persists_original_and_preserves_prior_turn_context() {
        let root = std::env::temp_dir().join(format!(
            "otto-fork-branch-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let runtime = AgentRuntime::persistent_with_history(
            root.join("marker"),
            root.join("conversations.json"),
        );
        let provider = runtime.snapshot().provider;
        let original_id = runtime.snapshot().conversation_id;
        seed_two_turn_conversation(&runtime, RunPhase::Completed);

        let (target_idx, prior_ctx) = runtime
            .prepare_fork_branch("2:user", provider)
            .await
            .expect("fork branch should prepare cleanly");

        assert_eq!(target_idx, 2);
        assert_eq!(prior_ctx.selected_text.as_deref(), Some("second selected"));

        let saved_original = runtime
            .conversation
            .history
            .open(&original_id)
            .expect("original conversation should be saved untouched in history");
        assert_eq!(saved_original.messages.len(), 4);
        assert_eq!(saved_original.messages[3].text, "Second answer");

        let forked = runtime.snapshot();
        assert_ne!(forked.conversation_id, original_id);
        assert!(forked.thread_id.is_none());
        assert!(forked.usage.is_none());
        assert!(forked.queued_followup.is_none());
        assert!(forked.pending_permission.is_none());
        assert_eq!(forked.messages.len(), 2);
        assert_eq!(forked.messages[0].id, "1:user");
        assert_eq!(forked.messages[1].id, "1:assistant");
        assert!(forked.turn_attachments.contains_key("1:user"));
        assert!(!forked.turn_attachments.contains_key("2:user"));
        assert_eq!(
            forked.continuity.as_ref().map(|item| item.mode.as_str()),
            Some("reconstructed")
        );
        assert_eq!(
            runtime
                .turn_context_for("1:user")
                .and_then(|ctx| ctx.selected_text)
                .as_deref(),
            Some("first selected")
        );
        assert!(runtime.turn_context_for("2:user").is_none());
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn prepare_fork_branch_at_first_turn_clears_continuity() {
        let runtime = AgentRuntime::new();
        let provider = runtime.snapshot().provider;
        seed_two_turn_conversation(&runtime, RunPhase::Completed);

        let (target_idx, prior_ctx) = runtime
            .prepare_fork_branch("1:user", provider)
            .await
            .expect("fork at first turn should succeed");

        assert_eq!(target_idx, 0);
        assert_eq!(prior_ctx.selected_text.as_deref(), Some("first selected"));
        let forked = runtime.snapshot();
        assert!(forked.messages.is_empty());
        assert!(forked.turn_attachments.is_empty());
        assert!(forked.continuity.is_none());
        assert!(runtime.turn_context_for("1:user").is_none());
    }

    #[tokio::test]
    async fn continue_stopped_turn_rejects_non_stopped_or_empty_partial() {
        let runtime = AgentRuntime::new();
        let provider = runtime.snapshot().provider;

        let idle = runtime.continue_stopped_turn(test_options(provider)).await;
        assert_eq!(
            idle.err().as_deref(),
            Some("Only a stopped partial answer can be continued.")
        );

        mutate(&runtime.updates, |state| {
            state.status = RunPhase::Completed;
            state.messages = vec![
                ChatMessage {
                    id: "1:user".into(),
                    role: "user".into(),
                    text: "Question".into(),
                },
                ChatMessage {
                    id: "1:assistant".into(),
                    role: "assistant".into(),
                    text: "Done".into(),
                },
            ];
        });
        let completed = runtime.continue_stopped_turn(test_options(provider)).await;
        assert_eq!(
            completed.err().as_deref(),
            Some("Only a stopped partial answer can be continued.")
        );

        mutate(&runtime.updates, |state| {
            state.status = RunPhase::Stopped;
            state.messages = vec![
                ChatMessage {
                    id: "1:user".into(),
                    role: "user".into(),
                    text: "Question".into(),
                },
                ChatMessage {
                    id: "1:assistant".into(),
                    role: "assistant".into(),
                    text: "   \n ".into(),
                },
            ];
        });
        let empty_partial = runtime.continue_stopped_turn(test_options(provider)).await;
        assert_eq!(
            empty_partial.err().as_deref(),
            Some("Only a stopped partial answer can be continued.")
        );

        mutate(&runtime.updates, |state| {
            state.status = RunPhase::Stopped;
            state.messages = vec![ChatMessage {
                id: "1:user".into(),
                role: "user".into(),
                text: "Question".into(),
            }];
        });
        let user_last = runtime.continue_stopped_turn(test_options(provider)).await;
        assert_eq!(
            user_last.err().as_deref(),
            Some("Only a stopped partial answer can be continued.")
        );
    }
}
