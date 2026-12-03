import { useEffect, useRef, useState } from "react";
import type { AgentContextContinuity, AgentUsage } from "../../../platform/tauri";
import { Icon, VisuallyHidden } from "../../../shared/ui";
import { hasAssistantProfile } from "../model/assistant-profile";
import { ContextInspectorDialog, type ContextInspectorProps } from "./ContextInspectorDialog";

function continuityLabel(
  continuity: AgentContextContinuity | null | undefined,
  messageCount: number,
  skipProfile: boolean,
): string {
  if (skipProfile) return "No profile";
  if (continuity?.mode === "reconstructed") {
    return `Last ${continuity.includedMessages}/${continuity.totalMessages}`;
  }
  if (messageCount > 0) {
    return `Live · ${Math.max(1, Math.ceil(messageCount / 2))}t`;
  }
  return "Context";
}

function usagePercent(usage: AgentUsage | null, fallbackWindow?: number | null): number | null {
  const used = usage?.contextTokens;
  const total = usage?.modelContextWindow ?? fallbackWindow ?? null;
  if (used == null || total == null || total <= 0) return null;
  return Math.min(100, Math.round((used / total) * 100));
}

export function ContextInspectorPill(props: ContextInspectorProps) {
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement>(null);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const hasProfile = Boolean(props.profile && hasAssistantProfile(props.profile));
  const percent = usagePercent(props.usage, props.fallbackContextWindow);
  const visible =
    props.messageCount > 0 ||
    props.stagedCount > 0 ||
    hasProfile ||
    percent !== null ||
    props.skipProfile;

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (event: PointerEvent) => {
      if (!rootRef.current?.contains(event.target as Node)) setOpen(false);
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.preventDefault();
      event.stopPropagation();
      setOpen(false);
      triggerRef.current?.focus({ preventScroll: true });
    };
    document.addEventListener("pointerdown", onPointerDown);
    document.addEventListener("keydown", onKeyDown, true);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown);
      document.removeEventListener("keydown", onKeyDown, true);
    };
  }, [open]);

  if (!visible) return null;

  const toneClass =
    percent !== null && percent >= 95
      ? "text-otto-danger"
      : percent !== null && percent >= 80
        ? "text-otto-warn"
        : props.skipProfile
          ? "text-otto-text-bright"
          : "text-otto-text-tertiary";

  return (
    <div ref={rootRef} className="relative shrink-0">
      <button
        ref={triggerRef}
        type="button"
        aria-expanded={open}
        aria-haspopup="dialog"
        title="Inspect active conversation context"
        onClick={() => setOpen((current) => !current)}
        className={`inline-flex h-7 items-center gap-1 rounded-full border px-2 text-otto-xs transition-colors duration-150 focus-visible:outline-1 focus-visible:outline-otto-line-focused ${
          props.skipProfile || props.continuity?.mode === "reconstructed"
            ? "border-otto-line-mid bg-otto-control text-otto-text-secondary hover:bg-otto-control-hover"
            : "border-transparent bg-transparent text-otto-text-tertiary hover:bg-otto-control hover:text-otto-text-secondary"
        }`}
      >
        <Icon name="layers" size={11} className={toneClass} />
        <VisuallyHidden>Active context: </VisuallyHidden>
        <span className={`tabular-nums ${toneClass}`}>
          {continuityLabel(props.continuity, props.messageCount, props.skipProfile)}
        </span>
        {percent !== null && <span className={`tabular-nums ${toneClass}`}>{`${percent}%`}</span>}
      </button>
      {open && <ContextInspectorDialog {...props} hasProfile={hasProfile} />}
    </div>
  );
}
