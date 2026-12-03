import { useId, useState, type ReactNode } from "react";
import { Icon, Text, type IconName } from "../../../../shared/ui";

function InlineCode({ children }: { children: string }) {
  return (
    <code className="rounded bg-otto-ink-deep px-1 py-0.5 font-mono text-otto-2xs text-otto-text-bright">
      {children}
    </code>
  );
}

function DisclosureItem({
  icon,
  title,
  children,
}: {
  icon: IconName;
  title: string;
  children: ReactNode;
}) {
  return (
    <div className="flex items-start gap-2">
      <span className="mt-0.5 flex size-4 shrink-0 items-center justify-center text-otto-text-tertiary">
        <Icon name={icon} size={13} />
      </span>
      <div className="min-w-0 space-y-0.5">
        <Text as="p" variant="label" className="text-otto-text-bright">
          {title}
        </Text>
        <Text as="p" variant="meta" className="text-otto-text-secondary">
          {children}
        </Text>
      </div>
    </div>
  );
}

export function PrivacyFocusCard() {
  const [open, setOpen] = useState(false);
  const panelId = useId();

  return (
    <div className="rounded-otto-panel border border-otto-line-soft bg-otto-control/60">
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
            <Icon name="eye" size={15} />
          </span>
          <span className="min-w-0">
            <Text as="span" variant="label" className="block text-otto-text-bright">
              How Otto handles focus & visibility
            </Text>
            <Text as="span" variant="meta" className="mt-0.5 block text-otto-text-tertiary">
              Focus, screen capture, and browser boundaries
            </Text>
          </span>
        </span>
        <span className="flex size-4 shrink-0 items-center justify-center text-otto-text-tertiary">
          <Icon name={open ? "chevronDown" : "chevronRight"} size={14} />
        </span>
      </button>
      {open && (
        <div id={panelId} className="space-y-2.5 border-t border-otto-line-soft px-3 py-2.5">
          <DisclosureItem icon="layers" title="Window focus">
            Quick answer previews stay click-through so reading or scrolling with shortcuts will not
            pull focus away from the app you are using. Clicking or typing inside the expanded Notch
            activates it like a normal window, which browsers can notice as a standard focus change
            (<InlineCode>blur</InlineCode> / <InlineCode>document.hasFocus()</InlineCode>).
          </DisclosureItem>
          <DisclosureItem icon="eyeOff" title="Screen capture">
            When turned on, Otto asks Windows to leave its main and preview windows out of regular
            screenshots and screen recordings (<InlineCode>WDA_EXCLUDEFROMCAPTURE</InlineCode>).
            Capture drivers and third-party tools vary, so this is best-effort rather than a
            universal guarantee.
          </DisclosureItem>
          <DisclosureItem icon="eyeOff" title="Temporary window hide">
            Hiding Otto's window uses standard Windows visibility (
            <InlineCode>ShowWindow</InlineCode>) without quitting or hiding the app process—press
            your Hide / show shortcut again or click the system tray icon to restore.
          </DisclosureItem>
          <DisclosureItem icon="globe" title="What websites can observe">
            Regular web pages can only see what happens inside their own tab—such as window focus
            changes, pointer movement, typing or clipboard events, and anything inside a screen you
            choose to share (<InlineCode>getDisplayMedia</InlineCode>). A web page cannot inspect
            other Windows apps, local files, or non-activating overlays outside a shared screen.
          </DisclosureItem>
        </div>
      )}
    </div>
  );
}
