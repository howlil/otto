import { useCallback, useEffect, useRef, useState } from "react";
import type { CaptureMouseTrigger } from "../../../platform/tauri/capture";
import { configureCaptureMouseTrigger } from "../../../platform/tauri/capture-staged";
import { nativeAvailable } from "../../../platform/tauri/runtime";

const STORAGE_KEY = "otto.capture.mouseTrigger";

function savedMouseTrigger(): CaptureMouseTrigger {
  try {
    const saved = localStorage.getItem(STORAGE_KEY);
    return saved === "tripleLeft" || saved === "middleClick" || saved === "sideButton"
      ? saved
      : "off";
  } catch {
    return "off";
  }
}

export function useCaptureMouseTrigger(onMessage: (message: string) => void) {
  const [mouseTrigger, setMouseTrigger] = useState<CaptureMouseTrigger>(savedMouseTrigger);
  const [mouseTriggerPending, setMouseTriggerPending] = useState(false);
  const locked = useRef(false);
  const initial = useRef(mouseTrigger);

  useEffect(() => {
    if (!nativeAvailable) return;
    let active = true;
    locked.current = true;
    setMouseTriggerPending(true);
    void configureCaptureMouseTrigger(initial.current)
      .catch((cause: unknown) => {
        if (!active) return;
        setMouseTrigger("off");
        if (initial.current !== "off") {
          onMessage(`Mouse trigger not confirmed: ${String(cause)}`);
        }
      })
      .finally(() => {
        if (active) {
          locked.current = false;
          setMouseTriggerPending(false);
        }
      });
    return () => {
      active = false;
    };
  }, [onMessage]);

  const selectMouseTrigger = useCallback(
    async (next: CaptureMouseTrigger) => {
      if (!nativeAvailable || locked.current) return;
      locked.current = true;
      setMouseTriggerPending(true);
      try {
        await configureCaptureMouseTrigger(next);
        setMouseTrigger(next);
        try {
          localStorage.setItem(STORAGE_KEY, next);
          onMessage("");
        } catch {
          onMessage("Mouse trigger active; preference could not be saved.");
        }
      } catch (cause) {
        onMessage(`Mouse trigger not confirmed: ${String(cause)}`);
      } finally {
        locked.current = false;
        setMouseTriggerPending(false);
      }
    },
    [onMessage],
  );

  return { mouseTrigger, selectMouseTrigger, mouseTriggerPending };
}
