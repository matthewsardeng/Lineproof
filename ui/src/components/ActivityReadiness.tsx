import type { FaultDomain, ReadinessGrade, SnapshotResponse } from "../types/api";
import { formatReadinessGrade } from "../lib/format";
import {
  AlertTriangleIcon,
  CheckCircleIcon,
  GamepadIcon,
  GlobeIcon,
  PlayIcon,
  VideoIcon,
  XCircleIcon,
} from "./Icons";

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
      return <VideoIcon size={18} />;
    case "gaming":
      return <GamepadIcon size={18} />;
    case "streaming":
      return <PlayIcon size={18} />;
    case "browsing":
      return <GlobeIcon size={18} />;
  }
}

function gradeBadgeClass(grade: ReadinessGrade): string {
  switch (grade) {
    case "smooth":
      return "lp-badge lp-badge-success";
    case "risky":
      return "lp-badge lp-badge-warn";
    case "disrupted":
      return "lp-badge lp-badge-danger";
  }
}

function gradeIcon(grade: ReadinessGrade) {
  switch (grade) {
    case "smooth":
      return <CheckCircleIcon size={14} />;
    case "risky":
      return <AlertTriangleIcon size={14} />;
    case "disrupted":
      return <XCircleIcon size={14} />;
  }
}

function reasonForActivity(
  key: ActivityKey,
  grade: ReadinessGrade,
  faultDomain: FaultDomain,
  lossPct: number,
  jitterMs: number | null,
  dnsDeltaMs: number | null,
): string {
  if (grade === "smooth") {
    if (key === "browsing") {
      return "Lookups and pages respond steadily.";
    }
    if (key === "streaming") {
      return "Buffering margin absorbs minor jitter.";
    }
    return "Low jitter and steady delivery.";
  }

  if (faultDomain === "total_offline" || faultDomain === "local_link") {
    return "Local link or upstream path is down.";
  }
  if (faultDomain === "router") {
    return "Home router latency or drops detected.";
  }
  if (faultDomain === "isp_access") {
    return grade === "disrupted"
      ? `ISP first-hop drops (${lossPct.toFixed(1)}% loss).`
      : "ISP first-hop instability may stall bursts.";
  }
  if (faultDomain === "dns_resolver" && key === "browsing") {
    return dnsDeltaMs !== null
      ? `System DNS trails direct by ${dnsDeltaMs.toFixed(1)} ms.`
      : "System DNS resolver is slow or failing.";
  }
  if (lossPct > 0) {
    return `Packet loss at ${lossPct.toFixed(1)}% affects stability.`;
  }
  if (jitterMs !== null && jitterMs > 15) {
    return `Jitter at ${jitterMs.toFixed(1)} ms causes uneven timing.`;
  }
  return grade === "disrupted"
    ? "Connection is unreliable for real-time use."
    : "Expect occasional pauses or stutters.";
}

export interface ActivityReadinessProps {
  snapshot: SnapshotResponse;
}

/** Renders 4 plain-English activity readiness tiles backed by live probe metrics. */
export function ActivityReadiness({ snapshot }: ActivityReadinessProps) {
  return (
    <section aria-label="Activity readiness">
      <div className="flex items-center justify-between gap-2 mb-3">
        <h2 className="text-base font-semibold text-ink m-0">Activity readiness</h2>
        <span className="text-xs text-ink-muted">Live impact estimate</span>
      </div>
      <div className="lp-readiness-grid">
        {ACTIVITIES.map(({ key, label }) => {
          const grade = snapshot.readiness[key];
          const reason = reasonForActivity(
            key,
            grade,
            snapshot.fault_domain,
            snapshot.anycast_loss_pct,
            snapshot.anycast_jitter_ms,
            snapshot.dns.delta_ms,
          );
          return (
            <article
              key={key}
              aria-label={label}
              className="lp-surface p-4 flex flex-col gap-2"
            >
              <div className="flex items-center gap-2 text-sm font-semibold text-ink">
                <span className="text-ink-muted shrink-0">{activityIcon(key)}</span>
                <span>{label}</span>
              </div>
              <div>
                <span className={gradeBadgeClass(grade)}>
                  {gradeIcon(grade)}
                  <span>{formatReadinessGrade(grade)}</span>
                </span>
              </div>
              <p className="text-xs text-ink-muted leading-relaxed m-0">{reason}</p>
            </article>
          );
        })}
      </div>
    </section>
  );
}
