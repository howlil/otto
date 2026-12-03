import { useCallback, useEffect, useMemo, useState, type RefObject } from "react";
import type { AgentSnapshot } from "../../../platform/tauri";

export function useTranscriptSearch({
  messages,
  feedRef,
  seedQuery,
  onConsumeSeed,
}: {
  messages: AgentSnapshot["messages"];
  feedRef: RefObject<HTMLDivElement | null>;
  seedQuery?: string | null;
  onConsumeSeed?: () => void;
}) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [activeIndex, setActiveIndex] = useState(0);

  useEffect(() => {
    const trimmed = seedQuery?.trim();
    if (!trimmed) return;
    setQuery(trimmed);
    setActiveIndex(0);
    setOpen(true);
    onConsumeSeed?.();
  }, [onConsumeSeed, seedQuery]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && !event.altKey && event.key.toLowerCase() === "f") {
        if (messages.length === 0) return;
        event.preventDefault();
        setOpen(true);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [messages.length]);

  const matchingIds = useMemo(() => {
    const needle = query.trim().toLowerCase();
    if (!open || !needle) return [];
    return messages
      .filter((message) => message.text.toLowerCase().includes(needle))
      .map((message) => message.id);
  }, [messages, open, query]);

  const boundedIndex =
    matchingIds.length > 0
      ? ((activeIndex % matchingIds.length) + matchingIds.length) % matchingIds.length
      : 0;
  const activeMessageId = matchingIds[boundedIndex] ?? null;

  useEffect(() => {
    if (!open || !activeMessageId || !feedRef.current) return;
    const escaped =
      typeof CSS !== "undefined" && typeof CSS.escape === "function"
        ? CSS.escape(activeMessageId)
        : activeMessageId.replaceAll('"', '\\"');
    const target = feedRef.current.querySelector<HTMLElement>(`[data-message-id="${escaped}"]`);
    target?.scrollIntoView({ block: "nearest", behavior: "smooth" });
  }, [activeMessageId, feedRef, open]);

  const onQueryChange = useCallback((next: string) => {
    setQuery(next);
    setActiveIndex(0);
  }, []);

  const onNext = useCallback(() => {
    if (matchingIds.length === 0) return;
    setActiveIndex((current) => (current + 1) % matchingIds.length);
  }, [matchingIds.length]);

  const onPrev = useCallback(() => {
    if (matchingIds.length === 0) return;
    setActiveIndex((current) => (current - 1 + matchingIds.length) % matchingIds.length);
  }, [matchingIds.length]);

  const onClose = useCallback(() => {
    setOpen(false);
    setQuery("");
    setActiveIndex(0);
  }, []);

  return {
    open,
    query,
    matchCount: matchingIds.length,
    activeMatchIndex: boundedIndex,
    activeMessageId,
    onQueryChange,
    onNext,
    onPrev,
    onClose,
  };
}
