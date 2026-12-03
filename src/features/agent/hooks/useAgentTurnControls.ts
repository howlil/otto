import { useCallback, type Dispatch, type RefObject, type SetStateAction } from "react";
import { askAgent } from "../../../platform/tauri/agent";
import {
  continueStoppedTurn,
  editAndRerunAgentTurn,
  forkEditAgentTurn,
  respondAgentPermission,
  retryAgentLastTurn,
} from "../../../platform/tauri/agent-controls";
import type {
  AcceptedAgentRun,
  AgentProvider,
  AgentSnapshot,
  ProviderReadiness,
} from "../../../platform/tauri/agent-types";
import type { AssistantProfile, LearningMode } from "../../../platform/tauri/agent-guidance";
import type { SubmittedDraft } from "../model/draft-state";
import { useAgentFollowupQueue } from "./useAgentFollowupQueue";

type DraftSetter = Dispatch<SetStateAction<string>>;
type SubmittedState = { current: SubmittedDraft | null };

export type TurnControlsParams = {
  snapshot: AgentSnapshot;
  busy: boolean;
  isRuntimePending: () => boolean;
  draft: string;
  draftEpoch: RefObject<number>;
  provider: AgentProvider;
  readiness: ProviderReadiness;
  model: string | null;
  thinkingEffort: string | null;
  mode: LearningMode;
  profile: AssistantProfile;
  setMode: (mode: LearningMode) => void;
  refreshProvider: () => Promise<void>;
  setDraft: DraftSetter;
  submitted: SubmittedState;
  markAccepted: (request: SubmittedDraft, runId: number) => boolean;
  setSubmissionPending: (pending: boolean) => void;
  clearError: () => void;
  setRequestError: (reason: unknown) => void;
};

function useTrackedTurn(params: TurnControlsParams) {
  const {
    busy,
    isRuntimePending,
    readiness,
    draftEpoch,
    submitted,
    markAccepted,
    setSubmissionPending,
    clearError,
    setRequestError,
    refreshProvider,
  } = params;
  return useCallback(
    async (requestText: string, invokeTurn: () => Promise<AcceptedAgentRun>): Promise<boolean> => {
      if (busy || isRuntimePending() || submitted.current || readiness.status !== "ready") {
        return false;
      }
      clearError();
      const request: SubmittedDraft = {
        text: requestText,
        epoch: draftEpoch.current,
        acceptedRunId: null,
      };
      submitted.current = request;
      setSubmissionPending(true);
      try {
        const accepted = await invokeTurn();
        return markAccepted(request, accepted.runId);
      } catch (reason) {
        if (submitted.current !== request) return false;
        submitted.current = null;
        setSubmissionPending(false);
        setRequestError(reason);
        void refreshProvider();
        return false;
      }
    },
    [
      busy,
      clearError,
      draftEpoch,
      isRuntimePending,
      markAccepted,
      readiness.status,
      refreshProvider,
      setRequestError,
      setSubmissionPending,
      submitted,
    ],
  );
}

export function useAgentTurnControls(params: TurnControlsParams) {
  const { snapshot, provider, model, thinkingEffort, mode, profile, clearError, setRequestError } =
    params;
  const runTrackedTurn = useTrackedTurn(params);
  const queue = useAgentFollowupQueue(params);

  const turnOptions = useCallback(
    (modeOverride?: LearningMode) => ({
      model,
      thinkingEffort,
      mode: modeOverride ?? mode,
      profile,
    }),
    [mode, model, profile, thinkingEffort],
  );

  const retryLast = useCallback(async () => {
    const lastUser = [...snapshot.messages].reverse().find((message) => message.role === "user");
    if (!lastUser) return;
    await runTrackedTurn(lastUser.text, () => retryAgentLastTurn(provider, turnOptions()));
  }, [provider, runTrackedTurn, snapshot.messages, turnOptions]);

  const editPrompt = useCallback(
    async (messageId: string, nextText: string) => {
      const trimmed = nextText.trim();
      if (!trimmed) return;
      await runTrackedTurn(trimmed, () =>
        editAndRerunAgentTurn(messageId, trimmed, provider, turnOptions()),
      );
    },
    [provider, runTrackedTurn, turnOptions],
  );

  const forkEditPrompt = useCallback(
    async (messageId: string, nextText: string, modeOverride?: LearningMode): Promise<boolean> => {
      const trimmed = nextText.trim();
      if (!trimmed) return false;
      return runTrackedTurn(trimmed, () =>
        forkEditAgentTurn(messageId, trimmed, provider, turnOptions(modeOverride)),
      );
    },
    [provider, runTrackedTurn, turnOptions],
  );

  const continueStopped = useCallback(
    async (modeOverride?: LearningMode): Promise<boolean> =>
      runTrackedTurn("Continue", () => continueStoppedTurn(provider, turnOptions(modeOverride))),
    [provider, runTrackedTurn, turnOptions],
  );

  const sendFollowupChip = useCallback(
    async (chipMode: LearningMode, chipPrompt: string) => {
      await runTrackedTurn(chipPrompt, () => askAgent(chipPrompt, provider, turnOptions(chipMode)));
    },
    [provider, runTrackedTurn, turnOptions],
  );

  const respondPermission = useCallback(
    async (requestId: string, allow: boolean) => {
      clearError();
      try {
        await respondAgentPermission(requestId, allow);
      } catch (reason) {
        setRequestError(reason);
      }
    },
    [clearError, setRequestError],
  );

  return {
    retryLast,
    editPrompt,
    forkEditPrompt,
    continueStopped,
    sendFollowupChip,
    respondPermission,
    ...queue,
  };
}
