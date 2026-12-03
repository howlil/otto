import type {
  AgentConversationDetail,
  AgentConversationSummary,
  AgentProviderDescriptor,
  AgentProvider,
  AgentSnapshot,
  AssistantProfile,
  CaptureMouseTrigger,
  CaptureSource,
  InsertFormat,
  LearningMode,
  ProviderReadiness,
  StagedCapture,
} from "../../../platform/tauri";

export type AgentErrorKind = "connection" | "request" | null;

export type AgentTranscriptModel = {
  snapshot: AgentSnapshot;
  readiness: ProviderReadiness;
  draft: string;
  setDraft: (draft: string) => void;
  mode?: LearningMode;
  setMode?: (mode: LearningMode) => void;
  profile?: AssistantProfile;
  onboardingPending?: boolean;
  onboardingOpen?: boolean;
  completeOnboarding?: (profile: AssistantProfile) => void;
  skipOnboarding?: () => void;
  openOnboarding?: () => void;
  closeOnboarding?: () => void;
  runQuickAction?: (mode: LearningMode, prompt: string) => Promise<void>;
  sendFollowupChip?: (mode: LearningMode, prompt: string) => Promise<void>;
  retryLast?: () => Promise<void>;
  editPrompt?: (messageId: string, text: string) => Promise<void>;
  forkEditPrompt?: (messageId: string, text: string) => Promise<boolean>;
  continueStopped?: () => Promise<boolean>;
  queueFollowup?: () => Promise<void>;
  editQueuedFollowup?: () => Promise<string | null>;
  clearQueuedFollowup?: () => Promise<void>;
  getInsertTargetTitle?: () => Promise<string | null>;
  respondPermission?: (requestId: string, allow: boolean) => Promise<void>;
  clearStaged?: () => Promise<void>;
  removeStaged?: (id: number) => Promise<void>;
  editStagedText?: (id: number, text: string) => Promise<StagedCapture>;
  loadStagedImage?: (id: number) => Promise<string>;
  stageQuote?: (text: string, label?: string) => Promise<StagedCapture>;
  attachHistoryContext?: (conversationId: string, messageIds?: string[]) => Promise<StagedCapture>;
  stageImage?: (file: Blob, label?: string) => Promise<StagedCapture>;
  skipProfileOnce?: boolean;
  toggleSkipProfileOnce?: () => void;
  error: string | null;
  busy: boolean;
  captureBusy: boolean;
  send: () => Promise<void>;
  sendText?: (text: string) => Promise<void>;
  stop: () => Promise<void>;
  refreshProvider: () => Promise<void>;
  retryConnection: () => Promise<void>;
  clearError: () => void;
  errorKind: AgentErrorKind;
};

export type CaptureShortcutModel = {
  source: CaptureSource;
  targetTitle: string | null;
  targetWarning: string | null;
  targetPending: boolean;
  refreshTarget: () => Promise<void>;
  selectSource: (source: CaptureSource) => Promise<void>;
  sourceReady: boolean;
  sourcePending: boolean;
  shortcut: string;
  setShortcut: (value: string) => void;
  textShortcut?: string;
  setTextShortcut?: (value: string) => void;
  saveTextShortcut?: (next?: string) => Promise<void>;
  autoSend?: boolean;
  setAutoSend?: (next: boolean) => Promise<void>;
  quickPreview?: boolean;
  setQuickPreview?: (next: boolean) => Promise<void>;
  quickPreviewFollowCursor?: boolean;
  setQuickPreviewFollowCursor?: (next: boolean) => Promise<void>;
  quickPreviewShortcut?: string;
  saveQuickPreviewShortcut?: (next?: string) => Promise<void>;
  insertShortcut?: string;
  saveInsertShortcut?: (next?: string) => Promise<void>;
  followupShortcut?: string;
  saveFollowupShortcut?: (next?: string) => Promise<void>;
  mouseTrigger?: CaptureMouseTrigger;
  selectMouseTrigger?: (trigger: CaptureMouseTrigger) => Promise<void>;
  mouseTriggerPending?: boolean;
  captureMessage: string;
  savingCapture: boolean;
  available: boolean;
  saveShortcut: (next?: string) => Promise<void>;
};

export type AgentHistoryModel = {
  conversations: AgentConversationSummary[];
  query: string;
  setQuery: (query: string) => void;
  lastQuery?: string;
  serverFiltered?: boolean;
  exportedId?: string | null;
  pending: boolean;
  error: string | null;
  refresh: () => Promise<void>;
  open: (id: string) => Promise<boolean>;
  rename: (id: string, title: string) => Promise<boolean>;
  remove: (id: string) => Promise<boolean>;
  removeAll: () => Promise<boolean>;
  pin?: (id: string, pinned: boolean) => Promise<boolean>;
  peek?: (id: string) => Promise<AgentConversationDetail | null>;
  exportMarkdown?: (id: string) => Promise<boolean>;
};

export type AgentPanelModel = AgentTranscriptModel & {
  capture: CaptureShortcutModel;
  captureNow: (source?: CaptureSource) => Promise<void>;
  insertText: (text: string, format?: InsertFormat) => Promise<void>;
  history: AgentHistoryModel;
  providers: AgentProviderDescriptor[];
  provider: AgentProvider;
  refreshing?: boolean;
  pinnedModels?: string[];
  togglePinnedModel?: (modelId: string) => Promise<void>;
  model: string | null;
  setModel: (model: string | null) => void;
  thinkingEffort: string | null;
  setThinkingEffort: (effort: string | null) => void;
  setProvider: (provider: AgentProvider) => void;
  mode: LearningMode;
  setMode: (mode: LearningMode) => void;
  profile: AssistantProfile;
  setProfile: (profile: AssistantProfile) => void;
  clearProfile: () => void;
  locked: boolean;
  newSession: () => Promise<boolean>;
  refreshPath?: () => Promise<void>;
};

export type AgentViewModel = AgentPanelModel & {
  installed: boolean | null;
};
