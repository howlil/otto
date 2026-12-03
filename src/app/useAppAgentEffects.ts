import { useEffect, useRef } from "react";
import type { AgentStatus } from "../platform/tauri";

function motionCue(status: AgentStatus): string | null {
  if (status === "completed") return "otto-completed";
  if (status === "failed") return "otto-failed";
  return null;
}

export function useAppAgentEffects({
  status,
  stagedId,
  expanded,
  page,
  setEventMotion,
  openAgent,
}: {
  status: AgentStatus;
  stagedId: number | null;
  expanded: boolean;
  page: string;
  setEventMotion: (motion: string) => void;
  openAgent: () => void;
}) {
  const lastStatus = useRef(status);
  useEffect(() => {
    const previous = lastStatus.current;
    lastStatus.current = status;
    if (previous === status) return;
    setEventMotion("");
    const cue = motionCue(status);
    if (!cue) return;
    setEventMotion(cue);
    const timer = setTimeout(() => setEventMotion(""), 460);
    return () => clearTimeout(timer);
  }, [setEventMotion, status]);

  const lastStagedId = useRef<number | null>(stagedId);
  useEffect(() => {
    const previousId = lastStagedId.current;
    lastStagedId.current = stagedId;
    if (stagedId !== null && stagedId !== previousId) {
      if (!expanded || page !== "agent") openAgent();
      requestAnimationFrame(() => {
        document.getElementById("otto-prompt")?.focus({ preventScroll: true });
      });
    }
  }, [expanded, openAgent, page, stagedId]);
}
