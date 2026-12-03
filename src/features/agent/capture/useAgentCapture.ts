import { useCallback } from "react";
import {
  captureAgentNow,
  getCaptureTargetTitle,
  insertAgentText,
  type CaptureSource,
  type InsertFormat,
  type StagedCapture,
} from "../../../platform/tauri/capture";
import {
  captureAgentSourceNow,
  clearStagedCapture,
  getStagedImagePreview,
  removeStagedCapture,
  stageAgentImage,
  stageAgentQuote,
  stageHistoryContext,
  updateStagedText,
} from "../../../platform/tauri/capture-staged";
import { readImageFileAsPngBase64 } from "./quick-actions";

export function useAgentCapture() {
  const captureNow = useCallback((source?: CaptureSource) => {
    if (source) return captureAgentSourceNow(source);
    return captureAgentNow();
  }, []);
  const insertText = useCallback(
    (text: string, format?: InsertFormat) => insertAgentText(text, format),
    [],
  );
  const getInsertTargetTitle = useCallback(() => getCaptureTargetTitle().catch(() => null), []);
  const stageImage = useCallback(async (file: Blob, label?: string): Promise<StagedCapture> => {
    const pngBase64 = await readImageFileAsPngBase64(file);
    return stageAgentImage(pngBase64, label);
  }, []);
  const stageQuote = useCallback(
    (text: string, label?: string) => stageAgentQuote(text, label),
    [],
  );
  const attachHistoryContext = useCallback(
    (conversationId: string, messageIds?: string[]) =>
      stageHistoryContext(conversationId, messageIds),
    [],
  );
  const clearStaged = useCallback(() => clearStagedCapture(), []);
  const removeStaged = useCallback((id: number) => removeStagedCapture(id), []);
  const editStagedText = useCallback((id: number, text: string) => updateStagedText(id, text), []);
  const loadStagedImage = useCallback((id: number) => getStagedImagePreview(id), []);
  return {
    captureNow,
    insertText,
    getInsertTargetTitle,
    stageImage,
    stageQuote,
    attachHistoryContext,
    clearStaged,
    removeStaged,
    editStagedText,
    loadStagedImage,
  };
}
