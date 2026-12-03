import { useId, useState } from "react";
import { Icon, Text } from "../../../shared/ui";

const STUDY_SHORTCUTS = [
  { keys: "Ctrl+Shift+↑↓", label: "Scroll answer" },
  { keys: "Ctrl+Shift+←→", label: "Browse turns in chain" },
  { keys: "Ctrl+Shift+F", label: "Type follow-up in same session" },
  { keys: "Ctrl+Shift+E", label: "Explain simpler (follow-up)" },
  { keys: "Ctrl+Shift+R", label: "Retry last answer" },
  { keys: "Ctrl+Shift+C", label: "Copy viewed turn" },
  { keys: "Ctrl+Shift+N", label: "Start new topic" },
] as const;

export function QuickPreviewStudyHints() {
  const [open, setOpen] = useState(false);
  const panelId = useId();

  return (
    <div className="mt-2 rounded-otto-panel border border-otto-line-soft bg-otto-control/60">
      <button
        type="button"
        aria-expanded={open}
        aria-controls={panelId}
        onClick={() => setOpen((current) => !current)}
        className={`flex w-full cursor-pointer items-center justify-between gap-2.5 px-3 py-2 text-left transition-colors hover:bg-otto-control-hover/40 focus-visible:outline-1 focus-visible:outline-otto-line-focused ${
          open ? "rounded-t-otto-panel" : "rounded-otto-panel"
        }`}
      >
        <span className="flex min-w-0 items-center gap-2.5">
          <span className="flex size-4 shrink-0 items-center justify-center text-otto-text-tertiary">
            <Icon name="keyboard" size={15} />
          </span>
          <span className="min-w-0">
            <Text as="span" variant="label" className="block text-otto-text-bright">
              Quick preview study shortcuts
            </Text>
            <Text as="span" variant="meta" className="mt-0.5 block text-otto-label-muted">
              Active only while the preview card is visible
            </Text>
          </span>
        </span>
        <span className="flex size-4 shrink-0 items-center justify-center text-otto-text-tertiary">
          <Icon name={open ? "chevronDown" : "chevronRight"} size={14} />
        </span>
      </button>
      {open && (
        <div id={panelId} className="border-t border-otto-line-soft px-3 py-2.5">
          <ul className="space-y-1.5">
            {STUDY_SHORTCUTS.map(({ keys, label }) => (
              <li key={keys} className="flex items-center justify-between gap-3">
                <Text as="span" variant="meta" className="text-otto-text-secondary">
                  {label}
                </Text>
                <kbd className="shrink-0 rounded border border-otto-line-soft bg-otto-ink-deep px-1.5 py-0.5 font-mono text-otto-2xs text-otto-text-bright">
                  {keys}
                </kbd>
              </li>
            ))}
          </ul>
        </div>
      )}
    </div>
  );
}
