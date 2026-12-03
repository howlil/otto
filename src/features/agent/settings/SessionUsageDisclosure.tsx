import { useId, useState } from "react";
import type { AgentRateLimit, AgentUsage } from "../../../platform/tauri";
import { Icon, Text } from "../../../shared/ui";
import { ModelContextUsage } from "./ModelContextUsage";
import { ProviderRateLimits } from "./ProviderRateLimits";
import { formatTokens } from "./model-usage";

function usageSummaryMeta(
  usage: AgentUsage | null,
  fallbackContextWindow: number | null | undefined,
  rateLimitCount: number,
): string {
  const parts: string[] = [];
  if (usage) {
    const contextUsed = usage.contextTokens;
    const contextWindow = usage.modelContextWindow ?? fallbackContextWindow ?? null;
    if (contextUsed != null && contextWindow != null && contextWindow > 0) {
      const percent = Math.min(100, Math.round((contextUsed / contextWindow) * 100));
      parts.push(`${formatTokens(contextUsed)} / ${formatTokens(contextWindow)} (${percent}%)`);
    } else if (contextUsed != null) {
      parts.push(`${formatTokens(contextUsed)} used`);
    } else if (usage.sessionTokens > 0) {
      parts.push(`${formatTokens(usage.sessionTokens)} tokens`);
    } else if (contextWindow != null) {
      parts.push(`${formatTokens(contextWindow)} window`);
    }
  }
  if (rateLimitCount > 0) {
    parts.push(`${rateLimitCount} usage ${rateLimitCount === 1 ? "limit" : "limits"}`);
  }
  return parts.join(" · ");
}

export function SessionUsageDisclosure({
  usage,
  fallbackContextWindow,
  rateLimits,
}: {
  usage: AgentUsage | null;
  fallbackContextWindow: number | null | undefined;
  rateLimits: AgentRateLimit[];
}) {
  const [open, setOpen] = useState(false);
  const panelId = useId();
  if (usage == null && rateLimits.length === 0) return null;

  const summary = usageSummaryMeta(usage, fallbackContextWindow, rateLimits.length);
  return (
    <div className="rounded-otto-card border border-otto-line-soft bg-otto-control/40">
      <button
        type="button"
        aria-expanded={open}
        aria-controls={panelId}
        onClick={() => setOpen((current) => !current)}
        className={`flex w-full cursor-pointer items-center justify-between gap-2.5 px-3 py-2.5 text-left transition-colors hover:bg-otto-control-hover/40 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-otto-input-selected ${
          open ? "rounded-t-otto-card" : "rounded-otto-card"
        }`}
      >
        <span className="flex min-w-0 items-center gap-2">
          <span className="flex size-4 shrink-0 items-center justify-center text-otto-text-tertiary">
            <Icon name="gauge" size={14} />
          </span>
          <Text as="span" variant="label" className="truncate text-otto-text-bright">
            Current session usage
          </Text>
        </span>
        <span className="flex shrink-0 items-center gap-2">
          {summary && (
            <Text as="span" variant="meta" className="tabular-nums text-otto-text-tertiary">
              {summary}
            </Text>
          )}
          <span className="flex size-4 shrink-0 items-center justify-center text-otto-text-tertiary">
            <Icon name={open ? "chevronDown" : "chevronRight"} size={14} />
          </span>
        </span>
      </button>
      {open && (
        <div id={panelId} className="border-t border-otto-line-soft px-3 pb-3">
          <ModelContextUsage usage={usage} fallbackContextWindow={fallbackContextWindow} />
          <ProviderRateLimits rateLimits={rateLimits} />
        </div>
      )}
    </div>
  );
}
