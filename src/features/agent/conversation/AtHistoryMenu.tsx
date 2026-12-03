import { useEffect, useId, useRef, type RefObject } from "react";
import type { AgentConversationSummary } from "../../../platform/tauri";
import { Icon, Text } from "../../../shared/ui";
import { orderConversations, updatedLabel } from "../history/history-model";
import { usePopoverFit } from "./popover-fit";

export type AtHistoryMenuProps = {
  open: boolean;
  query: string;
  conversations: AgentConversationSummary[];
  activeIndex: number;
  anchorRef: RefObject<HTMLElement | null>;
  onSelect: (conversation: AgentConversationSummary) => void;
  onHover: (index: number) => void;
  onClose: () => void;
};

export function extractAtQuery(draft: string): { query: string; start: number } | null {
  const match = /(^|\s)@([^\s@]*)$/.exec(draft);
  if (!match) return null;
  return {
    query: match[2],
    start: match.index + match[1].length,
  };
}

export function filterAtHistoryItems(
  conversations: readonly AgentConversationSummary[],
  query: string,
): AgentConversationSummary[] {
  const ordered = orderConversations(conversations);
  const needle = query.trim().toLowerCase();
  const matched = needle
    ? ordered.filter((item) => `${item.title} ${item.preview ?? ""}`.toLowerCase().includes(needle))
    : ordered;
  return matched.slice(0, 8);
}

function AtHistoryOption({
  item,
  active,
  now,
  onSelect,
  onHover,
}: {
  item: AgentConversationSummary;
  active: boolean;
  now: number;
  onSelect: () => void;
  onHover: () => void;
}) {
  return (
    <button
      type="button"
      role="option"
      aria-selected={active}
      onMouseDown={(event) => event.preventDefault()}
      onMouseEnter={onHover}
      onClick={onSelect}
      className={`flex w-full items-center justify-between gap-2 rounded-otto-chip border-0 px-2.5 py-1.5 text-left transition-colors duration-150 ${
        active
          ? "bg-otto-selected text-otto-text-bright"
          : "bg-transparent text-otto-text-secondary hover:bg-otto-control"
      }`}
    >
      <span className="flex min-w-0 flex-1 items-center gap-1.5">
        <Icon
          name={item.pinned ? "pin" : "history"}
          size={12}
          className="shrink-0 text-otto-text-tertiary"
        />
        <span className="min-w-0 flex-1">
          <Text as="span" variant="status" className="block truncate text-otto-text-bright">
            {item.title}
          </Text>
          {item.preview && item.preview.toLowerCase() !== item.title.toLowerCase() && (
            <Text as="span" variant="caption" className="block truncate text-otto-text-tertiary">
              {item.preview}
            </Text>
          )}
        </span>
      </span>
      <Text as="span" variant="caption" className="shrink-0 tabular-nums text-otto-text-subtle">
        {updatedLabel(item.updatedAt, now)}
      </Text>
    </button>
  );
}

export function AtHistoryMenu({
  open,
  query,
  conversations,
  activeIndex,
  anchorRef,
  onSelect,
  onHover,
  onClose,
}: AtHistoryMenuProps) {
  const menuRef = useRef<HTMLDivElement>(null);
  const headingId = useId();
  const maxHeight = usePopoverFit(open, "bottom", menuRef);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (event: PointerEvent) => {
      const target = event.target as Node;
      if (menuRef.current?.contains(target) || anchorRef.current?.contains(target)) return;
      onClose();
    };
    document.addEventListener("pointerdown", onPointerDown);
    return () => document.removeEventListener("pointerdown", onPointerDown);
  }, [open, anchorRef, onClose]);

  if (!open) return null;
  const items = filterAtHistoryItems(conversations, query);
  const now = Date.now();

  return (
    <div
      ref={menuRef}
      role="listbox"
      aria-labelledby={headingId}
      style={maxHeight ? { maxHeight } : undefined}
      className="otto-scrollbar-hidden absolute inset-x-3 bottom-full z-30 mb-1.5 overflow-y-auto rounded-otto-card border border-otto-line-strong bg-otto-surface p-1.5 shadow-lg"
    >
      <div className="flex items-center justify-between gap-2 px-2 pb-1 pt-0.5">
        <Text as="span" id={headingId} variant="caption" className="text-otto-text-tertiary">
          Cite past conversation
        </Text>
        <Text as="span" variant="caption" className="text-otto-text-subtle">
          Enter to attach
        </Text>
      </div>
      {items.length === 0 ? (
        <Text as="p" variant="caption" className="m-0 px-2.5 py-2 text-otto-text-tertiary">
          No matching conversations
        </Text>
      ) : (
        items.map((item, index) => (
          <AtHistoryOption
            key={item.id}
            item={item}
            active={index === activeIndex}
            now={now}
            onHover={() => onHover(index)}
            onSelect={() => onSelect(item)}
          />
        ))
      )}
    </div>
  );
}
