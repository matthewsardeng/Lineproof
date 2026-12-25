import { useId, useState } from "react";
import type { KeyboardEvent, PointerEvent } from "react";
import type {
  FaultDomain,
  OutageBand,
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
const PAD_LEFT = 48;
const PAD_RIGHT = 58;
const PAD_TOP = 14;
const PAD_BOTTOM = 24;
const PLOT_WIDTH = CHART_WIDTH - PAD_LEFT - PAD_RIGHT;
const PLOT_HEIGHT = CHART_HEIGHT - PAD_TOP - PAD_BOTTOM;

const FAST_THRESHOLD_MS = 40;
const SLOW_THRESHOLD_MS = 90;

const WINDOW_MS: Record<TimeWindow, number> = {
  "1h": 3_600_000,
  "24h": 86_400_000,
  "7d": 604_800_000,
  "30d": 2_592_000_000,
};

type GraphDetailMode = "simple" | "compare";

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

interface TimelineStats {
  minAny: number | null;
  maxAny: number | null;
  latestAny: number | null;
  avgRouter: number | null;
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
  if (ms <= FAST_THRESHOLD_MS) {
    return "Fast";
  }
  if (ms <= SLOW_THRESHOLD_MS) {
    return "Slow";
  }
  return "High lag";
}

function computeStats(points: TimelinePoint[]): TimelineStats {
  let minAny = Infinity;
  let maxAny = -Infinity;
  let latestAny: number | null = null;
  let routerSum = 0;
  let routerCount = 0;

  for (const point of points) {
    if (point.anycast_ms !== null && Number.isFinite(point.anycast_ms)) {
      if (point.anycast_ms < minAny) minAny = point.anycast_ms;
      if (point.anycast_ms > maxAny) maxAny = point.anycast_ms;
      latestAny = point.anycast_ms;
    }
    if (point.gateway_ms !== null && Number.isFinite(point.gateway_ms)) {
      routerSum += point.gateway_ms;
      routerCount += 1;
    }
  }

  return {
    minAny: Number.isFinite(minAny) ? minAny : null,
    maxAny: Number.isFinite(maxAny) ? maxAny : null,
    latestAny,
    avgRouter: routerCount > 0 ? routerSum / routerCount : null,
  };
}

/** Builds a 1-sentence plain-English takeaway summarizing the active window. */
function summarizeTimeline(stats: TimelineStats, outageBands: OutageBand[]): string {
  const { minAny, maxAny, avgRouter } = stats;
  const outageCount = outageBands.length;
  if (outageCount > 0) {
    const plural = outageCount === 1 ? "dropout" : "dropouts";
    if (maxAny !== null && avgRouter !== null) {
      return `${outageCount} ${plural} recorded; peaked at ${Math.round(maxAny)} ms while Router averaged ${avgRouter.toFixed(1)} ms.`;
    }
    if (maxAny !== null) {
      return `${outageCount} ${plural} recorded; peaked at ${Math.round(maxAny)} ms in this window.`;
    }
    return `${outageCount} ${plural} recorded in this window.`;
  }
  if (minAny === null || maxAny === null) {
    return "Lower is faster · Hover to inspect.";
  }
  if (maxAny > SLOW_THRESHOLD_MS) {
    return `Spiked to ${Math.round(maxAny)} ms (high lag) · Lower is faster.`;
  }
  if (maxAny > FAST_THRESHOLD_MS) {
    return `Mostly steady, with slower spikes up to ${Math.round(maxAny)} ms · Lower is faster.`;
  }
  const low = Math.round(minAny);
  const high = Math.round(maxAny);
  const range = low === high ? `${low} ms` : `${low}-${high} ms`;
  return `Stayed fast (${range}) with 0 spikes · Lower is faster.`;
}

function diamondPoints(cx: number, cy: number, r: number): string {
  return `${cx.toFixed(1)},${(cy - r).toFixed(1)} ${(cx + r).toFixed(1)},${cy.toFixed(1)} ${cx.toFixed(1)},${(cy + r).toFixed(1)} ${(cx - r).toFixed(1)},${cy.toFixed(1)}`;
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
  hideTitle?: boolean;
}

/** WCAG-compliant focal delay chart with quality zones, distinct shapes, plain-English takeaway, and Simple/Compare modes. */
export function Seismograph({
  timeline,
  windowRange,
  onWindowChange,
  hideTitle = false,
}: SeismographProps) {
  const descId = useId();
  const [selectedMomentId, setSelectedMomentId] = useState<number | null>(null);
  const [inspectedIndex, setInspectedIndex] = useState<number | null>(null);
  const [graphMode, setGraphMode] = useState<GraphDetailMode>("compare");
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
  const stats = computeStats(points);
  const takeaway = hasPoints
    ? summarizeTimeline(stats, outageBands)
    : "Lower is faster · Spikes mean lag · Red bands mean dropouts";

  const showInternet = graphMode === "simple" || visibleSeries.internet;
  const showIsp = graphMode === "compare" && visibleSeries.isp;
  const showRouter = graphMode === "compare" && visibleSeries.router;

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
  // Keep healthy ~20 ms curves clearly inside the lower Fast zone (< 40 ms).
  const maxRtt = Math.max(50, rawMaxRtt > 0 ? Math.ceil((rawMaxRtt * 1.18) / 5) * 5 : 50);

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

  const yBase = PAD_TOP + PLOT_HEIGHT;
  const yFastTop = yForMs(Math.min(FAST_THRESHOLD_MS, maxRtt));
  const ySlowTop = yForMs(Math.min(SLOW_THRESHOLD_MS, maxRtt));
  const showSlowBand = maxRtt > FAST_THRESHOLD_MS + 2;
  const showHighLagBand = maxRtt >= SLOW_THRESHOLD_MS + 5;

  const yTicks: number[] = [0, FAST_THRESHOLD_MS];
  if (showHighLagBand && maxRtt - SLOW_THRESHOLD_MS >= 18) {
    yTicks.push(SLOW_THRESHOLD_MS);
  }
  yTicks.push(maxRtt);

  const selectedVerdict = selectedMoment
    ? parseVerdictSnapshot(selectedMoment.verdict_snapshot_json)
    : null;

  const activeX = activePoint ? xForTs(activePoint.ts_ms) : 0;
  const tooltipLeftPct = activePoint
    ? Math.max(12, Math.min(62, (activeX / CHART_WIDTH) * 100))
    : 50;

  let latestAnycastCoord: Coord | null = null;
  if (showInternet && anycastSegs.length > 0) {
    const lastSeg = anycastSegs[anycastSegs.length - 1];
    if (lastSeg.length > 0) {
      latestAnycastCoord = lastSeg[lastSeg.length - 1];
    }
  }
  const liveTagText = stats.latestAny !== null ? `${Math.round(stats.latestAny)} ms` : null;
  const liveTagY = latestAnycastCoord
    ? Math.max(PAD_TOP + 10, Math.min(yBase - 10, latestAnycastCoord.y))
    : null;

  let latestIspCoord: Coord | null = null;
  if (showIsp && ispSegs.length > 0) {
    const lastSeg = ispSegs[ispSegs.length - 1];
    if (lastSeg.length > 0) {
      latestIspCoord = lastSeg[lastSeg.length - 1];
    }
  }
  let latestRouterCoord: Coord | null = null;
  if (showRouter && gatewaySegs.length > 0) {
    const lastSeg = gatewaySegs[gatewaySegs.length - 1];
    if (lastSeg.length > 0) {
      latestRouterCoord = lastSeg[lastSeg.length - 1];
    }
  }

  const accessibleSummary = hasPoints
    ? `${takeaway} ${points.length} samples shown. ${
        stats.latestAny !== null ? `Latest internet delay ${formatMs(stats.latestAny)}.` : ""
      }`
    : "No probe samples recorded in the selected time window.";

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
      className={hideTitle ? "lp-seismograph-embedded flex flex-col gap-4" : "lp-seismograph-band flex flex-col gap-3"}
      aria-label="Internet delay graph"
    >
      <div className="flex flex-wrap sm:flex-nowrap items-center justify-between gap-3">
        <div className="flex flex-col gap-1 min-w-0">
          {!hideTitle && (
            <div className="flex items-baseline gap-2.5 min-w-0">
              <h2 className="text-[18px] font-extrabold tracking-tight text-ink m-0 whitespace-nowrap">
                Internet delay over time
              </h2>
              {timeline && (
                <span className="text-xs font-mono text-ink-3 tabular-nums whitespace-nowrap">
                  {timeline.percentiles.sample_count} samples
                </span>
              )}
            </div>
          )}
          <div className="flex flex-wrap items-baseline gap-x-2.5 gap-y-0.5 min-w-0">
            <span className="text-xs text-ink-2 truncate" data-takeaway="true">
              {takeaway}
            </span>
            {hideTitle && timeline && (
              <span className="text-xs font-mono text-ink-3 tabular-nums whitespace-nowrap">
                {timeline.percentiles.sample_count} samples
              </span>
            )}
          </div>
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
        className={hideTitle ? "seismograph-stage seismograph-stage-embedded" : "seismograph-stage"}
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
          <div className="h-full flex items-center justify-center px-4 text-sm text-ink-2 text-center">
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
              data-mode={graphMode}
              viewBox={`0 0 ${CHART_WIDTH} ${CHART_HEIGHT}`}
              className="w-full h-full block"
              role="img"
              aria-label="Internet delay over time comparing total Internet ping, Your ISP, and Home Router"
              aria-describedby={descId}
              onPointerMove={handlePointerMove}
              onPointerLeave={() => setInspectedIndex(null)}
            >
              <desc id={descId}>{accessibleSummary}</desc>

              {/* Horizontal daylight WCAG quality zones */}
              <g data-quality-zones="true" pointerEvents="none">
                <rect
                  data-zone="fast"
                  x={PAD_LEFT}
                  y={yFastTop}
                  width={PLOT_WIDTH}
                  height={Math.max(0, yBase - yFastTop)}
                  fill="#16a34a"
                  fillOpacity={0.045}
                />
                {showSlowBand && (
                  <rect
                    data-zone="slow"
                    x={PAD_LEFT}
                    y={ySlowTop}
                    width={PLOT_WIDTH}
                    height={Math.max(0, yFastTop - ySlowTop)}
                    fill="#d97706"
                    fillOpacity={0.045}
                  />
                )}
                {showHighLagBand && (
                  <rect
                    data-zone="high-lag"
                    x={PAD_LEFT}
                    y={PAD_TOP}
                    width={PLOT_WIDTH}
                    height={Math.max(0, ySlowTop - PAD_TOP)}
                    fill="#dc2626"
                    fillOpacity={0.05}
                  />
                )}
                <text
                  x={PAD_LEFT + 6}
                  y={Math.min(yBase - 5, yFastTop + 13)}
                  fill="#15803d"
                  fontSize={9.5}
                  fontFamily="var(--font-sans)"
                  fontWeight={700}
                  opacity={0.9}
                >
                  Fast
                </text>
                {showSlowBand && yFastTop - ySlowTop >= 18 && (
                  <text
                    x={PAD_LEFT + 6}
                    y={ySlowTop + 12}
                    fill="#b45309"
                    fontSize={9.5}
                    fontFamily="var(--font-sans)"
                    fontWeight={700}
                    opacity={0.9}
                  >
                    Slow (40+ ms)
                  </text>
                )}
                {showHighLagBand && ySlowTop - PAD_TOP >= 14 && (
                  <text
                    x={PAD_LEFT + 6}
                    y={PAD_TOP + 10}
                    fill="#b91c1c"
                    fontSize={9.5}
                    fontFamily="var(--font-sans)"
                    fontWeight={700}
                    opacity={0.9}
                  >
                    High lag (90+ ms)
                  </text>
                )}
              </g>

              {yTicks.map((tick, tickIdx) => {
                const y = yForMs(tick);
                const tickLabel =
                  tickIdx === 0
                    ? "0 ms"
                    : tickIdx === yTicks.length - 1
                      ? `${tick} ms`
                      : String(tick);
                const isFastLine = tick === FAST_THRESHOLD_MS;
                const isSlowLine = tick === SLOW_THRESHOLD_MS;
                const stroke = tickIdx === 0
                  ? "#0f172a"
                  : isFastLine
                    ? "rgba(217,119,6,0.45)"
                    : isSlowLine
                      ? "rgba(220,38,38,0.45)"
                      : "#e2e8f0";
                return (
                  <g key={tick}>
                    <line
                      x1={PAD_LEFT}
                      y1={y}
                      x2={PAD_LEFT + PLOT_WIDTH}
                      y2={y}
                      stroke={stroke}
                      strokeWidth={tickIdx === 0 ? 1.2 : isFastLine || isSlowLine ? 1.1 : 1}
                      strokeDasharray={tickIdx === 0 ? undefined : "4 5"}
                    />
                    <text
                      x={PAD_LEFT - 7}
                      y={y + 3.5}
                      textAnchor="end"
                      fill={isFastLine ? "#b45309" : isSlowLine ? "#b91c1c" : "#475569"}
                      fontSize={10}
                      fontWeight={600}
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
                const width = Math.max(6, bandEnd - bandStart);
                return (
                  <g key={band.incident_id}>
                    <rect
                      data-outage-band="true"
                      x={bandStart}
                      y={PAD_TOP}
                      width={width}
                      height={PLOT_HEIGHT}
                      fill="#dc2626"
                      opacity={0.11}
                    />
                    <line
                      x1={bandStart}
                      y1={PAD_TOP}
                      x2={bandStart + width}
                      y2={PAD_TOP}
                      stroke="#dc2626"
                      strokeWidth={2.5}
                    />
                  </g>
                );
              })}

              {showInternet &&
                anycastSegs.map((seg, idx) =>
                  seg.length >= 2 ? (
                    <path
                      key={`area-${idx}`}
                      d={buildAreaPath(seg)}
                      fill="#16a34a"
                      fillOpacity={0.09}
                    />
                  ) : null,
                )}

              {showIsp &&
                ispSegs.map((seg, idx) =>
                  seg.length >= 2 ? (
                    <path
                      key={`isp-${idx}`}
                      d={monotoneCubicPath(seg)}
                      fill="none"
                      stroke="var(--series-isp)"
                      strokeWidth={2.2}
                      strokeDasharray="6 4"
                      strokeLinecap="round"
                    />
                  ) : (
                    <polygon
                      key={`isp-dot-${idx}`}
                      points={diamondPoints(seg[0].x, seg[0].y, 4)}
                      fill="var(--series-isp)"
                      stroke="#fcfbf9"
                      strokeWidth={1}
                    />
                  ),
                )}

              {showRouter &&
                gatewaySegs.map((seg, idx) =>
                  seg.length >= 2 ? (
                    <path
                      key={`gw-${idx}`}
                      d={monotoneCubicPath(seg)}
                      fill="none"
                      stroke="var(--series-gateway)"
                      strokeWidth={2.0}
                      strokeDasharray="2 4"
                      strokeLinecap="round"
                    />
                  ) : (
                    <rect
                      key={`gw-dot-${idx}`}
                      x={seg[0].x - 3.2}
                      y={seg[0].y - 3.2}
                      width={6.4}
                      height={6.4}
                      rx={1.2}
                      fill="var(--series-gateway)"
                      stroke="#fcfbf9"
                      strokeWidth={1}
                    />
                  ),
                )}

              {showInternet &&
                anycastSegs.map((seg, idx) =>
                  seg.length >= 2 ? (
                    <path
                      key={`any-${idx}`}
                      d={monotoneCubicPath(seg)}
                      fill="none"
                      stroke="var(--series-anycast)"
                      strokeWidth={3.2}
                      strokeLinecap="round"
                    />
                  ) : (
                    <rect
                      key={`any-dot-${idx}`}
                      x={seg[0].x - 3.8}
                      y={seg[0].y - 3.8}
                      width={7.6}
                      height={7.6}
                      rx={1.5}
                      fill="var(--series-anycast)"
                      stroke="#fcfbf9"
                      strokeWidth={1.5}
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
                      y2={yBase}
                      stroke={isSelected ? "#0b7a6e" : "#94a3b8"}
                      strokeWidth={isSelected ? 2 : 1.2}
                      strokeDasharray="2 3"
                    />
                    <rect
                      x={x - 3.5}
                      y={PAD_TOP + 2}
                      width={7}
                      height={7}
                      rx={1.5}
                      fill={isSelected ? "#0b7a6e" : "#0f172a"}
                      stroke="#fcfbf9"
                      strokeWidth={1.5}
                    />
                  </g>
                );
              })}

              {/* Distinct endpoint shapes (WCAG 1.4.1 non-color differentiation) */}
              {!activePoint && latestIspCoord && (
                <polygon
                  points={diamondPoints(latestIspCoord.x, latestIspCoord.y, 4.4)}
                  fill="var(--series-isp)"
                  stroke="#fcfbf9"
                  strokeWidth={1.4}
                  pointerEvents="none"
                />
              )}
              {!activePoint && latestRouterCoord && (
                <rect
                  x={latestRouterCoord.x - 3.6}
                  y={latestRouterCoord.y - 3.6}
                  width={7.2}
                  height={7.2}
                  rx={1.4}
                  fill="var(--series-gateway)"
                  stroke="#fcfbf9"
                  strokeWidth={1.4}
                  pointerEvents="none"
                />
              )}
              {!activePoint && latestAnycastCoord && (
                <line
                  data-live-beacon="true"
                  x1={latestAnycastCoord.x}
                  y1={latestAnycastCoord.y - 9}
                  x2={latestAnycastCoord.x}
                  y2={latestAnycastCoord.y + 9}
                  stroke="#0f172a"
                  strokeWidth={2}
                  pointerEvents="none"
                />
              )}

              {/* Live right-edge value callout pinned inside right gutter */}
              {liveTagText !== null && liveTagY !== null && (
                <g data-live-callout="true" pointerEvents="none">
                  <rect
                    x={PAD_LEFT + PLOT_WIDTH + 6}
                    y={liveTagY - 10}
                    width={46}
                    height={20}
                    rx={6}
                    fill="#0b7a6e"
                  />
                  <text
                    x={PAD_LEFT + PLOT_WIDTH + 29}
                    y={liveTagY + 3.5}
                    textAnchor="middle"
                    fill="#ffffff"
                    fontSize={10.5}
                    fontWeight={700}
                    fontFamily="var(--font-mono)"
                  >
                    {liveTagText}
                  </text>
                </g>
              )}

              {activePoint && (
                <g data-crosshair="true" pointerEvents="none">
                  <line
                    x1={activeX}
                    y1={PAD_TOP}
                    x2={activeX}
                    y2={yBase}
                    stroke="#475569"
                    strokeWidth={1.2}
                    strokeDasharray="3 2"
                  />
                  {showIsp && activePoint.isp_hop_ms !== null && (
                    <polygon
                      points={diamondPoints(activeX, yForMs(activePoint.isp_hop_ms), 4.8)}
                      fill="var(--series-isp)"
                      stroke="#fcfbf9"
                      strokeWidth={1.5}
                    />
                  )}
                  {showRouter && activePoint.gateway_ms !== null && (
                    <rect
                      x={activeX - 4}
                      y={yForMs(activePoint.gateway_ms) - 4}
                      width={8}
                      height={8}
                      rx={1.5}
                      fill="var(--series-gateway)"
                      stroke="#fcfbf9"
                      strokeWidth={1.5}
                    />
                  )}
                  {showInternet && activePoint.anycast_ms !== null && (
                    <rect
                      x={activeX - 4.2}
                      y={yForMs(activePoint.anycast_ms) - 4.2}
                      width={8.4}
                      height={8.4}
                      rx={1.5}
                      fill="var(--series-anycast)"
                      stroke="#fcfbf9"
                      strokeWidth={1.5}
                    />
                  )}
                </g>
              )}

              <text
                x={PAD_LEFT}
                y={CHART_HEIGHT - 7}
                fill="#475569"
                fontSize={10}
                fontFamily="var(--font-mono)"
              >
                {timeFmt(minTs)}
              </text>
              <text
                x={PAD_LEFT + PLOT_WIDTH}
                y={CHART_HEIGHT - 7}
                textAnchor="end"
                fill="#475569"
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
          className="min-h-[18px] flex items-center justify-between gap-2 text-xs font-mono text-ink-2 tabular-nums min-w-0"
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
          {outageBands.length > 0 && (
            <span className="inline-flex items-center gap-1.5 shrink-0 text-danger font-sans font-semibold">
              <svg width="10" height="4" aria-hidden="true">
                <rect x="0" y="0" width="10" height="4" rx="1" fill="#dc2626" />
              </svg>
              <span>Dropout</span>
            </span>
          )}
        </div>
      )}

      <div className="flex flex-wrap items-center justify-between gap-2 pt-2 border-t border-border text-xs text-ink-2">
        <div className="flex flex-wrap items-center gap-1.5">
          <div className="lp-mode-switch" role="group" aria-label="Graph detail mode">
            <button
              type="button"
              className="lp-mode-btn pressable"
              aria-pressed={graphMode === "simple"}
              onClick={() => setGraphMode("simple")}
            >
              Simple
            </button>
            <button
              type="button"
              className="lp-mode-btn pressable"
              aria-pressed={graphMode === "compare"}
              onClick={() => setGraphMode("compare")}
            >
              Compare
            </button>
          </div>

          {graphMode === "compare" && (
            <div className="flex flex-wrap items-center gap-1.5" role="group" aria-label="Toggle graph lines">
              <button
                type="button"
                className="lp-legend-btn pressable"
                aria-pressed={visibleSeries.internet}
                onClick={() => toggleSeries("internet")}
              >
                <svg width="16" height="10" aria-hidden="true">
                  <line x1="0" y1="5" x2="11" y2="5" stroke="var(--series-anycast)" strokeWidth="2.8" strokeLinecap="round" />
                  <rect x="9.5" y="2.3" width="5.4" height="5.4" rx="1" fill="var(--series-anycast)" />
                </svg>
                <span>Internet</span>
              </button>
              <button
                type="button"
                className="lp-legend-btn pressable"
                aria-pressed={visibleSeries.isp}
                onClick={() => toggleSeries("isp")}
              >
                <svg width="16" height="10" aria-hidden="true">
                  <line
                    x1="0"
                    y1="5"
                    x2="11"
                    y2="5"
                    stroke="var(--series-isp)"
                    strokeWidth="2.1"
                    strokeDasharray="4 2.5"
                    strokeLinecap="round"
                  />
                  <polygon points={diamondPoints(12.2, 5, 3.2)} fill="var(--series-isp)" />
                </svg>
                <span>ISP</span>
              </button>
              <button
                type="button"
                className="lp-legend-btn pressable"
                aria-pressed={visibleSeries.router}
                onClick={() => toggleSeries("router")}
              >
                <svg width="16" height="10" aria-hidden="true">
                  <line
                    x1="0"
                    y1="5"
                    x2="11"
                    y2="5"
                    stroke="var(--series-gateway)"
                    strokeWidth="2"
                    strokeDasharray="1.8 3"
                    strokeLinecap="round"
                  />
                  <rect x="9.5" y="2.3" width="5.4" height="5.4" rx="1" fill="var(--series-gateway)" />
                </svg>
                <span>Router</span>
              </button>
            </div>
          )}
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
        <div className="rounded-[10px] border border-border bg-[#f7f8fa] p-3 flex flex-col gap-1.5 text-sm">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span className="font-semibold text-ink">
              {formatMomentTag(selectedMoment.tag)}
            </span>
            <span className="text-xs font-mono text-ink-3 tabular-nums">
              {formatDateTime(selectedMoment.ts_ms)}
            </span>
          </div>
          {selectedMoment.note && (
            <p className="text-sm text-ink m-0" data-selectable="true">
              {selectedMoment.note}
            </p>
          )}
          <div className="flex flex-wrap items-center gap-3 text-xs text-ink-2">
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
            <p className="text-xs text-ink-2 m-0">{selectedVerdict.verdict_text}</p>
          )}
        </div>
      )}
    </section>
  );
}
