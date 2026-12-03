import type { AgentConversationDetail, LearningMode, StagedCapture } from "../../../platform/tauri";
import { Icon, IconButton, Text, VisuallyHidden } from "../../../shared/ui";
import type { CaptureQuickAction } from "../capture/quick-actions";
import { StagedCaptureBar } from "./ComposerCaptureBar";

export function composerPlaceholder(
  stagedCapture: StagedCapture | null,
  busy: boolean,
  queuedFollowup: string | null,
  hasQueueHandler: boolean,
): string {
  if (busy && hasQueueHandler) {
    return queuedFollowup ? "Replace queued follow-up…" : "Queue a follow-up while Otto finishes…";
  }
  return stagedCapture ? "Add a question or press Enter to explain…" : "Ask Otto anything…";
}

export function QueuedFollowupBar({
  text,
  disabled,
  onEdit,
  onClear,
}: {
  text: string;
  disabled: boolean;
  onEdit?: () => void;
  onClear: () => void;
}) {
  return (
    <div className="mb-2 flex items-center justify-between gap-2 rounded-otto-control border border-otto-line-soft bg-otto-field-deep px-2.5 py-1.5">
      {onEdit ? (
        <button
          type="button"
          disabled={disabled}
          title="Click to edit queued follow-up"
          onClick={onEdit}
          className="group flex min-w-0 flex-1 items-center gap-1.5 rounded-otto-chip border-0 bg-transparent p-0 text-left transition-colors duration-150 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-otto-input-selected disabled:opacity-50"
        >
          <VisuallyHidden>Edit </VisuallyHidden>
          <Text
            as="span"
            variant="caption"
            className="shrink-0 rounded-otto-chip border border-otto-line-mid bg-otto-raised-soft px-1.5 py-0.5 text-otto-text-secondary transition-colors duration-150 group-hover:border-otto-line-hover group-hover:text-otto-text"
          >
            Queued
          </Text>
          <Text
            as="span"
            variant="caption"
            className="min-w-0 truncate text-otto-text-bright transition-colors duration-150 group-hover:text-otto-text"
          >
            {text}
          </Text>
          <Icon
            name="rename"
            size={11}
            className="shrink-0 text-otto-text-tertiary opacity-60 transition-opacity duration-150 group-hover:opacity-100"
          />
        </button>
      ) : (
        <div className="flex min-w-0 items-center gap-1.5">
          <Text
            as="span"
            variant="caption"
            className="shrink-0 rounded-otto-chip border border-otto-line-mid bg-otto-raised-soft px-1.5 py-0.5 text-otto-text-secondary"
          >
            Queued
          </Text>
          <Text as="span" variant="caption" className="min-w-0 truncate text-otto-text-bright">
            {text}
          </Text>
        </div>
      )}
      <IconButton
        icon="close"
        size={12}
        label="Remove queued follow-up"
        title="Remove queued follow-up"
        variant="quiet"
        className="h-5 w-5 shrink-0 rounded-full"
        disabled={disabled}
        onClick={onClear}
      />
    </div>
  );
}

export function ComposerAttachments({
  queuedFollowup,
  stagedCapture,
  stagedItems,
  stopping,
  disabled,
  onEditQueuedFollowup,
  onClearQueuedFollowup,
  onClearStagedCapture,
  onRemoveStagedItem,
  onEditStagedText,
  onLoadStagedImage,
  onLoadHistoryDetail,
  onSaveHistorySelection,
  onQuickAction,
}: {
  queuedFollowup: string | null;
  stagedCapture: StagedCapture | null;
  stagedItems?: StagedCapture[];
  stopping: boolean;
  disabled: boolean;
  onEditQueuedFollowup?: () => void;
  onClearQueuedFollowup?: () => Promise<void>;
  onClearStagedCapture?: () => void;
  onRemoveStagedItem?: (id: number) => void;
  onEditStagedText?: (id: number, text: string) => void;
  onLoadStagedImage?: (id: number) => Promise<string>;
  onLoadHistoryDetail?: (id: string) => Promise<AgentConversationDetail | null>;
  onSaveHistorySelection?: (conversationId: string, messageIds: string[]) => Promise<void>;
  onQuickAction?: (mode: LearningMode, prompt: string) => void;
}) {
  const effectiveList =
    stagedItems && stagedItems.length > 0 ? stagedItems : stagedCapture ? [stagedCapture] : [];
  const lead = effectiveList[effectiveList.length - 1] ?? null;
  return (
    <>
      {queuedFollowup && (
        <QueuedFollowupBar
          text={queuedFollowup}
          disabled={stopping}
          onEdit={onEditQueuedFollowup}
          onClear={() => void onClearQueuedFollowup?.()}
        />
      )}
      {lead && (
        <StagedCaptureBar
          staged={lead}
          items={effectiveList}
          disabled={disabled}
          onClear={() => onClearStagedCapture?.()}
          onRemoveItem={onRemoveStagedItem}
          onEditText={onEditStagedText}
          onLoadImagePreview={onLoadStagedImage}
          onLoadHistoryDetail={onLoadHistoryDetail}
          onSaveHistorySelection={onSaveHistorySelection}
          onQuickAction={(action: CaptureQuickAction) =>
            onQuickAction?.(action.mode, action.prompt)
          }
        />
      )}
    </>
  );
}
