import { useCallback, useEffect, useRef, useState, type PointerEvent, type RefObject } from "react";
import type { HostAnchor } from "../../../platform/tauri/shell";
import { PANEL_HEIGHT_RANGE, PANEL_WIDTH_RANGE, type PanelSize } from "../model/preferences";
import type { SurfaceSize } from "../surface-sync/layout";

export type ResizeEdge = "e" | "w" | "s" | "n" | "se" | "sw" | "ne" | "nw";

type DragOrigin = {
  edge: ResizeEdge;
  startX: number;
  startY: number;
  startWidth: number;
  startHeight: number;
  baseWidth: number | null;
  baseHeight: number | null;
  anchor: HostAnchor;
  pointerId: number;
  target: HTMLElement;
};

function clampInt(value: number, range: readonly [number, number]): number {
  return Math.max(range[0], Math.min(range[1], Math.round(value)));
}

function computeNextSize(origin: DragOrigin, screenX: number, screenY: number): PanelSize {
  const dx = screenX - origin.startX;
  const dy = screenY - origin.startY;
  const { edge, anchor } = origin;
  let width = origin.baseWidth;
  let height = origin.baseHeight;
  const horizScale = anchor.horizontal === "center" ? 2 : 1;
  if (edge.includes("e")) {
    width = clampInt(origin.startWidth + dx * horizScale, PANEL_WIDTH_RANGE);
  } else if (edge.includes("w")) {
    width = clampInt(origin.startWidth - dx * horizScale, PANEL_WIDTH_RANGE);
  }
  if (edge.includes("s")) {
    height = clampInt(origin.startHeight + dy, PANEL_HEIGHT_RANGE);
  } else if (edge.includes("n")) {
    height = clampInt(origin.startHeight - dy, PANEL_HEIGHT_RANGE);
  }
  return { width, height };
}

function useResizeListeners(
  resizing: boolean,
  originRef: RefObject<DragOrigin | null>,
  latestDraftRef: RefObject<PanelSize | null>,
  setDraftSize: (next: PanelSize) => void,
  finishResize: () => void,
) {
  useEffect(() => {
    if (!resizing) return;
    const onMove = (event: globalThis.PointerEvent) => {
      const origin = originRef.current;
      if (!origin || event.pointerId !== origin.pointerId) return;
      const next = computeNextSize(origin, event.screenX, event.screenY);
      latestDraftRef.current = next;
      setDraftSize(next);
    };
    const onUp = (event: globalThis.PointerEvent) => {
      if (originRef.current?.pointerId === event.pointerId) finishResize();
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", onUp);
    return () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", onUp);
    };
  }, [finishResize, latestDraftRef, originRef, resizing, setDraftSize]);
}

export function usePanelResize({
  expanded,
  pinned,
  pin,
  panelSize,
  onCommitSize,
}: {
  expanded: boolean;
  pinned: boolean;
  pin: () => void;
  panelSize: PanelSize | null;
  onCommitSize: (next: PanelSize | null) => void;
}) {
  const [draftSize, setDraftSize] = useState<PanelSize | null>(null);
  const [resizing, setResizing] = useState(false);
  const originRef = useRef<DragOrigin | null>(null);
  const latestDraftRef = useRef<PanelSize | null>(null);
  const currentSizeRef = useRef<SurfaceSize | null>(null);
  const currentAnchorRef = useRef<HostAnchor>({ horizontal: "center", vertical: "top" });
  const commitRef = useRef(onCommitSize);
  commitRef.current = onCommitSize;

  const syncGeometry = useCallback((size: SurfaceSize | null, anchor: HostAnchor) => {
    currentSizeRef.current = size;
    currentAnchorRef.current = anchor;
  }, []);

  const finishResize = useCallback(() => {
    const origin = originRef.current;
    if (!origin) return;
    originRef.current = null;
    try {
      origin.target.releasePointerCapture?.(origin.pointerId);
    } catch {}
    const finalSize = latestDraftRef.current;
    latestDraftRef.current = null;
    setResizing(false);
    setDraftSize(null);
    if (finalSize) commitRef.current(finalSize);
  }, []);

  useResizeListeners(resizing, originRef, latestDraftRef, setDraftSize, finishResize);

  const startResize = useCallback(
    (edge: ResizeEdge, event: PointerEvent<HTMLElement>) => {
      const current = currentSizeRef.current;
      if (!expanded || event.button !== 0 || !current) return;
      event.preventDefault();
      event.stopPropagation();
      if (!pinned) pin();
      try {
        event.currentTarget.setPointerCapture?.(event.pointerId);
      } catch {}
      const initial: PanelSize = {
        width: panelSize?.width ?? null,
        height: panelSize?.height ?? null,
      };
      originRef.current = {
        edge,
        startX: event.screenX,
        startY: event.screenY,
        startWidth: current.width,
        startHeight: current.height,
        baseWidth: initial.width,
        baseHeight: initial.height,
        anchor: currentAnchorRef.current,
        pointerId: event.pointerId,
        target: event.currentTarget,
      };
      latestDraftRef.current = initial;
      setDraftSize(initial);
      setResizing(true);
    },
    [expanded, panelSize, pin, pinned],
  );

  const resetSize = useCallback(() => {
    originRef.current = null;
    latestDraftRef.current = null;
    setResizing(false);
    setDraftSize(null);
    commitRef.current(null);
  }, []);

  return {
    activePanelSize: resizing ? draftSize : panelSize,
    resizing,
    syncGeometry,
    startResize,
    resetSize,
  };
}
