import { useRef, useState, type RefObject } from "react";
import { resolveRateLimits } from "../model/rate-limits";
import type { AgentPanelModel } from "../model/view-model";
import { AgentHeader, type AgentHeaderView } from "./AgentHeader";
import { PanelBody } from "./PanelBody";
import { AgentPopoverFitProvider, usePanelMeasuredHeight } from "./popover-fit";
import { useAgentPanelHistory } from "./useAgentPanelHistory";

type Props = {
  agent: AgentPanelModel;
  settingsButtonRef: RefObject<HTMLButtonElement | null>;
  onSettings: () => void;
  onConfigureCapture: () => void;
  eventMotion?: string;
  onMeasured: (height: number) => void;
  reducedMotion: boolean;
  compactCircle?: boolean;
  compactStyleLocked?: boolean;
  onToggleCompactStyle?: () => void;
  showTempPin?: boolean;
  tempPinned?: boolean;
  onToggleTempPin?: () => void;
};

export function AgentPanel(props: Props) {
  const { agent, settingsButtonRef, onSettings, eventMotion, onMeasured } = props;
  const { snapshot, provider, busy, captureBusy, newSession } = agent;
  const [historyOpen, setHistoryOpen] = useState(false);
  const nav = useAgentPanelHistory(agent, historyOpen, setHistoryOpen);
  const view: AgentHeaderView = historyOpen ? "history" : "chat";
  const panelRef = useRef<HTMLElement>(null);
  const { onContentMeasured, onOverlayHeightChange } = usePanelMeasuredHeight(
    historyOpen,
    onMeasured,
  );
  return (
    <AgentPopoverFitProvider panelRef={panelRef} onOverlayHeightChange={onOverlayHeightChange}>
      <section
        ref={panelRef}
        className={`flex h-full min-h-0 flex-col ${eventMotion === "otto-failed" ? "motion-safe:animate-otto-shake" : ""}`}
        data-surface="agent"
        data-status={snapshot.status}
        data-capture-phase={snapshot.capture.phase}
      >
        <AgentHeader
          view={view}
          provider={snapshot.threadId ? snapshot.provider : provider}
          model={agent.model}
          thinkingEffort={agent.thinkingEffort}
          hasThread={snapshot.threadId !== null || snapshot.messages.length > 0}
          resetBusy={busy || captureBusy}
          onBack={() => setHistoryOpen(false)}
          onSettings={onSettings}
          onHistory={() => setHistoryOpen(true)}
          onNewSession={() => void newSession()}
          gearRef={settingsButtonRef}
          compactCircle={props.compactCircle}
          compactStyleLocked={props.compactStyleLocked}
          onToggleCompactStyle={props.onToggleCompactStyle}
          showTempPin={props.showTempPin}
          tempPinned={props.tempPinned}
          onToggleTempPin={props.onToggleTempPin}
          runtimeSwitcher={{
            providers: agent.providers,
            readiness: agent.readiness,
            pinnedModels: agent.pinnedModels,
            rateLimits: resolveRateLimits(provider, agent.readiness, snapshot),
            locked: agent.locked,
            onSelectProvider: agent.setProvider,
            onSelectModel: agent.setModel,
            onTogglePinModel: agent.togglePinnedModel,
            onSelectThinkingEffort: agent.setThinkingEffort,
            onOpenSettings: onSettings,
          }}
        />
        <PanelBody
          agent={agent}
          view={view}
          nav={nav}
          reducedMotion={props.reducedMotion}
          onConfigureCapture={props.onConfigureCapture}
          onMeasured={onMeasured}
          onContentMeasured={onContentMeasured}
        />
      </section>
    </AgentPopoverFitProvider>
  );
}
