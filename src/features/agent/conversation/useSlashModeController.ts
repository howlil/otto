import {
  useCallback,
  useLayoutEffect,
  useRef,
  useState,
  type ClipboardEvent,
  type DragEvent,
  type KeyboardEvent,
} from "react";
import type { LearningMode } from "../../../platform/tauri";
import { extractClipboardImage } from "../capture/quick-actions";
import {
  matchingSlashModes,
  parseSlashMode,
  type LearningModeOption,
} from "../model/learning-mode";

const PROMPT_LINE_HEIGHT = 19;
const PROMPT_MAX_HEIGHT = 105;

type SlashControllerOptions = {
  draft: string;
  busy?: boolean;
  canSend: boolean;
  canQueue?: boolean;
  setDraft: (draft: string) => void;
  onModeChange?: (mode: LearningMode) => void;
  send: () => Promise<void>;
  queueFollowup?: () => Promise<void>;
  onEditLastPrompt?: () => void;
};

function useAutoResizePrompt(promptRef: { current: HTMLTextAreaElement | null }, draft: string) {
  const [expanded, setExpanded] = useState(false);

  useLayoutEffect(() => {
    const area = promptRef.current;
    if (!area) return;
    area.style.height = "0px";
    const height = Math.min(PROMPT_MAX_HEIGHT, Math.max(PROMPT_LINE_HEIGHT, area.scrollHeight));
    area.style.height = `${height}px`;
    area.style.overflowY = area.scrollHeight > PROMPT_MAX_HEIGHT ? "auto" : "hidden";
    setExpanded(draft.length > 0 && height > PROMPT_LINE_HEIGHT);
  }, [draft, promptRef]);

  return expanded;
}

function handleSlashNavigation(
  event: KeyboardEvent<HTMLTextAreaElement>,
  activeMode: LearningMode,
  onStep: (delta: number) => void,
  onDismiss: () => void,
  onPick: (mode: LearningMode) => void,
): boolean {
  if (event.key === "ArrowDown" || event.key === "ArrowUp") {
    event.preventDefault();
    onStep(event.key === "ArrowDown" ? 1 : -1);
    return true;
  }
  if (event.key === "Escape") {
    event.preventDefault();
    event.stopPropagation();
    onDismiss();
    return true;
  }
  if (
    (event.key === "Enter" || event.key === "Tab") &&
    !event.shiftKey &&
    !event.nativeEvent.isComposing
  ) {
    event.preventDefault();
    onPick(activeMode);
    return true;
  }
  return false;
}

function isPlainArrowUp(event: KeyboardEvent<HTMLTextAreaElement>): boolean {
  return (
    event.key === "ArrowUp" && !event.altKey && !event.ctrlKey && !event.metaKey && !event.shiftKey
  );
}

export function useSlashModeController(options: SlashControllerOptions) {
  const {
    draft,
    busy = false,
    canSend,
    canQueue = false,
    setDraft,
    onModeChange,
    send,
    queueFollowup,
    onEditLastPrompt,
  } = options;
  const promptRef = useRef<HTMLTextAreaElement>(null);
  const expanded = useAutoResizePrompt(promptRef, draft);
  const [slashIndex, setSlashIndex] = useState(0);
  const [dismissedFor, setDismissedFor] = useState<string | null>(null);

  const slashOptions: LearningModeOption[] = onModeChange && !busy ? matchingSlashModes(draft) : [];
  const slashOpen = slashOptions.length > 0 && dismissedFor !== draft;
  const activeIndex = slashOpen ? slashIndex % slashOptions.length : 0;

  const pickMode = useCallback(
    (next: LearningMode) => {
      onModeChange?.(next);
      setDraft("");
      setSlashIndex(0);
      setDismissedFor(null);
      promptRef.current?.focus({ preventScroll: true });
    },
    [onModeChange, setDraft],
  );

  const trySubmit = useCallback(() => {
    if (busy) {
      if (canQueue && queueFollowup) void queueFollowup();
      return;
    }
    const parsed = onModeChange ? parseSlashMode(draft) : null;
    if (parsed && !parsed.remainder) {
      pickMode(parsed.mode);
      return;
    }
    if (canSend) void send();
  }, [busy, canQueue, canSend, draft, onModeChange, pickMode, queueFollowup, send]);

  const onPromptKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    const step = (delta: number) =>
      setSlashIndex((current) => (current + delta + slashOptions.length) % slashOptions.length);
    if (
      slashOpen &&
      handleSlashNavigation(
        event,
        slashOptions[activeIndex].id,
        step,
        () => setDismissedFor(draft),
        pickMode,
      )
    ) {
      return;
    }
    if (!busy && isPlainArrowUp(event) && draft.trim().length === 0 && onEditLastPrompt) {
      event.preventDefault();
      onEditLastPrompt();
      return;
    }
    if (event.key === "Enter" && !event.shiftKey && !event.nativeEvent.isComposing) {
      event.preventDefault();
      trySubmit();
    }
  };

  return {
    promptRef,
    expanded,
    slashOptions,
    slashOpen,
    activeIndex,
    pickMode,
    trySubmit,
    onPromptKeyDown,
    resetIndex: () => setSlashIndex(0),
  };
}

export function useComposerImageInput(
  onStageImage: ((file: File) => void) | undefined,
  disabled: boolean,
) {
  const stage = (event: ClipboardEvent | DragEvent, data: DataTransfer | null) => {
    if (!onStageImage || disabled) return;
    const file = extractClipboardImage(data);
    if (!file) return;
    event.preventDefault();
    onStageImage(file);
  };
  const onDragOver = (event: DragEvent) => {
    if (onStageImage && !disabled && event.dataTransfer?.types.includes("Files")) {
      event.preventDefault();
    }
  };
  return {
    onPaste: (event: ClipboardEvent) => stage(event, event.clipboardData),
    onDragOver,
    onDrop: (event: DragEvent) => stage(event, event.dataTransfer),
  };
}
