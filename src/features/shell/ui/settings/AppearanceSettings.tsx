import { SettingCard, SettingsHeader } from "../../../../shared/ui";
import type { PlacementStatus } from "../../hooks/useNotchShell";
import type { Preferences } from "../../model/preferences";
import { BackgroundSettings } from "./BackgroundSettings";
import { BehaviorSettings } from "./BehaviorSettings";
import { LogoCustomizer } from "./LogoCustomizer";
import { PositionSettings } from "./PositionSettings";

export function AppearanceSettings({
  prefs,
  change,
  placement,
}: {
  prefs: Preferences;
  change: (patch: Partial<Preferences>) => void;
  placement: PlacementStatus;
}) {
  return (
    <div className="space-y-3">
      <SettingsHeader
        title="Appearance"
        description="Choose where Otto sits, how it opens, and how it looks."
      />
      <SettingCard title="Notch & placement" icon="position">
        <PositionSettings prefs={prefs} change={change} placement={placement} />
      </SettingCard>
      <SettingCard title="Interaction" icon="behavior">
        <BehaviorSettings prefs={prefs} change={change} showShortcut={false} embedded />
      </SettingCard>
      <SettingCard title="Surface" icon="layers">
        <BackgroundSettings prefs={prefs} change={change} />
      </SettingCard>
      <LogoCustomizer />
    </div>
  );
}
