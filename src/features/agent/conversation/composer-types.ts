import type { ReactNode, Ref } from "react";
import type {
  AgentConversationDetail,
  AgentConversationSummary,
  AgentProvider,
  CapturePhase,
  CaptureSource,
  LearningMode,
  StagedCapture,
} from "../../../platform/tauri";

export type AgentComposerProps = {
  provider: AgentProvider;
  imageTransport: boolean;
  captureSource: CaptureSource;
  composerRef: Ref<HTMLDivElement>;
  draft: string;
  setDraft: (draft: string) => void;
  mode?: LearningMode;
  onModeChange?: (mode: LearningMode) => void;
  stagedCapture?: StagedCapture | null;
  stagedItems?: StagedCapture[];
  conversations?: AgentConversationSummary[];
  onAttachHistoryContext?: (conversationId: string) => void;
  onLoadHistoryDetail?: (id: string) => Promise<AgentConversationDetail | null>;
  onSaveHistorySelection?: (conversationId: string, messageIds: string[]) => Promise<void>;
  onClearStagedCapture?: () => void;
  onRemoveStagedItem?: (id: number) => void;
  onEditStagedText?: (id: number, text: string) => void;
  onLoadStagedImage?: (id: number) => Promise<string>;
  contextControl?: ReactNode;
  onQuickAction?: (mode: LearningMode, prompt: string) => void;
  onStageImage?: (file: File) => void;
  onCaptureSource?: (source: Exclude<CaptureSource, "selectedText">) => void;
  queuedFollowup?: string | null;
  canQueue?: boolean;
  onQueueFollowup?: () => Promise<void>;
  onEditQueuedFollowup?: () => void;
  onClearQueuedFollowup?: () => Promise<void>;
  onEditLastPrompt?: () => void;
  busy: boolean;
  captureBusy: boolean;
  capturePhase: CapturePhase;
  canSend: boolean;
  stopping: boolean;
  onCapture: () => void;
  send: () => Promise<void>;
  stop: () => Promise<void>;
};
