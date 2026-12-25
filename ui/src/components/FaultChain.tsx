import { useState } from "react";
import type { ChainNode, ChainNodeId, ChainNodeStatus, FaultDomain, SnapshotResponse } from "../types/api";
import {
  formatChainStatus,
  formatFaultDomain,
  formatMs,
} from "../lib/format";
import {
  AlertTriangleIcon,
  CaretDownIcon,
  CaretRightIcon,
  CheckCircleIcon,
  DeviceIcon,
  DnsIcon,
  InternetIcon,
  IspLineIcon,
  RefreshIcon,
  RouterIcon,
  XCircleIcon,
} from "./Icons";

const CHAIN_ORDER: ChainNodeId[] = ["device", "router", "isp_line", "internet", "dns"];

function nodeIcon(id: ChainNodeId) {
  switch (id) {
    case "device":
      return <DeviceIcon size={17} />;
    case "router":
      return <RouterIcon size={17} />;
    case "isp_line":
      return <IspLineIcon size={17} />;
    case "internet":
      return <InternetIcon size={17} />;
    case "dns":
      return <DnsIcon size={17} />;
  }
}

function bubbleClass(status: ChainNodeStatus): string {
  switch (status) {
    case "healthy":
      return "lp-step-bubble lp-step-bubble-ok";
    case "degraded":
      return "lp-step-bubble lp-step-bubble-warn";
    case "down":
      return "lp-step-bubble lp-step-bubble-down";
    case "unknown":
      return "lp-step-bubble";
  }
}

function statusTextClass(status: ChainNodeStatus): string {
  switch (status) {
    case "healthy":
      return "lp-status-inline lp-status-ok";
    case "degraded":
      return "lp-status-inline lp-status-warn";
    case "down":
      return "lp-status-inline lp-status-danger";
    case "unknown":
      return "lp-status-inline lp-status-muted";
  }
}

function faultStatusClass(domain: FaultDomain): string {
  switch (domain) {
    case "healthy":
      return "lp-status-inline lp-status-ok";
    case "dns_resolver":
    case "upstream_backbone":
      return "lp-status-inline lp-status-warn";
    case "local_link":
    case "router":
    case "isp_access":
    case "total_offline":
      return "lp-status-inline lp-status-danger";
  }
}

function faultIcon(domain: FaultDomain) {
  if (domain === "healthy") {
    return <CheckCircleIcon size={15} />;
  }
  if (domain === "dns_resolver" || domain === "upstream_backbone") {
    return <AlertTriangleIcon size={15} />;
  }
  return <XCircleIcon size={15} />;
}

function orderChainNodes(nodes: ChainNode[]): ChainNode[] {
  const byId = new Map<ChainNodeId, ChainNode>();
  for (const node of nodes) {
    byId.set(node.id, node);
  }
  return CHAIN_ORDER.map((id) => {
    const existing = byId.get(id);
    if (existing) {
      return existing;
    }
    return {
      id,
      label:
        id === "device"
          ? "Your Device"
          : id === "router"
            ? "Router"
            : id === "isp_line"
              ? "ISP Line"
              : id === "internet"
                ? "Internet"
                : "DNS",
      status: "unknown",
      endpoint: null,
      rtt_ms: null,
      detail: "waiting for check",
    };
  });
}

function friendlyEndpoint(node: ChainNode): string | null {
  if (!node.endpoint) {
    return null;
  }
  if (node.endpoint.toLowerCase() === "anycast quorum") {
    return "Global servers";
  }
  return node.endpoint;
}

function explainLayer(node: ChainNode, routerHealthy: boolean): { role: string; advice: string } {
  switch (node.id) {
    case "device":
      return {
        role: "Step 1: Your computer's Wi-Fi card or Ethernet port.",
        advice:
          node.status === "healthy"
            ? "Your device's network adapter is connected and sending data normally."
            : "Check your Wi-Fi toggle, Ethernet cable, or airplane mode.",
      };
    case "router":
      return {
        role: "Step 2: Your home Wi-Fi router or gateway box.",
        advice:
          node.status === "healthy"
            ? "Your home router answers fast with zero drops. You do not need to reboot it."
            : "The slowdown starts inside your home. Move closer to Wi-Fi, try Ethernet, or restart your router.",
      };
    case "isp_line":
      return {
        role: "Step 3: The first ISP equipment outside your home modem.",
        advice:
          node.status === "healthy"
            ? "Your ISP's entry line is passing traffic cleanly."
            : routerHealthy
              ? "Your home router is healthy while your ISP line is failing. Click Export ISP report to save proof."
              : "Both your router and ISP line show trouble. Check your home router first.",
      };
    case "internet":
      return {
        role: "Step 4: Independent global servers (1.1.1.1, 8.8.8.8, 9.9.9.9) tested together.",
        advice:
          node.status === "healthy"
            ? "Major internet routes are responding quickly."
            : "Your ISP's wider network is delaying or dropping traffic.",
      };
    case "dns":
      return {
        role: "Step 5: Website lookup (DNS), which turns names like google.com into addresses.",
        advice:
          node.status === "healthy"
            ? "Website name lookups are fast."
            : "Your ISP's DNS is slow, making pages hang before loading. Switching DNS to 1.1.1.1 or 9.9.9.9 helps.",
      };
  }
}

export interface FaultChainProps {
  snapshot: SnapshotResponse | null;
  showVerdict?: boolean;
  showHeader?: boolean;
  offlineError?: string | null;
  onRetry?: () => void;
  onUseFixture?: () => void;
}

/** 5-step connection path with proportional latency bars and clickable plain-English guidance. */
export function FaultChain({
  snapshot,
  showVerdict = true,
  showHeader = true,
  offlineError,
  onRetry,
  onUseFixture,
}: FaultChainProps) {
  const [expandedId, setExpandedId] = useState<ChainNodeId | null>(null);

  if (!snapshot) {
    return (
      <section className="lp-card p-5 flex flex-col justify-between gap-4" aria-label="Connection status">
        <div className="flex flex-col gap-2">
          <span className="lp-status-inline lp-status-danger">
            <XCircleIcon size={15} />
            <span>{offlineError ? "Monitor unreachable" : "Starting up"}</span>
          </span>
          <h1 className="text-xl font-semibold leading-snug text-ink m-0">
            {offlineError ?? "Connecting to Lineproof monitor."}
          </h1>
          <p className="text-sm text-ink-2 m-0 leading-relaxed">
            {offlineError
              ? "Start lineproofd on this computer, connect to another machine in Devices, or explore Sample Data."
              : "Your first live connection check will appear in a second."}
          </p>
        </div>
        {(onRetry || onUseFixture) && (
          <div className="flex flex-wrap gap-2.5">
            {onRetry && (
              <button type="button" className="lp-btn lp-btn-primary pressable" onClick={onRetry}>
                <RefreshIcon size={15} />
                <span>Retry</span>
              </button>
            )}
            {onUseFixture && (
              <button type="button" className="lp-btn pressable" onClick={onUseFixture}>
                <span>Preview Sample Data</span>
              </button>
            )}
          </div>
        )}
      </section>
    );
  }

  const orderedNodes = orderChainNodes(snapshot.chain);
  const firstFaultId = orderedNodes.find((n) => n.status === "down" || n.status === "degraded")?.id ?? null;
  const maxRtt = Math.max(
    40,
    ...orderedNodes.map((n) => (n.rtt_ms !== null && Number.isFinite(n.rtt_ms) ? n.rtt_ms : 0)),
  );

  const sectionClass =
    showVerdict || showHeader
      ? "lp-fault-band flex flex-col gap-3"
      : "lp-fault-embedded flex flex-col gap-2";

  return (
    <section
      className={sectionClass}
      aria-label="Fault verdict and connection path"
    >
      {showVerdict ? (
        <div className="flex flex-col gap-1.5">
          <div className="flex flex-wrap items-center gap-3">
            <span className={faultStatusClass(snapshot.fault_domain)}>
              {faultIcon(snapshot.fault_domain)}
              <span>{formatFaultDomain(snapshot.fault_domain)}</span>
            </span>
            {snapshot.fault_domain !== "healthy" && (
              <span
                className={
                  snapshot.router_healthy
                    ? "lp-status-inline lp-status-ok"
                    : "lp-status-inline lp-status-danger"
                }
              >
                {snapshot.router_healthy ? (
                  <CheckCircleIcon size={14} />
                ) : (
                  <XCircleIcon size={14} />
                )}
                <span>{snapshot.router_healthy ? "Router healthy" : "Router issue"}</span>
              </span>
            )}
          </div>
          <h1 className="text-[20px] font-semibold leading-tight tracking-tight text-ink m-0">
            {snapshot.verdict_text}
          </h1>
        </div>
      ) : showHeader ? (
        <div className="flex items-baseline justify-between gap-2 min-h-[24px]">
          <h2 className="text-[18px] font-extrabold tracking-tight text-ink m-0">5-step connection path</h2>
          <span className="text-xs text-ink-3">Click any step for help</span>
        </div>
      ) : (
        <div className="flex items-center justify-end min-h-[18px]">
          <span className="text-xs text-ink-3">Click any step for help</span>
        </div>
      )}

      <ol className="lp-path-list" aria-label="Connection path">
        {orderedNodes.map((node, index) => {
          const isExpanded = expandedId === node.id;
          const explanation = explainLayer(node, snapshot.router_healthy);
          const endpointText = friendlyEndpoint(node);
          const isCulprit = firstFaultId === node.id;
          const rowClass =
            node.status === "down"
              ? "lp-path-row lp-path-row-down"
              : node.status === "degraded"
                ? "lp-path-row lp-path-row-degraded"
                : "lp-path-row";
          const barPct =
            node.status === "down"
              ? 100
              : node.rtt_ms !== null && Number.isFinite(node.rtt_ms)
                ? Math.max(6, Math.min(100, Math.round((node.rtt_ms / maxRtt) * 100)))
                : 0;
          const barColor =
            node.status === "down"
              ? "#dc2626"
              : node.status === "degraded"
                ? "#d97706"
                : "#16a34a";
          return (
            <li key={node.id} data-node-id={node.id} className={rowClass}>
              {index < orderedNodes.length - 1 && (
                <span className="lp-step-connector" aria-hidden="true" />
              )}
              <button
                type="button"
                className="lp-path-trigger"
                aria-expanded={isExpanded}
                onClick={() => setExpandedId((prev) => (prev === node.id ? null : node.id))}
              >
                <span className={bubbleClass(node.status)} aria-hidden="true">
                  {nodeIcon(node.id)}
                </span>
                <div className="flex flex-col gap-0.5 min-w-0">
                  <div className="flex items-center gap-2 min-w-0">
                    <span className="text-sm font-semibold text-ink truncate">{node.label}</span>
                    {isCulprit && (
                      <span className="text-[11px] font-semibold text-danger shrink-0">
                        Starts here
                      </span>
                    )}
                  </div>
                  <div className="flex items-center gap-x-2 text-xs text-ink-2 min-w-0">
                    {endpointText && (
                      <span className="font-mono text-ink-3 shrink-0" data-selectable="true">
                        {endpointText}
                      </span>
                    )}
                    <span className="truncate">{node.detail}</span>
                  </div>
                </div>
                <div className="lp-hop-bar-track" aria-hidden="true">
                  <div
                    className="lp-hop-bar-fill"
                    style={{ width: `${barPct}%`, backgroundColor: barColor }}
                  />
                </div>
                <div className="flex flex-col items-end gap-0.5 shrink-0">
                  <span className={statusTextClass(node.status)}>
                    {formatChainStatus(node.status)}
                  </span>
                  {node.rtt_ms !== null && (
                    <span
                      className="text-xs font-mono font-semibold text-ink tabular-nums"
                      data-selectable="true"
                    >
                      {formatMs(node.rtt_ms)}
                    </span>
                  )}
                </div>
                <span className="text-ink-3 flex items-center justify-center" aria-hidden="true">
                  {isExpanded ? <CaretDownIcon size={13} /> : <CaretRightIcon size={13} />}
                </span>
              </button>

              {isExpanded && (
                <div className="lp-path-explain">
                  <span>{explanation.role}</span>
                  <span className="text-ink font-medium">{explanation.advice}</span>
                </div>
              )}
            </li>
          );
        })}
      </ol>
    </section>
  );
}
