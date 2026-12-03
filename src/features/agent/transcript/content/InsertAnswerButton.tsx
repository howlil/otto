import { useCallback, useEffect, useRef, useState } from "react";
import type { InsertFormat } from "../../../../platform/tauri";
import { Icon, VisuallyHidden } from "../../../../shared/ui";
import { InsertEditDrawer, InsertOptionsMenu, useTargetAppLabel } from "./InsertEditDrawer";

type InsertState = "idle" | "sending" | "sent" | "error";

export type InsertAnswerButtonProps = {
  value: string;
  onInsert: (text: string, format?: InsertFormat) => Promise<boolean> | Promise<void>;
  targetAppName?: string | null;
  getTargetTitle?: () => Promise<string | null>;
};

const SENT_RESET_MS = 1800;
const STATE_LABEL: Record<InsertState, string> = {
  idle: "Insert",
  sending: "Sending",
  sent: "Sent",
  error: "Retry",
};
const markdownFenceLine = /^[\t ]*(?:`{3,}|~{3,})[^\r\n]*(?:\r\n|\n|\r|$)/gm;

export function prepareAnswerForInsertion(value: string): string {
  return value.replace(markdownFenceLine, "");
}

function useInsertRunner(onInsert: InsertAnswerButtonProps["onInsert"]) {
  const [state, setState] = useState<InsertState>("idle");
  const [error, setError] = useState<string | null>(null);
  const resetTimer = useRef<ReturnType<typeof setTimeout> | null>(null);

  useEffect(
    () => () => {
      if (resetTimer.current) clearTimeout(resetTimer.current);
    },
    [],
  );

  const run = async (text: string, format: InsertFormat): Promise<boolean> => {
    if (resetTimer.current) clearTimeout(resetTimer.current);
    setState("sending");
    setError(null);
    const payload = format === "rawMarkdown" ? text : prepareAnswerForInsertion(text);
    try {
      const outcome = await onInsert(payload, format);
      if (outcome === false) {
        setState("idle");
        return false;
      }
      setState("sent");
      resetTimer.current = setTimeout(() => setState("idle"), SENT_RESET_MS);
      return true;
    } catch (reason) {
      setState("error");
      setError(reason instanceof Error ? reason.message : String(reason));
      return false;
    }
  };

  return { state, error, run };
}

export function InsertAnswerButton({
  value,
  onInsert,
  targetAppName,
  getTargetTitle,
}: InsertAnswerButtonProps) {
  const [menuOpen, setMenuOpen] = useState(false);
  const [editing, setEditing] = useState(false);
  const menuRef = useRef<HTMLSpanElement>(null);
  const chevronRef = useRef<HTMLButtonElement>(null);
  const target = useTargetAppLabel(targetAppName, getTargetTitle);
  const { state, error, run } = useInsertRunner(onInsert);
  const closeMenu = useCallback(() => setMenuOpen(false), []);

  const submit = async (text: string, format: InsertFormat, closeEditor = false) => {
    setMenuOpen(false);
    const ok = await run(text, format);
    if (ok && closeEditor) setEditing(false);
  };

  const buttonTitle = target.label
    ? `Insert into ${target.label}`
    : "Insert plain text into previous app";

  return (
    <>
      <span ref={menuRef} className="relative inline-flex items-center gap-0.5">
        <button
          type="button"
          data-insert-state={state}
          disabled={state === "sending"}
          title={buttonTitle}
          onPointerEnter={target.refresh}
          onFocus={target.refresh}
          onClick={() => void submit(value, "plain")}
          className="inline-flex min-h-7 items-center gap-1.5 border-0 bg-transparent px-0 py-[5px] text-otto-xs text-otto-muted-strong hover:text-otto-text disabled:cursor-wait disabled:opacity-60 motion-safe:transition-[color,transform] motion-safe:duration-150 motion-safe:ease-otto motion-safe:active:scale-[0.97]"
        >
          <Icon
            name={state === "sent" ? "check" : state === "error" ? "unavailable" : "send"}
            size={13}
            className={state === "sent" ? "text-otto-ok" : undefined}
          />
          {STATE_LABEL[state]}
        </button>
        <button
          ref={chevronRef}
          type="button"
          disabled={state === "sending"}
          aria-expanded={menuOpen}
          aria-haspopup="menu"
          title="More insert options"
          onPointerEnter={target.refresh}
          onFocus={target.refresh}
          onClick={() => setMenuOpen((open) => !open)}
          className="inline-flex h-6 w-5 items-center justify-center rounded-otto-chip border-0 bg-transparent text-otto-text-tertiary hover:bg-otto-control hover:text-otto-text disabled:opacity-50"
        >
          <Icon name="chevronDown" size={11} />
          <VisuallyHidden>More insert options</VisuallyHidden>
        </button>
        {menuOpen && (
          <InsertOptionsMenu
            containerRef={menuRef}
            triggerRef={chevronRef}
            onClose={closeMenu}
            onInsertRawMarkdown={() => void submit(value, "rawMarkdown")}
            onEditBeforeInsert={() => {
              setMenuOpen(false);
              setEditing(true);
            }}
          />
        )}
      </span>
      {error && (
        <span className="text-otto-xs text-otto-danger" role="alert">
          {error}
        </span>
      )}
      {editing && (
        <InsertEditDrawer
          initialValue={value}
          targetLabel={target.label}
          sending={state === "sending"}
          onCancel={() => setEditing(false)}
          onInsertPlain={(draft) => void submit(draft, "plain", true)}
          onInsertMarkdown={(draft) => void submit(draft, "rawMarkdown", true)}
        />
      )}
    </>
  );
}
