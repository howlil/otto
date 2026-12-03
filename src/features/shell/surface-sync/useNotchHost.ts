import { useEffect, useRef, useState } from "react";
import {
  configureNotchHost,
  onNotchHostChanged,
  type NotchHost,
  type NotchPlacement,
  type NotchPosition,
  type NotchRectPx,
} from "../../../platform/tauri/shell";
import { nativeAvailable } from "../../../platform/tauri/runtime";
import { HOST_CAPACITY, type SurfaceSize } from "./layout";

export type HostSettleRequest = {
  id: number;
  position: NotchPosition;
  surfaceRect: NotchRectPx | null;
};

type UseNotchHostParams = {
  placement: NotchPlacement;
  topOffset: number;
  position: NotchPosition | null;
  positionReset: number;
  dockWithOttoOs?: boolean;
  compactCircle?: boolean;
  capacity?: SurfaceSize;
  settle?: HostSettleRequest | null;
  attempt: number;
  report: (message: string) => void;
  onMoved: (position: NotchPosition) => void;
  onSettled?: (position: NotchPosition) => void;
};

type HostRefs = {
  report: (message: string) => void;
  onMoved: (position: NotchPosition) => void;
  onSettled?: (position: NotchPosition) => void;
  position: NotchPosition | null;
  compactCircle: boolean;
  settle: HostSettleRequest | null;
};

function resolveConfiguredRequest(
  placement: NotchPlacement,
  settleId: number,
  settle: HostSettleRequest | null,
  appliedSettleId: { current: number },
  position: NotchPosition | null,
) {
  if (placement !== "floating") return { pos: null, surfaceRect: null };
  if (settle && settle.id === settleId && settle.id !== appliedSettleId.current) {
    appliedSettleId.current = settle.id;
    return { pos: settle.position, surfaceRect: settle.surfaceRect };
  }
  return { pos: position, surfaceRect: null };
}

function subscribeDisplayEvents(
  changed: () => void,
  refs: { current: HostRefs },
  isActive: () => boolean,
): () => void {
  let viewport = `${window.innerWidth},${window.innerHeight},${window.devicePixelRatio}`;
  let unlisten: (() => void) | undefined;
  const resized = () => {
    const next = `${window.innerWidth},${window.innerHeight},${window.devicePixelRatio}`;
    if (next !== viewport) {
      viewport = next;
      changed();
    }
  };
  window.addEventListener("resize", resized);
  void onNotchHostChanged(changed, (moved) => refs.current.onMoved(moved))
    .then((stop) => {
      if (isActive()) unlisten = stop;
      else stop();
    })
    .catch(() => {
      if (isActive()) refs.current.report("Windows display changes could not be observed.");
    });
  return () => {
    unlisten?.();
    window.removeEventListener("resize", resized);
  };
}

async function applyHostConfig(args: {
  placement: NotchPlacement;
  topOffset: number;
  capacity: SurfaceSize;
  attempt: number;
  dockWithOttoOs: boolean;
  settleId: number;
  appliedSettleId: { current: number };
  refs: { current: HostRefs };
  isCurrent: () => boolean;
  onApplied: (applied: NotchHost) => void;
  onFailed: () => void;
}) {
  if (!args.isCurrent()) return;
  const pending = args.settleId > 0 ? args.refs.current.settle : null;
  const { pos, surfaceRect } = resolveConfiguredRequest(
    args.placement,
    args.settleId,
    pending,
    args.appliedSettleId,
    args.refs.current.position,
  );
  try {
    const applied = await configureNotchHost(args.placement, args.topOffset, args.capacity, pos, {
      attempt: args.attempt,
      dockWithOttoOs: args.dockWithOttoOs,
      compactCircle: args.refs.current.compactCircle,
      surfaceRect,
    });
    if (!args.isCurrent()) return;
    args.onApplied(applied);
    if (pos !== null && applied.position) args.refs.current.onSettled?.(applied.position);
  } catch {
    if (!args.isCurrent()) return;
    args.onFailed();
    args.refs.current.report("Windows could not configure Otto. Retry to restore its window.");
  }
}

export function useNotchHost(params: UseNotchHostParams) {
  const {
    placement,
    topOffset,
    position,
    positionReset,
    dockWithOttoOs = true,
    compactCircle = false,
    capacity = HOST_CAPACITY,
    settle = null,
    attempt,
    report,
    onMoved,
    onSettled,
  } = params;
  const [host, setHost] = useState<NotchHost | null>(null);
  const refs = useRef<HostRefs>({ report, onMoved, onSettled, position, compactCircle, settle });
  refs.current = { report, onMoved, onSettled, position, compactCircle, settle };
  const appliedSettleId = useRef(0);
  const chain = useRef(Promise.resolve());
  const version = useRef(0);
  const settleId = settle?.id ?? 0;
  const capW = capacity.width;
  const capH = capacity.height;

  useEffect(() => {
    if (!nativeAvailable) return;
    let active = true;
    let failed = false;
    let frame = 0;
    const apply = (current: number, resetRevision: number) =>
      applyHostConfig({
        placement,
        topOffset,
        capacity: { width: capW, height: capH },
        attempt,
        dockWithOttoOs,
        settleId,
        appliedSettleId,
        refs,
        isCurrent: () => active && current === version.current && resetRevision === positionReset,
        onApplied: (applied) =>
          setHost((previous) => (previous?.revision === applied.revision ? previous : applied)),
        onFailed: () => {
          failed = true;
        },
      });
    const configure = () => {
      const current = ++version.current;
      chain.current = chain.current.catch(() => {}).then(() => apply(current, positionReset));
    };
    const changed = () => {
      if (failed) return;
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(configure);
    };
    configure();
    const stopEvents = subscribeDisplayEvents(changed, refs, () => active);
    return () => {
      active = false;
      cancelAnimationFrame(frame);
      stopEvents();
    };
  }, [placement, topOffset, dockWithOttoOs, positionReset, settleId, attempt, capW, capH]);

  return host;
}
