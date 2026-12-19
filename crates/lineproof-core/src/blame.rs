//! Deterministic 5-layer fault-blame attribution and activity readiness grading.

use crate::model::{ActivityReadiness, BlameVerdict, FaultDomain, ProbeSnapshot, ReadinessGrade};

/// Configurable latency, loss, and consensus thresholds for fault attribution.
#[derive(Debug, Clone, PartialEq)]
pub struct BlameThresholds {
    pub router_spike_ms: f64,
    pub isp_hop_spike_ms: f64,
    pub anycast_degraded_ms: f64,
    pub anycast_loss_degraded_pct: f64,
    pub anycast_consensus_min: usize,
    pub dns_stall_ms: f64,
    pub direct_dns_healthy_ms: f64,
}

impl Default for BlameThresholds {
    fn default() -> Self {
        Self {
            router_spike_ms: 50.0,
            isp_hop_spike_ms: 120.0,
            anycast_degraded_ms: 150.0,
            anycast_loss_degraded_pct: 5.0,
            anycast_consensus_min: 2,
            dns_stall_ms: 250.0,
            direct_dns_healthy_ms: 120.0,
        }
    }
}

/// Filters non-finite and negative latency values so they cannot pass `< threshold` checks.
pub(crate) fn sanitize_ms(value: Option<f64>) -> Option<f64> {
    value.filter(|v| v.is_finite() && *v >= 0.0)
}

/// Normalizes packet-loss percentages into `0.0..=100.0`, treating `+Inf` as total loss.
pub(crate) fn sanitize_loss_pct(value: f64) -> f64 {
    if value.is_nan() {
        0.0
    } else if value.is_infinite() {
        if value.is_sign_positive() {
            100.0
        } else {
            0.0
        }
    } else {
        value.clamp(0.0, 100.0)
    }
}

/// Evaluates a probe snapshot using default thresholds.
pub fn evaluate(snapshot: &ProbeSnapshot) -> BlameVerdict {
    evaluate_with_thresholds(snapshot, &BlameThresholds::default())
}

/// Evaluates a probe snapshot into a deterministic fault domain and activity grades.
pub fn evaluate_with_thresholds(
    snapshot: &ProbeSnapshot,
    thresholds: &BlameThresholds,
) -> BlameVerdict {
    let gateway_ms = sanitize_ms(snapshot.gateway_ms);
    let isp_hop_ms = sanitize_ms(snapshot.isp_hop_ms);
    let anycast_ms = sanitize_ms(snapshot.anycast_ms);
    let anycast_loss_pct = sanitize_loss_pct(snapshot.anycast_loss_pct);
    let sys_dns_ms = sanitize_ms(snapshot.sys_dns_ms);
    let direct_dns_ms = sanitize_ms(snapshot.direct_dns_ms);

    let all_anycast_failed = if snapshot.anycast_results.is_empty() {
        anycast_loss_pct >= 100.0 || anycast_ms.is_none()
    } else {
        snapshot
            .anycast_results
            .iter()
            .all(|r| !r.reachable || sanitize_ms(r.rtt_ms).is_none())
    };
    let sys_dns_down = snapshot.sys_dns_failed || sys_dns_ms.is_none();
    let direct_dns_down = snapshot.direct_dns_failed || direct_dns_ms.is_none();
    let router_ok = snapshot.gateway_ip.is_some()
        && !snapshot.gateway_lost
        && gateway_ms.is_some_and(|ms| ms < thresholds.router_spike_ms);

    let (fault_domain, router_healthy, verdict_text) = if !snapshot.link_up {
        (
            FaultDomain::LocalLink,
            false,
            "Local network adapter link is down; check Wi-Fi or Ethernet cable.".to_owned(),
        )
    } else if snapshot.gateway_ip.is_none()
        || (snapshot.gateway_lost && all_anycast_failed && sys_dns_down && direct_dns_down)
    {
        (
            FaultDomain::TotalOffline,
            false,
            "No reachable gateway or upstream path detected; connection is offline.".to_owned(),
        )
    } else if !router_ok {
        let detail = if snapshot.gateway_lost {
            "Local router is dropping probes; check router load or local link."
        } else {
            "Local router latency spiked; issue is inside the local network."
        };
        (FaultDomain::Router, false, detail.to_owned())
    } else if snapshot.isp_hop_ip.is_none() && all_anycast_failed && sys_dns_down && direct_dns_down
    {
        (
            FaultDomain::TotalOffline,
            true,
            "Router is healthy, but no ISP hop or upstream target is reachable.".to_owned(),
        )
    } else if snapshot.isp_hop_ip.is_some()
        && (snapshot.isp_hop_lost || isp_hop_ms.is_some_and(|ms| ms >= thresholds.isp_hop_spike_ms))
    {
        let detail = if snapshot.isp_hop_lost {
            "Router is healthy; ISP first hop is dropping packets."
        } else {
            "Router is healthy; ISP first hop latency is elevated."
        };
        (FaultDomain::IspAccess, true, detail.to_owned())
    } else if is_upstream_degraded(snapshot, anycast_ms, anycast_loss_pct, thresholds) {
        (
            FaultDomain::UpstreamBackbone,
            true,
            "Router is healthy; multiple upstream anycast targets are degraded.".to_owned(),
        )
    } else if (snapshot.sys_dns_failed
        || sys_dns_ms.is_some_and(|ms| ms >= thresholds.dns_stall_ms))
        && !snapshot.direct_dns_failed
        && direct_dns_ms.is_some_and(|ms| ms < thresholds.direct_dns_healthy_ms)
    {
        let detail = if snapshot.sys_dns_failed {
            "Router and upstream path are healthy; system DNS resolver failed while direct DNS succeeded."
        } else {
            "Router and upstream path are healthy; system DNS resolver is stalling while direct DNS is fast."
        };
        (FaultDomain::DnsResolver, true, detail.to_owned())
    } else {
        (
            FaultDomain::Healthy,
            true,
            "All 5 path layers are healthy.".to_owned(),
        )
    };

    let readiness = grade_activities(snapshot, fault_domain, thresholds);
    BlameVerdict {
        fault_domain,
        router_healthy,
        verdict_text,
        readiness,
    }
}

fn is_upstream_degraded(
    snapshot: &ProbeSnapshot,
    anycast_ms: Option<f64>,
    anycast_loss_pct: f64,
    thresholds: &BlameThresholds,
) -> bool {
    if snapshot.anycast_results.len() >= thresholds.anycast_consensus_min {
        let degraded_count = snapshot
            .anycast_results
            .iter()
            .filter(|r| {
                !r.reachable
                    || sanitize_ms(r.rtt_ms).is_none_or(|ms| ms >= thresholds.anycast_degraded_ms)
            })
            .count();
        degraded_count >= thresholds.anycast_consensus_min
    } else {
        anycast_loss_pct >= thresholds.anycast_loss_degraded_pct
            || anycast_ms.is_some_and(|ms| ms >= thresholds.anycast_degraded_ms)
    }
}

fn effective_anycast_rtt_ms(snapshot: &ProbeSnapshot) -> Option<f64> {
    if let Some(rtt) = sanitize_ms(snapshot.anycast_ms) {
        return Some(rtt);
    }
    let mut sum = 0.0;
    let mut count = 0usize;
    for result in &snapshot.anycast_results {
        if result.reachable {
            if let Some(rtt) = sanitize_ms(result.rtt_ms) {
                sum += rtt;
                count += 1;
            }
        }
    }
    if count > 0 {
        Some(sum / count as f64)
    } else {
        None
    }
}

/// Grades human-facing activities from a snapshot and its attributed fault domain.
pub fn grade_activities(
    snapshot: &ProbeSnapshot,
    fault_domain: FaultDomain,
    thresholds: &BlameThresholds,
) -> ActivityReadiness {
    if matches!(
        fault_domain,
        FaultDomain::LocalLink | FaultDomain::TotalOffline
    ) {
        return ActivityReadiness {
            video_calls: ReadinessGrade::Disrupted,
            gaming: ReadinessGrade::Disrupted,
            streaming: ReadinessGrade::Disrupted,
            browsing: ReadinessGrade::Disrupted,
        };
    }

    let rtt = effective_anycast_rtt_ms(snapshot);
    let jitter = sanitize_ms(snapshot.anycast_jitter_ms).unwrap_or(0.0);
    let loss = sanitize_loss_pct(snapshot.anycast_loss_pct);
    let sys_dns_ms = sanitize_ms(snapshot.sys_dns_ms);
    let hop_degraded = matches!(
        fault_domain,
        FaultDomain::Router | FaultDomain::IspAccess | FaultDomain::UpstreamBackbone
    );

    let video_calls = if loss >= 3.0 || jitter >= 30.0 || rtt.is_none_or(|v| v >= 200.0) {
        ReadinessGrade::Disrupted
    } else if loss >= 1.0 || jitter >= 15.0 || rtt.is_some_and(|v| v >= 100.0) || hop_degraded {
        ReadinessGrade::Risky
    } else {
        ReadinessGrade::Smooth
    };

    let gaming = if loss >= 2.0 || jitter >= 25.0 || rtt.is_none_or(|v| v >= 150.0) {
        ReadinessGrade::Disrupted
    } else if loss >= 0.5 || jitter >= 10.0 || rtt.is_some_and(|v| v >= 60.0) || hop_degraded {
        ReadinessGrade::Risky
    } else {
        ReadinessGrade::Smooth
    };

    let streaming = if loss >= 8.0 || rtt.is_none_or(|v| v >= 400.0) {
        ReadinessGrade::Disrupted
    } else if loss >= 2.0 || jitter >= 50.0 || rtt.is_some_and(|v| v >= 200.0) {
        ReadinessGrade::Risky
    } else {
        ReadinessGrade::Smooth
    };

    let browsing = if loss >= 10.0
        || rtt.is_none_or(|v| v >= 500.0)
        || snapshot.sys_dns_failed
        || (fault_domain == FaultDomain::DnsResolver && sys_dns_ms.is_none_or(|v| v >= 1000.0))
    {
        ReadinessGrade::Disrupted
    } else if loss >= 3.0
        || rtt.is_some_and(|v| v >= 200.0)
        || fault_domain == FaultDomain::DnsResolver
        || sys_dns_ms.is_some_and(|v| v >= thresholds.dns_stall_ms)
    {
        ReadinessGrade::Risky
    } else {
        ReadinessGrade::Smooth
    };

    ActivityReadiness {
        video_calls,
        gaming,
        streaming,
        browsing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AnycastTargetResult, LinkType, MomentTag};

    fn healthy_snapshot() -> ProbeSnapshot {
        ProbeSnapshot {
            ts_ms: 1_700_000_000_000,
            link_type: LinkType::Ethernet,
            link_up: true,
            gateway_ip: Some("192.168.1.1".to_owned()),
            gateway_ms: Some(1.5),
            gateway_lost: false,
            isp_hop_ip: Some("10.10.0.1".to_owned()),
            isp_hop_ms: Some(11.0),
            isp_hop_lost: false,
            anycast_results: vec![
                AnycastTargetResult {
                    target: "1.1.1.1:443".to_owned(),
                    rtt_ms: Some(18.0),
                    reachable: true,
                },
                AnycastTargetResult {
                    target: "8.8.8.8:443".to_owned(),
                    rtt_ms: Some(21.0),
                    reachable: true,
                },
                AnycastTargetResult {
                    target: "9.9.9.9:443".to_owned(),
                    rtt_ms: Some(23.0),
                    reachable: true,
                },
            ],
            anycast_ms: Some(20.7),
            anycast_jitter_ms: Some(2.4),
            anycast_loss_pct: 0.0,
            sys_dns_ms: Some(24.0),
            sys_dns_failed: false,
            direct_dns_ms: Some(18.0),
            direct_dns_failed: false,
        }
    }

    #[test]
    fn classifies_healthy_connection() {
        let verdict = evaluate(&healthy_snapshot());
        assert_eq!(verdict.fault_domain, FaultDomain::Healthy);
        assert!(verdict.router_healthy);
        assert!(!verdict.verdict_text.contains('\u{2014}'));
        assert_eq!(
            verdict.readiness,
            ActivityReadiness {
                video_calls: ReadinessGrade::Smooth,
                gaming: ReadinessGrade::Smooth,
                streaming: ReadinessGrade::Smooth,
                browsing: ReadinessGrade::Smooth,
            }
        );
    }

    #[test]
    fn classifies_local_link_down() {
        let mut s = healthy_snapshot();
        s.link_up = false;
        let verdict = evaluate(&s);
        assert_eq!(verdict.fault_domain, FaultDomain::LocalLink);
        assert!(!verdict.router_healthy);
        assert_eq!(verdict.readiness.video_calls, ReadinessGrade::Disrupted);
        assert_eq!(verdict.readiness.gaming, ReadinessGrade::Disrupted);
        assert_eq!(verdict.readiness.streaming, ReadinessGrade::Disrupted);
        assert_eq!(verdict.readiness.browsing, ReadinessGrade::Disrupted);
    }

    #[test]
    fn classifies_router_spike_and_router_loss() {
        let mut spike = healthy_snapshot();
        spike.gateway_ms = Some(75.0);
        let spike_verdict = evaluate(&spike);
        assert_eq!(spike_verdict.fault_domain, FaultDomain::Router);
        assert!(!spike_verdict.router_healthy);
        assert_eq!(spike_verdict.readiness.video_calls, ReadinessGrade::Risky);
        assert_eq!(spike_verdict.readiness.gaming, ReadinessGrade::Risky);

        let mut loss = healthy_snapshot();
        loss.gateway_lost = true;
        loss.gateway_ms = None;
        let loss_verdict = evaluate(&loss);
        assert_eq!(loss_verdict.fault_domain, FaultDomain::Router);
        assert!(!loss_verdict.router_healthy);
    }

    #[test]
    fn classifies_isp_hop_loss_and_spike_with_healthy_router() {
        let mut loss = healthy_snapshot();
        loss.isp_hop_lost = true;
        loss.isp_hop_ms = None;
        let loss_verdict = evaluate(&loss);
        assert_eq!(loss_verdict.fault_domain, FaultDomain::IspAccess);
        assert!(loss_verdict.router_healthy);
        assert_eq!(loss_verdict.readiness.video_calls, ReadinessGrade::Risky);
        assert_eq!(loss_verdict.readiness.gaming, ReadinessGrade::Risky);

        let mut spike = healthy_snapshot();
        spike.isp_hop_ms = Some(145.0);
        let spike_verdict = evaluate(&spike);
        assert_eq!(spike_verdict.fault_domain, FaultDomain::IspAccess);
        assert!(spike_verdict.router_healthy);
    }

    #[test]
    fn requires_anycast_consensus_for_upstream_backbone() {
        let mut single_fail = healthy_snapshot();
        single_fail.anycast_results[2] = AnycastTargetResult {
            target: "9.9.9.9:443".to_owned(),
            rtt_ms: None,
            reachable: false,
        };
        single_fail.anycast_loss_pct = 33.3;
        let single_verdict = evaluate(&single_fail);
        assert_eq!(single_verdict.fault_domain, FaultDomain::Healthy);
        assert!(single_verdict.router_healthy);

        let mut consensus_fail = single_fail.clone();
        consensus_fail.anycast_results[1] = AnycastTargetResult {
            target: "8.8.8.8:443".to_owned(),
            rtt_ms: None,
            reachable: false,
        };
        consensus_fail.anycast_loss_pct = 66.7;
        let consensus_verdict = evaluate(&consensus_fail);
        assert_eq!(
            consensus_verdict.fault_domain,
            FaultDomain::UpstreamBackbone
        );
        assert!(consensus_verdict.router_healthy);

        let mut summary_only = healthy_snapshot();
        summary_only.anycast_results.clear();
        summary_only.anycast_loss_pct = 10.0;
        assert_eq!(
            evaluate(&summary_only).fault_domain,
            FaultDomain::UpstreamBackbone
        );
    }

    #[test]
    fn classifies_dns_stall_and_failure_only_when_direct_dns_healthy() {
        let mut stall = healthy_snapshot();
        stall.sys_dns_ms = Some(320.0);
        stall.direct_dns_ms = Some(20.0);
        let stall_verdict = evaluate(&stall);
        assert_eq!(stall_verdict.fault_domain, FaultDomain::DnsResolver);
        assert!(stall_verdict.router_healthy);
        assert_eq!(stall_verdict.readiness.browsing, ReadinessGrade::Risky);
        assert_eq!(stall_verdict.readiness.video_calls, ReadinessGrade::Smooth);

        let mut failed = healthy_snapshot();
        failed.sys_dns_failed = true;
        failed.sys_dns_ms = None;
        let failed_verdict = evaluate(&failed);
        assert_eq!(failed_verdict.fault_domain, FaultDomain::DnsResolver);
        assert_eq!(failed_verdict.readiness.browsing, ReadinessGrade::Disrupted);

        let mut both_failed = failed.clone();
        both_failed.direct_dns_failed = true;
        both_failed.direct_dns_ms = None;
        assert_eq!(evaluate(&both_failed).fault_domain, FaultDomain::Healthy);
    }

    #[test]
    fn classifies_total_offline_variants() {
        let mut no_gw = healthy_snapshot();
        no_gw.gateway_ip = None;
        no_gw.gateway_ms = None;
        let v1 = evaluate(&no_gw);
        assert_eq!(v1.fault_domain, FaultDomain::TotalOffline);
        assert!(!v1.router_healthy);
        assert_eq!(v1.readiness.browsing, ReadinessGrade::Disrupted);

        let mut gw_blackout = healthy_snapshot();
        gw_blackout.gateway_lost = true;
        gw_blackout.gateway_ms = None;
        for r in &mut gw_blackout.anycast_results {
            r.reachable = false;
            r.rtt_ms = None;
        }
        gw_blackout.anycast_ms = None;
        gw_blackout.anycast_loss_pct = 100.0;
        gw_blackout.sys_dns_failed = true;
        gw_blackout.sys_dns_ms = None;
        gw_blackout.direct_dns_failed = true;
        gw_blackout.direct_dns_ms = None;
        assert_eq!(
            evaluate(&gw_blackout).fault_domain,
            FaultDomain::TotalOffline
        );

        let mut post_gw_blackout = gw_blackout;
        post_gw_blackout.gateway_lost = false;
        post_gw_blackout.gateway_ms = Some(2.0);
        post_gw_blackout.isp_hop_ip = None;
        post_gw_blackout.isp_hop_ms = None;
        let v3 = evaluate(&post_gw_blackout);
        assert_eq!(v3.fault_domain, FaultDomain::TotalOffline);
        assert!(v3.router_healthy);
    }

    #[test]
    fn grades_all_four_activities_across_smooth_risky_disrupted() {
        let mut risky = healthy_snapshot();
        risky.anycast_ms = Some(110.0);
        risky.anycast_jitter_ms = Some(18.0);
        risky.anycast_loss_pct = 2.5;
        risky.sys_dns_ms = Some(260.0);
        let r = grade_activities(&risky, FaultDomain::Healthy, &BlameThresholds::default());
        assert_eq!(r.video_calls, ReadinessGrade::Risky);
        assert_eq!(r.gaming, ReadinessGrade::Disrupted);
        assert_eq!(r.streaming, ReadinessGrade::Risky);
        assert_eq!(r.browsing, ReadinessGrade::Risky);

        let mut disrupted = healthy_snapshot();
        disrupted.anycast_ms = Some(520.0);
        disrupted.anycast_jitter_ms = Some(60.0);
        disrupted.anycast_loss_pct = 12.0;
        let d = grade_activities(
            &disrupted,
            FaultDomain::UpstreamBackbone,
            &BlameThresholds::default(),
        );
        assert_eq!(
            d,
            ActivityReadiness {
                video_calls: ReadinessGrade::Disrupted,
                gaming: ReadinessGrade::Disrupted,
                streaming: ReadinessGrade::Disrupted,
                browsing: ReadinessGrade::Disrupted,
            }
        );
    }

    #[test]
    fn handles_nan_inf_and_negative_measurements_safely() {
        let mut s = healthy_snapshot();
        s.gateway_ms = Some(f64::NAN);
        let v = evaluate(&s);
        assert_eq!(v.fault_domain, FaultDomain::Router);
        assert!(!v.router_healthy);

        let mut inf_loss = healthy_snapshot();
        inf_loss.anycast_results.clear();
        inf_loss.anycast_loss_pct = f64::INFINITY;
        assert_eq!(
            evaluate(&inf_loss).fault_domain,
            FaultDomain::UpstreamBackbone
        );

        let mut neg_rtt = healthy_snapshot();
        neg_rtt.gateway_ms = Some(-5.0);
        assert_eq!(evaluate(&neg_rtt).fault_domain, FaultDomain::Router);
    }

    #[test]
    fn enum_serde_matches_frozen_snake_case_contract() {
        assert_eq!(
            serde_json::to_string(&FaultDomain::LocalLink).unwrap(),
            "\"local_link\""
        );
        assert_eq!(
            serde_json::to_string(&FaultDomain::IspAccess).unwrap(),
            "\"isp_access\""
        );
        assert_eq!(
            serde_json::to_string(&FaultDomain::UpstreamBackbone).unwrap(),
            "\"upstream_backbone\""
        );
        assert_eq!(
            serde_json::to_string(&FaultDomain::DnsResolver).unwrap(),
            "\"dns_resolver\""
        );
        assert_eq!(
            serde_json::to_string(&FaultDomain::TotalOffline).unwrap(),
            "\"total_offline\""
        );
        assert_eq!(
            serde_json::to_string(&ReadinessGrade::Disrupted).unwrap(),
            "\"disrupted\""
        );
        assert_eq!(
            serde_json::to_string(&LinkType::Ethernet).unwrap(),
            "\"ethernet\""
        );
        assert_eq!(
            serde_json::to_string(&MomentTag::CallFroze).unwrap(),
            "\"call_froze\""
        );
        assert!("\"page_hung\"".parse::<MomentTag>().is_err());
        assert_eq!(
            serde_json::from_str::<MomentTag>("\"page_hung\"").unwrap(),
            MomentTag::PageHung
        );
        assert_eq!(
            "page_hung".parse::<MomentTag>().unwrap(),
            MomentTag::PageHung
        );
    }
}
