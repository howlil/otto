use super::capture::{MAX_STAGED_TEXT_CHARS, StagedCapturePayload, summarize_selected_text};
use crate::agent::{providers::png_data_url, *};

const MAX_HISTORY_EXCERPT_BYTES: usize = 10_000;

fn format_history_excerpt(
    record: &conversation::ConversationRecord,
    selected_ids: Option<&[String]>,
) -> (String, Vec<String>) {
    let candidates: Vec<&ChatMessage> = match selected_ids {
        Some(ids) if !ids.is_empty() => record
            .messages
            .iter()
            .filter(|message| ids.iter().any(|id| id == &message.id))
            .collect(),
        _ => record
            .messages
            .iter()
            .rev()
            .take(6)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect(),
    };
    let mut chosen = Vec::new();
    let mut kept_ids = Vec::new();
    let mut used_bytes = 0usize;
    for message in candidates.into_iter().rev() {
        let role = if message.role == "user" {
            "User"
        } else {
            "Otto"
        };
        let line = format!("{role}: {}\n", message.text.trim());
        if used_bytes.saturating_add(line.len()) > MAX_HISTORY_EXCERPT_BYTES && !chosen.is_empty() {
            break;
        }
        let clipped = if line.len() > MAX_HISTORY_EXCERPT_BYTES {
            let mut end = MAX_HISTORY_EXCERPT_BYTES;
            while end > 0 && !line.is_char_boundary(end) {
                end -= 1;
            }
            format!("{}…\n", &line[..end])
        } else {
            line
        };
        used_bytes = used_bytes.saturating_add(clipped.len());
        chosen.push(clipped);
        kept_ids.push(message.id.clone());
    }
    chosen.reverse();
    kept_ids.reverse();
    (chosen.join(""), kept_ids)
}

impl AgentRuntime {
    pub fn remove_staged_capture(&self, id: u64) {
        let snapshots = {
            let Ok(mut items) = self.staged_capture.lock() else {
                return;
            };
            items.retain(|item| item.snapshot.id != id);
            items
                .iter()
                .map(|item| item.snapshot.clone())
                .collect::<Vec<_>>()
        };
        self.publish_staged_snapshots(None, snapshots);
    }

    pub fn update_staged_text(
        &self,
        id: u64,
        next_text: String,
    ) -> Result<StagedCaptureSnapshot, String> {
        let trimmed = next_text.trim();
        if trimmed.is_empty() {
            return Err("Context text cannot be empty.".into());
        }
        let bounded: String = trimmed.chars().take(MAX_STAGED_TEXT_CHARS).collect();
        let (updated, snapshots) = {
            let mut items = self
                .staged_capture
                .lock()
                .map_err(|_| "Staged context is unavailable.".to_string())?;
            let Some(item) = items.iter_mut().find(|entry| entry.snapshot.id == id) else {
                return Err("Staged context item was not found.".into());
            };
            match &mut item.payload {
                StagedCapturePayload::SelectedText(body) => {
                    *body = bounded.clone();
                    item.snapshot.label =
                        format!("Selected text · {} chars", bounded.chars().count());
                    item.snapshot.preview = summarize_selected_text(&bounded);
                    item.snapshot.text = Some(bounded);
                }
                StagedCapturePayload::Quote(body) => {
                    *body = bounded.clone();
                    item.snapshot.preview = summarize_selected_text(&bounded);
                    item.snapshot.text = Some(bounded);
                }
                _ => {
                    return Err("Only text context items can be edited.".into());
                }
            }
            let snapshot = item.snapshot.clone();
            let all = items.iter().map(|entry| entry.snapshot.clone()).collect();
            (snapshot, all)
        };
        self.publish_staged_snapshots(None, snapshots);
        Ok(updated)
    }

    pub fn get_staged_image_preview(&self, id: u64) -> Result<String, String> {
        let path = self
            .staged_capture
            .lock()
            .map_err(|_| "Staged context is unavailable.".to_string())?
            .iter()
            .find(|item| item.snapshot.id == id)
            .and_then(|item| match &item.payload {
                StagedCapturePayload::Image(image) => Some(image.path().to_path_buf()),
                _ => None,
            })
            .ok_or("Staged image is no longer available.")?;
        png_data_url(&path)
    }

    pub fn stage_quote(
        &self,
        text: String,
        label: Option<String>,
    ) -> Result<StagedCaptureSnapshot, String> {
        self.ensure_not_restricted()?;
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err("Select text to quote first.".into());
        }
        let bounded: String = trimmed.chars().take(MAX_STAGED_TEXT_CHARS).collect();
        let display_label = label
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or("Quoted excerpt")
            .chars()
            .take(48)
            .collect::<String>();
        let preview = summarize_selected_text(&bounded);
        Ok(self.install_staged_item(
            None,
            StagedCaptureSnapshot {
                id: 0,
                kind: "quote".into(),
                source: "transcript".into(),
                label: display_label,
                preview,
                text: Some(bounded.clone()),
                thumbnail_data_url: None,
                conversation_id: None,
                selected_message_ids: Vec::new(),
            },
            StagedCapturePayload::Quote(bounded),
        ))
    }

    pub fn stage_history_context(
        &self,
        conversation_id: String,
        selected_message_ids: Option<Vec<String>>,
    ) -> Result<StagedCaptureSnapshot, String> {
        self.ensure_not_restricted()?;
        let record = self.conversation.history.open(&conversation_id)?;
        let (excerpt, kept_ids) = format_history_excerpt(&record, selected_message_ids.as_deref());
        if excerpt.trim().is_empty() {
            return Err("Selected conversation has no messages to attach.".into());
        }
        let turn_count = kept_ids.len();
        let label = record.title.chars().take(48).collect::<String>();
        let preview = format!(
            "{turn_count} {} · {}",
            if turn_count == 1 {
                "message"
            } else {
                "messages"
            },
            summarize_selected_text(&excerpt)
        );
        Ok(self.install_staged_item(
            None,
            StagedCaptureSnapshot {
                id: 0,
                kind: "history".into(),
                source: "history".into(),
                label,
                preview,
                text: Some(excerpt.clone()),
                thumbnail_data_url: None,
                conversation_id: Some(record.id.clone()),
                selected_message_ids: kept_ids,
            },
            StagedCapturePayload::HistoryRef {
                conversation_id: record.id,
                title: record.title,
                excerpt,
            },
        ))
    }
}
