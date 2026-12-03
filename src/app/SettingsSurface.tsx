import { useEffect, useLayoutEffect, useRef } from "react";
import type { AgentViewModel } from "../features/agent";
import { AssistantSettings, CaptureSettings } from "../features/agent";
import type { AppUpdateViewModel, ShellViewModel } from "../features/shell";
import { AppearanceSettings, GeneralSettings } from "../features/shell";
import { IconButton, Text, TransitionContent, useTransitionActive } from "../shared/ui";
import { SettingsNav } from "./SettingsNav";
import { ShortcutsSettings } from "./ShortcutsSettings";

const HEADER_HEIGHT = 48;
const MIN_PANE_HEIGHT = 320;

function SettingsTabContent({
  agent,
  shell,
  appUpdate,
}: {
  agent: AgentViewModel;
  shell: ShellViewModel;
  appUpdate: AppUpdateViewModel;
}) {
  const { settingsTab: tab, setSettingsTab } = shell;
  if (tab === "assistant") {
    return (
      <AssistantSettings
        agent={agent}
        onStartOnboarding={() => {
          agent.openOnboarding?.();
          shell.back();
        }}
      />
    );
  }
  if (tab === "capture") {
    return (
      <CaptureSettings
        agent={agent}
        showShortcuts={false}
        onOpenShortcuts={() => setSettingsTab("shortcuts")}
        onSwitchEngine={() => setSettingsTab("assistant")}
      />
    );
  }
  if (tab === "shortcuts") {
    return (
      <ShortcutsSettings
        agent={agent}
        focusCaptureShortcut={shell.settingsFocus === "capture-shortcut"}
      />
    );
  }
  if (tab === "appearance") {
    return (
      <AppearanceSettings prefs={shell.prefs} change={shell.change} placement={shell.placement} />
    );
  }
  return (
    <GeneralSettings
      prefs={shell.prefs}
      change={shell.change}
      update={appUpdate}
      captureProtected={shell.captureProtected}
      captureProtectionSupported={shell.captureProtectionSupported}
      captureProtectionPending={shell.captureProtectionPending}
      captureProtectionError={shell.captureProtectionError}
      setCaptureProtection={shell.setCaptureProtection}
      quitSupported={shell.quitSupported}
      onQuit={shell.quitOtto}
      restrictedSupported={shell.restrictedSupported}
      restrictedPending={shell.restrictedPending}
      restrictedError={shell.restrictedError}
      onEnterRestricted={shell.enterRestrictedMode}
      uiHideSupported={shell.uiHideSupported}
      uiHidePending={shell.uiHidePending}
      uiHideError={shell.uiHideError}
      onHideUi={shell.hideUiTemporarily}
    />
  );
}

export function SettingsSurface({
  agent,
  shell,
  appUpdate,
  onMeasured,
}: {
  agent: AgentViewModel;
  shell: ShellViewModel;
  appUpdate: AppUpdateViewModel;
  onMeasured: (height: number) => void;
}) {
  const active = useTransitionActive();
  const back = useRef<HTMLButtonElement>(null);
  const nav = useRef<HTMLDivElement>(null);
  const pane = useRef<HTMLDivElement>(null);

  useEffect(() => {
    back.current?.focus({ preventScroll: true });
  }, []);
  useLayoutEffect(() => {
    const rail = nav.current;
    const content = pane.current?.firstElementChild;
    if (!active || !rail || !content) return;
    const measure = () =>
      onMeasured(
        HEADER_HEIGHT +
          Math.max(MIN_PANE_HEIGHT, rail.offsetHeight, (content as HTMLElement).offsetHeight),
      );
    measure();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(measure);
    observer.observe(rail);
    observer.observe(content);
    return () => observer.disconnect();
  }, [active, onMeasured]);

  return (
    <section className="flex h-full min-h-0 min-w-0 flex-col">
      <header className="flex h-12 shrink-0 items-center gap-2 border-b border-otto-line-soft px-4">
        <IconButton
          icon="back"
          label="Back to Agent"
          title="Back to Agent"
          variant="quiet"
          size={16}
          ref={back}
          onClick={shell.back}
        />
        <Text as="strong" variant="display">
          Settings
        </Text>
        <Text as="span" variant="caption" className="ml-auto text-otto-text-tertiary">
          Applies automatically
        </Text>
      </header>
      <div className="grid min-h-0 flex-1 grid-cols-[124px_minmax(0,1fr)]">
        <div className="border-r border-otto-line-soft bg-otto-nav-glass">
          <div ref={nav}>
            <SettingsNav tab={shell.settingsTab} onSelect={shell.setSettingsTab} />
          </div>
        </div>
        <div
          ref={pane}
          className="otto-scrollbar-subtle min-h-0 min-w-0 overflow-y-auto [overscroll-behavior:contain]"
        >
          <div className="px-4 py-3 text-otto-text">
            <TransitionContent
              transitionKey={shell.settingsTab}
              kind="tab"
              reducedMotion={shell.reducedMotion}
            >
              <SettingsTabContent agent={agent} shell={shell} appUpdate={appUpdate} />
            </TransitionContent>
          </div>
        </div>
      </div>
    </section>
  );
}
