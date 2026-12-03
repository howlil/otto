import { useCallback, useEffect, useRef, useState } from "react";
import { configureCaptureShortcut, getCaptureTargetTitle } from "../../../platform/tauri/capture";
import {
  configureCaptureAutoSend,
  configureTextCaptureShortcut,
} from "../../../platform/tauri/capture-staged";
import { nativeAvailable } from "../../../platform/tauri/runtime";
import {
  DEFAULT_CAPTURE_SHORTCUT,
  DEFAULT_TEXT_CAPTURE_SHORTCUT,
  loadCaptureShortcut,
  markCaptureShortcutsMigrated,
} from "./shortcut-keys";
import { useCaptureMouseTrigger } from "./useCaptureMouseTrigger";
import { useCaptureSource } from "./useCaptureSource";
import { useConfiguredShortcutSlot, useQuickAnswerSettings } from "./useQuickAnswerSettings";

function savedShortcut(key: string, fallback: string): string {
  return loadCaptureShortcut(key, fallback);
}

function savedAutoSend(): boolean {
  try {
    return localStorage.getItem("otto.capture.autoSend") === "true";
  } catch {
    return false;
  }
}

function useTargetTitle() {
  const [targetTitle, setTargetTitle] = useState<string | null>(null);
  const [targetWarning, setTargetWarning] = useState<string | null>(null);
  const [targetPending, setTargetPending] = useState(false);

  const refreshTarget = useCallback(async () => {
    if (!nativeAvailable) return;
    setTargetPending(true);
    try {
      const title = await getCaptureTargetTitle();
      setTargetTitle(title);
      setTargetWarning(null);
    } catch (cause) {
      setTargetTitle(null);
      setTargetWarning(String(cause));
    } finally {
      setTargetPending(false);
    }
  }, []);

  return { targetTitle, targetWarning, targetPending, refreshTarget };
}

function useAutoSendCapture(setCaptureMessage: (message: string) => void) {
  const [autoSend, setAutoSendState] = useState<boolean>(savedAutoSend);
  const initialAutoSend = useRef(autoSend);

  const setAutoSend = useCallback(
    async (next: boolean) => {
      setAutoSendState(next);
      try {
        localStorage.setItem("otto.capture.autoSend", next ? "true" : "false");
      } catch {}
      try {
        await configureCaptureAutoSend(next);
      } catch (cause) {
        setCaptureMessage(String(cause));
      }
    },
    [setCaptureMessage],
  );

  return { autoSend, setAutoSend, initialAutoSend };
}

export function useCaptureShortcut(notchExpanded = false) {
  const [captureMessage, setCaptureMessage] = useState("");
  const target = useTargetTitle();
  const { source, selectSource, sourceReady, sourcePending } = useCaptureSource(setCaptureMessage);
  const mouse = useCaptureMouseTrigger(setCaptureMessage);
  const [shortcut, setShortcut] = useState(() =>
    savedShortcut("otto.capture.shortcut", DEFAULT_CAPTURE_SHORTCUT),
  );
  const [savingCapture, setSavingCapture] = useState(false);
  const { autoSend, setAutoSend, initialAutoSend } = useAutoSendCapture(setCaptureMessage);
  const slotShared = {
    sourceReady,
    sourcePending,
    savingCapture,
    setSavingCapture,
    setCaptureMessage,
  };
  const textSlot = useConfiguredShortcutSlot({
    ...slotShared,
    storageKey: "otto.capture.textShortcut",
    defaultValue: DEFAULT_TEXT_CAPTURE_SHORTCUT,
    label: "Selected text shortcut",
    configure: configureTextCaptureShortcut,
  });
  const quickAnswer = useQuickAnswerSettings({ notchExpanded, ...slotShared });
  useEffect(() => {
    markCaptureShortcutsMigrated();
  }, []);
  const registeredShortcut = useRef(shortcut);
  const registered = useRef(false);

  useEffect(() => {
    if (!nativeAvailable || !sourceReady || registered.current) return;
    registered.current = true;
    setSavingCapture(true);
    void configureCaptureAutoSend(initialAutoSend.current).catch(() => {});
    void configureTextCaptureShortcut(textSlot.initial.current).catch(() => {});
    void configureCaptureShortcut(registeredShortcut.current)
      .catch((cause: unknown) => {
        registered.current = false;
        setCaptureMessage(String(cause));
      })
      .finally(() => setSavingCapture(false));
  }, [initialAutoSend, sourceReady, textSlot.initial]);

  const saveShortcut = useCallback(
    async (next?: string) => {
      const value = next ?? shortcut;
      if (!nativeAvailable || !sourceReady || sourcePending || savingCapture) return;
      setSavingCapture(true);
      try {
        await configureCaptureShortcut(value);
        setShortcut(value);
        registeredShortcut.current = value;
        registered.current = true;
        try {
          localStorage.setItem("otto.capture.shortcut", value);
          setCaptureMessage("Shortcut active. Focus another app and press it to capture.");
        } catch {
          setCaptureMessage("Shortcut active; preference could not be saved for next launch.");
        }
      } catch (cause) {
        setCaptureMessage(String(cause));
      } finally {
        setSavingCapture(false);
      }
    },
    [savingCapture, shortcut, sourcePending, sourceReady],
  );

  return {
    source,
    selectSource,
    ...target,
    sourceReady,
    sourcePending,
    shortcut,
    setShortcut,
    textShortcut: textSlot.shortcut,
    saveTextShortcut: textSlot.save,
    autoSend,
    setAutoSend,
    ...quickAnswer,
    ...mouse,
    captureMessage,
    savingCapture,
    available: nativeAvailable,
    saveShortcut,
  };
}
