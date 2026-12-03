import { useCallback, useEffect, useRef, useState } from "react";
import { nativeAvailable } from "../../../platform/tauri/runtime";
import type { AgentPanelModel } from "../model/view-model";
import { useCloseHistoryOnStagedCapture } from "./useAgentPanelHandlers";

export function useAgentPanelHistory(
  agent: AgentPanelModel,
  historyOpen: boolean,
  setHistoryOpen: (open: boolean) => void,
) {
  const [searchSeed, setSearchSeed] = useState<string | null>(null);
  const initialLoaded = useRef(false);
  const { refresh } = agent.history;
  const messageCount = agent.snapshot.messages.length;

  useEffect(() => {
    if (historyOpen) void refresh();
  }, [historyOpen, refresh]);
  useEffect(() => {
    if (!nativeAvailable || initialLoaded.current || messageCount > 0) return;
    initialLoaded.current = true;
    void refresh();
  }, [messageCount, refresh]);
  useCloseHistoryOnStagedCapture(
    agent.snapshot.capture.staged?.id ?? null,
    historyOpen,
    setHistoryOpen,
  );

  const onConsumeSearchSeed = useCallback(() => setSearchSeed(null), []);
  const onHistoryDone = useCallback(
    (openedQuery?: string) => {
      if (openedQuery?.trim()) setSearchSeed(openedQuery.trim());
      setHistoryOpen(false);
    },
    [setHistoryOpen],
  );
  const { attachHistoryContext, stageQuote } = agent;
  const onAttachFromHistory = useCallback(
    (id: string) => {
      void attachHistoryContext?.(id);
      setHistoryOpen(false);
    },
    [attachHistoryContext, setHistoryOpen],
  );
  const onQuoteFromHistory = useCallback(
    (text: string) => {
      void stageQuote?.(text);
      setHistoryOpen(false);
    },
    [stageQuote, setHistoryOpen],
  );
  return {
    searchSeed,
    onConsumeSearchSeed,
    onHistoryDone,
    onAttachFromHistory,
    onQuoteFromHistory,
  };
}
