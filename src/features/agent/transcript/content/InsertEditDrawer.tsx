import { useCallback, useEffect, useId, useRef, useState, type RefObject } from "react";
import { Icon, Text, VisuallyHidden } from "../../../../shared/ui";

export type InsertEditDrawerProps = {
  initialValue: string;
  targetLabel: string | null;
  sending: boolean;
  onInsertPlain: (text: string) => void;
  onInsertMarkdown: (text: string) => void;
  onCancel: () => void;
};

const TARGET_REFRESH_MS = 1500;

export function deriveTargetLabel(raw: string | null | undefined): string | null {
  const trimmed = raw?.trim();
  if (!trimmed) return null;
  const segments = trimmed
    .split(/\s+[-–—|]\s+/)
    .map((part) => part.trim())
    .filter(Boolean);
  const candidate = segments.length > 0 ? segments[segments.length - 1] : trimmed;
  return candidate.length > 36 ? `${candidate.slice(0, 35)}…` : candidate;
}

export function useTargetAppLabel(
  targetAppName: string | null | undefined,
  getTargetTitle?: () => Promise<string | null>,
) {
  const [fetched, setFetched] = useState<string | null>(null);
  const inFlight = useRef(false);
  const lastFetchedAt = useRef(0);
  const mounted = useRef(true);

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  const refresh = useCallback(() => {
    if (targetAppName || !getTargetTitle || inFlight.current) return;
    if (Date.now() - lastFetchedAt.current < TARGET_REFRESH_MS) return;
    inFlight.current = true;
    void getTargetTitle()
      .then((title) => mounted.current && setFetched(title))
      .catch(() => {})
      .finally(() => {
        inFlight.current = false;
        lastFetchedAt.current = Date.now();
      });
  }, [targetAppName, getTargetTitle]);

  return { label: deriveTargetLabel(targetAppName ?? fetched), refresh };
}

export function InsertOptionsMenu({
  containerRef,
  triggerRef,
  onInsertRawMarkdown,
  onEditBeforeInsert,
  onClose,
}: {
  containerRef: RefObject<HTMLElement | null>;
  triggerRef: RefObject<HTMLButtonElement | null>;
  onInsertRawMarkdown: () => void;
  onEditBeforeInsert: () => void;
  onClose: () => void;
}) {
  useEffect(() => {
    const onPointerDown = (event: PointerEvent) => {
      if (!containerRef.current?.contains(event.target as Node)) onClose();
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.preventDefault();
      event.stopPropagation();
      onClose();
      triggerRef.current?.focus({ preventScroll: true });
    };
    document.addEventListener("pointerdown", onPointerDown);
    document.addEventListener("keydown", onKeyDown, true);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown);
      document.removeEventListener("keydown", onKeyDown, true);
    };
  }, [containerRef, triggerRef, onClose]);

  const itemClass =
    "flex items-center gap-2 rounded-otto-chip border-0 bg-transparent px-2 py-1.5 text-left text-otto-xs text-otto-text-soft-white hover:bg-otto-control-hover";

  return (
    <div
      role="menu"
      className="absolute bottom-full left-0 z-30 mb-1.5 flex min-w-[168px] flex-col rounded-otto-panel border border-otto-line-strong bg-otto-surface p-1 shadow-lg"
    >
      <button type="button" role="menuitem" onClick={onInsertRawMarkdown} className={itemClass}>
        <Icon name="code" size={12} className="text-otto-text-tertiary" />
        <span>Insert raw Markdown</span>
      </button>
      <button type="button" role="menuitem" onClick={onEditBeforeInsert} className={itemClass}>
        <Icon name="rename" size={12} className="text-otto-text-tertiary" />
        <span>Edit before insert</span>
      </button>
    </div>
  );
}

export function InsertEditDrawer({
  initialValue,
  targetLabel,
  sending,
  onInsertPlain,
  onInsertMarkdown,
  onCancel,
}: InsertEditDrawerProps) {
  const [draft, setDraft] = useState(initialValue);
  const textareaId = useId();
  const inputRef = useRef<HTMLTextAreaElement>(null);

  useEffect(() => setDraft(initialValue), [initialValue]);
  useEffect(() => inputRef.current?.focus({ preventScroll: true }), []);

  const canSend = draft.trim().length > 0 && !sending;
  return (
    <div className="mt-1 flex w-full basis-full flex-col gap-2 rounded-otto-panel border border-otto-line-mid bg-otto-nav-bg p-2.5">
      <div className="flex items-center justify-between gap-2">
        <Text as="span" variant="caption" className="text-otto-text-secondary">
          {targetLabel ? `Edit before insert · ${targetLabel}` : "Edit before insert"}
        </Text>
        <Text as="span" variant="caption" className="text-otto-text-tertiary">
          Ctrl+Enter to insert
        </Text>
      </div>
      <VisuallyHidden htmlFor={textareaId}>Edit text before inserting</VisuallyHidden>
      <textarea
        ref={inputRef}
        id={textareaId}
        rows={4}
        value={draft}
        disabled={sending}
        onChange={(event) => setDraft(event.target.value)}
        onKeyDown={(event) => {
          if (event.key === "Escape") {
            event.preventDefault();
            event.stopPropagation();
            onCancel();
          } else if ((event.ctrlKey || event.metaKey) && event.key === "Enter" && canSend) {
            event.preventDefault();
            onInsertPlain(draft);
          }
        }}
        className="otto-scrollbar-hidden w-full resize-y rounded-otto-chip border border-otto-line bg-otto-field-deep px-2.5 py-2 text-otto-sm text-otto-text-soft-white focus:border-otto-line-focused focus:outline-none disabled:opacity-60"
      />
      <div className="flex flex-wrap items-center justify-end gap-1.5">
        <button
          type="button"
          onClick={onCancel}
          className="h-7 rounded-otto-chip border-0 bg-transparent px-2.5 text-otto-xs text-otto-muted-strong transition-colors duration-150 hover:bg-otto-control hover:text-otto-text"
        >
          Cancel
        </button>
        <button
          type="button"
          disabled={!canSend}
          onClick={() => onInsertMarkdown(draft)}
          className="inline-flex h-7 items-center gap-1 rounded-otto-chip border border-otto-line-mid bg-otto-control px-2.5 text-otto-xs text-otto-control-text transition-colors duration-150 hover:bg-otto-control-hover disabled:opacity-50"
        >
          <Icon name="code" size={12} />
          <span>Insert Markdown</span>
        </button>
        <button
          type="button"
          disabled={!canSend}
          onClick={() => onInsertPlain(draft)}
          className="inline-flex h-7 items-center gap-1 rounded-otto-chip border-0 bg-otto-invert-bg px-2.5 text-otto-xs font-medium text-otto-invert-text transition-colors duration-150 hover:bg-otto-invert-bg-hover disabled:opacity-50"
        >
          <Icon name="send" size={12} />
          <span>{sending ? "Sending" : "Insert"}</span>
        </button>
      </div>
    </div>
  );
}
