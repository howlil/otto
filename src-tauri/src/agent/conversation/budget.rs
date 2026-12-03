use super::history::ConversationRecord;
use crate::agent::error::AgentError;
use serde::Serialize;

pub(super) const MAX_HISTORY_BYTES: usize = 32 * 1024 * 1024;

#[derive(Serialize)]
struct BorrowedHistory<'a> {
    version: u32,
    conversations: &'a [ConversationRecord],
}

pub(super) fn encode_history_with_budget(
    version: u32,
    conversations: &mut Vec<ConversationRecord>,
    max_bytes: usize,
    protected_id: Option<&str>,
) -> Result<Vec<u8>, AgentError> {
    loop {
        let encoded = serde_json::to_vec(&BorrowedHistory {
            version,
            conversations,
        })
        .map_err(|_| AgentError::persistence_failed("History could not be encoded."))?;
        if encoded.len() <= max_bytes {
            return Ok(encoded);
        }
        let victim = conversations
            .iter()
            .enumerate()
            .filter(|(_, item)| !item.pinned && protected_id != Some(item.id.as_str()))
            .min_by_key(|(_, item)| item.updated_at)
            .map(|(index, _)| index);
        match victim {
            Some(index) => {
                conversations.remove(index);
            }
            None => {
                crate::diagnostics::record("history", "budget_exceeded", None);
                return Err(AgentError::persistence_failed(
                    "History storage limit (32 MB) reached. Unpin or delete old conversations to free space.",
                ));
            }
        }
    }
}

pub(super) fn classify_write_io_error(
    error: &std::io::Error,
    fallback: &'static str,
) -> AgentError {
    if error.kind() == std::io::ErrorKind::StorageFull
        || matches!(error.raw_os_error(), Some(28 | 39 | 112))
    {
        crate::diagnostics::record("history", "disk_full", None);
        return AgentError::persistence_failed(
            "Unable to save conversation history: disk is full. Existing history was preserved.",
        );
    }
    if matches!(
        error.kind(),
        std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem
    ) {
        crate::diagnostics::record("history", "permission_denied", None);
        return AgentError::persistence_failed(
            "Unable to save conversation history: storage location is read-only or access was denied. Existing history was preserved.",
        );
    }
    AgentError::persistence_failed(fallback)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::{ChatMessage, ProviderId};

    fn sample(id: &str, updated_at: u64, pinned: bool, body_len: usize) -> ConversationRecord {
        ConversationRecord {
            id: id.into(),
            title: id.into(),
            provider: ProviderId::Codex,
            model: None,
            thinking_effort: None,
            messages: vec![ChatMessage {
                id: "1:user".into(),
                role: "user".into(),
                text: "x".repeat(body_len),
            }],
            created_at: updated_at,
            updated_at,
            interrupted: false,
            pinned,
        }
    }

    #[test]
    fn budget_evicts_oldest_non_pinned_while_keeping_pinned_and_active() {
        let mut records = vec![
            sample("pinned-old", 10, true, 300),
            sample("old-unpinned", 20, false, 300),
            sample("mid-unpinned", 30, false, 300),
            sample("active-new", 40, false, 300),
        ];
        let encoded =
            encode_history_with_budget(1, &mut records, 1400, Some("active-new")).unwrap();

        assert!(encoded.len() <= 1400);
        assert!(records.iter().any(|item| item.id == "pinned-old"));
        assert!(records.iter().any(|item| item.id == "active-new"));
        assert!(!records.iter().any(|item| item.id == "old-unpinned"));
    }

    #[test]
    fn budget_fails_cleanly_when_only_pinned_or_active_exceed_limit() {
        let mut records = vec![sample("pinned-huge", 10, true, 600)];
        let err = encode_history_with_budget(1, &mut records, 200, None).unwrap_err();
        assert!(err.message().contains("32 MB"));
    }

    #[test]
    fn classifies_disk_full_and_permission_denied_io_errors() {
        let disk_full = std::io::Error::from_raw_os_error(112);
        assert!(
            classify_write_io_error(&disk_full, "fallback")
                .message()
                .contains("disk is full")
        );

        let denied = std::io::Error::new(std::io::ErrorKind::PermissionDenied, "denied");
        assert!(
            classify_write_io_error(&denied, "fallback")
                .message()
                .contains("read-only")
        );

        let other = std::io::Error::new(std::io::ErrorKind::Interrupted, "other");
        assert_eq!(
            classify_write_io_error(&other, "fallback").message(),
            "fallback"
        );
    }
}
