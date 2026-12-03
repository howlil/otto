import {
  SettingCard,
  SettingRow,
  ShortcutRecorder,
  StatusMessage,
  Toggle,
} from "../../../../shared/ui";
import { useShortcutControls } from "../../hooks/useShortcutControls";
import type { Preferences } from "../../model/preferences";
import { DEFAULT_SHELL_SHORTCUT, recordShellShortcut } from "../../model/shortcut-keys";

function ShellShortcutRow() {
  const { shortcut, message, busy, save, available } = useShortcutControls();
  return (
    <div>
      <SettingRow
        icon="keyboard"
        title="Open / close shortcut"
        help="Expand or collapse Otto from any app"
        htmlFor="otto-shell-shortcut"
      >
        <ShortcutRecorder
          id="otto-shell-shortcut"
          value={shortcut}
          defaultValue={DEFAULT_SHELL_SHORTCUT}
          disabled={!available || busy}
          record={recordShellShortcut}
          onRecord={(next) => void save(next)}
        />
      </SettingRow>
      {message && (
        <StatusMessage tone="warn" className="mt-1">
          {message}
        </StatusMessage>
      )}
    </div>
  );
}

export function BehaviorSettings({
  prefs,
  change,
  showShortcut = true,
  embedded = false,
}: {
  prefs: Preferences;
  change: (patch: Partial<Preferences>) => void;
  showShortcut?: boolean;
  embedded?: boolean;
}) {
  const content = (
    <>
      <Toggle
        icon="behavior"
        title="Expand on hover"
        help="Preview Otto when you point at the notch"
        checked={prefs.hoverExpand}
        onChange={(hoverExpand) => change({ hoverExpand })}
      />
      <Toggle
        icon="pin"
        title="Keep expanded"
        help="Stay open when you click another app"
        checked={!prefs.clickOutside}
        onChange={(keepExpanded) => change({ clickOutside: !keepExpanded })}
      />
      {showShortcut && <ShellShortcutRow />}
    </>
  );
  if (embedded) {
    return <div className="divide-y divide-otto-line-soft/70">{content}</div>;
  }
  return <SettingCard divided>{content}</SettingCard>;
}
