import { render, screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { ActivityReadiness } from "../components/ActivityReadiness";
import type { SnapshotResponse } from "../types/api";

const SNAPSHOT: SnapshotResponse = {
  ts_ms: 1766148000000,
  online: true,
  fault_domain: "isp_access",
  router_healthy: true,
  verdict_text: "Router is healthy; ISP first hop is dropping packets.",
  chain: [],
  readiness: {
    video_calls: "risky",
    gaming: "disrupted",
    streaming: "smooth",
    browsing: "smooth",
  },
  anycast_ms: 21.4,
  anycast_jitter_ms: 3.2,
  anycast_loss_pct: 1.5,
  anycast_results: [],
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
    uptime_s: 120,
    interface_name: null,
    link_type: "ethernet",
    dns_servers: [],
  },
};

describe("ActivityReadiness", () => {
  it("renders all 4 activity tiles with grades, tick meters, and zero badges", () => {
    const { container } = render(<ActivityReadiness snapshot={SNAPSHOT} />);

    expect(container.querySelectorAll(".lp-badge")).toHaveLength(0);

    const video = screen.getByRole("article", { name: /video calls/i });
    expect(within(video).getByText("Risky")).toBeInTheDocument();
    expect(within(video).getByText(/isp/i)).toBeInTheDocument();
    expect(within(video).getByRole("meter", { name: /video calls quality/i })).toHaveAttribute(
      "aria-valuenow",
      "55",
    );

    const gaming = screen.getByRole("article", { name: /gaming/i });
    expect(within(gaming).getByText("Disrupted")).toBeInTheDocument();
    expect(within(gaming).getByRole("meter", { name: /gaming quality/i })).toHaveAttribute(
      "aria-valuenow",
      "18",
    );

    const streaming = screen.getByRole("article", { name: /streaming/i });
    expect(within(streaming).getByText("Smooth")).toBeInTheDocument();
    expect(within(streaming).getByRole("meter", { name: /streaming quality/i })).toHaveAttribute(
      "aria-valuenow",
      "100",
    );

    const browsing = screen.getByRole("article", { name: /browsing/i });
    expect(within(browsing).getByText("Smooth")).toBeInTheDocument();
  });
});
