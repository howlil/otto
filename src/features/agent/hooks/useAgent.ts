import { useCallback, useState } from "react";
import { useAgentCapture } from "../capture/useAgentCapture";
import { useCaptureShortcut } from "../capture/useCaptureShortcut";
import { useAgentHistory } from "../history/useAgentHistory";
import { captureIsWorking } from "../model/status";
import type { AgentSnapshot } from "../../../platform/tauri/agent";
import type { AgentViewModel } from "../model/view-model";
import { useAgentConnection } from "./useAgentConnection";
import { useAgentGuidance } from "./useAgentGuidance";
import { useProviderReadiness } from "./useAgentReadiness";
import { useAgentRequestActions, useAgentSubmission, useNewAgentChat } from "./useAgentRequests";
import { useAgentRuntimeActions } from "./useAgentRuntimeActions";
import { preferredSelectionFor, useAgentRuntimePrefs } from "./useAgentRuntimePrefs";
import { useAgentSnapshotState } from "./useAgentSnapshot";
import { useAgentTurnControls } from "./useAgentTurnControls";

export type { AgentErrorKind, AgentViewModel } from "../model/view-model";

export function useAgent(
  readinessActive: boolean,
  warmActive = readinessActive,
  notchExpanded = readinessActive,
): AgentViewModel {
  const capture = useCaptureShortcut(notchExpanded);
  const captureOps = useAgentCapture();
  const [skipProfileOnce, setSkipProfileOnce] = useState(false);
  const toggleSkipProfileOnce = useCallback(() => setSkipProfileOnce((v) => !v), []);
  const resetSkipProfileOnce = useCallback(() => setSkipProfileOnce(false), []);
  const guidance = useAgentGuidance();
  const state = useAgentSnapshotState();
  const {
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
  } = state;
  const activeRun = ["starting", "streaming", "stopping"].includes(snapshot.status);
  const captureBusy = captureIsWorking(snapshot.capture.phase);
  const { readiness, refreshing, providers, refreshProvider, refreshPath } = useProviderReadiness(
    provider,
    model,
    readinessActive,
    warmActive,
  );
  const runtimePrefs = useAgentRuntimePrefs();
  const pinnedModels = runtimePrefs.prefs.pinnedModels[provider] ?? [];
  const togglePinnedModel = useCallback(
    (modelId: string) => runtimePrefs.togglePinnedModel(provider, modelId),
    [provider, runtimePrefs.togglePinnedModel],
  );
  const installed = readiness.status === "checking" ? null : readiness.status === "ready";
  const connection = useAgentConnection(receive, acceptSnapshot);
  const {
    submitted,
    markAccepted,
    pending: submissionPending,
    setPending: setSubmissionPending,
    clearPending,
  } = useAgentSubmission(snapshot, setDraft, draftEpoch);
  const runtime = useAgentRuntimeActions({
    provider,
    model,
    readiness,
    prefs: runtimePrefs.prefs,
    blocked: activeRun || submissionPending || captureBusy,
    setProvider: updateProvider,
    setModel: setModelValue,
    setThinkingEffort: setThinkingEffortValue,
    recordSelection: runtimePrefs.recordSelection,
    clearError: connection.clearError,
    setRequestError: connection.setRequestError,
  });
  const operationBusy = activeRun || runtime.pending || submissionPending;
  const locked = operationBusy || captureBusy;
  const onHistoryOpened = useCallback(
    (next: AgentSnapshot) => {
      submitted.current = null;
      clearPending();
      acceptSnapshot(next);
    },
    [acceptSnapshot, clearPending, submitted],
  );
  const history = useAgentHistory({ onOpened: onHistoryOpened });
  const requestShared = {
    busy: operationBusy,
    isRuntimePending: runtime.isPending,
    draft,
    draftEpoch,
    provider,
    readiness,
    model,
    thinkingEffort,
    mode: guidance.mode,
    profile: guidance.profile,
    setMode: guidance.setMode,
    refreshProvider,
    setDraft,
    submitted,
    markAccepted,
    setSubmissionPending,
    clearError: connection.clearError,
    setRequestError: connection.setRequestError,
  };
  const actions = useAgentRequestActions({
    ...requestShared,
    skipProfileOnce,
    resetSkipProfileOnce,
    stagedCapture: snapshot.capture.staged ?? null,
  });
  const turnControls = useAgentTurnControls({ ...requestShared, snapshot });
  const restorePreferredSelection = useCallback(() => {
    const restored = preferredSelectionFor(runtimePrefs.prefs, providerRef.current);
    setModelValue(restored.model);
    setThinkingEffortValue(restored.effort);
  }, [providerRef, runtimePrefs.prefs, setModelValue, setThinkingEffortValue]);
  const newSession = useNewAgentChat({
    busy: operationBusy,
    isRuntimePending: runtime.isPending,
    clearError: connection.clearError,
    restorePreferredSelection,
    setModelValue,
    setThinkingEffortValue,
    setRequestError: connection.setRequestError,
    submitted,
  });

  return {
    snapshot,
    installed,
    readiness,
    refreshing,
    pinnedModels,
    togglePinnedModel,
    providers,
    capture,
    ...captureOps,
    skipProfileOnce,
    toggleSkipProfileOnce,
    history,
    draft,
    setDraft: editDraft,
    provider,
    model,
    thinkingEffort,
    setProvider: runtime.selectProvider,
    setModel: runtime.selectModel,
    setThinkingEffort: runtime.selectThinkingEffort,
    ...guidance,
    locked,
    error: connection.error ?? snapshot.error,
    busy: operationBusy,
    captureBusy,
    ...actions,
    ...turnControls,
    newSession,
    refreshProvider,
    refreshPath,
    retryConnection: connection.retryConnection,
    clearError: connection.clearError,
    errorKind: connection.errorKind,
  };
}
