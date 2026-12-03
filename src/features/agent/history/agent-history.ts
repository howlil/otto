import type {
  AgentConversationDetail,
  AgentConversationSummary,
  AgentSnapshot,
} from "../../../platform/tauri";
import { normalizeTitle, orderConversations } from "./history-model";

type ActionResult<T extends object = object> = ({ ok: true } & T) | { ok: false; reason: string };
export type HistoryList = {
  items: AgentConversationSummary[];
  loading: boolean;
  error: string | null;
};
export type OpenHistoryOutcome =
  | { state: "ok"; snapshot: AgentSnapshot }
  | { state: "stale" }
  | { state: "locked" }
  | { state: "error"; reason: string };
export type RenameOutcome = { ok: true } | { ok: false; error: string };
export type DeleteOutcome = ActionResult;
export type ExportOutcome = ActionResult<{ markdown: string }>;
export type PinOutcome = ActionResult;
export type PeekOutcome = ActionResult<{ detail: AgentConversationDetail }>;

const reasonMessage = (reason: unknown) =>
  reason instanceof Error ? reason.message : String(reason);

type AgentHistoryDependencies = {
  list: (query?: string) => Promise<AgentConversationSummary[]>;
  open: (id: string) => Promise<AgentSnapshot>;
  rename: (id: string, title: string) => Promise<void>;
  delete: (id: string) => Promise<void>;
  deleteAll: () => Promise<void>;
  exportMarkdown?: (id: string) => Promise<string>;
  pin?: (id: string, pinned: boolean) => Promise<void>;
  peek?: (id: string) => Promise<AgentConversationDetail>;
  publish: (state: HistoryList) => void;
};

export class AgentHistoryController {
  private state: HistoryList = { items: [], loading: false, error: null };
  private busy = false;
  private disposed = false;
  private searchSeq = 0;
  private activeQuery = "";

  constructor(private readonly deps: AgentHistoryDependencies) {}
  snapshot(): HistoryList {
    return this.state;
  }
  dispose() {
    this.disposed = true;
  }

  private publish(next: HistoryList) {
    if (this.disposed) return;
    this.state = next;
    this.deps.publish(next);
  }
  private begin(): boolean {
    if (this.disposed || this.busy) return false;
    this.busy = true;
    this.publish({ ...this.state, loading: true, error: null });
    return true;
  }
  private finish() {
    this.busy = false;
    this.publish({ ...this.state, loading: false });
  }
  private fail(reason: unknown): string {
    const message = reasonMessage(reason);
    this.publish({ ...this.state, error: message });
    return message;
  }

  private async runList(query: string): Promise<boolean> {
    const seq = ++this.searchSeq;
    try {
      const items = await this.deps.list(query.trim() || undefined);
      if (this.disposed || seq !== this.searchSeq) return false;
      this.publish({ ...this.state, items, error: null });
      return true;
    } catch (reason) {
      if (!this.disposed && seq === this.searchSeq) this.fail(reason);
      return false;
    }
  }

  async refresh(query?: string): Promise<void> {
    this.activeQuery = query ?? this.activeQuery;
    if (!this.begin()) return;
    try {
      await this.runList(this.activeQuery);
    } finally {
      this.finish();
    }
  }

  search(query: string): Promise<boolean> {
    this.activeQuery = query;
    return this.disposed ? Promise.resolve(false) : this.runList(query);
  }

  private async runQuery<T>(
    work: (() => Promise<T>) | undefined,
    unavailable: string,
  ): Promise<ActionResult<{ value: T }>> {
    if (!work) return { ok: false, reason: unavailable };
    if (this.disposed) return { ok: false, reason: "History is unavailable." };
    try {
      const value = await work();
      return this.disposed ? { ok: false, reason: "History is unavailable." } : { ok: true, value };
    } catch (reason) {
      return { ok: false, reason: this.fail(reason) };
    }
  }

  private async runMutation(
    work: () => Promise<void>,
    nextItems: () => AgentConversationSummary[],
  ): Promise<DeleteOutcome> {
    if (!this.begin()) return { ok: false, reason: "History is busy." };
    try {
      await work();
      if (this.disposed) return { ok: false, reason: "History is unavailable." };
      this.publish({ ...this.state, items: nextItems() });
      return { ok: true };
    } catch (reason) {
      return { ok: false, reason: this.fail(reason) };
    } finally {
      this.finish();
    }
  }

  async exportMarkdown(id: string): Promise<ExportOutcome> {
    const fn = this.deps.exportMarkdown;
    const res = await this.runQuery(fn && (() => fn(id)), "Markdown export is unavailable.");
    return res.ok ? { ok: true, markdown: res.value } : res;
  }
  async pin(id: string, pinned: boolean): Promise<PinOutcome> {
    const fn = this.deps.pin;
    const res = await this.runQuery(fn && (() => fn(id, pinned)), "Pinning is unavailable.");
    if (!res.ok) return res;
    const next = this.state.items.map((item) => (item.id === id ? { ...item, pinned } : item));
    this.publish({ ...this.state, items: orderConversations(next), error: null });
    return { ok: true };
  }
  async peek(id: string): Promise<PeekOutcome> {
    const fn = this.deps.peek;
    const res = await this.runQuery(fn && (() => fn(id)), "History peek is unavailable.");
    return res.ok ? { ok: true, detail: res.value } : res;
  }
  async open(id: string): Promise<OpenHistoryOutcome> {
    if (!this.begin()) return { state: "locked" };
    try {
      const snapshot = await this.deps.open(id);
      return this.disposed ? { state: "stale" } : { state: "ok", snapshot };
    } catch (reason) {
      return this.disposed ? { state: "stale" } : { state: "error", reason: this.fail(reason) };
    } finally {
      this.finish();
    }
  }
  async rename(id: string, rawTitle: string): Promise<RenameOutcome> {
    if (this.disposed || this.busy) return { ok: false, error: "History is busy." };
    const title = normalizeTitle(rawTitle);
    if (!title) return { ok: false, error: this.fail("Conversation title is required.") };
    const res = await this.runMutation(
      () => this.deps.rename(id, title),
      () => this.state.items.map((item) => (item.id === id ? { ...item, title } : item)),
    );
    return res.ok ? { ok: true } : { ok: false, error: res.reason };
  }
  delete(id: string): Promise<DeleteOutcome> {
    return this.runMutation(
      () => this.deps.delete(id),
      () => this.state.items.filter((item) => item.id !== id),
    );
  }
  deleteAll(): Promise<DeleteOutcome> {
    const clear = () => this.deps.deleteAll();
    return this.runMutation(clear, () => []);
  }
}
