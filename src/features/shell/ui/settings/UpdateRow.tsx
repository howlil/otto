import { Button, SettingRow } from "../../../../shared/ui";
import type { AppUpdateState } from "../../hooks/useAppUpdate";

export type UpdateControls = {
  state: AppUpdateState;
  installBlockedReason?: string | null;
  checkForUpdate: (manual?: boolean) => Promise<void>;
  installUpdate: () => Promise<void>;
};

function updateHelpText(state: AppUpdateState, blockedReason?: string | null): string {
  if (state.status === "available" && blockedReason) return blockedReason;
  switch (state.status) {
    case "available":
      return `Version ${state.version} ready`;
    case "checking":
      return "Checking…";
    case "installing":
      return "Installing…";
    case "error":
      return "Could not check for updates";
    case "current":
      return "Up to date";
  }
}

function UpdateAction({ update }: { update: UpdateControls }) {
  const { state } = update;
  if (state.status === "available") {
    return (
      <Button
        variant="primary"
        size="xs"
        icon="download"
        disabled={Boolean(update.installBlockedReason)}
        onClick={() => void update.installUpdate()}
      >
        Update now
      </Button>
    );
  }
  if (state.status === "error") {
    return (
      <Button
        variant="secondary"
        size="xs"
        icon="refresh"
        onClick={() => void update.checkForUpdate(true)}
      >
        Try again
      </Button>
    );
  }
  if (state.status === "checking" || state.status === "installing") {
    return null;
  }
  return (
    <Button
      variant="secondary"
      size="xs"
      icon="refresh"
      onClick={() => void update.checkForUpdate(true)}
    >
      Check now
    </Button>
  );
}

export function UpdateRow({ update }: { update: UpdateControls }) {
  return (
    <SettingRow
      icon="download"
      title="Updates"
      help={updateHelpText(update.state, update.installBlockedReason)}
    >
      <UpdateAction update={update} />
    </SettingRow>
  );
}
