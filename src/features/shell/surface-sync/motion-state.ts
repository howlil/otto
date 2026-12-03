import {
  isContentResize,
  isFirstMeasurement,
  retargetDuration,
  shouldAnimateNotch,
  type NotchGeometry,
} from "../model/motion";

export type MotionState = {
  previous: NotchGeometry;
  attempt: number;
  duration: number;
  reducedMotion: boolean;
  durationMs: number;
  hostRevision: number;
  endsAt: number;
};

export type MotionInput = {
  next: NotchGeometry;
  attempt: number;
  reducedMotion: boolean;
  durationMs: number;
  hostRevision: number;
};

export function nextMotionState(motion: MotionState, input: MotionInput): MotionState | null {
  const { next, attempt, reducedMotion, durationMs, hostRevision } = input;
  const unchanged =
    motion.previous.surface === next.surface &&
    motion.previous.height === next.height &&
    motion.attempt === attempt &&
    motion.reducedMotion === reducedMotion &&
    motion.durationMs === durationMs &&
    motion.hostRevision === hostRevision;
  if (unchanged) return null;
  const sameHost = motion.attempt === attempt && motion.hostRevision === hostRevision;
  const animate = sameHost && shouldAnimateNotch(motion.previous, next, reducedMotion);
  const now = performance.now();
  const heightOnly = isContentResize(motion.previous, next);
  const firstMeasurement = sameHost && !reducedMotion && isFirstMeasurement(motion.previous, next);
  const duration = retargetDuration({
    animate,
    durationMs: reducedMotion ? 0 : durationMs,
    remainingMs: motion.endsAt - now,
    heightOnly,
    firstMeasurement,
  });
  return {
    previous: next,
    attempt,
    reducedMotion,
    durationMs,
    hostRevision,
    duration,
    endsAt:
      heightOnly || firstMeasurement ? Math.max(motion.endsAt, now + duration) : now + duration,
  };
}
