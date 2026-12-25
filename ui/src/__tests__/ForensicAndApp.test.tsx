import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import App from "../App";
import { Seismograph } from "../components/Seismograph";
import {
  NODE_CONFIG_STORAGE_KEY,
  appendSnapshotToTimeline,
  createHttpClient,
} from "../lib/client";
import type { SnapshotResponse, TimelineResponse } from "../types/api";

const EMPTY_TIMELINE: TimelineResponse = {
  window: "24h",
  start_ts_ms: 1766148000000,
  end_ts_ms: 1766148000000,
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

const POPULATED_TIMELINE: TimelineResponse = {
  window: "24h",
  start_ts_ms: 1766144400000,
  end_ts_ms: 1766148000000,
  points: [
    {
      ts_ms: 1766144400000,
      fault_domain: "healthy",
      gateway_ms: 1.2,
      isp_hop_ms: 9.8,
      anycast_ms: 20.1,
      anycast_jitter_ms: 1.5,
      anycast_loss_pct: 0,
      sys_dns_ms: 22.0,
      direct_dns_ms: 17.5,
    },
    {
      ts_ms: 1766146200000,
      fault_domain: "isp_access",
      gateway_ms: 1.4,
      isp_hop_ms: null,
      anycast_ms: 74.2,
      anycast_jitter_ms: 12.1,
      anycast_loss_pct: 33.3,
      sys_dns_ms: 25.4,
      direct_dns_ms: 18.0,
    },
    {
      ts_ms: 1766148000000,
      fault_domain: "healthy",
      gateway_ms: 1.3,
      isp_hop_ms: 10.2,
      anycast_ms: 21.0,
      anycast_jitter_ms: 2.0,
      anycast_loss_pct: 0,
      sys_dns_ms: 21.8,
      direct_dns_ms: 17.2,
    },
  ],
  outage_bands: [
    {
      incident_id: 7,
      start_ts_ms: 1766145800000,
      end_ts_ms: 1766146600000,
      fault_domain: "isp_access",
      router_healthy: true,
      summary: "Router is healthy; ISP first hop is dropping packets.",
    },
  ],
  moments: [
    {
      id: 3,
      ts_ms: 1766146200000,
      tag: "call_froze",
      note: "Video call stalled for 8 seconds.",
      linked_incident_id: 7,
      verdict_snapshot_json: JSON.stringify({
        fault_domain: "isp_access",
        router_healthy: true,
      }),
    },
  ],
  percentiles: {
    sample_count: 3,
    p50_ms: 21.0,
    p95_ms: 68.9,
    p99_ms: 73.1,
    avg_loss_pct: 11.1,
    uptime_pct: 99.2,
  },
};

afterEach(() => {
  window.localStorage.clear();
  window.history.replaceState({}, "", "/");
  delete document.documentElement.dataset.theme;
  vi.restoreAllMocks();
});

describe("Seismograph", () => {
  it("handles empty timeline cleanly without NaN coordinates", () => {
    render(<Seismograph timeline={EMPTY_TIMELINE} windowRange="24h" onWindowChange={vi.fn()} />);

    expect(screen.getByText(/no probe samples in this window yet/i)).toBeInTheDocument();
  });

  it("renders outage bands and reveals lag-moment detail when a pin is clicked", async () => {
    const user = userEvent.setup();
    const { container } = render(
      <Seismograph timeline={POPULATED_TIMELINE} windowRange="24h" onWindowChange={vi.fn()} />,
    );

    const svg = container.querySelector("svg[data-seismograph='true']");
    expect(svg).not.toBeNull();
    expect(svg?.innerHTML).not.toContain("NaN");
    expect(container.querySelectorAll("rect[data-outage-band='true']")).toHaveLength(1);

    const pinButton = screen.getByRole("button", { name: /call froze/i });
    await user.click(pinButton);

    expect(pinButton).toHaveAttribute("aria-expanded", "true");
    expect(screen.getByText("Video call stalled for 8 seconds.")).toBeInTheDocument();
    expect(screen.getByText(/ISP Line Issue/i)).toBeInTheDocument();
    expect(screen.getByText(/Incident #7/i)).toBeInTheDocument();
  });

  it("supports keyboard arrow inspection readout and handles large point arrays safely", () => {
    const manyPoints = Array.from({ length: 720 }, (_, i) => ({
      ts_ms: 1766144400000 + i * 5000,
      fault_domain: "healthy" as const,
      gateway_ms: 1.4,
      isp_hop_ms: 9.0,
      anycast_ms: i === 719 ? 42.5 : 19.0,
      anycast_jitter_ms: 1.5,
      anycast_loss_pct: 0,
      sys_dns_ms: 21.0,
      direct_dns_ms: 17.0,
    }));
    const { container } = render(
      <Seismograph
        timeline={{
          ...POPULATED_TIMELINE,
          points: manyPoints,
          percentiles: { ...POPULATED_TIMELINE.percentiles, sample_count: 720 },
        }}
        windowRange="1h"
        onWindowChange={vi.fn()}
      />,
    );

    const stage = screen.getByRole("group", { name: /interactive latency timeline/i });
    const readout = container.querySelector('[data-readout="true"]');
    expect(readout).not.toBeNull();
    fireEvent.keyDown(stage, { key: "ArrowRight" });
    expect(within(readout as HTMLElement).getByText(/Inspecting .*42\.5 ms/)).toBeInTheDocument();

    fireEvent.keyDown(stage, { key: "ArrowLeft" });
    expect(within(readout as HTMLElement).getByText(/Inspecting .*19\.0 ms/)).toBeInTheDocument();

    fireEvent.keyDown(stage, { key: "Escape" });
    expect(within(readout as HTMLElement).getByText(/Latest .*42\.5 ms/)).toBeInTheDocument();
  });
  it("frames short live sessions across the full chart width without NaN", () => {
    const startMs = 1766148000000;
    const shortSession: TimelineResponse = {
      ...EMPTY_TIMELINE,
      window: "24h",
      start_ts_ms: startMs - 86_400_000,
      end_ts_ms: startMs,
      points: [
        {
          ts_ms: startMs - 10_000,
          fault_domain: "healthy",
          gateway_ms: 1.4,
          isp_hop_ms: 4.5,
          anycast_ms: 21.0,
          anycast_jitter_ms: 1.2,
          anycast_loss_pct: 0,
          sys_dns_ms: 2.0,
          direct_dns_ms: 8.5,
        },
        {
          ts_ms: startMs - 5_000,
          fault_domain: "healthy",
          gateway_ms: 1.5,
          isp_hop_ms: 5.0,
          anycast_ms: 25.0,
          anycast_jitter_ms: 1.8,
          anycast_loss_pct: 0,
          sys_dns_ms: 2.2,
          direct_dns_ms: 8.1,
        },
        {
          ts_ms: startMs,
          fault_domain: "healthy",
          gateway_ms: 1.2,
          isp_hop_ms: 4.2,
          anycast_ms: 19.5,
          anycast_jitter_ms: 1.5,
          anycast_loss_pct: 0,
          sys_dns_ms: 1.9,
          direct_dns_ms: 7.8,
        },
      ],
      percentiles: { ...EMPTY_TIMELINE.percentiles, sample_count: 3 },
    };

    const { container } = render(
      <Seismograph timeline={shortSession} windowRange="24h" onWindowChange={vi.fn()} />,
    );
    const svg = container.querySelector("svg[data-seismograph='true']");
    expect(svg).not.toBeNull();
    expect(svg?.getAttribute("data-framed")).toBe("session");
    expect(svg?.innerHTML).not.toContain("NaN");
    const paths = Array.from(svg?.querySelectorAll("path") ?? []);
    expect(paths.length).toBeGreaterThanOrEqual(4);
    expect(paths.some((p) => (p.getAttribute("d") ?? "").includes("C"))).toBe(true);
  });

  it("toggles series visibility via plain-English legend buttons without turning off all series", async () => {
    const user = userEvent.setup();
    render(
      <Seismograph timeline={POPULATED_TIMELINE} windowRange="24h" onWindowChange={vi.fn()} />,
    );

    const internetBtn = screen.getByRole("button", { name: /^internet$/i });
    const ispBtn = screen.getByRole("button", { name: /^isp$/i });
    const routerBtn = screen.getByRole("button", { name: /^router$/i });

    expect(internetBtn).toHaveAttribute("aria-pressed", "true");
    expect(ispBtn).toHaveAttribute("aria-pressed", "true");
    expect(routerBtn).toHaveAttribute("aria-pressed", "true");

    await user.click(ispBtn);
    await user.click(routerBtn);
    expect(ispBtn).toHaveAttribute("aria-pressed", "false");
    expect(routerBtn).toHaveAttribute("aria-pressed", "false");

    await user.click(internetBtn);
    expect(internetBtn).toHaveAttribute("aria-pressed", "true");
  });

  it("shows plain-English takeaway, quality zones, and switches between Simple and Compare modes", async () => {
    const user = userEvent.setup();
    const { container } = render(
      <Seismograph timeline={POPULATED_TIMELINE} windowRange="24h" onWindowChange={vi.fn()} />,
    );

    expect(container.querySelector('[data-takeaway="true"]')?.textContent).toMatch(/1 dropout recorded/i);
    expect(container.querySelector('rect[data-zone="fast"]')).not.toBeNull();
    expect(container.querySelector('g[data-live-callout="true"]')).not.toBeNull();

    const simpleBtn = screen.getByRole("button", { name: /^simple$/i });
    const compareBtn = screen.getByRole("button", { name: /^compare$/i });
    expect(compareBtn).toHaveAttribute("aria-pressed", "true");

    await user.click(simpleBtn);
    expect(simpleBtn).toHaveAttribute("aria-pressed", "true");
    expect(container.querySelector("svg[data-seismograph='true']")?.getAttribute("data-mode")).toBe("simple");
    expect(screen.queryByRole("button", { name: /^router$/i })).not.toBeInTheDocument();

    await user.click(compareBtn);
    expect(compareBtn).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByRole("button", { name: /^router$/i })).toBeInTheDocument();
  });
});

describe("App shell, Logs & Proof, Guide, and light-mode lock", () => {
  it("locks light mode, opens Guide, switches between Overview, Logs & Proof, and Devices, and persists remote node config", async () => {
    const user = userEvent.setup();
    window.localStorage.setItem(
      NODE_CONFIG_STORAGE_KEY,
      JSON.stringify({
        mode: "fixture",
        baseUrl: "",
        bearerToken: "",
        label: "Sample Data",
      }),
    );

    render(<App />);

    await waitFor(() => {
      expect(
        screen.getByText("Router is healthy; ISP first hop is dropping packets."),
      ).toBeInTheDocument();
    });

    expect(document.documentElement.dataset.theme).toBe("light");
    expect(
      screen.queryByRole("button", { name: /switch to (dark|light) theme/i }),
    ).not.toBeInTheDocument();
    expect(screen.getByRole("region", { name: /key connection metrics/i })).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /^guide$/i }));
    expect(screen.getByText(/how lineproof works/i)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /got it/i }));

    await user.click(screen.getByRole("button", { name: /^logs & proof$/i }));

    const forensicRegion = screen.getByRole("region", { name: /forensic diagnostics/i });
    expect(within(forensicRegion).getByText("20.5 ms")).toBeInTheDocument();
    expect(within(forensicRegion).getByText("62.4 ms")).toBeInTheDocument();
    expect(within(forensicRegion).getByText("78.8 ms")).toBeInTheDocument();
    expect(within(forensicRegion).getByText(/chain verified/i)).toBeInTheDocument();
    expect(within(forensicRegion).getByText(/24\.5 ms/)).toBeInTheDocument();
    expect(within(forensicRegion).getByText(/17\.8 ms/)).toBeInTheDocument();
    expect(within(forensicRegion).getByText(/\+6\.7 ms/)).toBeInTheDocument();
    expect(within(forensicRegion).getByText("1.1.1.1:443")).toBeInTheDocument();
    expect(within(forensicRegion).getByText("8.8.8.8:443")).toBeInTheDocument();
    expect(within(forensicRegion).getByText("9.9.9.9:443")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /skip to main content/i })).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /^devices$/i }));
    const nodesRegion = screen.getByRole("region", { name: /node connection settings/i });
    await user.click(within(nodesRegion).getByRole("button", { name: /remote node/i }));
    const urlInput = within(nodesRegion).getByLabelText(/node url/i);
    const tokenInput = within(nodesRegion).getByLabelText(/bearer token/i);
    const labelInput = within(nodesRegion).getByLabelText(/node label/i);

    fireEvent.change(labelInput, { target: { value: "ThinkPad Server" } });
    fireEvent.change(urlInput, { target: { value: "ftp://invalid.local" } });
    await user.click(within(nodesRegion).getByRole("button", { name: /save and connect/i }));
    expect(
      within(nodesRegion).getByText(/only http:\/\/ and https:\/\/ urls/i),
    ).toBeInTheDocument();

    fireEvent.change(urlInput, { target: { value: "http://192.168.1.40:7420/" } });
    fireEvent.change(tokenInput, { target: { value: "a".repeat(64) } });

    const savedBefore = window.localStorage.getItem(NODE_CONFIG_STORAGE_KEY);
    expect(savedBefore).toContain("fixture");

    vi.spyOn(globalThis, "fetch").mockRejectedValue(new Error("offline"));
    await user.click(within(nodesRegion).getByRole("button", { name: /save and connect/i }));

    await waitFor(() => {
      const saved = JSON.parse(
        window.localStorage.getItem(NODE_CONFIG_STORAGE_KEY) ?? "{}",
      ) as Record<string, string>;
      expect(saved.mode).toBe("remote");
      expect(saved.baseUrl).toBe("http://192.168.1.40:7420");
      expect(saved.label).toBe("ThinkPad Server");
      expect(saved.bearerToken).toBe("a".repeat(64));
    });
  });

  it("collapses timeline, connection path, and activity readiness on Overview until revealed", async () => {
    const user = userEvent.setup();
    window.localStorage.setItem(
      NODE_CONFIG_STORAGE_KEY,
      JSON.stringify({
        mode: "fixture",
        baseUrl: "",
        bearerToken: "",
        label: "Sample Data",
      }),
    );

    const { container } = render(<App />);

    await waitFor(() => {
      expect(
        screen.getByText("Router is healthy; ISP first hop is dropping packets."),
      ).toBeInTheDocument();
    });

    const chartToggle = screen.getByRole("button", { name: /internet delay over time/i });
    const pathToggle = screen.getByRole("button", { name: /5-step connection path/i });
    const readinessToggle = screen.getByRole("button", { name: /activity readiness/i });

    expect(chartToggle).toHaveAttribute("aria-expanded", "false");
    expect(pathToggle).toHaveAttribute("aria-expanded", "false");
    expect(readinessToggle).toHaveAttribute("aria-expanded", "false");

    expect(within(chartToggle).getByText(/latest/i)).toBeInTheDocument();
    expect(within(pathToggle).getByText(/fault starts at isp line/i)).toBeInTheDocument();
    expect(within(readinessToggle).getByText(/video calls/i)).toBeInTheDocument();

    expect(container.querySelector("svg[data-seismograph='true']")).toBeNull();
    expect(screen.queryByRole("list", { name: /connection path/i })).not.toBeInTheDocument();
    expect(screen.queryByRole("article", { name: /video calls/i })).not.toBeInTheDocument();

    await user.click(chartToggle);
    expect(chartToggle).toHaveAttribute("aria-expanded", "true");
    expect(container.querySelector("svg[data-seismograph='true']")).not.toBeNull();

    await user.click(pathToggle);
    expect(pathToggle).toHaveAttribute("aria-expanded", "true");
    expect(screen.getByRole("list", { name: /connection path/i })).toBeInTheDocument();

    await user.click(readinessToggle);
    expect(readinessToggle).toHaveAttribute("aria-expanded", "true");
    expect(screen.getByRole("article", { name: /video calls/i })).toBeInTheDocument();
  });
});

describe("createHttpClient auth and SSE lifecycle", () => {
  it("sends Bearer token, parses chunked SSE snapshot events, and aborts cleanly", async () => {
    const sampleSnap: SnapshotResponse = {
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
      anycast_ms: 18.2,
      anycast_jitter_ms: 1.4,
      anycast_loss_pct: 0,
      anycast_results: [],
      dns: {
        sys_dns_ms: 15,
        sys_dns_failed: false,
        direct_dns_ms: 14,
        direct_dns_failed: false,
        delta_ms: 1,
      },
      node: {
        mode: "daemon",
        version: "0.1.0",
        uptime_s: 10,
        interface_name: "eth0",
        link_type: "ethernet",
        dns_servers: [],
      },
    };

    let capturedSignal: AbortSignal | undefined;
    const seenHeaders: string[] = [];
    const encoder = new TextEncoder();
    const rawEvent = `event: snapshot\ndata: ${JSON.stringify(sampleSnap)}\n\n`;
    const midpoint = Math.floor(rawEvent.length / 2);

    const mockFetch = vi.fn(async (_input: RequestInfo | URL, init?: RequestInit) => {
      const headers = new Headers(init?.headers);
      seenHeaders.push(headers.get("Authorization") ?? "");
      if (String(_input).includes("/api/v1/stream")) {
        capturedSignal = init?.signal ?? undefined;
        const stream = new ReadableStream<Uint8Array>({
          start(controller) {
            controller.enqueue(encoder.encode(rawEvent.slice(0, midpoint)));
            setTimeout(() => {
              controller.enqueue(encoder.encode(rawEvent.slice(midpoint)));
            }, 5);
          },
        });
        return new Response(stream, {
          status: 200,
          headers: { "Content-Type": "text/event-stream" },
        });
      }
      return new Response(JSON.stringify(sampleSnap), {
        status: 200,
        headers: { "Content-Type": "application/json" },
      });
    });

    const client = createHttpClient({
      baseUrl: "http://192.168.1.40:7420",
      bearerToken: "secret-token-value",
      fetchImpl: mockFetch,
    });

    await client.getSnapshot();
    expect(seenHeaders[0]).toBe("Bearer secret-token-value");

    const received: SnapshotResponse[] = [];
    const unsubscribe = client.subscribeSnapshots({
      onSnapshot: (snap) => received.push(snap),
    });

    await waitFor(() => {
      expect(received).toHaveLength(1);
    });
    expect(received[0].verdict_text).toBe("All layers healthy.");
    expect(seenHeaders[1]).toBe("Bearer secret-token-value");

    unsubscribe();
    expect(capturedSignal?.aborted).toBe(true);
  });

  it("stops retrying immediately on HTTP 401 unauthorized stream responses", async () => {
    vi.useFakeTimers();
    const states: string[] = [];
    const mockFetch = vi.fn(
      async () =>
        new Response(JSON.stringify({ error: "unauthorized", code: "unauthorized" }), {
          status: 401,
          headers: { "Content-Type": "application/json" },
        }),
    );

    const client = createHttpClient({
      baseUrl: "http://192.168.1.40:7420",
      bearerToken: "bad-token",
      fetchImpl: mockFetch,
    });

    const unsubscribe = client.subscribeSnapshots({
      onSnapshot: vi.fn(),
      onConnectionChange: (state) => states.push(state),
    });

    await vi.runAllTimersAsync();
    expect(mockFetch).toHaveBeenCalledTimes(1);
    expect(states).toContain("unauthorized");

    unsubscribe();
    vi.useRealTimers();
  });
});

describe("appendSnapshotToTimeline", () => {
  it("appends new points, deduplicates ts_ms, trims window, and caps at 720 points", () => {
    const baseSnap: SnapshotResponse = {
      ts_ms: POPULATED_TIMELINE.end_ts_ms + 5_000,
      online: true,
      fault_domain: "healthy",
      router_healthy: true,
      verdict_text: "All layers healthy.",
      chain: [
        { id: "device", label: "Your Device", status: "healthy", endpoint: null, rtt_ms: null, detail: "" },
        { id: "router", label: "Router", status: "healthy", endpoint: null, rtt_ms: 1.6, detail: "" },
        { id: "isp_line", label: "ISP Line", status: "healthy", endpoint: null, rtt_ms: 8.4, detail: "" },
        { id: "internet", label: "Internet", status: "healthy", endpoint: null, rtt_ms: 19.2, detail: "" },
        { id: "dns", label: "DNS", status: "healthy", endpoint: null, rtt_ms: 20.0, detail: "" },
      ],
      readiness: {
        video_calls: "smooth",
        gaming: "smooth",
        streaming: "smooth",
        browsing: "smooth",
      },
      anycast_ms: 19.2,
      anycast_jitter_ms: 1.8,
      anycast_loss_pct: 0,
      anycast_results: [],
      dns: {
        sys_dns_ms: 20.0,
        sys_dns_failed: false,
        direct_dns_ms: 15.0,
        direct_dns_failed: false,
        delta_ms: 5.0,
      },
      node: {
        mode: "daemon",
        version: "0.1.0",
        uptime_s: 120,
        interface_name: "eth0",
        link_type: "ethernet",
        dns_servers: [],
      },
    };

    expect(appendSnapshotToTimeline(null, baseSnap)).toBeNull();

    const afterAppend = appendSnapshotToTimeline(POPULATED_TIMELINE, baseSnap);
    expect(afterAppend).not.toBeNull();
    expect(afterAppend?.points).toHaveLength(4);
    expect(afterAppend?.points[3].gateway_ms).toBe(1.6);
    expect(afterAppend?.points[3].isp_hop_ms).toBe(8.4);
    expect(afterAppend?.points[3].anycast_ms).toBe(19.2);
    expect(afterAppend?.percentiles.sample_count).toBe(4);

    const afterDedup = appendSnapshotToTimeline(afterAppend, baseSnap);
    expect(afterDedup?.points).toHaveLength(4);
    expect(afterDedup?.percentiles.sample_count).toBe(4);

    const endMs = 1_766_200_000_000;
    const oneHourMs = 60 * 60 * 1000;
    const fullTimeline: TimelineResponse = {
      ...EMPTY_TIMELINE,
      window: "1h",
      start_ts_ms: endMs - oneHourMs,
      end_ts_ms: endMs,
      points: Array.from({ length: 720 }, (_, i) => ({
        ts_ms: endMs - (720 - i) * 4_000,
        fault_domain: "healthy" as const,
        gateway_ms: 1.2,
        isp_hop_ms: 8.0,
        anycast_ms: 18.0,
        anycast_jitter_ms: 1.0,
        anycast_loss_pct: 0,
        sys_dns_ms: 15.0,
        direct_dns_ms: 14.0,
      })),
      percentiles: { ...EMPTY_TIMELINE.percentiles, sample_count: 720 },
    };
    const afterCap = appendSnapshotToTimeline(fullTimeline, {
      ...baseSnap,
      ts_ms: endMs + 10_000,
    });
    expect(afterCap?.points).toHaveLength(720);
    expect(afterCap?.points[719].ts_ms).toBe(endMs + 10_000);
    expect(afterCap?.percentiles.sample_count).toBe(721);
  });
});
