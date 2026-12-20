import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { FaultChain } from "../components/FaultChain";
import type { SnapshotResponse } from "../types/api";

const ISP_FAULT_SNAPSHOT: SnapshotResponse = {
  ts_ms: 1766148000000,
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
    uptime_s: 86400,
    interface_name: "wlp62s0",
    link_type: "wifi",
    dns_servers: ["192.168.1.1"],
  },
};

describe("FaultChain", () => {
  it("renders all 5 layers in order with non-color status labels and verdict", () => {
    render(<FaultChain snapshot={ISP_FAULT_SNAPSHOT} />);

    expect(
      screen.getByText("Router is healthy; ISP first hop is dropping packets."),
    ).toBeInTheDocument();
    expect(screen.getByText("ISP Line Issue")).toBeInTheDocument();
    expect(screen.getByText("Router healthy")).toBeInTheDocument();

    const list = screen.getByRole("list", { name: /connection path/i });
    const items = within(list).getAllByRole("listitem");
    expect(items).toHaveLength(5);

    const labels = items.map((item) => item.getAttribute("data-node-id"));
    expect(labels).toEqual(["device", "router", "isp_line", "internet", "dns"]);

    expect(within(items[1]).getByText("Router")).toBeInTheDocument();
    expect(within(items[1]).getByText("Healthy")).toBeInTheDocument();
    expect(within(items[1]).getByText("1.4 ms")).toBeInTheDocument();

    expect(within(items[2]).getByText("ISP Line")).toBeInTheDocument();
    expect(within(items[2]).getByText("Down")).toBeInTheDocument();
  });

  it("expands a layer row on click to explain what the layer does and what action to take", async () => {
    const user = userEvent.setup();
    render(<FaultChain snapshot={ISP_FAULT_SNAPSHOT} showVerdict={false} />);

    const ispButton = screen.getByRole("button", { name: /isp line/i });
    expect(ispButton).toHaveAttribute("aria-expanded", "false");
    await user.click(ispButton);
    expect(ispButton).toHaveAttribute("aria-expanded", "true");
    expect(screen.getByText(/use export proof to report an isp line fault/i)).toBeInTheDocument();
  });

  it("renders offline state with retry and sample data actions", async () => {
    const user = userEvent.setup();
    const onRetry = vi.fn();
    const onUseFixture = vi.fn();

    render(
      <FaultChain
        snapshot={null}
        offlineError="Could not reach local daemon at 127.0.0.1:7420."
        onRetry={onRetry}
        onUseFixture={onUseFixture}
      />,
    );

    expect(screen.getByText(/Could not reach local daemon/i)).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /retry/i }));
    expect(onRetry).toHaveBeenCalledTimes(1);

    await user.click(screen.getByRole("button", { name: /preview sample data/i }));
    expect(onUseFixture).toHaveBeenCalledTimes(1);
  });
});
