import { lazy, Suspense } from "react";
import { TransitionContent } from "../../../shared/ui";
import type { AgentPanelModel } from "../model/view-model";
import { AgentTranscript } from "../transcript/AgentTranscript";
import type { AgentHeaderView } from "./AgentHeader";
import { usePanelCaptureHandlers } from "./useAgentPanelHandlers";
import type { useAgentPanelHistory } from "./useAgentPanelHistory";

const LazyHistory = lazy(() =>
  import("../history/History").then((module) => ({ default: module.History })),
);

export function PanelBody({
  agent,
  view,
  nav,
  reducedMotion,
  onConfigureCapture,
  onMeasured,
  onContentMeasured,
}: {
  agent: AgentPanelModel;
  view: AgentHeaderView;
  nav: ReturnType<typeof useAgentPanelHistory>;
  reducedMotion: boolean;
  onConfigureCapture: () => void;
  onMeasured: (height: number) => void;
  onContentMeasured: (height: number) => void;
}) {
  const { snapshot, busy, captureBusy } = agent;
  const captureHandlers = usePanelCaptureHandlers(agent);
  return (
    <TransitionContent
      transitionKey={`agent-${view}`}
      direction={view === "chat" ? "back" : "forward"}
      reducedMotion={reducedMotion}
      className="min-h-0 flex-1"
    >
      {view === "history" ? (
        <Suspense fallback={null}>
          <LazyHistory
            history={agent.history}
            activeConversationId={snapshot.messages.length > 0 ? snapshot.conversationId : null}
            busy={busy || captureBusy}
            onAttachContext={agent.attachHistoryContext ? nav.onAttachFromHistory : undefined}
            onQuoteMessage={agent.stageQuote ? nav.onQuoteFromHistory : undefined}
            onDone={nav.onHistoryDone}
            onMeasured={onMeasured}
          />
        </Suspense>
      ) : (
        <AgentTranscript
          agent={agent}
          captureSource={agent.capture?.source ?? "window"}
          onInsert={agent.insertText}
          recentConversations={agent.history.conversations}
          onOpenConversation={(id) => void agent.history.open(id)}
          onLoadHistoryDetail={agent.history.peek}
          searchSeed={nav.searchSeed}
          onConsumeSearchSeed={nav.onConsumeSearchSeed}
          captureActionError={captureHandlers.captureActionError}
          onMeasured={onContentMeasured}
          onCapture={captureHandlers.onCapture}
          onCaptureSource={captureHandlers.onCaptureSource}
          onStageImage={captureHandlers.onStageImage}
          onConfigureCapture={onConfigureCapture}
          reducedMotion={reducedMotion}
        />
      )}
    </TransitionContent>
  );
}
