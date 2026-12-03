import { useCallback, useEffect, useRef, useState } from "react";
import type { Page, PanelPosition, Placement, Preferences } from "../model/preferences";
import { useShellFocus } from "./useShellFocus";
import { useShellHover } from "./useShellHover";
import { usePanelDrag } from "./usePanelDrag";
import { useSettingsNav } from "./useSettingsNav";

type ShellInteractionOptions = {
  prefs: Preferences;
  surfaceKey?: Placement;
  onDragEnd?: (position: PanelPosition) => void;
};

function prefersReducedMotion(motion: Preferences["motion"]): boolean {
  return (
    motion === "reduced" ||
    (typeof window !== "undefined" && window.matchMedia("(prefers-reduced-motion: reduce)").matches)
  );
}

function useTempPin(expanded: boolean, clickOutside: boolean, onEnable: () => void) {
  const [tempPinned, setTempPinned] = useState(false);

  useEffect(() => {
    if (!expanded || !clickOutside) setTempPinned(false);
  }, [expanded, clickOutside]);

  const toggleTempPin = useCallback(() => {
    if (!tempPinned) onEnable();
    setTempPinned((current) => !current);
  }, [onEnable, tempPinned]);

  const resetTempPin = useCallback(() => setTempPinned(false), []);
  return { tempPinned, toggleTempPin, resetTempPin };
}

export function useShellInteraction({
  prefs,
  surfaceKey = "floating",
  onDragEnd,
}: ShellInteractionOptions) {
  const [page, setPage] = useState<Page>("agent");
  const [mode, setMode] = useState<"compact" | "preview" | "pinned">("compact");
  const [eventMotion, setEventMotion] = useState("");
  const collapseRef = useRef<() => void>(() => {});
  const expanded = mode !== "compact";
  const pinned = mode === "pinned";

  const requestCollapse = useCallback(() => collapseRef.current(), []);
  const hover = useShellHover({
    prefs,
    expanded,
    pinned,
    surfaceKey,
    onCollapse: requestCollapse,
    onPreview: () => setMode("preview"),
  });
  const pin = useCallback(() => {
    hover.clearTimers();
    setMode((current) => (current === "preview" ? "pinned" : current));
  }, [hover.clearTimers]);
  const { tempPinned, toggleTempPin, resetTempPin } = useTempPin(expanded, prefs.clickOutside, pin);
  const collapse = useCallback(() => {
    hover.clearTimers();
    setMode("compact");
    setPage("agent");
    resetTempPin();
  }, [hover.clearTimers, resetTempPin]);
  collapseRef.current = collapse;
  const open = useCallback(
    (next: Page, pinOnOpen = true) => {
      hover.clearTimers();
      setPage(next);
      setMode(pinOnOpen ? "pinned" : "preview");
    },
    [hover.clearTimers],
  );
  const settingsNav = useSettingsNav(() => open("settings"));
  const panelDrag = usePanelDrag({ surfaceKey, expanded, pinned, pin, onDragEnd });
  const back = useCallback(() => setPage("agent"), []);
  const dismiss = useCallback(() => {
    collapse();
    hover.suppressUntilLeave();
  }, [collapse, hover.suppressUntilLeave]);
  const focus = useShellFocus({
    page,
    expanded,
    mode,
    clickOutside: prefs.clickOutside,
    tempPinned,
    setPage,
    collapse,
    dismiss,
  });
  const navigate = useCallback((next: Page) => setPage(next), []);
  return {
    page,
    setPage: navigate,
    expanded,
    pinned,
    pin,
    tempPinned,
    toggleTempPin,
    eventMotion,
    setEventMotion,
    reducedMotion: prefersReducedMotion(prefs.motion),
    isAgent: page === "agent" || page === "settings",
    compactButton: focus.compactButton,
    settingsButton: focus.settingsButton,
    ...settingsNav,
    collapse,
    dismiss,
    open,
    back,
    clearTimers: hover.clearTimers,
    handleEnter: hover.handleEnter,
    handleLeave: hover.handleLeave,
    handlePanelPointerDown: panelDrag.handlePointerDown,
    handlePanelPointerMove: panelDrag.handlePointerMove,
    handlePanelPointerUp: panelDrag.handlePointerUp,
    notePanelMove: panelDrag.noteMoved,
    isPanelDragging: panelDrag.isDragging,
    handleEscape: focus.handleEscape,
  };
}
