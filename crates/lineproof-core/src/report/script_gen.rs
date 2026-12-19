//! Plain-text Tier-1/Tier-2 ISP escalation script builder.

use std::fmt::Write as _;

use chrono::{TimeZone, Utc};

use crate::contracts::{PercentileSummary, ProrationSummary, TimeWindow};
use crate::model::{Incident, ProbeSample, UserMoment};
use crate::report::proration::is_isp_attributable;

/// Input context required to assemble a factual ISP escalation script.
pub struct SupportScriptInput<'a> {
    pub isp_name: Option<&'a str>,
    pub window: TimeWindow,
    pub window_start_ms: i64,
    pub window_end_ms: i64,
    pub samples: &'a [ProbeSample],
    pub incidents: &'a [Incident],
    pub moments: &'a [UserMoment],
    pub percentiles: &'a PercentileSummary,
    pub proration: Option<&'a ProrationSummary>,
    pub ledger_fingerprint: &'a str,
    pub redacted: bool,
}

/// Generates a copy-paste escalation script citing verified router health and ISP hop failures.
pub fn generate_support_script(input: &SupportScriptInput<'_>) -> String {
    let isp_label = input
        .isp_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("ISP Technical Support");

    let gateway_endpoint = input
        .samples
        .iter()
        .rev()
        .find_map(|s| s.gateway_ip.as_deref())
        .unwrap_or("local gateway");
    let isp_hop_endpoint = input
        .samples
        .iter()
        .rev()
        .find_map(|s| s.isp_hop_ip.as_deref())
        .unwrap_or("ISP first hop");

    let gw_rtts: Vec<f64> = input
        .samples
        .iter()
        .filter_map(|s| s.gateway_ms.filter(|v| v.is_finite()))
        .collect();
    let gw_avg_ms = mean(&gw_rtts);
    let gw_drops = input.samples.iter().filter(|s| s.gateway_lost).count();
    let isp_drops = input.samples.iter().filter(|s| s.isp_hop_lost).count();

    let isp_incidents: Vec<&Incident> = input
        .incidents
        .iter()
        .filter(|i| is_isp_attributable(i))
        .collect();
    let isp_downtime_s: i64 = isp_incidents
        .iter()
        .map(|i| i.duration_s.max(0))
        .fold(0i64, i64::saturating_add);
    let peak_loss = isp_incidents
        .iter()
        .map(|i| i.peak_loss_pct)
        .fold(0.0f64, f64::max);
    let peak_rtt = isp_incidents
        .iter()
        .filter_map(|i| i.peak_rtt_ms.filter(|v| v.is_finite()))
        .reduce(f64::max);
    let router_healthy_count = isp_incidents.iter().filter(|i| i.router_healthy).count();

    let mut out = String::with_capacity(1024);
    let _ = writeln!(
        &mut out,
        "Hello {isp_label},"
    );
    let _ = writeln!(&mut out);
    let _ = writeln!(
        &mut out,
        "I am escalating recurring upstream line degradation captured by Lineproof over the last {} ({} to {}).",
        input.window.as_str(),
        format_utc(input.window_start_ms),
        format_utc(input.window_end_ms),
    );
    if input.redacted {
        let _ = writeln!(
            &mut out,
            "Note: Privacy Mode is enabled. Network addresses, MACs, SSIDs, and hostnames are deterministically redacted."
        );
    }
    let _ = writeln!(&mut out);

    let _ = writeln!(&mut out, "1. Verified Local Router Health");
    match gw_avg_ms {
        Some(avg) => {
            let _ = writeln!(
                &mut out,
                "- Local router ({gateway_endpoint}) averaged {avg:.1} ms RTT with {gw_drops} dropped probe(s) across {} samples.",
                input.samples.len()
            );
        }
        None => {
            let _ = writeln!(
                &mut out,
                "- Local router ({gateway_endpoint}) recorded {gw_drops} dropped probe(s) across {} samples.",
                input.samples.len()
            );
        }
    }
    if !isp_incidents.is_empty() {
        let _ = writeln!(
            &mut out,
            "- Local router remained healthy during {router_healthy_count} of {} ISP-attributable incident(s).",
            isp_incidents.len()
        );
    }
    let _ = writeln!(&mut out);

    let _ = writeln!(&mut out, "2. ISP Hop Failures & Upstream Metrics");
    let _ = writeln!(
        &mut out,
        "- ISP first hop ({isp_hop_endpoint}) dropped {isp_drops} probe(s)."
    );
    let _ = writeln!(
        &mut out,
        "- ISP-attributable incidents: {} (total recorded duration: {}s, peak packet loss: {peak_loss:.1}%{}).",
        isp_incidents.len(),
        isp_downtime_s,
        peak_rtt
            .map(|ms| format!(", peak RTT: {ms:.1} ms"))
            .unwrap_or_default(),
    );
    let _ = writeln!(
        &mut out,
        "- Window summary: uptime {:.2}%, avg loss {:.2}%, p50/p95/p99 RTT: {} / {} / {}.",
        input.percentiles.uptime_pct,
        input.percentiles.avg_loss_pct,
        fmt_opt_ms(input.percentiles.p50_ms),
        fmt_opt_ms(input.percentiles.p95_ms),
        fmt_opt_ms(input.percentiles.p99_ms),
    );
    let _ = writeln!(&mut out);

    let mut section_num = 3usize;
    if !isp_incidents.is_empty() {
        let _ = writeln!(&mut out, "{section_num}. Notable ISP Incidents (UTC, up to 5)");
        section_num += 1;
        for inc in isp_incidents.iter().take(5) {
            let _ = writeln!(
                &mut out,
                "- #{} [{}] {} ({}s, loss {:.1}%, router_healthy={}): {}",
                inc.id,
                inc.fault_domain.as_str(),
                format_utc(inc.start_ts_ms),
                inc.duration_s,
                inc.peak_loss_pct,
                inc.router_healthy,
                inc.summary,
            );
        }
        let _ = writeln!(&mut out);
    }

    if !input.moments.is_empty() {
        let _ = writeln!(&mut out, "{section_num}. User-Marked Impact Moments (up to 5)");
        for moment in input.moments.iter().take(5) {
            let linked = moment
                .linked_incident_id
                .map(|id| format!("incident #{id}"))
                .unwrap_or_else(|| "no linked incident".to_owned());
            let note = moment
                .note
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("no additional note");
            let _ = writeln!(
                &mut out,
                "- {} [{}] ({linked}): {note}",
                format_utc(moment.ts_ms),
                moment.tag.as_str(),
            );
        }
        let _ = writeln!(&mut out);
    }

    if let Some(p) = input.proration {
        let _ = writeln!(
            &mut out,
            "Billing Credit Request: {:.2} {} estimated prorated credit for {:.2} hours ({}s) of ISP-attributable downtime on a {:.2} {} / {}d cycle.",
            p.estimated_credit,
            p.currency,
            p.isp_downtime_hours,
            p.isp_downtime_s,
            p.monthly_fee,
            p.currency,
            p.billing_days,
        );
        let _ = writeln!(&mut out);
    }

    let _ = writeln!(
        &mut out,
        "Please escalate this ticket to Tier-2 line diagnostics to inspect the local node/CMTS/OLT path and packet loss at {isp_hop_endpoint}."
    );
    let _ = writeln!(
        &mut out,
        "Integrity Proof: SHA-256 ledger head {} (verify offline with `lineproofd verify <bundle>`).",
        input.ledger_fingerprint,
    );

    out
}

fn mean(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    Some(values.iter().sum::<f64>() / values.len() as f64)
}

fn fmt_opt_ms(v: Option<f64>) -> String {
    v.map(|ms| format!("{ms:.1} ms"))
        .unwrap_or_else(|| "n/a".to_owned())
}

fn format_utc(ts_ms: i64) -> String {
    Utc.timestamp_millis_opt(ts_ms)
        .single()
        .map(|dt| dt.format("%Y-%m-%d %H:%M:%S UTC").to_string())
        .unwrap_or_else(|| format!("{ts_ms}ms"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{FaultDomain, LinkType, MomentTag};

    #[test]
    fn script_cites_router_health_isp_hop_failures_and_proration() {
        let samples = vec![
            ProbeSample {
                id: 1,
                ts_ms: 1_766_147_940_000,
                fault_domain: FaultDomain::Healthy,
                link_type: LinkType::Ethernet,
                gateway_ip: Some("[REDACTED-IP]".to_owned()),
                gateway_ms: Some(1.3),
                gateway_lost: false,
                isp_hop_ip: Some("[REDACTED-IP]".to_owned()),
                isp_hop_ms: Some(9.5),
                isp_hop_lost: false,
                anycast_ms: Some(19.0),
                anycast_jitter_ms: Some(1.2),
                anycast_loss_pct: 0.0,
                sys_dns_ms: Some(20.0),
                direct_dns_ms: Some(17.0),
                verdict_text: "All 5 path layers are healthy.".to_owned(),
            },
            ProbeSample {
                id: 2,
                ts_ms: 1_766_148_000_000,
                fault_domain: FaultDomain::IspAccess,
                link_type: LinkType::Ethernet,
                gateway_ip: Some("[REDACTED-IP]".to_owned()),
                gateway_ms: Some(1.5),
                gateway_lost: false,
                isp_hop_ip: Some("[REDACTED-IP]".to_owned()),
                isp_hop_ms: None,
                isp_hop_lost: true,
                anycast_ms: Some(45.0),
                anycast_jitter_ms: Some(9.0),
                anycast_loss_pct: 33.3,
                sys_dns_ms: Some(25.0),
                direct_dns_ms: Some(18.0),
                verdict_text: "Router is healthy; ISP first hop is dropping packets.".to_owned(),
            },
        ];
        let incidents = vec![Incident {
            id: 7,
            start_ts_ms: 1_766_147_970_000,
            end_ts_ms: Some(1_766_148_090_000),
            duration_s: 120,
            fault_domain: FaultDomain::IspAccess,
            peak_loss_pct: 33.3,
            peak_rtt_ms: Some(182.4),
            router_healthy: true,
            summary: "Router is healthy; ISP first hop is dropping packets.".to_owned(),
        }];
        let moments = vec![UserMoment {
            id: 3,
            ts_ms: 1_766_147_990_000,
            tag: MomentTag::CallFroze,
            note: Some("Video call froze".to_owned()),
            linked_incident_id: Some(7),
            verdict_snapshot_json: "{}".to_owned(),
        }];
        let percentiles = PercentileSummary {
            sample_count: 2,
            p50_ms: Some(32.0),
            p95_ms: Some(43.7),
            p99_ms: Some(44.7),
            avg_loss_pct: 16.65,
            uptime_pct: 50.0,
        };
        let proration = ProrationSummary {
            monthly_fee: 79.99,
            currency: "USD".to_owned(),
            billing_days: 30,
            total_downtime_s: 120,
            isp_downtime_s: 120,
            isp_downtime_hours: 0.03,
            estimated_credit: 0.0,
        };
        let script = generate_support_script(&SupportScriptInput {
            isp_name: Some("Example Fiber ISP"),
            window: TimeWindow::SevenDays,
            window_start_ms: 1_765_543_200_000,
            window_end_ms: 1_766_148_000_000,
            samples: &samples,
            incidents: &incidents,
            moments: &moments,
            percentiles: &percentiles,
            proration: Some(&proration),
            ledger_fingerprint: "abc123",
            redacted: true,
        });

        assert!(script.contains("Example Fiber ISP"));
        assert!(script.contains("Verified Local Router Health"));
        assert!(script.contains("averaged 1.4 ms RTT"));
        assert!(script.contains("remained healthy during 1 of 1 ISP-attributable incident(s)"));
        assert!(script.contains("dropped 1 probe(s)"));
        assert!(script.contains("peak packet loss: 33.3%"));
        assert!(script.contains("Billing Credit Request"));
        assert!(script.contains("lineproofd verify"));
        assert!(script.contains("abc123"));
        assert!(!script.contains('\u{2014}'));
    }

    #[test]
    fn script_numbers_moments_sequentially_when_no_incidents_exist() {
        let moments = vec![UserMoment {
            id: 1,
            ts_ms: 1_766_147_990_000,
            tag: MomentTag::CallFroze,
            note: Some("verify test".to_owned()),
            linked_incident_id: None,
            verdict_snapshot_json: "{}".to_owned(),
        }];
        let percentiles = PercentileSummary {
            sample_count: 0,
            p50_ms: None,
            p95_ms: None,
            p99_ms: None,
            avg_loss_pct: 0.0,
            uptime_pct: 100.0,
        };
        let script = generate_support_script(&SupportScriptInput {
            isp_name: Some("Test ISP"),
            window: TimeWindow::OneHour,
            window_start_ms: 1_766_144_400_000,
            window_end_ms: 1_766_148_000_000,
            samples: &[],
            incidents: &[],
            moments: &moments,
            percentiles: &percentiles,
            proration: None,
            ledger_fingerprint: "abc123",
            redacted: true,
        });
        assert!(script.contains("3. User-Marked Impact Moments (up to 5)"));
        assert!(!script.contains("4. User-Marked Impact Moments"));
    }
}
