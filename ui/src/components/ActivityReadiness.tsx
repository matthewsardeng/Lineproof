import type { FaultDomain, ReadinessGrade, SnapshotResponse } from "../types/api";
import { formatReadinessGrade } from "../lib/format";
import { GamepadIcon, GlobeIcon, PlayIcon, VideoIcon } from "./Icons";

type ActivityKey = "video_calls" | "gaming" | "streaming" | "browsing";

const ACTIVITIES: { key: ActivityKey; label: string }[] = [
  { key: "video_calls", label: "Video Calls" },
  { key: "gaming", label: "Gaming" },
  { key: "streaming", label: "Streaming" },
  { key: "browsing", label: "Browsing" },
];

function activityIcon(key: ActivityKey) {
  switch (key) {
    case "video_calls":
      return <VideoIcon size={16} />;
    case "gaming":
      return <GamepadIcon size={16} />;
    case "streaming":
      return <PlayIcon size={16} />;
    case "browsing":
      return <GlobeIcon size={16} />;
  }
}

function gradeMeta(grade: ReadinessGrade): {
  textClass: string;
  bubbleClass: string;
  fillClass: string;
  score: number;
} {
  switch (grade) {
    case "smooth":
      return {
        textClass: "lp-status-ok",
        bubbleClass: "lp-icon-bubble",
        fillClass: "lp-meter-fill lp-thin-bar-ok",
        score: 100,
      };
    case "risky":
      return {
        textClass: "lp-status-warn",
        bubbleClass: "lp-icon-bubble lp-icon-bubble-warn",
        fillClass: "lp-meter-fill lp-thin-bar-warn",
        score: 55,
      };
    case "disrupted":
      return {
        textClass: "lp-status-danger",
        bubbleClass: "lp-icon-bubble lp-icon-bubble-danger",
        fillClass: "lp-meter-fill lp-thin-bar-danger",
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

/** Airy 2-column everyday activity readiness grid with slim linear quality meters. */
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
          <article key={key} aria-label={label} className="lp-readiness-card">
            <div className="flex items-center justify-between gap-3">
              <span className="inline-flex items-center gap-2.5 text-sm font-semibold text-ink">
                <span className={meta.bubbleClass}>{activityIcon(key)}</span>
                <span>{label}</span>
              </span>
              <span className={`text-xs font-semibold ${meta.textClass}`}>
                {formatReadinessGrade(grade)}
              </span>
            </div>

            <div
              className="lp-meter-track"
              role="meter"
              aria-label={`${label} quality`}
              aria-valuenow={meta.score}
              aria-valuemin={0}
              aria-valuemax={100}
            >
              <div
                className={meta.fillClass}
                style={{ width: `${meta.score}%` }}
                aria-hidden="true"
              />
            </div>

            {reason && <p className="text-xs text-ink-2 leading-relaxed m-0">{reason}</p>}
          </article>
        );
      })}
    </section>
  );
}
