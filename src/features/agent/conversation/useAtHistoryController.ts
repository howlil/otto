import { useCallback, useEffect, useMemo, useState, type KeyboardEvent } from "react";
import type { AgentConversationSummary } from "../../../platform/tauri";
import { extractAtQuery, filterAtHistoryItems } from "./AtHistoryMenu";

type NavAction = "next" | "prev" | "pick" | "close" | null;

const NAV_KEYS: Record<string, NavAction> = {
  ArrowDown: "next",
  ArrowUp: "prev",
  Enter: "pick",
  Tab: "pick",
  Escape: "close",
};

function navAction(key: string): NavAction {
  return NAV_KEYS[key] ?? null;
}

type NavContext = {
  items: AgentConversationSummary[];
  activeIndex: number;
  select: (conversation: AgentConversationSummary) => void;
  close: () => void;
  setActiveIndex: (update: (current: number) => number) => void;
};

function dispatchNav(action: NonNullable<NavAction>, ctx: NavContext) {
  const { items, activeIndex } = ctx;
  if (action === "close") {
    ctx.close();
    return;
  }
  if (action === "pick") {
    const picked = items[Math.min(activeIndex, items.length - 1)];
    if (picked) ctx.select(picked);
    return;
  }
  const step = action === "next" ? 1 : -1;
  ctx.setActiveIndex((current) => (current + step + items.length) % items.length);
}

export function useAtHistoryController({
  draft,
  setDraft,
  conversations,
  disabled,
  onAttachHistoryContext,
}: {
  draft: string;
  setDraft: (draft: string) => void;
  conversations: AgentConversationSummary[];
  disabled: boolean;
  onAttachHistoryContext?: (conversationId: string) => void;
}) {
  const match = useMemo(() => extractAtQuery(draft), [draft]);
  const [dismissedAt, setDismissedAt] = useState<string | null>(null);
  const [activeIndex, setActiveIndex] = useState(0);
  const query = match?.query ?? "";
  const start = match?.start ?? -1;
  const matchKey = match ? `${start}:${query}` : null;
  const available = !disabled && Boolean(onAttachHistoryContext) && conversations.length > 0;
  const open = matchKey !== null && available && dismissedAt !== matchKey;
  const items = useMemo(
    () => (open ? filterAtHistoryItems(conversations, query) : []),
    [conversations, open, query],
  );

  useEffect(() => {
    setActiveIndex(0);
    if (matchKey === null) setDismissedAt(null);
  }, [matchKey]);

  const close = useCallback(() => {
    if (matchKey) setDismissedAt(matchKey);
  }, [matchKey]);

  const select = useCallback(
    (conversation: AgentConversationSummary) => {
      if (!match || !onAttachHistoryContext) return;
      setDraft(draft.slice(0, match.start).replace(/\s+$/, ""));
      setActiveIndex(0);
      setDismissedAt(null);
      onAttachHistoryContext(conversation.id);
    },
    [draft, match, onAttachHistoryContext, setDraft],
  );

  const handleKeyDown = useCallback(
    (event: KeyboardEvent<HTMLTextAreaElement>): boolean => {
      if (!open) return false;
      const action = navAction(event.key);
      if (!action || (action !== "close" && items.length === 0)) return false;
      event.preventDefault();
      if (action === "close") event.stopPropagation();
      dispatchNav(action, { items, activeIndex, select, close, setActiveIndex });
      return true;
    },
    [activeIndex, close, items, open, select],
  );

  return { open, query, activeIndex, setActiveIndex, select, close, handleKeyDown };
}
