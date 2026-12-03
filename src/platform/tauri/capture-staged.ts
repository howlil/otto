import { invoke } from "@tauri-apps/api/core";
import type { CaptureMouseTrigger, CaptureSource, StagedCapture } from "./capture";
import { nativeAvailable } from "./runtime";

export async function configureTextCaptureShortcut(shortcut: string): Promise<void> {
  await invoke("agent_configure_text_capture_shortcut", { shortcut });
}

export async function configureQuickPreview(enabled: boolean): Promise<void> {
  if (!nativeAvailable) return;
  await invoke("agent_configure_quick_preview", { enabled });
}

export async function configureQuickPreviewFollowCursor(enabled: boolean): Promise<void> {
  if (!nativeAvailable) return;
  await invoke("agent_configure_quick_preview_follow_cursor", { enabled });
}

export async function configureQuickPreviewShortcut(shortcut: string): Promise<void> {
  await invoke("agent_configure_quick_preview_shortcut", { shortcut });
}

export async function configureInsertShortcut(shortcut: string): Promise<void> {
  await invoke("agent_configure_insert_shortcut", { shortcut });
}

export async function configureFollowupShortcut(shortcut: string): Promise<void> {
  await invoke("agent_configure_followup_shortcut", { shortcut });
}

export async function setNotchExpandedForPreview(expanded: boolean): Promise<void> {
  if (!nativeAvailable) return;
  await invoke("agent_set_notch_expanded", { expanded });
}

export async function configureCaptureMouseTrigger(trigger: CaptureMouseTrigger): Promise<void> {
  await invoke("agent_configure_capture_mouse_trigger", { trigger });
}

export async function configureCaptureAutoSend(autoSend: boolean): Promise<void> {
  if (!nativeAvailable) return;
  await invoke("agent_configure_capture_auto_send", { autoSend });
}

export async function stageAgentImage(pngBase64: string, label?: string): Promise<StagedCapture> {
  return invoke<StagedCapture>("agent_stage_image", {
    pngBase64,
    label: label ?? null,
  });
}

export async function clearStagedCapture(): Promise<void> {
  if (!nativeAvailable) return;
  await invoke("agent_clear_staged_capture");
}

export async function removeStagedCapture(id: number): Promise<void> {
  if (!nativeAvailable) return;
  await invoke("agent_remove_staged_capture", { id });
}

export async function updateStagedText(id: number, text: string): Promise<StagedCapture> {
  return invoke<StagedCapture>("agent_update_staged_text", { id, text });
}

export async function stageAgentQuote(text: string, label?: string): Promise<StagedCapture> {
  return invoke<StagedCapture>("agent_stage_quote", { text, label: label ?? null });
}

export async function stageHistoryContext(
  conversationId: string,
  messageIds?: string[],
): Promise<StagedCapture> {
  return invoke<StagedCapture>("agent_stage_history_context", {
    conversationId,
    messageIds: messageIds ?? null,
  });
}

export async function getStagedImagePreview(id: number): Promise<string> {
  return invoke<string>("agent_staged_image_preview", { id });
}

export async function captureAgentSourceNow(source?: CaptureSource): Promise<void> {
  if (!nativeAvailable) throw new Error("Screen capture requires Otto on Windows.");
  await invoke("agent_capture_now", source ? { source } : {});
}
