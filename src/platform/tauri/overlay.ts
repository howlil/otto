import { invoke } from "@tauri-apps/api/core";
import { nativeAvailable } from "./runtime";

export async function getOverlayProtectionStatus(): Promise<boolean> {
  return invoke<boolean>("overlay_protection_status");
}

export async function setOverlayCaptureProtection(enabled: boolean): Promise<boolean> {
  return invoke<boolean>("overlay_set_capture_protection", { enabled });
}

export async function getOverlayUiHidden(): Promise<boolean> {
  if (!nativeAvailable) return false;
  return invoke<boolean>("overlay_ui_hidden");
}

export async function setOverlayUiHidden(hidden: boolean): Promise<boolean> {
  return invoke<boolean>("overlay_set_ui_hidden", { hidden });
}

export async function onOverlayUiVisibilityChanged(
  listener: (hidden: boolean) => void,
): Promise<() => void> {
  if (!nativeAvailable) return () => {};
  const { listen } = await import("@tauri-apps/api/event");
  return listen<boolean>("otto-ui-visibility-changed", (event) => {
    listener(Boolean(event.payload));
  });
}

export async function setOverlayMemoryMode(low: boolean): Promise<void> {
  if (!nativeAvailable) return;
  await invoke<void>("overlay_set_memory_mode", { low });
}
