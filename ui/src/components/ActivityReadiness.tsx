import type { FaultDomain, ReadinessGrade, SnapshotResponse } from "../types/api";
import { formatReadinessGrade } from "../lib/format";
import { GamepadIcon, GlobeIcon, PlayIcon, VideoIcon } from "./Icons";

type ActivityKey = "video_calls" | "gaming" | "streaming" | "browsing";

const TOTAL_TICKS = 16;

const ACTIVITIES: { key: ActivityKey; label: string }[] = [
  { key: "video_calls", label: "Video Calls" },
  { key: "gaming", label: "Gaming" },
  { key: "streaming", label: "Streaming" },
  { key: "browsing", label: "Browsing" },
];

function activityIcon(key: ActivityKey) {
  switch (key) {
    case "video_calls":
      return <VideoIcon size={17} />;
    case "gaming":
      return <GamepadIcon size={17} />;
    case "streaming":
      return <PlayIcon size={17} />;
    case "browsing":
      return <GlobeIcon size={17} />;
  }
}

function gradeMeta(grade: ReadinessGrade): {
  textClass: string;
  bubbleClass: string;
  tickClass: string;
  filledTicks: number;
  score: number;
} {
  switch (grade) {
    case "smooth":
      return {
        textClass: "lp-status-ok",
        bubbleClass: "lp-icon-bubble",
        tickClass: "lp-tick lp-tick-emerald",
        filledTicks: TOTAL_TICKS,
        score: 100,
      };
    case "risky":
      return {
        textClass: "lp-status-warn",
        bubbleClass: "lp-icon-bubble lp-icon-bubble-warn",
        tickClass: "lp-tick lp-tick-warn",
        filledTicks: 9,
        score: 55,
      };
    case "disrupted":
      return {
        textClass: "lp-status-danger",
        bubbleClass: "lp-icon-bubble lp-icon-bubble-danger",
        tickClass: "lp-tick lp-tick-danger",
        filledTicks: 3,
        score: 18,
      };
  }
}

function reasonForDegradedActivity(
  key: ActivityKey,
  grade: ReadinessGrade,
  faultDomain: FaultDomain,
  lossPct: number,
  jitterMs: number | null,
  dnsDeltaMs: number | null,
): string | null {
  if (grade === "smooth") {
    return null;
  }
  if (faultDomain === "total_offline" || faultDomain === "local_link") {
    return "Local link or upstream path is down.";
  }
  if (faultDomain === "router") {
    return "Home router lag or drops detected.";
  }
  if (faultDomain === "isp_access") {
    return grade === "disrupted"
      ? `ISP line drops (${lossPct.toFixed(1)}% lost).`
      : "ISP instability may freeze calls or games.";
  }
  if (faultDomain === "dns_resolver" && key === "browsing") {
    return dnsDeltaMs !== null
      ? `Website lookup trails by ${dnsDeltaMs.toFixed(1)} ms.`
      : "Website lookup (DNS) is failing.";
  }
  if (lossPct > 0) {
    return `${lossPct.toFixed(1)}% packet loss.`;
  }
  if (jitterMs !== null && jitterMs > 15) {
    return `${jitterMs.toFixed(1)} ms jitter.`;
  }
  return grade === "disrupted" ? "Unreliable for real-time use." : "Occasional stutters.";
}

export interface ActivityReadinessProps {
  snapshot: SnapshotResponse;
}

/** Renders 4 everyday activity readiness tiles with bubbly circular icons and slim 16-tick meters. */
export function ActivityReadiness({ snapshot }: ActivityReadinessProps) {
  return (
    <section aria-label="Activity readiness" className="lp-readiness-grid">
      {ACTIVITIES.map(({ key, label }) => {
        const grade = snapshot.readiness[key];
        const meta = gradeMeta(grade);
        const reason = reasonForDegradedActivity(
          key,
          grade,
          snapshot.fault_domain,
          snapshot.anycast_loss_pct,
          snapshot.anycast_jitter_ms,
          snapshot.dns.delta_ms,
        );
        return (
          <article key={key} aria-label={label} className="lp-card lp-readiness-card">
            <div className="flex items-center justify-between gap-2">
              <span className="inline-flex items-center gap-2.5 text-sm font-medium text-ink">
                <span className={meta.bubbleClass}>{activityIcon(key)}</span>
                <span>{label}</span>
              </span>
              <span className={`text-xs font-semibold ${meta.textClass}`}>
                {formatReadinessGrade(grade)}
              </span>
            </div>

            <div
              className="lp-mini-meter"
              role="meter"
              aria-label={`${label} quality`}
              aria-valuenow={meta.score}
              aria-valuemin={0}
              aria-valuemax={100}
            >
              {Array.from({ length: TOTAL_TICKS }, (_, idx) => (
                <span
                  key={idx}
                  className={idx < meta.filledTicks ? meta.tickClass : "lp-tick"}
                  aria-hidden="true"
                />
              ))}
            </div>

            {reason && <p className="text-xs text-ink-2 leading-snug m-0">{reason}</p>}
          </article>
        );
      })}
    </section>
  );
}
