import { useCallback, useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import type { RefObject } from "react";
import { Icon, VisuallyHidden, type IconName } from "../../../shared/ui";

export type TranscriptSelectionPillProps = {
  containerRef: RefObject<HTMLElement | null>;
  onQuoteSelection: (text: string) => void;
  onInsertSelection?: (text: string) => Promise<void> | void;
  disabled?: boolean;
};

type Anchor = { text: string; rect: DOMRect };

const SYNC_EVENTS = ["selectionchange", "mouseup", "keyup"] as const;
const BTN =
  "inline-flex h-6 items-center gap-1 rounded-full border-0 bg-transparent px-2 text-otto-xs font-medium whitespace-nowrap text-otto-text-soft-white transition-colors duration-150 hover:bg-otto-control-hover hover:text-otto-text focus-visible:outline-1 focus-visible:outline-otto-line-focused";
const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(v, Math.max(lo, hi)));
const isEditable = (node: Node | null) =>
  Boolean(
    (node instanceof HTMLElement ? node : node?.parentElement)?.closest(
      'input, textarea, [contenteditable="true"]',
    ),
  );

function readSelection(box: HTMLElement, pill: HTMLElement | null): Anchor | null {
  const sel = window.getSelection();
  if (!sel || sel.rangeCount === 0 || sel.isCollapsed) return null;
  const text = sel.toString().trim();
  const { anchorNode, focusNode } = sel;
  if (text.length < 2 || !anchorNode || !focusNode) return null;
  if (!box.contains(anchorNode) || !box.contains(focusNode)) return null;
  if (pill?.contains(anchorNode) || pill?.contains(focusNode)) return null;
  if (isEditable(anchorNode) || isEditable(focusNode)) return null;
  const rect = sel.getRangeAt(0).getBoundingClientRect();
  return rect.width === 0 && rect.height === 0 ? null : { text, rect };
}

function computeCoords(box: HTMLElement, pill: HTMLElement | null, rect: DOMRect, estW: number) {
  const b = box.getBoundingClientRect();
  const w = pill?.offsetWidth || estW;
  const h = pill?.offsetHeight || 30;
  const x = clamp((rect.left + rect.right) / 2 - b.left - w / 2, 8, box.clientWidth - w - 8);
  const above = rect.top - b.top - h - 6;
  const y = above >= 4 ? above : clamp(rect.bottom - b.top + 6, 4, box.clientHeight - h - 4);
  const p =
    pill?.offsetParent instanceof HTMLElement ? pill.offsetParent.getBoundingClientRect() : null;
  const inside = Boolean(pill && box.contains(pill));
  return {
    left: Math.round((p ? b.left - p.left : 0) + x + (inside ? box.scrollLeft : 0)),
    top: Math.round((p ? b.top - p.top : 0) + y + (inside ? box.scrollTop : 0)),
  };
}

function useSelectionPill(
  containerRef: RefObject<HTMLElement | null>,
  pillRef: RefObject<HTMLDivElement | null>,
  disabled: boolean,
  estW: number,
) {
  const [anchor, setAnchor] = useState<Anchor | null>(null);
  const [coords, setCoords] = useState({ top: 0, left: 0 });
  const [copied, setCopied] = useState(false);
  const copiedRef = useRef(false);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);

  const dismiss = useCallback(() => {
    if (timer.current) clearTimeout(timer.current);
    copiedRef.current = false;
    setCopied(false);
    setAnchor(null);
  }, []);

  const hide = useCallback(() => {
    dismiss();
    window.getSelection()?.removeAllRanges();
  }, [dismiss]);

  useEffect(() => {
    if (disabled) {
      dismiss();
      return;
    }
    const sync = () => {
      if (copiedRef.current) return;
      const box = containerRef.current;
      setAnchor(box ? readSelection(box, pillRef.current) : null);
    };
    const onDown = (e: PointerEvent) => {
      if (!pillRef.current?.contains(e.target as Node)) dismiss();
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || !pillRef.current) return;
      e.preventDefault();
      e.stopPropagation();
      hide();
    };
    const box = containerRef.current;
    for (const evt of SYNC_EVENTS) document.addEventListener(evt, sync);
    document.addEventListener("pointerdown", onDown);
    document.addEventListener("keydown", onKey, true);
    box?.addEventListener("scroll", dismiss, { passive: true });
    return () => {
      if (timer.current) clearTimeout(timer.current);
      for (const evt of SYNC_EVENTS) document.removeEventListener(evt, sync);
      document.removeEventListener("pointerdown", onDown);
      document.removeEventListener("keydown", onKey, true);
      box?.removeEventListener("scroll", dismiss);
    };
  }, [containerRef, pillRef, disabled, dismiss, hide]);

  useLayoutEffect(() => {
    const box = containerRef.current;
    if (anchor && box) setCoords(computeCoords(box, pillRef.current, anchor.rect, estW));
  }, [anchor, containerRef, pillRef, estW]);

  const copy = async (text: string) => {
    try {
      await navigator.clipboard.writeText(text);
      copiedRef.current = true;
      setCopied(true);
      timer.current = setTimeout(hide, 650);
    } catch {
      hide();
    }
  };

  return { anchor, coords, copied, hide, copy };
}

export function TranscriptSelectionPill({
  containerRef,
  onQuoteSelection,
  onInsertSelection,
  disabled = false,
}: TranscriptSelectionPillProps) {
  const pillRef = useRef<HTMLDivElement>(null);
  const titleId = useId();
  const pill = useSelectionPill(containerRef, pillRef, disabled, onInsertSelection ? 216 : 154);
  if (!pill.anchor || disabled) return null;

  const text = pill.anchor.text;
  const run = (fn: (value: string) => unknown) => () => {
    pill.hide();
    void fn(text);
  };
  const buttons: Array<[string, IconName, string, boolean, () => void]> = [
    ["quote", "quote", "Ask about this", false, run(onQuoteSelection)],
    [
      "copy",
      pill.copied ? "check" : "copy",
      pill.copied ? "Copied" : "Copy",
      pill.copied,
      () => void pill.copy(text),
    ],
  ];
  if (onInsertSelection)
    buttons.push(["insert", "textSelect", "Insert", false, run(onInsertSelection)]);

  return (
    <div
      ref={pillRef}
      role="toolbar"
      aria-labelledby={titleId}
      style={{ top: pill.coords.top, left: pill.coords.left }}
      className="absolute z-40 flex items-center gap-0.5 rounded-full border border-otto-line-strong bg-otto-surface/95 p-1 shadow-lg backdrop-blur-md"
    >
      <VisuallyHidden>
        <span id={titleId}>Selection actions</span>
      </VisuallyHidden>
      {buttons.map(([id, icon, label, ok, act]) => (
        <button
          key={id}
          type="button"
          onMouseDown={(e) => e.preventDefault()}
          onClick={act}
          className={BTN}
        >
          <Icon name={icon} size={12} className={ok ? "text-otto-ok" : undefined} />
          <span>{label}</span>
        </button>
      ))}
    </div>
  );
}
