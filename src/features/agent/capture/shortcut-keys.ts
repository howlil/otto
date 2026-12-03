import type { ShortcutAttempt, ShortcutKeyInput } from "../../../shared/ui";

export const DEFAULT_CAPTURE_SHORTCUT = "Ctrl+Alt+S";
export const DEFAULT_TEXT_CAPTURE_SHORTCUT = "Ctrl+Alt+T";
export const DEFAULT_QUICK_PREVIEW_SHORTCUT = "Ctrl+Alt+P";
export const DEFAULT_INSERT_SHORTCUT = "Ctrl+Alt+I";
export const DEFAULT_FOLLOWUP_SHORTCUT = "Ctrl+Alt+F";

export const LEGACY_CAPTURE_SHORTCUTS: Record<string, { legacy: string; next: string }> = {
  "otto.capture.shortcut": { legacy: "Ctrl+Shift+O", next: DEFAULT_CAPTURE_SHORTCUT },
  "otto.capture.textShortcut": { legacy: "Ctrl+Shift+T", next: DEFAULT_TEXT_CAPTURE_SHORTCUT },
  "otto.capture.quickPreviewShortcut": {
    legacy: "Ctrl+Shift+P",
    next: DEFAULT_QUICK_PREVIEW_SHORTCUT,
  },
  "otto.capture.insertShortcut": { legacy: "Ctrl+Shift+I", next: DEFAULT_INSERT_SHORTCUT },
};

const MIGRATION_KEY = "otto.capture.shortcutsMigratedV2";

export function loadCaptureShortcut(storageKey: string, fallback: string): string {
  try {
    const raw = localStorage.getItem(storageKey);
    if (!raw) return fallback;
    const mapping = LEGACY_CAPTURE_SHORTCUTS[storageKey];
    if (mapping && raw === mapping.legacy && !localStorage.getItem(MIGRATION_KEY)) {
      localStorage.setItem(storageKey, mapping.next);
      return mapping.next;
    }
    return raw;
  } catch {
    return fallback;
  }
}

export function markCaptureShortcutsMigrated(): void {
  try {
    if (!localStorage.getItem(MIGRATION_KEY)) {
      localStorage.setItem(MIGRATION_KEY, "1");
    }
  } catch {}
}

const modifierCode = /^(Control|Shift|Alt|Meta|OS)(Left|Right)$/;

export function recordShortcut(input: ShortcutKeyInput): ShortcutAttempt {
  if (modifierCode.test(input.code)) return { kind: "waiting" };
  if (input.metaKey) {
    return {
      kind: "rejected",
      hint: "The Windows key is reserved by the system. Use Ctrl with Alt or Shift.",
    };
  }
  if (!input.ctrlKey || !(input.altKey || input.shiftKey)) {
    return { kind: "rejected", hint: "Hold Ctrl with Alt or Shift, then press a letter." };
  }
  const letter = /^Key([A-Z])$/.exec(input.code)?.[1];
  if (!letter) return { kind: "rejected", hint: "End the shortcut with a letter from A to Z." };
  const parts = ["Ctrl", input.altKey ? "Alt" : "", input.shiftKey ? "Shift" : "", letter];
  return { kind: "accepted", shortcut: parts.filter(Boolean).join("+") };
}
