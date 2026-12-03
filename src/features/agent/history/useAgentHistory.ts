import { useCallback, useEffect, useRef, useState, type RefObject } from "react";
import {
  deleteAgentHistory,
  deleteAllAgentHistory,
  openAgentHistory,
  renameAgentHistory,
  type AgentConversationDetail,
  type AgentSnapshot,
} from "../../../platform/tauri/agent";
import {
  exportAgentHistoryMarkdown,
  peekAgentHistory,
  pinAgentHistory,
  searchAgentHistory,
} from "../../../platform/tauri/agent-controls";
import { nativeAvailable } from "../../../platform/tauri/runtime";
import { AgentHistoryController, type HistoryList } from "./agent-history";

function useHistoryExport(controller: RefObject<AgentHistoryController | null>) {
  const [exportedId, setExportedId] = useState<string | null>(null);
  const [exportError, setExportError] = useState<string | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  useEffect(
    () => () => {
      if (timer.current) clearTimeout(timer.current);
    },
    [],
  );

  const exportMarkdown = useCallback(
    async (id: string) => {
      const owner = controller.current;
      if (!owner) return false;
      setExportError(null);
      const result = await owner.exportMarkdown(id);
      if (!result.ok) return false;
      try {
        await navigator.clipboard.writeText(result.markdown);
        setExportedId(id);
        if (timer.current) clearTimeout(timer.current);
        timer.current = setTimeout(() => setExportedId(null), 1800);
        return true;
      } catch {
        setExportError("Could not copy exported Markdown to the clipboard.");
        return false;
      }
    },
    [controller],
  );
  const clearExportError = useCallback(() => setExportError(null), []);
  return { exportedId, exportError, exportMarkdown, clearExportError };
}

function useHistorySearchSync(
  controller: RefObject<AgentHistoryController | null>,
  query: string,
  setServerFiltered: (filtered: boolean) => void,
) {
  const initialized = useRef(false);
  useEffect(() => {
    if (!nativeAvailable || !controller.current) return;
    if (!initialized.current) {
      initialized.current = true;
      return;
    }
    const trimmed = query.trim();
    const timer = setTimeout(
      () => {
        void controller.current?.search(trimmed).then((ok) => {
          if (ok) setServerFiltered(trimmed.length > 0);
        });
      },
      trimmed.length > 0 ? 140 : 0,
    );
    return () => clearTimeout(timer);
  }, [controller, query, setServerFiltered]);
}

function useHistoryMutations(
  controller: RefObject<AgentHistoryController | null>,
  clearExportError: () => void,
) {
  const run = useCallback(
    async (task: (owner: AgentHistoryController) => Promise<{ ok: boolean }>) => {
      clearExportError();
      const owner = controller.current;
      return owner ? (await task(owner)).ok : false;
    },
    [clearExportError, controller],
  );
  const rename = useCallback((id: string, title: string) => run((o) => o.rename(id, title)), [run]);
  const remove = useCallback((id: string) => run((o) => o.delete(id)), [run]);
  const removeAll = useCallback(() => run((o) => o.deleteAll()), [run]);
  const pin = useCallback((id: string, pinned: boolean) => run((o) => o.pin(id, pinned)), [run]);
  const peek = useCallback(
    async (id: string): Promise<AgentConversationDetail | null> => {
      const result = await controller.current?.peek(id);
      return result?.ok ? result.detail : null;
    },
    [controller],
  );
  return { rename, remove, removeAll, pin, peek };
}

export function useAgentHistory({
  onOpened,
}: {
  onOpened: (snapshot: AgentSnapshot, searchQuery?: string) => void;
}) {
  const [history, setHistory] = useState<HistoryList>({ items: [], loading: false, error: null });
  const [query, setQuery] = useState("");
  const [lastQuery, setLastQuery] = useState("");
  const [serverFiltered, setServerFiltered] = useState(false);
  const controller = useRef<AgentHistoryController | null>(null);
  const queryRef = useRef(query);
  queryRef.current = query;
  const onOpenedRef = useRef(onOpened);
  onOpenedRef.current = onOpened;
  const exportState = useHistoryExport(controller);
  const mutations = useHistoryMutations(controller, exportState.clearExportError);
  useHistorySearchSync(controller, query, setServerFiltered);

  useEffect(() => {
    if (!nativeAvailable) return;
    const owner = new AgentHistoryController({
      list: searchAgentHistory,
      open: openAgentHistory,
      rename: renameAgentHistory,
      delete: deleteAgentHistory,
      deleteAll: deleteAllAgentHistory,
      exportMarkdown: exportAgentHistoryMarkdown,
      pin: pinAgentHistory,
      peek: peekAgentHistory,
      publish: setHistory,
    });
    controller.current = owner;
    return () => {
      owner.dispose();
      if (controller.current === owner) controller.current = null;
    };
  }, []);

  const refresh = useCallback(async () => {
    exportState.clearExportError();
    await controller.current?.refresh(query);
    setServerFiltered(nativeAvailable && query.trim().length > 0);
  }, [exportState.clearExportError, query]);

  const open = useCallback(
    async (id: string) => {
      const owner = controller.current;
      if (!owner) return false;
      exportState.clearExportError();
      const result = await owner.open(id);
      if (result.state !== "ok" || controller.current !== owner) return false;
      const trimmed = queryRef.current.trim();
      setLastQuery(trimmed);
      onOpenedRef.current(result.snapshot, trimmed || undefined);
      return true;
    },
    [exportState.clearExportError],
  );

  return {
    conversations: history.items,
    query,
    setQuery,
    lastQuery,
    serverFiltered,
    exportedId: exportState.exportedId,
    pending: history.loading,
    error: exportState.exportError ?? history.error,
    refresh,
    open,
    ...mutations,
    exportMarkdown: exportState.exportMarkdown,
  };
}
