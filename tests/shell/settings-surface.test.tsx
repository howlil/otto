import { afterEach, describe, expect, test } from "bun:test";
import { useState } from "react";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { SettingsSurface } from "../../src/app/SettingsSurface";
import {
  defaults,
  type Preferences,
  type SettingsTab,
} from "../../src/features/shell/model/preferences";

afterEach(cleanup);

const agent = {
  readiness: {
    status: "ready",
    message: "",
    recovery: "",
    imageInput: false,
    imageTransport: false,
    model: null,
    models: [],
    thinkingEffort: null,
    thinkingEfforts: [],
  },
  provider: "codex",
  providers: [],
  setProvider: () => {},
  snapshot: { status: "idle", messages: [], threadId: null, model: null, usage: null },
  model: null,
  setModel: () => {},
  thinkingEffort: null,
  setThinkingEffort: () => {},
  refreshProvider: async () => {},
  locked: false,
  busy: false,
  captureBusy: false,
  error: null,
  capture: {
    source: "selectedText",
    selectSource: async () => {},
    targetTitle: null,
    targetWarning: null,
    targetPending: false,
    refreshTarget: async () => {},
    sourceReady: true,
    sourcePending: false,
    shortcut: "Ctrl+Shift+O",
    captureMessage: "",
    savingCapture: false,
    available: false,
    saveShortcut: async () => {},
  },
} as never;

function Harness({
  initial = "assistant" as SettingsTab,
  onBack = () => {},
  onCheckUpdate = async () => {},
}) {
  const [prefs, setPrefs] = useState<Preferences>({ ...defaults, hoverExpand: false });
  const [settingsTab, setSettingsTab] = useState<SettingsTab>(initial);
  const shell = {
    prefs,
    change: (patch: Partial<Preferences>) => setPrefs((current) => ({ ...current, ...patch })),
    back: onBack,
    reducedMotion: true,
    settingsTab,
    setSettingsTab,
    settingsFocus: null,
    placement: {
      applied: prefs.placement,
      requested: prefs.placement,
      supported: true,
      ottoOs: false,
      ottoOsDetected: false,
      dockWithOttoOs: prefs.dockWithOttoOs,
      circleMode: prefs.compactStyle === "circle",
      error: null,
      attempt: 0,
      change: () => {},
      retry: () => {},
      resetPosition: () => {},
      setDockWithOttoOs: (dockWithOttoOs: boolean) =>
        setPrefs((current) => ({ ...current, dockWithOttoOs, position: null })),
    },
    captureProtected: true,
    captureProtectionSupported: true,
    captureProtectionPending: false,
    captureProtectionError: null,
    setCaptureProtection: async () => {},
    quitSupported: true,
    quitOtto: async () => {},
    restricted: false,
    restrictedSupported: true,
    restrictedPending: false,
    restrictedError: null,
    enterRestrictedMode: async () => {},
    uiHidden: false,
    uiHideSupported: true,
    uiHidePending: false,
    uiHideError: null,
    hideUiTemporarily: async () => {},
  } as never;
  return (
    <SettingsSurface
      agent={agent}
      shell={shell}
      appUpdate={
        {
          state: { status: "current" },
          checkForUpdate: onCheckUpdate,
          installUpdate: async () => {},
        } as never
      }
      onMeasured={() => {}}
    />
  );
}

function buttonNamed(name: string): HTMLButtonElement | null {
  const buttons = Array.from(document.querySelectorAll("button"));
  return (
    buttons.find((button) => (button.textContent ?? "").replace(/\s+/g, " ").trim() === name) ??
    null
  );
}

describe("one Settings surface", () => {
  test("merges agent and system settings into five balanced reachable sections", () => {
    render(<Harness />);
    for (const name of ["Assistant", "Capture", "Shortcuts", "Appearance", "General"]) {
      expect(buttonNamed(name)).toBeTruthy();
    }
    for (const gone of ["Interaction", "System", "Placement", "Voice", "Behavior", "Position"]) {
      expect(buttonNamed(gone)).toBeNull();
    }
    expect(
      Array.from(document.querySelectorAll("button")).filter(
        (button) => (button.textContent ?? "").trim() === "Back to Agent",
      ),
    ).toHaveLength(1);
    expect(screen.getByRole("heading", { name: "Assistant" })).toBeTruthy();
    expect(screen.getByText("Applies automatically")).toBeTruthy();
  });

  test("Assistant switches cleanly between Engine and Profile sub-views", () => {
    render(<Harness initial="assistant" />);
    expect(screen.getByText("AI Engine")).toBeTruthy();
    expect(screen.queryByLabelText("Name")).toBeNull();

    fireEvent.click(buttonNamed("Profile")!);
    expect(screen.getByText("About you")).toBeTruthy();
    expect(screen.getByText("How Otto answers")).toBeTruthy();
    expect(screen.getByLabelText("Name")).toBeTruthy();
  });

  test("Shortcuts unifies Notch, Capture, and Quick Answer hotkeys", () => {
    render(<Harness initial="shortcuts" />);
    expect(screen.getByRole("heading", { name: "Shortcuts" })).toBeTruthy();
    expect(document.getElementById("otto-shell-shortcut")).not.toBeNull();
    expect(document.getElementById("otto-hide-shortcut")).not.toBeNull();
    expect(document.getElementById("otto-capture-shortcut")).not.toBeNull();
    expect(document.getElementById("otto-text-capture-shortcut")).not.toBeNull();
    expect(document.getElementById("otto-quick-preview-shortcut")).not.toBeNull();
    expect(document.getElementById("otto-insert-shortcut")).not.toBeNull();
    expect(document.getElementById("otto-followup-shortcut")).not.toBeNull();
  });

  test("Appearance groups placement, interaction, surface material, and collapsible logo studio", () => {
    render(<Harness initial="appearance" />);
    expect(screen.getByRole("heading", { name: "Appearance" })).toBeTruthy();
    expect(screen.getByRole("checkbox", { name: /^Expand on hover/ })).toBeTruthy();
    expect(screen.getByRole("checkbox", { name: /Keep expanded/ })).toBeTruthy();
    expect(screen.queryByText("Hover timing")).toBeNull();
    expect(screen.queryByText("Motion profile")).toBeNull();

    expect(screen.getByText("Background")).toBeTruthy();
    const solid = document.querySelector<HTMLButtonElement>('button[data-active-key="solid"]')!;
    const blur = document.querySelector<HTMLButtonElement>('button[data-active-key="blur"]')!;
    const liquidGlass = document.querySelector<HTMLButtonElement>(
      'button[data-active-key="liquid-glass"]',
    )!;
    expect(solid.getAttribute("aria-pressed")).toBe("true");
    expect(blur.getAttribute("aria-pressed")).toBe("false");
    expect(liquidGlass.getAttribute("aria-pressed")).toBe("false");
    expect(buttonNamed("Transparent")).toBeNull();
    expect(document.querySelector('[data-material-preview="solid"]')).not.toBeNull();
    expect(document.querySelector('[data-material-preview="blur"]')).not.toBeNull();
    expect(document.querySelector('[data-material-preview="liquid-glass"]')).not.toBeNull();

    fireEvent.click(blur);
    const slider = screen.getByRole("slider", { name: /Opacity/ }) as HTMLInputElement;
    expect(slider.value).toBe("78");
    fireEvent.change(slider, { target: { value: "64" } });
    expect(slider.value).toBe("64");

    fireEvent.click(liquidGlass);
    expect(liquidGlass.getAttribute("aria-pressed")).toBe("true");
    expect((screen.getByRole("slider", { name: /Opacity/ }) as HTMLInputElement).value).toBe("64");

    fireEvent.click(solid);
    expect(screen.queryByRole("slider", { name: /Opacity/ })).toBeNull();

    expect(screen.getByText("Notch logo")).toBeTruthy();
    expect(buttonNamed("Extract SVG")).toBeNull();
    const customize = buttonNamed("Customize")!;
    expect(customize.getAttribute("aria-expanded")).toBe("false");
    fireEvent.click(customize);
    expect(buttonNamed("Extract SVG")).toBeTruthy();

    fireEvent.click(buttonNamed("Diamond")!);
    const resetLogo = buttonNamed("Reset logo")!;
    expect(resetLogo).toBeTruthy();
    fireEvent.click(resetLogo);
    expect(buttonNamed("Reset logo")).toBeNull();
  });

  test("General focuses cleanly on privacy, updates with manual check, and Quit", () => {
    let checks = 0;
    render(<Harness initial="general" onCheckUpdate={async () => { checks++; }} />);
    expect(screen.getByRole("heading", { name: "General" })).toBeTruthy();
    expect(screen.queryByText("Notch logo")).toBeNull();
    expect(screen.queryByText("Background")).toBeNull();
    expect(screen.getByRole("checkbox", { name: /Hide from screen capture/ })).toBeTruthy();
    expect(screen.getByText("Hide window temporarily")).toBeTruthy();
    expect(buttonNamed("Hide")).toBeTruthy();
    expect(screen.getByText("Updates")).toBeTruthy();
    fireEvent.click(buttonNamed("Check now")!);
    expect(checks).toBe(1);
    expect(buttonNamed("Quit")).toBeTruthy();
    expect(screen.queryByText("Software update")).toBeNull();
  });

  test("toggles apply immediately without a save button", () => {
    render(<Harness initial="appearance" />);
    const hover = screen.getByRole("checkbox", { name: /^Expand on hover/ }) as HTMLInputElement;
    expect(hover.checked).toBe(false);
    fireEvent.click(hover);
    expect(hover.checked).toBe(true);
    expect(screen.queryByRole("button", { name: "Save" })).toBeNull();
  });

  test("opens on the requested section and the arrow keys move between sections", () => {
    render(<Harness initial="capture" />);
    expect(screen.getByRole("button", { name: "Capture" }).getAttribute("aria-current")).toBe(
      "page",
    );
    fireEvent.keyDown(screen.getByRole("button", { name: "Capture" }), { key: "ArrowDown" });
    expect(screen.getByRole("button", { name: "Shortcuts" }).getAttribute("aria-current")).toBe(
      "page",
    );
    fireEvent.keyDown(screen.getByRole("button", { name: "Shortcuts" }), { key: "ArrowUp" });
    expect(screen.getByRole("button", { name: "Capture" }).getAttribute("aria-current")).toBe(
      "page",
    );
  });

  test("back returns to the Agent", () => {
    let backs = 0;
    render(<Harness onBack={() => backs++} />);
    fireEvent.click(screen.getByRole("button", { name: "Back to Agent" }));
    expect(backs).toBe(1);
  });

  test("renders focus & visibility disclosure collapsed in General settings and expands on click", () => {
    render(<Harness initial="general" />);
    const trigger = screen.getByRole("button", {
      name: /How Otto handles focus & visibility/,
    });
    expect(trigger.getAttribute("aria-expanded")).toBe("false");
    expect(screen.queryByText("Window focus")).toBeNull();
    expect(screen.queryByText("Screen capture")).toBeNull();
    expect(screen.queryByText("What websites can observe")).toBeNull();

    fireEvent.click(trigger);
    expect(trigger.getAttribute("aria-expanded")).toBe("true");
    expect(screen.getByText("Window focus")).toBeTruthy();
    expect(screen.getByText("Screen capture")).toBeTruthy();
    expect(screen.getByText("Temporary window hide")).toBeTruthy();
    expect(screen.getByText("What websites can observe")).toBeTruthy();
    expect(screen.getByText("WDA_EXCLUDEFROMCAPTURE")).toBeTruthy();
    expect(screen.getByText("ShowWindow")).toBeTruthy();
    expect(screen.getByText("getDisplayMedia")).toBeTruthy();
  });
});
