import { useState } from "react";
import {
  Button,
  SettingCard,
  SettingRow,
  SettingsHeader,
  StatusMessage,
  Toggle,
} from "../../../../shared/ui";
import type { Preferences } from "../../model/preferences";
import { PrivacyFocusCard } from "./PrivacyFocusCard";
import { RestrictedModeRow } from "./RestrictedModeRow";
import { TemporaryHideRow } from "./TemporaryHideRow";
import { UpdateRow, type UpdateControls } from "./UpdateRow";

function captureNotice(
  supported: boolean,
  pending: boolean,
  error: string | null,
  protectedState: boolean | null,
): string | null {
  if (!supported) return "Requires Otto for Windows.";
  if (pending) return "Applying capture setting…";
  if (error) return error;
  if (protectedState === null) return "Windows capture state is unavailable.";
  return null;
}

export function GeneralSettings({
  prefs,
  update,
  captureProtected,
  captureProtectionSupported,
  captureProtectionPending,
  captureProtectionError,
  setCaptureProtection,
  quitSupported,
  onQuit,
  restrictedSupported,
  restrictedPending,
  restrictedError,
  onEnterRestricted,
  uiHideSupported,
  uiHidePending,
  uiHideError,
  onHideUi,
}: {
  prefs: Preferences;
  change?: (patch: Partial<Preferences>) => void;
  update: UpdateControls;
  captureProtected: boolean | null;
  captureProtectionSupported: boolean;
  captureProtectionPending: boolean;
  captureProtectionError: string | null;
  setCaptureProtection: (enabled: boolean) => Promise<void>;
  quitSupported: boolean;
  onQuit: () => Promise<void>;
  restrictedSupported?: boolean;
  restrictedPending?: boolean;
  restrictedError?: string | null;
  onEnterRestricted?: (reason?: string) => Promise<void>;
  uiHideSupported?: boolean;
  uiHidePending?: boolean;
  uiHideError?: string | null;
  onHideUi?: () => Promise<void>;
}) {
  const [quitPending, setQuitPending] = useState(false);
  const [quitError, setQuitError] = useState<string | null>(null);
  const notice = captureNotice(
    captureProtectionSupported,
    captureProtectionPending,
    captureProtectionError,
    captureProtected,
  );
  return (
    <div className="space-y-3">
      <SettingsHeader
        title="General"
        description="Privacy, screen-capture protection, and app updates."
      />
      <SettingCard title="Privacy & visibility" icon="eyeOff">
        <div className="space-y-2">
          <Toggle
            icon="eyeOff"
            title="Hide from screen capture"
            help="Keep Otto out of screenshots and recordings when supported"
            checked={captureProtected ?? prefs.hideFromCapture}
            disabled={!captureProtectionSupported || captureProtectionPending}
            onChange={(enabled) => void setCaptureProtection(enabled)}
          />
          {notice && (
            <StatusMessage tone={captureProtectionError ? "error" : "info"}>{notice}</StatusMessage>
          )}
          <TemporaryHideRow
            supported={uiHideSupported}
            pending={uiHidePending}
            error={uiHideError}
            onHide={onHideUi}
          />
          <RestrictedModeRow
            supported={restrictedSupported}
            pending={restrictedPending}
            error={restrictedError}
            onEnter={onEnterRestricted}
          />
          <PrivacyFocusCard />
        </div>
      </SettingCard>
      <SettingCard title="App & updates" icon="download" divided>
        <UpdateRow update={update} />
        <div>
          <SettingRow
            icon="power"
            title="Quit Otto"
            help="Close Otto and stop active background work"
          >
            <Button
              size="xs"
              icon="power"
              className="hover:border-otto-danger/45 hover:text-otto-danger-copy"
              disabled={!quitSupported || quitPending}
              aria-busy={quitPending}
              onClick={() => {
                setQuitPending(true);
                setQuitError(null);
                void onQuit().catch((error) => {
                  setQuitPending(false);
                  setQuitError(error instanceof Error ? error.message : String(error));
                });
              }}
            >
              {quitPending ? "Quitting…" : "Quit"}
            </Button>
          </SettingRow>
          {quitError && <StatusMessage tone="error">{quitError}</StatusMessage>}
        </div>
      </SettingCard>
    </div>
  );
}
