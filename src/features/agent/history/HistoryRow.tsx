import type { ReactNode, RefObject } from "react";
import { Icon, IconButton, Text } from "../../../shared/ui";
import type { AgentConversationSummary } from "../../../platform/tauri";
import { conversationDetail, conversationPreview } from "./history-model";
import { HistoryRowConfirm, HistoryRowRename } from "./HistoryRowModes";

export { RENAME_FIELD } from "./HistoryRowModes";
export type RowMode = "row" | "rename" | "confirm";

export type HistoryRowProps = {
  conversation: AgentConversationSummary;
  isCurrent?: boolean;
  exported?: boolean;
  peeked?: boolean;
  now: number;
  disabled: boolean;
  deleteDisabled?: boolean;
  mode: RowMode;
  titleDraft: string;
  renameRef: RefObject<HTMLInputElement | null>;
  onDraft: (value: string) => void;
  onOpen: () => void;
  onExport?: () => void;
  onPin?: () => void;
  onPeek?: () => void;
  onAttachContext?: () => void;
  onStartRename: () => void;
  onCommitRename: () => void;
  onCancelRename: () => void;
  onStartDelete: () => void;
  onConfirmDelete: () => void;
  onCancelDelete: () => void;
  peekDrawer?: ReactNode;
};

function HistoryRowActions(props: HistoryRowProps) {
  const { conversation, exported = false, peeked = false } = props;
  const deleteDisabled = props.deleteDisabled ?? props.disabled;
  const pinned = Boolean(conversation.pinned);

  return (
    <div className="flex shrink-0 items-center gap-0.5 pt-0.5 opacity-80 transition-opacity duration-150 group-focus-within:opacity-100 group-hover:opacity-100">
      {props.onPin && (
        <IconButton
          icon={pinned ? "pinOff" : "pin"}
          size={13}
          label={pinned ? `Unpin ${conversation.title}` : `Pin ${conversation.title}`}
          title={pinned ? "Unpin conversation" : "Pin conversation"}
          variant="quiet"
          className={`h-6 w-6 rounded-otto-chip ${pinned ? "text-otto-text-bright" : ""}`}
          onClick={props.onPin}
        />
      )}
      {props.onPeek && (
        <IconButton
          icon="eye"
          size={13}
          label={peeked ? `Close preview of ${conversation.title}` : `Peek ${conversation.title}`}
          title={peeked ? "Close preview" : "Peek messages"}
          variant="quiet"
          className={`h-6 w-6 rounded-otto-chip ${peeked ? "bg-otto-raised-soft text-otto-text" : ""}`}
          onClick={props.onPeek}
        />
      )}
      {props.onAttachContext && (
        <IconButton
          icon="quote"
          size={13}
          label={`Use ${conversation.title} as context`}
          title="Use as context"
          variant="quiet"
          className="h-6 w-6 rounded-otto-chip"
          onClick={props.onAttachContext}
        />
      )}
      {props.onExport && (
        <IconButton
          icon={exported ? "check" : "copy"}
          size={13}
          label={`Copy ${conversation.title} as Markdown`}
          title={exported ? "Copied Markdown" : "Copy Markdown"}
          variant="quiet"
          className="h-6 w-6 rounded-otto-chip"
          onClick={props.onExport}
        />
      )}
      <IconButton
        icon="rename"
        size={13}
        label={`Rename ${conversation.title}`}
        title="Rename conversation"
        variant="quiet"
        className="h-6 w-6 rounded-otto-chip"
        disabled={props.disabled}
        onClick={props.onStartRename}
      />
      <IconButton
        icon="delete"
        size={13}
        label={`Delete ${conversation.title}`}
        title="Delete conversation"
        variant="quiet"
        className="h-6 w-6 rounded-otto-chip"
        disabled={deleteDisabled}
        onClick={props.onStartDelete}
      />
    </div>
  );
}

export function HistoryRow(props: HistoryRowProps) {
  const { conversation, isCurrent = false, mode } = props;
  if (mode === "rename") return <HistoryRowRename {...props} />;
  if (mode === "confirm") {
    return <HistoryRowConfirm {...props} disabled={props.deleteDisabled ?? props.disabled} />;
  }
  const preview = conversationPreview(conversation);

  return (
    <li
      className={`group flex flex-col rounded-otto-panel border px-2.5 py-2 transition-colors duration-150 focus-within:border-otto-line-focused ${
        isCurrent
          ? "border-otto-line-focused bg-otto-selected hover:bg-otto-selected-hover"
          : "border-otto-line-soft bg-otto-control hover:border-otto-line-hover hover:bg-otto-control-hover"
      }`}
    >
      <div className="flex items-start gap-1.5">
        <button
          type="button"
          disabled={props.disabled}
          onClick={props.onOpen}
          className="min-w-0 flex-1 border-0 bg-transparent p-0 text-left outline-none disabled:opacity-50"
        >
          <span className="flex min-w-0 items-center gap-1.5">
            {conversation.pinned && (
              <Icon name="pin" size={11} className="shrink-0 text-otto-text-tertiary" />
            )}
            <Text
              as="span"
              variant="label"
              className="block min-w-0 truncate text-otto-text-bright"
            >
              {conversation.title}
            </Text>
            {isCurrent && (
              <Text
                as="span"
                variant="caption"
                className="shrink-0 rounded-otto-chip border border-otto-line-mid bg-otto-raised-soft px-1.5 py-0.5 text-otto-text-secondary"
              >
                Current
              </Text>
            )}
          </span>
          {preview && (
            <Text
              as="span"
              variant="caption"
              className="mt-0.5 block truncate text-otto-text-secondary"
            >
              {preview}
            </Text>
          )}
          <Text
            as="span"
            variant="caption"
            className={`mt-1 block truncate tabular-nums ${
              conversation.interrupted ? "text-otto-warn" : "text-otto-text-tertiary"
            }`}
          >
            {conversationDetail(conversation, props.now)}
          </Text>
        </button>
        <HistoryRowActions {...props} />
      </div>
      {props.peekDrawer}
    </li>
  );
}
