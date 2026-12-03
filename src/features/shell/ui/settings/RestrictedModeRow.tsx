import { Button, SettingRow, StatusMessage } from "../../../../shared/ui";

export function RestrictedModeRow({
  supported = false,
  pending = false,
  error = null,
  onEnter,
}: {
  supported?: boolean;
  pending?: boolean;
  error?: string | null;
  onEnter?: (reason?: string) => Promise<void>;
}) {
  return (
    <div>
      <SettingRow
        icon="ban"
        title="Restricted mode"
        help="Pause assistant, shortcuts, capture, and background work. Restore from the system tray."
      >
        <Button
          variant="secondary"
          size="xs"
          icon="ban"
          disabled={!supported || !onEnter || pending}
          aria-busy={pending}
          onClick={() => void onEnter?.("User enabled restricted mode")}
        >
          {pending ? "Entering…" : "Enter"}
        </Button>
      </SettingRow>
      {error && <StatusMessage tone="error">{error}</StatusMessage>}
    </div>
  );
}
