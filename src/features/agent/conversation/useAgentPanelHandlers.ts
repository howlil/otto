import { useEffect, useRef, useState } from "react";
import type { CaptureSource } from "../../../platform/tauri";
import type { AgentPanelModel } from "../model/view-model";

function toCaptureError(error: unknown, fallback: string): string {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  return fallback;
}

export function usePanelCaptureHandlers(agent: AgentPanelModel) {
  const [captureActionError, setCaptureActionError] = useState<string | null>(null);

  const onCapture = () => {
    setCaptureActionError(null);
    void agent
      .captureNow()
      .catch((err: unknown) =>
        setCaptureActionError(toCaptureError(err, "Screen capture is unavailable.")),
      );
  };

  const onCaptureSource = (nextSource: Exclude<CaptureSource, "selectedText">) => {
    setCaptureActionError(null);
    void agent.capture?.selectSource?.(nextSource);
    void agent
      .captureNow(nextSource)
      .catch((err: unknown) =>
        setCaptureActionError(toCaptureError(err, "Screen capture is unavailable.")),
      );
  };

  const onStageImage = (file: File) => {
    setCaptureActionError(null);
    if (!agent.readiness.imageTransport) {
      setCaptureActionError(
        "The selected AI engine only accepts text. Switch to an image-capable engine or use Selected text capture.",
      );
      return;
    }
    void agent
      .stageImage?.(file, file.name ? `Pasted image · ${file.name}` : "Pasted image")
      .catch((err: unknown) =>
        setCaptureActionError(toCaptureError(err, "Could not attach image.")),
      );
  };

  return { captureActionError, onCapture, onCaptureSource, onStageImage };
}

export function useCloseHistoryOnStagedCapture(
  stagedId: number | null,
  historyOpen: boolean,
  setHistoryOpen: (open: boolean) => void,
) {
  const lastStagedId = useRef<number | null>(stagedId);
  useEffect(() => {
    const previousId = lastStagedId.current;
    lastStagedId.current = stagedId;
    if (stagedId !== null && stagedId !== previousId && historyOpen) {
      setHistoryOpen(false);
    }
  }, [stagedId, historyOpen, setHistoryOpen]);
}
