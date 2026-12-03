use super::cache::CacheHit;
use super::prompt::{AssistantGuidance, validate_prompt};
use super::selection::SessionReuse;
use super::selection::validate_runtime_options;
use super::session::close_owned_transport;
use super::turn_context::{build_provider_turn_prompt, commit_turn_context, resolve_turn_inputs};
use crate::agent::error::AgentError;
use crate::agent::*;
use std::{sync::atomic::Ordering, time::Duration};

pub(super) struct TurnRequest {
    pub text: String,
    pub cwd: String,
    pub provider: String,
    pub selection: ModelSelection,
    pub capture: Option<CapturedImage>,
    pub selected_text: Option<String>,
    pub extra_context: Option<String>,
    pub attachments: Vec<MessageAttachmentSummary>,
    pub guidance: AssistantGuidance,
    pub truncate_messages_to: Option<usize>,
    pub consume_staged: bool,
}

struct StartingTurn<'a> {
    run_id: u64,
    provider: ProviderId,
    cwd: &'a std::path::Path,
    capture_origin: bool,
    provider_has_context: bool,
    continuity: Option<ContextContinuity>,
    model: Option<String>,
    thinking_effort: Option<String>,
    rate_limits: Vec<ProviderRateLimit>,
}

impl AgentRuntime {
    fn begin_starting_state(&self, start: StartingTurn<'_>) {
        mutate(&self.updates, |s| {
            s.run_id = start.run_id;
            s.status = RunPhase::Starting;
            s.activity.clear();
            s.provider = start.provider;
            s.capture.phase = if start.capture_origin {
                "analyzing"
            } else {
                "idle"
            }
            .into();
            s.capture.error = None;
            s.error = None;
            s.cwd = start.cwd.to_string_lossy().into_owned();
            if !start.provider_has_context {
                s.thread_id = None;
            }
            s.continuity = start.continuity;
            s.model = start.model;
            s.thinking_effort = start.thinking_effort;
            s.usage = None;
            if !start.rate_limits.is_empty() {
                s.rate_limits = start.rate_limits;
            }
            s.turn_timing = Some(TurnTiming {
                run_id: start.run_id,
                started_at_ms: now_millis(),
                first_token_ms: None,
                total_ms: None,
            });
        });
    }

    pub(crate) fn fail_starting_run<T>(
        &self,
        run_id: u64,
        error: &AgentError,
    ) -> Result<T, String> {
        let marker_failed = self
            .recovery
            .as_ref()
            .is_some_and(|marker| marker.clear_if(run_id).is_err());
        let message = append_notice(&error.to_string(), marker_failed);
        mutate(&self.updates, |state| {
            if state.run_id == run_id && state.status == RunPhase::Starting {
                state.status = RunPhase::Failed;
                state.error = Some(message.clone());
                let staged = state.capture.staged.take();
                let staged_items = std::mem::take(&mut state.capture.staged_items);
                state.capture = CaptureSnapshot {
                    staged,
                    staged_items,
                    ..CaptureSnapshot::default()
                };
            }
        });
        Err(message)
    }

    pub(super) async fn ask_with_context(
        &self,
        request: TurnRequest,
    ) -> Result<AcceptedRun, String> {
        self.ensure_not_restricted()?;
        let TurnRequest {
            text,
            cwd,
            provider,
            selection,
            capture,
            selected_text,
            extra_context,
            attachments,
            guidance,
            truncate_messages_to,
            consume_staged,
        } = request;
        let ModelSelection {
            model,
            thinking_effort,
        } = selection;
        let text = validate_prompt(&text)?;
        let selected = ProviderId::parse(&provider).ok_or("Selected provider is unavailable.")?;
        let inputs = resolve_turn_inputs(
            self,
            &capture,
            selected_text,
            extra_context,
            attachments,
            consume_staged,
        );
        let should_consume_staged = inputs.consume_staged;
        let has_image = inputs.has_image;
        let effective_selected_text = inputs.effective_selected_text;
        let effective_extra_context = inputs.effective_extra_context;
        let attachments = inputs.attachments;
        selected.validate(has_image)?;
        let capture_origin = has_image || effective_selected_text.is_some();
        let cwd = std::fs::canonicalize(resolve_workspace_path(&cwd))
            .map_err(|_| "Working folder does not exist.".to_string())?;
        if !cwd.is_dir() {
            return Err("Working context must be a folder.".into());
        }
        let mut guard = self.control.lock().await;
        let current = self.snapshot();
        if matches!(
            current.status,
            RunPhase::Starting | RunPhase::Streaming | RunPhase::Stopping
        ) {
            return Err("An answer is already running.".into());
        }
        if current.capture.phase != "idle" && !capture_origin {
            return Err(
                "Finish or cancel the current screen capture before asking a question.".into(),
            );
        }
        if capture_origin && !matches!(current.capture.phase.as_str(), "idle" | "submitting") {
            return Err("The screen capture is no longer ready to submit.".into());
        }
        if current.provider != selected {
            return Err(
                "Select the provider in Agent Settings before requesting an answer.".into(),
            );
        }
        if guard.as_ref().is_some_and(|tx| !tx.is_closed())
            && std::path::Path::new(&current.cwd) != cwd.as_path()
        {
            if current.thread_id.is_none() && current.messages.is_empty() {
                if let Some(sender) = guard.take() {
                    let _ = close_owned_transport(&sender, Duration::from_secs(2)).await;
                }
            } else {
                return Err(
                    "Working context is fixed for this conversation. Restart Otto to change it."
                        .into(),
                );
            }
        }
        if current.status == RunPhase::Completed {
            self.persist_current_snapshot(false).map_err(String::from)?;
        }

        if truncate_messages_to.is_some_and(|index| index > current.messages.len()) {
            return Err("Selected prompt is no longer in this conversation.".into());
        }
        let ephemeral = effective_selected_text.is_some();
        let force_reset = ephemeral || truncate_messages_to.is_some();
        if force_reset && let Some(sender) = guard.as_ref().filter(|tx| !tx.is_closed()) {
            close_owned_transport(sender, Duration::from_secs(5)).await?;
            *guard = None;
        }
        if truncate_messages_to.is_some() {
            self.clear_session_guidance();
        }
        let provider_has_context = !force_reset
            && guard.as_ref().is_some_and(|sender| !sender.is_closed())
            && current.thread_id.is_some();
        let reusable_followup = !force_reset
            && guard.as_ref().is_some_and(|sender| !sender.is_closed())
            && selected.can_reuse_without_probe(&SessionReuse::for_turn(
                &current,
                &cwd,
                model.as_deref(),
                thinking_effort.as_deref(),
                has_image,
            ));
        let include_guidance = self.should_include_guidance(&guidance, provider_has_context);
        let prior_messages = truncate_messages_to
            .map(|index| &current.messages[..index])
            .unwrap_or(&current.messages);
        let ram_selected_texts = self.session_selected_texts();
        let (provider_text, continuity) = build_provider_turn_prompt(
            &text,
            prior_messages,
            &ram_selected_texts,
            effective_selected_text.as_deref(),
            effective_extra_context.as_deref(),
            provider_has_context,
            &guidance,
            include_guidance,
        );
        let cached_fast_readiness = if reusable_followup {
            None
        } else {
            match self.cached_readiness_for(selected, model.as_deref()) {
                CacheHit::Fresh(ready) | CacheHit::Stale(ready) => Some(ready),
                CacheHit::Miss => None,
            }
        };
        let reserved_run_id = if reusable_followup {
            None
        } else if let Some(readiness) = cached_fast_readiness {
            if has_image && !readiness.image_input {
                return Err("The selected provider model cannot accept an image.".into());
            }
            validate_runtime_options(&readiness, model.as_deref(), thinking_effort.as_deref())?;
            let run_id = self.next_run_id.fetch_add(1, Ordering::Relaxed) + 1;
            if let Some(marker) = &self.recovery {
                marker.mark(run_id)?;
            }
            if selected.capabilities().pending_model_selection {
                *self.selected_runtime.lock().unwrap() = ModelSelection {
                    model: model.clone(),
                    thinking_effort: thinking_effort.clone(),
                };
            }
            self.begin_starting_state(StartingTurn {
                run_id,
                provider: selected,
                cwd: &cwd,
                capture_origin,
                provider_has_context,
                continuity: continuity.clone(),
                model: model.clone(),
                thinking_effort: thinking_effort.clone(),
                rate_limits: readiness.rate_limits,
            });
            self.schedule_rate_limits_refresh(selected, cwd.clone());
            Some(run_id)
        } else {
            let run_id = self.next_run_id.fetch_add(1, Ordering::Relaxed) + 1;
            if let Some(marker) = &self.recovery {
                marker.mark(run_id)?;
            }
            let cancelled = self.begin_run_readiness()?;
            self.begin_starting_state(StartingTurn {
                run_id,
                provider: selected,
                cwd: &cwd,
                capture_origin,
                provider_has_context,
                continuity: continuity.clone(),
                model: model.clone(),
                thinking_effort: thinking_effort.clone(),
                rate_limits: Vec::new(),
            });
            drop(guard);
            let requested_cwd = cwd.to_string_lossy().into_owned();
            let readiness = tokio::select! {
                _ = cancelled => Err(AgentError::cancelled("Readiness probe cancelled.")),
                readiness = self.provider_readiness_for(
                    selected.as_str(),
                    Some(&requested_cwd),
                    model.as_deref(),
                ) => Ok(readiness),
            };
            guard = self.control.lock().await;
            self.finish_run_readiness();
            let latest = self.snapshot();
            if latest.run_id != run_id || latest.status != RunPhase::Starting {
                return Err("Agent readiness was stopped or superseded.".into());
            }
            let readiness = match readiness {
                Ok(readiness) => readiness,
                Err(error) => {
                    return self.fail_starting_run(run_id, &error);
                }
            };
            if readiness.status != "ready" {
                return self.fail_starting_run(
                    run_id,
                    &AgentError::readiness_failed(format!(
                        "{} {}",
                        readiness.message, readiness.recovery
                    )),
                );
            }
            if has_image && !readiness.image_input {
                return self.fail_starting_run(
                    run_id,
                    &AgentError::invalid_request(
                        "The selected provider model cannot accept an image.",
                    ),
                );
            }
            if let Err(error) =
                validate_runtime_options(&readiness, model.as_deref(), thinking_effort.as_deref())
            {
                return self.fail_starting_run(run_id, &AgentError::invalid_request(error));
            }
            if selected.capabilities().pending_model_selection {
                *self.selected_runtime.lock().unwrap() = ModelSelection {
                    model: model.clone(),
                    thinking_effort: thinking_effort.clone(),
                };
            }
            if !readiness.rate_limits.is_empty() {
                let rate_limits = readiness.rate_limits;
                mutate(&self.updates, |state| {
                    if state.run_id == run_id {
                        state.rate_limits = rate_limits;
                    }
                });
            }
            Some(run_id)
        };
        if let Some(sender) = guard.as_ref().filter(|tx| !tx.is_closed()) {
            let run_id = reserved_run_id
                .unwrap_or_else(|| self.next_run_id.fetch_add(1, Ordering::Relaxed) + 1);
            let fail = |reason: &str| {
                if reserved_run_id.is_some() {
                    self.fail_starting_run(run_id, &AgentError::invalid_request(reason))
                } else {
                    Err(reason.to_owned())
                }
            };
            if std::path::Path::new(&current.cwd) != cwd.as_path() {
                return fail(
                    "Working context is fixed for this conversation. Restart Otto to change it.",
                );
            }
            if current.provider != selected {
                return fail("Provider is fixed for the conversation. Start a new session.");
            }
            let Ok(permit) = sender.try_reserve() else {
                return fail("Agent provider is busy. Try again.");
            };
            if reserved_run_id.is_none()
                && let Some(marker) = &self.recovery
            {
                marker.mark(run_id)?;
            }
            if selected.capabilities().pending_model_selection {
                *self.selected_runtime.lock().unwrap() = ModelSelection {
                    model: model.clone(),
                    thinking_effort: thinking_effort.clone(),
                };
            }
            mutate(&self.updates, |s| {
                s.run_id = run_id;
                s.status = RunPhase::Starting;
                s.activity.clear();
                s.capture.phase = if capture_origin { "analyzing" } else { "idle" }.into();
                s.capture.error = None;
                s.error = None;
                s.model = model.clone();
                s.thinking_effort = thinking_effort.clone();
                s.continuity = continuity.clone();
                s.usage = None;
                if reserved_run_id.is_none() {
                    s.turn_timing = Some(TurnTiming {
                        run_id,
                        started_at_ms: now_millis(),
                        first_token_ms: None,
                        total_ms: None,
                    });
                }
            });
            let capture = commit_turn_context(
                self,
                run_id,
                &text,
                truncate_messages_to,
                capture,
                should_consume_staged,
                effective_selected_text,
                effective_extra_context,
                attachments,
            );
            permit.send(Control::Ask {
                text: provider_text,
                display_text: text,
                cwd,
                run_id,
                model,
                thinking_effort,
                capture,
            });
            self.record_session_guidance(&guidance, ephemeral);
            return Ok(AcceptedRun { run_id });
        }
        let run_id = reserved_run_id.ok_or("Agent run reservation is missing.")?;
        let capture = commit_turn_context(
            self,
            run_id,
            &text,
            truncate_messages_to,
            capture,
            should_consume_staged,
            effective_selected_text,
            effective_extra_context,
            attachments,
        );
        let initial = Control::Ask {
            text: provider_text,
            display_text: text,
            cwd,
            run_id,
            model,
            thinking_effort,
            capture,
        };
        let (tx, task) =
            super::session::spawn_provider_run(selected, self.updates.clone(), initial, ephemeral);
        *guard = Some(tx);
        *self.provider_task.lock().await = Some(task);
        self.record_session_guidance(&guidance, ephemeral);
        Ok(AcceptedRun { run_id })
    }
}

fn append_notice(message: &str, marker_failed: bool) -> String {
    if marker_failed {
        format!("{message} {MARKER_CLEAR_NOTICE}")
    } else {
        message.to_owned()
    }
}

#[cfg(test)]
pub(crate) use super::recovery::persist_terminal_outcome;
