//! Consumer accountability suite: redaction, proration, escalation script, A4 dossier, and verification.

pub mod dossier_html;
pub mod proration;
pub mod redactor;
pub mod script_gen;
pub mod verify;

use std::fmt::Write as _;

use crate::contracts::{DossierRequest, DossierResponse, PercentileSummary};
use crate::model::{FaultDomain, Incident, ProbeSample, UserMoment};
use crate::report::dossier_html::{render_dossier_html, DossierHtmlInput};
use crate::report::proration::{calculate_proration, DEFAULT_BILLING_DAYS};
use crate::report::redactor::{RedactionContext, Redactor};
use crate::report::script_gen::{generate_support_script, SupportScriptInput};
use crate::report::verify::build_evidence_bundle;
use crate::store::{Store, StoreError};

/// Errors produced while building or verifying accountability dossiers and bundles.
#[derive(Debug, thiserror::Error)]
pub enum ReportError {
    #[error("store error: {0}")]
    Store(#[from] StoreError),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

/// Computes linear-interpolated RTT percentiles, average loss, and uptime across samples.
pub fn compute_percentiles(samples: &[ProbeSample]) -> PercentileSummary {
    if samples.is_empty() {
        return PercentileSummary {
            sample_count: 0,
            p50_ms: None,
            p95_ms: None,
            p99_ms: None,
            avg_loss_pct: 0.0,
            uptime_pct: 100.0,
        };
    }

    let mut rtts: Vec<f64> = samples
        .iter()
        .filter_map(|s| s.anycast_ms.filter(|v| v.is_finite() && *v >= 0.0))
        .collect();
    rtts.sort_by(f64::total_cmp);

    let avg_loss_pct = round_2(
        samples
            .iter()
            .map(|s| {
                if s.anycast_loss_pct.is_finite() {
                    s.anycast_loss_pct.clamp(0.0, 100.0)
                } else {
                    0.0
                }
            })
            .sum::<f64>()
            / samples.len() as f64,
    );
    let healthy_count = samples
        .iter()
        .filter(|s| s.fault_domain == FaultDomain::Healthy)
        .count();
    let uptime_pct = round_2((healthy_count as f64 / samples.len() as f64) * 100.0);

    PercentileSummary {
        sample_count: samples.len(),
        p50_ms: percentile_linear(&rtts, 0.50),
        p95_ms: percentile_linear(&rtts, 0.95),
        p99_ms: percentile_linear(&rtts, 0.99),
        avg_loss_pct,
        uptime_pct,
    }
}

/// Serializes probe samples into RFC 4180 CSV with spreadsheet formula-prefix neutralization.
pub fn build_samples_csv(samples: &[ProbeSample]) -> String {
    let mut out = String::from(
        "ts_ms,fault_domain,link_type,gateway_ip,gateway_ms,gateway_lost,isp_hop_ip,isp_hop_ms,isp_hop_lost,anycast_ms,anycast_jitter_ms,anycast_loss_pct,sys_dns_ms,direct_dns_ms,verdict_text\n",
    );
    for s in samples {
        let _ = writeln!(
            &mut out,
            "{},{},{},{},{},{},{},{},{},{},{},{:.2},{},{},{}",
            s.ts_ms,
            csv_field(s.fault_domain.as_str()),
            csv_field(s.link_type.as_str()),
            csv_opt_str(s.gateway_ip.as_deref()),
            csv_opt_f64(s.gateway_ms),
            s.gateway_lost,
            csv_opt_str(s.isp_hop_ip.as_deref()),
            csv_opt_f64(s.isp_hop_ms),
            s.isp_hop_lost,
            csv_opt_f64(s.anycast_ms),
            csv_opt_f64(s.anycast_jitter_ms),
            s.anycast_loss_pct,
            csv_opt_f64(s.sys_dns_ms),
            csv_opt_f64(s.direct_dns_ms),
            csv_field(&s.verdict_text),
        );
    }
    out
}

/// Generates a complete accountability dossier (`html`, `csv`, `bundle_json`, `support_script`, `proration`, `ledger_fingerprint`).
pub fn generate_dossier(
    store: &Store,
    req: &DossierRequest,
    now_ms: i64,
) -> Result<DossierResponse, ReportError> {
    let window_start_ms = now_ms.saturating_sub(req.window.duration_ms());
    let raw_samples = store.samples_in_window(window_start_ms, now_ms)?;
    let raw_incidents = store.incidents_in_window(window_start_ms, now_ms)?;
    let raw_moments = store.moments_in_window(window_start_ms, now_ms)?;
    let raw_entries = store.ledger_entries()?;

    let redactor = if req.redact {
        let mut ctx = RedactionContext::default();
        for s in &raw_samples {
            if let Some(ip) = &s.gateway_ip {
                ctx.known_ips.insert(ip.clone());
            }
            if let Some(ip) = &s.isp_hop_ip {
                ctx.known_ips.insert(ip.clone());
            }
        }
        Some(Redactor::new(ctx))
    } else {
        None
    };

    let (samples, incidents, moments, isp_name) = match &redactor {
        None => (raw_samples, raw_incidents, raw_moments, req.isp_name.clone()),
        Some(r) => (
            raw_samples
                .into_iter()
                .map(|s| redact_sample(r, s))
                .collect(),
            raw_incidents
                .into_iter()
                .map(|i| redact_incident(r, i))
                .collect(),
            raw_moments
                .into_iter()
                .map(|m| redact_moment(r, m))
                .collect(),
            r.redact_opt(req.isp_name.as_deref()),
        ),
    };

    let percentiles = compute_percentiles(&samples);
    let proration = calculate_proration(
        &incidents,
        window_start_ms,
        now_ms,
        req.monthly_fee,
        req.currency.as_deref(),
        DEFAULT_BILLING_DAYS,
    );

    let bundle = build_evidence_bundle(
        req.window,
        now_ms,
        &raw_entries,
        &samples,
        &incidents,
        &moments,
        redactor.as_ref(),
    )?;
    let ledger_fingerprint = bundle.head_hash.clone();
    let entries_checked = bundle.entries.len();
    let bundle_json = serde_json::to_string_pretty(&bundle)?;

    let support_script = generate_support_script(&SupportScriptInput {
        isp_name: isp_name.as_deref(),
        window: req.window,
        window_start_ms,
        window_end_ms: now_ms,
        samples: &samples,
        incidents: &incidents,
        moments: &moments,
        percentiles: &percentiles,
        proration: proration.as_ref(),
        ledger_fingerprint: &ledger_fingerprint,
        redacted: req.redact,
    });

    let html = render_dossier_html(&DossierHtmlInput {
        isp_name: isp_name.as_deref(),
        window: req.window,
        generated_at_ms: now_ms,
        window_start_ms,
        window_end_ms: now_ms,
        redacted: req.redact,
        samples: &samples,
        incidents: &incidents,
        moments: &moments,
        percentiles: &percentiles,
        proration: proration.as_ref(),
        support_script: &support_script,
        ledger_fingerprint: &ledger_fingerprint,
        entries_checked,
    });

    let csv = build_samples_csv(&samples);

    Ok(DossierResponse {
        window: req.window,
        generated_at_ms: now_ms,
        redacted: req.redact,
        html,
        csv,
        bundle_json,
        support_script,
        proration,
        ledger_fingerprint,
    })
}

fn redact_sample(r: &Redactor, mut s: ProbeSample) -> ProbeSample {
    s.gateway_ip = r.redact_opt(s.gateway_ip.as_deref());
    s.isp_hop_ip = r.redact_opt(s.isp_hop_ip.as_deref());
    s.verdict_text = r.redact_text(&s.verdict_text);
    s
}

fn redact_incident(r: &Redactor, mut i: Incident) -> Incident {
    i.summary = r.redact_text(&i.summary);
    i
}

fn redact_moment(r: &Redactor, mut m: UserMoment) -> UserMoment {
    m.note = r.redact_opt(m.note.as_deref());
    m.verdict_snapshot_json = match serde_json::from_str::<serde_json::Value>(
        &m.verdict_snapshot_json,
    ) {
        Ok(val) => serde_json::to_string(&r.redact_json_value(&val))
            .unwrap_or_else(|_| r.redact_text(&m.verdict_snapshot_json)),
        Err(_) => r.redact_text(&m.verdict_snapshot_json),
    };
    m
}

fn percentile_linear(sorted: &[f64], p: f64) -> Option<f64> {
    if sorted.is_empty() {
        return None;
    }
    if sorted.len() == 1 {
        return Some(round_2(sorted[0]));
    }
    let idx = p.clamp(0.0, 1.0) * (sorted.len() - 1) as f64;
    let lo = idx.floor() as usize;
    let hi = idx.ceil() as usize;
    let frac = idx - lo as f64;
    Some(round_2(sorted[lo] + (sorted[hi] - sorted[lo]) * frac))
}

fn round_2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

fn csv_opt_f64(value: Option<f64>) -> String {
    value
        .filter(|v| v.is_finite())
        .map(|v| format!("{v:.2}"))
        .unwrap_or_default()
}

fn csv_opt_str(value: Option<&str>) -> String {
    value.map(csv_field).unwrap_or_default()
}

fn csv_field(raw: &str) -> String {
    // Prefix spreadsheet formula triggers so CSV exports cannot execute formulas in Excel/Calc.
    let neutralized = if raw
        .chars()
        .next()
        .is_some_and(|c| matches!(c, '=' | '+' | '-' | '@' | '\t' | '\r'))
    {
        format!("'{raw}")
    } else {
        raw.to_owned()
    };
    if neutralized.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", neutralized.replace('"', "\"\""))
    } else {
        neutralized
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contracts::TimeWindow;
    use crate::model::{
        ActivityReadiness, BlameVerdict, LinkType, MomentTag, NewProbeSample, ReadinessGrade,
    };
    use crate::report::verify::verify_bundle_json;

    #[test]
    fn end_to_end_redacted_dossier_leaks_zero_pii_and_verifies_valid() {
        let mut store = Store::open_in_memory().unwrap();
        let now_ms = 1_766_148_000_000;
        let sample = NewProbeSample {
            ts_ms: now_ms - 60_000,
            fault_domain: FaultDomain::IspAccess,
            link_type: LinkType::Wifi,
            gateway_ip: Some("192.168.42.1".to_owned()),
            gateway_ms: Some(1.4),
            gateway_lost: false,
            isp_hop_ip: Some("10.99.88.1".to_owned()),
            isp_hop_ms: None,
            isp_hop_lost: true,
            anycast_ms: Some(42.0),
            anycast_jitter_ms: Some(5.0),
            anycast_loss_pct: 33.3,
            sys_dns_ms: Some(25.0),
            direct_dns_ms: Some(18.0),
            verdict_text:
                "ISP hop 203.0.113.77 via cpe-9.isp.net failed on MAC aa:bb:cc:dd:ee:ff SSID: HomeNet"
                    .to_owned(),
        };
        let verdict = BlameVerdict {
            fault_domain: FaultDomain::IspAccess,
            router_healthy: true,
            verdict_text: sample.verdict_text.clone(),
            readiness: ActivityReadiness {
                video_calls: ReadinessGrade::Disrupted,
                gaming: ReadinessGrade::Disrupted,
                streaming: ReadinessGrade::Risky,
                browsing: ReadinessGrade::Smooth,
            },
        };
        store.record_probe(&sample, &verdict).unwrap();
        store
            .record_moment(
                now_ms - 30_000,
                MomentTag::CallFroze,
                Some("Client 2001:db8::42 host thinkpad.local dropped".to_owned()),
                &serde_json::json!({
                    "gateway_ip": "192.168.42.1",
                    "isp_hop_ip": "10.99.88.1",
                    "verdict_text": sample.verdict_text
                }),
            )
            .unwrap();

        let resp = generate_dossier(
            &store,
            &DossierRequest {
                window: TimeWindow::OneDay,
                redact: true,
                monthly_fee: Some(79.99),
                currency: Some("USD".to_owned()),
                isp_name: Some("Example Fiber ISP".to_owned()),
            },
            now_ms,
        )
        .unwrap();

        for artifact in [&resp.html, &resp.csv, &resp.bundle_json, &resp.support_script] {
            for secret in [
                "192.168.42.1",
                "10.99.88.1",
                "203.0.113.77",
                "2001:db8::42",
                "cpe-9.isp.net",
                "thinkpad.local",
                "aa:bb:cc:dd:ee:ff",
                "HomeNet",
            ] {
                assert!(
                    !artifact.contains(secret),
                    "leaked `{secret}` in redacted dossier output"
                );
            }
            assert!(!artifact.contains('\u{2014}'));
        }

        let check = verify_bundle_json(&resp.bundle_json).unwrap();
        assert!(check.valid);
        assert_eq!(check.entries_checked, 1);
        assert!(resp.proration.is_some());
    }

    #[test]
    fn csv_neutralizes_formula_injection_and_escapes_quotes() {
        let csv = build_samples_csv(&[ProbeSample {
            id: 1,
            ts_ms: 1000,
            fault_domain: FaultDomain::Healthy,
            link_type: LinkType::Ethernet,
            gateway_ip: Some("192.168.1.1".to_owned()),
            gateway_ms: Some(1.0),
            gateway_lost: false,
            isp_hop_ip: None,
            isp_hop_ms: None,
            isp_hop_lost: false,
            anycast_ms: Some(20.0),
            anycast_jitter_ms: Some(1.0),
            anycast_loss_pct: 0.0,
            sys_dns_ms: Some(10.0),
            direct_dns_ms: Some(9.0),
            verdict_text: "=cmd|' /C calc'!A0, \"ok\"".to_owned(),
        }]);
        assert!(csv.contains("\"'=cmd|' /C calc'!A0, \"\"ok\"\"\""));
    }
}
