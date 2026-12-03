import { useEffect, useLayoutEffect, useRef, useState, type RefObject } from "react";
import type { AgentConversationDetail, AgentConversationSummary } from "../../../platform/tauri";
import { StatusMessage, useTransitionActive } from "../../../shared/ui";
import type { AgentHistoryModel } from "../model/view-model";
import { filterConversations, normalizeTitle, orderConversations } from "./history-model";
import { HistoryDeleteAllPrompt } from "./HistoryDeleteAllPrompt";
import { HistoryRows } from "./HistoryRows";
import { HistoryEmptyState, HistoryToolbar } from "./HistoryToolbar";

const ERROR_BOX =
  "mb-2.5 rounded-otto-panel border border-otto-danger bg-otto-field-deep p-2.5 text-otto-danger-detail";

type RowEdit =
  | { kind: "rename"; id: string; draft: string }
  | { kind: "confirm"; id: string }
  | null;

export type HistoryProps = {
  history: AgentHistoryModel & {
    pin?: (id: string, pinned: boolean) => Promise<boolean>;
    peek?: (id: string) => Promise<AgentConversationDetail | null>;
  };
  activeConversationId?: string | null;
  busy: boolean;
  onDone: (openedQuery?: string) => void;
  onMeasured: (height: number) => void;
  onPin?: (id: string, pinned: boolean) => void;
  onPeek?: (id: string) => Promise<AgentConversationDetail | null>;
  onAttachContext?: (id: string) => void;
  onQuoteMessage?: (text: string) => void;
};

function useHistoryViewportMeasure(
  active: boolean,
  viewport: RefObject<HTMLDivElement | null>,
  onMeasured: (height: number) => void,
) {
  useLayoutEffect(() => {
    const element = viewport.current;
    if (!active || !element) return;
    const measure = () =>
      onMeasured(72 + (element.firstElementChild?.scrollHeight ?? element.scrollHeight) + 16);
    measure();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    if (element.firstElementChild) observer.observe(element.firstElementChild);
    return () => observer.disconnect();
  }, [active, viewport, onMeasured]);
}

function HistoryListSection(
  props: HistoryProps & {
    rows: AgentConversationSummary[];
    confirmAll: boolean;
    setConfirmAll: (next: boolean) => void;
  },
) {
  const { history, activeConversationId = null, busy, onDone, rows } = props;
  const [edit, setEdit] = useState<RowEdit>(null);
  const renameInput = useRef<HTMLInputElement>(null);
  const renamingId = edit?.kind === "rename" ? edit.id : null;
  const confirmId = edit?.kind === "confirm" ? edit.id : null;
  const titleDraft = edit?.kind === "rename" ? edit.draft : "";

  useEffect(() => {
    if (renamingId) renameInput.current?.focus({ preventScroll: true });
  }, [renamingId]);

  const disabled = busy || history.pending;
  const pinFn =
    props.onPin ??
    (history.pin ? (id: string, p: boolean) => void history.pin?.(id, p) : undefined);

  return (
    <div className="min-w-0">
      {props.confirmAll && history.conversations.length > 0 && (
        <HistoryDeleteAllPrompt
          disabled={disabled}
          onConfirm={async () => {
            if (await history.removeAll()) props.setConfirmAll(false);
          }}
          onCancel={() => props.setConfirmAll(false)}
        />
      )}
      {history.error && (
        <StatusMessage
          tone="error"
          className={ERROR_BOX}
          action={{ label: "Retry", onClick: () => void history.refresh() }}
        >
          {history.error}
        </StatusMessage>
      )}
      {!history.error && rows.length === 0 && (
        <HistoryEmptyState
          hasQuery={history.query.trim().length > 0}
          onClearSearch={() => history.setQuery("")}
        />
      )}
      <HistoryRows
        rows={rows}
        activeConversationId={activeConversationId}
        exportedId={history.exportedId}
        now={Date.now()}
        disabled={disabled}
        busy={busy}
        pending={history.pending}
        titleDraft={titleDraft}
        renameInput={renameInput}
        renamingId={renamingId}
        confirmId={confirmId}
        onDraft={(draft) => setEdit((cur) => (cur?.kind === "rename" ? { ...cur, draft } : cur))}
        onOpen={(id) => {
          const trimmed = history.query.trim();
          void history.open(id).then((opened) => opened && onDone(trimmed || undefined));
        }}
        onExport={history.exportMarkdown ? (id) => void history.exportMarkdown?.(id) : undefined}
        onPin={pinFn}
        onPeek={props.onPeek ?? history.peek}
        onAttachContext={props.onAttachContext}
        onQuoteMessage={props.onQuoteMessage}
        onStartRename={(c) => setEdit({ kind: "rename", id: c.id, draft: c.title })}
        onCommitRename={(id) => {
          setEdit(null);
          if (normalizeTitle(titleDraft)) void history.rename(id, titleDraft);
        }}
        onCancelRename={() => setEdit(null)}
        onStartDelete={(id) => setEdit({ kind: "confirm", id })}
        onConfirmDelete={(id) => {
          setEdit(null);
          void history.remove(id);
        }}
        onCancelDelete={() => setEdit(null)}
      />
    </div>
  );
}

export function History(props: HistoryProps) {
  const { history, busy, onMeasured } = props;
  const active = useTransitionActive();
  const [confirmAll, setConfirmAll] = useState(false);
  const viewport = useRef<HTMLDivElement>(null);
  const ordered = orderConversations(history.conversations);
  const rows = history.serverFiltered ? ordered : filterConversations(ordered, history.query);
  useHistoryViewportMeasure(active, viewport, onMeasured);

  return (
    <section className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
      <HistoryToolbar
        query={history.query}
        setQuery={history.setQuery}
        pending={history.pending}
        busy={busy}
        totalCount={history.conversations.length}
        matchedCount={rows.length}
        onRefresh={() => void history.refresh()}
        onDeleteAll={() => setConfirmAll(true)}
      />
      <div
        ref={viewport}
        className="otto-scrollbar-hidden min-h-0 min-w-0 flex-1 overflow-y-auto px-[15px] pb-3 [overscroll-behavior:contain]"
      >
        <HistoryListSection
          {...props}
          rows={rows}
          confirmAll={confirmAll}
          setConfirmAll={setConfirmAll}
        />
      </div>
    </section>
  );
}
