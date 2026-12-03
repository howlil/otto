import type { RefObject } from "react";
import type { AgentConversationSummary } from "../../../platform/tauri";
import { TextArea, VisuallyHidden } from "../../../shared/ui";
import type { AgentComposerProps } from "./composer-types";
import { AtHistoryMenu } from "./AtHistoryMenu";
import { ComposerActionRow } from "./ComposerActions";
import { ComposerAttachments, composerPlaceholder } from "./ComposerAttachments";
import { ComposerCameraControl } from "./ComposerCaptureBar";
import { LearningModePicker, SlashModeMenu } from "./LearningModeMenu";
import { useAgentComposerState } from "./useAgentComposerState";

const COMPOSER_SHAPES = {
  expandedForm: "min-h-[68px] flex-col gap-0 rounded-[22px] px-[10px] pb-[10px] pt-[10px]",
  compactForm: "min-h-[44px] flex-row items-center gap-[5px] rounded-full p-[5px]",
  expandedInput: "block max-h-[105px] min-h-[19px] w-full",
  compactInput: "min-h-[19px] min-w-0 max-h-[19px] flex-1",
};

function renderControls(props: AgentComposerProps, disabled: boolean, expanded: boolean) {
  const triggerCapture =
    props.captureSource === "selectedText" && props.onCaptureSource
      ? () => props.onCaptureSource?.("region")
      : props.onCapture;
  const captureControl = props.imageTransport ? (
    <ComposerCameraControl
      capturePhase={props.capturePhase}
      captureSource={props.captureSource}
      busy={props.busy}
      captureBusy={props.captureBusy}
      onCapture={triggerCapture}
      onCaptureSource={props.onCaptureSource}
    />
  ) : null;
  const modeControl = props.onModeChange ? (
    <LearningModePicker
      mode={props.mode ?? "direct"}
      disabled={disabled}
      align={expanded ? "left" : "right"}
      onSelect={props.onModeChange}
    />
  ) : null;
  return { captureControl, modeControl };
}

function ComposerMenus({
  slash,
  atHistory,
  conversations,
  anchorRef,
}: {
  slash: ReturnType<typeof useAgentComposerState>["slash"];
  atHistory: ReturnType<typeof useAgentComposerState>["atHistory"];
  conversations: AgentConversationSummary[];
  anchorRef: RefObject<HTMLElement | null>;
}) {
  return (
    <>
      {slash.slashOpen && (
        <SlashModeMenu
          options={slash.slashOptions}
          highlightedIndex={slash.activeIndex}
          onPick={(option) => slash.pickMode(option.id)}
        />
      )}
      <AtHistoryMenu
        open={atHistory.open}
        query={atHistory.query}
        conversations={conversations}
        activeIndex={atHistory.activeIndex}
        anchorRef={anchorRef}
        onSelect={atHistory.select}
        onHover={atHistory.setActiveIndex}
        onClose={atHistory.close}
      />
    </>
  );
}

export function AgentComposer(props: AgentComposerProps) {
  const {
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
    expanded,
  } = useAgentComposerState(props);
  const { captureControl, modeControl } = renderControls(props, disabled, expanded);

  return (
    <div ref={props.composerRef} className="relative shrink-0 px-3 pb-3 pt-[7px]">
      <ComposerMenus
        slash={slash}
        atHistory={atHistory}
        conversations={props.conversations ?? []}
        anchorRef={anchorRef}
      />
      <form
        ref={anchorRef}
        className={`flex border border-transparent bg-otto-control-deep transition-[border-color,background] duration-150 hover:bg-otto-control-hover focus-within:border-otto-line-hover ${expanded ? COMPOSER_SHAPES.expandedForm : COMPOSER_SHAPES.compactForm}`}
        onSubmit={submit}
        onPaste={imageInput.onPaste}
        onDragOver={imageInput.onDragOver}
        onDrop={imageInput.onDrop}
      >
        <ComposerAttachments
          queuedFollowup={queuedFollowup}
          stagedCapture={stagedCapture}
          stagedItems={stagedItems}
          stopping={props.stopping}
          disabled={disabled}
          onEditQueuedFollowup={props.onEditQueuedFollowup}
          onClearQueuedFollowup={props.onClearQueuedFollowup}
          onClearStagedCapture={props.onClearStagedCapture}
          onRemoveStagedItem={props.onRemoveStagedItem}
          onEditStagedText={props.onEditStagedText}
          onLoadStagedImage={props.onLoadStagedImage}
          onLoadHistoryDetail={props.onLoadHistoryDetail}
          onSaveHistorySelection={props.onSaveHistorySelection}
          onQuickAction={props.onQuickAction}
        />
        <VisuallyHidden htmlFor="otto-prompt">Question for the selected agent</VisuallyHidden>
        {!expanded && captureControl}
        <TextArea
          ref={slash.promptRef}
          id="otto-prompt"
          rows={1}
          placeholder={composerPlaceholder(
            stagedCapture,
            props.busy,
            queuedFollowup,
            Boolean(props.onQueueFollowup),
          )}
          value={props.draft}
          onChange={(event) => {
            props.setDraft(event.target.value);
            slash.resetIndex();
          }}
          className={`otto-scrollbar-hidden resize-none border-0 bg-transparent px-1 text-otto-md leading-[1.5] text-otto-text outline-none shadow-none placeholder:text-otto-text-subtle ${expanded ? COMPOSER_SHAPES.expandedInput : COMPOSER_SHAPES.compactInput}`}
          onKeyDown={onPromptKeyDown}
        />
        <ComposerActionRow
          expanded={expanded}
          captureControl={captureControl}
          contextControl={props.contextControl}
          modeControl={modeControl}
          busy={props.busy}
          stopping={props.stopping}
          canSend={props.canSend}
          canQueue={props.canQueue ?? false}
          onQueueFollowup={props.onQueueFollowup}
          stop={props.stop}
        />
      </form>
    </div>
  );
}
