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
      return <DeviceIcon size={16} />;
    case "router":
      return <RouterIcon size={16} />;
    case "isp_line":
      return <IspLineIcon size={16} />;
    case "internet":
      return <InternetIcon size={16} />;
    case "dns":
      return <DnsIcon size={16} />;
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

function dotClass(status: ChainNodeStatus): string {
  switch (status) {
    case "healthy":
      return "lp-spine-dot";
    case "degraded":
      return "lp-spine-dot lp-spine-dot-degraded";
    case "down":
      return "lp-spine-dot lp-spine-dot-down";
    case "unknown":
      return "lp-spine-dot lp-spine-dot-unknown";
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
      detail: "awaiting probe",
    };
  });
}

function explainLayer(node: ChainNode, routerHealthy: boolean): { role: string; advice: string } {
  switch (node.id) {
    case "device":
      return {
        role: "Your computer's local Wi-Fi or Ethernet network adapter.",
        advice:
          node.status === "healthy"
            ? "Adapter link is active and sending traffic normally."
            : "Check your Wi-Fi connection, Ethernet cable, or airplane mode.",
      };
    case "router":
      return {
        role: "Your home gateway router between this device and your ISP.",
        advice:
          node.status === "healthy"
            ? "Home router responds quickly with no drops. No reboot needed."
            : "Latency or loss begins inside your local network. Move closer to Wi-Fi, test Ethernet, or restart your router.",
      };
    case "isp_line":
      return {
        role: "The first ISP network hop outside your home modem/ONT.",
        advice:
          node.status === "healthy"
            ? "ISP access hop is passing probes cleanly."
            : routerHealthy
              ? "Your home router is healthy while the ISP hop is failing. Use Export proof to report an ISP line fault."
              : "Both router and ISP hop show trouble; stabilize the local router first.",
      };
    case "internet":
      return {
        role: "Multi-provider Anycast quorum (1.1.1.1, 8.8.8.8, 9.9.9.9) measuring real global reachability.",
        advice:
          node.status === "healthy"
            ? "Global Anycast endpoints respond consistently."
            : "Upstream transit or your ISP backbone is dropping or delaying packets.",
      };
    case "dns":
      return {
        role: "Translates site names into IP addresses, comparing your system DNS against a direct resolver.",
        advice:
          node.status === "healthy"
            ? "System DNS matches direct resolver speed."
            : "Your ISP or router DNS is slow. Switching DNS to 1.1.1.1 or 9.9.9.9 often fixes slow page starts.",
      };
  }
}

export interface FaultChainProps {
  snapshot: SnapshotResponse | null;
  showVerdict?: boolean;
  offlineError?: string | null;
  onRetry?: () => void;
  onUseFixture?: () => void;
}

/** Crisp white 5-layer connection path list with clickable plain-English explainability per layer. */
export function FaultChain({
  snapshot,
  showVerdict = true,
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
            <span>{offlineError ? "Node unreachable" : "Waiting for data"}</span>
          </span>
          <h1 className="text-xl font-semibold leading-snug text-ink m-0">
            {offlineError ?? "Connecting to Lineproof probe daemon."}
          </h1>
          <p className="text-sm text-ink-2 m-0 leading-relaxed">
            {offlineError
              ? "Start lineproofd on this machine, switch to a remote node in Nodes, or preview sample data."
              : "The first unprivileged probe sample will appear automatically."}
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
  const linkMeta = snapshot.node.interface_name
    ? `${snapshot.node.interface_name} · ${snapshot.node.link_type}`
    : snapshot.node.link_type !== "unknown"
      ? snapshot.node.link_type
      : null;

  return (
    <section
      className="lp-card p-4 sm:p-5 flex flex-col gap-3"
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
      ) : (
        <div className="flex items-center justify-between gap-2 min-h-[24px]">
          <h2 className="text-[15px] font-semibold text-ink m-0">Connection path</h2>
          {linkMeta && (
            <span className="text-xs font-mono text-ink-3 truncate" data-selectable="true">
              {linkMeta}
            </span>
          )}
        </div>
      )}

      <ol className="lp-path-list" aria-label="Connection path">
        {orderedNodes.map((node) => {
          const isExpanded = expandedId === node.id;
          const explanation = explainLayer(node, snapshot.router_healthy);
          const rowClass =
            node.status === "down"
              ? "lp-path-row lp-path-row-down"
              : node.status === "degraded"
                ? "lp-path-row lp-path-row-degraded"
                : "lp-path-row";
          return (
            <li key={node.id} data-node-id={node.id} className={rowClass}>
              <button
                type="button"
                className="lp-path-trigger"
                aria-expanded={isExpanded}
                onClick={() => setExpandedId((prev) => (prev === node.id ? null : node.id))}
              >
                <span className={dotClass(node.status)} aria-hidden="true" />
                <div className="flex flex-col gap-0.5 min-w-0">
                  <div className="flex items-center gap-2 min-w-0">
                    <span className="text-ink-2 shrink-0">{nodeIcon(node.id)}</span>
                    <span className="text-sm font-semibold text-ink truncate">{node.label}</span>
                  </div>
                  <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5 text-xs text-ink-2 min-w-0">
                    {node.endpoint && (
                      <span className="font-mono text-ink-3 truncate" data-selectable="true">
                        {node.endpoint}
                      </span>
                    )}
                    <span className="truncate">{node.detail}</span>
                  </div>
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
