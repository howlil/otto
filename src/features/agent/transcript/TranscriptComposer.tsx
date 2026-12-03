import { useCallback } from "react";
import type {
  AgentConversationDetail,
  AgentConversationSummary,
  CaptureSource,
} from "../../../platform/tauri";
import { AgentComposer } from "../conversation/AgentComposer";
import { ContextInspectorPill } from "../conversation/ContextInspectorPill";
import type { AgentTranscriptModel } from "../model/view-model";
import type { Ref } from "react";
import type { resolveTranscriptDisplay } from "./transcript-display";

function renderContextPill(agent: AgentTranscriptModel, stagedCount: number) {
  if (!agent.toggleSkipProfileOnce) return undefined;
  const activeModel = agent.snapshot.model ?? agent.readiness.model;
  const fallbackContextWindow = agent.readiness.models.find(
    (item) => item.id === activeModel,
  )?.contextWindow;
  return (
    <ContextInspectorPill
      continuity={agent.snapshot.continuity}
      messageCount={agent.snapshot.messages.length}
      usage={agent.snapshot.usage}
      fallbackContextWindow={fallbackContextWindow}
      mode={agent.mode ?? "direct"}
      profile={agent.profile}
      stagedCount={stagedCount}
      skipProfile={Boolean(agent.skipProfileOnce)}
      disabled={agent.busy || agent.captureBusy}
      onToggleSkipProfile={agent.toggleSkipProfileOnce}
      onClearStaged={agent.clearStaged ? () => void agent.clearStaged?.() : undefined}
    />
  );
}

export function TranscriptComposer({
  agent,
  view,
  composerRef,
  captureSource,
  conversations,
  onLoadHistoryDetail,
  onStageImage,
  onCaptureSource,
  onCapture,
  onEditLastPrompt,
}: {
  agent: AgentTranscriptModel;
  view: ReturnType<typeof resolveTranscriptDisplay>;
  composerRef: Ref<HTMLDivElement>;
  captureSource: CaptureSource;
  conversations?: AgentConversationSummary[];
  onLoadHistoryDetail?: (id: string) => Promise<AgentConversationDetail | null>;
  onStageImage?: (file: File) => void;
  onCaptureSource?: (source: Exclude<CaptureSource, "selectedText">) => void;
  onCapture: () => void;
  onEditLastPrompt?: () => void;
}) {
  const { attachHistoryContext } = agent;
  const onSaveHistorySelection = useCallback(
    async (conversationId: string, messageIds: string[]) => {
      await attachHistoryContext?.(conversationId, messageIds);
    },
    [attachHistoryContext],
  );
  return (
    <AgentComposer
      composerRef={composerRef}
      imageTransport={agent.readiness.imageTransport}
      captureSource={captureSource}
      provider={agent.snapshot.provider}
      draft={agent.draft}
      setDraft={agent.setDraft}
      mode={agent.mode ?? "direct"}
      onModeChange={agent.setMode}
      stagedCapture={view.stagedCapture}
      stagedItems={view.stagedItems}
      conversations={conversations}
      onAttachHistoryContext={
        attachHistoryContext ? (id) => void attachHistoryContext(id) : undefined
      }
      onLoadHistoryDetail={onLoadHistoryDetail}
      onSaveHistorySelection={attachHistoryContext ? onSaveHistorySelection : undefined}
      onClearStagedCapture={() => void agent.clearStaged?.()}
      onRemoveStagedItem={agent.removeStaged ? (id) => void agent.removeStaged?.(id) : undefined}
      onEditStagedText={
        agent.editStagedText ? (id, text) => void agent.editStagedText?.(id, text) : undefined
      }
      onLoadStagedImage={agent.loadStagedImage}
      contextControl={renderContextPill(agent, view.stagedItems.length)}
      onQuickAction={(quickMode, quickPrompt) =>
        void agent.runQuickAction?.(quickMode, quickPrompt)
      }
      onStageImage={onStageImage}
      onCaptureSource={onCaptureSource}
      queuedFollowup={view.queuedFollowup}
      canQueue={view.canQueue}
      onQueueFollowup={agent.queueFollowup}
      onEditQueuedFollowup={
        agent.editQueuedFollowup ? () => void agent.editQueuedFollowup?.() : undefined
      }
      onClearQueuedFollowup={agent.clearQueuedFollowup}
      onEditLastPrompt={agent.editPrompt ? onEditLastPrompt : undefined}
      busy={agent.busy}
      captureBusy={agent.captureBusy}
      capturePhase={agent.snapshot.capture.phase}
      canSend={view.canSend}
      stopping={agent.snapshot.status === "stopping"}
      onCapture={onCapture}
      send={agent.send}
      stop={agent.stop}
    />
  );
}
