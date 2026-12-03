import { useCallback, useRef, useState } from "react";
import type { AgentProvider, AgentSnapshot } from "../../../platform/tauri/agent";

export const INITIAL_AGENT_SNAPSHOT: AgentSnapshot = {
  runId: 0,
  seq: 0,
  status: "idle",
  provider: "codex",
  threadId: null,
  model: null,
  thinkingEffort: null,
  usage: null,
  rateLimits: [],
  messages: [],
  activity: [],
  capture: { requestId: 0, phase: "idle", error: null },
  error: null,
};

export function useAgentSnapshotState() {
  const [snapshot, setSnapshot] = useState<AgentSnapshot>(INITIAL_AGENT_SNAPSHOT);
  const [draft, setDraft] = useState("");
  const draftEpoch = useRef(0);
  const editDraft = useCallback((value: string) => {
    draftEpoch.current += 1;
    setDraft(value);
  }, []);
  const [provider, setProvider] = useState<AgentProvider>("codex");
  const providerRef = useRef<AgentProvider>(provider);
  const updateProvider = useCallback(
    (next: AgentProvider | ((current: AgentProvider) => AgentProvider)) => {
      setProvider((current) => {
        const resolved = typeof next === "function" ? next(current) : next;
        providerRef.current = resolved;
        return resolved;
      });
    },
    [],
  );
  const [model, setModelValue] = useState<string | null>(null);
  const [thinkingEffort, setThinkingEffortValue] = useState<string | null>(null);
  const sequence = useRef(-1);
  const receive = useCallback((next: AgentSnapshot) => {
    if (next.seq < sequence.current) return false;
    sequence.current = next.seq;
    setSnapshot(next);
    return true;
  }, []);
  const acceptSnapshot = useCallback(
    (next: AgentSnapshot) => {
      if (!receive(next)) return;
      providerRef.current = next.provider;
      setProvider(next.provider);
      setModelValue(next.model);
      setThinkingEffortValue(next.thinkingEffort);
    },
    [receive],
  );

  return {
    snapshot,
    draft,
    setDraft,
    draftEpoch,
    editDraft,
    provider,
    providerRef,
    updateProvider,
    model,
    setModelValue,
    thinkingEffort,
    setThinkingEffortValue,
    receive,
    acceptSnapshot,
  };
}
