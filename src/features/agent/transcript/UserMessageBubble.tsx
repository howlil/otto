import type { AgentMessageAttachment } from "../../../platform/tauri";
import { Icon, IconButton, Text } from "../../../shared/ui";
import { attachmentIcon, UserMessageEditor } from "./UserMessageEditor";

export function UserMessageBubble({
  messageId,
  text,
  attachments,
  isLatestUser = true,
  laterTurnCount = 0,
  editable,
  editing,
  draft,
  hasInPlaceEdit = true,
  onStartEdit,
  onChangeDraft,
  onCancelEdit,
  onSubmitEdit,
  onForkEdit,
}: {
  messageId: string;
  text: string;
  attachments?: AgentMessageAttachment[];
  isLatestUser?: boolean;
  laterTurnCount?: number;
  editable: boolean;
  editing: boolean;
  draft: string;
  hasInPlaceEdit?: boolean;
  onStartEdit: () => void;
  onChangeDraft: (value: string) => void;
  onCancelEdit: () => void;
  onSubmitEdit: () => void;
  onForkEdit?: () => void;
}) {
  if (editing) {
    return (
      <UserMessageEditor
        messageId={messageId}
        draft={draft}
        attachments={attachments}
        isLatestUser={isLatestUser}
        laterTurnCount={laterTurnCount}
        hasInPlaceEdit={hasInPlaceEdit}
        onChangeDraft={onChangeDraft}
        onCancelEdit={onCancelEdit}
        onSubmitEdit={onSubmitEdit}
        onForkEdit={onForkEdit ?? onSubmitEdit}
      />
    );
  }

  const editOpacityClass = isLatestUser
    ? "opacity-45 hover:opacity-100 focus-visible:opacity-100 group-focus-within:opacity-100 group-hover:opacity-100"
    : "opacity-0 focus-visible:opacity-100 group-focus-within:opacity-100 group-hover:opacity-100";

  return (
    <div className="group flex items-start justify-end gap-1">
      {editable && (
        <IconButton
          icon="rename"
          size={12}
          label="Edit prompt"
          title={
            isLatestUser ? "Edit last prompt (↑ in empty box)" : "Edit or fork from this prompt"
          }
          variant="quiet"
          className={`mt-1 h-6 w-6 shrink-0 rounded-full transition-opacity duration-150 ${editOpacityClass}`}
          onClick={onStartEdit}
        />
      )}
      <div className="flex max-w-[87%] flex-col gap-1.5 rounded-[12px_12px_4px_12px] bg-otto-raised-soft px-[11px] py-[9px] text-otto-text-soft-white [overflow-wrap:anywhere]">
        {attachments && attachments.length > 0 && (
          <div className="flex flex-wrap gap-1">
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
        )}
        <Text as="span" variant="body-compact" className="whitespace-pre-wrap">
          {text}
        </Text>
      </div>
    </div>
  );
}
