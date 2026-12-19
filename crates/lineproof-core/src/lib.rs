//! Core domain types, deterministic fault-blame evaluation, and tamper-evident storage.

pub mod blame;
pub mod model;
pub mod store;

/// Crate version shared by daemon and desktop targets.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub use blame::{evaluate, evaluate_with_thresholds, grade_activities, BlameThresholds};
pub use model::{
    now_utc_ms, ActivityReadiness, AnycastTargetResult, BlameVerdict, FaultDomain, Incident,
    LedgerEntry, LedgerVerification, LinkType, MomentTag, NewProbeSample, ProbeSample,
    ProbeSnapshot, ReadinessGrade, UserMoment,
};
pub use store::{
    canonical_json, compute_entry_hash, verify_ledger_entries, PruneStats, Store, StoreConfig,
    StoreError, DEFAULT_COALESCE_GAP_MS, DEFAULT_RETENTION_DAYS, GENESIS_PREV_HASH,
    MOMENT_LINK_WINDOW_MS,
};
