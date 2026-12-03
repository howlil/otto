import { useCallback, useEffect, useRef, useState, type RefObject } from "react";
import type { AgentConversationDetail, AgentConversationSummary } from "../../../platform/tauri";
import { Text } from "../../../shared/ui";
import { groupConversationsByDate } from "./history-model";
import { HistoryPeekDrawer } from "./HistoryPeekDrawer";
import { HistoryRow, type RowMode } from "./HistoryRow";

type PeekRecord = {
  peekId: string | null;
  detail: AgentConversationDetail | null;
  loading: boolean;
  error: string | null;
};

const EMPTY_PEEK: PeekRecord = { peekId: null, detail: null, loading: false, error: null };
const LOAD_ERR = "Could not load conversation preview.";

function useRowPeek(
  rows: AgentConversationSummary[],
  onPeek?: (id: string) => Promise<AgentConversationDetail | null>,
) {
  const [state, setState] = useState<PeekRecord>(EMPTY_PEEK);
  const seqRef = useRef(0);

  const close = useCallback(() => {
    seqRef.current += 1;
    setState(EMPTY_PEEK);
  }, []);

  useEffect(() => {
    if (state.peekId && !rows.some((row) => row.id === state.peekId)) close();
  }, [rows, state.peekId, close]);

  const toggle = useCallback(
    (id: string) => {
      if (!onPeek) return;
      if (state.peekId === id) {
        close();
        return;
      }
      const seq = ++seqRef.current;
      setState({ peekId: id, detail: null, loading: true, error: null });
      const fail = () => setState({ peekId: id, detail: null, loading: false, error: LOAD_ERR });
      void onPeek(id)
        .then((d) => {
          if (seq !== seqRef.current) return;
          if (d) setState({ peekId: id, detail: d, loading: false, error: null });
          else fail();
        })
        .catch(() => {
          if (seq === seqRef.current) fail();
        });
    },
    [close, onPeek, state.peekId],
  );

  return { ...state, toggle, close };
}

type HistoryRowsProps = {
  rows: AgentConversationSummary[];
  activeConversationId?: string | null;
  exportedId?: string | null;
  now: number;
  disabled: boolean;
  busy?: boolean;
  pending?: boolean;
  titleDraft: string;
  renameInput: RefObject<HTMLInputElement | null>;
  renamingId: string | null;
  confirmId: string | null;
  onDraft: (value: string) => void;
  onOpen: (id: string) => void;
  onExport?: (id: string) => void;
  onPin?: (id: string, pinned: boolean) => void;
  onPeek?: (id: string) => Promise<AgentConversationDetail | null>;
  onAttachContext?: (id: string) => void;
  onQuoteMessage?: (text: string) => void;
  onStartRename: (conversation: AgentConversationSummary) => void;
  onCommitRename: (id: string) => void;
  onCancelRename: () => void;
  onStartDelete: (id: string) => void;
  onConfirmDelete: (id: string) => void;
  onCancelDelete: () => void;
};

function resolveRowMode(id: string, renamingId: string | null, confirmId: string | null): RowMode {
  if (renamingId === id) return "rename";
  if (confirmId === id) return "confirm";
  return "row";
}

function resolveDeleteDisabled(
  props: Pick<HistoryRowsProps, "busy" | "pending" | "disabled">,
  isCurrent: boolean,
): boolean {
  if (props.busy === undefined && props.pending === undefined) return props.disabled;
  return Boolean(props.pending) || (Boolean(props.busy) && isCurrent);
}

function HistoryGroupItem({
  conversation,
  props,
  peek,
}: {
  conversation: AgentConversationSummary;
  props: HistoryRowsProps;
  peek: ReturnType<typeof useRowPeek>;
}) {
  const { id } = conversation;
  const isCurrent = props.activeConversationId === id;
  const isPeeked = Boolean(props.onPeek) && peek.peekId === id;

  return (
    <HistoryRow
      conversation={conversation}
      isCurrent={isCurrent}
      exported={props.exportedId === id}
      peeked={isPeeked}
      now={props.now}
      disabled={props.disabled}
      deleteDisabled={resolveDeleteDisabled(props, isCurrent)}
      titleDraft={props.titleDraft}
      renameRef={props.renameInput}
      onDraft={props.onDraft}
      mode={resolveRowMode(id, props.renamingId, props.confirmId)}
      onOpen={() => props.onOpen(id)}
      onExport={props.onExport ? () => props.onExport?.(id) : undefined}
      onPin={props.onPin ? () => props.onPin?.(id, !conversation.pinned) : undefined}
      onPeek={props.onPeek ? () => peek.toggle(id) : undefined}
      onAttachContext={props.onAttachContext ? () => props.onAttachContext?.(id) : undefined}
      onStartRename={() => props.onStartRename(conversation)}
      onCommitRename={() => props.onCommitRename(id)}
      onCancelRename={props.onCancelRename}
      onStartDelete={() => props.onStartDelete(id)}
      onConfirmDelete={() => props.onConfirmDelete(id)}
      onCancelDelete={props.onCancelDelete}
      peekDrawer={
        isPeeked ? (
          <HistoryPeekDrawer
            detail={peek.detail}
            loading={peek.loading}
            error={peek.error}
            onAttachContext={props.onAttachContext}
            onQuoteMessage={props.onQuoteMessage}
            onClose={peek.close}
          />
        ) : undefined
      }
    />
  );
}

export function HistoryRows(props: HistoryRowsProps) {
  const peek = useRowPeek(props.rows, props.onPeek);
  if (props.rows.length === 0) return null;
  const groups = groupConversationsByDate(props.rows, props.now);

  return (
    <div className="flex flex-col gap-3">
      {groups.map((group) => (
        <div key={group.label} className="min-w-0">
          <Text
            as="h3"
            variant="caption"
            className="m-0 mb-1.5 px-1 font-medium text-otto-text-tertiary"
          >
            {group.label}
          </Text>
          <ul className="m-0 flex list-none flex-col gap-1.5 p-0">
            {group.items.map((conversation) => (
              <HistoryGroupItem
                key={conversation.id}
                conversation={conversation}
                props={props}
                peek={peek}
              />
            ))}
          </ul>
        </div>
      ))}
    </div>
  );
}
