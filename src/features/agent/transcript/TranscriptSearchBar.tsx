import { useEffect, useId, useRef, type KeyboardEvent } from "react";
import { Icon, IconButton, Text, TextField, VisuallyHidden } from "../../../shared/ui";

export type TranscriptSearchBarProps = {
  open: boolean;
  query: string;
  matchCount: number;
  activeMatchIndex: number;
  onQueryChange: (query: string) => void;
  onPrev: () => void;
  onNext: () => void;
  onClose: () => void;
};

export function TranscriptSearchBar({
  open,
  query,
  matchCount,
  activeMatchIndex,
  onQueryChange,
  onPrev,
  onNext,
  onClose,
}: TranscriptSearchBarProps) {
  const inputRef = useRef<HTMLInputElement>(null);
  const fieldId = useId();

  useEffect(() => {
    if (!open) return;
    inputRef.current?.focus({ preventScroll: true });
    inputRef.current?.select();
  }, [open]);

  if (!open) return null;

  const hasQuery = query.trim().length > 0;
  const displayIndex = matchCount > 0 ? Math.max(1, Math.min(activeMatchIndex + 1, matchCount)) : 0;
  const counter = hasQuery ? `${displayIndex}/${matchCount}` : "";

  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      onClose();
      return;
    }
    if (event.key === "Enter") {
      event.preventDefault();
      if (event.shiftKey) onPrev();
      else onNext();
    }
  };

  return (
    <div className="mx-[18px] mt-1.5 flex shrink-0 items-center gap-1 rounded-otto-control border border-otto-line bg-otto-field-deep px-2 py-1 focus-within:border-otto-line-focused">
      <Icon name="search" size={13} className="shrink-0 text-otto-text-tertiary" />
      <VisuallyHidden htmlFor={fieldId}>Find in conversation</VisuallyHidden>
      <TextField
        ref={inputRef}
        id={fieldId}
        value={query}
        onChange={(event) => onQueryChange(event.target.value)}
        onKeyDown={onKeyDown}
        placeholder="Find in conversation…"
        spellCheck={false}
        density="compact"
        appearance="embedded"
        className="min-w-0 flex-1 text-otto-xs placeholder:text-otto-text-subtle"
      />
      {counter && (
        <Text
          as="span"
          variant="caption"
          className="shrink-0 px-1 tabular-nums text-otto-text-tertiary"
        >
          {counter}
        </Text>
      )}
      <IconButton
        icon="chevronUp"
        size={13}
        label="Previous match"
        title="Previous match (Shift+Enter)"
        variant="quiet"
        className="h-6 w-6 rounded-otto-chip"
        disabled={matchCount === 0}
        onClick={onPrev}
      />
      <IconButton
        icon="chevronDown"
        size={13}
        label="Next match"
        title="Next match (Enter)"
        variant="quiet"
        className="h-6 w-6 rounded-otto-chip"
        disabled={matchCount === 0}
        onClick={onNext}
      />
      <IconButton
        icon="close"
        size={13}
        label="Close find bar"
        title="Close (Esc)"
        variant="quiet"
        className="h-6 w-6 rounded-otto-chip"
        onClick={onClose}
      />
    </div>
  );
}
