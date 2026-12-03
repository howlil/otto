import { useEffect, useRef, type KeyboardEvent } from "react";
import type { AgentMessageAttachment } from "../../../platform/tauri";
import { Button, Icon, Text, TextArea, VisuallyHidden } from "../../../shared/ui";

export function attachmentIcon(kind: string) {
  if (kind === "image") return "camera" as const;
  if (kind === "history") return "history" as const;
  return "textSelect" as const;
}

function EditorContextPills({ attachments }: { attachments: AgentMessageAttachment[] }) {
  return (
    <div className="flex flex-wrap items-center gap-1">
      <Text as="span" variant="caption" className="text-otto-text-tertiary">
        Keeps session context:
      </Text>
      {attachments.map((item) => (
        <span
          key={`${item.kind}-${item.label}-${item.preview}`}
          title={item.preview}
          className="inline-flex max-w-full items-center gap-1 rounded-otto-chip border border-otto-line-soft bg-otto-surface/65 px-1.5 py-0.5 text-otto-xs text-otto-text-secondary"
        >
          <Icon name={attachmentIcon(item.kind)} size={11} className="shrink-0" />
          <span className="truncate">{item.label}</span>
        </span>
      ))}
    </div>
  );
}

export function UserMessageEditor({
  messageId,
  draft,
  attachments,
  isLatestUser,
  laterTurnCount,
  hasInPlaceEdit,
  onChangeDraft,
  onCancelEdit,
  onSubmitEdit,
  onForkEdit,
}: {
  messageId: string;
  draft: string;
  attachments?: AgentMessageAttachment[];
  isLatestUser: boolean;
  laterTurnCount: number;
  hasInPlaceEdit: boolean;
  onChangeDraft: (value: string) => void;
  onCancelEdit: () => void;
  onSubmitEdit: () => void;
  onForkEdit: () => void;
}) {
  const inputRef = useRef<HTMLTextAreaElement>(null);

  useEffect(() => {
    const field = inputRef.current;
    if (!field) return;
    field.focus({ preventScroll: true });
    const end = field.value.length;
    field.setSelectionRange(end, end);
  }, []);

  const fieldId = `otto-edit-${messageId}`;
  const canSubmit = draft.trim().length > 0;
  const onKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      onCancelEdit();
      return;
    }
    if (event.key === "Enter" && !event.shiftKey && !event.nativeEvent.isComposing) {
      event.preventDefault();
      if (!canSubmit) return;
      if (isLatestUser) {
        onSubmitEdit();
      } else {
        onForkEdit();
      }
    }
  };

  const earlierNote =
    laterTurnCount > 0
      ? `Original thread stays saved in History · ${laterTurnCount} later ${laterTurnCount === 1 ? "turn" : "turns"}`
      : "Original thread stays saved in History";

  return (
    <div className="ml-auto flex max-w-[92%] flex-col gap-1.5 rounded-[12px] border border-otto-line-focused bg-otto-control px-2.5 py-2">
      {attachments && attachments.length > 0 && <EditorContextPills attachments={attachments} />}
      <VisuallyHidden htmlFor={fieldId}>Edit prompt</VisuallyHidden>
      <TextArea
        ref={inputRef}
        id={fieldId}
        rows={2}
        value={draft}
        onChange={(event) => onChangeDraft(event.target.value)}
        onKeyDown={onKeyDown}
        className="otto-scrollbar-hidden max-h-[120px] min-h-[38px] w-full resize-none border-0 bg-transparent p-0 text-otto-md leading-[1.45] text-otto-text outline-none shadow-none"
      />
      <div className="flex flex-wrap items-center justify-between gap-2">
        <Text as="span" variant="caption" className="text-otto-text-tertiary">
          {isLatestUser ? "Enter to re-run · Esc to cancel" : earlierNote}
        </Text>
        <div className="ml-auto flex items-center gap-1">
          <Button variant="quiet" size="xs" onClick={onCancelEdit}>
            Cancel
          </Button>
          {isLatestUser ? (
            <Button variant="primary" size="xs" disabled={!canSubmit} onClick={onSubmitEdit}>
              Save &amp; re-run
            </Button>
          ) : (
            <>
              {hasInPlaceEdit && (
                <Button
                  variant="quiet"
                  size="xs"
                  disabled={!canSubmit}
                  title="Replace in this thread and remove later turns"
                  onClick={onSubmitEdit}
                >
                  Replace here
                </Button>
              )}
              <Button
                variant="primary"
                size="xs"
                icon="gitBranch"
                iconSize={12}
                disabled={!canSubmit}
                title="Start a new branch here while keeping the original in History"
                onClick={onForkEdit}
              >
                Fork &amp; re-run
              </Button>
            </>
          )}
        </div>
      </div>
    </div>
  );
}
