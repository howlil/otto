import { memo } from "react";
import type { AgentMessageAttachment, InsertFormat, LearningMode } from "../../../platform/tauri";
import type { LatencyDisplay } from "../settings/model-picker";
import { DeferredMessageContent } from "./content/DeferredMessageContent";
import { AssistantTurnActions, UserMessageBubble } from "./TurnActions";

export const TranscriptMessageRow = memo(function TranscriptMessageRow({
  id,
  role,
  text,
  attachments,
  busy,
  canAct,
  isLast,
  isLatestUser,
  laterTurnCount,
  searchHighlighted = false,
  stoppedPartial,
  showFollowupChips,
  latency,
  editing,
  editDraft,
  hasEditPrompt,
  hasInPlaceEdit,
  onStartEdit,
  onChangeDraft,
  onCancelEdit,
  onSubmitEdit,
  onForkEdit,
  insertTargetAppName,
  getInsertTargetTitle,
  onInsert,
  onContinue,
  onRetry,
  onFollowupChip,
}: {
  id: string;
  role: "user" | "assistant";
  text: string;
  attachments?: AgentMessageAttachment[];
  busy: boolean;
  canAct: boolean;
  isLast: boolean;
  isLatestUser: boolean;
  laterTurnCount: number;
  searchHighlighted?: boolean;
  stoppedPartial: boolean;
  showFollowupChips: boolean;
  latency: LatencyDisplay | null;
  editing: boolean;
  editDraft: string;
  hasEditPrompt: boolean;
  hasInPlaceEdit: boolean;
  onStartEdit: (messageId: string, messageText: string) => void;
  onChangeDraft: (value: string) => void;
  onCancelEdit: () => void;
  onSubmitEdit: (messageId: string) => void;
  onForkEdit: (messageId: string) => void;
  insertTargetAppName?: string | null;
  getInsertTargetTitle?: () => Promise<string | null>;
  onInsert?: (value: string, format?: InsertFormat) => Promise<boolean> | Promise<void>;
  onContinue?: () => void;
  onRetry?: () => Promise<void>;
  onFollowupChip?: (mode: LearningMode, prompt: string) => Promise<void>;
}) {
  return (
    <div
      data-message-id={id}
      data-search-match={searchHighlighted ? "active" : undefined}
      className={
        searchHighlighted
          ? "-mx-1.5 min-w-0 rounded-otto-panel bg-otto-selected/40 px-1.5 py-1 ring-1 ring-otto-line-focused"
          : "min-w-0"
      }
    >
      {role === "user" ? (
        <UserMessageBubble
          messageId={id}
          text={text}
          attachments={attachments}
          isLatestUser={isLatestUser}
          laterTurnCount={laterTurnCount}
          editable={canAct && !busy && hasEditPrompt}
          editing={editing}
          draft={editDraft}
          hasInPlaceEdit={hasInPlaceEdit}
          onStartEdit={() => onStartEdit(id, text)}
          onChangeDraft={onChangeDraft}
          onCancelEdit={onCancelEdit}
          onSubmitEdit={() => onSubmitEdit(id)}
          onForkEdit={() => onForkEdit(id)}
        />
      ) : (
        <div className="min-w-0 w-full break-words text-otto-text-soft-white">
          <DeferredMessageContent text={text} />
          {!busy && text.trim() && (
            <AssistantTurnActions
              text={text}
              isLatest={isLast}
              stoppedPartial={stoppedPartial}
              canAct={canAct}
              busy={busy}
              showFollowupChips={showFollowupChips}
              latency={latency}
              insertTargetAppName={insertTargetAppName}
              getInsertTargetTitle={getInsertTargetTitle}
              onInsert={onInsert}
              onContinue={onContinue}
              onRetry={onRetry}
              onFollowupChip={onFollowupChip}
            />
          )}
          {busy && isLast && (
            <span className="ml-0.5 inline-block h-3 w-1 bg-otto-control-text motion-safe:animate-otto-caret motion-reduce:animate-none" />
          )}
        </div>
      )}
    </div>
  );
});
