use crate::agent::{
    providers::{png_thumbnail_and_size, stage_base64_png},
    *,
};
use std::sync::atomic::Ordering;

pub(crate) const DEFAULT_IMAGE_CAPTURE_PROMPT: &str =
    "Explain what is shown in this image and help me understand or solve any question in it.";
pub(crate) const DEFAULT_TEXT_CAPTURE_PROMPT: &str =
    "Explain and answer the clearest question or task in the selected text.";
const MAX_TEXT_PREVIEW_CHARS: usize = 120;
const MAX_STAGED_ITEMS: usize = 4;
pub(super) const MAX_STAGED_TEXT_CHARS: usize = 12_000;

#[derive(Clone)]
pub(crate) enum StagedCapturePayload {
    Image(CapturedImage),
    SelectedText(String),
    Quote(String),
    HistoryRef {
        conversation_id: String,
        title: String,
        excerpt: String,
    },
}

#[derive(Clone)]
pub(crate) struct StagedCaptureArtifact {
    pub snapshot: StagedCaptureSnapshot,
    pub payload: StagedCapturePayload,
}

pub(crate) fn summarize_selected_text(text: &str) -> String {
    let mut collapsed = String::new();
    let mut last_space = true;
    for ch in text.chars() {
        if ch.is_whitespace() {
            if !last_space {
                collapsed.push(' ');
                last_space = true;
            }
        } else if !ch.is_control() {
            collapsed.push(ch);
            last_space = false;
        }
        if collapsed.chars().count() >= MAX_TEXT_PREVIEW_CHARS {
            break;
        }
    }
    let trimmed = collapsed.trim();
    if text.chars().count() > MAX_TEXT_PREVIEW_CHARS {
        format!("{trimmed}…")
    } else {
        trimmed.to_owned()
    }
}

pub(crate) fn visual_source_label(source: &str) -> &'static str {
    match source {
        "region" => "Area snip",
        "scrollingWindow" => "Scrolling capture",
        "fullScreen" => "Full screen",
        "clipboard" => "Pasted image",
        _ => "Window capture",
    }
}

impl AgentRuntime {
    pub fn set_capture_auto_send(&self, auto_send: bool) {
        self.capture_auto_send.store(auto_send, Ordering::SeqCst);
    }

    pub fn capture_auto_send(&self) -> bool {
        self.capture_auto_send.load(Ordering::SeqCst)
    }

    pub fn clear_staged_capture(&self) {
        if let Ok(mut items) = self.staged_capture.lock() {
            items.clear();
        }
        mutate(&self.updates, |state| {
            state.capture.staged = None;
            state.capture.staged_items.clear();
        });
    }

    pub(crate) fn clear_staged_image_if_unsupported(&self, provider: ProviderId) {
        if provider.capture_unavailable_reason().is_none() {
            return;
        }
        let snapshots = {
            let Ok(mut items) = self.staged_capture.lock() else {
                return;
            };
            let before = items.len();
            items.retain(|item| !matches!(item.payload, StagedCapturePayload::Image(_)));
            if items.len() == before {
                return;
            }
            items.iter().map(|item| item.snapshot.clone()).collect()
        };
        self.publish_staged_snapshots(None, snapshots);
    }

    pub(crate) fn peek_staged_capture_meta(&self) -> Option<(u64, bool)> {
        self.staged_capture.lock().ok().and_then(|items| {
            let has_image = items
                .iter()
                .any(|item| matches!(item.payload, StagedCapturePayload::Image(_)));
            items.last().map(|item| (item.snapshot.id, has_image))
        })
    }

    pub(crate) fn peek_staged_artifacts(&self) -> Vec<StagedCaptureArtifact> {
        self.staged_capture
            .lock()
            .ok()
            .map(|items| items.clone())
            .unwrap_or_default()
    }

    #[cfg(test)]
    pub(crate) fn peek_staged_selected_text(&self, id: u64) -> Option<String> {
        self.staged_capture.lock().ok().and_then(|items| {
            items
                .iter()
                .find(|item| item.snapshot.id == id)
                .and_then(|item| match &item.payload {
                    StagedCapturePayload::SelectedText(text) => Some(text.clone()),
                    _ => None,
                })
        })
    }

    pub(crate) fn take_staged_artifacts(&self) -> Vec<StagedCaptureArtifact> {
        let taken = self
            .staged_capture
            .lock()
            .ok()
            .map(|mut items| std::mem::take(&mut *items))
            .unwrap_or_default();
        if !taken.is_empty() {
            mutate(&self.updates, |state| {
                state.capture.staged = None;
                state.capture.staged_items.clear();
            });
        }
        taken
    }

    pub fn stage_image_base64(
        &self,
        png_base64: &str,
        label: Option<String>,
    ) -> Result<StagedCaptureSnapshot, String> {
        self.ensure_not_restricted()?;
        let current = self.snapshot();
        if let Some(reason) = current.provider.capture_unavailable_reason() {
            return Err(reason.into());
        }
        let (image, width, height) = stage_base64_png(png_base64)?;
        let thumbnail = png_thumbnail_and_size(image.path()).map(|(_, _, data)| data);
        let display_label = label
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or("Pasted image")
            .chars()
            .take(48)
            .collect::<String>();
        let preview = format!("{width}×{height} PNG");
        Ok(self.install_staged_item(
            None,
            StagedCaptureSnapshot {
                id: 0,
                kind: "image".into(),
                source: "clipboard".into(),
                label: display_label,
                preview,
                text: None,
                thumbnail_data_url: thumbnail,
                conversation_id: None,
                selected_message_ids: Vec::new(),
            },
            StagedCapturePayload::Image(image),
        ))
    }

    pub(crate) fn stage_captured_image(
        &self,
        request_id: Option<u64>,
        source: &str,
        image: CapturedImage,
    ) -> StagedCaptureSnapshot {
        let label = visual_source_label(source);
        let thumb_info = png_thumbnail_and_size(image.path());
        let (preview, thumbnail) = match thumb_info {
            Some((width, height, data_url)) => (format!("{width}×{height} · PNG"), Some(data_url)),
            None => (format!("{label} · PNG"), None),
        };
        self.install_staged_item(
            request_id,
            StagedCaptureSnapshot {
                id: 0,
                kind: "image".into(),
                source: source.to_owned(),
                label: label.to_owned(),
                preview,
                text: None,
                thumbnail_data_url: thumbnail,
                conversation_id: None,
                selected_message_ids: Vec::new(),
            },
            StagedCapturePayload::Image(image),
        )
    }

    pub(crate) fn stage_selected_text(
        &self,
        request_id: Option<u64>,
        text: String,
    ) -> StagedCaptureSnapshot {
        let bounded: String = text.chars().take(MAX_STAGED_TEXT_CHARS).collect();
        let preview = summarize_selected_text(&bounded);
        let label = format!("Selected text · {} chars", bounded.chars().count());
        self.install_staged_item(
            request_id,
            StagedCaptureSnapshot {
                id: 0,
                kind: "selectedText".into(),
                source: "selectedText".into(),
                label,
                preview,
                text: Some(bounded.clone()),
                thumbnail_data_url: None,
                conversation_id: None,
                selected_message_ids: Vec::new(),
            },
            StagedCapturePayload::SelectedText(bounded),
        )
    }

    pub(super) fn install_staged_item(
        &self,
        request_id: Option<u64>,
        mut snapshot: StagedCaptureSnapshot,
        payload: StagedCapturePayload,
    ) -> StagedCaptureSnapshot {
        let id = self.next_capture_id.fetch_add(1, Ordering::Relaxed) + 1;
        snapshot.id = id;
        let snapshots = {
            if let Ok(mut items) = self.staged_capture.lock() {
                match &payload {
                    StagedCapturePayload::Image(_) => {
                        items
                            .retain(|item| !matches!(item.payload, StagedCapturePayload::Image(_)));
                    }
                    StagedCapturePayload::HistoryRef {
                        conversation_id, ..
                    } => {
                        items.retain(|item| {
                            !matches!(
                                &item.payload,
                                StagedCapturePayload::HistoryRef { conversation_id: existing, .. }
                                if existing == conversation_id
                            )
                        });
                    }
                    _ => {}
                }
                while items.len() >= MAX_STAGED_ITEMS {
                    items.remove(0);
                }
                items.push(StagedCaptureArtifact {
                    snapshot: snapshot.clone(),
                    payload,
                });
                items.iter().map(|item| item.snapshot.clone()).collect()
            } else {
                vec![snapshot.clone()]
            }
        };
        self.publish_staged_snapshots(request_id, snapshots);
        snapshot
    }

    pub(super) fn publish_staged_snapshots(
        &self,
        request_id: Option<u64>,
        snapshots: Vec<StagedCaptureSnapshot>,
    ) {
        mutate(&self.updates, |state| {
            if request_id.is_none_or(|req| state.capture.request_id == req) {
                state.capture.phase = "idle".into();
                state.capture.error = None;
            }
            state.capture.staged = snapshots.last().cloned();
            state.capture.staged_items = snapshots;
            if state
                .error
                .as_deref()
                .is_some_and(|err| err.starts_with("Capture: "))
            {
                state.error = None;
            }
        });
    }

    #[cfg(windows)]
    pub fn capture_error(&self, reason: &str) {
        self.set_capture_error(None, reason);
    }

    #[cfg(windows)]
    pub(crate) fn capture_error_for(&self, request_id: u64, reason: &str) {
        self.set_capture_error(Some(request_id), reason);
    }

    #[cfg(windows)]
    pub(crate) fn set_capture_error(&self, request_id: Option<u64>, reason: &str) {
        if reason == "Screen capture is already in progress." {
            return;
        }
        mutate(&self.updates, |s| {
            if request_id.is_some_and(|id| s.capture.request_id != id) {
                return;
            }
            if matches!(
                s.status,
                RunPhase::Starting | RunPhase::Streaming | RunPhase::Stopping
            ) {
                return;
            }
            s.capture.phase = "failed".into();
            s.capture.error = Some(reason.to_owned());
            if s.status != RunPhase::Failed
                || s.error
                    .as_deref()
                    .is_some_and(|error| error.starts_with("Capture: "))
                || s.error.is_none()
            {
                s.error = Some(format!("Capture: {reason}"));
            }
        });
    }

    #[cfg(windows)]
    pub(crate) fn clear_cancelled_capture(&self, request_id: u64) {
        mutate(&self.updates, |s| {
            if s.capture.request_id != request_id {
                return;
            }
            if matches!(
                s.status,
                RunPhase::Starting | RunPhase::Streaming | RunPhase::Stopping
            ) {
                return;
            }
            let staged = s.capture.staged.take();
            let staged_items = std::mem::take(&mut s.capture.staged_items);
            s.capture = CaptureSnapshot {
                staged,
                staged_items,
                ..CaptureSnapshot::default()
            };
        });
    }

    #[cfg(windows)]
    pub fn clear_capture_error(&self) {
        mutate(&self.updates, |s| {
            if s.error
                .as_deref()
                .is_some_and(|error| error.starts_with("Capture: "))
            {
                let staged = s.capture.staged.take();
                let staged_items = std::mem::take(&mut s.capture.staged_items);
                s.capture = CaptureSnapshot {
                    staged,
                    staged_items,
                    ..CaptureSnapshot::default()
                };
                s.error = None;
            }
        });
    }
}
