//! Monthly internet bill proration estimator based on ISP-attributable downtime.

use crate::contracts::ProrationSummary;
use crate::model::{FaultDomain, Incident};

/// Default billing cycle length used when calculating prorated outage credits.
pub const DEFAULT_BILLING_DAYS: u32 = 30;

const SECONDS_PER_DAY: f64 = 86_400.0;
const SECONDS_PER_HOUR: f64 = 3_600.0;

/// Returns `true` when an incident's downtime is attributable to the ISP rather than local gear.
pub const fn is_isp_attributable(incident: &Incident) -> bool {
    match incident.fault_domain {
        FaultDomain::IspAccess | FaultDomain::UpstreamBackbone | FaultDomain::DnsResolver => true,
        FaultDomain::TotalOffline => incident.router_healthy,
        FaultDomain::Healthy | FaultDomain::LocalLink | FaultDomain::Router => false,
    }
}

/// Computes an optional prorated credit summary from incidents overlapping `[window_start_ms, window_end_ms]`.
///
/// Returns `None` when `monthly_fee` is missing, non-finite, or non-positive, or when `billing_days` is `0`.
pub fn calculate_proration(
    incidents: &[Incident],
    window_start_ms: i64,
    window_end_ms: i64,
    monthly_fee: Option<f64>,
    currency: Option<&str>,
    billing_days: u32,
) -> Option<ProrationSummary> {
    let fee = monthly_fee.filter(|v| v.is_finite() && *v > 0.0)?;
    if billing_days == 0 {
        return None;
    }

    let safe_window_end = window_end_ms.max(window_start_ms);
    let mut total_downtime_s: i64 = 0;
    let mut isp_downtime_s: i64 = 0;

    for incident in incidents {
        if !incident.fault_domain.is_degraded() {
            continue;
        }
        let inc_end = incident.end_ts_ms.unwrap_or(safe_window_end);
        let clamped_start = incident.start_ts_ms.max(window_start_ms);
        let clamped_end = inc_end.min(safe_window_end);
        if clamped_end < clamped_start {
            continue;
        }

        let overlap_s = clamped_end.saturating_sub(clamped_start) / 1_000;
        let fully_inside_window =
            incident.start_ts_ms >= window_start_ms && inc_end <= safe_window_end;
        let dur_s = if fully_inside_window {
            overlap_s.max(incident.duration_s.max(0))
        } else {
            overlap_s
        };

        total_downtime_s = total_downtime_s.saturating_add(dur_s);
        if is_isp_attributable(incident) {
            isp_downtime_s = isp_downtime_s.saturating_add(dur_s);
        }
    }

    let cycle_seconds = f64::from(billing_days) * SECONDS_PER_DAY;
    let isp_downtime_hours = round_2(isp_downtime_s as f64 / SECONDS_PER_HOUR);
    let raw_credit = fee * (isp_downtime_s as f64 / cycle_seconds);
    let estimated_credit = round_2(raw_credit.min(fee));
    let currency = currency
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_uppercase)
        .unwrap_or_else(|| "USD".to_owned());

    Some(ProrationSummary {
        monthly_fee: round_2(fee),
        currency,
        billing_days,
        total_downtime_s,
        isp_downtime_s,
        isp_downtime_hours,
        estimated_credit,
    })
}

fn round_2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn incident(
        id: i64,
        start_ts_ms: i64,
        end_ts_ms: Option<i64>,
        duration_s: i64,
        domain: FaultDomain,
        router_healthy: bool,
    ) -> Incident {
        Incident {
            id,
            start_ts_ms,
            end_ts_ms,
            duration_s,
            fault_domain: domain,
            peak_loss_pct: 25.0,
            peak_rtt_ms: Some(180.0),
            router_healthy,
            summary: "test".to_owned(),
        }
    }

    #[test]
    fn matches_frozen_contract_proration_math() {
        let start = 1_766_000_000_000;
        let end = start + 86_400_000;
        let incidents = vec![incident(
            1,
            start + 1_000,
            Some(start + 7_201_000),
            7_200,
            FaultDomain::IspAccess,
            true,
        )];

        let summary = calculate_proration(
            &incidents,
            start,
            end,
            Some(79.99),
            Some("usd"),
            DEFAULT_BILLING_DAYS,
        )
        .unwrap();

        assert_eq!(summary.monthly_fee, 79.99);
        assert_eq!(summary.currency, "USD");
        assert_eq!(summary.billing_days, 30);
        assert_eq!(summary.total_downtime_s, 7_200);
        assert_eq!(summary.isp_downtime_s, 7_200);
        assert_eq!(summary.isp_downtime_hours, 2.0);
        assert_eq!(summary.estimated_credit, 0.22);
    }

    #[test]
    fn excludes_local_link_and_router_downtime_from_credit() {
        let start = 1_000_000;
        let end = start + 86_400_000;
        let incidents = vec![
            incident(
                1,
                start,
                Some(start + 3_600_000),
                3_600,
                FaultDomain::Router,
                false,
            ),
            incident(
                2,
                start + 4_000_000,
                Some(start + 7_600_000),
                3_600,
                FaultDomain::LocalLink,
                false,
            ),
            incident(
                3,
                start + 8_000_000,
                Some(start + 11_600_000),
                3_600,
                FaultDomain::TotalOffline,
                false,
            ),
            incident(
                4,
                start + 12_000_000,
                Some(start + 15_600_000),
                3_600,
                FaultDomain::TotalOffline,
                true,
            ),
        ];

        let summary =
            calculate_proration(&incidents, start, end, Some(60.0), None, DEFAULT_BILLING_DAYS)
                .unwrap();
        assert_eq!(summary.total_downtime_s, 14_400);
        assert_eq!(summary.isp_downtime_s, 3_600);
        assert_eq!(summary.isp_downtime_hours, 1.0);
        assert_eq!(summary.estimated_credit, 0.08);
    }

    #[test]
    fn caps_credit_at_monthly_fee_and_rejects_invalid_inputs() {
        let start = 0;
        let end = 40 * 86_400_000;
        let long_outage = vec![incident(
            1,
            start,
            Some(end),
            40 * 86_400,
            FaultDomain::UpstreamBackbone,
            true,
        )];

        let capped = calculate_proration(&long_outage, start, end, Some(50.0), Some("EUR"), 30)
            .unwrap();
        assert_eq!(capped.estimated_credit, 50.0);
        assert_eq!(capped.currency, "EUR");

        assert!(calculate_proration(&long_outage, start, end, None, None, 30).is_none());
        assert!(calculate_proration(&long_outage, start, end, Some(0.0), None, 30).is_none());
        assert!(calculate_proration(&long_outage, start, end, Some(-5.0), None, 30).is_none());
        assert!(calculate_proration(&long_outage, start, end, Some(f64::NAN), None, 30).is_none());
        assert!(calculate_proration(&long_outage, start, end, Some(50.0), None, 0).is_none());
    }
}
