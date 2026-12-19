import { afterEach, describe, expect, it, vi } from "vitest";
import type { SnapshotResponse } from "../types/api";
import { createClient } from "./client";
import {
  createTauriClient,
  isTauriRuntime,
  type TauriGlobalBridge,
} from "./tauri-transport";

const SAMPLE_SNAPSHOT: SnapshotResponse = {
  ts_ms: 1766148000000,
  online: true,
  fault_domain: "healthy",
  router_healthy: true,
  verdict_text: "All layers healthy.",
  chain: [],
  readiness: {
    video_calls: "smooth",
    gaming: "smooth",
    streaming: "smooth",
    browsing: "smooth",
  },
  anycast_ms: 18.4,
  anycast_jitter_ms: 1.2,
  anycast_loss_pct: 0,
  anycast_results: [],
  dns: {
    sys_dns_ms: 14.0,
    sys_dns_failed: false,
    direct_dns_ms: 12.5,
    direct_dns_failed: false,
    delta_ms: 1.5,
  },
  node: {
    mode: "desktop",
    version: "0.1.0",
    uptime_s: 42,
    interface_name: "wlp62s0",
    link_type: "wifi",
    dns_servers: ["1.1.1.1"],
  },
};

function createMockBridge() {
  const listeners = new Map<string, (event: { payload: SnapshotResponse }) => void>();
  const unlisten = vi.fn();
  const invoke = vi.fn(async (cmd: string, args?: Record<string, unknown>) => {
    switch (cmd) {
      case "get_status":
        return {
          online: true,
          fault_domain: "healthy",
          avg_rtt_ms: 18.4,
          loss_1h_pct: 0,
          outages_24h: 0,
        };
      case "get_snapshot":
        return SAMPLE_SNAPSHOT;
      case "get_timeline":
        return {
          window: args?.window,
          start_ts_ms: 0,
          end_ts_ms: 1,
          points: [],
          outage_bands: [],
          moments: [],
          percentiles: {
            sample_count: 0,
            p50_ms: null,
            p95_ms: null,
            p99_ms: null,
            avg_loss_pct: 0,
            uptime_pct: 100,
          },
        };
      case "get_incidents":
        return { window: args?.window, incidents: [] };
      case "get_moments":
        return { window: args?.window, moments: [] };
      case "create_moment":
        return {
          moment: {
            id: 1,
            ts_ms: 1766148000000,
            tag: "call_froze",
            note: "test",
            linked_incident_id: null,
            verdict_snapshot_json: "{}",
          },
          snapshot: SAMPLE_SNAPSHOT,
        };
      case "generate_dossier":
        return {
          window: "24h",
          generated_at_ms: 1766148000000,
          redacted: true,
          html: "<html></html>",
          csv: "",
          bundle_json: "{}",
          support_script: "script",
          proration: null,
          ledger_fingerprint: "abc",
        };
      case "verify_ledger":
        return {
          valid: true,
          entries_checked: 3,
          head_hash: "abc",
          first_broken_seq: null,
        };
      case "set_local_probing":
        return undefined;
      default:
        throw new Error(`unexpected command: ${cmd}`);
    }
  });
  const listen = vi.fn(
    async (event: string, handler: (event: { payload: SnapshotResponse }) => void) => {
      listeners.set(event, handler);
      return unlisten;
    },
  );
  const bridge: TauriGlobalBridge = {
    core: { invoke: invoke as TauriGlobalBridge["core"]["invoke"] },
    event: { listen: listen as TauriGlobalBridge["event"]["listen"] },
  };
  return { bridge, invoke, listen, unlisten, listeners };
}

afterEach(() => {
  delete (window as { __TAURI__?: unknown }).__TAURI__;
  vi.restoreAllMocks();
});

describe("tauri-transport", () => {
  it("detects Tauri runtime only when core.invoke and event.listen are present", () => {
    expect(isTauriRuntime()).toBe(false);
    (window as { __TAURI__?: unknown }).__TAURI__ = { core: {} };
    expect(isTauriRuntime()).toBe(false);

    const { bridge } = createMockBridge();
    (window as { __TAURI__?: unknown }).__TAURI__ = bridge;
    expect(isTauriRuntime()).toBe(true);
  });

  it("invokes all 8 LineproofClient commands and respects AbortSignal", async () => {
    const { bridge, invoke } = createMockBridge();
    const client = createTauriClient(bridge);

    expect((await client.getStatus()).online).toBe(true);
    expect((await client.getSnapshot()).node.mode).toBe("desktop");
    expect((await client.getTimeline("7d")).window).toBe("7d");
    expect((await client.getIncidents("24h")).window).toBe("24h");
    expect((await client.getMoments("30d")).window).toBe("30d");
    expect((await client.createMoment({ tag: "call_froze", note: "test" })).moment.id).toBe(1);
    expect(
      (
        await client.generateDossier({
          window: "24h",
          redact: true,
          monthly_fee: null,
          currency: null,
          isp_name: null,
        })
      ).redacted,
    ).toBe(true);
    expect((await client.verifyLedger()).valid).toBe(true);

    expect(invoke).toHaveBeenCalledWith("get_timeline", { window: "7d" });

    const preAborted = new AbortController();
    preAborted.abort();
    await expect(client.getStatus(preAborted.signal)).rejects.toMatchObject({
      name: "AbortError",
    });
  });

  it("delivers live snapshot events and cleans up early-unsubscribe listeners without leaking", async () => {
    const { bridge, unlisten, listeners } = createMockBridge();
    const client = createTauriClient(bridge);

    const received: SnapshotResponse[] = [];
    const states: string[] = [];
    const unsubscribe = client.subscribeSnapshots({
      onSnapshot: (snap) => received.push(snap),
      onConnectionChange: (state) => states.push(state),
    });

    await vi.waitFor(() => {
      expect(received).toHaveLength(1);
    });
    expect(states).toEqual(["connecting", "live"]);

    const liveHandler = listeners.get("lineproof://snapshot");
    expect(liveHandler).toBeDefined();
    liveHandler?.({ payload: { ...SAMPLE_SNAPSHOT, ts_ms: 1766148005000 } });
    expect(received).toHaveLength(2);
    expect(received[1].ts_ms).toBe(1766148005000);

    unsubscribe();
    expect(unlisten).toHaveBeenCalledTimes(1);

    let resolveListen!: (stop: () => void) => void;
    const deferredUnlisten = vi.fn();
    const slowBridge: TauriGlobalBridge = {
      core: bridge.core,
      event: {
        listen: vi.fn(
          () =>
            new Promise<() => void>((resolve) => {
              resolveListen = resolve;
            }),
        ) as TauriGlobalBridge["event"]["listen"],
      },
    };
    const slowReceived: SnapshotResponse[] = [];
    const slowUnsubscribe = createTauriClient(slowBridge).subscribeSnapshots({
      onSnapshot: (snap) => slowReceived.push(snap),
    });
    slowUnsubscribe();
    resolveListen(deferredUnlisten);
    await Promise.resolve();
    await Promise.resolve();
    expect(deferredUnlisten).toHaveBeenCalledTimes(1);
    expect(slowReceived).toHaveLength(0);
  });

  it("auto-selects Tauri transport for local mode and pauses local probing in remote mode", async () => {
    const { bridge, invoke } = createMockBridge();
    (window as { __TAURI__?: unknown }).__TAURI__ = bridge;

    const localClient = createClient({
      mode: "local",
      baseUrl: "",
      bearerToken: "",
      label: "This Device",
    });
    expect(invoke).toHaveBeenCalledWith("set_local_probing", { enabled: true });
    expect((await localClient.getSnapshot()).node.mode).toBe("desktop");

    const fetchSpy = vi
      .spyOn(globalThis, "fetch")
      .mockResolvedValueOnce(
        new Response(JSON.stringify({ error: "unauthorized", code: "unauthorized" }), {
          status: 401,
          headers: { "Content-Type": "application/json" },
        }),
      )
      .mockResolvedValueOnce(
        new Response(JSON.stringify(SAMPLE_SNAPSHOT), {
          status: 200,
          headers: { "Content-Type": "application/json" },
        }),
      );

    const remoteClient = createClient({
      mode: "remote",
      baseUrl: "http://192.168.1.40:7420",
      bearerToken: "bad-token",
      label: "ThinkPad",
    });
    expect(invoke).toHaveBeenCalledWith("set_local_probing", { enabled: false });

    await expect(remoteClient.getSnapshot()).rejects.toMatchObject({ status: 401 });

    const recoveredClient = createClient({
      mode: "remote",
      baseUrl: "http://192.168.1.40:7420",
      bearerToken: "good-token",
      label: "ThinkPad",
    });
    expect((await recoveredClient.getSnapshot()).node.mode).toBe("desktop");
    expect(new Headers(fetchSpy.mock.calls[1][1]?.headers).get("Authorization")).toBe(
      "Bearer good-token",
    );
  });
});
