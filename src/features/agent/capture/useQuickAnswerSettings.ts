import { useCallback, useEffect, useRef, useState } from "react";
import {
  configureFollowupShortcut,
  configureInsertShortcut,
  configureQuickPreview,
  configureQuickPreviewFollowCursor,
  configureQuickPreviewShortcut,
  setNotchExpandedForPreview,
} from "../../../platform/tauri/capture-staged";
import { nativeAvailable } from "../../../platform/tauri/runtime";
import {
  DEFAULT_FOLLOWUP_SHORTCUT,
  DEFAULT_INSERT_SHORTCUT,
  DEFAULT_QUICK_PREVIEW_SHORTCUT,
  loadCaptureShortcut,
} from "./shortcut-keys";

const QUICK_PREVIEW_KEY = "otto.capture.quickPreview";
const QUICK_PREVIEW_FOLLOW_KEY = "otto.capture.quickPreviewFollowCursor";
const QUICK_PREVIEW_SHORTCUT_KEY = "otto.capture.quickPreviewShortcut";
const INSERT_SHORTCUT_KEY = "otto.capture.insertShortcut";
const FOLLOWUP_SHORTCUT_KEY = "otto.capture.followupShortcut";

function savedFlag(key: string): boolean {
  try {
    return localStorage.getItem(key) === "true";
  } catch {
    return false;
  }
}

function invokeQuiet<T>(fn: ((value: T) => Promise<void>) | undefined, value: T) {
  if (typeof fn === "function") void fn(value).catch(() => {});
}

type SharedSlotProps = {
  sourceReady: boolean;
  sourcePending: boolean;
  savingCapture: boolean;
  setSavingCapture: (saving: boolean) => void;
  setCaptureMessage: (message: string) => void;
};

type ShortcutSlotConfig = SharedSlotProps & {
  storageKey: string;
  defaultValue: string;
  label: string;
  configure: (shortcut: string) => Promise<void>;
};

export function useConfiguredShortcutSlot(config: ShortcutSlotConfig) {
  const { storageKey, defaultValue, label, configure, sourceReady, sourcePending } = config;
  const { savingCapture, setSavingCapture, setCaptureMessage } = config;
  const [shortcut, setShortcut] = useState(() => loadCaptureShortcut(storageKey, defaultValue));
  const initial = useRef(shortcut);

  const save = useCallback(
    async (next?: string) => {
      const value = next ?? shortcut;
      if (!nativeAvailable || !sourceReady || sourcePending || savingCapture) return;
      setSavingCapture(true);
      try {
        await configure(value);
        setShortcut(value);
        try {
          localStorage.setItem(storageKey, value);
          setCaptureMessage(`${label} active.`);
        } catch {
          setCaptureMessage(`${label} active; preference could not be saved.`);
        }
      } catch (cause) {
        setCaptureMessage(String(cause));
      } finally {
        setSavingCapture(false);
      }
    },
    [
      configure,
      label,
      savingCapture,
      setCaptureMessage,
      setSavingCapture,
      shortcut,
      sourcePending,
      sourceReady,
      storageKey,
    ],
  );

  return { shortcut, initial, save };
}

function usePersistedPreviewFlag(
  storageKey: string,
  configure: (enabled: boolean) => Promise<void>,
  setCaptureMessage: (message: string) => void,
) {
  const [enabled, setEnabledState] = useState<boolean>(() => savedFlag(storageKey));
  const initial = useRef(enabled);

  const setEnabled = useCallback(
    async (next: boolean) => {
      setEnabledState(next);
      try {
        localStorage.setItem(storageKey, next ? "true" : "false");
      } catch {}
      try {
        if (typeof configure === "function") await configure(next);
      } catch (cause) {
        setCaptureMessage(String(cause));
      }
    },
    [configure, setCaptureMessage, storageKey],
  );

  return { enabled, initial, setEnabled };
}

export function useQuickAnswerSettings({
  notchExpanded,
  ...shared
}: SharedSlotProps & { notchExpanded: boolean }) {
  const { sourceReady, setCaptureMessage } = shared;
  const preview = usePersistedPreviewFlag(
    QUICK_PREVIEW_KEY,
    configureQuickPreview,
    setCaptureMessage,
  );
  const follow = usePersistedPreviewFlag(
    QUICK_PREVIEW_FOLLOW_KEY,
    configureQuickPreviewFollowCursor,
    setCaptureMessage,
  );
  const initialized = useRef(false);
  const previewSlot = useConfiguredShortcutSlot({
    ...shared,
    storageKey: QUICK_PREVIEW_SHORTCUT_KEY,
    defaultValue: DEFAULT_QUICK_PREVIEW_SHORTCUT,
    label: "Quick preview shortcut",
    configure: configureQuickPreviewShortcut,
  });
  const insertSlot = useConfiguredShortcutSlot({
    ...shared,
    storageKey: INSERT_SHORTCUT_KEY,
    defaultValue: DEFAULT_INSERT_SHORTCUT,
    label: "Insert answer shortcut",
    configure: configureInsertShortcut,
  });
  const followupSlot = useConfiguredShortcutSlot({
    ...shared,
    storageKey: FOLLOWUP_SHORTCUT_KEY,
    defaultValue: DEFAULT_FOLLOWUP_SHORTCUT,
    label: "Quick follow-up shortcut",
    configure: configureFollowupShortcut,
  });

  useEffect(() => {
    invokeQuiet(setNotchExpandedForPreview, notchExpanded);
  }, [notchExpanded]);

  useEffect(() => {
    if (!nativeAvailable || !sourceReady || initialized.current) return;
    initialized.current = true;
    invokeQuiet(configureQuickPreview, preview.initial.current);
    invokeQuiet(configureQuickPreviewFollowCursor, follow.initial.current);
    invokeQuiet(configureQuickPreviewShortcut, previewSlot.initial.current);
    invokeQuiet(configureInsertShortcut, insertSlot.initial.current);
    invokeQuiet(configureFollowupShortcut, followupSlot.initial.current);
  }, [
    follow.initial,
    followupSlot.initial,
    insertSlot.initial,
    preview.initial,
    previewSlot.initial,
    sourceReady,
  ]);

  return {
    quickPreview: preview.enabled,
    setQuickPreview: preview.setEnabled,
    quickPreviewFollowCursor: follow.enabled,
    setQuickPreviewFollowCursor: follow.setEnabled,
    quickPreviewShortcut: previewSlot.shortcut,
    saveQuickPreviewShortcut: previewSlot.save,
    insertShortcut: insertSlot.shortcut,
    saveInsertShortcut: insertSlot.save,
    followupShortcut: followupSlot.shortcut,
    saveFollowupShortcut: followupSlot.save,
  };
}
