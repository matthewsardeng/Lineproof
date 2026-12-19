import type { ChainNode, ChainNodeId, ChainNodeStatus, FaultDomain, SnapshotResponse } from "../types/api";
import {
  formatChainStatus,
  formatClockTimeWithSeconds,
  formatFaultDomain,
  formatMs,
} from "../lib/format";
import {
  AlertTriangleIcon,
  CheckCircleIcon,
  DeviceIcon,
  DnsIcon,
  HelpCircleIcon,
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
      return <DeviceIcon size={18} />;
    case "router":
      return <RouterIcon size={18} />;
    case "isp_line":
      return <IspLineIcon size={18} />;
    case "internet":
      return <InternetIcon size={18} />;
    case "dns":
      return <DnsIcon size={18} />;
  }
}

function statusBadgeClass(status: ChainNodeStatus): string {
  switch (status) {
    case "healthy":
      return "lp-badge lp-badge-success";
    case "degraded":
      return "lp-badge lp-badge-warn";
    case "down":
      return "lp-badge lp-badge-danger";
    case "unknown":
      return "lp-badge";
  }
}

function statusIcon(status: ChainNodeStatus) {
  switch (status) {
    case "healthy":
      return <CheckCircleIcon size={14} />;
    case "degraded":
      return <AlertTriangleIcon size={14} />;
    case "down":
      return <XCircleIcon size={14} />;
    case "unknown":
      return <HelpCircleIcon size={14} />;
  }
}

function faultBadgeClass(domain: FaultDomain): string {
  switch (domain) {
    case "healthy":
      return "lp-badge lp-badge-success";
    case "dns_resolver":
    case "upstream_backbone":
      return "lp-badge lp-badge-warn";
    case "local_link":
    case "router":
    case "isp_access":
    case "total_offline":
      return "lp-badge lp-badge-danger";
  }
}

function faultIcon(domain: FaultDomain) {
  if (domain === "healthy") {
    return <CheckCircleIcon size={14} />;
  }
  if (domain === "dns_resolver" || domain === "upstream_backbone") {
    return <AlertTriangleIcon size={14} />;
  }
  return <XCircleIcon size={14} />;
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

export interface FaultChainProps {
  snapshot: SnapshotResponse | null;
  offlineError?: string | null;
  onRetry?: () => void;
  onUseFixture?: () => void;
}

/** Displays the plain-English fault verdict banner and 5-layer attribution strip. */
export function FaultChain({
  snapshot,
  offlineError,
  onRetry,
  onUseFixture,
}: FaultChainProps) {
  if (!snapshot) {
    return (
      <section className="lp-surface p-5" aria-label="Connection status">
        <div className="flex flex-col gap-4">
          <div className="flex flex-wrap items-center gap-2">
            <span className="lp-badge lp-badge-danger">
              <XCircleIcon size={14} />
              <span>{offlineError ? "Node unreachable" : "Waiting for data"}</span>
            </span>
          </div>
          <h1 className="text-xl font-semibold leading-snug text-ink m-0">
            {offlineError ?? "Connecting to Lineproof probe daemon."}
          </h1>
          <p className="text-sm text-ink-muted m-0">
            {offlineError
              ? "Start lineproofd on this machine, switch to a remote node in Forensic view, or preview realistic sample data."
              : "The first unprivileged probe tick will appear here automatically."}
          </p>
          {(onRetry || onUseFixture) && (
            <div className="flex flex-wrap gap-3">
              {onRetry && (
                <button
                  type="button"
                  className="lp-btn lp-btn-ink pressable"
                  onClick={onRetry}
                >
                  <RefreshIcon size={16} />
                  <span>Retry</span>
                </button>
              )}
              {onUseFixture && (
                <button
                  type="button"
                  className="lp-btn pressable"
                  onClick={onUseFixture}
                >
                  <span>Preview Sample Data</span>
                </button>
              )}
            </div>
          )}
        </div>
      </section>
    );
  }

  const orderedNodes = orderChainNodes(snapshot.chain);

  return (
    <section className="lp-surface p-5" aria-label="Fault verdict and connection path">
      <div className="flex flex-col gap-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex flex-wrap items-center gap-2">
            <span className={faultBadgeClass(snapshot.fault_domain)}>
              {faultIcon(snapshot.fault_domain)}
              <span>{formatFaultDomain(snapshot.fault_domain)}</span>
            </span>
            <span
              className={
                snapshot.router_healthy
                  ? "lp-badge lp-badge-success"
                  : "lp-badge lp-badge-danger"
              }
            >
              {snapshot.router_healthy ? (
                <CheckCircleIcon size={14} />
              ) : (
                <XCircleIcon size={14} />
              )}
              <span>{snapshot.router_healthy ? "Router healthy" : "Router issue"}</span>
            </span>
          </div>
          <div className="flex flex-wrap items-center gap-3 text-xs text-ink-muted tabular-nums">
            <span>Anycast {formatMs(snapshot.anycast_ms)}</span>
            <span>Jitter {formatMs(snapshot.anycast_jitter_ms)}</span>
            <span>Loss {snapshot.anycast_loss_pct.toFixed(1)}%</span>
            <span>Updated {formatClockTimeWithSeconds(snapshot.ts_ms)}</span>
          </div>
        </div>

        <h1 className="text-2xl font-semibold leading-tight text-ink m-0">
          {snapshot.verdict_text}
        </h1>

        <ol className="lp-chain-strip m-0 p-0 list-none" aria-label="Connection path">
          {orderedNodes.map((node, idx) => {
            const stateClass =
              node.status === "down"
                ? " lp-chain-node-down"
                : node.status === "degraded"
                  ? " lp-chain-node-degraded"
                  : "";
            return (
              <li
                key={node.id}
                data-node-id={node.id}
                className={`lp-chain-node${stateClass}`}
              >
                <div className="flex items-center justify-between gap-2">
                  <span className="inline-flex items-center gap-2 text-sm font-semibold text-ink min-w-0">
                    <span className="text-ink-muted shrink-0">{nodeIcon(node.id)}</span>
                    <span className="truncate">{node.label}</span>
                  </span>
                  <span
                    className="text-xs font-mono text-ink-muted tabular-nums shrink-0"
                    aria-hidden="true"
                  >
                    0{idx + 1}
                  </span>
                </div>
                <div className="flex flex-wrap items-center gap-2">
                  <span className={statusBadgeClass(node.status)}>
                    {statusIcon(node.status)}
                    <span>{formatChainStatus(node.status)}</span>
                  </span>
                  {node.rtt_ms !== null && (
                    <span className="text-xs font-medium text-ink tabular-nums">
                      {formatMs(node.rtt_ms)}
                    </span>
                  )}
                </div>
                <div className="flex flex-col gap-0.5 min-w-0">
                  {node.endpoint && (
                    <span className="text-xs font-mono text-ink-muted truncate">
                      {node.endpoint}
                    </span>
                  )}
                  <span className="text-xs text-ink-muted">{node.detail}</span>
                </div>
              </li>
            );
          })}
        </ol>
      </div>
    </section>
  );
}
