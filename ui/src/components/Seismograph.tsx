import { useState } from "react";
import type { KeyboardEvent, PointerEvent } from "react";
import type {
  FaultDomain,
  TimelinePoint,
  TimelineResponse,
  TimeWindow,
  UserMoment,
} from "../types/api";
import {
  formatClockTime,
  formatClockTimeWithSeconds,
  formatDateTime,
  formatFaultDomain,
  formatMomentTag,
  formatMs,
  formatWindow,
} from "../lib/format";
import { PinIcon } from "./Icons";

const WINDOW_OPTIONS: TimeWindow[] = ["1h", "24h", "7d", "30d"];

const CHART_WIDTH = 680;
const CHART_HEIGHT = 200;
const PAD_LEFT = 48;
const PAD_RIGHT = 16;
const PAD_TOP = 16;
const PAD_BOTTOM = 28;
const PLOT_WIDTH = CHART_WIDTH - PAD_LEFT - PAD_RIGHT;
const PLOT_HEIGHT = CHART_HEIGHT - PAD_TOP - PAD_BOTTOM;

interface ParsedVerdictSnapshot {
  fault_domain?: FaultDomain;
  router_healthy?: boolean;
  verdict_text?: string;
}

function parseVerdictSnapshot(raw: string): ParsedVerdictSnapshot {
  try {
    const parsed = JSON.parse(raw) as ParsedVerdictSnapshot;
    return parsed && typeof parsed === "object" ? parsed : {};
  } catch {
    return {};
  }
}

function buildLinePath(
  points: TimelinePoint[],
  accessor: (p: TimelinePoint) => number | null,
  xForTs: (tsMs: number) => number,
  yForMs: (ms: number) => number,
): string {
  let d = "";
  let inSegment = false;
  for (const point of points) {
    const value = accessor(point);
    if (value === null || !Number.isFinite(value) || value < 0) {
      inSegment = false;
      continue;
    }
    const x = xForTs(point.ts_ms);
    const y = yForMs(value);
    if (!Number.isFinite(x) || !Number.isFinite(y)) {
      inSegment = false;
      continue;
    }
    d += `${inSegment ? "L" : "M"}${x.toFixed(1)},${y.toFixed(1)} `;
    inSegment = true;
  }
  return d.trim();
}

function buildIsolatedDots(
  points: TimelinePoint[],
  accessor: (p: TimelinePoint) => number | null,
  xForTs: (tsMs: number) => number,
  yForMs: (ms: number) => number,
): { x: number; y: number; tsMs: number }[] {
  const isValid = (idx: number): boolean => {
    if (idx < 0 || idx >= points.length) {
      return false;
    }
    const val = accessor(points[idx]);
    return val !== null && Number.isFinite(val) && val >= 0;
  };
  const dots: { x: number; y: number; tsMs: number }[] = [];
  for (let i = 0; i < points.length; i += 1) {
    if (isValid(i) && !isValid(i - 1) && !isValid(i + 1)) {
      const value = accessor(points[i]) as number;
      const x = xForTs(points[i].ts_ms);
      const y = yForMs(value);
      if (Number.isFinite(x) && Number.isFinite(y)) {
        dots.push({ x, y, tsMs: points[i].ts_ms });
      }
    }
  }
  return dots;
}

export interface SeismographProps {
  timeline: TimelineResponse | null;
  windowRange: TimeWindow;
  onWindowChange: (next: TimeWindow) => void;
}

/** Explicit-height latency seismograph with outage bands, pointer/keyboard scrubber, and moment pins. */
export function Seismograph({
  timeline,
  windowRange,
  onWindowChange,
}: SeismographProps) {
  const [selectedMomentId, setSelectedMomentId] = useState<number | null>(null);
  const [inspectedIndex, setInspectedIndex] = useState<number | null>(null);

  const points = timeline?.points ?? [];
  const outageBands = timeline?.outage_bands ?? [];
  const moments = timeline?.moments ?? [];
  const selectedMoment: UserMoment | null =
    moments.find((m) => m.id === selectedMomentId) ?? null;

  const hasPoints = points.length > 0;
  const activeIndex =
    hasPoints && inspectedIndex !== null
      ? Math.max(0, Math.min(points.length - 1, inspectedIndex))
      : null;
  const activePoint = activeIndex !== null ? points[activeIndex] : null;
  const latestPoint = hasPoints ? points[points.length - 1] : null;

  let minTs = timeline?.start_ts_ms ?? 0;
  let maxTs = timeline?.end_ts_ms ?? 0;
  let rawMaxRtt = 0;
  if (hasPoints) {
    let ptMin = points[0].ts_ms;
    let ptMax = points[0].ts_ms;
    for (const p of points) {
      if (p.ts_ms < ptMin) ptMin = p.ts_ms;
      if (p.ts_ms > ptMax) ptMax = p.ts_ms;
      for (const v of [p.anycast_ms, p.gateway_ms, p.isp_hop_ms]) {
        if (v !== null && Number.isFinite(v) && v > rawMaxRtt) {
          rawMaxRtt = v;
        }
      }
    }
    minTs = Math.min(minTs, ptMin);
    maxTs = Math.max(maxTs, ptMax);
  }
  const timeSpan = maxTs > minTs ? maxTs - minTs : 1;
  const maxRtt = rawMaxRtt > 0 ? Math.ceil(rawMaxRtt * 1.15) : 50;

  const xForTs = (tsMs: number): number => {
    if (maxTs <= minTs) {
      return PAD_LEFT + PLOT_WIDTH / 2;
    }
    const ratio = (tsMs - minTs) / timeSpan;
    const clamped = Math.max(0, Math.min(1, ratio));
    return PAD_LEFT + clamped * PLOT_WIDTH;
  };

  const yForMs = (ms: number): number => {
    const ratio = ms / maxRtt;
    const clamped = Math.max(0, Math.min(1, ratio));
    return PAD_TOP + (1 - clamped) * PLOT_HEIGHT;
  };

  const anycastPath = buildLinePath(points, (p) => p.anycast_ms, xForTs, yForMs);
  const gatewayPath = buildLinePath(points, (p) => p.gateway_ms, xForTs, yForMs);
  const ispPath = buildLinePath(points, (p) => p.isp_hop_ms, xForTs, yForMs);
  const anycastDots = buildIsolatedDots(points, (p) => p.anycast_ms, xForTs, yForMs);
  const gatewayDots = buildIsolatedDots(points, (p) => p.gateway_ms, xForTs, yForMs);
  const ispDots = buildIsolatedDots(points, (p) => p.isp_hop_ms, xForTs, yForMs);
  const yTicks = [0, Math.round(maxRtt / 2), maxRtt];

  const selectedVerdict = selectedMoment
    ? parseVerdictSnapshot(selectedMoment.verdict_snapshot_json)
    : null;

  function handlePointerMove(event: PointerEvent<SVGSVGElement>) {
    if (!hasPoints) {
      return;
    }
    const rect = event.currentTarget.getBoundingClientRect();
    if (rect.width <= 0) {
      return;
    }
    const svgX = ((event.clientX - rect.left) / rect.width) * CHART_WIDTH;
    const clampedX = Math.max(PAD_LEFT, Math.min(PAD_LEFT + PLOT_WIDTH, svgX));
    const targetTs = minTs + ((clampedX - PAD_LEFT) / PLOT_WIDTH) * timeSpan;
    let bestIdx = 0;
    let bestDist = Math.abs(points[0].ts_ms - targetTs);
    for (let i = 1; i < points.length; i += 1) {
      const dist = Math.abs(points[i].ts_ms - targetTs);
      if (dist < bestDist) {
        bestDist = dist;
        bestIdx = i;
      }
    }
    setInspectedIndex(bestIdx);
  }

  function handleKeyDown(event: KeyboardEvent<HTMLDivElement>) {
    if (!hasPoints) {
      return;
    }
    if (event.key === "ArrowRight") {
      event.preventDefault();
      setInspectedIndex((prev) =>
        prev === null ? points.length - 1 : Math.min(points.length - 1, prev + 1),
      );
    } else if (event.key === "ArrowLeft") {
      event.preventDefault();
      setInspectedIndex((prev) =>
        prev === null ? points.length - 1 : Math.max(0, prev - 1),
      );
    } else if (event.key === "Home") {
      event.preventDefault();
      setInspectedIndex(0);
    } else if (event.key === "End") {
      event.preventDefault();
      setInspectedIndex(points.length - 1);
    } else if (event.key === "Escape") {
      setInspectedIndex(null);
    }
  }

  return (
    <section className="lp-surface p-5 flex flex-col gap-4" aria-label="Latency seismograph">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex flex-col gap-0.5">
          <h2 className="text-base font-semibold text-ink m-0">Latency seismograph</h2>
          <span className="text-xs text-ink-muted tabular-nums">
            {timeline ? `${timeline.percentiles.sample_count} samples in ${formatWindow(windowRange)}` : "Loading timeline"}
          </span>
        </div>

        <div className="lp-segmented" role="group" aria-label="Timeline window">
          {WINDOW_OPTIONS.map((option) => (
            <button
              key={option}
              type="button"
              className="lp-seg-btn pressable"
              aria-pressed={windowRange === option}
              onClick={() => onWindowChange(option)}
            >
              {formatWindow(option)}
            </button>
          ))}
        </div>
      </div>

      <div
        className="seismograph-stage"
        tabIndex={hasPoints ? 0 : undefined}
        role={hasPoints ? "group" : undefined}
        aria-label={
          hasPoints
            ? "Interactive latency timeline. Use Left and Right arrow keys to inspect samples."
            : undefined
        }
        onKeyDown={handleKeyDown}
        onBlur={() => setInspectedIndex(null)}
      >
        {!hasPoints ? (
          <div className="h-full flex items-center justify-center px-4 text-sm text-ink-muted text-center">
            No probe samples in this window yet.
          </div>
        ) : (
          <svg
            data-seismograph="true"
            viewBox={`0 0 ${CHART_WIDTH} ${CHART_HEIGHT}`}
            className="w-full h-full block"
            role="img"
            aria-label="Latency over time across Anycast, ISP hop, and Router layers"
            onPointerMove={handlePointerMove}
            onPointerLeave={() => setInspectedIndex(null)}
          >
            {yTicks.map((tick, tickIdx) => {
              const y = yForMs(tick);
              const tickLabel = tickIdx === yTicks.length - 1 ? `${tick} ms` : String(tick);
              return (
                <g key={tick}>
                  <line
                    x1={PAD_LEFT}
                    y1={y}
                    x2={CHART_WIDTH - PAD_RIGHT}
                    y2={y}
                    stroke="var(--hairline)"
                    strokeWidth={1}
                  />
                  <text
                    x={PAD_LEFT - 6}
                    y={y + 4}
                    textAnchor="end"
                    fill="var(--ink-muted)"
                    fontSize={10}
                    fontFamily="var(--font-mono)"
                  >
                    {tickLabel}
                  </text>
                </g>
              );
            })}

            {outageBands.map((band) => {
              const bandStart = xForTs(band.start_ts_ms);
              const bandEnd = xForTs(band.end_ts_ms ?? maxTs);
              const width = Math.max(4, bandEnd - bandStart);
              return (
                <rect
                  key={band.incident_id}
                  data-outage-band="true"
                  x={bandStart}
                  y={PAD_TOP}
                  width={width}
                  height={PLOT_HEIGHT}
                  fill="var(--danger-soft)"
                  opacity={0.85}
                />
              );
            })}

            {ispPath && (
              <path
                d={ispPath}
                fill="none"
                stroke="var(--series-isp)"
                strokeWidth={1.75}
                strokeDasharray="4 3"
              />
            )}
            {gatewayPath && (
              <path
                d={gatewayPath}
                fill="none"
                stroke="var(--series-gateway)"
                strokeWidth={1.75}
              />
            )}
            {anycastPath && (
              <path
                d={anycastPath}
                fill="none"
                stroke="var(--series-anycast)"
                strokeWidth={2}
              />
            )}

            {ispDots.map((dot) => (
              <circle
                key={`isp-${dot.tsMs}`}
                cx={dot.x}
                cy={dot.y}
                r={2.8}
                fill="var(--series-isp)"
              />
            ))}
            {gatewayDots.map((dot) => (
              <circle
                key={`gw-${dot.tsMs}`}
                cx={dot.x}
                cy={dot.y}
                r={2.8}
                fill="var(--series-gateway)"
              />
            ))}
            {anycastDots.map((dot) => (
              <circle
                key={`any-${dot.tsMs}`}
                cx={dot.x}
                cy={dot.y}
                r={3.5}
                fill="var(--series-anycast)"
              />
            ))}

            {moments.map((moment) => {
              const x = xForTs(moment.ts_ms);
              const isSelected = selectedMomentId === moment.id;
              return (
                <g key={moment.id}>
                  <line
                    x1={x}
                    y1={PAD_TOP}
                    x2={x}
                    y2={PAD_TOP + PLOT_HEIGHT}
                    stroke={isSelected ? "var(--accent-ink)" : "var(--hairline-strong)"}
                    strokeWidth={isSelected ? 2 : 1.25}
                    strokeDasharray="2 2"
                  />
                  <circle
                    cx={x}
                    cy={PAD_TOP + 6}
                    r={4}
                    fill={isSelected ? "var(--accent)" : "var(--ink)"}
                    stroke="var(--panel)"
                    strokeWidth={1.5}
                  />
                </g>
              );
            })}

            {activePoint && (
              <g data-crosshair="true" pointerEvents="none">
                <line
                  x1={xForTs(activePoint.ts_ms)}
                  y1={PAD_TOP}
                  x2={xForTs(activePoint.ts_ms)}
                  y2={PAD_TOP + PLOT_HEIGHT}
                  stroke="var(--ink-muted)"
                  strokeWidth={1.25}
                  strokeDasharray="3 2"
                />
                {activePoint.isp_hop_ms !== null && (
                  <circle
                    cx={xForTs(activePoint.ts_ms)}
                    cy={yForMs(activePoint.isp_hop_ms)}
                    r={3.5}
                    fill="var(--series-isp)"
                    stroke="var(--panel)"
                    strokeWidth={1.5}
                  />
                )}
                {activePoint.gateway_ms !== null && (
                  <circle
                    cx={xForTs(activePoint.ts_ms)}
                    cy={yForMs(activePoint.gateway_ms)}
                    r={3.5}
                    fill="var(--series-gateway)"
                    stroke="var(--panel)"
                    strokeWidth={1.5}
                  />
                )}
                {activePoint.anycast_ms !== null && (
                  <circle
                    cx={xForTs(activePoint.ts_ms)}
                    cy={yForMs(activePoint.anycast_ms)}
                    r={4}
                    fill="var(--series-anycast)"
                    stroke="var(--panel)"
                    strokeWidth={1.5}
                  />
                )}
              </g>
            )}

            <text
              x={PAD_LEFT}
              y={CHART_HEIGHT - 8}
              fill="var(--ink-muted)"
              fontSize={11}
              fontFamily="var(--font-mono)"
            >
              {formatClockTime(minTs)}
            </text>
            <text
              x={CHART_WIDTH - PAD_RIGHT}
              y={CHART_HEIGHT - 8}
              textAnchor="end"
              fill="var(--ink-muted)"
              fontSize={11}
              fontFamily="var(--font-mono)"
            >
              {formatClockTime(maxTs)}
            </text>
          </svg>
        )}
      </div>

      <div
        className="min-h-[24px] flex flex-wrap items-center justify-between gap-2 text-xs font-mono text-ink-muted tabular-nums"
        aria-live="polite"
        data-readout="true"
      >
        {activePoint ? (
          <span>
            Inspecting {formatClockTimeWithSeconds(activePoint.ts_ms)} | Anycast{" "}
            {formatMs(activePoint.anycast_ms)} | Router {formatMs(activePoint.gateway_ms)} | ISP{" "}
            {formatMs(activePoint.isp_hop_ms)} | Loss {activePoint.anycast_loss_pct.toFixed(1)}%
          </span>
        ) : latestPoint ? (
          <span>
            Latest {formatClockTimeWithSeconds(latestPoint.ts_ms)} | Anycast{" "}
            {formatMs(latestPoint.anycast_ms)} | Router {formatMs(latestPoint.gateway_ms)} | ISP{" "}
            {formatMs(latestPoint.isp_hop_ms)} | Loss {latestPoint.anycast_loss_pct.toFixed(1)}%
          </span>
        ) : (
          <span>Hover or focus chart with arrow keys to inspect individual samples.</span>
        )}
      </div>

      <div className="flex flex-wrap items-center justify-between gap-3 text-xs text-ink-muted">
        <div className="flex flex-wrap items-center gap-4">
          <span className="inline-flex items-center gap-1.5">
            <svg width="16" height="4" aria-hidden="true">
              <line x1="0" y1="2" x2="16" y2="2" stroke="var(--series-anycast)" strokeWidth="2" />
            </svg>
            <span>Anycast (ms)</span>
          </span>
          <span className="inline-flex items-center gap-1.5">
            <svg width="16" height="4" aria-hidden="true">
              <line x1="0" y1="2" x2="16" y2="2" stroke="var(--series-gateway)" strokeWidth="2" />
            </svg>
            <span>Router (ms)</span>
          </span>
          <span className="inline-flex items-center gap-1.5">
            <svg width="16" height="4" aria-hidden="true">
              <line
                x1="0"
                y1="2"
                x2="16"
                y2="2"
                stroke="var(--series-isp)"
                strokeWidth="2"
                strokeDasharray="4 3"
              />
            </svg>
            <span>ISP hop (ms)</span>
          </span>
          <span className="inline-flex items-center gap-1.5">
            <svg width="12" height="12" aria-hidden="true">
              <rect
                x="1"
                y="1"
                width="10"
                height="10"
                rx="2"
                fill="var(--danger-soft)"
                stroke="var(--danger-border)"
              />
            </svg>
            <span>Outage band</span>
          </span>
        </div>
        {timeline && (
          <span className="tabular-nums">
            Uptime {timeline.percentiles.uptime_pct.toFixed(1)}% | Avg loss{" "}
            {timeline.percentiles.avg_loss_pct.toFixed(1)}%
          </span>
        )}
      </div>

      {moments.length > 0 && (
        <div className="flex flex-col gap-3 border-t border-hairline pt-3">
          <div className="flex flex-wrap items-center gap-2">
            <span className="text-xs font-medium text-ink-muted">Lag moments:</span>
            {moments.map((moment) => (
              <button
                key={moment.id}
                type="button"
                className="lp-pin-btn pressable"
                aria-expanded={selectedMomentId === moment.id}
                onClick={() =>
                  setSelectedMomentId((prev) => (prev === moment.id ? null : moment.id))
                }
              >
                <PinIcon size={14} />
                <span>{formatMomentTag(moment.tag)}</span>
                <span className="text-ink-muted tabular-nums">
                  {formatClockTime(moment.ts_ms)}
                </span>
              </button>
            ))}
          </div>

          {selectedMoment && (
            <div className="lp-sunken p-3 flex flex-col gap-1.5 text-sm">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span className="font-semibold text-ink">
                  {formatMomentTag(selectedMoment.tag)}
                </span>
                <span className="text-xs text-ink-muted tabular-nums">
                  {formatDateTime(selectedMoment.ts_ms)}
                </span>
              </div>
              {selectedMoment.note && (
                <p className="text-sm text-ink m-0">{selectedMoment.note}</p>
              )}
              <div className="flex flex-wrap items-center gap-3 text-xs text-ink-muted">
                {selectedVerdict?.fault_domain && (
                  <span>Verdict: {formatFaultDomain(selectedVerdict.fault_domain)}</span>
                )}
                {typeof selectedVerdict?.router_healthy === "boolean" && (
                  <span>
                    Router: {selectedVerdict.router_healthy ? "Healthy" : "Issue detected"}
                  </span>
                )}
                {selectedMoment.linked_incident_id !== null && (
                  <span className="tabular-nums">
                    Incident #{selectedMoment.linked_incident_id}
                  </span>
                )}
              </div>
              {selectedVerdict?.verdict_text && (
                <p className="text-xs text-ink-muted m-0">{selectedVerdict.verdict_text}</p>
              )}
            </div>
          )}
        </div>
      )}
    </section>
  );
}
