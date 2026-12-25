import type { SnapshotResponse, TimelineResponse } from "../types/api";
import { formatMs, formatPct } from "../lib/format";
import { ActivityIcon, GaugeIcon, PathIcon, TrendIcon } from "./Icons";

const TOTAL_TICKS = 20;

export interface KpiStripProps {
  snapshot: SnapshotResponse;
  timeline: TimelineResponse | null;
}

function clampTicks(ratio: number): number {
  return Math.max(2, Math.min(TOTAL_TICKS, Math.round(ratio * TOTAL_TICKS)));
}

function renderTicks(filled: number, filledClass: string, emptyClass: string) {
  return Array.from({ length: TOTAL_TICKS }, (_, idx) => (
    <span
      key={idx}
      className={idx < filled ? filledClass : emptyClass}
      aria-hidden="true"
    />
  ));
}

/** 4-card plain-English KPI strip: jet-black Internet Ping hero + 3 white vertical-tick cards. */
export function KpiStrip({ snapshot, timeline }: KpiStripProps) {
  const anycastMs = snapshot.anycast_ms;
  const jitterMs = snapshot.anycast_jitter_ms;
  const lossPct = snapshot.anycast_loss_pct;
  const uptimePct = timeline?.percentiles.uptime_pct ?? (snapshot.online ? 100 : 0);

  const healthyCount = snapshot.chain.filter((n) => n.status === "healthy").length;
  const totalLayers = Math.max(5, snapshot.chain.length || 5);
  const downNode = snapshot.chain.find((n) => n.status === "down");
  const degradedNode = snapshot.chain.find((n) => n.status === "degraded");

  const latencyHealth =
    anycastMs === null
      ? { label: "Offline", ticks: 2, cls: "lp-tick-danger", textCls: "lp-status-danger" }
      : anycastMs <= 40
        ? {
            label: "Fast",
            ticks: clampTicks(1 - Math.min(anycastMs, 100) / 140),
            cls: "lp-tick-emerald",
            textCls: "lp-status-ok",
          }
        : anycastMs <= 90
          ? {
              label: "Slow",
              ticks: clampTicks(0.55),
              cls: "lp-tick-warn",
              textCls: "lp-status-warn",
            }
          : {
              label: "High lag",
              ticks: 4,
              cls: "lp-tick-danger",
              textCls: "lp-status-danger",
            };

  const jitterHealth =
    jitterMs === null
      ? { label: "Measuring", ticks: 2, cls: "lp-tick-warn", textCls: "lp-status-muted" }
      : jitterMs <= 8
        ? {
            label: "Steady",
            ticks: clampTicks(1 - jitterMs / 25),
            cls: "lp-tick-emerald",
            textCls: "lp-status-ok",
          }
        : jitterMs <= 20
          ? { label: "Uneven", ticks: 11, cls: "lp-tick-warn", textCls: "lp-status-warn" }
          : { label: "Spiky", ticks: 5, cls: "lp-tick-danger", textCls: "lp-status-danger" };

  const dropLabel = lossPct === 0 ? "No drops" : `${lossPct.toFixed(1)}% dropped`;
  const uptimeHealth =
    uptimePct >= 99.5 && lossPct === 0
      ? {
          label: dropLabel,
          ticks: clampTicks(uptimePct / 100),
          cls: "lp-tick-emerald",
          textCls: "lp-status-ok",
        }
      : uptimePct >= 97
        ? {
            label: dropLabel,
            ticks: clampTicks((uptimePct - 90) / 10),
            cls: "lp-tick-warn",
            textCls: "lp-status-warn",
          }
        : {
            label: dropLabel,
            ticks: 5,
            cls: "lp-tick-danger",
            textCls: "lp-status-danger",
          };

  const pathHealth = downNode
    ? {
        label: `${downNode.label} down`,
        ticks: Math.max(4, Math.round((healthyCount / totalLayers) * TOTAL_TICKS)),
        cls: "lp-tick-danger",
        textCls: "lp-status-danger",
      }
    : degradedNode
      ? {
          label: `${degradedNode.label} slow`,
          ticks: Math.max(8, Math.round((healthyCount / totalLayers) * TOTAL_TICKS)),
          cls: "lp-tick-warn",
          textCls: "lp-status-warn",
        }
      : {
          label: snapshot.router_healthy ? "Home & ISP ok" : "Router issue",
          ticks: TOTAL_TICKS,
          cls: "lp-tick-emerald",
          textCls: "lp-status-ok",
        };

  return (
    <section className="lp-kpi-grid" aria-label="Key connection metrics">
      <article className="lp-kpi-card" aria-label="Internet ping">
        <div className="flex items-center justify-between gap-2">
          <span className="text-xs font-mono font-semibold uppercase tracking-wider text-ink-3">
            Internet Ping
          </span>
          <span className="lp-icon-tile-dark">
            <GaugeIcon size={15} />
          </span>
        </div>
        <div className="flex items-baseline justify-between gap-2">
          <data
            className="text-[28px] font-bold leading-none tracking-tight text-ink font-mono tabular-nums whitespace-nowrap"
            data-selectable="true"
          >
            {formatMs(anycastMs)}
          </data>
          <span className={`text-xs font-semibold truncate ${latencyHealth.textCls}`}>
            {latencyHealth.label}
          </span>
        </div>
        <div className="lp-tick-meter" aria-hidden="true">
          {renderTicks(latencyHealth.ticks, `lp-tick ${latencyHealth.cls}`, "lp-tick")}
        </div>
      </article>

      <article className="lp-kpi-card" aria-label="Stability and jitter">
        <div className="flex items-center justify-between gap-2">
          <span className="text-xs font-mono font-semibold uppercase tracking-wider text-ink-3">
            Stability (Jitter)
          </span>
          <span className="lp-icon-tile">
            <ActivityIcon size={15} />
          </span>
        </div>
        <div className="flex items-baseline justify-between gap-2">
          <data
            className="text-[28px] font-bold leading-none tracking-tight text-ink font-mono tabular-nums"
            data-selectable="true"
          >
            {formatMs(jitterMs)}
          </data>
          <span className={`text-xs font-semibold ${jitterHealth.textCls}`}>
            {jitterHealth.label}
          </span>
        </div>
        <div className="lp-tick-meter" aria-hidden="true">
          {renderTicks(jitterHealth.ticks, `lp-tick ${jitterHealth.cls}`, "lp-tick")}
        </div>
      </article>

      <article className="lp-kpi-card" aria-label="Connection reliability">
        <div className="flex items-center justify-between gap-2">
          <span className="text-xs font-mono font-semibold uppercase tracking-wider text-ink-3">
            Reliability
          </span>
          <span className="lp-icon-tile">
            <TrendIcon size={15} />
          </span>
        </div>
        <div className="flex items-baseline justify-between gap-2">
          <data
            className="text-[28px] font-bold leading-none tracking-tight text-ink font-mono tabular-nums"
            data-selectable="true"
          >
            {formatPct(uptimePct)}
          </data>
          <span className={`text-xs font-mono font-semibold tabular-nums ${uptimeHealth.textCls}`}>
            {uptimeHealth.label}
          </span>
        </div>
        <div className="lp-tick-meter" aria-hidden="true">
          {renderTicks(uptimeHealth.ticks, `lp-tick ${uptimeHealth.cls}`, "lp-tick")}
        </div>
      </article>

      <article className="lp-kpi-card" aria-label="Connection checkpoints">
        <div className="flex items-center justify-between gap-2">
          <span className="text-xs font-mono font-semibold uppercase tracking-wider text-ink-3">
            Checkpoints
          </span>
          <span className="lp-icon-tile">
            <PathIcon size={15} />
          </span>
        </div>
        <div className="flex items-baseline justify-between gap-2">
          <data className="text-[28px] font-bold leading-none tracking-tight text-ink font-mono tabular-nums">
            {healthyCount}/{totalLayers}
          </data>
          <span className={`text-xs font-semibold truncate ${pathHealth.textCls}`}>
            {pathHealth.label}
          </span>
        </div>
        <div className="lp-tick-meter" aria-hidden="true">
          {renderTicks(pathHealth.ticks, `lp-tick ${pathHealth.cls}`, "lp-tick")}
        </div>
      </article>
    </section>
  );
}
