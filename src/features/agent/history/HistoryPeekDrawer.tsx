import { useEffect, useRef, useState } from "react";
import type { AgentConversationDetail } from "../../../platform/tauri";
import { Button, IconButton, Text } from "../../../shared/ui";
import { providerLabel } from "./history-model";

const DRAWER_CLS =
  "mt-2 flex flex-col gap-1.5 rounded-otto-control border border-otto-line bg-otto-field-deep p-2";
const LIST_CLS =
  "otto-scrollbar-hidden m-0 flex max-h-[200px] list-none flex-col gap-1.5 overflow-y-auto p-0";
const MSG_CLS = "m-0 mt-0.5 line-clamp-4 whitespace-pre-wrap break-words text-otto-text-secondary";
const ITEM_CLS = "rounded-otto-chip border border-otto-line-soft bg-otto-control/70 px-2 py-1.5";
const TINY_BTN = "h-6 w-6 rounded-otto-chip";

function PeekMessageItem({
  message,
  copied,
  onCopy,
  onQuote,
}: {
  message: AgentConversationDetail["messages"][number];
  copied: boolean;
  onCopy: () => void;
  onQuote?: () => void;
}) {
  const speaker = message.role === "user" ? "You" : "Otto";
  const tone = message.role === "user" ? "text-otto-text-secondary" : "text-otto-text-tertiary";
  return (
    <li className={ITEM_CLS}>
      <div className="flex items-center justify-between gap-2">
        <Text as="span" variant="caption" className={`font-medium ${tone}`}>
          {speaker}
        </Text>
        <div className="flex items-center gap-0.5">
          <IconButton
            icon={copied ? "check" : "copy"}
            size={12}
            label={`Copy ${speaker} message`}
            title={copied ? "Copied" : "Copy message"}
            variant="quiet"
            className={TINY_BTN}
            onClick={onCopy}
          />
          {onQuote && (
            <IconButton
              icon="quote"
              size={12}
              label={`Quote ${speaker} message`}
              title="Quote in composer"
              variant="quiet"
              className={TINY_BTN}
              onClick={onQuote}
            />
          )}
        </div>
      </div>
      <Text as="p" variant="caption" className={MSG_CLS}>
        {message.text}
      </Text>
    </li>
  );
}

export function HistoryPeekDrawer({
  detail,
  loading,
  error,
  onAttachContext,
  onQuoteMessage,
  onClose,
}: {
  detail: AgentConversationDetail | null;
  loading: boolean;
  error: string | null;
  onAttachContext?: (id: string) => void;
  onQuoteMessage?: (text: string) => void;
  onClose: () => void;
}) {
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const timerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.preventDefault();
      event.stopPropagation();
      onClose();
    };
    document.addEventListener("keydown", onKeyDown, true);
    return () => {
      document.removeEventListener("keydown", onKeyDown, true);
      if (timerRef.current) clearTimeout(timerRef.current);
    };
  }, [onClose]);

  const copyMessage = (id: string, text: string) => {
    void navigator.clipboard?.writeText(text).then(() => {
      setCopiedId(id);
      if (timerRef.current) clearTimeout(timerRef.current);
      timerRef.current = setTimeout(() => setCopiedId(null), 1500);
    });
  };

  const count = detail?.messages.length ?? 0;
  const noun = count === 1 ? "message" : "messages";
  const summary = loading
    ? "Loading preview…"
    : detail
      ? `${count} ${noun} · ${providerLabel(detail.provider)}`
      : "Preview";

  return (
    <div className={DRAWER_CLS}>
      <div className="flex items-center justify-between gap-2">
        <Text as="span" variant="caption" className="min-w-0 truncate text-otto-text-tertiary">
          {summary}
        </Text>
        <div className="flex shrink-0 items-center gap-1">
          {detail && onAttachContext && (
            <Button
              variant="secondary"
              size="xs"
              icon="quote"
              iconSize={12}
              className="h-6 px-2"
              onClick={() => onAttachContext(detail.id)}
            >
              Use as context
            </Button>
          )}
          <IconButton
            icon="close"
            size={12}
            label="Close preview"
            title="Close preview"
            variant="quiet"
            className={TINY_BTN}
            onClick={onClose}
          />
        </div>
      </div>
      {error && (
        <Text as="p" variant="caption" className="m-0 text-otto-danger-detail">
          {error}
        </Text>
      )}
      {!loading && !error && detail && count === 0 && (
        <Text as="p" variant="caption" className="m-0 text-otto-text-tertiary">
          No saved messages.
        </Text>
      )}
      {!loading && detail && count > 0 && (
        <ul className={LIST_CLS}>
          {detail.messages.map((message) => (
            <PeekMessageItem
              key={message.id}
              message={message}
              copied={copiedId === message.id}
              onCopy={() => copyMessage(message.id, message.text)}
              onQuote={onQuoteMessage ? () => onQuoteMessage(message.text) : undefined}
            />
          ))}
        </ul>
      )}
    </div>
  );
}
