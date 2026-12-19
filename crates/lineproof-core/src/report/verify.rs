//! Tamper-evident `.lineproof.json` evidence bundle builder and offline verifier.

use std::fmt::Write as _;
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::contracts::TimeWindow;
use crate::model::{Incident, LedgerEntry, LedgerVerification, ProbeSample, UserMoment};
use crate::report::redactor::Redactor;
use crate::report::ReportError;
use crate::store::{
    canonical_json, compute_entry_hash, verify_ledger_entries, GENESIS_PREV_HASH,
};

/// Wire schema version for exported `.lineproof.json` evidence bundles.
pub const BUNDLE_FORMAT_VERSION: u32 = 1;

/// Self-contained JSON evidence bundle verified offline via `lineproofd verify`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EvidenceBundle {
    #[serde(default = "default_format_version")]
    pub format_version: u32,
    #[serde(default)]
    pub generated_at_ms: i64,
    #[serde(default)]
    pub window: Option<TimeWindow>,
    #[serde(default)]
    pub redacted: bool,
    pub entries: Vec<LedgerEntry>,
    pub head_hash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_head_hash: Option<String>,
    #[serde(default)]
    pub samples: Vec<ProbeSample>,
    #[serde(default)]
    pub incidents: Vec<Incident>,
    #[serde(default)]
    pub moments: Vec<UserMoment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle_checksum: Option<String>,
}

const fn default_format_version() -> u32 {
    BUNDLE_FORMAT_VERSION
}

/// Builds a verifiable evidence bundle, optionally re-chaining redacted ledger entries.
pub fn build_evidence_bundle(
    window: TimeWindow,
    generated_at_ms: i64,
    raw_entries: &[LedgerEntry],
    samples: &[ProbeSample],
    incidents: &[Incident],
    moments: &[UserMoment],
    redactor: Option<&Redactor>,
) -> Result<EvidenceBundle, ReportError> {
    let raw_check = verify_ledger_entries(raw_entries);
    let (entries, head_hash, source_head_hash, redacted) = match redactor {
        None => (raw_entries.to_vec(), raw_check.head_hash, None, false),
        Some(r) => {
            let mut prev_hash = GENESIS_PREV_HASH.to_owned();
            let mut re_chained = Vec::with_capacity(raw_entries.len());
            for entry in raw_entries {
                let redacted_payload = match serde_json::from_str::<serde_json::Value>(
                    &entry.payload_json,
                ) {
                    Ok(val) => canonical_json(&r.redact_json_value(&val))?,
                    Err(_) => r.redact_text(&entry.payload_json),
                };
                let entry_hash = compute_entry_hash(&prev_hash, &redacted_payload);
                re_chained.push(LedgerEntry {
                    seq: entry.seq,
                    created_ts_ms: entry.created_ts_ms,
                    record_type: entry.record_type.clone(),
                    payload_json: redacted_payload,
                    prev_hash: prev_hash.clone(),
                    entry_hash: entry_hash.clone(),
                });
                prev_hash = entry_hash;
            }
            (
                re_chained,
                prev_hash,
                Some(sha256_hex(raw_check.head_hash.as_bytes())),
                true,
            )
        }
    };

    let mut bundle = EvidenceBundle {
        format_version: BUNDLE_FORMAT_VERSION,
        generated_at_ms,
        window: Some(window),
        redacted,
        entries,
        head_hash,
        source_head_hash,
        samples: samples.to_vec(),
        incidents: incidents.to_vec(),
        moments: moments.to_vec(),
        bundle_checksum: None,
    };
    bundle.bundle_checksum = Some(compute_bundle_checksum(&bundle)?);
    Ok(bundle)
}

/// Computes the canonical SHA-256 digest of a bundle with `bundle_checksum` cleared.
pub fn compute_bundle_checksum(bundle: &EvidenceBundle) -> Result<String, ReportError> {
    let mut unsigned = bundle.clone();
    unsigned.bundle_checksum = None;
    let value = serde_json::to_value(&unsigned)?;
    let canon = canonical_json(&value)?;
    Ok(sha256_hex(canon.as_bytes()))
}

/// Verifies hash-chain integrity, `head_hash`, and optional `bundle_checksum` of raw bundle JSON.
pub fn verify_bundle_json(raw: &str) -> Result<LedgerVerification, ReportError> {
    let bundle: EvidenceBundle = serde_json::from_str(raw)?;
    let ledger_check = verify_ledger_entries(&bundle.entries);
    if !ledger_check.valid {
        return Ok(ledger_check);
    }

    if bundle.head_hash != ledger_check.head_hash {
        return Ok(LedgerVerification {
            valid: false,
            entries_checked: ledger_check.entries_checked,
            head_hash: ledger_check.head_hash,
            first_broken_seq: bundle.entries.last().map(|e| e.seq).or(Some(0)),
        });
    }

    if let Some(expected_checksum) = &bundle.bundle_checksum {
        let actual_checksum = compute_bundle_checksum(&bundle)?;
        if actual_checksum != *expected_checksum {
            return Ok(LedgerVerification {
                valid: false,
                entries_checked: ledger_check.entries_checked,
                head_hash: ledger_check.head_hash,
                first_broken_seq: bundle.entries.last().map(|e| e.seq).or(Some(0)),
            });
        }
    }

    Ok(ledger_check)
}

/// Reads and verifies a `.lineproof.json` evidence bundle from disk.
pub fn verify_bundle_file(path: &Path) -> Result<LedgerVerification, ReportError> {
    let raw = std::fs::read_to_string(path)?;
    verify_bundle_json(&raw)
}

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{FaultDomain, LinkType, MomentTag};
    use crate::report::redactor::RedactionContext;

    fn sample_entries() -> Vec<LedgerEntry> {
        let payload1 = canonical_json(&serde_json::json!({
            "gateway_ip": "192.168.1.1",
            "isp_hop_ip": "10.56.0.1",
            "note": "Dropped on cpe-1.isp.net"
        }))
        .unwrap();
        let h1 = compute_entry_hash(GENESIS_PREV_HASH, &payload1);
        let payload2 = canonical_json(&serde_json::json!({
            "incident_id": 7,
            "summary": "ISP hop 10.56.0.1 lost probes"
        }))
        .unwrap();
        let h2 = compute_entry_hash(&h1, &payload2);
        vec![
            LedgerEntry {
                seq: 1,
                created_ts_ms: 1_000,
                record_type: "user_moment".to_owned(),
                payload_json: payload1,
                prev_hash: GENESIS_PREV_HASH.to_owned(),
                entry_hash: h1.clone(),
            },
            LedgerEntry {
                seq: 2,
                created_ts_ms: 2_000,
                record_type: "incident_closed".to_owned(),
                payload_json: payload2,
                prev_hash: h1,
                entry_hash: h2,
            },
        ]
    }

    fn sample_rows() -> (Vec<ProbeSample>, Vec<Incident>, Vec<UserMoment>) {
        let samples = vec![ProbeSample {
            id: 1,
            ts_ms: 1_000,
            fault_domain: FaultDomain::IspAccess,
            link_type: LinkType::Wifi,
            gateway_ip: Some("[REDACTED-IP]".to_owned()),
            gateway_ms: Some(1.5),
            gateway_lost: false,
            isp_hop_ip: Some("[REDACTED-IP]".to_owned()),
            isp_hop_ms: None,
            isp_hop_lost: true,
            anycast_ms: Some(25.0),
            anycast_jitter_ms: Some(2.0),
            anycast_loss_pct: 0.0,
            sys_dns_ms: Some(20.0),
            direct_dns_ms: Some(18.0),
            verdict_text: "ISP hop down".to_owned(),
        }];
        let incidents = vec![Incident {
            id: 7,
            start_ts_ms: 1_000,
            end_ts_ms: Some(5_000),
            duration_s: 4,
            fault_domain: FaultDomain::IspAccess,
            peak_loss_pct: 33.3,
            peak_rtt_ms: Some(140.0),
            router_healthy: true,
            summary: "ISP hop down".to_owned(),
        }];
        let moments = vec![UserMoment {
            id: 1,
            ts_ms: 2_000,
            tag: MomentTag::CallFroze,
            note: Some("Freeze".to_owned()),
            linked_incident_id: Some(7),
            verdict_snapshot_json: "{}".to_owned(),
        }];
        (samples, incidents, moments)
    }

    #[test]
    fn intact_bundle_verifies_valid_and_one_byte_tamper_fails() {
        let entries = sample_entries();
        let (samples, incidents, moments) = sample_rows();
        let bundle = build_evidence_bundle(
            TimeWindow::OneDay,
            3_000,
            &entries,
            &samples,
            &incidents,
            &moments,
            None,
        )
        .unwrap();
        let json = serde_json::to_string_pretty(&bundle).unwrap();
        let ok = verify_bundle_json(&json).unwrap();
        assert!(ok.valid);
        assert_eq!(ok.entries_checked, 2);
        assert_eq!(ok.head_hash, bundle.head_hash);
        assert!(ok.first_broken_seq.is_none());

        let tampered_entry = json.replace("user_moment", "user_momenx");
        let bad_entry = verify_bundle_json(&tampered_entry).unwrap();
        assert!(!bad_entry.valid);

        let tampered_sample = json.replace("ISP hop down", "ISP hop dowx");
        let bad_sample = verify_bundle_json(&tampered_sample).unwrap();
        assert!(!bad_sample.valid);

        let tampered_head = json.replace(&bundle.head_hash, GENESIS_PREV_HASH);
        let bad_head = verify_bundle_json(&tampered_head).unwrap();
        assert!(!bad_head.valid);
    }

    #[test]
    fn redacted_bundle_masks_pii_and_remains_valid() {
        let entries = sample_entries();
        let (samples, incidents, moments) = sample_rows();
        let redactor = Redactor::new(RedactionContext::default());
        let bundle = build_evidence_bundle(
            TimeWindow::SevenDays,
            3_000,
            &entries,
            &samples,
            &incidents,
            &moments,
            Some(&redactor),
        )
        .unwrap();
        let json = serde_json::to_string(&bundle).unwrap();
        assert!(!json.contains("192.168.1.1"));
        assert!(!json.contains("10.56.0.1"));
        assert!(!json.contains("cpe-1.isp.net"));
        assert!(bundle.redacted);
        assert!(bundle.source_head_hash.is_some());

        let check = verify_bundle_json(&json).unwrap();
        assert!(check.valid);
        assert_eq!(check.entries_checked, 2);
    }

    #[test]
    fn minimal_empty_fixture_bundle_verifies_valid() {
        let raw = format!(
            "{{\"entries\":[],\"head_hash\":\"{}\"}}",
            GENESIS_PREV_HASH
        );
        let check = verify_bundle_json(&raw).unwrap();
        assert!(check.valid);
        assert_eq!(check.entries_checked, 0);
    }

    #[test]
    fn high_precision_live_f64_samples_round_trip_valid_checksum() {
        let raw = r#"{
  "format_version": 1,
  "generated_at_ms": 1797685764921,
  "window": "24h",
  "redacted": false,
  "entries": [],
  "head_hash": "0000000000000000000000000000000000000000000000000000000000000000",
  "samples": [
    {
      "id": 1,
      "ts_ms": 1797685761886,
      "fault_domain": "healthy",
      "link_type": "wifi",
      "gateway_ip": "[REDACTED-IP]",
      "gateway_ms": 1.288827,
      "gateway_lost": false,
      "isp_hop_ip": "[REDACTED-IP]",
      "isp_hop_ms": 2.44471,
      "isp_hop_lost": false,
      "anycast_ms": 29.94269866666667,
      "anycast_jitter_ms": 0.0,
      "anycast_loss_pct": 0.0,
      "sys_dns_ms": 38.162324,
      "direct_dns_ms": 12.517556,
      "verdict_text": "All 5 path layers are healthy."
    },
    {
      "id": 2,
      "ts_ms": 1797685763887,
      "fault_domain": "healthy",
      "link_type": "wifi",
      "gateway_ip": "[REDACTED-IP]",
      "gateway_ms": 3.9282120000000003,
      "gateway_lost": false,
      "isp_hop_ip": "[REDACTED-IP]",
      "isp_hop_ms": 4.943274,
      "isp_hop_lost": false,
      "anycast_ms": 25.185823,
      "anycast_jitter_ms": 4.756875666666669,
      "anycast_loss_pct": 0.0,
      "sys_dns_ms": 1.425216,
      "direct_dns_ms": 9.060847,
      "verdict_text": "All 5 path layers are healthy."
    }
  ],
  "incidents": [],
  "moments": []
}"#;
        let orig: EvidenceBundle = serde_json::from_str(raw).unwrap();
        assert_eq!(orig.samples[1].gateway_ms, Some(3.9282120000000003_f64));
        let built = build_evidence_bundle(
            TimeWindow::OneDay,
            orig.generated_at_ms,
            &orig.entries,
            &orig.samples,
            &orig.incidents,
            &orig.moments,
            None,
        )
        .unwrap();
        let serialized = serde_json::to_string_pretty(&built).unwrap();
        assert!(serialized.contains("3.9282120000000003"));
        let check = verify_bundle_json(&serialized).unwrap();
        assert!(check.valid, "failed verification: {check:?}");
    }
}
