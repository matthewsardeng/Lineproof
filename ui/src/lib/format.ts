import type {
  ChainNodeStatus,
  FaultDomain,
  MomentTag,
  ReadinessGrade,
  TimeWindow,
} from "../types/api";

const FAULT_DOMAIN_LABELS: Record<FaultDomain, string> = {
  healthy: "All Systems Healthy",
  local_link: "Local Link Issue",
  router: "Router Issue",
  isp_access: "ISP Line Issue",
  upstream_backbone: "Upstream Backbone",
  dns_resolver: "ISP DNS Slow",
  total_offline: "Offline",
};

const READINESS_LABELS: Record<ReadinessGrade, string> = {
  smooth: "Smooth",
  risky: "Risky",
  disrupted: "Disrupted",
};

const CHAIN_STATUS_LABELS: Record<ChainNodeStatus, string> = {
  healthy: "Healthy",
  degraded: "Degraded",
  down: "Down",
  unknown: "Unknown",
};

const MOMENT_TAG_LABELS: Record<MomentTag, string> = {
  call_froze: "Call froze",
  game_lag: "Game lag",
  page_hung: "Page hung",
  full_drop: "Full drop",
  custom: "Custom",
};

const WINDOW_LABELS: Record<TimeWindow, string> = {
  "1h": "1h",
  "24h": "24h",
  "7d": "7d",
  "30d": "30d",
};

/** Formats a fault attribution domain as a plain-English label. */
export function formatFaultDomain(domain: FaultDomain): string {
  return FAULT_DOMAIN_LABELS[domain];
}

/** Formats an activity readiness grade as a plain-English label. */
export function formatReadinessGrade(grade: ReadinessGrade): string {
  return READINESS_LABELS[grade];
}

/** Formats a 5-node chain health status as a plain-English label. */
export function formatChainStatus(status: ChainNodeStatus): string {
  return CHAIN_STATUS_LABELS[status];
}

/** Formats a lag-moment category tag as a plain-English label. */
export function formatMomentTag(tag: MomentTag): string {
  return MOMENT_TAG_LABELS[tag];
}

/** Formats a lookback window token for controls and summaries. */
export function formatWindow(window: TimeWindow): string {
  return WINDOW_LABELS[window];
}

/** Formats a millisecond latency measurement or returns N/A when unavailable. */
export function formatMs(value: number | null | undefined): string {
  if (value === null || value === undefined || !Number.isFinite(value)) {
    return "N/A";
  }
  return `${value.toFixed(1)} ms`;
}

/** Formats a signed millisecond delta with an explicit `+` sign for positive values. */
export function formatSignedMs(value: number | null | undefined): string {
  if (value === null || value === undefined || !Number.isFinite(value)) {
    return "N/A";
  }
  const rounded = Number(value.toFixed(1));
  if (rounded === 0) {
    return "0.0 ms";
  }
  return rounded > 0 ? `+${rounded.toFixed(1)} ms` : `${rounded.toFixed(1)} ms`;
}

/** Formats a UTC millisecond timestamp as local HH:MM:SS clock time. */
export function formatClockTimeWithSeconds(tsMs: number): string {
  const date = new Date(tsMs);
  if (Number.isNaN(date.getTime())) {
    return "N/A";
  }
  return date.toLocaleTimeString([], {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
    hour12: false,
  });
}

/** Formats a percentage value with one decimal place. */
export function formatPct(value: number | null | undefined): string {
  if (value === null || value === undefined || !Number.isFinite(value)) {
    return "N/A";
  }
  return `${value.toFixed(1)}%`;
}

/** Formats a duration in seconds using compact units. */
export function formatDuration(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds < 0) {
    return "0s";
  }
  const rounded = Math.round(seconds);
  if (rounded < 60) {
    return `${rounded}s`;
  }
  const hours = Math.floor(rounded / 3600);
  const mins = Math.floor((rounded % 3600) / 60);
  const secs = rounded % 60;
  if (hours > 0) {
    return mins > 0 ? `${hours}h ${mins}m` : `${hours}h`;
  }
  return secs > 0 ? `${mins}m ${secs}s` : `${mins}m`;
}

/** Formats a UTC millisecond timestamp as local HH:MM clock time. */
export function formatClockTime(tsMs: number): string {
  const date = new Date(tsMs);
  if (Number.isNaN(date.getTime())) {
    return "N/A";
  }
  return date.toLocaleTimeString([], {
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  });
}

/** Formats a UTC millisecond timestamp as a compact local date and time. */
export function formatDateTime(tsMs: number): string {
  const date = new Date(tsMs);
  if (Number.isNaN(date.getTime())) {
    return "N/A";
  }
  return date.toLocaleString([], {
    month: "short",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  });
}

/** Truncates a SHA-256 hex digest for compact display. */
export function truncateHash(hash: string): string {
  if (!hash) {
    return "N/A";
  }
  if (hash.length <= 16) {
    return hash;
  }
  return `${hash.slice(0, 8)}...${hash.slice(-8)}`;
}
