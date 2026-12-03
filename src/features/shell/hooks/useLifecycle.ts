import { useCallback, useEffect, useRef, useState } from "react";
import {
  enterRestrictedMode as invokeEnterRestrictedMode,
  getLifecycleStatus,
  onLifecycleChanged,
  type LifecycleSnapshot,
} from "../../../platform/tauri/lifecycle";
import { nativeAvailable } from "../../../platform/tauri/runtime";

export function useLifecycle(onRestricted?: () => void) {
  const [snapshot, setSnapshot] = useState<LifecycleSnapshot | null>(null);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const onRestrictedRef = useRef(onRestricted);
  onRestrictedRef.current = onRestricted;

  useEffect(() => {
    if (!nativeAvailable) return;
    let active = true;
    let unlisten: (() => void) | null = null;
    const apply = (next: LifecycleSnapshot) => {
      if (!active) return;
      setSnapshot(next);
      setError(next.lastError);
      if (next.restricted) {
        onRestrictedRef.current?.();
      }
    };
    void getLifecycleStatus()
      .then(apply)
      .catch(() => {});
    void onLifecycleChanged(apply)
      .then((stop) => {
        if (!active) {
          stop();
        } else {
          unlisten = stop;
        }
      })
      .catch(() => {});
    return () => {
      active = false;
      unlisten?.();
    };
  }, []);

  const enterRestricted = useCallback(async (reason?: string) => {
    setPending(true);
    setError(null);
    try {
      onRestrictedRef.current?.();
      const next = await invokeEnterRestrictedMode(reason ?? "User enabled restricted mode");
      setSnapshot(next);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setPending(false);
    }
  }, []);

  return {
    lifecycleSnapshot: snapshot,
    restricted: snapshot?.restricted ?? false,
    restrictedSupported: nativeAvailable,
    restrictedPending: pending,
    restrictedError: error,
    enterRestrictedMode: enterRestricted,
  };
}
