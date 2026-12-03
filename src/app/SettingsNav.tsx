import type { KeyboardEvent } from "react";
import { ActiveIndicatorGroup, Icon, type IconName } from "../shared/ui";
import type { SettingsTab } from "../features/shell";

export const settingsTabs: ReadonlyArray<{ id: SettingsTab; label: string; icon: IconName }> = [
  { id: "assistant", label: "Assistant", icon: "assistant" },
  { id: "capture", label: "Capture", icon: "camera" },
  { id: "shortcuts", label: "Shortcuts", icon: "keyboard" },
  { id: "appearance", label: "Appearance", icon: "palette" },
  { id: "general", label: "General", icon: "general" },
];

export function SettingsNav({
  tab,
  onSelect,
}: {
  tab: SettingsTab;
  onSelect: (tab: SettingsTab) => void;
}) {
  const move = (event: KeyboardEvent<HTMLElement>) => {
    const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
    if (!step) return;
    event.preventDefault();
    const index = settingsTabs.findIndex((item) => item.id === tab);
    const next = settingsTabs[(index + step + settingsTabs.length) % settingsTabs.length];
    onSelect(next.id);
    const rail = event.currentTarget;
    requestAnimationFrame(() =>
      rail.querySelector<HTMLElement>(`[data-active-key="${next.id}"]`)?.focus(),
    );
  };
  return (
    <nav aria-labelledby="otto-settings-sections" onKeyDown={move} className="p-2">
      <span id="otto-settings-sections" className="sr-only">
        Settings sections
      </span>
      <ActiveIndicatorGroup
        activeKey={tab}
        className="flex flex-col gap-1"
        indicatorClassName="rounded-otto-control border border-otto-line-mid bg-otto-selected before:absolute before:bottom-1.5 before:left-1 before:top-1.5 before:w-[2px] before:rounded-full before:bg-otto-text"
      >
        {settingsTabs.map(({ id, label, icon }) => (
          <button
            type="button"
            key={id}
            data-active-key={id}
            aria-current={tab === id ? "page" : undefined}
            onClick={() => onSelect(id)}
            className={`relative z-[1] flex h-8 w-full items-center gap-2 rounded-otto-control border-0 bg-transparent pl-3 pr-2 text-left text-otto-sm font-medium transition-colors duration-[var(--otto-selection-duration)] ease-otto focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-otto-input-selected ${tab === id ? "text-otto-text" : "text-otto-label-muted hover:text-otto-text"}`}
          >
            <Icon name={icon} size={14} className="shrink-0" />
            <span className="truncate">{label}</span>
          </button>
        ))}
      </ActiveIndicatorGroup>
    </nav>
  );
}
