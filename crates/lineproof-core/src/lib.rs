//! Core domain types, unprivileged probing, deterministic fault-blame evaluation, API contracts, and tamper-evident storage.

pub mod api;
pub mod auth;
pub mod blame;
pub mod contracts;
pub mod model;
pub mod platform;
pub mod probe;
pub mod report;
pub mod store;

/// Crate version shared by daemon and desktop targets.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub use api::{
    build_status_response, build_timeline_response, downsample_timeline_points,
    router as api_router, validate_create_moment, validate_dossier_request, ApiState,
    MAX_CURRENCY_CHARS, MAX_ISP_NAME_CHARS, MAX_NOTE_CHARS, MAX_TIMELINE_POINTS,
};
pub use auth::{generate_token, load_or_create_token, rotate_token, AuthError, AuthMode};
pub use blame::{evaluate, evaluate_with_thresholds, grade_activities, BlameThresholds};
pub use contracts::{
    ApiErrorResponse, ApiV1ContractFixture, ApiV1Endpoints, ChainNode, ChainNodeId,
    ChainNodeStatus, CreateMomentRequest, CreateMomentResponse, DnsComparison, DossierRequest,
    DossierResponse, IncidentsResponse, MomentsResponse, NodeMetadata, NodeMode, OutageBand,
    PercentileSummary, ProrationSummary, SnapshotResponse, SseSnapshotEvent, StatusResponse,
    TimelinePoint, TimelineResponse, TimeWindow, VerifyResponse, CONTRACT_VERSION,
};
pub use model::{
    now_utc_ms, ActivityReadiness, AnycastTargetResult, BlameVerdict, FaultDomain, Incident,
    LedgerEntry, LedgerVerification, LinkType, MomentTag, NewProbeSample, ProbeSample,
    ProbeSnapshot, ReadinessGrade, UserMoment,
};
pub use platform::{native_platform, BoxFuture, NetworkTopology, PlatformError, PlatformNetwork};
pub use probe::{
    build_dns_query, parse_dns_response, DnsResponseStatus, ProbeConfig, ProbeEngine,
    ProbeTickResult, ProbeTransport, TokioProbeTransport, DEFAULT_ANYCAST_TARGETS,
    DEFAULT_DIRECT_DNS_SERVER, DEFAULT_DNS_PROBE_HOST, DEFAULT_HOP_PORTS,
};
pub use report::{
    build_samples_csv, compute_percentiles, generate_dossier, verify::verify_bundle_file,
    verify::verify_bundle_json, ReportError,
};
pub use store::{
    canonical_json, compute_entry_hash, verify_ledger_entries, PruneStats, Store, StoreConfig,
    StoreError, DEFAULT_COALESCE_GAP_MS, DEFAULT_RETENTION_DAYS, GENESIS_PREV_HASH,
    MOMENT_LINK_WINDOW_MS,
};
