import { useCallback, useEffect, useRef, useState } from "react";
import {
  checkAppUpdate,
  closeAppUpdate,
  installAppUpdate,
  type AppUpdate,
} from "../../../platform/updates";
import { nativeAvailable } from "../../../platform/tauri/runtime";
import type { AppUpdateState, AppUpdateViewModel } from "../model/view-model";

export type { AppUpdateState } from "../model/view-model";

const checkInterval = 6 * 60 * 60 * 1000;
const initialCheckDelay = 60_000;

export function useAppUpdate(checkNow = false, restricted = false, busy = false) {
  const [state, setState] = useState<AppUpdateState>(() =>
    nativeAvailable ? { status: "checking" } : { status: "current" },
  );
  const update = useRef<AppUpdate | null>(null);
  const checking = useRef(false);
  const checkedOnce = useRef(false);
  const installBlockedReason = busy
    ? "Finish or stop the active AI response before updating."
    : null;

  const checkForUpdate = useCallback(
    async (manual = true) => {
      if (!nativeAvailable || restricted || checking.current) return;
      checking.current = true;
      checkedOnce.current = true;
      if (manual) setState({ status: "checking" });
      try {
        const next = await checkAppUpdate();
        closeAppUpdate(update.current);
        update.current = next;
        setState(next ? { status: "available", version: next.version } : { status: "current" });
      } catch {
        if (manual) {
          setState({ status: "error" });
        } else {
          setState((current) => (current.status === "available" ? current : { status: "current" }));
        }
      } finally {
        checking.current = false;
      }
    },
    [restricted],
  );

  const installUpdate = useCallback(async () => {
    const pending = update.current;
    if (!pending || restricted || busy) return;
    setState({ status: "installing", version: pending.version });
    try {
      await installAppUpdate(pending);
    } catch {
      setState({ status: "error" });
    }
  }, [busy, restricted]);

  useEffect(() => {
    if (!restricted && checkNow && !checkedOnce.current) {
      void checkForUpdate(false);
    }
  }, [checkForUpdate, checkNow, restricted]);

  useEffect(() => {
    if (restricted) {
      closeAppUpdate(update.current);
      update.current = null;
      return;
    }
    const initial = window.setTimeout(() => {
      if (!checkedOnce.current) void checkForUpdate(false);
    }, initialCheckDelay);
    const interval = window.setInterval(() => void checkForUpdate(false), checkInterval);
    return () => {
      window.clearTimeout(initial);
      window.clearInterval(interval);
      closeAppUpdate(update.current);
      update.current = null;
    };
  }, [checkForUpdate, restricted]);

  return {
    state,
    installBlockedReason,
    checkForUpdate,
    installUpdate,
  } satisfies AppUpdateViewModel;
}
