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
const CHART_HEIGHT = 176;
const PAD_LEFT = 50;
const PAD_RIGHT = 18;
const PAD_TOP = 16;
const PAD_BOTTOM = 24;
const PLOT_WIDTH = CHART_WIDTH - PAD_LEFT - PAD_RIGHT;
const PLOT_HEIGHT = CHART_HEIGHT - PAD_TOP - PAD_BOTTOM;

const WINDOW_MS: Record<TimeWindow, number> = {
  "1h": 3_600_000,
  "24h": 86_400_000,
  "7d": 604_800_000,
  "30d": 2_592_000_000,
};

interface ParsedVerdictSnapshot {
  fault_domain?: FaultDomain;
  router_healthy?: boolean;
  verdict_text?: string;
}

interface Coord {
  x: number;
  y: number;
}

interface SeriesVisibility {
  internet: boolean;
  isp: boolean;
  router: boolean;
}

function parseVerdictSnapshot(raw: string): ParsedVerdictSnapshot {
  try {
    const parsed = JSON.parse(raw) as ParsedVerdictSnapshot;
    return parsed && typeof parsed === "object" ? parsed : {};
  } catch {
    return {};
  }
}

function speedGrade(ms: number | null): string {
  if (ms === null || !Number.isFinite(ms)) {
    return "No reply";
  }
  if (ms <= 40) {
    return "Fast";
  }
  if (ms <= 90) {
    return "Slow";
  }
  return "High lag";
}

/** Splits finite numeric points into contiguous runs so gaps stay unbridged. */
function buildSeriesSegments(
  points: TimelinePoint[],
  accessor: (p: TimelinePoint) => number | null,
  xForTs: (tsMs: number) => number,
  yForMs: (ms: number) => number,
): Coord[][] {
  const segments: Coord[][] = [];
  let current: Coord[] = [];
  for (const point of points) {
    const value = accessor(point);
    if (value === null || !Number.isFinite(value) || value < 0) {
      if (current.length > 0) {
        segments.push(current);
        current = [];
      }
      continue;
    }
    const x = xForTs(point.ts_ms);
    const y = yForMs(value);
    if (!Number.isFinite(x) || !Number.isFinite(y)) {
      if (current.length > 0) {
        segments.push(current);
        current = [];
      }
      continue;
    }
    current.push({ x, y });
  }
  if (current.length > 0) {
    segments.push(current);
  }
  return segments;
}

/** Encodes a monotonic cubic Hermite spline (Fritsch-Carlson) preventing overshoot past local extrema. */
function monotoneCubicPath(coords: Coord[]): string {
  const n = coords.length;
  if (n === 0) {
    return "";
  }
  if (n === 1) {
    return `M${coords[0].x.toFixed(1)},${coords[0].y.toFixed(1)}`;
  }
  if (n === 2) {
    return `M${coords[0].x.toFixed(1)},${coords[0].y.toFixed(1)} L${coords[1].x.toFixed(1)},${coords[1].y.toFixed(1)}`;
  }

  const dx: number[] = new Array(n - 1);
  const slopes: number[] = new Array(n - 1);
  for (let i = 0; i < n - 1; i += 1) {
    const deltaX = coords[i + 1].x - coords[i].x;
    dx[i] = deltaX;
    slopes[i] = deltaX > 0 ? (coords[i + 1].y - coords[i].y) / deltaX : 0;
  }

  const tangents: number[] = new Array(n);
  tangents[0] = slopes[0];
  tangents[n - 1] = slopes[n - 2];
  for (let i = 1; i < n - 1; i += 1) {
    if (slopes[i - 1] * slopes[i] <= 0) {
      tangents[i] = 0;
    } else {
      tangents[i] = (slopes[i - 1] + slopes[i]) / 2;
    }
  }

  for (let i = 0; i < n - 1; i += 1) {
    if (slopes[i] === 0) {
      tangents[i] = 0;
      tangents[i + 1] = 0;
      continue;
    }
    const a = tangents[i] / slopes[i];
    const b = tangents[i + 1] / slopes[i];
    const mag = a * a + b * b;
    if (mag > 9) {
      const scale = 3 / Math.sqrt(mag);
      tangents[i] = scale * a * slopes[i];
      tangents[i + 1] = scale * b * slopes[i];
    }
  }

  const yFloor = PAD_TOP;
  const yCeil = PAD_TOP + PLOT_HEIGHT;
  let d = `M${coords[0].x.toFixed(1)},${coords[0].y.toFixed(1)}`;
  for (let i = 0; i < n - 1; i += 1) {
    const h = dx[i];
    const cp1x = coords[i].x + h / 3;
    const cp1y = Math.max(yFloor, Math.min(yCeil, coords[i].y + (tangents[i] * h) / 3));
    const cp2x = coords[i + 1].x - h / 3;
    const cp2y = Math.max(yFloor, Math.min(yCeil, coords[i + 1].y - (tangents[i + 1] * h) / 3));
    d += ` C${cp1x.toFixed(1)},${cp1y.toFixed(1)} ${cp2x.toFixed(1)},${cp2y.toFixed(1)} ${coords[i + 1].x.toFixed(1)},${coords[i + 1].y.toFixed(1)}`;
  }
  return d;
}

function buildAreaPath(coords: Coord[]): string {
  if (coords.length < 2) {
    return "";
  }
  const baseY = (PAD_TOP + PLOT_HEIGHT).toFixed(1);
  const stroke = monotoneCubicPath(coords);
  const lastX = coords[coords.length - 1].x.toFixed(1);
  const firstX = coords[0].x.toFixed(1);
  return `${stroke} L${lastX},${baseY} L${firstX},${baseY} Z`;
}

export interface SeismographProps {
  timeline: TimelineResponse | null;
  windowRange: TimeWindow;
  onWindowChange: (next: TimeWindow) => void;
}

/** Dark charcoal focal delay chart with plain-English reading cues and interactive series toggles. */
export function Seismograph({
  timeline,
  windowRange,
  onWindowChange,
}: SeismographProps) {
  const [selectedMomentId, setSelectedMomentId] = useState<number | null>(null);
  const [inspectedIndex, setInspectedIndex] = useState<number | null>(null);
  const [visibleSeries, setVisibleSeries] = useState<SeriesVisibility>({
    internet: true,
    isp: true,
    router: true,
  });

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
  let isLiveSessionFramed = false;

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

    const expectedSpan = WINDOW_MS[windowRange];
    const pointSpan = ptMax - ptMin;
    // Frame short live sessions across the full stage width instead of bunching at the right edge.
    if (points.length >= 2 && pointSpan > 0 && pointSpan < expectedSpan * 0.15) {
      const pad = Math.max(250, Math.round(pointSpan * 0.03));
      minTs = ptMin - pad;
      maxTs = ptMax + pad;
      isLiveSessionFramed = true;
    } else if (points.length === 1) {
      minTs = ptMin - 30_000;
      maxTs = ptMax + 30_000;
      isLiveSessionFramed = true;
    } else {
      minTs = Math.min(minTs, ptMin);
      maxTs = Math.max(maxTs, ptMax);
    }
  }

  const timeSpan = maxTs > minTs ? maxTs - minTs : 1;
  const maxRtt = rawMaxRtt > 0 ? Math.max(20, Math.ceil((rawMaxRtt * 1.18) / 5) * 5) : 50;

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

  const anycastSegs = buildSeriesSegments(points, (p) => p.anycast_ms, xForTs, yForMs);
  const gatewaySegs = buildSeriesSegments(points, (p) => p.gateway_ms, xForTs, yForMs);
  const ispSegs = buildSeriesSegments(points, (p) => p.isp_hop_ms, xForTs, yForMs);
  const yTicks = [0, Math.round(maxRtt / 2), maxRtt];
  const showLagThreshold = maxRtt >= 55;

  const selectedVerdict = selectedMoment
    ? parseVerdictSnapshot(selectedMoment.verdict_snapshot_json)
    : null;

  const activeX = activePoint ? xForTs(activePoint.ts_ms) : 0;
  const tooltipLeftPct = activePoint
    ? Math.max(12, Math.min(68, (activeX / CHART_WIDTH) * 100))
    : 50;

  function toggleSeries(key: keyof SeriesVisibility) {
    setVisibleSeries((prev) => {
      const next = { ...prev, [key]: !prev[key] };
      if (!next.internet && !next.isp && !next.router) {
        return prev;
      }
      return next;
    });
  }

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

  const timeFmt = isLiveSessionFramed
    ? formatClockTimeWithSeconds
    : windowRange === "1h"
      ? formatClockTime
      : formatDateTime;

  return (
    <section
      className="lp-card-dark p-4 sm:p-5 flex flex-col gap-2.5"
      aria-label="Internet delay graph"
    >
      <div className="flex flex-wrap sm:flex-nowrap items-center justify-between gap-2">
        <div className="flex flex-col gap-0.5 min-w-0">
          <div className="flex items-baseline gap-2.5 min-w-0">
            <h2 className="text-[15px] font-semibold text-stage-ink m-0 whitespace-nowrap">
              Internet delay over time
            </h2>
            {timeline && (
              <span className="text-xs font-mono text-stage-muted tabular-nums whitespace-nowrap">
                {timeline.percentiles.sample_count} samples
              </span>
            )}
          </div>
          <span className="text-xs text-stage-muted truncate">
            Lower is faster · Spikes mean lag · Hover to inspect
          </span>
        </div>

        <div className="lp-stage-tabs shrink-0" role="group" aria-label="Timeline window">
          {WINDOW_OPTIONS.map((option) => (
            <button
              key={option}
              type="button"
              className="lp-stage-tab pressable"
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
          <div className="h-full flex items-center justify-center px-4 text-sm text-stage-muted text-center">
            No probe samples in this window yet.
          </div>
        ) : (
          <>
            {activePoint && (
              <div
                className="lp-chart-tooltip"
                style={{ left: `${tooltipLeftPct}%`, transform: "translateX(-28%)" }}
              >
                <div className="text-emerald-ink font-semibold">
                  {formatClockTimeWithSeconds(activePoint.ts_ms)} · {formatMs(activePoint.anycast_ms)}{" "}
                  ({speedGrade(activePoint.anycast_ms)})
                </div>
                <div className="text-ink-2">
                  Router {formatMs(activePoint.gateway_ms)} · ISP {formatMs(activePoint.isp_hop_ms)} ·{" "}
                  {activePoint.anycast_loss_pct.toFixed(1)}% lost
                </div>
              </div>
            )}
            <svg
              data-seismograph="true"
              data-framed={isLiveSessionFramed ? "session" : "window"}
              viewBox={`0 0 ${CHART_WIDTH} ${CHART_HEIGHT}`}
              className="w-full h-full block"
              role="img"
              aria-label="Internet delay over time comparing total Internet ping, Your ISP, and Home Router"
              onPointerMove={handlePointerMove}
              onPointerLeave={() => setInspectedIndex(null)}
            >
              {yTicks.map((tick, tickIdx) => {
                const y = yForMs(tick);
                const tickLabel =
                  tickIdx === 0
                    ? "0 ms"
                    : tickIdx === yTicks.length - 1
                      ? `${tick} ms`
                      : String(tick);
                return (
                  <g key={tick}>
                    <line
                      x1={PAD_LEFT}
                      y1={y}
                      x2={CHART_WIDTH - PAD_RIGHT}
                      y2={y}
                      stroke="rgba(255,255,255,0.08)"
                      strokeWidth={1}
                      strokeDasharray={tickIdx === 0 ? undefined : "3 4"}
                    />
                    <text
                      x={PAD_LEFT - 8}
                      y={y + 4}
                      textAnchor="end"
                      fill="#a1a1aa"
                      fontSize={10}
                      fontFamily="var(--font-mono)"
                    >
                      {tickLabel}
                    </text>
                  </g>
                );
              })}

              {showLagThreshold && (
                <g pointerEvents="none">
                  <line
                    x1={PAD_LEFT}
                    y1={yForMs(50)}
                    x2={CHART_WIDTH - PAD_RIGHT}
                    y2={yForMs(50)}
                    stroke="rgba(251,191,36,0.34)"
                    strokeWidth={1}
                    strokeDasharray="4 4"
                  />
                  <text
                    x={CHART_WIDTH - PAD_RIGHT - 4}
                    y={yForMs(50) - 4}
                    textAnchor="end"
                    fill="#fbbf24"
                    fontSize={9.5}
                    fontFamily="var(--font-mono)"
                    opacity={0.85}
                  >
                    50 ms lag line
                  </text>
                </g>
              )}

              {outageBands.map((band) => {
                const bandStart = xForTs(band.start_ts_ms);
                const bandEnd = xForTs(band.end_ts_ms ?? maxTs);
                const width = Math.max(5, bandEnd - bandStart);
                return (
                  <g key={band.incident_id}>
                    <rect
                      data-outage-band="true"
                      x={bandStart}
                      y={PAD_TOP}
                      width={width}
                      height={PLOT_HEIGHT}
                      fill="#f87171"
                      opacity={0.18}
                    />
                    <line
                      x1={bandStart}
                      y1={PAD_TOP}
                      x2={bandStart + width}
                      y2={PAD_TOP}
                      stroke="#f87171"
                      strokeWidth={2}
                    />
                  </g>
                );
              })}

              {visibleSeries.internet &&
                anycastSegs.map((seg, idx) =>
                  seg.length >= 2 ? (
                    <path
                      key={`area-${idx}`}
                      d={buildAreaPath(seg)}
                      fill="#4ade80"
                      fillOpacity={0.09}
                    />
                  ) : null,
                )}

              {visibleSeries.isp &&
                ispSegs.map((seg, idx) =>
                  seg.length >= 2 ? (
                    <path
                      key={`isp-${idx}`}
                      d={monotoneCubicPath(seg)}
                      fill="none"
                      stroke="var(--series-isp)"
                      strokeWidth={1.6}
                      strokeDasharray="4 3"
                    />
                  ) : (
                    <circle
                      key={`isp-dot-${idx}`}
                      cx={seg[0].x}
                      cy={seg[0].y}
                      r={2.8}
                      fill="var(--series-isp)"
                    />
                  ),
                )}

              {visibleSeries.router &&
                gatewaySegs.map((seg, idx) =>
                  seg.length >= 2 ? (
                    <path
                      key={`gw-${idx}`}
                      d={monotoneCubicPath(seg)}
                      fill="none"
                      stroke="var(--series-gateway)"
                      strokeWidth={1.5}
                    />
                  ) : (
                    <circle
                      key={`gw-dot-${idx}`}
                      cx={seg[0].x}
                      cy={seg[0].y}
                      r={2.6}
                      fill="var(--series-gateway)"
                    />
                  ),
                )}

              {visibleSeries.internet &&
                anycastSegs.map((seg, idx) =>
                  seg.length >= 2 ? (
                    <path
                      key={`any-${idx}`}
                      d={monotoneCubicPath(seg)}
                      fill="none"
                      stroke="var(--series-anycast)"
                      strokeWidth={2.35}
                      strokeLinecap="round"
                    />
                  ) : (
                    <circle
                      key={`any-dot-${idx}`}
                      cx={seg[0].x}
                      cy={seg[0].y}
                      r={3.8}
                      fill="var(--series-anycast)"
                    />
                  ),
                )}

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
                      stroke={isSelected ? "#4ade80" : "rgba(255,255,255,0.28)"}
                      strokeWidth={isSelected ? 1.8 : 1.2}
                      strokeDasharray="2 3"
                    />
                    <circle
                      cx={x}
                      cy={PAD_TOP + 6}
                      r={4}
                      fill={isSelected ? "#4ade80" : "#ffffff"}
                      stroke="#111211"
                      strokeWidth={1.5}
                    />
                  </g>
                );
              })}

              {activePoint && (
                <g data-crosshair="true" pointerEvents="none">
                  <line
                    x1={activeX}
                    y1={PAD_TOP}
                    x2={activeX}
                    y2={PAD_TOP + PLOT_HEIGHT}
                    stroke="rgba(255,255,255,0.45)"
                    strokeWidth={1}
                    strokeDasharray="3 2"
                  />
                  {visibleSeries.isp && activePoint.isp_hop_ms !== null && (
                    <circle
                      cx={activeX}
                      cy={yForMs(activePoint.isp_hop_ms)}
                      r={3.4}
                      fill="var(--series-isp)"
                      stroke="#111211"
                      strokeWidth={1.5}
                    />
                  )}
                  {visibleSeries.router && activePoint.gateway_ms !== null && (
                    <circle
                      cx={activeX}
                      cy={yForMs(activePoint.gateway_ms)}
                      r={3.4}
                      fill="var(--series-gateway)"
                      stroke="#111211"
                      strokeWidth={1.5}
                    />
                  )}
                  {visibleSeries.internet && activePoint.anycast_ms !== null && (
                    <circle
                      cx={activeX}
                      cy={yForMs(activePoint.anycast_ms)}
                      r={4.5}
                      fill="var(--series-anycast)"
                      stroke="#111211"
                      strokeWidth={1.5}
                    />
                  )}
                </g>
              )}

              <text
                x={PAD_LEFT}
                y={CHART_HEIGHT - 7}
                fill="#a1a1aa"
                fontSize={10}
                fontFamily="var(--font-mono)"
              >
                {timeFmt(minTs)}
              </text>
              <text
                x={CHART_WIDTH - PAD_RIGHT}
                y={CHART_HEIGHT - 7}
                textAnchor="end"
                fill="#a1a1aa"
                fontSize={10}
                fontFamily="var(--font-mono)"
              >
                {timeFmt(maxTs)}
              </text>
            </svg>
          </>
        )}
      </div>

      {hasPoints && (
        <div
          className="min-h-[18px] flex items-center justify-between gap-2 text-xs font-mono text-stage-muted tabular-nums min-w-0"
          aria-live="polite"
          data-readout="true"
        >
          {activePoint ? (
            <span className="truncate">
              Inspecting {formatClockTimeWithSeconds(activePoint.ts_ms)} · Internet{" "}
              {formatMs(activePoint.anycast_ms)} · Router {formatMs(activePoint.gateway_ms)} · ISP{" "}
              {formatMs(activePoint.isp_hop_ms)} · {activePoint.anycast_loss_pct.toFixed(1)}% lost
            </span>
          ) : latestPoint ? (
            <span className="truncate">
              Latest {formatClockTimeWithSeconds(latestPoint.ts_ms)} · Internet{" "}
              {formatMs(latestPoint.anycast_ms)} · Router {formatMs(latestPoint.gateway_ms)} · ISP{" "}
              {formatMs(latestPoint.isp_hop_ms)}
            </span>
          ) : null}
        </div>
      )}

      <div className="flex flex-wrap items-center justify-between gap-2 pt-2 border-t border-white/10 text-xs text-stage-muted">
        <div className="flex flex-wrap items-center gap-1.5" role="group" aria-label="Toggle graph lines">
          <button
            type="button"
            className="lp-legend-btn pressable"
            aria-pressed={visibleSeries.internet}
            onClick={() => toggleSeries("internet")}
          >
            <svg width="12" height="4" aria-hidden="true">
              <line x1="0" y1="2" x2="12" y2="2" stroke="var(--series-anycast)" strokeWidth="2.5" strokeLinecap="round" />
            </svg>
            <span>Internet</span>
          </button>
          <button
            type="button"
            className="lp-legend-btn pressable"
            aria-pressed={visibleSeries.isp}
            onClick={() => toggleSeries("isp")}
          >
            <svg width="12" height="4" aria-hidden="true">
              <line
                x1="0"
                y1="2"
                x2="12"
                y2="2"
                stroke="var(--series-isp)"
                strokeWidth="2"
                strokeDasharray="3 2.5"
                strokeLinecap="round"
              />
            </svg>
            <span>ISP</span>
          </button>
          <button
            type="button"
            className="lp-legend-btn pressable"
            aria-pressed={visibleSeries.router}
            onClick={() => toggleSeries("router")}
          >
            <svg width="12" height="4" aria-hidden="true">
              <line x1="0" y1="2" x2="12" y2="2" stroke="var(--series-gateway)" strokeWidth="2" strokeLinecap="round" />
            </svg>
            <span>Router</span>
          </button>
          <span className="inline-flex items-center gap-1.5 px-1.5 text-stage-muted">
            <svg width="9" height="9" aria-hidden="true">
              <circle cx="4.5" cy="4.5" r="4" fill="#f87171" opacity="0.6" />
            </svg>
            <span>Dropout</span>
          </span>
        </div>

        {moments.length > 0 && (
          <div className="flex flex-wrap items-center gap-1.5">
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
                <span className="font-mono tabular-nums">{formatClockTime(moment.ts_ms)}</span>
              </button>
            ))}
          </div>
        )}
      </div>

      {selectedMoment && (
        <div className="rounded-[12px] border border-white/10 bg-[#181a19] p-3 flex flex-col gap-1.5 text-sm">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span className="font-semibold text-stage-ink">
              {formatMomentTag(selectedMoment.tag)}
            </span>
            <span className="text-xs font-mono text-stage-muted tabular-nums">
              {formatDateTime(selectedMoment.ts_ms)}
            </span>
          </div>
          {selectedMoment.note && (
            <p className="text-sm text-stage-ink m-0" data-selectable="true">
              {selectedMoment.note}
            </p>
          )}
          <div className="flex flex-wrap items-center gap-3 text-xs text-stage-muted">
            {selectedVerdict?.fault_domain && (
              <span>Verdict: {formatFaultDomain(selectedVerdict.fault_domain)}</span>
            )}
            {typeof selectedVerdict?.router_healthy === "boolean" && (
              <span>
                Router: {selectedVerdict.router_healthy ? "Healthy" : "Issue detected"}
              </span>
            )}
            {selectedMoment.linked_incident_id !== null && (
              <span className="font-mono tabular-nums">
                Incident #{selectedMoment.linked_incident_id}
              </span>
            )}
          </div>
          {selectedVerdict?.verdict_text && (
            <p className="text-xs text-stage-muted m-0">{selectedVerdict.verdict_text}</p>
          )}
        </div>
      )}
    </section>
  );
}
