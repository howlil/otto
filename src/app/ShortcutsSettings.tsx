import type { AgentViewModel } from "../features/agent";
import { CaptureShortcutsSection } from "../features/agent";
import { ShellShortcutSection } from "../features/shell";
import { SettingsHeader } from "../shared/ui";

export function ShortcutsSettings({
  agent,
  focusCaptureShortcut,
}: {
  agent: AgentViewModel;
  focusCaptureShortcut: boolean;
}) {
  const { capture } = agent;
  const busy = !capture.available || capture.savingCapture || capture.sourcePending;

  return (
    <div className="space-y-3">
      <SettingsHeader
        title="Shortcuts"
        description="Global keyboard shortcuts that work from any app."
      />
      <ShellShortcutSection />
      <CaptureShortcutsSection capture={capture} busy={busy} focusShortcut={focusCaptureShortcut} />
    </div>
  );
}
