import { useRef, type FormEvent, type KeyboardEvent } from "react";
import type { AgentComposerProps } from "./composer-types";
import { useAtHistoryController } from "./useAtHistoryController";
import { useComposerImageInput, useSlashModeController } from "./useSlashModeController";

export function useAgentComposerState(props: AgentComposerProps) {
  const anchorRef = useRef<HTMLFormElement>(null);
  const stagedCapture = props.stagedCapture ?? null;
  const stagedItems = props.stagedItems ?? (stagedCapture ? [stagedCapture] : []);
  const queuedFollowup = props.queuedFollowup ?? null;
  const disabled = props.busy || props.captureBusy;
  const slash = useSlashModeController({
    draft: props.draft,
    busy: props.busy,
    canSend: props.canSend,
    canQueue: props.canQueue ?? false,
    setDraft: props.setDraft,
    onModeChange: props.onModeChange,
    onEditLastPrompt: props.onEditLastPrompt,
    send: props.send,
    queueFollowup: props.onQueueFollowup,
  });
  const atHistory = useAtHistoryController({
    draft: props.draft,
    setDraft: props.setDraft,
    conversations: props.conversations ?? [],
    disabled,
    onAttachHistoryContext: props.onAttachHistoryContext,
  });
  const imageInput = useComposerImageInput(props.onStageImage, disabled);
  const submit = (event: FormEvent) => {
    event.preventDefault();
    slash.trySubmit();
  };
  const onPromptKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (atHistory.handleKeyDown(event)) return;
    slash.onPromptKeyDown(event);
  };
  return {
    anchorRef,
    stagedCapture,
    stagedItems,
    queuedFollowup,
    disabled,
    slash,
    atHistory,
    imageInput,
    submit,
    onPromptKeyDown,
    expanded: slash.expanded || stagedItems.length > 0 || Boolean(queuedFollowup),
  };
}
