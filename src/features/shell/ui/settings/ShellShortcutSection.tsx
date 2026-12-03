import { SettingCard, SettingRow, ShortcutRecorder, StatusMessage } from "../../../../shared/ui";
import { useHideShortcutControls, useShortcutControls } from "../../hooks/useShortcutControls";
import {
  DEFAULT_HIDE_SHORTCUT,
  DEFAULT_SHELL_SHORTCUT,
  recordShellShortcut,
} from "../../model/shortcut-keys";

export function ShellShortcutSection() {
  const expand = useShortcutControls();
  const hide = useHideShortcutControls();
  return (
    <SettingCard title="Notch" icon="keyboard" divided>
      <div>
        <SettingRow
          icon="keyboard"
          title="Open / close shortcut"
          help="Expand or collapse Otto from any app"
          htmlFor="otto-shell-shortcut"
        >
          <ShortcutRecorder
            id="otto-shell-shortcut"
            value={expand.shortcut}
            defaultValue={DEFAULT_SHELL_SHORTCUT}
            disabled={!expand.available || expand.busy}
            record={recordShellShortcut}
            onRecord={(next) => void expand.save(next)}
          />
        </SettingRow>
        {expand.message && (
          <StatusMessage tone="warn" className="mt-1.5">
            {expand.message}
          </StatusMessage>
        )}
      </div>
      <div>
        <SettingRow
          icon="eyeOff"
          title="Hide / show window"
          help="Temporarily hide Otto's window without quitting; press again or use the tray to show"
          htmlFor="otto-hide-shortcut"
        >
          <ShortcutRecorder
            id="otto-hide-shortcut"
            value={hide.shortcut}
            defaultValue={DEFAULT_HIDE_SHORTCUT}
            disabled={!hide.available || hide.busy}
            record={recordShellShortcut}
            onRecord={(next) => void hide.save(next)}
          />
        </SettingRow>
        {hide.message && (
          <StatusMessage tone="warn" className="mt-1.5">
            {hide.message}
          </StatusMessage>
        )}
      </div>
    </SettingCard>
  );
}
