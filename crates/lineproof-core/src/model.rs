//! Frozen domain enums, probe snapshot inputs, and persistence record models.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// Error returned when parsing a persisted enum string outside the frozen contract.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("invalid {kind} value: {value}")]
pub struct ParseEnumError {
    pub kind: &'static str,
    pub value: String,
}

/// Fault attribution domain across the 5-layer local-to-upstream path.
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FaultDomain {
    Healthy,
    LocalLink,
    Router,
    IspAccess,
    UpstreamBackbone,
    DnsResolver,
    TotalOffline,
}

impl FaultDomain {
    /// Returns the frozen `snake_case` wire and storage representation.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Healthy => "healthy",
            Self::LocalLink => "local_link",
            Self::Router => "router",
            Self::IspAccess => "isp_access",
            Self::UpstreamBackbone => "upstream_backbone",
            Self::DnsResolver => "dns_resolver",
            Self::TotalOffline => "total_offline",
        }
    }

    /// Returns `true` when the domain represents any degraded network condition.
    pub const fn is_degraded(self) -> bool {
        !matches!(self, Self::Healthy)
    }
}

impl fmt::Display for FaultDomain {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for FaultDomain {
    type Err = ParseEnumError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "healthy" => Ok(Self::Healthy),
            "local_link" => Ok(Self::LocalLink),
            "router" => Ok(Self::Router),
            "isp_access" => Ok(Self::IspAccess),
            "upstream_backbone" => Ok(Self::UpstreamBackbone),
            "dns_resolver" => Ok(Self::DnsResolver),
            "total_offline" => Ok(Self::TotalOffline),
            other => Err(ParseEnumError {
                kind: "FaultDomain",
                value: other.to_owned(),
            }),
        }
    }
}

/// Plain-English readiness rating for a user activity.
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadinessGrade {
    Smooth,
    Risky,
    Disrupted,
}

impl ReadinessGrade {
    /// Returns the frozen `snake_case` wire and storage representation.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Smooth => "smooth",
            Self::Risky => "risky",
            Self::Disrupted => "disrupted",
        }
    }
}

impl fmt::Display for ReadinessGrade {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ReadinessGrade {
    type Err = ParseEnumError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "smooth" => Ok(Self::Smooth),
            "risky" => Ok(Self::Risky),
            "disrupted" => Ok(Self::Disrupted),
            other => Err(ParseEnumError {
                kind: "ReadinessGrade",
                value: other.to_owned(),
            }),
        }
    }
}

/// Physical link medium reported by the host network adapter.
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkType {
    Ethernet,
    Wifi,
    Unknown,
}

impl LinkType {
    /// Returns the frozen `snake_case` wire and storage representation.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ethernet => "ethernet",
            Self::Wifi => "wifi",
            Self::Unknown => "unknown",
        }
    }
}

impl fmt::Display for LinkType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for LinkType {
    type Err = ParseEnumError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "ethernet" => Ok(Self::Ethernet),
            "wifi" => Ok(Self::Wifi),
            "unknown" => Ok(Self::Unknown),
            other => Err(ParseEnumError {
                kind: "LinkType",
                value: other.to_owned(),
            }),
        }
    }
}

/// Category tag attached when a user bookmarks a perceived lag moment.
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MomentTag {
    CallFroze,
    GameLag,
    PageHung,
    FullDrop,
    Custom,
}

impl MomentTag {
    /// Returns the frozen `snake_case` wire and storage representation.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CallFroze => "call_froze",
            Self::GameLag => "game_lag",
            Self::PageHung => "page_hung",
            Self::FullDrop => "full_drop",
            Self::Custom => "custom",
        }
    }
}

impl fmt::Display for MomentTag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for MomentTag {
    type Err = ParseEnumError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "call_froze" => Ok(Self::CallFroze),
            "game_lag" => Ok(Self::GameLag),
            "page_hung" => Ok(Self::PageHung),
            "full_drop" => Ok(Self::FullDrop),
            "custom" => Ok(Self::Custom),
            other => Err(ParseEnumError {
                kind: "MomentTag",
                value: other.to_owned(),
            }),
        }
    }
}

/// Human-facing readiness ratings derived from a probe snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityReadiness {
    pub video_calls: ReadinessGrade,
    pub gaming: ReadinessGrade,
    pub streaming: ReadinessGrade,
    pub browsing: ReadinessGrade,
}

/// Probe outcome for a single upstream anycast target.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnycastTargetResult {
    pub target: String,
    pub rtt_ms: Option<f64>,
    pub reachable: bool,
}

/// Raw measurement snapshot captured on one 5-layer probe tick.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProbeSnapshot {
    pub ts_ms: i64,
    pub link_type: LinkType,
    pub link_up: bool,
    pub gateway_ip: Option<String>,
    pub gateway_ms: Option<f64>,
    pub gateway_lost: bool,
    pub isp_hop_ip: Option<String>,
    pub isp_hop_ms: Option<f64>,
    pub isp_hop_lost: bool,
    pub anycast_results: Vec<AnycastTargetResult>,
    pub anycast_ms: Option<f64>,
    pub anycast_jitter_ms: Option<f64>,
    pub anycast_loss_pct: f64,
    pub sys_dns_ms: Option<f64>,
    pub sys_dns_failed: bool,
    pub direct_dns_ms: Option<f64>,
    pub direct_dns_failed: bool,
}

/// Deterministic fault attribution and activity grades for one probe tick.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlameVerdict {
    pub fault_domain: FaultDomain,
    pub router_healthy: bool,
    pub verdict_text: String,
    pub readiness: ActivityReadiness,
}

/// Unpersisted row matching the `probe_samples` table columns minus `id`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NewProbeSample {
    pub ts_ms: i64,
    pub fault_domain: FaultDomain,
    pub link_type: LinkType,
    pub gateway_ip: Option<String>,
    pub gateway_ms: Option<f64>,
    pub gateway_lost: bool,
    pub isp_hop_ip: Option<String>,
    pub isp_hop_ms: Option<f64>,
    pub isp_hop_lost: bool,
    pub anycast_ms: Option<f64>,
    pub anycast_jitter_ms: Option<f64>,
    pub anycast_loss_pct: f64,
    pub sys_dns_ms: Option<f64>,
    pub direct_dns_ms: Option<f64>,
    pub verdict_text: String,
}

impl NewProbeSample {
    /// Builds a persistable probe row from a snapshot and its evaluated verdict.
    pub fn from_snapshot(snapshot: &ProbeSnapshot, verdict: &BlameVerdict) -> Self {
        Self {
            ts_ms: snapshot.ts_ms,
            fault_domain: verdict.fault_domain,
            link_type: snapshot.link_type,
            gateway_ip: snapshot.gateway_ip.clone(),
            gateway_ms: snapshot.gateway_ms,
            gateway_lost: snapshot.gateway_lost,
            isp_hop_ip: snapshot.isp_hop_ip.clone(),
            isp_hop_ms: snapshot.isp_hop_ms,
            isp_hop_lost: snapshot.isp_hop_lost,
            anycast_ms: snapshot.anycast_ms,
            anycast_jitter_ms: snapshot.anycast_jitter_ms,
            anycast_loss_pct: snapshot.anycast_loss_pct,
            sys_dns_ms: snapshot.sys_dns_ms,
            direct_dns_ms: snapshot.direct_dns_ms,
            verdict_text: verdict.verdict_text.clone(),
        }
    }
}

/// Persisted row from the `probe_samples` table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProbeSample {
    pub id: i64,
    pub ts_ms: i64,
    pub fault_domain: FaultDomain,
    pub link_type: LinkType,
    pub gateway_ip: Option<String>,
    pub gateway_ms: Option<f64>,
    pub gateway_lost: bool,
    pub isp_hop_ip: Option<String>,
    pub isp_hop_ms: Option<f64>,
    pub isp_hop_lost: bool,
    pub anycast_ms: Option<f64>,
    pub anycast_jitter_ms: Option<f64>,
    pub anycast_loss_pct: f64,
    pub sys_dns_ms: Option<f64>,
    pub direct_dns_ms: Option<f64>,
    pub verdict_text: String,
}

/// Persisted row from the `incidents` table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Incident {
    pub id: i64,
    pub start_ts_ms: i64,
    pub end_ts_ms: Option<i64>,
    pub duration_s: i64,
    pub fault_domain: FaultDomain,
    pub peak_loss_pct: f64,
    pub peak_rtt_ms: Option<f64>,
    pub router_healthy: bool,
    pub summary: String,
}

/// Persisted row from the `user_moments` table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserMoment {
    pub id: i64,
    pub ts_ms: i64,
    pub tag: MomentTag,
    pub note: Option<String>,
    pub linked_incident_id: Option<i64>,
    pub verdict_snapshot_json: String,
}

/// Persisted row from the append-only `hash_ledger` table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LedgerEntry {
    pub seq: i64,
    pub created_ts_ms: i64,
    pub record_type: String,
    pub payload_json: String,
    pub prev_hash: String,
    pub entry_hash: String,
}

/// Integrity verification summary for a SHA-256 hash chain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LedgerVerification {
    pub valid: bool,
    pub entries_checked: usize,
    pub head_hash: String,
    pub first_broken_seq: Option<i64>,
}

/// Returns the current UTC timestamp in Unix epoch milliseconds.
pub fn now_utc_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}
