import type { AgentConversationSummary, InsertFormat } from "../../../platform/tauri";
import { chatActivityLabel } from "../model/status";
import type { AgentTranscriptModel } from "../model/view-model";
import { TranscriptIntro } from "./AgentEmptyState";
import { PermissionChoiceCard } from "./PermissionChoiceCard";
import type { resolveTranscriptDisplay } from "./transcript-display";
import { TranscriptMessages } from "./TranscriptMessages";
import { TranscriptOutcome } from "./TranscriptOutcome";

export function TranscriptBody({
  agent,
  view,
  highlightedMessageId,
  editLastNonce,
  recentConversations,
  reducedMotion,
  onOpenConversation,
  onInsert,
}: {
  agent: AgentTranscriptModel;
  view: ReturnType<typeof resolveTranscriptDisplay>;
  highlightedMessageId: string | null;
  editLastNonce: number;
  recentConversations?: AgentConversationSummary[];
  reducedMotion?: boolean;
  onOpenConversation?: (id: string) => void;
  onInsert?: (value: string, format?: InsertFormat) => Promise<void>;
}) {
  const { attachHistoryContext } = agent;
  return (
    <div className="flex min-w-0 flex-col gap-[11px]">
      <TranscriptIntro
        agent={agent}
        showOnboarding={view.showOnboarding}
        showEmptyState={view.showEmptyState}
        recentConversations={recentConversations}
        onOpenConversation={onOpenConversation}
        onAttachHistoryContext={
          attachHistoryContext ? (id) => void attachHistoryContext(id) : undefined
        }
        reducedMotion={reducedMotion}
      />
      <TranscriptMessages
        snapshot={agent.snapshot}
        busy={agent.busy}
        canAct={view.canAct}
        activity={chatActivityLabel(
          agent.snapshot.status,
          agent.snapshot.capture.phase,
          agent.readiness.status,
        )}
        highlightedMessageId={highlightedMessageId}
        triggerEditLastNonce={editLastNonce}
        getInsertTargetTitle={agent.getInsertTargetTitle}
        onInsert={onInsert}
        onContinue={agent.continueStopped ? () => void agent.continueStopped?.() : undefined}
        onRetry={agent.retryLast}
        onEditPrompt={agent.editPrompt}
        onForkEditPrompt={agent.forkEditPrompt}
        onFollowupChip={agent.sendFollowupChip}
      />
      {agent.snapshot.pendingPermission && (
        <PermissionChoiceCard
          permission={agent.snapshot.pendingPermission}
          onRespond={agent.respondPermission}
        />
      )}
      <TranscriptOutcome
        snapshot={agent.snapshot}
        canRetry={view.canAct}
        onRetry={agent.retryLast}
        issue={view.issue}
        issueTitle={view.issueTitle}
        errorKind={view.displayedErrorKind}
        retryConnection={agent.retryConnection}
        refreshProvider={agent.refreshProvider}
        clearError={agent.clearError}
      />
    </div>
  );
}
