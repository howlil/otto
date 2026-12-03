import { useEffect, useState } from "react";
import type { AgentConversationDetail } from "../../../platform/tauri";
import { Button, Icon, Text } from "../../../shared/ui";

export type HistoryContextPickerProps = {
  conversationId: string;
  selectedMessageIds: string[];
  onLoadDetail: (id: string) => Promise<AgentConversationDetail | null>;
  onSave: (conversationId: string, selectedMessageIds: string[]) => Promise<void>;
  onClose: () => void;
};

type LoadState = { detail: AgentConversationDetail | null; loading: boolean; error: string | null };
const LOAD_ERR = "Could not load conversation messages.";
const PANEL_CLS =
  "mt-1.5 flex flex-col gap-1.5 rounded-otto-control border border-otto-line bg-otto-field-deep p-2";
const ROW_ON =
  "flex cursor-pointer items-start gap-2 rounded-otto-chip border border-otto-line-focused bg-otto-selected px-2 py-1.5 text-otto-text-bright transition-colors duration-150";
const ROW_OFF =
  "flex cursor-pointer items-start gap-2 rounded-otto-chip border border-otto-line-soft bg-otto-control/60 px-2 py-1.5 text-otto-text-secondary transition-colors duration-150 hover:bg-otto-control-hover";
const BOX_ON =
  "mt-0.5 grid h-3.5 w-3.5 shrink-0 place-items-center rounded border border-otto-invert-line bg-otto-invert-bg text-otto-invert-text";
const BOX_OFF =
  "mt-0.5 grid h-3.5 w-3.5 shrink-0 place-items-center rounded border border-otto-line-strong bg-otto-field-deep text-transparent";

function useLoadedConversation(
  conversationId: string,
  onLoadDetail: (id: string) => Promise<AgentConversationDetail | null>,
): LoadState {
  const [state, setState] = useState<LoadState>({ detail: null, loading: true, error: null });
  useEffect(() => {
    let active = true;
    setState({ detail: null, loading: true, error: null });
    const fail = () => setState({ detail: null, loading: false, error: LOAD_ERR });
    void onLoadDetail(conversationId)
      .then((detail) => {
        if (!active) return;
        if (detail) setState({ detail, loading: false, error: null });
        else fail();
      })
      .catch(() => active && fail());
    return () => {
      active = false;
    };
  }, [conversationId, onLoadDetail]);
  return state;
}

function MessagePickRow({
  message,
  checked,
  onToggle,
}: {
  message: AgentConversationDetail["messages"][number];
  checked: boolean;
  onToggle: () => void;
}) {
  const single = message.text.replace(/\s+/g, " ").trim();
  const preview = single.length > 140 ? `${single.slice(0, 140)}…` : single;
  return (
    <label className={checked ? ROW_ON : ROW_OFF}>
      <input type="checkbox" checked={checked} onChange={onToggle} className="sr-only" />
      <span aria-hidden className={checked ? BOX_ON : BOX_OFF}>
        <Icon name="check" size={10} />
      </span>
      <span className="min-w-0 flex-1 text-otto-xs leading-[1.4]">
        <span className="mr-1.5 rounded bg-otto-raised-soft px-1 py-0.5 font-medium text-otto-text-tertiary">
          {message.role === "user" ? "You" : "Otto"}
        </span>
        <span className="break-words text-otto-text-secondary">{preview}</span>
      </span>
    </label>
  );
}

export function HistoryContextPicker({
  conversationId,
  selectedMessageIds,
  onLoadDetail,
  onSave,
  onClose,
}: HistoryContextPickerProps) {
  const { detail, loading, error } = useLoadedConversation(conversationId, onLoadDetail);
  const [selected, setSelected] = useState<Set<string>>(() => new Set(selectedMessageIds));
  const [saving, setSaving] = useState(false);
  const [saveError, setSaveError] = useState<string | null>(null);

  useEffect(() => setSelected(new Set(selectedMessageIds)), [selectedMessageIds]);
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.preventDefault();
      event.stopPropagation();
      onClose();
    };
    document.addEventListener("keydown", onKeyDown, true);
    return () => document.removeEventListener("keydown", onKeyDown, true);
  }, [onClose]);

  const toggle = (id: string) =>
    setSelected((cur) => {
      const next = new Set(cur);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });

  const handleSave = async () => {
    setSaving(true);
    setSaveError(null);
    const ids = detail
      ? detail.messages.filter((m) => selected.has(m.id)).map((m) => m.id)
      : [...selected];
    try {
      await onSave(conversationId, ids);
      onClose();
    } catch {
      setSaveError("Could not update attached messages.");
    } finally {
      setSaving(false);
    }
  };

  const total = detail?.messages.length ?? 0;
  const countLabel =
    selected.size === 0 ? "Smart default excerpt" : `${selected.size} of ${total} selected`;
  const clearAll = () => setSelected(new Set());
  const selectAll = () => detail && setSelected(new Set(detail.messages.map((m) => m.id)));
  const saveClick = () => void handleSave();
  const errText = saveError ?? error;

  return (
    <div className={PANEL_CLS}>
      <div className="flex items-center justify-between gap-2">
        <Text as="span" variant="caption" className="min-w-0 truncate text-otto-text-secondary">
          {countLabel}
        </Text>
        <div className="flex shrink-0 items-center gap-1">
          {selected.size > 0 && (
            <Button variant="quiet" size="xs" className="h-6 px-1.5" onClick={clearAll}>
              Use default
            </Button>
          )}
          {detail && selected.size < total && (
            <Button variant="quiet" size="xs" className="h-6 px-1.5" onClick={selectAll}>
              Select all
            </Button>
          )}
        </div>
      </div>
      {loading && (
        <p className="m-0 py-2 text-otto-xs text-otto-text-tertiary">Loading messages…</p>
      )}
      {errText && <p className="m-0 text-otto-xs text-otto-danger-detail">{errText}</p>}
      {!loading && detail && (
        <div className="otto-scrollbar-hidden flex max-h-[168px] flex-col gap-1 overflow-y-auto">
          {detail.messages.map((m) => (
            <MessagePickRow
              key={m.id}
              message={m}
              checked={selected.has(m.id)}
              onToggle={() => toggle(m.id)}
            />
          ))}
        </div>
      )}
      <div className="flex items-center justify-between gap-2 pt-0.5">
        <span className="text-otto-xs text-otto-text-tertiary">
          {selected.size === 0 ? "Unchecked uses latest excerpt" : "Esc to close"}
        </span>
        <div className="flex items-center gap-1">
          <Button variant="quiet" size="xs" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" size="xs" disabled={loading || saving} onClick={saveClick}>
            Save
          </Button>
        </div>
      </div>
    </div>
  );
}
