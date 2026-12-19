//! Offline printable A4 HTML/PDF accountability dossier following `sardine-design`.

use std::fmt::Write as _;

use chrono::{TimeZone, Utc};

use crate::contracts::{PercentileSummary, ProrationSummary, TimeWindow};
use crate::model::{Incident, ProbeSample, UserMoment};
use crate::report::proration::is_isp_attributable;
use crate::VERSION;

const SVG_WIDTH: f64 = 682.0;
const SVG_HEIGHT: f64 = 160.0;
const PLOT_LEFT: f64 = 42.0;
const PLOT_RIGHT: f64 = 670.0;
const PLOT_TOP: f64 = 16.0;
const PLOT_BOTTOM: f64 = 132.0;

/// Inputs needed to render a self-contained A4 accountability dossier HTML document.
pub struct DossierHtmlInput<'a> {
    pub isp_name: Option<&'a str>,
    pub window: TimeWindow,
    pub generated_at_ms: i64,
    pub window_start_ms: i64,
    pub window_end_ms: i64,
    pub redacted: bool,
    pub samples: &'a [ProbeSample],
    pub incidents: &'a [Incident],
    pub moments: &'a [UserMoment],
    pub percentiles: &'a PercentileSummary,
    pub proration: Option<&'a ProrationSummary>,
    pub support_script: &'a str,
    pub ledger_fingerprint: &'a str,
    pub entries_checked: usize,
}

/// Renders a single-file, zero-CDN, pure-white A4 HTML dossier suitable for Print-to-PDF.
pub fn render_dossier_html(input: &DossierHtmlInput<'_>) -> String {
    let isp_label = input
        .isp_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Broadband Provider");
    let isp_esc = escape_html(isp_label);
    let date_esc = escape_html(&format_date_short(input.generated_at_ms));
    let range_esc = escape_html(&format!(
        "{} to {}",
        format_utc(input.window_start_ms),
        format_utc(input.window_end_ms)
    ));
    let window_esc = escape_html(input.window.as_str());
    let fingerprint_esc = escape_html(input.ledger_fingerprint);
    let short_fp = if input.ledger_fingerprint.len() > 16 {
        &input.ledger_fingerprint[..16]
    } else {
        input.ledger_fingerprint
    };
    let short_fp_esc = escape_html(short_fp);
    let privacy_label = if input.redacted {
        "Redacted (Privacy Mode)"
    } else {
        "Unredacted (Local Archive)"
    };

    let isp_incidents: Vec<&Incident> = input
        .incidents
        .iter()
        .filter(|i| is_isp_attributable(i))
        .collect();
    let isp_downtime_s: i64 = isp_incidents
        .iter()
        .map(|i| i.duration_s.max(0))
        .fold(0i64, i64::saturating_add);
    let router_healthy_ratio = if isp_incidents.is_empty() {
        "n/a".to_owned()
    } else {
        let healthy = isp_incidents.iter().filter(|i| i.router_healthy).count();
        format!("{healthy}/{}", isp_incidents.len())
    };
    let p95_label = input
        .percentiles
        .p95_ms
        .map(|ms| format!("{ms:.1} ms"))
        .unwrap_or_else(|| "n/a".to_owned());

    let chart_svg = render_timeline_svg(
        input.samples,
        input.incidents,
        input.window_start_ms,
        input.window_end_ms,
    );

    let mut incident_rows = String::new();
    if input.incidents.is_empty() {
        incident_rows.push_str(
            "<div class=\"kv-row\"><strong>No incidents recorded</strong><span>Zero degraded events overlapped this window.</span></div>",
        );
    } else {
        for inc in input.incidents.iter().take(6) {
            let summary_esc = escape_html(&inc.summary);
            let domain_esc = escape_html(inc.fault_domain.as_str());
            let ts_esc = escape_html(&format_utc(inc.start_ts_ms));
            let router_state = if inc.router_healthy {
                "router healthy"
            } else {
                "router impacted"
            };
            let _ = write!(
                &mut incident_rows,
                "<div class=\"kv-row\"><strong>#{} {} ({}s, {:.1}% loss)</strong><span>{} | {} | {}</span></div>",
                inc.id, domain_esc, inc.duration_s, inc.peak_loss_pct, ts_esc, router_state, summary_esc
            );
        }
    }

    let mut moment_rows = String::new();
    if input.moments.is_empty() {
        moment_rows.push_str(
            "<div class=\"kv-row\"><strong>No user lag moments marked</strong><span>Use Mark Lag during a freeze to pin a forensic snapshot.</span></div>",
        );
    } else {
        for moment in input.moments.iter().take(4) {
            let tag_esc = escape_html(moment.tag.as_str());
            let ts_esc = escape_html(&format_utc(moment.ts_ms));
            let note_esc = escape_html(
                moment
                    .note
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("No note provided."),
            );
            let linked = moment
                .linked_incident_id
                .map(|id| format!("Linked incident #{id}"))
                .unwrap_or_else(|| "Unlinked snapshot".to_owned());
            let _ = write!(
                &mut moment_rows,
                "<div class=\"kv-row\"><strong>{} ({})</strong><span>{} | {}</span></div>",
                tag_esc,
                escape_html(&linked),
                ts_esc,
                note_esc
            );
        }
    }

    let proration_block = match input.proration {
        Some(p) => {
            let cur = escape_html(&p.currency);
            format!(
                "<div class=\"dir-row\"><span class=\"dir-key\">Billing cycle</span><span class=\"dir-val\">{:.2} {cur} / {} days</span></div>\
                 <div class=\"dir-row\"><span class=\"dir-key\">ISP downtime</span><span class=\"dir-val\">{:.2} hours ({}s)</span></div>\
                 <div class=\"dir-row\"><span class=\"dir-key\">Estimated credit</span><span class=\"dir-val\">{:.2} {cur}</span></div>",
                p.monthly_fee, p.billing_days, p.isp_downtime_hours, p.isp_downtime_s, p.estimated_credit
            )
        }
        None => "<div class=\"dir-row\"><span class=\"dir-key\">Proration</span><span class=\"dir-val\">Not requested (supply monthly fee to estimate).</span></div>".to_owned(),
    };

    let script_esc = escape_html(input.support_script);
    let version_esc = escape_html(VERSION);

    format!(
        r#"<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <title>Lineproof Accountability Dossier ({window_esc})</title>
  <style>
    :root {{
      --backdrop: #ecebe6;
      --paper: #ffffff;
      --paper-subtle: #fafaf8;
      --ink: #111110;
      --ink-muted: #55544e;
      --hairline: #e4e1d8;
      --hairline-strong: #c9c5b8;
      --stage: #111110;
      --stage-ink: #ededea;
      --stage-muted: #a3a29c;
      --stage-hairline: #2c2c29;
      --accent: #c8f560;
      --accent-ink: #3a6300;
      --accent-soft: #eef7d4;
      --danger: #9e2a2b;
      --danger-band: #f7e6e6;
      --line-gw: #3a6300;
      --line-isp: #9e2a2b;
      --line-anycast: #111110;
      --font-sans: system-ui, -apple-system, 'Segoe UI', Roboto, 'Helvetica Neue', Arial, sans-serif;
      --font-mono: ui-monospace, 'SF Mono', 'Cascadia Mono', Consolas, monospace;
    }}

    @page {{ size: A4; margin: 0; }}

    * {{
      box-sizing: border-box;
      margin: 0;
      padding: 0;
    }}

    html, body {{
      background: var(--backdrop);
      color: var(--ink);
      font-family: var(--font-sans);
      overflow-x: clip;
      -webkit-font-smoothing: antialiased;
      -webkit-print-color-adjust: exact;
      print-color-adjust: exact;
    }}

    .page {{
      width: 794px;
      min-height: 1123px;
      margin: 24px auto;
      padding: 28px 50px 24px;
      background: var(--paper);
      display: flex;
      flex-direction: column;
      break-after: page;
    }}

    .page:last-child {{
      break-after: auto;
    }}

    @media print {{
      html, body {{
        background: var(--paper);
      }}

      .page {{
        width: 794px;
        height: auto;
        min-height: 1123px;
        margin: 0;
        overflow: visible;
      }}
    }}

    .doc-header {{
      display: flex;
      justify-content: space-between;
      align-items: center;
      padding-bottom: 10px;
      border-bottom: 1px solid var(--hairline);
    }}

    .doc-brand {{
      font-size: 16px;
      font-weight: 600;
      letter-spacing: -0.02em;
      color: var(--ink);
    }}

    .doc-meta {{
      display: grid;
      grid-template-columns: auto auto;
      column-gap: 16px;
      row-gap: 2px;
      font-size: 11px;
      line-height: 1.4;
      color: var(--ink-muted);
      text-align: right;
    }}

    .doc-meta dt {{
      text-align: left;
      font-weight: 400;
    }}

    .doc-meta dd {{
      font-family: var(--font-mono);
      font-variant-numeric: tabular-nums;
      color: var(--ink);
    }}

    .doc-title {{
      padding: 12px 0 10px;
    }}

    .doc-context {{
      font-size: 12px;
      font-weight: 500;
      color: var(--ink-muted);
    }}

    .doc-title h1 {{
      margin-top: 6px;
      font-size: 30px;
      font-weight: 600;
      line-height: 1.08;
      letter-spacing: -0.03em;
      text-wrap: balance;
    }}

    .doc-lede {{
      margin-top: 8px;
      font-size: 12.5px;
      line-height: 1.48;
      color: var(--ink-muted);
      max-width: 60ch;
    }}

    .stats-strip {{
      display: grid;
      grid-template-columns: repeat(4, 1fr);
      border-top: 1px solid var(--hairline);
      border-bottom: 1px solid var(--hairline);
    }}

    .stat {{
      padding: 10px 14px 10px 0;
    }}

    .stat + .stat {{
      padding-left: 14px;
      border-left: 1px solid var(--hairline);
    }}

    .stat-num {{
      font-family: var(--font-mono);
      font-variant-numeric: tabular-nums;
      font-size: 20px;
      line-height: 1.1;
      letter-spacing: -0.02em;
      color: var(--ink);
    }}

    .stat-label {{
      margin-top: 3px;
      font-size: 10.5px;
      line-height: 1.35;
      color: var(--ink-muted);
    }}

    .doc-section {{
      margin-top: 12px;
    }}

    h2 {{
      font-size: 13px;
      font-weight: 600;
      letter-spacing: -0.015em;
      display: flex;
      align-items: center;
      gap: 8px;
      padding-bottom: 6px;
      border-bottom: 1px solid var(--hairline);
    }}

    .badge-num {{
      width: 19px;
      height: 19px;
      border-radius: 5px;
      display: inline-grid;
      place-items: center;
      background: var(--accent-soft);
      color: var(--accent-ink);
      font-family: var(--font-mono);
      font-variant-numeric: tabular-nums;
      font-size: 10.5px;
      font-weight: 500;
      flex-shrink: 0;
    }}

    .section-aside {{
      margin-left: auto;
      font-size: 10.5px;
      font-weight: 400;
      color: var(--ink-muted);
      font-family: var(--font-mono);
      font-variant-numeric: tabular-nums;
    }}

    .chart-frame {{
      margin-top: 8px;
      border: 1px solid var(--hairline);
      border-radius: 8px;
      background: var(--paper-subtle);
      padding: 8px 0 4px;
    }}

    .chart-frame svg {{
      display: block;
      width: 100%;
      height: auto;
    }}

    .chart-legend {{
      display: flex;
      gap: 16px;
      padding: 4px 12px 2px;
      font-size: 10px;
      color: var(--ink-muted);
      font-family: var(--font-mono);
    }}

    .two-col {{
      display: grid;
      grid-template-columns: minmax(0, 1.15fr) minmax(0, 0.85fr);
      column-gap: 28px;
      margin-top: 12px;
    }}

    .kv-row {{
      padding: 6px 0;
      border-bottom: 1px solid var(--hairline);
    }}

    .kv-row:last-child {{
      border-bottom: 0;
    }}

    .kv-row strong {{
      display: block;
      font-size: 11px;
      font-weight: 600;
      color: var(--ink);
      font-variant-numeric: tabular-nums;
    }}

    .kv-row span {{
      display: block;
      margin-top: 1px;
      font-size: 10.5px;
      line-height: 1.38;
      color: var(--ink-muted);
    }}

    .dir-row {{
      display: grid;
      grid-template-columns: 108px 1fr;
      column-gap: 10px;
      align-items: baseline;
      padding: 6px 0;
      border-bottom: 1px solid var(--hairline);
    }}

    .dir-row:last-child {{
      border-bottom: 0;
    }}

    .dir-key {{
      font-family: var(--font-mono);
      font-size: 10.5px;
      color: var(--accent-ink);
    }}

    .dir-val {{
      font-size: 10.5px;
      line-height: 1.38;
      color: var(--ink-muted);
      font-variant-numeric: tabular-nums;
      word-break: break-all;
    }}

    .term {{
      margin-top: 8px;
      border-radius: 10px;
      background: var(--stage);
      color: var(--stage-ink);
      overflow: visible;
    }}

    .term-bar {{
      padding: 7px 12px;
      border-bottom: 1px solid var(--stage-hairline);
      font-size: 10.5px;
      color: var(--stage-muted);
      font-family: var(--font-mono);
    }}

    .term pre {{
      padding: 8px 12px;
      font-family: var(--font-mono);
      font-size: 8.5px;
      line-height: 1.3;
      color: var(--stage-ink);
      white-space: pre-wrap;
      word-break: break-word;
      overflow: visible;
    }}

    .doc-footer {{
      margin-top: auto;
      padding-top: 8px;
      break-inside: avoid;
      border-top: 1px solid var(--hairline);
      display: flex;
      justify-content: space-between;
      align-items: center;
      font-size: 10.5px;
      color: var(--ink-muted);
      font-family: var(--font-mono);
      font-variant-numeric: tabular-nums;
    }}

    @media screen and (max-width: 840px) {{
      .page {{
        width: 100%;
        max-width: 794px;
        min-height: auto;
        margin: 0 auto;
        padding: 20px 18px;
      }}

      .doc-header {{
        flex-direction: column;
        align-items: flex-start;
        gap: 10px;
      }}

      .stats-strip {{
        grid-template-columns: repeat(2, 1fr);
      }}

      .stat:nth-child(odd) {{
        padding-left: 0;
        border-left: 0;
      }}

      .stat:nth-child(n + 3) {{
        border-top: 1px solid var(--hairline);
      }}

      .two-col {{
        grid-template-columns: 1fr;
        row-gap: 16px;
      }}

      .dir-row {{
        grid-template-columns: 1fr;
        row-gap: 2px;
      }}

      .doc-footer {{
        flex-wrap: wrap;
        gap: 8px;
      }}
    }}
  </style>
</head>
<body>
  <article class="page">
    <header class="doc-header">
      <div class="doc-brand">Lineproof</div>
      <dl class="doc-meta">
        <dt>Document</dt><dd>Dossier {window_esc}</dd>
        <dt>Version</dt><dd>{version_esc}</dd>
        <dt>Date</dt><dd>{date_esc}</dd>
      </dl>
    </header>

    <section class="doc-title">
      <p class="doc-context">Consumer ISP Accountability Report | {privacy_label}</p>
      <h1>Line evidence for {isp_esc}</h1>
      <p class="doc-lede">Tamper-evident 5-layer latency, packet-loss, and fault-blame record covering {range_esc}. Zero external assets or remote telemetry.</p>
    </section>

    <section class="stats-strip" aria-label="Summary metrics">
      <div class="stat">
        <div class="stat-num">{:.2}%</div>
        <div class="stat-label">Window uptime ({} samples)</div>
      </div>
      <div class="stat">
        <div class="stat-num">{p95_label}</div>
        <div class="stat-label">Anycast p95 latency</div>
      </div>
      <div class="stat">
        <div class="stat-num">{}s</div>
        <div class="stat-label">ISP-attributable downtime</div>
      </div>
      <div class="stat">
        <div class="stat-num">{router_healthy_ratio}</div>
        <div class="stat-label">Router healthy in ISP faults</div>
      </div>
    </section>

    <section class="doc-section">
      <h2><span class="badge-num">1</span>Latency &amp; outage timeline<span class="section-aside">avg loss {:.2}%</span></h2>
      <div class="chart-frame">
        {chart_svg}
        <div class="chart-legend">
          <span>Solid: Anycast RTT</span>
          <span>Accent: Local Router</span>
          <span>Danger: ISP Hop &amp; Outage Bands</span>
        </div>
      </div>
    </section>

    <div class="two-col">
      <section>
        <h2><span class="badge-num">2</span>Recorded incidents<span class="section-aside">{} total</span></h2>
        {incident_rows}
      </section>

      <section>
        <h2><span class="badge-num">3</span>Impact moments &amp; proration</h2>
        {moment_rows}
        {proration_block}
      </section>
    </div>

    <section class="doc-section">
      <h2><span class="badge-num">4</span>Escalation script &amp; ledger integrity<span class="section-aside">{} ledger entries</span></h2>
      <div class="term">
        <div class="term-bar">lineproofd verify evidence.lineproof.json | sha256 {fingerprint_esc}</div>
        <pre>{script_esc}</pre>
      </div>
    </section>

    <footer class="doc-footer">
      <span>Prepared by Lineproof v{version_esc}</span>
      <span>sha256:{short_fp_esc}</span>
      <span>1 / 1</span>
    </footer>
  </article>
</body>
</html>
"#,
        input.percentiles.uptime_pct,
        input.percentiles.sample_count,
        isp_downtime_s,
        input.percentiles.avg_loss_pct,
        input.incidents.len(),
        input.entries_checked,
    )
}

fn render_timeline_svg(
    samples: &[ProbeSample],
    incidents: &[Incident],
    window_start_ms: i64,
    window_end_ms: i64,
) -> String {
    let span_ms = (window_end_ms.saturating_sub(window_start_ms)).max(1) as f64;
    let plot_w = PLOT_RIGHT - PLOT_LEFT;
    let plot_h = PLOT_BOTTOM - PLOT_TOP;

    let max_rtt = samples
        .iter()
        .flat_map(|s| [s.gateway_ms, s.isp_hop_ms, s.anycast_ms])
        .flatten()
        .filter(|v| v.is_finite() && *v >= 0.0)
        .fold(50.0f64, f64::max);
    let y_max = (max_rtt * 1.15).max(10.0);

    let x_for = |ts_ms: i64| -> f64 {
        let clamped = (ts_ms.saturating_sub(window_start_ms) as f64).clamp(0.0, span_ms);
        PLOT_LEFT + (clamped / span_ms) * plot_w
    };
    let y_for = |ms: f64| -> f64 {
        let clamped = ms.clamp(0.0, y_max);
        PLOT_BOTTOM - (clamped / y_max) * plot_h
    };

    let mut svg = String::with_capacity(1024);
    let _ = write!(
        &mut svg,
        "<svg viewBox=\"0 0 {SVG_WIDTH:.0} {SVG_HEIGHT:.0}\" role=\"img\" aria-label=\"Latency and outage timeline\">"
    );

    for inc in incidents {
        let start_x = x_for(inc.start_ts_ms);
        let end_x = x_for(inc.end_ts_ms.unwrap_or(window_end_ms));
        let width = (end_x - start_x).max(3.0).min(PLOT_RIGHT - start_x);
        let _ = write!(
            &mut svg,
            "<rect x=\"{start_x:.1}\" y=\"{PLOT_TOP:.1}\" width=\"{width:.1}\" height=\"{plot_h:.1}\" fill=\"var(--danger-band)\" />"
        );
    }

    for frac in [0.0, 0.5, 1.0] {
        let y = PLOT_BOTTOM - frac * plot_h;
        let label_ms = frac * y_max;
        let _ = write!(
            &mut svg,
            "<line x1=\"{PLOT_LEFT:.1}\" y1=\"{y:.1}\" x2=\"{PLOT_RIGHT:.1}\" y2=\"{y:.1}\" stroke=\"var(--hairline)\" stroke-width=\"1\" />"
        );
        let _ = write!(
            &mut svg,
            "<text x=\"36\" y=\"{:.1}\" text-anchor=\"end\" font-size=\"9\" fill=\"var(--ink-muted)\" font-family=\"ui-monospace, monospace\">{label_ms:.0}</text>",
            y + 3.0
        );
    }

    if samples.is_empty() {
        let _ = write!(
            &mut svg,
            "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"11\" fill=\"var(--ink-muted)\" font-family=\"system-ui, sans-serif\">No probe samples recorded in this window</text>",
            (PLOT_LEFT + PLOT_RIGHT) / 2.0,
            (PLOT_TOP + PLOT_BOTTOM) / 2.0
        );
    } else {
        append_series(&mut svg, samples, x_for, y_for, "var(--line-gw)", "1.4", |s| {
            s.gateway_ms
        });
        append_series(&mut svg, samples, x_for, y_for, "var(--line-isp)", "1.4", |s| {
            s.isp_hop_ms
        });
        append_series(
            &mut svg,
            samples,
            x_for,
            y_for,
            "var(--line-anycast)",
            "1.8",
            |s| s.anycast_ms,
        );
    }

    let start_label = escape_html(&format_hhmm(window_start_ms));
    let end_label = escape_html(&format_hhmm(window_end_ms));
    let _ = write!(
        &mut svg,
        "<text x=\"{PLOT_LEFT:.1}\" y=\"150\" text-anchor=\"start\" font-size=\"9\" fill=\"var(--ink-muted)\" font-family=\"ui-monospace, monospace\">{start_label} UTC</text>"
    );
    let _ = write!(
        &mut svg,
        "<text x=\"{PLOT_RIGHT:.1}\" y=\"150\" text-anchor=\"end\" font-size=\"9\" fill=\"var(--ink-muted)\" font-family=\"ui-monospace, monospace\">{end_label} UTC</text>"
    );
    svg.push_str("</svg>");
    svg
}

const MAX_SVG_POINTS: usize = 680;

fn append_series<F, X, Y>(
    svg: &mut String,
    samples: &[ProbeSample],
    x_for: X,
    y_for: Y,
    stroke: &str,
    width: &str,
    extractor: F,
) where
    F: Fn(&ProbeSample) -> Option<f64>,
    X: Fn(i64) -> f64,
    Y: Fn(f64) -> f64,
{
    let raw_pts: Vec<(f64, f64)> = samples
        .iter()
        .filter_map(|s| {
            let v = extractor(s).filter(|ms| ms.is_finite() && *ms >= 0.0)?;
            Some((x_for(s.ts_ms), y_for(v)))
        })
        .collect();

    let pts: Vec<(f64, f64)> = if raw_pts.len() > MAX_SVG_POINTS {
        let len = raw_pts.len();
        (0..MAX_SVG_POINTS)
            .map(|bucket_idx| {
                let start = bucket_idx * len / MAX_SVG_POINTS;
                let end = ((bucket_idx + 1) * len / MAX_SVG_POINTS)
                    .max(start + 1)
                    .min(len);
                // Minimum SVG y corresponds to the highest latency spike inside the bucket.
                raw_pts[start..end]
                    .iter()
                    .copied()
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .expect("bucket slice is non-empty")
            })
            .collect()
    } else {
        raw_pts
    };

    if pts.len() == 1 {
        let (x, y) = pts[0];
        let _ = write!(
            svg,
            "<circle cx=\"{x:.1}\" cy=\"{y:.1}\" r=\"2.8\" fill=\"{stroke}\" />"
        );
    } else if pts.len() >= 2 {
        let mut points_attr = String::with_capacity(pts.len() * 12);
        for (idx, (x, y)) in pts.iter().enumerate() {
            if idx > 0 {
                points_attr.push(' ');
            }
            let _ = write!(&mut points_attr, "{x:.1},{y:.1}");
        }
        let _ = write!(
            svg,
            "<polyline points=\"{points_attr}\" fill=\"none\" stroke=\"{stroke}\" stroke-width=\"{width}\" stroke-linejoin=\"round\" stroke-linecap=\"round\" />"
        );
    }
}

/// Escapes untrusted text for safe insertion into HTML/SVG element bodies and quoted attributes.
pub fn escape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn format_utc(ts_ms: i64) -> String {
    Utc.timestamp_millis_opt(ts_ms)
        .single()
        .map(|dt| dt.format("%Y-%m-%d %H:%M UTC").to_string())
        .unwrap_or_else(|| format!("{ts_ms}ms"))
}

fn format_date_short(ts_ms: i64) -> String {
    Utc.timestamp_millis_opt(ts_ms)
        .single()
        .map(|dt| dt.format("%d %b %Y").to_string())
        .unwrap_or_else(|| "unknown".to_owned())
}

fn format_hhmm(ts_ms: i64) -> String {
    Utc.timestamp_millis_opt(ts_ms)
        .single()
        .map(|dt| dt.format("%H:%M").to_string())
        .unwrap_or_else(|| "--:--".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{FaultDomain, LinkType, MomentTag};

    #[test]
    fn dossier_html_follows_sardine_design_a4_and_escapes_xss() {
        let samples = vec![
            ProbeSample {
                id: 1,
                ts_ms: 1_766_061_600_000,
                fault_domain: FaultDomain::Healthy,
                link_type: LinkType::Wifi,
                gateway_ip: Some("[REDACTED-IP]".to_owned()),
                gateway_ms: Some(1.4),
                gateway_lost: false,
                isp_hop_ip: Some("[REDACTED-IP]".to_owned()),
                isp_hop_ms: Some(9.2),
                isp_hop_lost: false,
                anycast_ms: Some(21.4),
                anycast_jitter_ms: Some(2.1),
                anycast_loss_pct: 0.0,
                sys_dns_ms: Some(24.0),
                direct_dns_ms: Some(18.0),
                verdict_text: "Healthy".to_owned(),
            },
        ];
        let incidents = vec![Incident {
            id: 1,
            start_ts_ms: 1_766_100_000_000,
            end_ts_ms: Some(1_766_100_120_000),
            duration_s: 120,
            fault_domain: FaultDomain::IspAccess,
            peak_loss_pct: 33.3,
            peak_rtt_ms: Some(190.0),
            router_healthy: true,
            summary: "\"><svg onload=alert(1)>".to_owned(),
        }];
        let moments = vec![UserMoment {
            id: 1,
            ts_ms: 1_766_100_030_000,
            tag: MomentTag::CallFroze,
            note: Some("' onclick='evil()".to_owned()),
            linked_incident_id: Some(1),
            verdict_snapshot_json: "{}".to_owned(),
        }];
        let percentiles = PercentileSummary {
            sample_count: 1,
            p50_ms: Some(21.4),
            p95_ms: Some(21.4),
            p99_ms: Some(21.4),
            avg_loss_pct: 0.0,
            uptime_pct: 100.0,
        };
        let fp = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

        let html = render_dossier_html(&DossierHtmlInput {
            isp_name: Some("<script>alert(1)</script>"),
            window: TimeWindow::OneDay,
            generated_at_ms: 1_766_148_000_000,
            window_start_ms: 1_766_061_600_000,
            window_end_ms: 1_766_148_000_000,
            redacted: true,
            samples: &samples,
            incidents: &incidents,
            moments: &moments,
            percentiles: &percentiles,
            proration: None,
            support_script: "Lineproof <script>x</script>",
            ledger_fingerprint: fp,
            entries_checked: 3,
        });

        assert!(html.contains("@page { size: A4; margin: 0; }"));
        assert!(html.contains(".page"));
        assert!(html.contains("badge-num"));
        assert!(html.contains("<svg viewBox="));
        assert!(html.contains(fp));
        assert!(!html.contains('\u{2014}'));
        assert!(!html.contains("http://"));
        assert!(!html.contains("https://"));
        assert!(!html.contains("linear-gradient"));
        assert!(!html.contains("radial-gradient"));
        assert!(!html.contains("conic-gradient"));
        assert!(!html.contains("text-transform: uppercase"));
        assert!(!html.contains(" style=\""));
        assert!(!html.contains("<script>"));
        assert!(!html.contains("<svg onload"));
        assert!(!html.contains("onclick='evil"));
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(html.contains("&quot;&gt;&lt;svg onload=alert(1)&gt;"));
        assert!(html.contains("&#39; onclick=&#39;evil()"));
        assert!(!html.contains("NaN"));
    }

    #[test]
    fn dossier_html_handles_zero_samples_without_nan() {
        let html = render_dossier_html(&DossierHtmlInput {
            isp_name: None,
            window: TimeWindow::OneHour,
            generated_at_ms: 1_000,
            window_start_ms: 0,
            window_end_ms: 0,
            redacted: false,
            samples: &[],
            incidents: &[],
            moments: &[],
            percentiles: &PercentileSummary {
                sample_count: 0,
                p50_ms: None,
                p95_ms: None,
                p99_ms: None,
                avg_loss_pct: 0.0,
                uptime_pct: 100.0,
            },
            proration: None,
            support_script: "No data yet.",
            ledger_fingerprint: "0000",
            entries_checked: 0,
        });
        assert!(html.contains("No probe samples recorded in this window"));
        assert!(!html.contains("NaN"));
        assert!(!html.contains("inf"));
    }

    #[test]
    fn dossier_html_does_not_clip_escalation_script_in_print() {
        let html = render_dossier_html(&DossierHtmlInput {
            isp_name: Some("Test ISP"),
            window: TimeWindow::OneHour,
            generated_at_ms: 1_000,
            window_start_ms: 0,
            window_end_ms: 3_600_000,
            redacted: true,
            samples: &[],
            incidents: &[],
            moments: &[],
            percentiles: &PercentileSummary {
                sample_count: 0,
                p50_ms: None,
                p95_ms: None,
                p99_ms: None,
                avg_loss_pct: 0.0,
                uptime_pct: 100.0,
            },
            proration: None,
            support_script: "Line 1\nIntegrity Proof: SHA-256 ledger head abcdef",
            ledger_fingerprint: "abcdef",
            entries_checked: 1,
        });
        assert!(!html.contains("max-height: 220px"));
        assert!(!html.contains("\n        height: 1123px;"));
        assert!(html.contains("\n        height: auto;"));
        assert!(html.contains("Integrity Proof: SHA-256 ledger head abcdef"));
    }

    #[test]
    fn dossier_html_downsamples_large_series_and_preserves_peak_spike() {
        let mut samples: Vec<ProbeSample> = (0..2_000i64)
            .map(|i| ProbeSample {
                id: i + 1,
                ts_ms: i * 1_000,
                fault_domain: FaultDomain::Healthy,
                link_type: LinkType::Ethernet,
                gateway_ip: Some("[REDACTED-IP]".to_owned()),
                gateway_ms: Some(1.5),
                gateway_lost: false,
                isp_hop_ip: Some("[REDACTED-IP]".to_owned()),
                isp_hop_ms: Some(8.0),
                isp_hop_lost: false,
                anycast_ms: Some(20.0),
                anycast_jitter_ms: Some(1.0),
                anycast_loss_pct: 0.0,
                sys_dns_ms: Some(15.0),
                direct_dns_ms: Some(12.0),
                verdict_text: "Healthy".to_owned(),
            })
            .collect();
        samples[999].anycast_ms = Some(250.0);

        let html = render_dossier_html(&DossierHtmlInput {
            isp_name: Some("Test ISP"),
            window: TimeWindow::OneHour,
            generated_at_ms: 2_000_000,
            window_start_ms: 0,
            window_end_ms: 2_000_000,
            redacted: true,
            samples: &samples,
            incidents: &[],
            moments: &[],
            percentiles: &PercentileSummary {
                sample_count: 2_000,
                p50_ms: Some(20.0),
                p95_ms: Some(20.0),
                p99_ms: Some(20.0),
                avg_loss_pct: 0.0,
                uptime_pct: 99.95,
            },
            proration: None,
            support_script: "Summary",
            ledger_fingerprint: "abcdef",
            entries_checked: 0,
        });

        let mut poly_count = 0usize;
        let mut saw_peak_y = false;
        for chunk in html.split("<polyline points=\"").skip(1) {
            poly_count += 1;
            let pts_str = chunk.split('"').next().unwrap_or("");
            let pts: Vec<&str> = pts_str.split_whitespace().collect();
            assert!(
                pts.len() <= 680,
                "expected <= 680 polyline points, got {}",
                pts.len()
            );
            for pt in pts {
                if let Some((_, y_str)) = pt.split_once(',') {
                    if let Ok(y) = y_str.parse::<f64>() {
                        if y <= 35.0 {
                            saw_peak_y = true;
                        }
                    }
                }
            }
        }
        assert_eq!(poly_count, 3);
        assert!(saw_peak_y, "expected peak spike near top of SVG plot");
    }
}
