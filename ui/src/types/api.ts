/** Frozen API v1 contract mirroring `crates/lineproof-core/src/contracts.rs` and `docs/contracts/api-v1.json`. */

export const CONTRACT_VERSION = "v1" as const;
export const DEFAULT_LISTEN = "127.0.0.1:7420" as const;

/** Fault attribution domain across the 5-layer local-to-upstream path. */
export type FaultDomain =
  | "healthy"
  | "local_link"
  | "router"
  | "isp_access"
  | "upstream_backbone"
  | "dns_resolver"
  | "total_offline";

/** Plain-English readiness rating for a user activity. */
export type ReadinessGrade = "smooth" | "risky" | "disrupted";

/** Physical link medium reported by the host network adapter. */
export type LinkType = "ethernet" | "wifi" | "unknown";

/** Category tag attached when a user bookmarks a perceived lag moment. */
export type MomentTag =
  | "call_froze"
  | "game_lag"
  | "page_hung"
  | "full_drop"
  | "custom";

/** Supported lookback windows for timeline, incident, moment, and dossier queries. */
export type TimeWindow = "1h" | "24h" | "7d" | "30d";

/** Execution mode reported by the responding Lineproof node. */
export type NodeMode = "daemon" | "desktop";

/** Ordered node identifiers for the 5-layer fault attribution strip. */
export type ChainNodeId = "device" | "router" | "isp_line" | "internet" | "dns";

/** Visual and semantic health state of a single node in the 5-layer chain. */
export type ChainNodeStatus = "healthy" | "degraded" | "down" | "unknown";

/** `GET /api/status` response payload. */
export interface StatusResponse {
  online: boolean;
  fault_domain: FaultDomain;
  avg_rtt_ms: number | null;
  loss_1h_pct: number;
  outages_24h: number;
}

/** One layer in the 5-node fault attribution chain. */
export interface ChainNode {
  id: ChainNodeId;
  label: string;
  status: ChainNodeStatus;
  endpoint: string | null;
  rtt_ms: number | null;
  detail: string;
}

/** Runtime metadata describing the active daemon or desktop node. */
export interface NodeMetadata {
  mode: NodeMode;
  version: string;
  uptime_s: number;
  interface_name: string | null;
  link_type: LinkType;
  dns_servers: string[];
}

/** Side-by-side comparison of OS system DNS and direct DNS latency. */
export interface DnsComparison {
  sys_dns_ms: number | null;
  sys_dns_failed: boolean;
  direct_dns_ms: number | null;
  direct_dns_failed: boolean;
  delta_ms: number | null;
}

/** Human-facing readiness ratings derived from a probe snapshot. */
export interface ActivityReadiness {
  video_calls: ReadinessGrade;
  gaming: ReadinessGrade;
  streaming: ReadinessGrade;
  browsing: ReadinessGrade;
}

/** Probe outcome for a single upstream anycast target. */
export interface AnycastTargetResult {
  target: string;
  rtt_ms: number | null;
  reachable: boolean;
}

/** `GET /api/v1/snapshot` response and SSE `snapshot` event payload. */
export interface SnapshotResponse {
  ts_ms: number;
  online: boolean;
  fault_domain: FaultDomain;
  router_healthy: boolean;
  verdict_text: string;
  chain: ChainNode[];
  readiness: ActivityReadiness;
  anycast_ms: number | null;
  anycast_jitter_ms: number | null;
  anycast_loss_pct: number;
  anycast_results: AnycastTargetResult[];
  dns: DnsComparison;
  node: NodeMetadata;
}

/** One sampled point in the timeline series. */
export interface TimelinePoint {
  ts_ms: number;
  fault_domain: FaultDomain;
  gateway_ms: number | null;
  isp_hop_ms: number | null;
  anycast_ms: number | null;
  anycast_jitter_ms: number | null;
  anycast_loss_pct: number;
  sys_dns_ms: number | null;
  direct_dns_ms: number | null;
}

/** Incident span rendered as a shaded band on the seismograph timeline. */
export interface OutageBand {
  incident_id: number;
  start_ts_ms: number;
  end_ts_ms: number | null;
  fault_domain: FaultDomain;
  router_healthy: boolean;
  summary: string;
}

/** Aggregate latency percentiles, loss, and uptime across a timeline window. */
export interface PercentileSummary {
  sample_count: number;
  p50_ms: number | null;
  p95_ms: number | null;
  p99_ms: number | null;
  avg_loss_pct: number;
  uptime_pct: number;
}

/** Persisted row from the `incidents` table. */
export interface Incident {
  id: number;
  start_ts_ms: number;
  end_ts_ms: number | null;
  duration_s: number;
  fault_domain: FaultDomain;
  peak_loss_pct: number;
  peak_rtt_ms: number | null;
  router_healthy: boolean;
  summary: string;
}

/** Persisted row from the `user_moments` table. */
export interface UserMoment {
  id: number;
  ts_ms: number;
  tag: MomentTag;
  note: string | null;
  linked_incident_id: number | null;
  verdict_snapshot_json: string;
}

/** `GET /api/v1/timeline?window=...` response payload. */
export interface TimelineResponse {
  window: TimeWindow;
  start_ts_ms: number;
  end_ts_ms: number;
  points: TimelinePoint[];
  outage_bands: OutageBand[];
  moments: UserMoment[];
  percentiles: PercentileSummary;
}

/** `GET /api/v1/incidents?window=...` response payload. */
export interface IncidentsResponse {
  window: TimeWindow;
  incidents: Incident[];
}

/** `GET /api/v1/moments?window=...` response payload. */
export interface MomentsResponse {
  window: TimeWindow;
  moments: UserMoment[];
}

/** `POST /api/v1/moments` request body. */
export interface CreateMomentRequest {
  tag: MomentTag;
  note: string | null;
}

/** `POST /api/v1/moments` response payload. */
export interface CreateMomentResponse {
  moment: UserMoment;
  snapshot: SnapshotResponse;
}

/** `POST /api/v1/dossier` request body. */
export interface DossierRequest {
  window: TimeWindow;
  redact: boolean;
  monthly_fee: number | null;
  currency: string | null;
  isp_name: string | null;
}

/** Optional monthly bill proration calculation included in a dossier response. */
export interface ProrationSummary {
  monthly_fee: number;
  currency: string;
  billing_days: number;
  total_downtime_s: number;
  isp_downtime_s: number;
  isp_downtime_hours: number;
  estimated_credit: number;
}

/** `POST /api/v1/dossier` response payload. */
export interface DossierResponse {
  window: TimeWindow;
  generated_at_ms: number;
  redacted: boolean;
  html: string;
  csv: string;
  bundle_json: string;
  support_script: string;
  proration: ProrationSummary | null;
  ledger_fingerprint: string;
}

/** `GET /api/v1/verify` response payload. */
export interface VerifyResponse {
  valid: boolean;
  entries_checked: number;
  head_hash: string;
  first_broken_seq: number | null;
}

/** `GET /api/v1/stream` SSE event frame. */
export interface SseSnapshotEvent {
  event: string;
  data: SnapshotResponse;
}

/** Standard JSON error envelope returned by HTTP API handlers. */
export interface ApiErrorResponse {
  error: string;
  code: string;
}
