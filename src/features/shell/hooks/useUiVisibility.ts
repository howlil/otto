import { useCallback, useEffect, useRef, useState } from "react";
import {
  getOverlayUiHidden,
  onOverlayUiVisibilityChanged,
  setOverlayUiHidden,
} from "../../../platform/tauri/overlay";
import { nativeAvailable } from "../../../platform/tauri/runtime";

export function useUiVisibility(onHidden?: () => void) {
  const [uiHidden, setUiHidden] = useState(false);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const onHiddenRef = useRef(onHidden);
  onHiddenRef.current = onHidden;

  useEffect(() => {
    if (!nativeAvailable) return;
    let active = true;
    let unlisten: (() => void) | null = null;
    const apply = (hidden: boolean) => {
      if (!active) return;
      setUiHidden(hidden);
      setError(null);
      if (hidden) {
        onHiddenRef.current?.();
      }
    };
    void getOverlayUiHidden()
      .then(apply)
      .catch(() => {});
    void onOverlayUiVisibilityChanged(apply)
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

  const hideUiTemporarily = useCallback(async () => {
    if (!nativeAvailable) return;
    setPending(true);
    setError(null);
    try {
      onHiddenRef.current?.();
      const hidden = await setOverlayUiHidden(true);
      setUiHidden(hidden);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setPending(false);
    }
  }, []);

  return {
    uiHidden,
    uiHideSupported: nativeAvailable,
    uiHidePending: pending,
    uiHideError: error,
    hideUiTemporarily,
  };
}
