import { useState, type KeyboardEvent } from "react";
import type { AgentConversationDetail, StagedCapture } from "../../../platform/tauri";
import { Button, Text, TextArea, VisuallyHidden } from "../../../shared/ui";
import { HistoryContextPicker } from "./HistoryContextPicker";

function TextPreviewDrawer({
  item,
  editable,
  disabled,
  onSave,
  onClose,
}: {
  item: StagedCapture;
  editable: boolean;
  disabled: boolean;
  onSave?: (text: string) => void;
  onClose: () => void;
}) {
  const [value, setValue] = useState(item.text ?? item.preview);
  const canSave = editable && value.trim().length > 0 && value !== (item.text ?? item.preview);
  const fieldId = `otto-staged-text-${item.id}`;
  const onKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.key !== "Escape") return;
    event.preventDefault();
    event.stopPropagation();
    onClose();
  };

  return (
    <div className="mt-1.5 flex flex-col gap-1.5 rounded-otto-control border border-otto-line bg-otto-field-deep p-2">
      <VisuallyHidden htmlFor={fieldId}>{item.label}</VisuallyHidden>
      <TextArea
        id={fieldId}
        rows={3}
        readOnly={!editable}
        value={value}
        onChange={(event) => setValue(event.target.value)}
        onKeyDown={onKeyDown}
        className="otto-scrollbar-hidden max-h-[120px] min-h-[54px] w-full resize-none border-0 bg-transparent p-0 text-otto-xs leading-[1.45] text-otto-text outline-none shadow-none"
      />
      <div className="flex items-center justify-between gap-2">
        <Text as="span" variant="caption" className="text-otto-text-tertiary">
          {editable
            ? "Edit context before sending · Esc to close"
            : "Read-only excerpt · Esc to close"}
        </Text>
        <div className="flex items-center gap-1">
          <Button variant="quiet" size="xs" onClick={onClose}>
            Close
          </Button>
          {editable && onSave && (
            <Button
              variant="primary"
              size="xs"
              disabled={disabled || !canSave}
              onClick={() => {
                onSave(value);
                onClose();
              }}
            >
              Save
            </Button>
          )}
        </div>
      </div>
    </div>
  );
}

export type HistoryHandlers = {
  onLoadHistoryDetail?: (id: string) => Promise<AgentConversationDetail | null>;
  onSaveHistorySelection?: (conversationId: string, messageIds: string[]) => Promise<void>;
};

export function canPickHistoryItem(
  item: StagedCapture,
  load: HistoryHandlers["onLoadHistoryDetail"],
  save: HistoryHandlers["onSaveHistorySelection"],
): boolean {
  return item.kind === "history" && Boolean(item.conversationId && load && save);
}

export function ContextItemDrawer({
  item,
  disabled,
  onToggleExpand,
  onEditText,
  onLoadHistoryDetail,
  onSaveHistorySelection,
}: HistoryHandlers & {
  item: StagedCapture;
  disabled: boolean;
  onToggleExpand: () => void;
  onEditText?: (id: number, text: string) => void;
}) {
  if (item.kind === "image") return null;
  if (
    canPickHistoryItem(item, onLoadHistoryDetail, onSaveHistorySelection) &&
    item.conversationId &&
    onLoadHistoryDetail &&
    onSaveHistorySelection
  ) {
    return (
      <HistoryContextPicker
        conversationId={item.conversationId}
        selectedMessageIds={item.selectedMessageIds ?? []}
        onLoadDetail={onLoadHistoryDetail}
        onSave={onSaveHistorySelection}
        onClose={onToggleExpand}
      />
    );
  }
  const editable = (item.kind === "selectedText" || item.kind === "quote") && Boolean(onEditText);
  return (
    <TextPreviewDrawer
      item={item}
      editable={editable}
      disabled={disabled}
      onSave={onEditText ? (next) => onEditText(item.id, next) : undefined}
      onClose={onToggleExpand}
    />
  );
}
