import { invoke } from "@tauri-apps/api/core";
import { nativeAvailable } from "./runtime";

export type LifecyclePhase =
  | "normal"
  | "entering_restricted"
  | "restricted"
  | "restoring"
  | "shutting_down"
  | "failed";

export type SubsystemStatus = {
  mainWindowVisible: boolean;
  webviewSuspended: boolean;
  shellHotkeyActive: boolean;
  captureHotkeysActive: boolean;
  foregroundHookActive: boolean;
  mouseTriggerHookActive: boolean;
  quickPreviewVisible: boolean;
  ottoOsWatchPaused: boolean;
  agentRestricted: boolean;
  automationSuspended: boolean;
};

export type LifecycleSnapshot = {
  phase: LifecyclePhase;
  restricted: boolean;
  generation: number;
  transitionCount: number;
  reason: string | null;
  lastError: string | null;
  recoveredFailSafe: boolean;
  subsystems: SubsystemStatus;
};

export type RestoreAuthorization = {
  explicitUserConfirmation: boolean;
  expectedGeneration?: number | null;
  source?: string | null;
};

export async function getLifecycleStatus(): Promise<LifecycleSnapshot> {
  if (!nativeAvailable) {
    throw new Error("Lifecycle status requires the desktop app.");
  }
  return invoke<LifecycleSnapshot>("lifecycle_status");
}

export async function enterRestrictedMode(reason?: string): Promise<LifecycleSnapshot> {
  if (!nativeAvailable) {
    throw new Error("Restricted mode requires the desktop app.");
  }
  return invoke<LifecycleSnapshot>("lifecycle_enter_restricted", {
    reason: reason ?? null,
  });
}

export async function restoreNormalMode(
  authorization: RestoreAuthorization,
): Promise<LifecycleSnapshot> {
  if (!nativeAvailable) {
    throw new Error("Restoring normal mode requires the desktop app.");
  }
  return invoke<LifecycleSnapshot>("lifecycle_restore_normal", { authorization });
}

export async function onLifecycleChanged(
  handler: (snapshot: LifecycleSnapshot) => void,
): Promise<() => void> {
  if (!nativeAvailable) return () => {};
  const { listen } = await import("@tauri-apps/api/event");
  return listen<LifecycleSnapshot>("otto-lifecycle-changed", (event) => {
    handler(event.payload);
  });
}
