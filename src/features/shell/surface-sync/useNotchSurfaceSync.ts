import { useLayoutEffect, useRef, useState } from "react";
import type {
  HostAnchor,
  NotchPlacement,
  NotchPosition,
  NotchSurface,
} from "../../../platform/tauri/shell";
import type { NotchGeometry } from "../model/motion";
import type { NotchShape } from "../model/placement";
import type { PanelSize } from "../model/preferences";
import { createGeometryQueue } from "./geometry-queue";
import { hostCapacityFor, surfaceLayout } from "./layout";
import { nextMotionState, type MotionState } from "./motion-state";
import { useNotchHost, type HostSettleRequest } from "./useNotchHost";
import { useRenderedRegion } from "./useRenderedRegion";

export { createGeometryQueue } from "./geometry-queue";
export type { HostSettleRequest } from "./useNotchHost";
export type { SurfaceSize } from "./layout";

const defaultAnchor: HostAnchor = { horizontal: "center", vertical: "top" };

export function useNotchSurfaceSync({
  surface,
  shape,
  topOffset,
  position = null,
  positionReset = 0,
  dockWithOttoOs = true,
  compactCircle = false,
  panelSize = null,
  resizing = false,
  settle = null,
  measuredHeight,
  reducedMotion,
  durationMs,
  attempt,
  onObserved,
  onError,
  onMoved = () => {},
  onSettled,
}: {
  surface: NotchSurface;
  shape: NotchShape;
  topOffset: number;
  position?: NotchPosition | null;
  positionReset?: number;
  dockWithOttoOs?: boolean;
  compactCircle?: boolean;
  panelSize?: PanelSize | null;
  resizing?: boolean;
  settle?: HostSettleRequest | null;
  measuredHeight: number | undefined;
  reducedMotion: boolean;
  durationMs: number;
  attempt: number;
  onObserved: (placement: NotchPlacement) => void;
  onError: (message: string) => void;
  onMoved?: (position: NotchPosition) => void;
  onSettled?: (position: NotchPosition) => void;
}) {
  const capacity = hostCapacityFor(panelSize, resizing);
  const host = useNotchHost({
    placement: shape === "attached" ? "attached" : "floating",
    topOffset,
    position,
    positionReset,
    dockWithOttoOs,
    compactCircle,
    capacity,
    settle,
    attempt,
    report: onError,
    onMoved,
    onSettled,
  });
  const next: NotchGeometry = { surface, height: measuredHeight };
  const hostRevision = host?.revision ?? 0;
  const [motion, setMotion] = useState<MotionState>({
    previous: next,
    attempt,
    duration: 0,
    reducedMotion,
    durationMs,
    hostRevision,
    endsAt: 0,
  });
  const updated = nextMotionState(motion, {
    next,
    attempt,
    reducedMotion,
    durationMs,
    hostRevision,
  });
  if (updated) setMotion(updated);
  const size = surfaceLayout(surface, shape, measuredHeight, host, panelSize);
  const effectiveDuration = resizing || reducedMotion ? 0 : motion.duration;
  const stageRef = useRef<HTMLDivElement>(null);
  const queue = useRef(createGeometryQueue());
  useLayoutEffect(() => {
    queue.current.resume();
    return () => queue.current.dispose();
  }, []);
  const recovery = useRenderedRegion({
    stageRef,
    host,
    size,
    shape,
    durationMs: effectiveDuration,
    retry: attempt,
    queue: queue.current,
    onError,
    onObserved: (placement) => {
      if (placement === (shape === "attached" ? "attached" : "floating")) onObserved(placement);
    },
  });
  const anchor = host?.anchor ?? defaultAnchor;
  if (recovery)
    return {
      size: {
        width: recovery.region.body.width / recovery.scale,
        height: recovery.region.body.height / recovery.scale,
      },
      nativeSize: host ?? capacity,
      scale: recovery.scale,
      morphMs: 0,
      sizingHost: host,
      stageRef,
      placement: recovery.region.shoulder > 0 ? ("attached" as const) : ("floating" as const),
      anchor,
      recovery,
    };
  return {
    size,
    nativeSize: host ?? capacity,
    scale: host?.scale ?? 1,
    morphMs: effectiveDuration,
    sizingHost: host,
    stageRef,
    placement: host?.placement ?? "floating",
    anchor,
    recovery,
  };
}
