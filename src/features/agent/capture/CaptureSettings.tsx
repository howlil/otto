import { useEffect } from "react";
import {
  Button,
  SettingCard,
  SettingRow,
  SettingsHeader,
  StatusMessage,
  Text,
  Toggle,
} from "../../../shared/ui";
import type { AgentPanelModel, CaptureShortcutModel } from "../model/view-model";
import { CaptureDeliveryPicker } from "./CaptureDeliverySection";
import { CaptureMouseTriggerPicker } from "./CaptureMouseTriggerSection";
import { CaptureShortcutsSection } from "./CaptureShortcutsSection";
import {
  CaptureSourceGrid,
  IMAGE_REASON,
  LastWindow,
  needsWindowTarget,
  sourceChoices,
} from "./CaptureSourceSection";

function AfterCaptureCard({ capture, busy }: { capture: CaptureShortcutModel; busy: boolean }) {
  return (
    <SettingCard
      title="After capture"
      help="Decide whether captures wait in the composer or send immediately."
      icon="send"
    >
      <CaptureDeliveryPicker
        autoSend={Boolean(capture.autoSend)}
        disabled={busy}
        onChange={(next) => void capture.setAutoSend?.(next)}
      />
      <div className="mt-2.5 space-y-1">
        <Toggle
          icon="eye"
          title="Quick answer preview"
          help="Show a click-through answer card near your cursor while collapsed"
          checked={Boolean(capture.quickPreview)}
          disabled={busy}
          onChange={(next) => void capture.setQuickPreview?.(next)}
        />
        <div className="ml-6 border-l border-otto-line-soft pl-3">
          <Toggle
            icon="move"
            title="Follow cursor"
            help="Move the preview card with your pointer; off keeps it still for reading"
            checked={Boolean(capture.quickPreviewFollowCursor)}
            disabled={busy || !capture.quickPreview}
            onChange={(next) => void capture.setQuickPreviewFollowCursor?.(next)}
          />
        </div>
      </div>
    </SettingCard>
  );
}

export function CaptureSettings({
  agent,
  focusShortcut = false,
  onOpenShortcuts,
  onSwitchEngine,
  showShortcuts = true,
}: {
  agent: AgentPanelModel;
  focusShortcut?: boolean;
  onOpenShortcuts?: () => void;
  onSwitchEngine?: () => void;
  showShortcuts?: boolean;
}) {
  const capture = agent.capture;
  const { source, selectSource, sourceReady, sourcePending, savingCapture, available } = capture;
  const busy = !available || savingCapture || sourcePending;

  useEffect(() => {
    if (needsWindowTarget(source) && sourceReady) void capture.refreshTarget();
  }, [source, sourceReady, capture.refreshTarget]);

  return (
    <div className="space-y-3.5">
      <SettingsHeader
        title="Capture"
        description="Choose what Otto captures and how it responds."
      />
      <SettingCard
        title="Capture source"
        help="Used by the Capture shortcut and composer camera menu."
        icon="camera"
      >
        <CaptureSourceGrid
          value={source}
          choices={sourceChoices(agent.readiness.imageTransport)}
          disabled={busy}
          onChange={(next) => void selectSource(next)}
        />
        {!agent.readiness.imageTransport && (
          <StatusMessage
            tone="info"
            className="mt-2.5 text-otto-text-tertiary"
            action={
              onSwitchEngine && agent.readiness.status !== "checking"
                ? { label: "Switch engine", onClick: onSwitchEngine }
                : undefined
            }
          >
            {agent.readiness.status === "checking"
              ? "Checking what this provider accepts…"
              : IMAGE_REASON}
          </StatusMessage>
        )}
        {available && sourcePending && (
          <Text as="p" variant="caption" className="mt-2 text-otto-text-tertiary" role="status">
            Confirming capture source…
          </Text>
        )}
        {available && !sourcePending && !sourceReady && (
          <StatusMessage
            tone="warn"
            className="mt-2"
            action={{ label: "Retry", onClick: () => void selectSource(source) }}
          >
            Capture source is not confirmed. Retry before using the shortcut.
          </StatusMessage>
        )}
        {needsWindowTarget(source) && sourceReady && <LastWindow {...capture} />}
      </SettingCard>
      <AfterCaptureCard capture={capture} busy={busy} />
      <SettingCard
        title="Mouse trigger"
        help="Always launches Region snip — drag an area or tap to arm."
        icon="mouse"
      >
        <CaptureMouseTriggerPicker
          value={capture.mouseTrigger ?? "off"}
          imageTransport={agent.readiness.imageTransport}
          disabled={!available || Boolean(capture.mouseTriggerPending)}
          onChange={(next) => void capture.selectMouseTrigger?.(next)}
        />
      </SettingCard>
      {showShortcuts ? (
        <CaptureShortcutsSection capture={capture} busy={busy} focusShortcut={focusShortcut} />
      ) : (
        onOpenShortcuts && (
          <SettingCard>
            <SettingRow
              icon="keyboard"
              title="Keyboard shortcuts"
              help="Manage capture, text, and answer hotkeys"
            >
              <Button variant="secondary" size="xs" onClick={onOpenShortcuts}>
                Open Shortcuts
              </Button>
            </SettingRow>
          </SettingCard>
        )
      )}
    </div>
  );
}
