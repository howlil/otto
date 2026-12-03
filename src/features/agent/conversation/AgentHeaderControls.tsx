import type { RefObject } from "react";
import { IconButton, OttoLogo, Text } from "../../../shared/ui";
import type { AgentProvider } from "../../../platform/tauri";
import { providerLabel } from "../history/history-model";
import type { AgentHeaderView } from "./AgentHeader";

const titles: Record<AgentHeaderView, string> = {
  chat: "",
  history: "History",
};

function runtimeLabel(model: string | null, thinkingEffort: string | null): string {
  if (!model) return "Model not selected";
  return thinkingEffort ? `${model} · ${thinkingEffort}` : model;
}

export function BackControl({
  view,
  buttonRef,
  onBack,
}: {
  view: AgentHeaderView;
  buttonRef: RefObject<HTMLButtonElement | null>;
  onBack: () => void;
}) {
  if (view === "chat") return <OttoLogo />;
  return (
    <IconButton
      icon="back"
      label="Back to conversation"
      variant="outlined"
      size={18}
      ref={buttonRef}
      onClick={onBack}
    />
  );
}

export function Identity({
  view,
  provider,
  model,
  thinkingEffort,
}: {
  view: AgentHeaderView;
  provider: AgentProvider;
  model: string | null;
  thinkingEffort: string | null;
}) {
  return (
    <div className="min-w-0 flex-1">
      <Text
        as="strong"
        variant={view === "chat" ? "title" : "display"}
        className="block overflow-hidden text-ellipsis whitespace-nowrap"
      >
        {view === "chat" ? providerLabel(provider) : titles[view]}
      </Text>
      {view === "chat" && (
        <Text
          as="small"
          variant="meta"
          className="mt-1 block overflow-hidden text-ellipsis whitespace-nowrap text-otto-text-tertiary"
        >
          {runtimeLabel(model, thinkingEffort)}
        </Text>
      )}
    </div>
  );
}

type ChatControlsProps = {
  hasThread: boolean;
  resetBusy: boolean;
  gearRef: RefObject<HTMLButtonElement | null>;
  historyRef: RefObject<HTMLButtonElement | null>;
  onHistory: () => void;
  onNewSession: () => void;
  onSettings: () => void;
  compactCircle?: boolean;
  compactStyleLocked?: boolean;
  onToggleCompactStyle?: () => void;
  showTempPin?: boolean;
  tempPinned?: boolean;
  onToggleTempPin?: () => void;
};

function TempPinButton({ tempPinned, onToggle }: { tempPinned: boolean; onToggle: () => void }) {
  return (
    <IconButton
      icon={tempPinned ? "pinOff" : "pin"}
      size={14}
      label={tempPinned ? "Unpin panel" : "Keep open"}
      title={tempPinned ? "Unpin Otto (collapses when unfocused)" : "Keep Otto open side-by-side"}
      variant="quiet"
      aria-pressed={tempPinned}
      className={
        tempPinned
          ? "shrink-0 bg-otto-selected text-otto-text hover:bg-otto-selected-hover"
          : "shrink-0"
      }
      onClick={onToggle}
    />
  );
}

export function ChatControls({
  hasThread,
  resetBusy,
  gearRef,
  historyRef,
  onHistory,
  onNewSession,
  onSettings,
  compactCircle,
  compactStyleLocked = false,
  onToggleCompactStyle,
  showTempPin = false,
  tempPinned = false,
  onToggleTempPin,
}: ChatControlsProps) {
  const blockedReason = "Finish or stop the current request first";
  const compactToggleLabel = compactCircle
    ? "Switch compact to Capsule"
    : "Switch compact to Circle";
  return (
    <>
      {showTempPin && onToggleTempPin && (
        <TempPinButton tempPinned={tempPinned} onToggle={onToggleTempPin} />
      )}
      {onToggleCompactStyle && (
        <IconButton
          icon={compactCircle ? "capsuleCompact" : "circleCompact"}
          label={compactToggleLabel}
          title={compactStyleLocked ? "Otto OS keeps Otto in Circle mode" : compactToggleLabel}
          variant="quiet"
          className="shrink-0"
          disabled={compactStyleLocked}
          onClick={onToggleCompactStyle}
        />
      )}
      <IconButton
        icon="history"
        label="Conversation history"
        title="Conversation history"
        variant="quiet"
        ref={historyRef}
        className="shrink-0"
        onClick={onHistory}
      />
      {hasThread && (
        <IconButton
          icon="plus"
          label="New chat"
          title={resetBusy ? blockedReason : "New chat"}
          variant="quiet"
          className="shrink-0"
          disabled={resetBusy}
          onClick={onNewSession}
        />
      )}
      <IconButton
        icon="settings"
        label="Settings"
        variant="quiet"
        ref={gearRef}
        className="shrink-0"
        onClick={onSettings}
      />
    </>
  );
}
