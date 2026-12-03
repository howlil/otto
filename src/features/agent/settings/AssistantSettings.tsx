import { useState } from "react";
import { ChoiceGroup, SettingsHeader, StatusMessage } from "../../../shared/ui";
import { agentStatusLabel } from "../model/status";
import type { AgentPanelModel } from "../model/view-model";
import { ModelUsageSettings } from "./ModelUsageSettings";
import { ProfileSettings } from "./ProfileSettings";
import { ProviderSettings } from "./ProviderSettings";

type AssistantView = "engine" | "profile";

const ASSISTANT_VIEWS = [
  { value: "engine" as const, label: "Engine", icon: "assistant" as const },
  { value: "profile" as const, label: "Profile", icon: "user" as const },
];

export function AssistantSettings({
  agent,
  onStartOnboarding,
}: {
  agent: AgentPanelModel;
  onStartOnboarding?: () => void;
}) {
  const [view, setView] = useState<AssistantView>("engine");
  const { readiness, snapshot } = agent;
  const working = agent.busy || agent.captureBusy;
  const providerStatus =
    readiness.status === "ready"
      ? "Ready"
      : readiness.status === "checking"
        ? "Checking"
        : "Setup required";

  return (
    <div className="space-y-3.5">
      <SettingsHeader
        title="Assistant"
        description="Choose your local AI engine and how Otto adapts to you."
      />
      <ChoiceGroup<AssistantView> value={view} choices={ASSISTANT_VIEWS} onChange={setView} />
      {view === "engine" ? (
        <div className="space-y-3">
          {working && (
            <StatusMessage tone="info" className="text-otto-text-tertiary">
              {`${agentStatusLabel(snapshot.status)} request is still active. These unlock when it finishes.`}
            </StatusMessage>
          )}
          <ProviderSettings
            readiness={readiness}
            providers={agent.providers}
            providerStatus={providerStatus}
            provider={agent.provider}
            onSelect={agent.setProvider}
            locked={agent.locked}
            onRetry={() => void agent.refreshProvider()}
            onRefreshPath={() => void (agent.refreshPath ?? agent.refreshProvider)()}
          />
          {snapshot.messages.length > 0 && snapshot.threadId === null && (
            <StatusMessage tone="info">
              History stays in Otto. The next engine receives a bounded text transcript, not the
              original session.
            </StatusMessage>
          )}
          <ModelUsageSettings
            provider={agent.provider}
            readiness={readiness}
            refreshing={agent.refreshing}
            pinnedModels={agent.pinnedModels}
            onTogglePinModel={agent.togglePinnedModel}
            snapshot={snapshot}
            model={agent.model}
            setModel={agent.setModel}
            thinkingEffort={agent.thinkingEffort}
            setThinkingEffort={agent.setThinkingEffort}
            busy={working}
            onRetry={() => void agent.refreshProvider()}
          />
          {agent.error && (
            <StatusMessage tone="error" className="text-otto-text-tertiary">
              {agent.error}
            </StatusMessage>
          )}
        </div>
      ) : (
        <ProfileSettings
          profile={agent.profile}
          onChange={agent.setProfile}
          onClear={agent.clearProfile}
          onStartOnboarding={onStartOnboarding}
        />
      )}
    </div>
  );
}
