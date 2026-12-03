import { afterAll, afterEach, describe, expect, mock, test } from "bun:test";
import { cleanup, fireEvent, render, renderHook, waitFor } from "@testing-library/react";
import { RestrictedModeRow } from "../../src/features/shell/ui/settings/RestrictedModeRow";

const memoryCalls: boolean[] = [];
const updateChecks: number[] = [];
const installCalls: string[] = [];
let nextUpdateOutcome: "none" | "available" | "throw" = "none";

mock.module("@tauri-apps/api/core", () => ({
  isTauri: () => true,
  invoke: async (command: string, payload: unknown) => {
    if (command === "overlay_set_memory_mode") {
      memoryCalls.push((payload as { low: boolean }).low);
    }
    return null;
  },
  Channel: class {
    onmessage: ((value: unknown) => void) | null = null;
  },
  Resource: class {
    rid: number;
    constructor(rid: number) {
      this.rid = rid;
    }
    async close() {}
  },
  transformCallback: (callback: unknown) => callback,
}));

mock.module("../../src/platform/updates", () => ({
  checkAppUpdate: async () => {
    updateChecks.push(Date.now());
    if (nextUpdateOutcome === "throw") {
      throw new Error("offline");
    }
    if (nextUpdateOutcome === "available") {
      return {
        version: "1.2.0",
        close: async () => {},
        downloadAndInstall: async () => {},
      };
    }
    return null;
  },
  closeAppUpdate: () => {},
  installAppUpdate: async (update: { version: string }) => {
    installCalls.push(update.version);
  },
}));

const { useAppUpdate } = await import("../../src/features/shell/hooks/useAppUpdate");
const { useIdleMemoryMode } = await import("../../src/features/shell/hooks/useIdleMemoryMode");

afterEach(() => {
  cleanup();
  memoryCalls.length = 0;
  updateChecks.length = 0;
  installCalls.length = 0;
  nextUpdateOutcome = "none";
});

afterAll(() => {
  mock.restore();
});

describe("restricted mode frontend boundaries", () => {
  test("useAppUpdate suspends update checks while restricted and resumes when restored", async () => {
    const { rerender, result } = renderHook(
      ({ checkNow, restricted }) => useAppUpdate(checkNow, restricted),
      { initialProps: { checkNow: true, restricted: true } },
    );

    await result.current.checkForUpdate();
    await new Promise((resolve) => setTimeout(resolve, 40));
    expect(updateChecks).toEqual([]);

    rerender({ checkNow: true, restricted: false });
    await waitFor(() => expect(updateChecks.length).toBe(1), { timeout: 500 });
  });

  test("useAppUpdate blocks install while AI is busy and allows it once idle", async () => {
    nextUpdateOutcome = "available";
    const { rerender, result } = renderHook(
      ({ busy }) => useAppUpdate(true, false, busy),
      { initialProps: { busy: true } },
    );

    await waitFor(() => expect(result.current.state).toEqual({ status: "available", version: "1.2.0" }), {
      timeout: 500,
    });
    expect(result.current.installBlockedReason).toContain("active AI response");

    await result.current.installUpdate();
    expect(installCalls).toEqual([]);

    rerender({ busy: false });
    expect(result.current.installBlockedReason).toBeNull();
    await result.current.installUpdate();
    expect(installCalls).toEqual(["1.2.0"]);
  });

  test("useAppUpdate keeps background network errors quiet and surfaces errors on manual check", async () => {
    nextUpdateOutcome = "throw";
    const { result } = renderHook(() => useAppUpdate(true, false, false));

    await waitFor(() => expect(updateChecks.length).toBe(1), { timeout: 500 });
    expect(result.current.state).toEqual({ status: "current" });

    await result.current.checkForUpdate(true);
    await waitFor(() => expect(result.current.state).toEqual({ status: "error" }), {
      timeout: 500,
    });
  });

  test("useIdleMemoryMode never overrides low-memory mode while restricted", async () => {
    const { rerender } = renderHook(
      ({ active, restricted }) => useIdleMemoryMode(active, 20, restricted),
      { initialProps: { active: false, restricted: true } },
    );

    await new Promise((resolve) => setTimeout(resolve, 40));
    rerender({ active: true, restricted: true });
    await new Promise((resolve) => setTimeout(resolve, 40));
    expect(memoryCalls).toEqual([]);
  });

  test("RestrictedModeRow triggers restricted mode transition when clicked", async () => {
    const reasons: Array<string | undefined> = [];
    const { getByText } = render(
      <RestrictedModeRow
        supported={true}
        pending={false}
        error={null}
        onEnter={async (reason) => {
          reasons.push(reason);
        }}
      />,
    );

    fireEvent.click(getByText("Enter"));
    await waitFor(() => expect(reasons.length).toBe(1));
  });
});
