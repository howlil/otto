import { useEffect } from "react";
import {
  SettingCard,
  SettingRow,
  ShortcutRecorder,
  StatusMessage,
  type IconName,
} from "../../../shared/ui";
import type { CaptureShortcutModel } from "../model/view-model";
import { QuickPreviewStudyHints } from "./QuickPreviewStudyHints";
import {
  DEFAULT_CAPTURE_SHORTCUT,
  DEFAULT_FOLLOWUP_SHORTCUT,
  DEFAULT_INSERT_SHORTCUT,
  DEFAULT_QUICK_PREVIEW_SHORTCUT,
  DEFAULT_TEXT_CAPTURE_SHORTCUT,
  recordShortcut,
} from "./shortcut-keys";

type ShortcutEntry = {
  id: string;
  icon: IconName;
  title: string;
  help: string;
  value: string;
  defaultValue: string;
  onRecord: (next: string) => void;
};

function captureShortcutEntries(capture: CaptureShortcutModel): ShortcutEntry[] {
  return [
    {
      id: "otto-capture-shortcut",
      icon: "camera",
      title: "Capture shortcut",
      help: "Runs your selected capture source",
      value: capture.shortcut,
      defaultValue: DEFAULT_CAPTURE_SHORTCUT,
      onRecord: (next) => void capture.saveShortcut(next),
    },
    {
      id: "otto-text-capture-shortcut",
      icon: "textSelect",
      title: "Selected text shortcut",
      help: "Reads highlighted text without screenshots",
      value: capture.textShortcut ?? DEFAULT_TEXT_CAPTURE_SHORTCUT,
      defaultValue: DEFAULT_TEXT_CAPTURE_SHORTCUT,
      onRecord: (next) => void capture.saveTextShortcut?.(next),
    },
  ];
}

function quickAnswerShortcutEntries(capture: CaptureShortcutModel): ShortcutEntry[] {
  return [
    {
      id: "otto-quick-preview-shortcut",
      icon: "eye",
      title: "Quick preview shortcut",
      help: "Show or hide the latest answer card",
      value: capture.quickPreviewShortcut ?? DEFAULT_QUICK_PREVIEW_SHORTCUT,
      defaultValue: DEFAULT_QUICK_PREVIEW_SHORTCUT,
      onRecord: (next) => void capture.saveQuickPreviewShortcut?.(next),
    },
    {
      id: "otto-insert-shortcut",
      icon: "send",
      title: "Insert answer shortcut",
      help: "Type the latest completed answer at your cursor",
      value: capture.insertShortcut ?? DEFAULT_INSERT_SHORTCUT,
      defaultValue: DEFAULT_INSERT_SHORTCUT,
      onRecord: (next) => void capture.saveInsertShortcut?.(next),
    },
    {
      id: "otto-followup-shortcut",
      icon: "messageSquare",
      title: "Quick follow-up shortcut",
      help: "Ask a follow-up from a floating input bar",
      value: capture.followupShortcut ?? DEFAULT_FOLLOWUP_SHORTCUT,
      defaultValue: DEFAULT_FOLLOWUP_SHORTCUT,
      onRecord: (next) => void capture.saveFollowupShortcut?.(next),
    },
  ];
}

function ShortcutEntryList({ entries, disabled }: { entries: ShortcutEntry[]; disabled: boolean }) {
  return (
    <>
      {entries.map((entry) => (
        <SettingRow
          key={entry.id}
          icon={entry.icon}
          title={entry.title}
          help={entry.help}
          htmlFor={entry.id}
        >
          <ShortcutRecorder
            id={entry.id}
            value={entry.value}
            defaultValue={entry.defaultValue}
            disabled={disabled}
            record={recordShortcut}
            onRecord={entry.onRecord}
          />
        </SettingRow>
      ))}
    </>
  );
}

export function CaptureShortcutsSection({
  capture,
  busy,
  focusShortcut = false,
}: {
  capture: CaptureShortcutModel;
  busy: boolean;
  focusShortcut?: boolean;
}) {
  const recorderDisabled = busy || !capture.sourceReady;

  useEffect(() => {
    if (!focusShortcut || !capture.available) return;
    const frame = requestAnimationFrame(() => {
      document.getElementById("otto-capture-shortcut")?.focus({ preventScroll: true });
    });
    return () => cancelAnimationFrame(frame);
  }, [focusShortcut, capture.available]);

  return (
    <div className="space-y-3">
      <SettingCard title="Capture" icon="camera" divided>
        <ShortcutEntryList entries={captureShortcutEntries(capture)} disabled={recorderDisabled} />
      </SettingCard>
      <SettingCard title="Quick answers" icon="eye" divided>
        <ShortcutEntryList
          entries={quickAnswerShortcutEntries(capture)}
          disabled={recorderDisabled}
        />
      </SettingCard>
      <QuickPreviewStudyHints />
      {!capture.available && (
        <StatusMessage tone="info" className="mt-1">
          Capture shortcuts can only be configured in Otto for Windows.
        </StatusMessage>
      )}
      {capture.captureMessage && (
        <StatusMessage tone="info" className="mt-1">
          {capture.captureMessage}
        </StatusMessage>
      )}
    </div>
  );
}
