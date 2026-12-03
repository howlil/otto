import { useCallback, useState } from "react";
import type {
  AgentConversationDetail,
  AgentConversationSummary,
  CaptureSource,
  InsertFormat,
} from "../../../platform/tauri";
import type { AgentTranscriptModel } from "../model/view-model";
import { CaptureAlerts } from "./AgentEmptyState";
import { TranscriptBody } from "./TranscriptBody";
import { TranscriptComposer } from "./TranscriptComposer";
import { resolveTranscriptDisplay } from "./transcript-display";
import { TranscriptSearchBar } from "./TranscriptSearchBar";
import { TranscriptSelectionPill } from "./TranscriptSelectionPill";
import { useTranscriptSearch } from "./useTranscriptSearch";
import { useTranscriptViewport } from "./useTranscriptViewport";

type AgentTranscriptProps = {
  agent: AgentTranscriptModel;
  onConfigureCapture: () => void;
  onCapture: () => void;
  onCaptureSource?: (source: Exclude<CaptureSource, "selectedText">) => void;
  onStageImage?: (file: File) => void;
  onInsert?: (value: string, format?: InsertFormat) => Promise<void>;
  recentConversations?: AgentConversationSummary[];
  onOpenConversation?: (id: string) => void;
  onLoadHistoryDetail?: (id: string) => Promise<AgentConversationDetail | null>;
  searchSeed?: string | null;
  onConsumeSearchSeed?: () => void;
  captureActionError: string | null;
  captureSource: CaptureSource;
  reducedMotion?: boolean;
  onMeasured: (height: number) => void;
};

export function AgentTranscript(props: AgentTranscriptProps) {
  const { agent, onInsert, captureActionError, captureSource, reducedMotion, onMeasured } = props;
  const [editLastNonce, setEditLastNonce] = useState(0);
  const { feed, composer, onFeedScroll } = useTranscriptViewport({
    onMeasured,
    captureActionError,
    seq: agent.snapshot.seq,
  });
  const search = useTranscriptSearch({
    messages: agent.snapshot.messages,
    feedRef: feed,
    seedQuery: props.searchSeed,
    onConsumeSeed: props.onConsumeSearchSeed,
  });
  const view = resolveTranscriptDisplay(agent);
  const onEditLastPrompt = useCallback(() => setEditLastNonce((n) => n + 1), []);
  const { stageQuote } = agent;
  const onQuoteSelection = useCallback(
    (text: string) => {
      void stageQuote?.(text);
    },
    [stageQuote],
  );

  return (
    <>
      <div className="relative flex min-h-0 flex-1 flex-col">
        <TranscriptSearchBar
          open={search.open}
          query={search.query}
          matchCount={search.matchCount}
          activeMatchIndex={search.activeMatchIndex}
          onQueryChange={search.onQueryChange}
          onPrev={search.onPrev}
          onNext={search.onNext}
          onClose={search.onClose}
        />
        <div
          className="otto-scrollbar-hidden min-h-0 min-w-0 flex-1 overflow-x-hidden overflow-y-auto px-[18px] pb-[9px] pt-[7px] [overscroll-behavior:contain]"
          ref={feed}
          role="log"
          onScroll={onFeedScroll}
        >
          <TranscriptBody
            agent={agent}
            view={view}
            highlightedMessageId={search.activeMessageId}
            editLastNonce={editLastNonce}
            recentConversations={props.recentConversations}
            reducedMotion={reducedMotion}
            onOpenConversation={props.onOpenConversation}
            onInsert={onInsert}
          />
        </div>
        {stageQuote && (
          <TranscriptSelectionPill
            containerRef={feed}
            onQuoteSelection={onQuoteSelection}
            onInsertSelection={onInsert ? (text) => onInsert(text, "plain") : undefined}
            disabled={agent.captureBusy}
          />
        )}
      </div>
      <CaptureAlerts
        captureFailure={view.captureFailure}
        captureActionError={captureActionError}
        captureSource={captureSource}
        onCapture={props.onCapture}
        onConfigureCapture={props.onConfigureCapture}
      />
      <TranscriptComposer
        agent={agent}
        view={view}
        composerRef={composer}
        captureSource={captureSource}
        conversations={props.recentConversations}
        onLoadHistoryDetail={props.onLoadHistoryDetail}
        onStageImage={props.onStageImage}
        onCaptureSource={props.onCaptureSource}
        onCapture={props.onCapture}
        onEditLastPrompt={onEditLastPrompt}
      />
    </>
  );
}
