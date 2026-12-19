//! Bundled SQLite WAL store with incident coalescing and SHA-256 hash ledger.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;
use std::time::Duration;

use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde_json::{Map, Number, Value};
use sha2::{Digest, Sha256};

use crate::blame::{sanitize_loss_pct, sanitize_ms};
use crate::model::{
    BlameVerdict, FaultDomain, Incident, LedgerEntry, LedgerVerification, LinkType, MomentTag,
    NewProbeSample, ProbeSample, UserMoment,
};

/// Genesis `prev_hash` for the first `hash_ledger` entry.
pub const GENESIS_PREV_HASH: &str =
    "0000000000000000000000000000000000000000000000000000000000000000";
/// Default healthy grace window before closing an active incident.
pub const DEFAULT_COALESCE_GAP_MS: i64 = 30_000;
/// Default retention horizon for raw samples, closed incidents, and moments.
pub const DEFAULT_RETENTION_DAYS: i64 = 90;
/// Half-width around a user lag moment when linking to nearby closed incidents.
pub const MOMENT_LINK_WINDOW_MS: i64 = 60_000;

const MS_PER_DAY: i64 = 86_400_000;

const SCHEMA_SQL: &str = "
CREATE TABLE IF NOT EXISTS probe_samples (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    ts_ms INTEGER NOT NULL,
    fault_domain TEXT NOT NULL,
    link_type TEXT NOT NULL,
    gateway_ip TEXT,
    gateway_ms REAL,
    gateway_lost INTEGER NOT NULL,
    isp_hop_ip TEXT,
    isp_hop_ms REAL,
    isp_hop_lost INTEGER NOT NULL,
    anycast_ms REAL,
    anycast_jitter_ms REAL,
    anycast_loss_pct REAL NOT NULL,
    sys_dns_ms REAL,
    direct_dns_ms REAL,
    verdict_text TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_probe_samples_ts ON probe_samples(ts_ms);

CREATE TABLE IF NOT EXISTS incidents (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    start_ts_ms INTEGER NOT NULL,
    end_ts_ms INTEGER,
    duration_s INTEGER NOT NULL,
    fault_domain TEXT NOT NULL,
    peak_loss_pct REAL NOT NULL,
    peak_rtt_ms REAL,
    router_healthy INTEGER NOT NULL,
    summary TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_incidents_start_ts ON incidents(start_ts_ms);
CREATE INDEX IF NOT EXISTS idx_incidents_open ON incidents(end_ts_ms);

CREATE TABLE IF NOT EXISTS user_moments (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    ts_ms INTEGER NOT NULL,
    tag TEXT NOT NULL,
    note TEXT,
    linked_incident_id INTEGER REFERENCES incidents(id) ON DELETE SET NULL,
    verdict_snapshot_json TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_user_moments_ts ON user_moments(ts_ms);

CREATE TABLE IF NOT EXISTS hash_ledger (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    created_ts_ms INTEGER NOT NULL,
    record_type TEXT NOT NULL,
    payload_json TEXT NOT NULL,
    prev_hash TEXT NOT NULL,
    entry_hash TEXT NOT NULL
);
";

/// Configuration for store lifecycle behavior.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreConfig {
    pub coalesce_gap_ms: i64,
}

impl Default for StoreConfig {
    fn default() -> Self {
        Self {
            coalesce_gap_ms: DEFAULT_COALESCE_GAP_MS,
        }
    }
}

/// Counts of rows deleted by retention pruning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PruneStats {
    pub samples_deleted: usize,
    pub incidents_deleted: usize,
    pub moments_deleted: usize,
}

/// Errors returned by store initialization, queries, and canonical serialization.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid enum value: {0}")]
    InvalidEnum(String),
}

/// Bundled SQLite WAL persistence wrapper with tamper-evident ledger support.
pub struct Store {
    conn: Connection,
    config: StoreConfig,
}

impl Store {
    /// Opens or creates a file-backed SQLite store in WAL mode using default config.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, StoreError> {
        Self::open_with_config(path, StoreConfig::default())
    }

    /// Opens or creates a file-backed SQLite store with explicit lifecycle config.
    pub fn open_with_config(
        path: impl AsRef<Path>,
        config: StoreConfig,
    ) -> Result<Self, StoreError> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let conn = Connection::open(path)?;
        Self::init(conn, config)
    }

    /// Opens an isolated in-memory SQLite store using default config.
    pub fn open_in_memory() -> Result<Self, StoreError> {
        Self::open_in_memory_with_config(StoreConfig::default())
    }

    /// Opens an isolated in-memory SQLite store with explicit lifecycle config.
    pub fn open_in_memory_with_config(config: StoreConfig) -> Result<Self, StoreError> {
        let conn = Connection::open_in_memory()?;
        Self::init(conn, config)
    }

    fn init(conn: Connection, config: StoreConfig) -> Result<Self, StoreError> {
        conn.busy_timeout(Duration::from_millis(5_000))?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA busy_timeout = 5000;
             PRAGMA foreign_keys = ON;",
        )?;
        conn.execute_batch(SCHEMA_SQL)?;
        Ok(Self { conn, config })
    }

    /// Returns the active SQLite `journal_mode` pragma in lowercase.
    pub fn journal_mode(&self) -> Result<String, StoreError> {
        let mode: String = self
            .conn
            .query_row("PRAGMA journal_mode;", [], |row| row.get(0))?;
        Ok(mode.to_ascii_lowercase())
    }

    /// Persists one probe sample and advances the incident coalescing state machine atomically.
    pub fn record_probe(
        &mut self,
        sample: &NewProbeSample,
        verdict: &BlameVerdict,
    ) -> Result<ProbeSample, StoreError> {
        let fault_domain = verdict.fault_domain;
        let gateway_ms = sanitize_ms(sample.gateway_ms);
        let isp_hop_ms = sanitize_ms(sample.isp_hop_ms);
        let anycast_ms = sanitize_ms(sample.anycast_ms);
        let anycast_jitter_ms = sanitize_ms(sample.anycast_jitter_ms);
        let anycast_loss_pct = sanitize_loss_pct(sample.anycast_loss_pct);
        let sys_dns_ms = sanitize_ms(sample.sys_dns_ms);
        let direct_dns_ms = sanitize_ms(sample.direct_dns_ms);

        // IMMEDIATE acquires the write lock up front so concurrent WAL connections wait on busy_timeout instead of failing mid-upgrade.
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;

        tx.execute(
            "INSERT INTO probe_samples (
                ts_ms, fault_domain, link_type,
                gateway_ip, gateway_ms, gateway_lost,
                isp_hop_ip, isp_hop_ms, isp_hop_lost,
                anycast_ms, anycast_jitter_ms, anycast_loss_pct,
                sys_dns_ms, direct_dns_ms, verdict_text
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
            params![
                sample.ts_ms,
                fault_domain.as_str(),
                sample.link_type.as_str(),
                sample.gateway_ip,
                gateway_ms,
                bool_to_int(sample.gateway_lost),
                sample.isp_hop_ip,
                isp_hop_ms,
                bool_to_int(sample.isp_hop_lost),
                anycast_ms,
                anycast_jitter_ms,
                anycast_loss_pct,
                sys_dns_ms,
                direct_dns_ms,
                verdict.verdict_text,
            ],
        )?;
        let id = tx.last_insert_rowid();

        let open = query_open_incident(&tx)?;
        let peak_rtt_candidate = anycast_ms.or(isp_hop_ms).or(gateway_ms);

        match (fault_domain.is_degraded(), open) {
            (true, None) => {
                tx.execute(
                    "INSERT INTO incidents (
                        start_ts_ms, end_ts_ms, duration_s, fault_domain,
                        peak_loss_pct, peak_rtt_ms, router_healthy, summary
                    ) VALUES (?1, NULL, 0, ?2, ?3, ?4, ?5, ?6)",
                    params![
                        sample.ts_ms,
                        fault_domain.as_str(),
                        anycast_loss_pct,
                        peak_rtt_candidate,
                        bool_to_int(verdict.router_healthy),
                        verdict.verdict_text,
                    ],
                )?;
            }
            (true, Some(active)) if active.fault_domain == fault_domain => {
                let peak_loss_pct = active.peak_loss_pct.max(anycast_loss_pct);
                let peak_rtt_ms = match (active.peak_rtt_ms, peak_rtt_candidate) {
                    (Some(a), Some(b)) => Some(a.max(b)),
                    (Some(a), None) => Some(a),
                    (None, Some(b)) => Some(b),
                    (None, None) => None,
                };
                let router_healthy = active.router_healthy && verdict.router_healthy;
                let duration_s = active
                    .duration_s
                    .max(duration_secs(active.start_ts_ms, sample.ts_ms));
                tx.execute(
                    "UPDATE incidents
                     SET duration_s = ?1,
                         peak_loss_pct = ?2,
                         peak_rtt_ms = ?3,
                         router_healthy = ?4,
                         summary = ?5
                     WHERE id = ?6",
                    params![
                        duration_s,
                        peak_loss_pct,
                        peak_rtt_ms,
                        bool_to_int(router_healthy),
                        verdict.verdict_text,
                        active.id,
                    ],
                )?;
            }
            (true, Some(active)) => {
                let end_ts_ms = sample.ts_ms.max(active.start_ts_ms);
                close_incident_tx(&tx, &active, end_ts_ms)?;
                tx.execute(
                    "INSERT INTO incidents (
                        start_ts_ms, end_ts_ms, duration_s, fault_domain,
                        peak_loss_pct, peak_rtt_ms, router_healthy, summary
                    ) VALUES (?1, NULL, 0, ?2, ?3, ?4, ?5, ?6)",
                    params![
                        sample.ts_ms,
                        fault_domain.as_str(),
                        anycast_loss_pct,
                        peak_rtt_candidate,
                        bool_to_int(verdict.router_healthy),
                        verdict.verdict_text,
                    ],
                )?;
            }
            (false, Some(active)) => {
                let last_degraded_ts_ms: Option<i64> = tx.query_row(
                    "SELECT MAX(ts_ms) FROM probe_samples
                     WHERE ts_ms >= ?1 AND fault_domain != ?2",
                    params![active.start_ts_ms, FaultDomain::Healthy.as_str()],
                    |row| row.get(0),
                )?;
                let last_degraded_ts_ms = last_degraded_ts_ms.unwrap_or(active.start_ts_ms);
                let gap = sample.ts_ms.saturating_sub(last_degraded_ts_ms);
                if gap >= self.config.coalesce_gap_ms.max(0) {
                    // Use the earliest healthy sample after the last degraded tick so the grace window does not inflate outage duration.
                    let first_healthy_ts_ms: Option<i64> = tx.query_row(
                        "SELECT MIN(ts_ms) FROM probe_samples
                         WHERE ts_ms > ?1 AND fault_domain = ?2",
                        params![last_degraded_ts_ms, FaultDomain::Healthy.as_str()],
                        |row| row.get(0),
                    )?;
                    let end_ts_ms = first_healthy_ts_ms
                        .unwrap_or(sample.ts_ms)
                        .max(active.start_ts_ms);
                    close_incident_tx(&tx, &active, end_ts_ms)?;
                }
            }
            (false, None) => {}
        }

        tx.commit()?;

        Ok(ProbeSample {
            id,
            ts_ms: sample.ts_ms,
            fault_domain,
            link_type: sample.link_type,
            gateway_ip: sample.gateway_ip.clone(),
            gateway_ms,
            gateway_lost: sample.gateway_lost,
            isp_hop_ip: sample.isp_hop_ip.clone(),
            isp_hop_ms,
            isp_hop_lost: sample.isp_hop_lost,
            anycast_ms,
            anycast_jitter_ms,
            anycast_loss_pct,
            sys_dns_ms,
            direct_dns_ms,
            verdict_text: verdict.verdict_text.clone(),
        })
    }

    /// Bookmarks a user lag moment, links it to an active or nearby closed incident, and appends to `hash_ledger`.
    pub fn record_moment(
        &mut self,
        ts_ms: i64,
        tag: MomentTag,
        note: Option<String>,
        verdict_snapshot: &Value,
    ) -> Result<UserMoment, StoreError> {
        let verdict_snapshot_json = canonical_json(verdict_snapshot)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;

        let linked_incident_id = find_linked_incident_id(&tx, ts_ms)?;
        tx.execute(
            "INSERT INTO user_moments (
                ts_ms, tag, note, linked_incident_id, verdict_snapshot_json
            ) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                ts_ms,
                tag.as_str(),
                note,
                linked_incident_id,
                verdict_snapshot_json,
            ],
        )?;
        let id = tx.last_insert_rowid();

        let ledger_payload = serde_json::json!({
            "moment_id": id,
            "ts_ms": ts_ms,
            "tag": tag.as_str(),
            "note": note,
            "linked_incident_id": linked_incident_id,
            "verdict_snapshot": verdict_snapshot,
        });
        append_ledger_tx(&tx, ts_ms, "user_moment", &ledger_payload)?;

        tx.commit()?;

        Ok(UserMoment {
            id,
            ts_ms,
            tag,
            note,
            linked_incident_id,
            verdict_snapshot_json,
        })
    }

    /// Appends a canonicalized record to `hash_ledger` chained to the current head digest.
    pub fn append_ledger_record(
        &mut self,
        created_ts_ms: i64,
        record_type: &str,
        payload: &Value,
    ) -> Result<LedgerEntry, StoreError> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let entry = append_ledger_tx(&tx, created_ts_ms, record_type, payload)?;
        tx.commit()?;
        Ok(entry)
    }

    /// Verifies the full `hash_ledger` chain from genesis to head.
    pub fn verify_ledger(&self) -> Result<LedgerVerification, StoreError> {
        let entries = self.ledger_entries()?;
        Ok(verify_ledger_entries(&entries))
    }

    /// Prunes samples, moments, and closed incidents strictly older than `cutoff_ts_ms`.
    /// Open incidents and `hash_ledger` entries are always preserved.
    pub fn prune_older_than(&mut self, cutoff_ts_ms: i64) -> Result<PruneStats, StoreError> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let samples_deleted = tx.execute(
            "DELETE FROM probe_samples WHERE ts_ms < ?1",
            params![cutoff_ts_ms],
        )?;
        let moments_deleted = tx.execute(
            "DELETE FROM user_moments WHERE ts_ms < ?1",
            params![cutoff_ts_ms],
        )?;
        let incidents_deleted = tx.execute(
            "DELETE FROM incidents WHERE end_ts_ms IS NOT NULL AND end_ts_ms < ?1",
            params![cutoff_ts_ms],
        )?;
        tx.commit()?;
        Ok(PruneStats {
            samples_deleted,
            incidents_deleted,
            moments_deleted,
        })
    }

    /// Prunes records older than `retention_days` before `now_ts_ms` using saturating arithmetic.
    pub fn prune_retention(
        &mut self,
        now_ts_ms: i64,
        retention_days: i64,
    ) -> Result<PruneStats, StoreError> {
        let span_ms = retention_days.max(0).saturating_mul(MS_PER_DAY);
        let cutoff_ts_ms = now_ts_ms.saturating_sub(span_ms);
        self.prune_older_than(cutoff_ts_ms)
    }

    /// Returns the currently open incident, if any.
    pub fn open_incident(&self) -> Result<Option<Incident>, StoreError> {
        self.conn
            .query_row(
                "SELECT id, start_ts_ms, end_ts_ms, duration_s, fault_domain,
                        peak_loss_pct, peak_rtt_ms, router_healthy, summary
                 FROM incidents
                 WHERE end_ts_ms IS NULL
                 ORDER BY id DESC
                 LIMIT 1",
                [],
                row_to_incident,
            )
            .optional()?
            .transpose()
    }

    /// Returns incidents overlapping `[start_ts_ms, end_ts_ms]`, ordered chronologically.
    pub fn incidents_in_window(
        &self,
        start_ts_ms: i64,
        end_ts_ms: i64,
    ) -> Result<Vec<Incident>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, start_ts_ms, end_ts_ms, duration_s, fault_domain,
                    peak_loss_pct, peak_rtt_ms, router_healthy, summary
             FROM incidents
             WHERE start_ts_ms <= ?2 AND (end_ts_ms IS NULL OR end_ts_ms >= ?1)
             ORDER BY start_ts_ms ASC, id ASC",
        )?;
        let rows = stmt.query_map(params![start_ts_ms, end_ts_ms], row_to_incident)?;
        rows.map(|r| r?).collect()
    }

    /// Returns the newest `limit` probe samples ordered newest-first.
    pub fn recent_samples(&self, limit: usize) -> Result<Vec<ProbeSample>, StoreError> {
        let limit_i64 = i64::try_from(limit).unwrap_or(i64::MAX);
        let mut stmt = self.conn.prepare(
            "SELECT id, ts_ms, fault_domain, link_type,
                    gateway_ip, gateway_ms, gateway_lost,
                    isp_hop_ip, isp_hop_ms, isp_hop_lost,
                    anycast_ms, anycast_jitter_ms, anycast_loss_pct,
                    sys_dns_ms, direct_dns_ms, verdict_text
             FROM probe_samples
             ORDER BY ts_ms DESC, id DESC
             LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit_i64], row_to_sample)?;
        rows.map(|r| r?).collect()
    }

    /// Returns probe samples within `[start_ts_ms, end_ts_ms]`, ordered chronologically.
    pub fn samples_in_window(
        &self,
        start_ts_ms: i64,
        end_ts_ms: i64,
    ) -> Result<Vec<ProbeSample>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, ts_ms, fault_domain, link_type,
                    gateway_ip, gateway_ms, gateway_lost,
                    isp_hop_ip, isp_hop_ms, isp_hop_lost,
                    anycast_ms, anycast_jitter_ms, anycast_loss_pct,
                    sys_dns_ms, direct_dns_ms, verdict_text
             FROM probe_samples
             WHERE ts_ms >= ?1 AND ts_ms <= ?2
             ORDER BY ts_ms ASC, id ASC",
        )?;
        let rows = stmt.query_map(params![start_ts_ms, end_ts_ms], row_to_sample)?;
        rows.map(|r| r?).collect()
    }

    /// Returns user lag moments within `[start_ts_ms, end_ts_ms]`, ordered chronologically.
    pub fn moments_in_window(
        &self,
        start_ts_ms: i64,
        end_ts_ms: i64,
    ) -> Result<Vec<UserMoment>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, ts_ms, tag, note, linked_incident_id, verdict_snapshot_json
             FROM user_moments
             WHERE ts_ms >= ?1 AND ts_ms <= ?2
             ORDER BY ts_ms ASC, id ASC",
        )?;
        let rows = stmt.query_map(params![start_ts_ms, end_ts_ms], row_to_moment)?;
        rows.map(|r| r?).collect()
    }

    /// Returns all `hash_ledger` entries ordered by ascending `seq`.
    pub fn ledger_entries(&self) -> Result<Vec<LedgerEntry>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT seq, created_ts_ms, record_type, payload_json, prev_hash, entry_hash
             FROM hash_ledger
             ORDER BY seq ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(LedgerEntry {
                seq: row.get(0)?,
                created_ts_ms: row.get(1)?,
                record_type: row.get(2)?,
                payload_json: row.get(3)?,
                prev_hash: row.get(4)?,
                entry_hash: row.get(5)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }
}

fn bool_to_int(value: bool) -> i64 {
    i64::from(value)
}

fn duration_secs(start_ts_ms: i64, end_ts_ms: i64) -> i64 {
    end_ts_ms.saturating_sub(start_ts_ms).max(0) / 1_000
}

fn query_open_incident(tx: &Transaction<'_>) -> Result<Option<Incident>, StoreError> {
    tx.query_row(
        "SELECT id, start_ts_ms, end_ts_ms, duration_s, fault_domain,
                peak_loss_pct, peak_rtt_ms, router_healthy, summary
         FROM incidents
         WHERE end_ts_ms IS NULL
         ORDER BY id DESC
         LIMIT 1",
        [],
        row_to_incident,
    )
    .optional()?
    .transpose()
}

fn close_incident_tx(
    tx: &Transaction<'_>,
    active: &Incident,
    end_ts_ms: i64,
) -> Result<(), StoreError> {
    let duration_s = active
        .duration_s
        .max(duration_secs(active.start_ts_ms, end_ts_ms));
    tx.execute(
        "UPDATE incidents SET end_ts_ms = ?1, duration_s = ?2 WHERE id = ?3",
        params![end_ts_ms, duration_s, active.id],
    )?;
    let payload = serde_json::json!({
        "incident_id": active.id,
        "start_ts_ms": active.start_ts_ms,
        "end_ts_ms": end_ts_ms,
        "duration_s": duration_s,
        "fault_domain": active.fault_domain.as_str(),
        "peak_loss_pct": active.peak_loss_pct,
        "peak_rtt_ms": active.peak_rtt_ms,
        "router_healthy": active.router_healthy,
        "summary": active.summary,
    });
    append_ledger_tx(tx, end_ts_ms, "incident_closed", &payload)?;
    Ok(())
}

fn find_linked_incident_id(tx: &Transaction<'_>, ts_ms: i64) -> Result<Option<i64>, StoreError> {
    if let Some(open_id) = tx
        .query_row(
            "SELECT id FROM incidents WHERE end_ts_ms IS NULL ORDER BY id DESC LIMIT 1",
            [],
            |row| row.get::<_, i64>(0),
        )
        .optional()?
    {
        return Ok(Some(open_id));
    }

    let window_start = ts_ms.saturating_sub(MOMENT_LINK_WINDOW_MS);
    let window_end = ts_ms.saturating_add(MOMENT_LINK_WINDOW_MS);
    let closed_id = tx
        .query_row(
            "SELECT id FROM incidents
             WHERE end_ts_ms IS NOT NULL
               AND start_ts_ms <= ?2
               AND end_ts_ms >= ?1
             ORDER BY end_ts_ms DESC, id DESC
             LIMIT 1",
            params![window_start, window_end],
            |row| row.get::<_, i64>(0),
        )
        .optional()?;
    Ok(closed_id)
}

fn append_ledger_tx(
    tx: &Transaction<'_>,
    created_ts_ms: i64,
    record_type: &str,
    payload: &Value,
) -> Result<LedgerEntry, StoreError> {
    let prev_hash = tx
        .query_row(
            "SELECT entry_hash FROM hash_ledger ORDER BY seq DESC LIMIT 1",
            [],
            |row| row.get::<_, String>(0),
        )
        .optional()?
        .unwrap_or_else(|| GENESIS_PREV_HASH.to_owned());
    let payload_json = canonical_json(payload)?;
    let entry_hash = compute_entry_hash(&prev_hash, &payload_json);
    tx.execute(
        "INSERT INTO hash_ledger (created_ts_ms, record_type, payload_json, prev_hash, entry_hash)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            created_ts_ms,
            record_type,
            payload_json,
            prev_hash,
            entry_hash
        ],
    )?;
    let seq = tx.last_insert_rowid();
    Ok(LedgerEntry {
        seq,
        created_ts_ms,
        record_type: record_type.to_owned(),
        payload_json,
        prev_hash,
        entry_hash,
    })
}

fn row_to_incident(row: &rusqlite::Row<'_>) -> rusqlite::Result<Result<Incident, StoreError>> {
    let domain_raw: String = row.get(4)?;
    let id = row.get(0)?;
    let start_ts_ms = row.get(1)?;
    let end_ts_ms = row.get(2)?;
    let duration_s = row.get(3)?;
    let peak_loss_pct = row.get(5)?;
    let peak_rtt_ms = row.get(6)?;
    let router_healthy: i64 = row.get(7)?;
    let summary = row.get(8)?;
    Ok(domain_raw
        .parse::<FaultDomain>()
        .map(|fault_domain| Incident {
            id,
            start_ts_ms,
            end_ts_ms,
            duration_s,
            fault_domain,
            peak_loss_pct,
            peak_rtt_ms,
            router_healthy: router_healthy != 0,
            summary,
        })
        .map_err(|e| StoreError::InvalidEnum(e.to_string())))
}

fn row_to_sample(row: &rusqlite::Row<'_>) -> rusqlite::Result<Result<ProbeSample, StoreError>> {
    let domain_raw: String = row.get(2)?;
    let link_raw: String = row.get(3)?;
    let id = row.get(0)?;
    let ts_ms = row.get(1)?;
    let gateway_ip = row.get(4)?;
    let gateway_ms = row.get(5)?;
    let gateway_lost: i64 = row.get(6)?;
    let isp_hop_ip = row.get(7)?;
    let isp_hop_ms = row.get(8)?;
    let isp_hop_lost: i64 = row.get(9)?;
    let anycast_ms = row.get(10)?;
    let anycast_jitter_ms = row.get(11)?;
    let anycast_loss_pct = row.get(12)?;
    let sys_dns_ms = row.get(13)?;
    let direct_dns_ms = row.get(14)?;
    let verdict_text = row.get(15)?;
    Ok((|| {
        let fault_domain = domain_raw
            .parse::<FaultDomain>()
            .map_err(|e| StoreError::InvalidEnum(e.to_string()))?;
        let link_type = link_raw
            .parse::<LinkType>()
            .map_err(|e| StoreError::InvalidEnum(e.to_string()))?;
        Ok(ProbeSample {
            id,
            ts_ms,
            fault_domain,
            link_type,
            gateway_ip,
            gateway_ms,
            gateway_lost: gateway_lost != 0,
            isp_hop_ip,
            isp_hop_ms,
            isp_hop_lost: isp_hop_lost != 0,
            anycast_ms,
            anycast_jitter_ms,
            anycast_loss_pct,
            sys_dns_ms,
            direct_dns_ms,
            verdict_text,
        })
    })())
}

fn row_to_moment(row: &rusqlite::Row<'_>) -> rusqlite::Result<Result<UserMoment, StoreError>> {
    let tag_raw: String = row.get(2)?;
    let id = row.get(0)?;
    let ts_ms = row.get(1)?;
    let note = row.get(3)?;
    let linked_incident_id = row.get(4)?;
    let verdict_snapshot_json = row.get(5)?;
    Ok(tag_raw
        .parse::<MomentTag>()
        .map(|tag| UserMoment {
            id,
            ts_ms,
            tag,
            note,
            linked_incident_id,
            verdict_snapshot_json,
        })
        .map_err(|e| StoreError::InvalidEnum(e.to_string())))
}

fn canonicalize_value(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let sorted: BTreeMap<&String, Value> = map
                .iter()
                .map(|(k, v)| (k, canonicalize_value(v)))
                .collect();
            let mut out = Map::with_capacity(sorted.len());
            for (k, v) in sorted {
                out.insert(k.clone(), v);
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(items.iter().map(canonicalize_value).collect()),
        Value::Number(num) => {
            if let Some(f) = num.as_f64() {
                if f == 0.0 && f.is_sign_negative() {
                    if let Some(zero) = Number::from_f64(0.0) {
                        return Value::Number(zero);
                    }
                }
            }
            Value::Number(num.clone())
        }
        other => other.clone(),
    }
}

/// Serializes JSON deterministically with recursively sorted keys and normalized `-0.0`.
pub fn canonical_json(value: &Value) -> Result<String, StoreError> {
    let canonical = canonicalize_value(value);
    Ok(serde_json::to_string(&canonical)?)
}

/// Computes `SHA256(prev_hash || canonical_payload)` as 64 lowercase hex characters.
pub fn compute_entry_hash(prev_hash: &str, canonical_payload: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(prev_hash.as_bytes());
    hasher.update(canonical_payload.as_bytes());
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex
}

/// Verifies sequential linkage and SHA-256 digests across ordered `hash_ledger` entries.
pub fn verify_ledger_entries(entries: &[LedgerEntry]) -> LedgerVerification {
    let mut expected_prev = GENESIS_PREV_HASH.to_owned();
    for (idx, entry) in entries.iter().enumerate() {
        let recomputed = compute_entry_hash(&entry.prev_hash, &entry.payload_json);
        if entry.prev_hash != expected_prev || entry.entry_hash != recomputed {
            return LedgerVerification {
                valid: false,
                entries_checked: idx,
                head_hash: expected_prev,
                first_broken_seq: Some(entry.seq),
            };
        }
        expected_prev = entry.entry_hash.clone();
    }
    LedgerVerification {
        valid: true,
        entries_checked: entries.len(),
        head_hash: expected_prev,
        first_broken_seq: None,
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::thread;

    use super::*;
    use crate::blame::evaluate;
    use crate::model::{ActivityReadiness, ProbeSnapshot, ReadinessGrade};

    static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TempDb {
        dir: PathBuf,
        path: PathBuf,
    }

    impl TempDb {
        fn new(label: &str) -> Self {
            let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "lineproof-store-test-{label}-{}-{seq}",
                std::process::id()
            ));
            std::fs::create_dir_all(&dir).expect("create temp test dir");
            let path = dir.join("lineproof.db");
            Self { dir, path }
        }
    }

    impl Drop for TempDb {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn healthy_verdict() -> BlameVerdict {
        BlameVerdict {
            fault_domain: FaultDomain::Healthy,
            router_healthy: true,
            verdict_text: "All 5 path layers are healthy.".to_owned(),
            readiness: ActivityReadiness {
                video_calls: ReadinessGrade::Smooth,
                gaming: ReadinessGrade::Smooth,
                streaming: ReadinessGrade::Smooth,
                browsing: ReadinessGrade::Smooth,
            },
        }
    }

    fn sample_for(
        ts_ms: i64,
        domain: FaultDomain,
        loss_pct: f64,
        anycast_ms: Option<f64>,
    ) -> (NewProbeSample, BlameVerdict) {
        let mut snap = ProbeSnapshot {
            ts_ms,
            link_type: LinkType::Ethernet,
            link_up: domain != FaultDomain::LocalLink,
            gateway_ip: Some("192.168.1.1".to_owned()),
            gateway_ms: Some(if domain == FaultDomain::Router {
                80.0
            } else {
                1.5
            }),
            gateway_lost: false,
            isp_hop_ip: Some("10.10.0.1".to_owned()),
            isp_hop_ms: Some(if domain == FaultDomain::IspAccess {
                150.0
            } else {
                10.0
            }),
            isp_hop_lost: domain == FaultDomain::IspAccess,
            anycast_results: Vec::new(),
            anycast_ms,
            anycast_jitter_ms: Some(2.0),
            anycast_loss_pct: loss_pct,
            sys_dns_ms: Some(20.0),
            sys_dns_failed: false,
            direct_dns_ms: Some(15.0),
            direct_dns_failed: false,
        };
        if domain == FaultDomain::DnsResolver {
            snap.sys_dns_ms = Some(350.0);
        }
        let verdict = evaluate(&snap);
        assert_eq!(verdict.fault_domain, domain);
        (NewProbeSample::from_snapshot(&snap, &verdict), verdict)
    }

    #[test]
    fn enables_wal_mode_on_file_backed_db() {
        let tmp = TempDb::new("wal");
        let store = Store::open(&tmp.path).expect("open db");
        assert_eq!(store.journal_mode().expect("journal mode"), "wal");
        assert!(store.verify_ledger().expect("verify empty").valid);
    }

    #[test]
    fn incident_coalesces_brief_blip_and_closes_without_inflating_duration() {
        let mut store = Store::open_in_memory().expect("open in-memory");
        let base = 1_700_000_000_000;

        let (s1, v1) = sample_for(base, FaultDomain::IspAccess, 10.0, Some(180.0));
        store.record_probe(&s1, &v1).unwrap();
        assert!(store.open_incident().unwrap().is_some());

        let (s2, v2) = sample_for(base + 10_000, FaultDomain::Healthy, 0.0, Some(20.0));
        store.record_probe(&s2, &v2).unwrap();
        assert!(store.open_incident().unwrap().is_some());

        let (s3, v3) = sample_for(base + 20_000, FaultDomain::IspAccess, 35.0, Some(240.0));
        store.record_probe(&s3, &v3).unwrap();
        let open = store.open_incident().unwrap().expect("still open");
        assert_eq!(open.peak_loss_pct, 35.0);
        assert_eq!(open.peak_rtt_ms, Some(240.0));
        assert!(open.router_healthy);

        let (s4, v4) = sample_for(base + 25_000, FaultDomain::Healthy, 0.0, Some(22.0));
        store.record_probe(&s4, &v4).unwrap();
        assert!(store.open_incident().unwrap().is_some());

        let (s5, v5) = sample_for(base + 50_000, FaultDomain::Healthy, 0.0, Some(20.0));
        store.record_probe(&s5, &v5).unwrap();
        assert!(store.open_incident().unwrap().is_none());

        let incidents = store
            .incidents_in_window(base - 1_000, base + 60_000)
            .unwrap();
        assert_eq!(incidents.len(), 1);
        assert_eq!(incidents[0].start_ts_ms, base);
        assert_eq!(incidents[0].end_ts_ms, Some(base + 25_000));
        assert_eq!(incidents[0].duration_s, 25);

        let entries = store.ledger_entries().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].record_type, "incident_closed");
        assert!(store.verify_ledger().unwrap().valid);
    }

    #[test]
    fn fault_domain_transition_closes_previous_and_opens_new() {
        let mut store = Store::open_in_memory().unwrap();
        let base = 1_700_000_000_000;

        let (s1, v1) = sample_for(base, FaultDomain::IspAccess, 15.0, Some(150.0));
        store.record_probe(&s1, &v1).unwrap();

        let (s2, v2) = sample_for(base + 10_000, FaultDomain::Router, 5.0, Some(90.0));
        store.record_probe(&s2, &v2).unwrap();

        let open = store.open_incident().unwrap().expect("new open incident");
        assert_eq!(open.fault_domain, FaultDomain::Router);
        assert_eq!(open.start_ts_ms, base + 10_000);
        assert!(!open.router_healthy);

        let all = store
            .incidents_in_window(base - 1_000, base + 20_000)
            .unwrap();
        assert_eq!(all.len(), 2);
        let closed = all.iter().find(|i| i.end_ts_ms.is_some()).unwrap();
        assert_eq!(closed.fault_domain, FaultDomain::IspAccess);
        assert_eq!(closed.duration_s, 10);
        assert_eq!(store.ledger_entries().unwrap().len(), 1);
    }

    #[test]
    fn out_of_order_and_extreme_timestamps_never_underflow_or_overflow() {
        let mut store = Store::open_in_memory().unwrap();
        let base = 1_700_000_000_000;

        let (s1, v1) = sample_for(base + 10_000, FaultDomain::IspAccess, 20.0, Some(200.0));
        store.record_probe(&s1, &v1).unwrap();

        let (s_old, v_old) = sample_for(base, FaultDomain::Healthy, 0.0, Some(20.0));
        store.record_probe(&s_old, &v_old).unwrap();
        assert!(store.open_incident().unwrap().is_some());

        let (s_early_deg, v_early_deg) =
            sample_for(base + 5_000, FaultDomain::IspAccess, 25.0, Some(210.0));
        store.record_probe(&s_early_deg, &v_early_deg).unwrap();
        assert_eq!(store.open_incident().unwrap().unwrap().duration_s, 0);

        let stats = store.prune_retention(1000, i64::MAX).unwrap();
        assert_eq!(stats.samples_deleted, 0);
        assert_eq!(stats.incidents_deleted, 0);
    }

    #[test]
    fn moment_bookmark_links_open_and_nearby_closed_incidents() {
        let mut store = Store::open_in_memory().unwrap();
        let base = 1_700_000_000_000;

        let (s1, v1) = sample_for(base, FaultDomain::IspAccess, 20.0, Some(200.0));
        store.record_probe(&s1, &v1).unwrap();
        let open_id = store.open_incident().unwrap().unwrap().id;

        let m_open = store
            .record_moment(
                base + 5_000,
                MomentTag::CallFroze,
                Some("Zoom froze".to_owned()),
                &serde_json::json!({"b": 1, "a": 2}),
            )
            .unwrap();
        assert_eq!(m_open.linked_incident_id, Some(open_id));

        let (s2, v2) = sample_for(base + 10_000, FaultDomain::Healthy, 0.0, Some(20.0));
        store.record_probe(&s2, &v2).unwrap();
        let (s3, v3) = sample_for(base + 45_000, FaultDomain::Healthy, 0.0, Some(20.0));
        store.record_probe(&s3, &v3).unwrap();
        assert!(store.open_incident().unwrap().is_none());

        let m_near = store
            .record_moment(
                base + 50_000,
                MomentTag::GameLag,
                None,
                &serde_json::json!({"ok": false}),
            )
            .unwrap();
        assert_eq!(m_near.linked_incident_id, Some(open_id));

        let m_far = store
            .record_moment(
                base + 200_000,
                MomentTag::Custom,
                Some("unrelated".to_owned()),
                &serde_json::json!({"ok": true}),
            )
            .unwrap();
        assert_eq!(m_far.linked_incident_id, None);
        assert_eq!(
            store.moments_in_window(base, base + 250_000).unwrap().len(),
            3
        );
    }

    #[test]
    fn retention_prunes_old_records_but_preserves_open_incidents_and_ledger() {
        let mut store = Store::open_in_memory().unwrap();
        let now = 1_800_000_000_000;
        let old = now - 91 * MS_PER_DAY;

        let (old_deg, v_old_deg) = sample_for(old, FaultDomain::IspAccess, 20.0, Some(180.0));
        store.record_probe(&old_deg, &v_old_deg).unwrap();
        let (old_ok1, v_old_ok1) = sample_for(old + 10_000, FaultDomain::Healthy, 0.0, Some(20.0));
        store.record_probe(&old_ok1, &v_old_ok1).unwrap();
        let (old_ok2, v_old_ok2) = sample_for(old + 45_000, FaultDomain::Healthy, 0.0, Some(20.0));
        store.record_probe(&old_ok2, &v_old_ok2).unwrap();
        store
            .record_moment(old, MomentTag::PageHung, None, &serde_json::json!({}))
            .unwrap();

        let (recent, v_recent) = (
            NewProbeSample::from_snapshot(
                &ProbeSnapshot {
                    ts_ms: now,
                    link_type: LinkType::Ethernet,
                    link_up: true,
                    gateway_ip: Some("192.168.1.1".to_owned()),
                    gateway_ms: Some(1.0),
                    gateway_lost: false,
                    isp_hop_ip: Some("10.0.0.1".to_owned()),
                    isp_hop_ms: Some(8.0),
                    isp_hop_lost: false,
                    anycast_results: Vec::new(),
                    anycast_ms: Some(15.0),
                    anycast_jitter_ms: Some(1.0),
                    anycast_loss_pct: 0.0,
                    sys_dns_ms: Some(12.0),
                    sys_dns_failed: false,
                    direct_dns_ms: Some(10.0),
                    direct_dns_failed: false,
                },
                &healthy_verdict(),
            ),
            healthy_verdict(),
        );
        store.record_probe(&recent, &v_recent).unwrap();

        let (open_old, v_open_old) =
            sample_for(old + 100_000, FaultDomain::Router, 10.0, Some(80.0));
        store.record_probe(&open_old, &v_open_old).unwrap();

        let ledger_before = store.ledger_entries().unwrap().len();
        assert_eq!(ledger_before, 2);

        let stats = store.prune_retention(now, DEFAULT_RETENTION_DAYS).unwrap();
        assert_eq!(stats.samples_deleted, 4);
        assert_eq!(stats.incidents_deleted, 1);
        assert_eq!(stats.moments_deleted, 1);
        assert!(store.open_incident().unwrap().is_some());
        assert_eq!(store.recent_samples(10).unwrap().len(), 1);
        assert_eq!(store.ledger_entries().unwrap().len(), ledger_before);
        assert!(store.verify_ledger().unwrap().valid);
    }

    #[test]
    fn canonical_json_is_stable_and_tamper_detection_reports_exact_seq() {
        let a = serde_json::json!({"z": 1, "nested": {"b": -0.0, "a": [2, 1]}, "a": true});
        let b = serde_json::json!({"a": true, "nested": {"a": [2, 1], "b": 0.0}, "z": 1});
        assert_eq!(canonical_json(&a).unwrap(), canonical_json(&b).unwrap());

        let tmp = TempDb::new("tamper");
        let mut store = Store::open(&tmp.path).unwrap();
        let e1 = store
            .append_ledger_record(1_700_000_000_000, "incident_closed", &a)
            .unwrap();
        let e2 = store
            .append_ledger_record(1_700_000_010_000, "user_moment", &b)
            .unwrap();
        let e3 = store
            .append_ledger_record(
                1_700_000_020_000,
                "incident_closed",
                &serde_json::json!({"summary": "drop"}),
            )
            .unwrap();

        let ok = store.verify_ledger().unwrap();
        assert!(ok.valid);
        assert_eq!(ok.entries_checked, 3);
        assert_eq!(ok.head_hash, e3.entry_hash);
        assert_eq!(ok.first_broken_seq, None);

        let conn = rusqlite::Connection::open(&tmp.path).unwrap();
        let tampered = e2.payload_json.replacen("true", "false", 1);
        assert_ne!(tampered, e2.payload_json);
        conn.execute(
            "UPDATE hash_ledger SET payload_json = ?1 WHERE seq = ?2",
            params![tampered, e2.seq],
        )
        .unwrap();
        drop(conn);

        let bad = store.verify_ledger().unwrap();
        assert!(!bad.valid);
        assert_eq!(bad.first_broken_seq, Some(e2.seq));
        assert_eq!(bad.head_hash, e1.entry_hash);
    }

    #[test]
    fn concurrent_wal_readers_and_writers_succeed_without_busy_errors() {
        let tmp = TempDb::new("concurrent");
        let _init = Store::open(&tmp.path).unwrap();
        let path_w = tmp.path.clone();
        let path_r = tmp.path.clone();

        let writer = thread::spawn(move || {
            let mut store = Store::open(&path_w).unwrap();
            for i in 0..25 {
                store
                    .append_ledger_record(
                        1_700_000_000_000 + i * 1_000,
                        "tick",
                        &serde_json::json!({"i": i}),
                    )
                    .unwrap();
            }
        });

        let reader = thread::spawn(move || {
            let store = Store::open(&path_r).unwrap();
            for _ in 0..25 {
                let res = store.verify_ledger().unwrap();
                assert!(res.valid);
            }
        });

        writer.join().unwrap();
        reader.join().unwrap();

        let verify_store = Store::open(&tmp.path).unwrap();
        let final_check = verify_store.verify_ledger().unwrap();
        assert!(final_check.valid);
        assert_eq!(final_check.entries_checked, 25);
    }
}
