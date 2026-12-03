import { useState } from "react";
import type { AgentConversationDetail, StagedCapture } from "../../../platform/tauri";
import { quickActionsForCapture, type CaptureQuickAction } from "../capture/quick-actions";
import { ComposerContextItem } from "./ComposerContextItem";
import { ImagePreviewLightbox } from "./ImagePreviewLightbox";

export function StagedCaptureBar({
  staged,
  items,
  disabled,
  onClear,
  onRemoveItem,
  onEditText,
  onLoadImagePreview,
  onLoadHistoryDetail,
  onSaveHistorySelection,
  onQuickAction,
}: {
  staged: StagedCapture;
  items?: StagedCapture[];
  disabled: boolean;
  onClear: () => void;
  onRemoveItem?: (id: number) => void;
  onEditText?: (id: number, text: string) => void;
  onLoadImagePreview?: (id: number) => Promise<string>;
  onLoadHistoryDetail?: (id: string) => Promise<AgentConversationDetail | null>;
  onSaveHistorySelection?: (conversationId: string, messageIds: string[]) => Promise<void>;
  onQuickAction: (action: CaptureQuickAction) => void;
}) {
  const list = items && items.length > 0 ? items : [staged];
  const [expandedId, setExpandedId] = useState<number | null>(null);
  const lightboxItem = list.find((entry) => entry.id === expandedId && entry.kind === "image");
  const primary = list.find((entry) => entry.kind === "image") ?? list[list.length - 1];
  const actions = quickActionsForCapture(primary.kind);

  return (
    <>
      {lightboxItem && (
        <ImagePreviewLightbox
          item={lightboxItem}
          loadFullImage={onLoadImagePreview}
          onClose={() => setExpandedId(null)}
        />
      )}
      <div
        data-staged-capture={primary.kind}
        className="mb-2 flex flex-col gap-1.5 rounded-otto-panel border border-otto-line-soft bg-otto-control/75 px-2.5 py-2"
      >
        <div className="flex flex-col gap-1.5">
          {list.map((item) => (
            <ComposerContextItem
              key={item.id}
              item={item}
              disabled={disabled}
              expanded={expandedId === item.id}
              onToggleExpand={() =>
                setExpandedId((current) => (current === item.id ? null : item.id))
              }
              onRemove={() => {
                if (expandedId === item.id) setExpandedId(null);
                if (onRemoveItem) onRemoveItem(item.id);
                else onClear();
              }}
              onEditText={onEditText}
              onLoadHistoryDetail={onLoadHistoryDetail}
              onSaveHistorySelection={onSaveHistorySelection}
            />
          ))}
        </div>
        <div data-quick-actions={primary.kind} className="flex flex-wrap gap-1">
          {actions.map((action) => (
            <button
              key={action.id}
              type="button"
              disabled={disabled}
              onClick={() => onQuickAction(action)}
              className="rounded-full border border-otto-line bg-otto-surface/80 px-2.5 py-0.5 text-otto-xs text-otto-text-secondary transition-colors duration-150 hover:border-otto-line-hover hover:bg-otto-control-hover hover:text-otto-text-bright focus-visible:outline-1 focus-visible:outline-otto-line-focused disabled:opacity-50"
            >
              {action.label}
            </button>
          ))}
        </div>
      </div>
    </>
  );
}
