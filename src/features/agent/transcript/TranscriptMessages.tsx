import { Fragment, useCallback, useEffect, useRef, useState } from "react";
import type { AgentSnapshot, InsertFormat, LearningMode } from "../../../platform/tauri";
import { captureIsWorking } from "../model/status";
import { formatLatencyMeta } from "../settings/model-picker";
import { ActivityTrail } from "./ActivityTrail";
import { TranscriptMessageRow } from "./TranscriptMessageRow";

type TurnEditorParams = {
  messages: AgentSnapshot["messages"];
  busy: boolean;
  canAct: boolean;
  triggerEditLastNonce?: number;
  onEditPrompt?: (messageId: string, text: string) => Promise<void>;
  onForkEditPrompt?: (messageId: string, text: string) => Promise<boolean>;
};

type TranscriptMessagesProps = {
  snapshot: AgentSnapshot;
  busy: boolean;
  canAct?: boolean;
  activity?: string | null;
  highlightedMessageId?: string | null;
  triggerEditLastNonce?: number;
  insertTargetAppName?: string | null;
  getInsertTargetTitle?: () => Promise<string | null>;
  onInsert?: (value: string, format?: InsertFormat) => Promise<boolean> | Promise<void>;
  onContinue?: () => void;
  onRetry?: () => Promise<void>;
  onEditPrompt?: (messageId: string, text: string) => Promise<void>;
  onForkEditPrompt?: (messageId: string, text: string) => Promise<boolean>;
  onFollowupChip?: (mode: LearningMode, prompt: string) => Promise<void>;
};

function useTranscriptTurnEditor(params: TurnEditorParams) {
  const { messages, busy, canAct, triggerEditLastNonce, onEditPrompt, onForkEditPrompt } = params;
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editDraft, setEditDraft] = useState("");
  const lastHandledNonce = useRef(triggerEditLastNonce ?? 0);

  useEffect(() => {
    if (busy) setEditingId(null);
  }, [busy]);

  useEffect(() => {
    const nonce = triggerEditLastNonce ?? 0;
    if (nonce <= lastHandledNonce.current) return;
    lastHandledNonce.current = nonce;
    if (busy || !canAct || (!onEditPrompt && !onForkEditPrompt)) return;
    const lastUser = [...messages].reverse().find((message) => message.role === "user");
    if (!lastUser) return;
    setEditingId(lastUser.id);
    setEditDraft(lastUser.text);
  }, [busy, canAct, messages, onEditPrompt, onForkEditPrompt, triggerEditLastNonce]);

  const handleStartEdit = useCallback((messageId: string, messageText: string) => {
    setEditingId(messageId);
    setEditDraft(messageText);
  }, []);
  const handleCancelEdit = useCallback(() => setEditingId(null), []);
  const handleSubmitEdit = useCallback(
    (messageId: string) => {
      const nextText = editDraft.trim();
      if (!nextText) return;
      setEditingId(null);
      void onEditPrompt?.(messageId, nextText);
    },
    [editDraft, onEditPrompt],
  );
  const handleForkEdit = useCallback(
    (messageId: string) => {
      const nextText = editDraft.trim();
      if (!nextText) return;
      setEditingId(null);
      if (onForkEditPrompt) {
        void onForkEditPrompt(messageId, nextText);
      } else {
        void onEditPrompt?.(messageId, nextText);
      }
    },
    [editDraft, onEditPrompt, onForkEditPrompt],
  );

  return {
    editingId,
    editDraft,
    setEditDraft,
    handleStartEdit,
    handleCancelEdit,
    handleSubmitEdit,
    handleForkEdit,
  };
}

export function TranscriptMessages(props: TranscriptMessagesProps) {
  const {
    snapshot,
    busy,
    canAct = !busy,
    activity = null,
    highlightedMessageId = null,
    triggerEditLastNonce,
    insertTargetAppName,
    getInsertTargetTitle,
    onInsert,
    onContinue,
    onRetry,
    onEditPrompt,
    onForkEditPrompt,
    onFollowupChip,
  } = props;
  const editor = useTranscriptTurnEditor({
    messages: snapshot.messages,
    busy,
    canAct,
    triggerEditLastNonce,
    onEditPrompt,
    onForkEditPrompt,
  });

  const userIndices: number[] = [];
  snapshot.messages.forEach((message, idx) => {
    if (message.role === "user") userIndices.push(idx);
  });
  const lastUserIndex = userIndices[userIndices.length - 1] ?? -1;

  const preTurnCapture =
    captureIsWorking(snapshot.capture.phase) && snapshot.capture.phase !== "analyzing";
  const targetAssistantId =
    snapshot.status !== "idle" && !preTurnCapture ? `${snapshot.runId}:assistant` : null;
  const attachAbove =
    targetAssistantId !== null &&
    snapshot.messages.some((message) => message.id === targetAssistantId);
  const latestLatency =
    snapshot.status === "completed" ? formatLatencyMeta(snapshot.turnTiming, snapshot.runId) : null;

  return (
    <>
      {snapshot.messages.map((message, index) => {
        const isLast = index === snapshot.messages.length - 1;
        const isLatestUser = message.role === "user" && index === lastUserIndex;
        const laterTurnCount =
          message.role === "user" ? userIndices.filter((userIdx) => userIdx > index).length : 0;
        const stoppedPartial = isLast && snapshot.status === "stopped";
        const showFollowupChips = isLast && canAct && !busy && snapshot.status === "completed";
        const editing = editor.editingId === message.id;
        return (
          <Fragment key={message.id}>
            {attachAbove && message.id === targetAssistantId && (
              <ActivityTrail snapshot={snapshot} current={activity} />
            )}
            <TranscriptMessageRow
              id={message.id}
              role={message.role}
              text={message.text}
              attachments={snapshot.turnAttachments?.[message.id]}
              busy={busy}
              canAct={canAct}
              isLast={isLast}
              isLatestUser={isLatestUser}
              laterTurnCount={laterTurnCount}
              searchHighlighted={highlightedMessageId === message.id}
              stoppedPartial={stoppedPartial}
              showFollowupChips={showFollowupChips}
              latency={isLast ? latestLatency : null}
              editing={editing}
              editDraft={editing ? editor.editDraft : ""}
              hasEditPrompt={Boolean(onEditPrompt || onForkEditPrompt)}
              hasInPlaceEdit={Boolean(onEditPrompt)}
              onStartEdit={editor.handleStartEdit}
              onChangeDraft={editor.setEditDraft}
              onCancelEdit={editor.handleCancelEdit}
              onSubmitEdit={editor.handleSubmitEdit}
              onForkEdit={editor.handleForkEdit}
              insertTargetAppName={insertTargetAppName}
              getInsertTargetTitle={getInsertTargetTitle}
              onInsert={onInsert}
              onContinue={onContinue}
              onRetry={onRetry}
              onFollowupChip={onFollowupChip}
            />
          </Fragment>
        );
      })}
      {!attachAbove && <ActivityTrail snapshot={snapshot} current={activity} />}
    </>
  );
}
