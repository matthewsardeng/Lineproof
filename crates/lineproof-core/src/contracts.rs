//! Frozen HTTP and SSE API v1 request/response contracts shared across backend and UI tracks.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::blame::{grade_activities, BlameThresholds};
use crate::model::{
    now_utc_ms, ActivityReadiness, AnycastTargetResult, FaultDomain, Incident,
    LedgerVerification, LinkType, MomentTag, ParseEnumError, ProbeSample, ProbeSnapshot,
    UserMoment,
};
use crate::probe::ProbeTickResult;

/// Frozen API contract version identifier.
pub const CONTRACT_VERSION: &str = "v1";

/// Supported lookback windows for timeline, incident, moment, and dossier queries.
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum TimeWindow {
    #[serde(rename = "1h")]
    OneHour,
    #[serde(rename = "24h")]
    OneDay,
    #[serde(rename = "7d")]
    SevenDays,
    #[serde(rename = "30d")]
    ThirtyDays,
}

impl TimeWindow {
    /// Returns the frozen wire string representation.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::OneHour => "1h",
            Self::OneDay => "24h",
            Self::SevenDays => "7d",
            Self::ThirtyDays => "30d",
        }
    }

    /// Returns the window duration in milliseconds.
    pub const fn duration_ms(self) -> i64 {
        match self {
            Self::OneHour => 3_600_000,
            Self::OneDay => 86_400_000,
            Self::SevenDays => 604_800_000,
            Self::ThirtyDays => 2_592_000_000,
        }
    }
}

impl fmt::Display for TimeWindow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for TimeWindow {
    type Err = ParseEnumError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "1h" => Ok(Self::OneHour),
            "24h" => Ok(Self::OneDay),
            "7d" => Ok(Self::SevenDays),
            "30d" => Ok(Self::ThirtyDays),
            other => Err(ParseEnumError {
                kind: "TimeWindow",
                value: other.to_owned(),
            }),
        }
    }
}

/// Execution mode reported by the responding Lineproof node.
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeMode {
    Daemon,
    Desktop,
}

/// Ordered node identifiers for the 5-layer fault attribution strip.
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChainNodeId {
    Device,
    Router,
    IspLine,
    Internet,
    Dns,
}

/// Visual and semantic health state of a single node in the 5-layer chain.
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChainNodeStatus {
    Healthy,
    Degraded,
    Down,
    Unknown,
}

/// `GET /api/status` response compatible with lightweight status widgets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StatusResponse {
    pub online: bool,
    pub fault_domain: FaultDomain,
    pub avg_rtt_ms: Option<f64>,
    pub loss_1h_pct: f64,
    pub outages_24h: usize,
}

/// One layer in the 5-node fault attribution chain.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChainNode {
    pub id: ChainNodeId,
    pub label: String,
    pub status: ChainNodeStatus,
    pub endpoint: Option<String>,
    pub rtt_ms: Option<f64>,
    pub detail: String,
}

/// Runtime metadata describing the active daemon or desktop node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeMetadata {
    pub mode: NodeMode,
    pub version: String,
    pub uptime_s: u64,
    pub interface_name: Option<String>,
    pub link_type: LinkType,
    pub dns_servers: Vec<String>,
}

/// Side-by-side comparison of OS system DNS and direct DNS latency.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DnsComparison {
    pub sys_dns_ms: Option<f64>,
    pub sys_dns_failed: bool,
    pub direct_dns_ms: Option<f64>,
    pub direct_dns_failed: bool,
    pub delta_ms: Option<f64>,
}

/// `GET /api/v1/snapshot` response and SSE `snapshot` event payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SnapshotResponse {
    pub ts_ms: i64,
    pub online: bool,
    pub fault_domain: FaultDomain,
    pub router_healthy: bool,
    pub verdict_text: String,
    pub chain: Vec<ChainNode>,
    pub readiness: ActivityReadiness,
    pub anycast_ms: Option<f64>,
    pub anycast_jitter_ms: Option<f64>,
    pub anycast_loss_pct: f64,
    pub anycast_results: Vec<AnycastTargetResult>,
    pub dns: DnsComparison,
    pub node: NodeMetadata,
}

impl SnapshotResponse {
    /// Builds a frozen v1 snapshot DTO with all five ordered chain nodes from one probe tick.
    pub fn from_tick(tick: &ProbeTickResult, mode: NodeMode, uptime_s: u64) -> Self {
        let s = &tick.snapshot;
        let v = &tick.verdict;
        let online = !matches!(
            v.fault_domain,
            FaultDomain::LocalLink | FaultDomain::TotalOffline
        );

        let device_status = if s.link_up {
            ChainNodeStatus::Healthy
        } else {
            ChainNodeStatus::Down
        };
        let router_status = if !s.link_up || s.gateway_ip.is_none() || s.gateway_lost {
            ChainNodeStatus::Down
        } else if !v.router_healthy {
            ChainNodeStatus::Degraded
        } else {
            ChainNodeStatus::Healthy
        };
        let isp_status = if !s.link_up || v.fault_domain == FaultDomain::TotalOffline {
            ChainNodeStatus::Down
        } else if s.isp_hop_ip.is_none() {
            ChainNodeStatus::Unknown
        } else if s.isp_hop_lost {
            ChainNodeStatus::Down
        } else if v.fault_domain == FaultDomain::IspAccess {
            ChainNodeStatus::Degraded
        } else {
            ChainNodeStatus::Healthy
        };
        let internet_status = if !s.link_up
            || v.fault_domain == FaultDomain::TotalOffline
            || s.anycast_loss_pct >= 100.0
        {
            ChainNodeStatus::Down
        } else if v.fault_domain == FaultDomain::UpstreamBackbone || s.anycast_loss_pct > 0.0 {
            ChainNodeStatus::Degraded
        } else {
            ChainNodeStatus::Healthy
        };
        let dns_status = if !s.link_up || v.fault_domain == FaultDomain::TotalOffline {
            ChainNodeStatus::Down
        } else if s.sys_dns_failed {
            if !s.direct_dns_failed {
                ChainNodeStatus::Down
            } else {
                ChainNodeStatus::Unknown
            }
        } else if v.fault_domain == FaultDomain::DnsResolver {
            ChainNodeStatus::Degraded
        } else {
            ChainNodeStatus::Healthy
        };

        let delta_ms = match (s.sys_dns_ms, s.direct_dns_ms) {
            (Some(sys), Some(direct)) if sys.is_finite() && direct.is_finite() => {
                Some(sys - direct)
            }
            _ => None,
        };

        let chain = vec![
            ChainNode {
                id: ChainNodeId::Device,
                label: "Your Device".to_owned(),
                status: device_status,
                endpoint: tick.topology.interface_name.clone(),
                rtt_ms: None,
                detail: if s.link_up {
                    format!("{} link active", s.link_type.as_str())
                } else {
                    "network adapter link down".to_owned()
                },
            },
            ChainNode {
                id: ChainNodeId::Router,
                label: "Router".to_owned(),
                status: router_status,
                endpoint: s.gateway_ip.clone(),
                rtt_ms: s.gateway_ms,
                detail: match (s.gateway_ip.as_deref(), s.gateway_lost, s.gateway_ms) {
                    (None, _, _) => "no default gateway detected".to_owned(),
                    (Some(_), true, _) => "gateway probes dropped".to_owned(),
                    (Some(_), false, Some(ms)) if v.router_healthy => format!("{ms:.1} ms RTT"),
                    (Some(_), false, Some(ms)) => format!("elevated {ms:.1} ms RTT"),
                    (Some(_), false, None) => "gateway latency unavailable".to_owned(),
                },
            },
            ChainNode {
                id: ChainNodeId::IspLine,
                label: "ISP Line".to_owned(),
                status: isp_status,
                endpoint: s.isp_hop_ip.clone(),
                rtt_ms: s.isp_hop_ms,
                detail: match (s.isp_hop_ip.as_deref(), s.isp_hop_lost, s.isp_hop_ms) {
                    (None, _, _) => "first ISP hop not discovered".to_owned(),
                    (Some(_), true, _) => "ISP hop dropping probes".to_owned(),
                    (Some(_), false, Some(ms)) if v.fault_domain == FaultDomain::IspAccess => {
                        format!("elevated {ms:.1} ms RTT")
                    }
                    (Some(_), false, Some(ms)) => format!("{ms:.1} ms RTT"),
                    (Some(_), false, None) => "ISP hop latency unavailable".to_owned(),
                },
            },
            ChainNode {
                id: ChainNodeId::Internet,
                label: "Internet".to_owned(),
                status: internet_status,
                endpoint: Some("anycast quorum".to_owned()),
                rtt_ms: s.anycast_ms,
                detail: match s.anycast_ms {
                    Some(ms) => format!("{ms:.1} ms avg, {:.1}% loss", s.anycast_loss_pct),
                    None => format!("unreachable ({:.1}% loss)", s.anycast_loss_pct),
                },
            },
            ChainNode {
                id: ChainNodeId::Dns,
                label: "DNS".to_owned(),
                status: dns_status,
                endpoint: tick.topology.dns_servers.first().map(ToString::to_string),
                rtt_ms: s.sys_dns_ms,
                detail: match (s.sys_dns_failed, s.sys_dns_ms, s.direct_dns_ms) {
                    (true, _, Some(d)) => format!("system resolver failed (direct {d:.1} ms)"),
                    (true, _, None) => "system and direct DNS failed".to_owned(),
                    (false, Some(sys), Some(d)) => format!("sys {sys:.1} ms vs direct {d:.1} ms"),
                    (false, Some(sys), None) => format!("sys {sys:.1} ms"),
                    (false, None, _) => "resolver latency unavailable".to_owned(),
                },
            },
        ];

        Self {
            ts_ms: s.ts_ms,
            online,
            fault_domain: v.fault_domain,
            router_healthy: v.router_healthy,
            verdict_text: v.verdict_text.clone(),
            chain,
            readiness: v.readiness.clone(),
            anycast_ms: s.anycast_ms,
            anycast_jitter_ms: s.anycast_jitter_ms,
            anycast_loss_pct: s.anycast_loss_pct,
            anycast_results: s.anycast_results.clone(),
            dns: DnsComparison {
                sys_dns_ms: s.sys_dns_ms,
                sys_dns_failed: s.sys_dns_failed,
                direct_dns_ms: s.direct_dns_ms,
                direct_dns_failed: s.direct_dns_failed,
                delta_ms,
            },
            node: NodeMetadata {
                mode,
                version: crate::VERSION.to_owned(),
                uptime_s,
                interface_name: tick.topology.interface_name.clone(),
                link_type: s.link_type,
                dns_servers: tick
                    .topology
                    .dns_servers
                    .iter()
                    .map(ToString::to_string)
                    .collect(),
            },
        }
    }

    /// Builds a frozen v1 snapshot DTO from a persisted SQLite probe sample.
    pub fn from_sample(sample: &ProbeSample, mode: NodeMode, uptime_s: u64) -> Self {
        let raw_snap = ProbeSnapshot {
            ts_ms: sample.ts_ms,
            link_type: sample.link_type,
            link_up: sample.fault_domain != FaultDomain::LocalLink,
            gateway_ip: sample.gateway_ip.clone(),
            gateway_ms: sample.gateway_ms,
            gateway_lost: sample.gateway_lost,
            isp_hop_ip: sample.isp_hop_ip.clone(),
            isp_hop_ms: sample.isp_hop_ms,
            isp_hop_lost: sample.isp_hop_lost,
            anycast_results: Vec::new(),
            anycast_ms: sample.anycast_ms,
            anycast_jitter_ms: sample.anycast_jitter_ms,
            anycast_loss_pct: sample.anycast_loss_pct,
            sys_dns_ms: sample.sys_dns_ms,
            sys_dns_failed: sample.sys_dns_ms.is_none(),
            direct_dns_ms: sample.direct_dns_ms,
            direct_dns_failed: sample.direct_dns_ms.is_none(),
        };
        let router_healthy = sample.fault_domain != FaultDomain::Router
            && sample.fault_domain != FaultDomain::LocalLink
            && !sample.gateway_lost;
        let delta_ms = match (sample.sys_dns_ms, sample.direct_dns_ms) {
            (Some(sys), Some(direct)) if sys.is_finite() && direct.is_finite() => {
                Some(sys - direct)
            }
            _ => None,
        };
        let online = !matches!(
            sample.fault_domain,
            FaultDomain::LocalLink | FaultDomain::TotalOffline
        );

        let internet_status = if !raw_snap.link_up
            || sample.fault_domain == FaultDomain::TotalOffline
            || sample.anycast_loss_pct >= 100.0
        {
            ChainNodeStatus::Down
        } else if sample.fault_domain == FaultDomain::UpstreamBackbone
            || sample.anycast_loss_pct > 0.0
        {
            ChainNodeStatus::Degraded
        } else {
            ChainNodeStatus::Healthy
        };

        let dns_detail = match (sample.sys_dns_ms, sample.direct_dns_ms) {
            (Some(sys), Some(direct)) => format!("sys {sys:.1} ms vs direct {direct:.1} ms"),
            (Some(sys), None) => format!("sys {sys:.1} ms"),
            (None, Some(direct)) => format!("direct {direct:.1} ms"),
            (None, None) => "resolver latency unavailable".to_owned(),
        };

        Self {
            ts_ms: sample.ts_ms,
            online,
            fault_domain: sample.fault_domain,
            router_healthy,
            verdict_text: sample.verdict_text.clone(),
            chain: vec![
                ChainNode {
                    id: ChainNodeId::Device,
                    label: "Your Device".to_owned(),
                    status: if raw_snap.link_up {
                        ChainNodeStatus::Healthy
                    } else {
                        ChainNodeStatus::Down
                    },
                    endpoint: None,
                    rtt_ms: None,
                    detail: format!("{} link", sample.link_type.as_str()),
                },
                ChainNode {
                    id: ChainNodeId::Router,
                    label: "Router".to_owned(),
                    status: if sample.gateway_lost {
                        ChainNodeStatus::Down
                    } else if !router_healthy {
                        ChainNodeStatus::Degraded
                    } else {
                        ChainNodeStatus::Healthy
                    },
                    endpoint: sample.gateway_ip.clone(),
                    rtt_ms: sample.gateway_ms,
                    detail: sample
                        .gateway_ms
                        .map(|ms| format!("{ms:.1} ms RTT"))
                        .unwrap_or_else(|| "gateway latency unavailable".to_owned()),
                },
                ChainNode {
                    id: ChainNodeId::IspLine,
                    label: "ISP Line".to_owned(),
                    status: if sample.isp_hop_lost {
                        ChainNodeStatus::Down
                    } else if sample.isp_hop_ip.is_none() {
                        ChainNodeStatus::Unknown
                    } else if sample.fault_domain == FaultDomain::IspAccess {
                        ChainNodeStatus::Degraded
                    } else {
                        ChainNodeStatus::Healthy
                    },
                    endpoint: sample.isp_hop_ip.clone(),
                    rtt_ms: sample.isp_hop_ms,
                    detail: sample
                        .isp_hop_ms
                        .map(|ms| format!("{ms:.1} ms RTT"))
                        .unwrap_or_else(|| "ISP hop unavailable".to_owned()),
                },
                ChainNode {
                    id: ChainNodeId::Internet,
                    label: "Internet".to_owned(),
                    status: internet_status,
                    endpoint: Some("anycast quorum".to_owned()),
                    rtt_ms: sample.anycast_ms,
                    detail: sample
                        .anycast_ms
                        .map(|ms| format!("{ms:.1} ms avg, {:.1}% loss", sample.anycast_loss_pct))
                        .unwrap_or_else(|| {
                            format!("unreachable ({:.1}% loss)", sample.anycast_loss_pct)
                        }),
                },
                ChainNode {
                    id: ChainNodeId::Dns,
                    label: "DNS".to_owned(),
                    status: if sample.fault_domain == FaultDomain::DnsResolver {
                        ChainNodeStatus::Degraded
                    } else if sample.sys_dns_ms.is_none() {
                        ChainNodeStatus::Unknown
                    } else {
                        ChainNodeStatus::Healthy
                    },
                    endpoint: None,
                    rtt_ms: sample.sys_dns_ms,
                    detail: dns_detail,
                },
            ],
            readiness: grade_activities(
                &raw_snap,
                sample.fault_domain,
                &BlameThresholds::default(),
            ),
            anycast_ms: sample.anycast_ms,
            anycast_jitter_ms: sample.anycast_jitter_ms,
            anycast_loss_pct: sample.anycast_loss_pct,
            anycast_results: Vec::new(),
            dns: DnsComparison {
                sys_dns_ms: sample.sys_dns_ms,
                sys_dns_failed: raw_snap.sys_dns_failed,
                direct_dns_ms: sample.direct_dns_ms,
                direct_dns_failed: raw_snap.direct_dns_failed,
                delta_ms,
            },
            node: NodeMetadata {
                mode,
                version: crate::VERSION.to_owned(),
                uptime_s,
                interface_name: None,
                link_type: sample.link_type,
                dns_servers: Vec::new(),
            },
        }
    }

    /// Builds an initial waiting snapshot before any probe tick has completed.
    pub fn empty(mode: NodeMode, uptime_s: u64) -> Self {
        let raw_snap = ProbeSnapshot {
            ts_ms: now_utc_ms(),
            link_type: LinkType::Unknown,
            link_up: true,
            gateway_ip: None,
            gateway_ms: None,
            gateway_lost: false,
            isp_hop_ip: None,
            isp_hop_ms: None,
            isp_hop_lost: false,
            anycast_results: Vec::new(),
            anycast_ms: None,
            anycast_jitter_ms: None,
            anycast_loss_pct: 0.0,
            sys_dns_ms: None,
            sys_dns_failed: false,
            direct_dns_ms: None,
            direct_dns_failed: false,
        };
        Self {
            ts_ms: raw_snap.ts_ms,
            online: true,
            fault_domain: FaultDomain::Healthy,
            router_healthy: true,
            verdict_text: "Waiting for first probe tick.".to_owned(),
            chain: vec![
                ChainNode {
                    id: ChainNodeId::Device,
                    label: "Your Device".to_owned(),
                    status: ChainNodeStatus::Unknown,
                    endpoint: None,
                    rtt_ms: None,
                    detail: "awaiting probe".to_owned(),
                },
                ChainNode {
                    id: ChainNodeId::Router,
                    label: "Router".to_owned(),
                    status: ChainNodeStatus::Unknown,
                    endpoint: None,
                    rtt_ms: None,
                    detail: "awaiting probe".to_owned(),
                },
                ChainNode {
                    id: ChainNodeId::IspLine,
                    label: "ISP Line".to_owned(),
                    status: ChainNodeStatus::Unknown,
                    endpoint: None,
                    rtt_ms: None,
                    detail: "awaiting probe".to_owned(),
                },
                ChainNode {
                    id: ChainNodeId::Internet,
                    label: "Internet".to_owned(),
                    status: ChainNodeStatus::Unknown,
                    endpoint: None,
                    rtt_ms: None,
                    detail: "awaiting probe".to_owned(),
                },
                ChainNode {
                    id: ChainNodeId::Dns,
                    label: "DNS".to_owned(),
                    status: ChainNodeStatus::Unknown,
                    endpoint: None,
                    rtt_ms: None,
                    detail: "awaiting probe".to_owned(),
                },
            ],
            readiness: grade_activities(
                &raw_snap,
                FaultDomain::Healthy,
                &BlameThresholds::default(),
            ),
            anycast_ms: None,
            anycast_jitter_ms: None,
            anycast_loss_pct: 0.0,
            anycast_results: Vec::new(),
            dns: DnsComparison {
                sys_dns_ms: None,
                sys_dns_failed: false,
                direct_dns_ms: None,
                direct_dns_failed: false,
                delta_ms: None,
            },
            node: NodeMetadata {
                mode,
                version: crate::VERSION.to_owned(),
                uptime_s,
                interface_name: None,
                link_type: LinkType::Unknown,
                dns_servers: Vec::new(),
            },
        }
    }
}

/// One sampled point in the timeline series.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimelinePoint {
    pub ts_ms: i64,
    pub fault_domain: FaultDomain,
    pub gateway_ms: Option<f64>,
    pub isp_hop_ms: Option<f64>,
    pub anycast_ms: Option<f64>,
    pub anycast_jitter_ms: Option<f64>,
    pub anycast_loss_pct: f64,
    pub sys_dns_ms: Option<f64>,
    pub direct_dns_ms: Option<f64>,
}

/// Incident span rendered as a shaded band on the seismograph timeline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutageBand {
    pub incident_id: i64,
    pub start_ts_ms: i64,
    pub end_ts_ms: Option<i64>,
    pub fault_domain: FaultDomain,
    pub router_healthy: bool,
    pub summary: String,
}

/// Aggregate latency percentiles, loss, and uptime across a timeline window.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PercentileSummary {
    pub sample_count: usize,
    pub p50_ms: Option<f64>,
    pub p95_ms: Option<f64>,
    pub p99_ms: Option<f64>,
    pub avg_loss_pct: f64,
    pub uptime_pct: f64,
}

/// `GET /api/v1/timeline?window=...` response payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimelineResponse {
    pub window: TimeWindow,
    pub start_ts_ms: i64,
    pub end_ts_ms: i64,
    pub points: Vec<TimelinePoint>,
    pub outage_bands: Vec<OutageBand>,
    pub moments: Vec<UserMoment>,
    pub percentiles: PercentileSummary,
}

/// `GET /api/v1/incidents?window=...` response payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IncidentsResponse {
    pub window: TimeWindow,
    pub incidents: Vec<Incident>,
}

/// `GET /api/v1/moments?window=...` response payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MomentsResponse {
    pub window: TimeWindow,
    pub moments: Vec<UserMoment>,
}

/// `POST /api/v1/moments` request body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateMomentRequest {
    pub tag: MomentTag,
    pub note: Option<String>,
}

/// `POST /api/v1/moments` response payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CreateMomentResponse {
    pub moment: UserMoment,
    pub snapshot: SnapshotResponse,
}

/// `POST /api/v1/dossier` request body.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DossierRequest {
    pub window: TimeWindow,
    pub redact: bool,
    pub monthly_fee: Option<f64>,
    pub currency: Option<String>,
    pub isp_name: Option<String>,
}

/// Optional monthly bill proration calculation included in a dossier response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProrationSummary {
    pub monthly_fee: f64,
    pub currency: String,
    pub billing_days: u32,
    pub total_downtime_s: i64,
    pub isp_downtime_s: i64,
    pub isp_downtime_hours: f64,
    pub estimated_credit: f64,
}

/// `POST /api/v1/dossier` response payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DossierResponse {
    pub window: TimeWindow,
    pub generated_at_ms: i64,
    pub redacted: bool,
    pub html: String,
    pub csv: String,
    pub bundle_json: String,
    pub support_script: String,
    pub proration: Option<ProrationSummary>,
    pub ledger_fingerprint: String,
}

/// `GET /api/v1/verify` response payload.
pub type VerifyResponse = LedgerVerification;

/// `GET /api/v1/stream` SSE event frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SseSnapshotEvent {
    pub event: String,
    pub data: SnapshotResponse,
}

/// Standard JSON error envelope returned by HTTP API handlers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiErrorResponse {
    pub error: String,
    pub code: String,
}

/// Canonical route fixtures grouped inside `docs/contracts/api-v1.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApiV1Endpoints {
    pub status: StatusResponse,
    pub snapshot: SnapshotResponse,
    pub timeline: TimelineResponse,
    pub incidents: IncidentsResponse,
    pub moments: MomentsResponse,
    pub create_moment_request: CreateMomentRequest,
    pub create_moment_response: CreateMomentResponse,
    pub dossier_request: DossierRequest,
    pub dossier_response: DossierResponse,
    pub verify: VerifyResponse,
    pub sse_snapshot_event: SseSnapshotEvent,
    pub error: ApiErrorResponse,
}

/// Root document schema for `docs/contracts/api-v1.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApiV1ContractFixture {
    pub contract_version: String,
    pub default_listen: String,
    pub endpoints: ApiV1Endpoints,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blame::evaluate;
    use crate::model::ProbeSnapshot;
    use crate::platform::NetworkTopology;

    const API_V1_JSON: &str = include_str!("../../../docs/contracts/api-v1.json");
    const API_TS: &str = include_str!("../../../ui/src/types/api.ts");

    #[test]
    fn api_v1_fixture_round_trips_identically() {
        let raw_value: serde_json::Value = serde_json::from_str(API_V1_JSON).unwrap();
        let parsed: ApiV1ContractFixture = serde_json::from_value(raw_value.clone()).unwrap();
        let reencoded = serde_json::to_value(&parsed).unwrap();
        assert_eq!(reencoded, raw_value);
        assert_eq!(parsed.contract_version, CONTRACT_VERSION);
        assert_eq!(parsed.default_listen, "127.0.0.1:7420");
        assert_eq!(parsed.endpoints.snapshot.chain.len(), 5);
        assert_eq!(parsed.endpoints.sse_snapshot_event.event, "snapshot");
    }

    #[test]
    fn time_window_parses_and_reports_durations() {
        assert_eq!("1h".parse::<TimeWindow>().unwrap(), TimeWindow::OneHour);
        assert_eq!(TimeWindow::OneDay.duration_ms(), 86_400_000);
        assert_eq!(TimeWindow::SevenDays.as_str(), "7d");
        assert_eq!(TimeWindow::ThirtyDays.duration_ms(), 2_592_000_000);
        assert!("15m".parse::<TimeWindow>().is_err());
    }

    #[test]
    fn snapshot_from_tick_maps_chain_states_across_fault_domains() {
        let base_topo = NetworkTopology {
            interface_name: Some("wlp62s0".to_owned()),
            link_type: LinkType::Wifi,
            link_up: true,
            gateway_ip: Some("192.168.1.1".parse().unwrap()),
            dns_servers: vec!["192.168.1.1".parse().unwrap()],
        };
        let base_snap = ProbeSnapshot {
            ts_ms: 1_700_000_000_000,
            link_type: LinkType::Wifi,
            link_up: true,
            gateway_ip: Some("192.168.1.1".to_owned()),
            gateway_ms: Some(1.4),
            gateway_lost: false,
            isp_hop_ip: Some("10.56.0.1".to_owned()),
            isp_hop_ms: Some(9.2),
            isp_hop_lost: false,
            anycast_results: vec![
                AnycastTargetResult {
                    target: "1.1.1.1:443".to_owned(),
                    rtt_ms: Some(18.0),
                    reachable: true,
                },
                AnycastTargetResult {
                    target: "8.8.8.8:443".to_owned(),
                    rtt_ms: Some(20.0),
                    reachable: true,
                },
                AnycastTargetResult {
                    target: "9.9.9.9:443".to_owned(),
                    rtt_ms: Some(22.0),
                    reachable: true,
                },
            ],
            anycast_ms: Some(20.0),
            anycast_jitter_ms: Some(1.5),
            anycast_loss_pct: 0.0,
            sys_dns_ms: Some(25.0),
            sys_dns_failed: false,
            direct_dns_ms: Some(16.0),
            direct_dns_failed: false,
        };

        let healthy = SnapshotResponse::from_tick(
            &ProbeTickResult {
                topology: base_topo.clone(),
                snapshot: base_snap.clone(),
                verdict: evaluate(&base_snap),
            },
            NodeMode::Daemon,
            120,
        );
        assert!(healthy.online);
        assert_eq!(healthy.chain.len(), 5);
        assert_eq!(healthy.chain[0].id, ChainNodeId::Device);
        assert_eq!(healthy.chain[1].id, ChainNodeId::Router);
        assert_eq!(healthy.chain[2].id, ChainNodeId::IspLine);
        assert_eq!(healthy.chain[3].id, ChainNodeId::Internet);
        assert_eq!(healthy.chain[4].id, ChainNodeId::Dns);
        assert!(healthy
            .chain
            .iter()
            .all(|n| n.status == ChainNodeStatus::Healthy));
        assert_eq!(healthy.dns.delta_ms, Some(9.0));

        let mut isp_bad = base_snap.clone();
        isp_bad.isp_hop_lost = true;
        isp_bad.isp_hop_ms = None;
        let isp_snap = SnapshotResponse::from_tick(
            &ProbeTickResult {
                topology: base_topo.clone(),
                snapshot: isp_bad.clone(),
                verdict: evaluate(&isp_bad),
            },
            NodeMode::Desktop,
            5,
        );
        assert_eq!(isp_snap.fault_domain, FaultDomain::IspAccess);
        assert_eq!(isp_snap.chain[1].status, ChainNodeStatus::Healthy);
        assert_eq!(isp_snap.chain[2].status, ChainNodeStatus::Down);

        let mut dns_bad = base_snap.clone();
        dns_bad.sys_dns_failed = true;
        dns_bad.sys_dns_ms = None;
        let dns_snap = SnapshotResponse::from_tick(
            &ProbeTickResult {
                topology: base_topo.clone(),
                snapshot: dns_bad.clone(),
                verdict: evaluate(&dns_bad),
            },
            NodeMode::Daemon,
            5,
        );
        assert_eq!(dns_snap.fault_domain, FaultDomain::DnsResolver);
        assert_eq!(dns_snap.chain[4].status, ChainNodeStatus::Down);

        let mut router_bad = base_snap.clone();
        router_bad.gateway_ms = Some(85.0);
        let router_snap = SnapshotResponse::from_tick(
            &ProbeTickResult {
                topology: base_topo.clone(),
                snapshot: router_bad.clone(),
                verdict: evaluate(&router_bad),
            },
            NodeMode::Daemon,
            5,
        );
        assert_eq!(router_snap.fault_domain, FaultDomain::Router);
        assert_eq!(router_snap.chain[1].status, ChainNodeStatus::Degraded);

        let mut offline = base_snap;
        offline.link_up = false;
        let offline_snap = SnapshotResponse::from_tick(
            &ProbeTickResult {
                topology: base_topo,
                snapshot: offline.clone(),
                verdict: evaluate(&offline),
            },
            NodeMode::Daemon,
            5,
        );
        assert!(!offline_snap.online);
        assert_eq!(offline_snap.chain[0].status, ChainNodeStatus::Down);
    }

    #[test]
    fn snapshot_from_sample_maps_loss_and_dns_detail_consistently() {
        let mut sample = crate::model::ProbeSample {
            id: 1,
            ts_ms: 1_700_000_000_000,
            fault_domain: FaultDomain::Healthy,
            link_type: LinkType::Wifi,
            gateway_ip: Some("192.168.1.1".to_owned()),
            gateway_ms: Some(1.5),
            gateway_lost: false,
            isp_hop_ip: Some("10.10.0.1".to_owned()),
            isp_hop_ms: Some(9.0),
            isp_hop_lost: false,
            anycast_ms: Some(25.0),
            anycast_jitter_ms: Some(2.0),
            anycast_loss_pct: 33.3,
            sys_dns_ms: Some(22.0),
            direct_dns_ms: Some(16.0),
            verdict_text: "Partial loss.".to_owned(),
        };
        let partial = SnapshotResponse::from_sample(&sample, NodeMode::Daemon, 10);
        assert_eq!(partial.chain[3].status, ChainNodeStatus::Degraded);
        assert_eq!(partial.chain[4].detail, "sys 22.0 ms vs direct 16.0 ms");
        assert_eq!(partial.dns.delta_ms, Some(6.0));

        sample.anycast_loss_pct = 100.0;
        sample.anycast_ms = None;
        let down = SnapshotResponse::from_sample(&sample, NodeMode::Desktop, 20);
        assert_eq!(down.chain[3].status, ChainNodeStatus::Down);
        assert_eq!(down.node.mode, NodeMode::Desktop);

        let empty = SnapshotResponse::empty(NodeMode::Daemon, 0);
        assert_eq!(empty.chain.len(), 5);
        assert_eq!(empty.verdict_text, "Waiting for first probe tick.");
    }

    #[test]
    fn typescript_contract_mirrors_rust_types_without_em_dashes() {
        assert!(!API_V1_JSON.contains('\u{2014}'));
        assert!(!API_TS.contains('\u{2014}'));

        for symbol in [
            "export type FaultDomain",
            "export type ReadinessGrade",
            "export type LinkType",
            "export type MomentTag",
            "export type TimeWindow",
            "export type NodeMode",
            "export type ChainNodeId",
            "export type ChainNodeStatus",
            "export interface StatusResponse",
            "export interface ChainNode",
            "export interface NodeMetadata",
            "export interface DnsComparison",
            "export interface ActivityReadiness",
            "export interface AnycastTargetResult",
            "export interface SnapshotResponse",
            "export interface TimelinePoint",
            "export interface OutageBand",
            "export interface PercentileSummary",
            "export interface TimelineResponse",
            "export interface Incident",
            "export interface IncidentsResponse",
            "export interface UserMoment",
            "export interface MomentsResponse",
            "export interface CreateMomentRequest",
            "export interface CreateMomentResponse",
            "export interface DossierRequest",
            "export interface ProrationSummary",
            "export interface DossierResponse",
            "export interface VerifyResponse",
            "export interface SseSnapshotEvent",
            "export interface ApiErrorResponse",
        ] {
            assert!(
                API_TS.contains(symbol),
                "ui/src/types/api.ts missing symbol: {symbol}"
            );
        }

        for literal in [
            "\"healthy\"",
            "\"local_link\"",
            "\"router\"",
            "\"isp_access\"",
            "\"upstream_backbone\"",
            "\"dns_resolver\"",
            "\"total_offline\"",
            "\"smooth\"",
            "\"risky\"",
            "\"disrupted\"",
            "\"ethernet\"",
            "\"wifi\"",
            "\"unknown\"",
            "\"call_froze\"",
            "\"game_lag\"",
            "\"page_hung\"",
            "\"full_drop\"",
            "\"custom\"",
            "\"1h\"",
            "\"24h\"",
            "\"7d\"",
            "\"30d\"",
            "\"daemon\"",
            "\"desktop\"",
            "\"device\"",
            "\"isp_line\"",
            "\"internet\"",
            "\"dns\"",
            "\"degraded\"",
            "\"down\"",
        ] {
            assert!(
                API_TS.contains(literal),
                "ui/src/types/api.ts missing literal: {literal}"
            );
        }
    }
}
