use super::{
    capture::{StagedCapturePayload, summarize_selected_text},
    owner::SessionTurnContext,
    prompt::{
        AssistantGuidance, compose_guidance_prompt, contextual_prompt_with_ram_context,
        selected_text_prompt,
    },
};
use crate::agent::{
    AgentRuntime, CapturedImage, ChatMessage, ContextContinuity, MessageAttachmentSummary,
};
use std::collections::HashMap;

pub(super) struct ResolvedTurnInputs {
    pub(super) consume_staged: bool,
    pub(super) has_image: bool,
    pub(super) effective_selected_text: Option<String>,
    pub(super) effective_extra_context: Option<String>,
    pub(super) attachments: Vec<MessageAttachmentSummary>,
}

fn format_extra_blocks(quotes: &[String], histories: &[(String, String)]) -> Option<String> {
    let mut sections = Vec::new();
    for quote in quotes {
        sections.push(format!("<quoted_excerpt>\n{quote}\n</quoted_excerpt>"));
    }
    for (title, excerpt) in histories {
        sections.push(format!(
            "<past_conversation title=\"{}\">\n{excerpt}\n</past_conversation>",
            title.replace('"', "'")
        ));
    }
    (!sections.is_empty()).then(|| sections.join("\n\n"))
}

pub(super) fn resolve_turn_inputs(
    runtime: &AgentRuntime,
    capture: &Option<CapturedImage>,
    selected_text: Option<String>,
    extra_context: Option<String>,
    mut attachments: Vec<MessageAttachmentSummary>,
    consume_staged: bool,
) -> ResolvedTurnInputs {
    let should_consume = consume_staged && capture.is_none() && selected_text.is_none();
    let staged_items = if should_consume {
        runtime.peek_staged_artifacts()
    } else {
        Vec::new()
    };
    let mut has_image = capture.is_some();
    let mut selected_parts = Vec::new();
    if let Some(direct_text) = selected_text {
        selected_parts.push(direct_text);
    }
    let mut quotes = Vec::new();
    let mut histories = Vec::new();
    let mut staged_attachments = Vec::new();

    for artifact in &staged_items {
        staged_attachments.push(MessageAttachmentSummary {
            kind: artifact.snapshot.kind.clone(),
            label: artifact.snapshot.label.clone(),
            preview: artifact.snapshot.preview.clone(),
            ephemeral: artifact.snapshot.kind != "history",
        });
        match &artifact.payload {
            StagedCapturePayload::Image(_) => has_image = true,
            StagedCapturePayload::SelectedText(body) => selected_parts.push(body.clone()),
            StagedCapturePayload::Quote(body) => quotes.push(body.clone()),
            StagedCapturePayload::HistoryRef { title, excerpt, .. } => {
                histories.push((title.clone(), excerpt.clone()));
            }
        }
    }

    let effective_selected_text = (!selected_parts.is_empty()).then(|| selected_parts.join("\n\n"));
    let staged_extra = format_extra_blocks(&quotes, &histories);
    let effective_extra_context = match (extra_context, staged_extra) {
        (Some(a), Some(b)) => Some(format!("{a}\n\n{b}")),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    };

    if attachments.is_empty() {
        if !staged_attachments.is_empty() {
            attachments = staged_attachments;
        } else if let Some(selected_snippet) = effective_selected_text.as_deref() {
            attachments.push(MessageAttachmentSummary {
                kind: "selectedText".into(),
                label: format!("Selected text · {} chars", selected_snippet.chars().count()),
                preview: summarize_selected_text(selected_snippet),
                ephemeral: true,
            });
        } else if capture.is_some() {
            attachments.push(MessageAttachmentSummary {
                kind: "image".into(),
                label: "Captured image".into(),
                preview: "Session image".into(),
                ephemeral: true,
            });
        }
    }

    ResolvedTurnInputs {
        consume_staged: should_consume && !staged_items.is_empty(),
        has_image,
        effective_selected_text,
        effective_extra_context,
        attachments,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn build_provider_turn_prompt(
    text: &str,
    prior_messages: &[ChatMessage],
    ram_selected_texts: &HashMap<String, String>,
    effective_selected_text: Option<&str>,
    effective_extra_context: Option<&str>,
    provider_has_context: bool,
    guidance: &AssistantGuidance,
    include_guidance: bool,
) -> (String, Option<ContextContinuity>) {
    let prompt_with_extra = match effective_extra_context {
        Some(extra) if !extra.trim().is_empty() => {
            format!("Referenced context:\n{extra}\n\nUser request:\n{text}")
        }
        _ => text.to_owned(),
    };
    let (base_text, continuity) = if provider_has_context {
        let total = prior_messages.len();
        (
            prompt_with_extra,
            (total > 0).then(|| ContextContinuity {
                mode: "native".into(),
                included_messages: total,
                total_messages: total,
            }),
        )
    } else {
        let (reconstructed, included) = contextual_prompt_with_ram_context(
            prior_messages,
            ram_selected_texts,
            &prompt_with_extra,
        );
        let total = prior_messages.len();
        (
            reconstructed,
            (total > 0).then(|| ContextContinuity {
                mode: "reconstructed".into(),
                included_messages: included,
                total_messages: total,
            }),
        )
    };
    let with_selected = effective_selected_text
        .map(|selected| selected_text_prompt(&base_text, selected))
        .unwrap_or(base_text);
    (
        compose_guidance_prompt(&with_selected, guidance, include_guidance),
        continuity,
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn commit_turn_context(
    runtime: &AgentRuntime,
    run_id: u64,
    text: &str,
    truncate_messages_to: Option<usize>,
    capture: Option<CapturedImage>,
    consume_staged: bool,
    effective_selected_text: Option<String>,
    effective_extra_context: Option<String>,
    attachments: Vec<MessageAttachmentSummary>,
) -> Option<CapturedImage> {
    let staged_image = if consume_staged {
        runtime
            .take_staged_artifacts()
            .into_iter()
            .find_map(|artifact| match artifact.payload {
                StagedCapturePayload::Image(image) => Some(image),
                _ => None,
            })
    } else {
        None
    };
    let capture = capture.or(staged_image);
    let user_message_id = format!("{run_id}:user");
    runtime.record_turn_context(
        user_message_id,
        SessionTurnContext {
            image: capture.clone(),
            selected_text: effective_selected_text,
            extra_context: effective_extra_context,
            attachments: attachments.clone(),
        },
    );
    runtime.stage_prompt_and_persist_async(run_id, text, truncate_messages_to, attachments);
    capture
}
