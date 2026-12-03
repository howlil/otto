import { useEffect, useRef, useState } from "react";
import { nativeAvailable } from "../../../platform/tauri/runtime";
import { shellHideShortcut, shellShortcut } from "../../../platform/tauri/shell-shortcut";

function useShortcutControl(invokeShortcut: (value?: string) => Promise<string>) {
  const [shortcut, setShortcut] = useState("");
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(false);
  const pending = useRef(false);
  const invokeRef = useRef(invokeShortcut);
  invokeRef.current = invokeShortcut;
  useEffect(() => {
    let active = true;
    if (nativeAvailable)
      void invokeRef
        .current()
        .then((value) => {
          if (!active) return;
          const next = typeof value === "string" ? value : "";
          setShortcut(next);
          if (!next) setMessage("Shortcut unavailable. Choose another combination.");
        })
        .catch((error: unknown) => {
          if (active) setMessage(String(error));
        });
    return () => {
      active = false;
    };
  }, []);
  const save = async (next?: string) => {
    if (pending.current) return;
    pending.current = true;
    setBusy(true);
    setMessage("");
    try {
      const saved = await invokeRef.current(next ?? shortcut);
      setShortcut(typeof saved === "string" ? saved : "");
    } catch (error) {
      setMessage(String(error));
    } finally {
      pending.current = false;
      setBusy(false);
    }
  };
  return { shortcut, setShortcut, message, busy, save, available: nativeAvailable };
}

export function useShortcutControls() {
  return useShortcutControl(shellShortcut);
}

export function useHideShortcutControls() {
  return useShortcutControl(shellHideShortcut);
}
