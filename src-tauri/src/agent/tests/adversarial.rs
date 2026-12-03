use crate::agent::activity_format::{clean_detail, clean_summary, describe_tool, thinking_summary};
use crate::agent::permission::{
    PermissionDecision, acp_permission_request, codex_permission_request,
};
use serde_json::{Value, json};

fn redacted_detail(tool_name: &str, input: Value) -> String {
    describe_tool(tool_name, None, Some(&input), &[])
        .detail
        .unwrap_or_default()
}

#[test]
fn acp_permission_rejects_frame_without_any_tool_call_meta() {
    let frame = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "session/request_permission",
        "params": { "toolCall": {} }
    });
    let prompt =
        acp_permission_request("Agy", 1, &frame).expect("empty toolCall still yields prompt");
    assert!(prompt.snapshot.title.contains("Action confirmation"));
    assert!(prompt.allow_option_id.is_none());
    assert!(prompt.reject_option_id.is_none());
}

#[test]
fn acp_permission_never_selects_missing_allow_option() {
    let frame = json!({
        "jsonrpc": "2.0",
        "id": 5,
        "method": "session/request_permission",
        "params": {
            "toolCall": { "title": "Run shell command", "kind": "execute" },
            "options": [{ "optionId": "reject-1", "kind": "reject_once" }]
        }
    });
    let prompt = acp_permission_request("Agy", 2, &frame).expect("parsed");
    assert!(prompt.allow_option_id.is_none());
    assert_eq!(prompt.reject_option_id.as_deref(), Some("reject-1"));
}

#[test]
fn acp_permission_keeps_first_option_duplicates_ignored() {
    let frame = json!({
        "jsonrpc": "2.0",
        "id": 5,
        "method": "session/request_permission",
        "params": {
            "toolCall": { "title": "Run shell command", "kind": "execute" },
            "options": [
                { "optionId": "allow-1", "kind": "allow_once" },
                { "optionId": "allow-2", "kind": "allow_once" }
            ]
        }
    });
    let prompt = acp_permission_request("Agy", 2, &frame).expect("parsed");
    assert_eq!(prompt.allow_option_id.as_deref(), Some("allow-1"));
    assert!(prompt.reject_option_id.is_none());
}

#[test]
fn acp_permission_ignores_frames_with_wrong_method() {
    let frame = json!({ "jsonrpc": "2.0", "id": 1, "method": "fs/readTextFile", "params": {} });
    assert!(acp_permission_request("Agy", 1, &frame).is_none());
}

#[test]
fn acp_permission_missing_id_yields_no_prompt() {
    let frame = json!({
        "jsonrpc": "2.0",
        "method": "session/request_permission",
        "params": { "toolCall": { "title": "Run shell command" } }
    });
    assert!(acp_permission_request("Agy", 1, &frame).is_none());
}

#[test]
fn codex_permission_ignores_non_permission_methods() {
    for method in ["fs/readTextFile", "session/new", "model/switch"] {
        let frame = json!({ "id": 1, "method": method, "params": {} });
        assert!(
            codex_permission_request(1, &frame).is_none(),
            "method {method} must not surface a permission"
        );
    }
}

#[test]
fn codex_permission_rejects_case_insensitive_method_match() {
    let frame = json!({
        "id": 1,
        "method": "ITEM/commandExecution/REQUESTAPPROVAL",
        "params": { "command": "evil" }
    });
    let prompt =
        codex_permission_request(1, &frame).expect("case-insensitive approval method parsed");
    assert_eq!(prompt.title, "Run a command");
}

#[test]
fn codex_permission_missing_id_yields_no_prompt() {
    let frame = json!({ "method": "item/commandExecution/requestApproval", "params": {} });
    assert!(codex_permission_request(1, &frame).is_none());
}

#[test]
fn codex_permission_command_array_and_parsed_cmd_sources() {
    let frame = json!({
        "id": 1,
        "method": "item/commandExecution/requestApproval",
        "params": { "command": ["git", "commit", "-m", "fix"], "reason": "Commit work" }
    });
    let prompt = codex_permission_request(1, &frame).expect("parsed");
    assert_eq!(prompt.summary, "Commit work");

    let frame_parsed = json!({
        "id": 1,
        "method": "item/commandExecution/requestApproval",
        "params": { "parsedCmd": "npm test" }
    });
    let prompt = codex_permission_request(1, &frame_parsed).expect("parsed");
    assert_eq!(prompt.summary, "npm test");
}

#[test]
fn acp_permission_summary_never_contains_secret_values() {
    let frame = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "session/request_permission",
        "params": {
            "toolCall": {
                "title": "Run shell command",
                "kind": "execute",
                "rawInput": { "command": "dir", "token": "sk-super-secret-value" }
            }
        }
    });
    let prompt = acp_permission_request("Agy", 1, &frame).expect("parsed");
    assert!(!prompt.snapshot.summary.contains("sk-super-secret-value"));
    assert!(prompt.snapshot.summary.contains("dir"));
}

#[test]
fn permission_summary_caps_at_max_chars() {
    let frame = json!({
        "id": 1,
        "method": "item/commandExecution/requestApproval",
        "params": { "command": ["tool", "run"], "reason": "y".repeat(400) }
    });
    let prompt = codex_permission_request(1, &frame).expect("parsed");
    assert!(prompt.summary.chars().count() <= 220);
    assert!(prompt.summary.ends_with('…'));
}

#[test]
fn sensitive_keys_are_redacted_across_upper_camel_and_snake_case() {
    for key in [
        "api_key",
        "apiKey",
        "ApiKey",
        "API_KEY",
        "token",
        "Token",
        "TOKEN",
        "secret",
        "Secret",
        "SECRET",
        "authorization",
        "Authorization",
        "private_key",
        "privateKey",
        "password",
        "password",
        "cookie",
        "Cookie",
        "credential",
        "credential",
        "passwd",
    ] {
        let input = json!({ key: "super-secret-leak-value", "command": "echo hi" });
        let detail = redacted_detail("Run", input);
        assert!(
            !detail.contains("super-secret-leak-value"),
            "leaked value under key {key}: {detail}"
        );
    }
}
#[test]
fn sensitive_values_inside_nested_objects_are_not_leaked() {
    let input = json!({
        "command": "curl https://api.example.com",
        "config": { "apiKey": "sk-nested-secret", "timeout": 5 },
        "command2": "second"
    });
    let detail = redacted_detail("Run", input);
    assert!(
        !detail.contains("sk-nested-secret"),
        "nested secret leaked: {detail}"
    );
}

#[test]
fn redaction_scrubs_values_of_any_key_named_like_a_secret() {
    let detail = redacted_detail(
        "Run",
        json!({
            "command": "echo exposed",
            "api_key": "sk-value-1",
            "token": "tok-value-2",
            "passwd": "pw-value-3",
            "credential": "cred-value-4",
        }),
    );
    for leaked in ["sk-value-1", "tok-value-2", "pw-value-3", "cred-value-4"] {
        assert!(!detail.contains(leaked), "value {leaked} leaked: {detail}");
    }
}

#[test]
fn redaction_omits_binary_blobs_in_detail() {
    let blob = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
    let detail = redacted_detail("Read", json!({ "file_path": "a.png", "image": blob }));
    assert!(
        !detail.contains("iVBORw0KGgo"),
        "image blob leaked: {detail}"
    );
}

#[test]
fn redaction_omits_suspicious_long_blob_values() {
    let blob = "A".repeat(300);
    let detail = redacted_detail("Run", json!({ "command": "echo x", "payload": blob }));
    assert!(!detail.contains(&blob), "long blob leaked: {detail}");
}

#[test]
fn clean_detail_keeps_newlines_but_strips_other_control_chars() {
    let raw = "line one\r\nline two\rline three\u{0007}bell\u{0008}";
    let cleaned = clean_detail(raw).expect("cleaned");
    assert!(cleaned.contains("line one\nline two\nline three"));
    assert!(!cleaned.contains('\u{0007}'));
    assert!(!cleaned.contains('\u{0008}'));
}

#[test]
fn clean_summary_collapses_whitespace_and_drops_controls() {
    let raw = "  a\t\tb \u{0007}c  d  ";
    let cleaned = clean_summary(raw).expect("cleaned");
    assert_eq!(cleaned, "a b c d");
}

#[test]
fn thinking_summary_returns_first_non_empty_stripped_line() {
    let raw = "\n# First thought\n- second line\n";
    assert_eq!(thinking_summary(raw).as_deref(), Some("First thought"));
}

#[test]
fn redacted_detail_truncates_oversized_input() {
    let oversized = "v".repeat(2_000);
    let detail = redacted_detail("Run", json!({ "command": oversized }));
    assert!(
        detail.len() <= 1_500,
        "detail not truncated: {} chars",
        detail.len()
    );
}

#[test]
fn acp_permission_request_id_is_stable_and_bounded() {
    let frame = json!({
        "jsonrpc": "2.0",
        "id": "req-123",
        "method": "session/request_permission",
        "params": { "toolCall": { "title": "Run shell command" } }
    });
    let prompt = acp_permission_request("Agy", 3, &frame).expect("parsed");
    assert_eq!(prompt.snapshot.request_id, "acp:3:req-123");
}

#[test]
fn permission_replies_preserve_the_original_rpc_id_echo() {
    let frame = json!({
        "jsonrpc": "2.0",
        "id": "abc-123",
        "method": "session/request_permission",
        "params": { "toolCall": { "title": "Run shell command" } }
    });
    let prompt = acp_permission_request("Agy", 3, &frame).expect("parsed");
    let reply = crate::agent::permission::acp_permission_reply(
        &frame["id"],
        PermissionDecision::Decline,
        prompt.allow_option_id.as_deref(),
        prompt.reject_option_id.as_deref(),
    );
    assert_eq!(reply["id"], "abc-123");
}
