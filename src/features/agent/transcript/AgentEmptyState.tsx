import type {
  AgentConversationSummary,
  CaptureSource,
  LearningMode,
} from "../../../platform/tauri";
import { Icon, Text, VisuallyHidden } from "../../../shared/ui";
import { EMPTY_STARTERS } from "../model/learning-mode";
import type { AgentTranscriptModel } from "../model/view-model";
import { AgentOnboardingCard } from "../onboarding/AgentOnboardingCard";

const STARTER_CLS =
  "flex flex-col items-start rounded-otto-panel border border-otto-line-soft bg-otto-control/70 px-2.5 py-2 text-left transition-colors duration-150 hover:border-otto-line-hover hover:bg-otto-control-hover focus-visible:outline-1 focus-visible:outline-otto-line-focused";
const RECENT_ROW_CLS =
  "flex items-center gap-1 rounded-otto-chip border border-otto-line-soft bg-otto-control/50 px-2 py-1 transition-colors duration-150 hover:border-otto-line-hover hover:bg-otto-control-hover/80";
const RECENT_BTN_CLS =
  "flex min-w-0 flex-1 items-center gap-1.5 border-0 bg-transparent p-0 text-left outline-none disabled:opacity-50";
const CITE_BTN_CLS =
  "inline-flex h-6 shrink-0 items-center gap-1 rounded-otto-chip border-0 bg-transparent px-1.5 text-otto-2xs text-otto-text-tertiary transition-colors duration-150 hover:bg-otto-raised-soft hover:text-otto-text-bright focus-visible:outline-1 focus-visible:outline-otto-line-focused";

type RecentHistoryProps = {
  recentConversations?: AgentConversationSummary[];
  onOpenConversation?: (id: string) => void;
  onAttachHistoryContext?: (id: string) => void;
};

export function CaptureAlerts(props: {
  captureFailure: string | null;
  captureActionError: string | null;
  captureSource: CaptureSource;
  onCapture: () => void;
  onConfigureCapture: () => void;
}) {
  return (
    <>
      {props.captureFailure && (
        <div role="alert" className="mx-[18px] mb-1 text-otto-xs text-otto-danger">
          {props.captureFailure}{" "}
          {props.captureSource !== "selectedText" && (
            <>
              <button type="button" className="underline" onClick={props.onCapture}>
                Retry capture
              </button>{" "}
            </>
          )}
          <button type="button" className="underline" onClick={props.onConfigureCapture}>
            Capture settings
          </button>
        </div>
      )}
      {props.captureActionError && (
        <div role="alert" className="mx-[18px] mb-1 text-otto-xs text-otto-danger">
          {props.captureActionError}{" "}
          <button type="button" className="underline" onClick={props.onConfigureCapture}>
            Capture settings
          </button>
        </div>
      )}
    </>
  );
}

function RecentStrip({
  recentConversations,
  busy,
  onOpenConversation,
  onAttachHistoryContext,
}: RecentHistoryProps & { busy: boolean }) {
  const recent = (recentConversations ?? []).slice(0, 3);
  if (recent.length === 0) return null;
  return (
    <div className="mt-2 flex flex-col gap-1">
      <span className="px-0.5 text-otto-xs text-otto-text-tertiary">Recent</span>
      <ul className="m-0 flex list-none flex-col gap-1 p-0">
        {recent.map((item) => (
          <li key={item.id} className={RECENT_ROW_CLS}>
            <button
              type="button"
              disabled={busy || !onOpenConversation}
              onClick={() => onOpenConversation?.(item.id)}
              className={RECENT_BTN_CLS}
            >
              <Icon
                name={item.pinned ? "pin" : "history"}
                size={12}
                className="shrink-0 text-otto-text-tertiary"
              />
              <span className="min-w-0 flex-1 truncate text-otto-xs text-otto-text-secondary">
                {item.title}
              </span>
            </button>
            {onAttachHistoryContext && (
              <button
                type="button"
                title={`Cite ${item.title} as context`}
                onClick={() => onAttachHistoryContext(item.id)}
                className={CITE_BTN_CLS}
              >
                <Icon name="quote" size={11} />
                <span>Cite</span>
                <VisuallyHidden> {item.title}</VisuallyHidden>
              </button>
            )}
          </li>
        ))}
      </ul>
    </div>
  );
}

export function AgentEmptyState(
  props: RecentHistoryProps & {
    onSelectStarter: (mode: LearningMode, prompt: string) => void;
    busy?: boolean;
  },
) {
  return (
    <div className="py-2">
      <div className="grid grid-cols-2 gap-1.5">
        {EMPTY_STARTERS.map((starter) => (
          <button
            key={starter.id}
            type="button"
            onClick={() => props.onSelectStarter(starter.mode, starter.prompt)}
            className={STARTER_CLS}
          >
            <Text as="span" variant="status" className="text-otto-text-bright">
              {starter.title}
            </Text>
            <Text as="span" variant="caption" className="mt-0.5 text-otto-text-tertiary">
              {starter.hint}
            </Text>
          </button>
        ))}
      </div>
      <RecentStrip {...props} busy={Boolean(props.busy)} />
    </div>
  );
}

export function TranscriptIntro(
  props: RecentHistoryProps & {
    agent: AgentTranscriptModel;
    showOnboarding: boolean;
    showEmptyState: boolean;
    reducedMotion?: boolean;
  },
) {
  const { agent, showOnboarding, showEmptyState, reducedMotion } = props;
  if (showOnboarding && agent.completeOnboarding && agent.skipOnboarding && agent.closeOnboarding) {
    return (
      <AgentOnboardingCard
        key={agent.onboardingOpen ? "onboarding-reopen" : "onboarding-initial"}
        initialProfile={agent.profile}
        forcedOpen={Boolean(agent.onboardingOpen)}
        reducedMotion={reducedMotion}
        onComplete={agent.completeOnboarding}
        onSkip={agent.skipOnboarding}
        onClose={agent.closeOnboarding}
      />
    );
  }
  if (!showEmptyState) return null;
  const fallbackAttach = agent.attachHistoryContext;
  const attach =
    props.onAttachHistoryContext ?? (fallbackAttach && ((id: string) => void fallbackAttach(id)));
  return (
    <AgentEmptyState
      recentConversations={props.recentConversations}
      onOpenConversation={props.onOpenConversation}
      onAttachHistoryContext={attach}
      busy={agent.busy}
      onSelectStarter={(mode, prompt) => {
        agent.setMode?.(mode);
        agent.setDraft(prompt);
        document.getElementById("otto-prompt")?.focus({ preventScroll: true });
      }}
    />
  );
}
