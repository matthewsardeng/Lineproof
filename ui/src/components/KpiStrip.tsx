import type { ChainNodeId, ChainNodeStatus, SnapshotResponse, TimelineResponse } from "../types/api";
import { formatMs, formatPct } from "../lib/format";
import { ActivityIcon, GaugeIcon, PathIcon, TrendIcon } from "./Icons";

const CHAIN_ORDER: ChainNodeId[] = ["device", "router", "isp_line", "internet", "dns"];

export interface KpiStripProps {
  snapshot: SnapshotResponse;
  timeline: TimelineResponse | null;
}

function segmentClass(status: ChainNodeStatus): string {
  switch (status) {
    case "healthy":
      return "lp-hop-seg lp-hop-seg-ok";
    case "degraded":
      return "lp-hop-seg lp-hop-seg-warn";
    case "down":
      return "lp-hop-seg lp-hop-seg-danger";
    case "unknown":
      return "lp-hop-seg";
  }
}

/** Asymmetric multi-size editorial KPI band: hero ping, wide checkpoints, two compact metrics. */
export function KpiStrip({ snapshot, timeline }: KpiStripProps) {
  const anycastMs = snapshot.anycast_ms;
  const jitterMs = snapshot.anycast_jitter_ms;
  const lossPct = snapshot.anycast_loss_pct;
  const uptimePct = timeline?.percentiles.uptime_pct ?? (snapshot.online ? 100 : 0);

  const byId = new Map(snapshot.chain.map((node) => [node.id, node]));
  const orderedHops = CHAIN_ORDER.map((id) => ({
    id,
    status: byId.get(id)?.status ?? ("unknown" as ChainNodeStatus),
    label: byId.get(id)?.label ?? id,
  }));
  const healthyCount = snapshot.chain.filter((n) => n.status === "healthy").length;
  const totalLayers = Math.max(5, snapshot.chain.length || 5);
  const downNode = snapshot.chain.find((n) => n.status === "down");
  const degradedNode = snapshot.chain.find((n) => n.status === "degraded");

  const latencyHealth =
    anycastMs === null
      ? { label: "Offline", pct: 6, fillCls: "lp-thin-bar-danger", textCls: "lp-status-danger" }
      : anycastMs <= 40
        ? {
            label: "Fast",
            pct: Math.max(18, Math.round((1 - Math.min(anycastMs, 100) / 140) * 100)),
            fillCls: "lp-thin-bar-ok",
            textCls: "lp-status-ok",
          }
        : anycastMs <= 90
          ? {
              label: "Slow",
              pct: 55,
              fillCls: "lp-thin-bar-warn",
              textCls: "lp-status-warn",
            }
          : {
              label: "High lag",
              pct: 22,
              fillCls: "lp-thin-bar-danger",
              textCls: "lp-status-danger",
            };

  const jitterHealth =
    jitterMs === null
      ? { label: "Measuring", textCls: "lp-status-muted" }
      : jitterMs <= 8
        ? { label: "Steady", textCls: "lp-status-ok" }
        : jitterMs <= 20
          ? { label: "Uneven", textCls: "lp-status-warn" }
          : { label: "Spiky", textCls: "lp-status-danger" };

  const dropLabel = lossPct === 0 ? "No drops" : `${lossPct.toFixed(1)}% dropped`;
  const uptimeHealth =
    uptimePct >= 99.5 && lossPct === 0
      ? { label: dropLabel, textCls: "lp-status-ok" }
      : uptimePct >= 97
        ? { label: dropLabel, textCls: "lp-status-warn" }
        : { label: dropLabel, textCls: "lp-status-danger" };

  const pathHealth = downNode
    ? { label: `${downNode.label} down`, textCls: "lp-status-danger" }
    : degradedNode
      ? { label: `${degradedNode.label} slow`, textCls: "lp-status-warn" }
      : {
          label: snapshot.router_healthy ? "Home & ISP ok" : "Router issue",
          textCls: snapshot.router_healthy ? "lp-status-ok" : "lp-status-danger",
        };

  return (
    <section className="lp-kpi-bento" aria-label="Key connection metrics">
      <article className="lp-kpi-hero" aria-label="Internet ping">
        <div className="flex items-center justify-between gap-2">
          <span className="text-xs font-mono font-semibold uppercase tracking-wider text-ink-3">
            Internet Ping
          </span>
          <span className="lp-icon-tile-dark" aria-hidden="true">
            <GaugeIcon size={15} />
          </span>
        </div>

        <div className="flex flex-col gap-2">
          <div className="flex flex-wrap items-baseline gap-x-3 gap-y-1">
            <data
              className="text-[44px] sm:text-[48px] font-bold leading-none tracking-tight text-ink font-mono tabular-nums whitespace-nowrap"
              data-selectable="true"
            >
              {formatMs(anycastMs)}
            </data>
            <span className={`text-sm font-semibold ${latencyHealth.textCls}`}>
              {latencyHealth.label}
            </span>
          </div>
          <p className="text-xs text-ink-3 m-0 leading-relaxed">
            Global median across reference servers
          </p>
        </div>

        <div className="lp-thin-bar" aria-hidden="true">
          <div
            className={`lp-thin-bar-fill ${latencyHealth.fillCls}`}
            style={{ width: `${latencyHealth.pct}%` }}
          />
        </div>
      </article>

      <article className="lp-kpi-wide" aria-label="Connection checkpoints">
        <div className="flex items-center justify-between gap-2">
          <span className="text-xs font-mono font-semibold uppercase tracking-wider text-ink-3">
            Checkpoints
          </span>
          <span className="lp-icon-tile" aria-hidden="true">
            <PathIcon size={15} />
          </span>
        </div>

        <div className="flex flex-wrap items-baseline justify-between gap-x-3 gap-y-1">
          <data className="text-[32px] font-bold leading-none tracking-tight text-ink font-mono tabular-nums">
            {healthyCount}/{totalLayers}
          </data>
          <span className={`text-sm font-semibold ${pathHealth.textCls}`}>
            {pathHealth.label}
          </span>
        </div>

        <div className="lp-hop-segments" aria-hidden="true">
          {orderedHops.map((hop) => (
            <span key={hop.id} className={segmentClass(hop.status)} />
          ))}
        </div>
      </article>

      <article className="lp-kpi-compact" aria-label="Stability and jitter">
        <div className="flex items-center justify-between gap-2">
          <span className="text-xs font-mono font-semibold uppercase tracking-wider text-ink-3">
            Stability (Jitter)
          </span>
          <span className="lp-icon-tile" aria-hidden="true">
            <ActivityIcon size={15} />
          </span>
        </div>
        <div className="flex flex-wrap items-baseline justify-between gap-2">
          <data
            className="text-[22px] font-bold leading-none tracking-tight text-ink font-mono tabular-nums whitespace-nowrap"
            data-selectable="true"
          >
            {formatMs(jitterMs)}
          </data>
          <span className={`text-xs font-semibold ${jitterHealth.textCls}`}>
            {jitterHealth.label}
          </span>
        </div>
        <span className="text-xs text-ink-3">Variation between checks</span>
      </article>

      <article className="lp-kpi-compact" aria-label="Connection reliability">
        <div className="flex items-center justify-between gap-2">
          <span className="text-xs font-mono font-semibold uppercase tracking-wider text-ink-3">
            Reliability
          </span>
          <span className="lp-icon-tile" aria-hidden="true">
            <TrendIcon size={15} />
          </span>
        </div>
        <div className="flex flex-wrap items-baseline justify-between gap-2">
          <data
            className="text-[22px] font-bold leading-none tracking-tight text-ink font-mono tabular-nums whitespace-nowrap"
            data-selectable="true"
          >
            {formatPct(uptimePct)}
          </data>
          <span className={`text-xs font-mono font-semibold tabular-nums ${uptimeHealth.textCls}`}>
            {uptimeHealth.label}
          </span>
        </div>
        <span className="text-xs text-ink-3">Window uptime</span>
      </article>
    </section>
  );
}
