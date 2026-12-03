import { Button, SettingRow, StatusMessage } from "../../../../shared/ui";

export function TemporaryHideRow({
  supported = false,
  pending = false,
  error = null,
  onHide,
}: {
  supported?: boolean;
  pending?: boolean;
  error?: string | null;
  onHide?: () => Promise<void>;
}) {
  return (
    <div>
      <SettingRow
        icon="eyeOff"
        title="Hide window temporarily"
        help="Hide Otto's window during screen sharing without stopping active chats. Restore with your shortcut or the system tray."
      >
        <Button
          variant="secondary"
          size="xs"
          icon="eyeOff"
          disabled={!supported || !onHide || pending}
          aria-busy={pending}
          onClick={() => void onHide?.()}
        >
          {pending ? "Hiding…" : "Hide"}
        </Button>
      </SettingRow>
      {error && <StatusMessage tone="error">{error}</StatusMessage>}
    </div>
  );
}
