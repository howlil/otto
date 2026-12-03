import type { AgentConversationDetail, StagedCapture } from "../../../platform/tauri";
import { Icon, IconButton, Text } from "../../../shared/ui";
import { canPickHistoryItem, ContextItemDrawer } from "./ContextItemDrawer";

function kindIcon(kind: StagedCapture["kind"]) {
  if (kind === "image") return "camera" as const;
  if (kind === "quote") return "quote" as const;
  if (kind === "history") return "history" as const;
  return "textSelect" as const;
}

export function ComposerContextItem({
  item,
  disabled,
  expanded,
  onToggleExpand,
  onRemove,
  onEditText,
  onLoadHistoryDetail,
  onSaveHistorySelection,
}: {
  item: StagedCapture;
  disabled: boolean;
  expanded: boolean;
  onToggleExpand: () => void;
  onRemove: () => void;
  onEditText?: (id: number, text: string) => void;
  onLoadHistoryDetail?: (id: string) => Promise<AgentConversationDetail | null>;
  onSaveHistorySelection?: (conversationId: string, messageIds: string[]) => Promise<void>;
}) {
  const canPickHistory = canPickHistoryItem(item, onLoadHistoryDetail, onSaveHistorySelection);
  const canInspect = item.kind === "image" || canPickHistory || Boolean(item.text || item.preview);

  return (
    <div data-staged-item={item.kind} className="min-w-0">
      <div className="flex items-center justify-between gap-2">
        <button
          type="button"
          disabled={!canInspect}
          title={
            item.kind === "image" ? "Click to preview image" : "Click to inspect or edit context"
          }
          onClick={onToggleExpand}
          className="flex min-w-0 flex-1 items-center gap-2 rounded-otto-chip border-0 bg-transparent p-0.5 text-left transition-colors duration-150 hover:bg-otto-control-hover/60 focus-visible:outline-1 focus-visible:outline-otto-line-focused"
        >
          {item.kind === "image" && item.thumbnailDataUrl ? (
            <img
              src={item.thumbnailDataUrl}
              alt={item.label}
              className="h-7 w-7 shrink-0 rounded-otto-chip border border-otto-line-soft bg-otto-ink-deep object-cover"
            />
          ) : (
            <span className="grid h-6 w-6 shrink-0 place-items-center rounded-otto-chip bg-otto-raised-soft text-otto-text-bright">
              <Icon name={kindIcon(item.kind)} size={13} />
            </span>
          )}
          <div className="min-w-0 flex-1">
            <Text as="span" variant="status" className="block truncate text-otto-text-bright">
              {item.label}
            </Text>
            <Text as="span" variant="caption" className="block truncate text-otto-text-tertiary">
              {item.preview}
            </Text>
          </div>
          <Icon
            name={item.kind === "image" ? "eye" : expanded ? "chevronDown" : "chevronRight"}
            size={12}
            className="shrink-0 text-otto-text-tertiary"
          />
        </button>
        <IconButton
          icon="close"
          label="Remove staged capture"
          variant="quiet"
          className="h-6 w-6 shrink-0 rounded-full"
          disabled={disabled}
          onClick={onRemove}
        />
      </div>
      {expanded && (
        <ContextItemDrawer
          item={item}
          disabled={disabled}
          onToggleExpand={onToggleExpand}
          onEditText={onEditText}
          onLoadHistoryDetail={onLoadHistoryDetail}
          onSaveHistorySelection={onSaveHistorySelection}
        />
      )}
    </div>
  );
}
