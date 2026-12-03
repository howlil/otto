import { afterEach, describe, expect, mock, test } from "bun:test";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { useState } from "react";
import type { CaptureMouseTrigger, CaptureSource } from "../../src/platform/tauri";

const configuredSources: CaptureSource[] = [];
const configuredMouseTriggers: CaptureMouseTrigger[] = [];
const configuredQuickPreviews: boolean[] = [];
const configuredQuickPreviewFollowCursors: boolean[] = [];
const configuredQuickPreviewShortcuts: string[] = [];
const configuredInsertShortcuts: string[] = [];
const configuredFollowupShortcuts: string[] = [];
let mouseTriggerFailure: string | null = null;
let shortcutFailure: string | null = null;

mock.module("../../src/platform/tauri/runtime", () => ({ nativeAvailable: true }));
mock.module("../../src/platform/tauri/capture", () => ({
  configureCaptureSource: async (source: CaptureSource) => {
    configuredSources.push(source);
  },
  configureCaptureShortcut: async () => {},
  insertAgentText: async () => {},
  getCaptureTargetTitle: async () => "Browser Window",
}));
mock.module("../../src/platform/tauri/capture-staged", () => ({
  configureTextCaptureShortcut: async () => {},
  configureQuickPreview: async (enabled: boolean) => {
    configuredQuickPreviews.push(enabled);
  },
  configureQuickPreviewFollowCursor: async (enabled: boolean) => {
    configuredQuickPreviewFollowCursors.push(enabled);
  },
  configureQuickPreviewShortcut: async (shortcut: string) => {
    if (shortcutFailure) throw new Error(shortcutFailure);
    configuredQuickPreviewShortcuts.push(shortcut);
  },
  configureInsertShortcut: async (shortcut: string) => {
    if (shortcutFailure) throw new Error(shortcutFailure);
    configuredInsertShortcuts.push(shortcut);
  },
  configureFollowupShortcut: async (shortcut: string) => {
    if (shortcutFailure) throw new Error(shortcutFailure);
    configuredFollowupShortcuts.push(shortcut);
  },
  setNotchExpandedForPreview: async () => {},
  configureCaptureAutoSend: async () => {},
  configureCaptureMouseTrigger: async (trigger: CaptureMouseTrigger) => {
    if (mouseTriggerFailure) throw new Error(mouseTriggerFailure);
    configuredMouseTriggers.push(trigger);
  },
  stageAgentImage: async () => ({}),
  clearStagedCapture: async () => {},
  captureAgentSourceNow: async () => {},
}));

const { CaptureSettings } = await import("../../src/features/agent/capture/CaptureSettings");
const { useCaptureMouseTrigger } = await import(
  "../../src/features/agent/capture/useCaptureMouseTrigger"
);
const { useCaptureSource } = await import("../../src/features/agent/capture/useCaptureSource");
const { useQuickAnswerSettings } = await import(
  "../../src/features/agent/capture/useQuickAnswerSettings"
);

function AgentCaptureSettings({
  capture,
  focusCaptureShortcut,
  imageTransport = true,
}: {
  capture: Record<string, unknown>;
  focusCaptureShortcut: boolean;
  imageTransport?: boolean;
}) {
  return (
    <CaptureSettings
      agent={{ capture, readiness: { imageTransport, status: "ready" } } as never}
      focusShortcut={focusCaptureShortcut}
    />
  );
}

function CaptureSourceHarness() {
  const [captureMessage, setMessage] = useState("");
  const [savingCapture, setSavingCapture] = useState(false);
  const { source, selectSource, sourceReady, sourcePending } = useCaptureSource(setMessage);
  const { mouseTrigger, selectMouseTrigger, mouseTriggerPending } =
    useCaptureMouseTrigger(setMessage);
  const quickAnswer = useQuickAnswerSettings({
    notchExpanded: false,
    sourceReady,
    sourcePending,
    savingCapture,
    setSavingCapture,
    setCaptureMessage: setMessage,
  });
  return (
    <AgentCaptureSettings
      capture={{
        source,
        selectSource,
        mouseTrigger,
        selectMouseTrigger,
        mouseTriggerPending,
        ...quickAnswer,
        targetTitle: "Browser Window",
        targetWarning: null,
        targetPending: false,
        refreshTarget: async () => {},
        sourceReady,
        sourcePending,
        shortcut: "Ctrl+Shift+O",
        setShortcut: () => {},
        captureMessage,
        savingCapture,
        available: true,
        saveShortcut: async () => {},
      }}
      focusCaptureShortcut={false}
    />
  );
}

afterEach(() => {
  cleanup();
  configuredSources.length = 0;
  configuredMouseTriggers.length = 0;
  configuredQuickPreviews.length = 0;
  configuredQuickPreviewFollowCursors.length = 0;
  configuredQuickPreviewShortcuts.length = 0;
  configuredInsertShortcuts.length = 0;
  configuredFollowupShortcuts.length = 0;
  mouseTriggerFailure = null;
  shortcutFailure = null;
  localStorage.clear();
});

describe("Agent capture source settings", () => {
  test("offers selected text without querying a window target", () => {
    let refreshed = 0;
    render(
      <AgentCaptureSettings
        capture={{
          source: "selectedText",
          selectSource: async () => {},
          targetTitle: "Browser Window",
          targetWarning: null,
          targetPending: false,
          refreshTarget: async () => {
            refreshed += 1;
          },
          sourceReady: true,
          sourcePending: false,
          shortcut: "Ctrl+Shift+O",
          setShortcut: () => {},
          captureMessage: "",
          savingCapture: false,
          available: true,
          saveShortcut: async () => {},
        }}
        focusCaptureShortcut={false}
      />,
    );

    const selectedText = screen.getByRole("button", { name: /^Selected text(?! shortcut)/ });
    expect(selectedText.getAttribute("aria-pressed")).toBe("true");
    expect(selectedText.getAttribute("title")).toBe(
      "The text you highlighted in another app. No screenshot.",
    );
    expect(screen.queryByText("Last observed: Browser Window")).toBeNull();
    expect(refreshed).toBe(0);
  });

  test("offers scrolling capture and keeps target status visible", () => {
    const selected: CaptureSource[] = [];
    let refreshed = 0;
    render(
      <AgentCaptureSettings
        capture={{
          source: "scrollingWindow",
          selectSource: async (next) => {
            selected.push(next);
          },
          targetTitle: "Docs - Browser",
          targetWarning: null,
          targetPending: false,
          refreshTarget: async () => {
            refreshed += 1;
          },
          sourceReady: true,
          sourcePending: false,
          shortcut: "Ctrl+Shift+O",
          setShortcut: () => {},
          captureMessage: "",
          savingCapture: false,
          available: true,
          saveShortcut: async () => {},
        }}
        focusCaptureShortcut={false}
      />,
    );

    const scrolling = screen.getByRole("button", { name: /^Scrolling window/ });
    expect(scrolling.getAttribute("aria-pressed")).toBe("true");
    expect(screen.getByText("Last observed: Docs - Browser")).toBeTruthy();
    expect(refreshed).toBe(1);
    fireEvent.click(scrolling);
    expect(selected).toEqual(["scrollingWindow"]);
  });

  test("restores and saves the scrolling source preference", async () => {
    localStorage.setItem("otto.capture.source", "scrollingWindow");
    render(<CaptureSourceHarness />);

    await waitFor(() => {
      expect(configuredSources).toEqual(["scrollingWindow"]);
    });

    fireEvent.click(screen.getByRole("button", { name: /^Full screen/ }));
    await waitFor(() => {
      expect(configuredSources).toEqual(["scrollingWindow", "fullScreen"]);
    });

    fireEvent.click(screen.getByRole("button", { name: /^Scrolling window/ }));
    await waitFor(() => {
      expect(configuredSources).toEqual(["scrollingWindow", "fullScreen", "scrollingWindow"]);
    });
    expect(localStorage.getItem("otto.capture.source")).toBe("scrollingWindow");
  });

  test("restores the selected-text source preference", async () => {
    localStorage.setItem("otto.capture.source", "selectedText");
    render(<CaptureSourceHarness />);

    await waitFor(() => {
      expect(configuredSources).toEqual(["selectedText"]);
    });
  });

  test("offers area selection without querying a window target and persists region", async () => {
    let refreshed = 0;
    const { unmount } = render(
      <AgentCaptureSettings
        capture={{
          source: "region",
          selectSource: async () => {},
          targetTitle: "Browser Window",
          targetWarning: null,
          targetPending: false,
          refreshTarget: async () => {
            refreshed += 1;
          },
          sourceReady: true,
          sourcePending: false,
          shortcut: "Ctrl+Shift+O",
          setShortcut: () => {},
          captureMessage: "",
          savingCapture: false,
          available: true,
          saveShortcut: async () => {},
        }}
        focusCaptureShortcut={false}
      />,
    );

    const region = screen.getByRole("button", { name: /^Region snip/ });
    expect(region.getAttribute("aria-pressed")).toBe("true");
    expect(screen.queryByText("Last observed: Browser Window")).toBeNull();
    expect(refreshed).toBe(0);
    unmount();

    localStorage.setItem("otto.capture.source", "region");
    render(<CaptureSourceHarness />);

    await waitFor(() => {
      expect(configuredSources).toEqual(["region"]);
    });
  });

  test("gates area selection on image-capable providers", () => {
    render(
      <AgentCaptureSettings
        imageTransport={false}
        capture={{
          source: "selectedText",
          selectSource: async () => {},
          targetTitle: null,
          targetWarning: null,
          targetPending: false,
          refreshTarget: async () => {},
          sourceReady: true,
          sourcePending: false,
          shortcut: "Ctrl+Shift+O",
          setShortcut: () => {},
          captureMessage: "",
          savingCapture: false,
          available: true,
          saveShortcut: async () => {},
        }}
        focusCaptureShortcut={false}
      />,
    );

    expect(screen.getByRole("button", { name: /^Region snip/ }).hasAttribute("disabled")).toBe(true);
  });

  test("orders visual capture sources consistently ahead of text-only capture", () => {
    render(
      <AgentCaptureSettings
        capture={{
          source: "region",
          selectSource: async () => {},
          targetTitle: null,
          targetWarning: null,
          targetPending: false,
          refreshTarget: async () => {},
          sourceReady: true,
          sourcePending: false,
          shortcut: "Ctrl+Shift+O",
          setShortcut: () => {},
          captureMessage: "",
          savingCapture: false,
          available: true,
          saveShortcut: async () => {},
        }}
        focusCaptureShortcut={false}
      />,
    );

    const buttons = screen
      .getAllByRole("button")
      .map((button) => button.getAttribute("data-active-key"))
      .filter((key): key is string =>
        ["region", "window", "scrollingWindow", "fullScreen", "selectedText"].includes(key ?? ""),
      );
    expect(buttons).toEqual(["region", "window", "scrollingWindow", "fullScreen", "selectedText"]);
  });

  test("exposes independent selected text shortcut and after-capturing delivery choices", () => {
    const toggled: boolean[] = [];
    render(
      <AgentCaptureSettings
        capture={{
          source: "window",
          selectSource: async () => {},
          targetTitle: "Browser Window",
          targetWarning: null,
          targetPending: false,
          refreshTarget: async () => {},
          sourceReady: true,
          sourcePending: false,
          shortcut: "Ctrl+Shift+O",
          setShortcut: () => {},
          textShortcut: "Ctrl+Shift+T",
          saveTextShortcut: async () => {},
          autoSend: false,
          setAutoSend: async (next: boolean) => {
            toggled.push(next);
          },
          captureMessage: "",
          savingCapture: false,
          available: true,
          saveShortcut: async () => {},
        }}
        focusCaptureShortcut={false}
      />,
    );

    expect(screen.getByText("Selected text shortcut")).toBeTruthy();
    const stageButton = screen.getByRole("button", { name: /^Stage in composer/ });
    const instantButton = screen.getByRole("button", { name: /^Instant auto-send/ });
    expect(stageButton.getAttribute("aria-pressed")).toBe("true");
    expect(instantButton.getAttribute("aria-pressed")).toBe("false");
    fireEvent.click(instantButton);
    expect(toggled).toEqual([true]);
  });

  test("restores, persists, and preserves prior confirmed mouse trigger on error", async () => {
    localStorage.setItem("otto.capture.mouseTrigger", "middleClick");
    render(<CaptureSourceHarness />);

    await waitFor(() => {
      expect(configuredMouseTriggers).toEqual(["middleClick"]);
    });
    expect(screen.getByRole("button", { name: /^Middle-click/ }).getAttribute("aria-pressed")).toBe(
      "true",
    );

    fireEvent.click(screen.getByRole("button", { name: /^Side button/ }));
    await waitFor(() => {
      expect(configuredMouseTriggers).toEqual(["middleClick", "sideButton"]);
    });
    expect(localStorage.getItem("otto.capture.mouseTrigger")).toBe("sideButton");
    expect(screen.getByRole("button", { name: /^Side button/ }).getAttribute("aria-pressed")).toBe(
      "true",
    );

    mouseTriggerFailure = "Windows rejected the mouse capture trigger hook.";
    fireEvent.click(screen.getByRole("button", { name: /^Triple left-click/ }));
    await waitFor(() => {
      expect(screen.getByText(/Mouse trigger not confirmed:/)).toBeTruthy();
    });
    expect(localStorage.getItem("otto.capture.mouseTrigger")).toBe("sideButton");
    expect(screen.getByRole("button", { name: /^Side button/ }).getAttribute("aria-pressed")).toBe(
      "true",
    );
  });

  test("gates active mouse trigger modes on image-capable providers while keeping Off enabled", () => {
    render(
      <AgentCaptureSettings
        imageTransport={false}
        capture={{
          source: "selectedText",
          selectSource: async () => {},
          mouseTrigger: "off",
          selectMouseTrigger: async () => {},
          targetTitle: null,
          targetWarning: null,
          targetPending: false,
          refreshTarget: async () => {},
          sourceReady: true,
          sourcePending: false,
          shortcut: "Ctrl+Shift+O",
          setShortcut: () => {},
          captureMessage: "",
          savingCapture: false,
          available: true,
          saveShortcut: async () => {},
        }}
        focusCaptureShortcut={false}
      />,
    );

    const offButton = screen.getByRole("button", { name: /^Off/ });
    const tripleButton = screen.getByRole("button", { name: /^Triple left-click/ });
    const middleButton = screen.getByRole("button", { name: /^Middle-click/ });
    const sideButton = screen.getByRole("button", { name: /^Side button/ });
    expect(offButton.hasAttribute("disabled")).toBe(false);
    expect(offButton.getAttribute("aria-pressed")).toBe("true");
    expect(tripleButton.hasAttribute("disabled")).toBe(true);
    expect(middleButton.hasAttribute("disabled")).toBe(true);
    expect(sideButton.hasAttribute("disabled")).toBe(true);
    expect(tripleButton.getAttribute("title")).toContain("Needs a provider that accepts images");
  });

  test("defaults quick answer preview off, persists toggle, and wires preview and insert shortcuts", async () => {
    render(<CaptureSourceHarness />);

    await waitFor(() => {
      expect(configuredQuickPreviews).toEqual([false]);
      expect(configuredQuickPreviewShortcuts).toEqual(["Ctrl+Alt+P"]);
      expect(configuredInsertShortcuts).toEqual(["Ctrl+Alt+I"]);
      expect(configuredFollowupShortcuts).toEqual(["Ctrl+Alt+F"]);
    });

    const toggle = screen.getByRole("checkbox", {
      name: /Quick answer preview/,
    }) as HTMLInputElement;
    expect(toggle.checked).toBe(false);
    expect(screen.getByText("Quick preview shortcut")).toBeTruthy();
    expect(screen.getByText("Insert answer shortcut")).toBeTruthy();
    expect(screen.getByText("Quick follow-up shortcut")).toBeTruthy();

    fireEvent.click(toggle);
    await waitFor(() => {
      expect(configuredQuickPreviews).toEqual([false, true]);
    });
    expect(localStorage.getItem("otto.capture.quickPreview")).toBe("true");
    expect(toggle.checked).toBe(true);
  });

  test("renders quick follow-up shortcut default and persists recorded shortcut", async () => {
    render(<CaptureSourceHarness />);

    await waitFor(() => {
      expect(configuredFollowupShortcuts).toEqual(["Ctrl+Alt+F"]);
    });

    const recorder = document.getElementById("otto-followup-shortcut") as HTMLButtonElement;
    expect(recorder).toBeTruthy();
    expect(recorder.textContent).toBe("CtrlAltF");

    fireEvent.click(recorder);
    fireEvent.keyDown(recorder, { code: "KeyK", ctrlKey: true, altKey: true });

    await waitFor(() => {
      expect(configuredFollowupShortcuts).toEqual(["Ctrl+Alt+F", "Ctrl+Alt+K"]);
    });
    expect(localStorage.getItem("otto.capture.followupShortcut")).toBe("Ctrl+Alt+K");
    expect(recorder.textContent).toBe("CtrlAltK");
  });

  test("gates Follow cursor on Quick answer preview and invokes setQuickPreviewFollowCursor", async () => {
    const followUpdates: boolean[] = [];
    const { rerender, unmount } = render(
      <AgentCaptureSettings
        capture={{
          source: "region",
          selectSource: async () => {},
          targetTitle: null,
          targetWarning: null,
          targetPending: false,
          refreshTarget: async () => {},
          sourceReady: true,
          sourcePending: false,
          shortcut: "Ctrl+Shift+O",
          setShortcut: () => {},
          quickPreview: false,
          quickPreviewFollowCursor: false,
          setQuickPreviewFollowCursor: async (next: boolean) => {
            followUpdates.push(next);
          },
          captureMessage: "",
          savingCapture: false,
          available: true,
          saveShortcut: async () => {},
        }}
        focusCaptureShortcut={false}
      />,
    );

    const followToggle = screen.getByRole("checkbox", {
      name: /Follow cursor/,
    }) as HTMLInputElement;
    expect(followToggle.disabled).toBe(true);
    expect(followToggle.checked).toBe(false);

    rerender(
      <AgentCaptureSettings
        capture={{
          source: "region",
          selectSource: async () => {},
          targetTitle: null,
          targetWarning: null,
          targetPending: false,
          refreshTarget: async () => {},
          sourceReady: true,
          sourcePending: false,
          shortcut: "Ctrl+Shift+O",
          setShortcut: () => {},
          quickPreview: true,
          quickPreviewFollowCursor: false,
          setQuickPreviewFollowCursor: async (next: boolean) => {
            followUpdates.push(next);
          },
          captureMessage: "",
          savingCapture: false,
          available: true,
          saveShortcut: async () => {},
        }}
        focusCaptureShortcut={false}
      />,
    );

    expect(followToggle.disabled).toBe(false);
    fireEvent.click(followToggle);
    expect(followUpdates).toEqual([true]);
    unmount();

    render(<CaptureSourceHarness />);
    await waitFor(() => {
      expect(configuredQuickPreviewFollowCursors).toEqual([false]);
    });
    const previewToggle = screen.getByRole("checkbox", {
      name: /Quick answer preview/,
    }) as HTMLInputElement;
    const harnessFollowToggle = screen.getByRole("checkbox", {
      name: /Follow cursor/,
    }) as HTMLInputElement;
    expect(harnessFollowToggle.disabled).toBe(true);
    fireEvent.click(previewToggle);
    await waitFor(() => {
      expect(harnessFollowToggle.disabled).toBe(false);
    });
    fireEvent.click(harnessFollowToggle);
    await waitFor(() => {
      expect(configuredQuickPreviewFollowCursors).toEqual([false, true]);
    });
    expect(localStorage.getItem("otto.capture.quickPreviewFollowCursor")).toBe("true");
    expect(harnessFollowToggle.checked).toBe(true);
  });

  test("renders quick preview study shortcuts collapsed and expands on click", () => {
    render(
      <AgentCaptureSettings
        capture={{
          source: "region",
          selectSource: async () => {},
          targetTitle: null,
          targetWarning: null,
          targetPending: false,
          refreshTarget: async () => {},
          sourceReady: true,
          sourcePending: false,
          shortcut: "Ctrl+Shift+O",
          setShortcut: () => {},
          captureMessage: "",
          savingCapture: false,
          available: true,
          saveShortcut: async () => {},
        }}
        focusCaptureShortcut={false}
      />,
    );

    const toggle = screen.getByRole("button", { name: /Quick preview study shortcuts/ });
    expect(toggle.getAttribute("aria-expanded")).toBe("false");
    expect(screen.queryByText("Ctrl+Shift+←→")).toBeNull();
    expect(screen.queryByText("Ctrl+Shift+F")).toBeNull();
    expect(screen.queryByText(/Explain simpler/)).toBeNull();

    fireEvent.click(toggle);
    expect(toggle.getAttribute("aria-expanded")).toBe("true");
    expect(screen.getByText("Ctrl+Shift+↑↓")).toBeTruthy();
    expect(screen.getByText("Scroll answer")).toBeTruthy();
    expect(screen.getByText("Ctrl+Shift+←→")).toBeTruthy();
    expect(screen.getByText("Browse turns in chain")).toBeTruthy();
    expect(screen.getByText("Ctrl+Shift+F")).toBeTruthy();
    expect(screen.getByText("Type follow-up in same session")).toBeTruthy();
    expect(screen.getByText("Ctrl+Shift+E")).toBeTruthy();
    expect(screen.getByText("Explain simpler (follow-up)")).toBeTruthy();
    expect(screen.getByText("Ctrl+Shift+R")).toBeTruthy();
    expect(screen.getByText("Retry last answer")).toBeTruthy();
    expect(screen.getByText("Ctrl+Shift+C")).toBeTruthy();
    expect(screen.getByText("Copy viewed turn")).toBeTruthy();
    expect(screen.getByText("Ctrl+Shift+N")).toBeTruthy();
    expect(screen.getByText("Start new topic")).toBeTruthy();

    fireEvent.click(toggle);
    expect(toggle.getAttribute("aria-expanded")).toBe("false");
    expect(screen.queryByText("Ctrl+Shift+←→")).toBeNull();
  });
});
