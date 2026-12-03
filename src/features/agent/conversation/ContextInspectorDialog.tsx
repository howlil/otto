import { useRef } from "react";
import type {
  AgentContextContinuity,
  AgentUsage,
  AssistantProfile,
  LearningMode,
} from "../../../platform/tauri";
import { Button, Text } from "../../../shared/ui";
import { hasAssistantProfile } from "../model/assistant-profile";
import { learningModeOption } from "../model/learning-mode";
import { ModelContextUsage } from "../settings/ModelContextUsage";
import { usePopoverFit } from "./popover-fit";

export type ContextInspectorProps = {
  continuity?: AgentContextContinuity | null;
  messageCount: number;
  usage: AgentUsage | null;
  fallbackContextWindow?: number | null;
  mode: LearningMode;
  profile?: AssistantProfile;
  stagedCount: number;
  skipProfile: boolean;
  disabled: boolean;
  onToggleSkipProfile: () => void;
  onClearStaged?: () => void;
};

function profileSummary(profile: AssistantProfile | undefined): string {
  if (!profile || !hasAssistantProfile(profile)) return "Default personal assistant";
  const parts = [profile.role, profile.language, profile.level].filter(Boolean);
  return parts.length > 0 ? parts.join(" · ") : "Custom profile active";
}

export function ContextInspectorDialog(props: ContextInspectorProps & { hasProfile: boolean }) {
  const panelRef = useRef<HTMLDivElement>(null);
  const maxHeight = usePopoverFit(true, "bottom", panelRef);
  const { continuity, messageCount, mode, profile, skipProfile, hasProfile, stagedCount } = props;

  return (
    <div
      ref={panelRef}
      role="dialog"
      aria-labelledby="otto-context-inspector-title"
      style={maxHeight ? { maxHeight } : undefined}
      className="otto-scrollbar-hidden absolute bottom-full right-0 z-30 mb-2 w-[300px] max-w-[calc(100vw-36px)] overflow-y-auto rounded-otto-card border border-otto-line-strong bg-otto-surface p-3 shadow-lg"
    >
      <h2 id="otto-context-inspector-title" className="sr-only">
        Active conversation context
      </h2>
      <div className="space-y-2.5">
        <div>
          <Text as="span" variant="meta" className="block font-medium text-otto-text-secondary">
            Conversation memory
          </Text>
          <Text as="p" variant="caption" className="m-0 mt-0.5 text-otto-text-tertiary">
            {continuity?.mode === "reconstructed"
              ? `Reconstructed from saved text · last ${continuity.includedMessages} of ${continuity.totalMessages} messages (captures are session-only).`
              : messageCount > 0
                ? `Live session · ${messageCount} messages in thread.`
                : "Fresh conversation."}
          </Text>
        </div>
        <div className="flex items-center justify-between gap-2 border-t border-otto-line-soft pt-2">
          <div className="min-w-0">
            <Text as="span" variant="meta" className="block font-medium text-otto-text-secondary">
              {`Guidance · ${learningModeOption(mode).label}`}
            </Text>
            <Text as="span" variant="caption" className="block truncate text-otto-text-tertiary">
              {skipProfile ? "Profile skipped for next message" : profileSummary(profile)}
            </Text>
          </div>
          {hasProfile && (
            <Button
              variant={skipProfile ? "secondary" : "quiet"}
              size="xs"
              disabled={props.disabled}
              onClick={props.onToggleSkipProfile}
            >
              {skipProfile ? "Use profile" : "Skip once"}
            </Button>
          )}
        </div>
        {stagedCount > 0 && (
          <div className="flex items-center justify-between gap-2 border-t border-otto-line-soft pt-2">
            <Text as="span" variant="caption" className="text-otto-text-secondary">
              {`${stagedCount} staged context ${stagedCount === 1 ? "item" : "items"}`}
            </Text>
            {props.onClearStaged && (
              <Button
                variant="quiet"
                size="xs"
                disabled={props.disabled}
                onClick={props.onClearStaged}
              >
                Clear all
              </Button>
            )}
          </div>
        )}
        {props.usage && (
          <div className="border-t border-otto-line-soft">
            <ModelContextUsage
              usage={props.usage}
              fallbackContextWindow={props.fallbackContextWindow}
            />
          </div>
        )}
      </div>
    </div>
  );
}
