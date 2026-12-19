import type {
  ApiErrorResponse,
  CreateMomentRequest,
  CreateMomentResponse,
  DossierRequest,
  DossierResponse,
  IncidentsResponse,
  MomentsResponse,
  ProrationSummary,
  SnapshotResponse,
  StatusResponse,
  TimeWindow,
  TimelinePoint,
  TimelineResponse,
  UserMoment,
  VerifyResponse,
} from "../types/api";
import {
  createTauriClient,
  isTauriRuntime,
  setLocalProbingEnabled,
} from "./tauri-transport";

/** Active transport source backing the dashboard. */
export type ConnectionMode = "local" | "remote" | "fixture";

/** Live SSE stream state exposed to the header connection indicator. */
export type StreamConnectionState =
  | "connecting"
  | "live"
  | "reconnecting"
  | "offline"
  | "unauthorized";

/** Persisted node target configuration for local, remote LAN, or fixture mode. */
export interface NodeConfig {
  mode: ConnectionMode;
  baseUrl: string;
  bearerToken: string;
  label: string;
}

/** Callbacks invoked by a snapshot subscription stream. */
export interface StreamHandlers {
  onSnapshot: (snapshot: SnapshotResponse) => void;
  onConnectionChange?: (state: StreamConnectionState) => void;
  onError?: (error: Error) => void;
}

/** Shared client contract implemented by HTTP/SSE and fixture transports. */
export interface LineproofClient {
  getStatus(signal?: AbortSignal): Promise<StatusResponse>;
  getSnapshot(signal?: AbortSignal): Promise<SnapshotResponse>;
  getTimeline(window: TimeWindow, signal?: AbortSignal): Promise<TimelineResponse>;
  getIncidents(window: TimeWindow, signal?: AbortSignal): Promise<IncidentsResponse>;
  getMoments(window: TimeWindow, signal?: AbortSignal): Promise<MomentsResponse>;
  createMoment(req: CreateMomentRequest, signal?: AbortSignal): Promise<CreateMomentResponse>;
  generateDossier(req: DossierRequest, signal?: AbortSignal): Promise<DossierResponse>;
  verifyLedger(signal?: AbortSignal): Promise<VerifyResponse>;
  subscribeSnapshots(handlers: StreamHandlers): () => void;
}

/** Typed error raised for non-2xx HTTP API responses. */
export class ApiClientError extends Error {
  readonly status: number;
  readonly code: string;

  constructor(status: number, code: string, message: string) {
    super(message);
    this.name = "ApiClientError";
    this.status = status;
    this.code = code;
  }
}

export const NODE_CONFIG_STORAGE_KEY = "lineproof.nodeConfig";

export const DEFAULT_NODE_CONFIG: NodeConfig = {
  mode: "local",
  baseUrl: "",
  bearerToken: "",
  label: "This Device",
};

const WINDOW_DURATION_MS: Record<TimeWindow, number> = {
  "1h": 60 * 60 * 1000,
  "24h": 24 * 60 * 60 * 1000,
  "7d": 7 * 24 * 60 * 60 * 1000,
  "30d": 30 * 24 * 60 * 60 * 1000,
};

const MAX_TIMELINE_POINTS = 720;

/** Appends a live snapshot tick into the active timeline while deduplicating, trimming, and bounding length. */
export function appendSnapshotToTimeline(
  timeline: TimelineResponse | null,
  snapshot: SnapshotResponse,
): TimelineResponse | null {
  if (!timeline) {
    return null;
  }
  const existingLast = timeline.points[timeline.points.length - 1];
  if (existingLast && existingLast.ts_ms === snapshot.ts_ms) {
    return timeline;
  }
  if (timeline.points.some((p) => p.ts_ms === snapshot.ts_ms)) {
    return timeline;
  }

  const routerNode = snapshot.chain.find((n) => n.id === "router");
  const ispNode = snapshot.chain.find((n) => n.id === "isp_line");
  const nextPoint: TimelinePoint = {
    ts_ms: snapshot.ts_ms,
    fault_domain: snapshot.fault_domain,
    gateway_ms: routerNode ? routerNode.rtt_ms : null,
    isp_hop_ms: ispNode ? ispNode.rtt_ms : null,
    anycast_ms: snapshot.anycast_ms,
    anycast_jitter_ms: snapshot.anycast_jitter_ms,
    anycast_loss_pct: snapshot.anycast_loss_pct,
    sys_dns_ms: snapshot.dns.sys_dns_ms,
    direct_dns_ms: snapshot.dns.direct_dns_ms,
  };

  const endTsMs = Math.max(timeline.end_ts_ms, snapshot.ts_ms);
  const startTsMs = endTsMs - WINDOW_DURATION_MS[timeline.window];
  const merged = [...timeline.points, nextPoint]
    .filter((p) => p.ts_ms >= startTsMs)
    .sort((a, b) => a.ts_ms - b.ts_ms);
  const bounded =
    merged.length > MAX_TIMELINE_POINTS
      ? merged.slice(merged.length - MAX_TIMELINE_POINTS)
      : merged;

  return {
    ...timeline,
    start_ts_ms: startTsMs,
    end_ts_ms: endTsMs,
    points: bounded,
    percentiles: {
      ...timeline.percentiles,
      sample_count: timeline.percentiles.sample_count + 1,
    },
  };
}

const INITIAL_RETRY_MS = 1000;
const MAX_RETRY_MS = 15000;

/** Validates a node base URL (empty for same-origin or http/https origin without trailing slash). */
export function validateBaseUrl(
  raw: string,
): { ok: true; normalized: string } | { ok: false; error: string } {
  const trimmed = raw.trim();
  if (trimmed === "") {
    return { ok: true, normalized: "" };
  }
  let parsed: URL;
  try {
    parsed = new URL(trimmed);
  } catch {
    return { ok: false, error: "Enter a valid http:// or https:// URL." };
  }
  if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
    return { ok: false, error: "Only http:// and https:// URLs are supported." };
  }
  const normalized = parsed.toString().replace(/\/+$/, "");
  return { ok: true, normalized };
}

/** Loads the persisted node configuration from localStorage, falling back to local mode. */
export function loadNodeConfig(): NodeConfig {
  try {
    const raw = window.localStorage.getItem(NODE_CONFIG_STORAGE_KEY);
    if (!raw) {
      return { ...DEFAULT_NODE_CONFIG };
    }
    const parsed = JSON.parse(raw) as Partial<NodeConfig>;
    const mode: ConnectionMode =
      parsed.mode === "local" || parsed.mode === "remote" || parsed.mode === "fixture"
        ? parsed.mode
        : "local";
    const urlCheck = validateBaseUrl(typeof parsed.baseUrl === "string" ? parsed.baseUrl : "");
    return {
      mode,
      baseUrl: urlCheck.ok ? urlCheck.normalized : "",
      bearerToken: typeof parsed.bearerToken === "string" ? parsed.bearerToken : "",
      label:
        typeof parsed.label === "string" && parsed.label.trim().length > 0
          ? parsed.label.trim()
          : mode === "remote"
            ? "Remote Node"
            : mode === "fixture"
              ? "Sample Data"
              : "This Device",
    };
  } catch {
    return { ...DEFAULT_NODE_CONFIG };
  }
}

/** Persists the active node configuration in localStorage. */
export function saveNodeConfig(config: NodeConfig): void {
  try {
    window.localStorage.setItem(NODE_CONFIG_STORAGE_KEY, JSON.stringify(config));
  } catch {
    // Ignore storage quota or private-mode access errors.
  }
}

interface SseFrame {
  event: string;
  data: string;
}

function parseSseFrames(buffer: string): { frames: SseFrame[]; rest: string } {
  const normalized = buffer.replace(/\r\n/g, "\n");
  const blocks = normalized.split("\n\n");
  const rest = blocks.pop() ?? "";
  const frames: SseFrame[] = [];

  for (const block of blocks) {
    if (block.trim() === "") {
      continue;
    }
    let event = "message";
    const dataLines: string[] = [];
    for (const line of block.split("\n")) {
      if (line.startsWith(":")) {
        continue;
      }
      if (line.startsWith("event:")) {
        event = line.slice("event:".length).trim();
      } else if (line.startsWith("data:")) {
        const value = line.slice("data:".length);
        dataLines.push(value.startsWith(" ") ? value.slice(1) : value);
      }
    }
    if (dataLines.length > 0) {
      frames.push({ event, data: dataLines.join("\n") });
    }
  }

  return { frames, rest };
}

function isAbortError(err: unknown): boolean {
  return err instanceof DOMException
    ? err.name === "AbortError"
    : err instanceof Error && err.name === "AbortError";
}

export interface HttpClientOptions {
  baseUrl: string;
  bearerToken?: string;
  fetchImpl?: typeof fetch;
}

/** Creates an HTTP + streaming-fetch SSE client supporting Bearer auth across LAN nodes. */
export function createHttpClient(options: HttpClientOptions): LineproofClient {
  const baseUrl = options.baseUrl.replace(/\/+$/, "");
  const bearerToken = (options.bearerToken ?? "").trim();
  const fetchImpl = options.fetchImpl ?? globalThis.fetch.bind(globalThis);

  function buildHeaders(extra?: Record<string, string>): Headers {
    const headers = new Headers(extra);
    if (bearerToken.length > 0) {
      headers.set("Authorization", `Bearer ${bearerToken}`);
    }
    return headers;
  }

  async function requestJson<T>(
    path: string,
    init?: RequestInit,
  ): Promise<T> {
    const response = await fetchImpl(`${baseUrl}${path}`, {
      ...init,
      headers: buildHeaders(
        init?.headers instanceof Headers
          ? Object.fromEntries(init.headers.entries())
          : (init?.headers as Record<string, string> | undefined),
      ),
    });

    if (!response.ok) {
      let code = `http_${response.status}`;
      let message = `Request failed (${response.status})`;
      try {
        const errBody = (await response.json()) as Partial<ApiErrorResponse>;
        if (typeof errBody.code === "string") {
          code = errBody.code;
        }
        if (typeof errBody.error === "string") {
          message = errBody.error;
        }
      } catch {
        // Retain fallback HTTP status message when response body is not JSON.
      }
      throw new ApiClientError(response.status, code, message);
    }

    return (await response.json()) as T;
  }

  return {
    getStatus: (signal) => requestJson<StatusResponse>("/api/status", { signal }),
    getSnapshot: (signal) => requestJson<SnapshotResponse>("/api/v1/snapshot", { signal }),
    getTimeline: (window, signal) =>
      requestJson<TimelineResponse>(`/api/v1/timeline?window=${encodeURIComponent(window)}`, {
        signal,
      }),
    getIncidents: (window, signal) =>
      requestJson<IncidentsResponse>(`/api/v1/incidents?window=${encodeURIComponent(window)}`, {
        signal,
      }),
    getMoments: (window, signal) =>
      requestJson<MomentsResponse>(`/api/v1/moments?window=${encodeURIComponent(window)}`, {
        signal,
      }),
    createMoment: (req, signal) =>
      requestJson<CreateMomentResponse>("/api/v1/moments", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(req),
        signal,
      }),
    generateDossier: (req, signal) =>
      requestJson<DossierResponse>("/api/v1/dossier", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(req),
        signal,
      }),
    verifyLedger: (signal) => requestJson<VerifyResponse>("/api/v1/verify", { signal }),
    subscribeSnapshots(handlers) {
      let stopped = false;
      let retryDelayMs = INITIAL_RETRY_MS;
      let activeController: AbortController | null = null;
      let retryTimer: ReturnType<typeof setTimeout> | null = null;

      const scheduleReconnect = () => {
        if (stopped) {
          return;
        }
        handlers.onConnectionChange?.("reconnecting");
        const delay = retryDelayMs;
        retryDelayMs = Math.min(retryDelayMs * 2, MAX_RETRY_MS);
        retryTimer = setTimeout(() => {
          retryTimer = null;
          void connect();
        }, delay);
      };

      const connect = async () => {
        if (stopped) {
          return;
        }
        const controller = new AbortController();
        activeController = controller;
        handlers.onConnectionChange?.(
          retryDelayMs === INITIAL_RETRY_MS ? "connecting" : "reconnecting",
        );

        let reader: ReadableStreamDefaultReader<Uint8Array> | null = null;
        try {
          // Use streaming fetch instead of EventSource so Bearer auth works on LAN nodes.
          const response = await fetchImpl(`${baseUrl}/api/v1/stream`, {
            method: "GET",
            headers: buildHeaders({ Accept: "text/event-stream" }),
            signal: controller.signal,
          });

          if (response.status === 401) {
            stopped = true;
            handlers.onConnectionChange?.("unauthorized");
            handlers.onError?.(
              new ApiClientError(401, "unauthorized", "missing or invalid bearer token"),
            );
            return;
          }

          if (!response.ok || !response.body) {
            throw new ApiClientError(
              response.status,
              `http_${response.status}`,
              `Stream failed (${response.status})`,
            );
          }

          handlers.onConnectionChange?.("live");
          reader = response.body.getReader();
          const decoder = new TextDecoder();
          let buffer = "";

          while (!stopped) {
            const { value, done } = await reader.read();
            if (done) {
              break;
            }
            buffer += decoder.decode(value, { stream: true });
            const parsed = parseSseFrames(buffer);
            buffer = parsed.rest;

            for (const frame of parsed.frames) {
              if (frame.event !== "snapshot") {
                continue;
              }
              try {
                const snap = JSON.parse(frame.data) as SnapshotResponse;
                retryDelayMs = INITIAL_RETRY_MS;
                handlers.onSnapshot(snap);
              } catch (parseErr) {
                handlers.onError?.(
                  parseErr instanceof Error ? parseErr : new Error("Invalid snapshot event"),
                );
              }
            }
          }

          if (!stopped) {
            scheduleReconnect();
          }
        } catch (err) {
          if (stopped || isAbortError(err)) {
            return;
          }
          handlers.onError?.(err instanceof Error ? err : new Error("Stream connection error"));
          handlers.onConnectionChange?.("offline");
          scheduleReconnect();
        } finally {
          if (reader) {
            try {
              await reader.cancel();
            } catch {
              // Ignore cancel errors on already-closed streams.
            }
          }
          if (activeController === controller) {
            activeController = null;
          }
        }
      };

      void connect();

      return () => {
        stopped = true;
        if (retryTimer !== null) {
          clearTimeout(retryTimer);
          retryTimer = null;
        }
        if (activeController) {
          activeController.abort();
          activeController = null;
        }
      };
    },
  };
}

function buildFixturePoints(endTsMs: number, window: TimeWindow): TimelinePoint[] {
  const count = 24;
  const spanMs = WINDOW_DURATION_MS[window];
  const stepMs = Math.floor(spanMs / (count - 1));
  const points: TimelinePoint[] = [];

  for (let i = 0; i < count; i += 1) {
    const tsMs = endTsMs - (count - 1 - i) * stepMs;
    const isIspDrop = i >= 17 && i <= 19;
    const isSpike = i === 10 || i === 11;
    const gatewayMs = 1.2 + ((i * 3) % 5) * 0.1;
    const anycastMs = isIspDrop ? 62.4 + (i - 17) * 8.2 : isSpike ? 41.5 : 19.2 + ((i * 5) % 7) * 0.8;

    points.push({
      ts_ms: tsMs,
      fault_domain: isIspDrop ? "isp_access" : isSpike ? "upstream_backbone" : "healthy",
      gateway_ms: Number(gatewayMs.toFixed(1)),
      isp_hop_ms: isIspDrop ? null : Number((9.4 + (i % 4) * 0.7).toFixed(1)),
      anycast_ms: Number(anycastMs.toFixed(1)),
      anycast_jitter_ms: Number((isIspDrop ? 9.8 : 2.1 + (i % 3) * 0.5).toFixed(1)),
      anycast_loss_pct: isIspDrop ? 33.3 : isSpike ? 10.0 : 0.0,
      sys_dns_ms: Number((20.5 + (i % 5) * 1.4).toFixed(1)),
      direct_dns_ms: Number((16.8 + (i % 4) * 0.6).toFixed(1)),
    });
  }

  return points;
}

function escapeHtmlText(value: string): string {
  return value
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

const FIXTURE_HEAD_HASH = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

/** Creates a deterministic in-memory client mirroring frozen API v1 fixture payloads. */
export function createFixtureClient(): LineproofClient {
  const baseTsMs = 1766148000000;
  let nextMomentId = 4;

  const baseSnapshot: SnapshotResponse = {
    ts_ms: baseTsMs,
    online: true,
    fault_domain: "isp_access",
    router_healthy: true,
    verdict_text: "Router is healthy; ISP first hop is dropping packets.",
    chain: [
      {
        id: "device",
        label: "Your Device",
        status: "healthy",
        endpoint: "wlp62s0",
        rtt_ms: null,
        detail: "wifi link active",
      },
      {
        id: "router",
        label: "Router",
        status: "healthy",
        endpoint: "192.168.1.1",
        rtt_ms: 1.4,
        detail: "1.4 ms RTT",
      },
      {
        id: "isp_line",
        label: "ISP Line",
        status: "down",
        endpoint: "10.56.0.1",
        rtt_ms: null,
        detail: "ISP hop dropping probes",
      },
      {
        id: "internet",
        label: "Internet",
        status: "healthy",
        endpoint: "anycast quorum",
        rtt_ms: 21.4,
        detail: "21.4 ms avg, 0.0% loss",
      },
      {
        id: "dns",
        label: "DNS",
        status: "healthy",
        endpoint: "192.168.1.1",
        rtt_ms: 24.5,
        detail: "sys 24.5 ms vs direct 17.8 ms",
      },
    ],
    readiness: {
      video_calls: "risky",
      gaming: "risky",
      streaming: "smooth",
      browsing: "smooth",
    },
    anycast_ms: 21.4,
    anycast_jitter_ms: 3.2,
    anycast_loss_pct: 0.0,
    anycast_results: [
      { target: "1.1.1.1:443", rtt_ms: 19.2, reachable: true },
      { target: "8.8.8.8:443", rtt_ms: 21.5, reachable: true },
      { target: "9.9.9.9:443", rtt_ms: 23.5, reachable: true },
    ],
    dns: {
      sys_dns_ms: 24.5,
      sys_dns_failed: false,
      direct_dns_ms: 17.8,
      direct_dns_failed: false,
      delta_ms: 6.7,
    },
    node: {
      mode: "daemon",
      version: "0.1.0",
      uptime_s: 86400,
      interface_name: "wlp62s0",
      link_type: "wifi",
      dns_servers: ["127.0.0.53", "192.168.1.1"],
    },
  };

  const incidents = [
    {
      id: 7,
      start_ts_ms: baseTsMs - 22 * 60 * 1000,
      end_ts_ms: baseTsMs - 10 * 60 * 1000,
      duration_s: 720,
      fault_domain: "isp_access" as const,
      peak_loss_pct: 33.3,
      peak_rtt_ms: 182.4,
      router_healthy: true,
      summary: "Router is healthy; ISP first hop is dropping packets.",
    },
    {
      id: 6,
      start_ts_ms: baseTsMs - 55 * 60 * 1000,
      end_ts_ms: baseTsMs - 49 * 60 * 1000,
      duration_s: 360,
      fault_domain: "upstream_backbone" as const,
      peak_loss_pct: 10.0,
      peak_rtt_ms: 41.5,
      router_healthy: true,
      summary: "Brief latency spike on upstream anycast quorum.",
    },
  ];

  const moments: UserMoment[] = [
    {
      id: 3,
      ts_ms: baseTsMs - 16 * 60 * 1000,
      tag: "call_froze",
      note: "Video call stalled for 8 seconds.",
      linked_incident_id: 7,
      verdict_snapshot_json: JSON.stringify({
        fault_domain: "isp_access",
        router_healthy: true,
      }),
    },
  ];

  return {
    async getStatus() {
      return {
        online: true,
        fault_domain: "isp_access",
        avg_rtt_ms: 21.4,
        loss_1h_pct: 1.2,
        outages_24h: incidents.length,
      };
    },
    async getSnapshot() {
      return {
        ...baseSnapshot,
        chain: baseSnapshot.chain.map((node) => ({ ...node })),
        readiness: { ...baseSnapshot.readiness },
        anycast_results: baseSnapshot.anycast_results.map((r) => ({ ...r })),
        dns: { ...baseSnapshot.dns },
        node: { ...baseSnapshot.node, dns_servers: [...baseSnapshot.node.dns_servers] },
      };
    },
    async getTimeline(window) {
      const points = buildFixturePoints(baseTsMs, window);
      const startTsMs = baseTsMs - WINDOW_DURATION_MS[window];
      return {
        window,
        start_ts_ms: startTsMs,
        end_ts_ms: baseTsMs,
        points,
        outage_bands: incidents.map((inc) => ({
          incident_id: inc.id,
          start_ts_ms: inc.start_ts_ms,
          end_ts_ms: inc.end_ts_ms,
          fault_domain: inc.fault_domain,
          router_healthy: inc.router_healthy,
          summary: inc.summary,
        })),
        moments: moments.map((m) => ({ ...m })),
        percentiles: {
          sample_count: points.length,
          p50_ms: 20.5,
          p95_ms: 62.4,
          p99_ms: 78.8,
          avg_loss_pct: 1.2,
          uptime_pct: 99.2,
        },
      };
    },
    async getIncidents(window) {
      return {
        window,
        incidents: incidents.map((inc) => ({ ...inc })),
      };
    },
    async getMoments(window) {
      return {
        window,
        moments: moments.map((m) => ({ ...m })),
      };
    },
    async createMoment(req) {
      const moment: UserMoment = {
        id: nextMomentId++,
        ts_ms: Date.now(),
        tag: req.tag,
        note: req.note,
        linked_incident_id: 7,
        verdict_snapshot_json: JSON.stringify({
          fault_domain: baseSnapshot.fault_domain,
          router_healthy: baseSnapshot.router_healthy,
        }),
      };
      moments.push(moment);
      return {
        moment: { ...moment },
        snapshot: await this.getSnapshot(),
      };
    },
    async generateDossier(req) {
      const routerAddr = req.redact ? "[REDACTED-IP]" : "192.168.1.1";
      const ispHop = req.redact ? "[REDACTED-IP]" : "10.56.0.1";
      const iface = req.redact ? "[REDACTED-IFACE]" : "wlp62s0";
      const ispLabel = req.isp_name?.trim() || "your ISP";
      const totalDowntimeS = incidents.reduce((sum, inc) => sum + inc.duration_s, 0);
      const ispDowntimeS = incidents
        .filter((inc) => inc.fault_domain === "isp_access")
        .reduce((sum, inc) => sum + inc.duration_s, 0);
      const ispDowntimeHours = Number((ispDowntimeS / 3600).toFixed(2));

      let proration: ProrationSummary | null = null;
      if (req.monthly_fee !== null && Number.isFinite(req.monthly_fee) && req.monthly_fee >= 0) {
        const billingDays = 30;
        const estimatedCredit = Number(
          ((req.monthly_fee / (billingDays * 24)) * ispDowntimeHours).toFixed(2),
        );
        proration = {
          monthly_fee: req.monthly_fee,
          currency: req.currency?.trim() || "USD",
          billing_days: billingDays,
          total_downtime_s: totalDowntimeS,
          isp_downtime_s: ispDowntimeS,
          isp_downtime_hours: ispDowntimeHours,
          estimated_credit: estimatedCredit,
        };
      }

      const creditLine = proration
        ? `\nEstimated prorated credit for ${ispDowntimeHours.toFixed(2)}h ISP-side downtime: ${proration.currency} ${proration.estimated_credit.toFixed(2)}.`
        : "";
      const supportScript =
        `Hello ${ispLabel} support,\n` +
        `Lineproof verified router ${routerAddr} on ${iface} stayed healthy (1.4 ms RTT) while ISP first hop ${ispHop} dropped probes (peak 33.3% loss) over the ${req.window} window.\n` +
        `Ledger fingerprint: ${FIXTURE_HEAD_HASH}.${creditLine}`;

      const safeScriptHtml = escapeHtmlText(supportScript).replace(/\n/g, "<br/>");
      return {
        window: req.window,
        generated_at_ms: baseTsMs,
        redacted: req.redact,
        html: `<!doctype html><html lang="en"><head><meta charset="utf-8"/><title>Lineproof Dossier</title></head><body><main class="page"><h1>Lineproof Accountability Dossier</h1><p>Window: ${escapeHtmlText(req.window)} | Redacted: ${req.redact ? "Yes" : "No"}</p><pre>${safeScriptHtml}</pre></main></body></html>`,
        csv:
          "ts_ms,fault_domain,gateway_ms,isp_hop_ms,anycast_ms\n" +
          `${baseTsMs},isp_access,1.4,,21.4\n`,
        bundle_json: JSON.stringify(
          {
            window: req.window,
            redacted: req.redact,
            head_hash: FIXTURE_HEAD_HASH,
            router: routerAddr,
            isp_hop: ispHop,
            incidents,
          },
          null,
          2,
        ),
        support_script: supportScript,
        proration,
        ledger_fingerprint: FIXTURE_HEAD_HASH,
      };
    },
    async verifyLedger() {
      return {
        valid: true,
        entries_checked: 12,
        head_hash: FIXTURE_HEAD_HASH,
        first_broken_seq: null,
      };
    },
    subscribeSnapshots(handlers) {
      handlers.onConnectionChange?.("live");
      const timer = setTimeout(() => {
        handlers.onSnapshot({
          ...baseSnapshot,
          chain: baseSnapshot.chain.map((n) => ({ ...n })),
          readiness: { ...baseSnapshot.readiness },
        });
      }, 0);
      return () => {
        clearTimeout(timer);
      };
    },
  };
}

/** Instantiates the appropriate Lineproof client for a given node configuration. */
export function createClient(config: NodeConfig, fetchImpl?: typeof fetch): LineproofClient {
  const inTauri = !fetchImpl && isTauriRuntime();
  if (inTauri) {
    if (config.mode === "local") {
      setLocalProbingEnabled(true);
      return createTauriClient();
    }
    setLocalProbingEnabled(false);
  }
  if (config.mode === "fixture") {
    return createFixtureClient();
  }
  return createHttpClient({
    baseUrl: config.mode === "remote" ? config.baseUrl : "",
    bearerToken: config.mode === "remote" ? config.bearerToken : "",
    fetchImpl,
  });
}
