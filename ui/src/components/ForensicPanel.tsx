import { useEffect, useId, useState } from "react";
import type { FormEvent } from "react";
import type {
  FaultDomain,
  Incident,
  SnapshotResponse,
  TimelineResponse,
  VerifyResponse,
} from "../types/api";
import {
  formatDateTime,
  formatDuration,
  formatFaultDomain,
  formatMs,
  formatPct,
  formatSignedMs,
  truncateHash,
} from "../lib/format";
import type { ConnectionMode, NodeConfig } from "../lib/client";
import { validateBaseUrl } from "../lib/client";
import {
  CheckCircleIcon,
  RefreshIcon,
  ShieldIcon,
  XCircleIcon,
} from "./Icons";

const INCIDENT_PAGE_SIZE = 50;

export interface ForensicPanelProps {
  snapshot: SnapshotResponse | null;
  timeline: TimelineResponse | null;
  incidents: Incident[];
  verify: VerifyResponse | null;
  verifying: boolean;
  onVerify: () => void;
  nodeConfig: NodeConfig;
  onSaveNodeConfig: (config: NodeConfig) => void;
  sectionMode?: "all" | "nodes";
}

function faultDomainTextClass(domain: FaultDomain): string {
  if (domain === "healthy") {
    return "lp-status-ok font-semibold";
  }
  if (domain === "dns_resolver" || domain === "upstream_backbone") {
    return "lp-status-warn font-semibold";
  }
  return "lp-status-danger font-semibold";
}

function modeDescription(mode: ConnectionMode): string {
  switch (mode) {
    case "local":
      return "Reads live probes directly from the Lineproof daemon running on this computer (127.0.0.1:7420).";
    case "remote":
      return "Connects to a 24/7 Lineproof daemon on your home network using its LAN URL and Bearer token.";
    case "fixture":
      return "Loads deterministic offline sample data so you can explore faults, charts, and ISP exports without a daemon.";
  }
}

/** Airy editorial Logs & Proof diagnostics and Devices monitor configuration workspace. */
export function ForensicPanel({
  snapshot,
  timeline,
  incidents,
  verify,
  verifying,
  onVerify,
  nodeConfig,
  onSaveNodeConfig,
  sectionMode = "all",
}: ForensicPanelProps) {
  const [visibleIncidents, setVisibleIncidents] = useState(INCIDENT_PAGE_SIZE);
  const [draftMode, setDraftMode] = useState<ConnectionMode>(nodeConfig.mode);
  const [draftLabel, setDraftLabel] = useState(nodeConfig.label);
  const [draftUrl, setDraftUrl] = useState(nodeConfig.baseUrl);
  const [draftToken, setDraftToken] = useState(nodeConfig.bearerToken);
  const [nodeError, setNodeError] = useState<string | null>(null);

  const labelId = useId();
  const urlId = useId();
  const tokenId = useId();

  useEffect(() => {
    setDraftMode(nodeConfig.mode);
    setDraftLabel(nodeConfig.label);
    setDraftUrl(nodeConfig.baseUrl);
    setDraftToken(nodeConfig.bearerToken);
    setNodeError(null);
  }, [nodeConfig]);

  const percentiles = timeline?.percentiles;
  const displayedIncidents = incidents.slice(0, visibleIncidents);
  const remainingIncidents = Math.max(0, incidents.length - displayedIncidents.length);

  function handleNodeSubmit(event: FormEvent) {
    event.preventDefault();
    if (draftMode === "remote") {
      const check = validateBaseUrl(draftUrl);
      if (!check.ok) {
        setNodeError(check.error);
        return;
      }
      if (check.normalized === "") {
        setNodeError("Enter the remote daemon URL (for example http://192.168.1.40:7420).");
        return;
      }
      setNodeError(null);
      onSaveNodeConfig({
        mode: "remote",
        baseUrl: check.normalized,
        bearerToken: draftToken.trim(),
        label: draftLabel.trim() || "Remote Node",
      });
      return;
    }

    setNodeError(null);
    if (draftMode === "fixture") {
      onSaveNodeConfig({
        mode: "fixture",
        baseUrl: "",
        bearerToken: "",
        label: draftLabel.trim() || "Sample Data",
      });
      return;
    }

    onSaveNodeConfig({
      mode: "local",
      baseUrl: "",
      bearerToken: "",
      label: draftLabel.trim() || "This Device",
    });
  }

  const showDiagnostics = sectionMode === "all";

  if (!showDiagnostics) {
    const specRows = [
      { label: "Source", value: nodeConfig.label, mono: false },
      { label: "Mode", value: snapshot?.node.mode ?? nodeConfig.mode, mono: true },
      { label: "Interface", value: snapshot?.node.interface_name ?? "auto", mono: true },
      { label: "Link type", value: snapshot?.node.link_type ?? "unknown", mono: true },
      {
        label: "DNS resolvers",
        value:
          snapshot && snapshot.node.dns_servers.length > 0
            ? snapshot.node.dns_servers.join(", ")
            : "not reported",
        mono: true,
      },
      {
        label: "Version",
        value: snapshot?.node.version ? `v${snapshot.node.version}` : "N/A",
        mono: true,
      },
    ];

    return (
      <section className="lp-overview-flow" aria-label="Node connection settings">
        <header className="lp-page-header">
          <div className="lp-page-eyebrow">
            <span>MONITOR SOURCE</span>
            <span className="lp-summary-sep" aria-hidden="true">|</span>
            <span className="text-ink-2 normal-case tracking-normal font-sans font-semibold">
              Active: {nodeConfig.label}
            </span>
          </div>
          <h1 className="lp-page-title">Devices</h1>
          <p className="lp-page-lede">
            Monitor this computer directly, connect to a 24/7 Lineproof daemon on your LAN, or inspect offline sample data.
          </p>
        </header>

        <div className="lp-devices-grid">
          <form
            className="lp-devices-form-band"
            onSubmit={handleNodeSubmit}
            aria-label="Node switcher"
          >
            <div className="flex flex-col gap-1.5">
              <h2 className="text-[16px] font-bold tracking-tight text-ink m-0">
                Choose what to monitor
              </h2>
              <p className="text-xs text-ink-2 m-0 leading-relaxed">
                {modeDescription(draftMode)}
              </p>
            </div>

            <div className="lp-segmented w-fit" role="group" aria-label="Node source">
              <button
                type="button"
                className="lp-seg-btn pressable"
                aria-pressed={draftMode === "local"}
                onClick={() => {
                  setDraftMode("local");
                  setNodeError(null);
                }}
              >
                This Device
              </button>
              <button
                type="button"
                className="lp-seg-btn pressable"
                aria-pressed={draftMode === "remote"}
                onClick={() => {
                  setDraftMode("remote");
                  setNodeError(null);
                }}
              >
                Remote Node
              </button>
              <button
                type="button"
                className="lp-seg-btn pressable"
                aria-pressed={draftMode === "fixture"}
                onClick={() => {
                  setDraftMode("fixture");
                  setNodeError(null);
                }}
              >
                Sample Data
              </button>
            </div>

            <div className="flex flex-col gap-4 max-w-md">
              <div className="flex flex-col gap-1.5">
                <label htmlFor={labelId} className="text-xs font-semibold text-ink-2">
                  Node label
                </label>
                <input
                  id={labelId}
                  type="text"
                  className="lp-input"
                  value={draftLabel}
                  onChange={(event) => setDraftLabel(event.target.value)}
                  placeholder="ThinkPad Server"
                />
              </div>

              {draftMode === "remote" && (
                <>
                  <div className="flex flex-col gap-1.5">
                    <label htmlFor={urlId} className="text-xs font-semibold text-ink-2">
                      Node URL
                    </label>
                    <input
                      id={urlId}
                      type="url"
                      className="lp-input font-mono"
                      value={draftUrl}
                      onChange={(event) => setDraftUrl(event.target.value)}
                      placeholder="http://192.168.1.40:7420"
                    />
                  </div>
                  <div className="flex flex-col gap-1.5">
                    <label htmlFor={tokenId} className="text-xs font-semibold text-ink-2">
                      Bearer token
                    </label>
                    <input
                      id={tokenId}
                      type="password"
                      className="lp-input font-mono"
                      value={draftToken}
                      onChange={(event) => setDraftToken(event.target.value)}
                      placeholder="64-character pairing token"
                      autoComplete="off"
                    />
                  </div>
                </>
              )}
            </div>

            {nodeError && (
              <p role="alert" className="text-sm text-danger m-0">
                {nodeError}
              </p>
            )}

            <div className="flex flex-wrap items-center justify-start gap-2 pt-1">
              <button type="submit" className="lp-btn lp-btn-primary pressable">
                Save and connect
              </button>
            </div>
          </form>

          <aside className="lp-devices-spec" aria-label="Active monitor details">
            <h3 className="text-[16px] font-bold tracking-tight text-ink m-0">
              Active monitor details
            </h3>
            {!snapshot && (
              <p className="text-xs text-ink-3 m-0">
                Not connected to a live snapshot right now.
              </p>
            )}
            <dl className="lp-kv-list">
              {specRows.map((row) => (
                <div key={row.label} className="lp-kv-row">
                  <dt className="lp-kv-key">{row.label}</dt>
                  <dd
                    className={row.mono ? "lp-kv-value font-mono" : "lp-kv-value"}
                    data-selectable="true"
                  >
                    {row.value}
                  </dd>
                </div>
              ))}
            </dl>
          </aside>
        </div>
      </section>
    );
  }

  const p50 = percentiles?.p50_ms ?? null;
  const p95 = percentiles?.p95_ms ?? null;
  const p99 = percentiles?.p99_ms ?? null;
  const maxPctScale = Math.max(40, p50 ?? 0, p95 ?? 0, p99 ?? 0);
  const barWidth = (value: number | null) =>
    value === null || !Number.isFinite(value)
      ? 0
      : Math.max(6, Math.min(100, Math.round((value / maxPctScale) * 100)));

  const dnsDelta = snapshot?.dns.delta_ms ?? null;
  const dnsDeltaClass =
    dnsDelta !== null && dnsDelta > 10 ? "lp-status-warn" : "lp-status-ok";

  const quorumResults = snapshot?.anycast_results ?? [];
  const maxQuorumMs = Math.max(
    40,
    ...quorumResults.map((res) => (res.rtt_ms !== null && Number.isFinite(res.rtt_ms) ? res.rtt_ms : 0)),
  );

  const chainEyebrow = verify ? (
    <span className="tabular-nums normal-case tracking-normal">
      {verify.entries_checked} ledger entries
    </span>
  ) : (
    <span className="normal-case tracking-normal">Ledger pending</span>
  );

  return (
    <section className="lp-overview-flow" aria-label="Forensic diagnostics">
      <header className="lp-page-header">
        <div className="lp-page-eyebrow">
          <span>FORENSIC TELEMETRY</span>
          <span className="lp-summary-sep" aria-hidden="true">|</span>
          <span className="tabular-nums normal-case tracking-normal">
            {percentiles ? `${percentiles.sample_count} samples` : "N/A"}
          </span>
          <span className="lp-summary-sep" aria-hidden="true">|</span>
          <span className="normal-case tracking-normal">{chainEyebrow}</span>
        </div>
        <h1 className="lp-page-title">Logs & Proof</h1>
        <p className="lp-page-lede">
          Latency distribution, global reference quorum, DNS lookup delta, and tamper-evident outage ledger.
        </p>
      </header>

      <div className="lp-forensic-bento">
        <div className="lp-forensic-hero">
          <div className="flex items-center justify-between gap-2">
            <h2 className="text-xs font-mono font-semibold uppercase tracking-wider text-ink-3 m-0">
              Response time breakdown
            </h2>
            <span className="text-xs font-mono text-ink-3 tabular-nums">
              {percentiles ? `${percentiles.sample_count} samples` : "N/A"}
            </span>
          </div>

          <div className="flex flex-col gap-5">
            <div className="flex flex-col gap-2">
              <span className="text-xs text-ink-2">Typical (p50)</span>
              <data
                className="text-[40px] font-bold leading-none tracking-tight text-ink font-mono tabular-nums"
                data-selectable="true"
              >
                {formatMs(p50)}
              </data>
              <div className="lp-thin-bar" aria-hidden="true">
                <div
                  className="lp-thin-bar-fill lp-thin-bar-ok"
                  style={{ width: `${barWidth(p50)}%` }}
                />
              </div>
            </div>

            <div className="flex flex-col gap-3">
              <div className="flex flex-col gap-1.5">
                <div className="flex items-baseline justify-between gap-2">
                  <span className="text-xs text-ink-2">Slow spikes (p95)</span>
                  <data
                    className="text-[18px] font-bold leading-none text-ink font-mono tabular-nums"
                    data-selectable="true"
                  >
                    {formatMs(p95)}
                  </data>
                </div>
                <div className="lp-thin-bar" aria-hidden="true">
                  <div
                    className="lp-thin-bar-fill lp-thin-bar-warn"
                    style={{ width: `${barWidth(p95)}%` }}
                  />
                </div>
              </div>

              <div className="flex flex-col gap-1.5">
                <div className="flex items-baseline justify-between gap-2">
                  <span className="text-xs text-ink-2">Worst 1% (p99)</span>
                  <data
                    className="text-[18px] font-bold leading-none text-ink font-mono tabular-nums"
                    data-selectable="true"
                  >
                    {formatMs(p99)}
                  </data>
                </div>
                <div className="lp-thin-bar" aria-hidden="true">
                  <div
                    className="lp-thin-bar-fill lp-thin-bar-danger"
                    style={{ width: `${barWidth(p99)}%` }}
                  />
                </div>
              </div>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-x-3 gap-y-1 pt-3 border-t border-border text-xs font-mono text-ink-2 tabular-nums">
            <span>Average loss: {formatPct(percentiles?.avg_loss_pct)}</span>
            <span className="text-border-strong" aria-hidden="true">|</span>
            <span>Uptime: {formatPct(percentiles?.uptime_pct)}</span>
          </div>
        </div>

        <div className="lp-forensic-dns">
          <div className="flex items-center justify-between gap-2">
            <h2 className="text-xs font-mono font-semibold uppercase tracking-wider text-ink-3 m-0">
              Website lookup speed (DNS)
            </h2>
            <span className="text-xs text-ink-3">Difference</span>
          </div>

          <data
            className={`text-[28px] font-bold leading-none tracking-tight font-mono tabular-nums ${dnsDeltaClass}`}
            data-selectable="true"
          >
            {formatSignedMs(dnsDelta)}
          </data>

          <div className="grid grid-cols-2 gap-4 pt-2 border-t border-border">
            <div className="flex flex-col gap-0.5">
              <span className="text-xs text-ink-3">Your System DNS</span>
              <data
                className="text-[18px] font-bold text-ink font-mono tabular-nums"
                data-selectable="true"
              >
                {snapshot?.dns.sys_dns_failed ? "Failed" : formatMs(snapshot?.dns.sys_dns_ms)}
              </data>
            </div>
            <div className="flex flex-col gap-0.5">
              <span className="text-xs text-ink-3">Direct Benchmark</span>
              <data
                className="text-[18px] font-bold text-ink font-mono tabular-nums"
                data-selectable="true"
              >
                {snapshot?.dns.direct_dns_failed
                  ? "Failed"
                  : formatMs(snapshot?.dns.direct_dns_ms)}
              </data>
            </div>
          </div>

          <p className="text-xs text-ink-3 m-0" data-selectable="true">
            Active resolvers:{" "}
            <span className="font-mono text-ink-2">
              {snapshot && snapshot.node.dns_servers.length > 0
                ? snapshot.node.dns_servers.join(", ")
                : "not reported"}
            </span>
          </p>
        </div>

        <div className="lp-forensic-quorum">
          <h2 className="text-xs font-mono font-semibold uppercase tracking-wider text-ink-3 m-0">
            Global reference servers
          </h2>
          {quorumResults.length === 0 ? (
            <p className="text-xs text-ink-3 m-0">No reference server samples reported.</p>
          ) : (
            <div className="lp-quorum-strip">
              {quorumResults.map((res) => {
                const ok = res.reachable && res.rtt_ms !== null;
                const fillPct = ok
                  ? Math.max(12, Math.min(100, Math.round(((res.rtt_ms ?? 0) / maxQuorumMs) * 100)))
                  : 100;
                return (
                  <div key={res.target} className="lp-quorum-cell">
                    <span className="text-xs font-mono text-ink-2" data-selectable="true">
                      {res.target}
                    </span>
                    <span
                      className={`text-[15px] font-mono font-bold tabular-nums ${
                        ok ? "lp-status-ok" : "lp-status-danger"
                      }`}
                    >
                      {ok ? formatMs(res.rtt_ms) : "Timeout"}
                    </span>
                    <div className="lp-quorum-bar" aria-hidden="true">
                      <div
                        className={ok ? "lp-thin-bar-fill lp-thin-bar-ok" : "lp-thin-bar-fill lp-thin-bar-danger"}
                        style={{ width: `${fillPct}%` }}
                      />
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </div>
      </div>

      <div className="lp-ledger-band">
        <div className="flex flex-col gap-1.5 min-w-0">
          <h2 className="text-[17px] font-extrabold tracking-tight text-ink m-0 flex items-center gap-2.5">
            <span className="lp-icon-bubble" aria-hidden="true">
              <ShieldIcon size={16} />
            </span>
            <span>Tamper-proof evidence chain</span>
          </h2>
          <p className="text-xs text-ink-2 m-0 leading-relaxed">
            Every recorded outage is hash-chained locally so exported ISP reports can be verified offline.
          </p>
          <p
            className="text-xs text-ink-3 m-0 font-mono tabular-nums flex flex-wrap items-center gap-x-0 gap-y-0.5"
            data-selectable="true"
          >
            {verify ? (
              <>
                <span>Head {truncateHash(verify.head_hash)}</span>
                <span className="lp-summary-sep" aria-hidden="true">|</span>
                <span>{verify.entries_checked} entries</span>
              </>
            ) : (
              <span>Verification not loaded yet</span>
            )}
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-3 shrink-0">
          {verify && (
            <span
              className={
                verify.valid
                  ? "lp-status-inline lp-status-ok"
                  : "lp-status-inline lp-status-danger"
              }
            >
              {verify.valid ? <CheckCircleIcon size={15} /> : <XCircleIcon size={15} />}
              <span>
                {verify.valid
                  ? "Chain verified"
                  : `Broken at #${verify.first_broken_seq ?? "?"}`}
              </span>
            </span>
          )}
          <button
            type="button"
            className="lp-btn pressable"
            onClick={onVerify}
            disabled={verifying}
          >
            <RefreshIcon size={15} />
            <span>{verifying ? "Verifying..." : "Verify now"}</span>
          </button>
        </div>
      </div>

      <div className="lp-incidents-band">
        <div className="flex items-baseline justify-between gap-2">
          <h2 className="text-[17px] font-extrabold tracking-tight text-ink m-0">
            Recorded incidents
          </h2>
          <span className="text-xs font-mono text-ink-3 tabular-nums">
            {incidents.length} total
          </span>
        </div>

        {incidents.length === 0 ? (
          <p className="text-sm text-ink-2 m-0">
            No completed or active incidents recorded in this window.
          </p>
        ) : (
          <>
            <div className="lp-table-wrap">
              <table className="lp-table">
                <thead>
                  <tr>
                    <th scope="col">ID</th>
                    <th scope="col">Started</th>
                    <th scope="col">Duration</th>
                    <th scope="col">Fault domain</th>
                    <th scope="col">Peak loss</th>
                    <th scope="col">Peak RTT</th>
                    <th scope="col">Router</th>
                    <th scope="col">Summary</th>
                  </tr>
                </thead>
                <tbody>
                  {displayedIncidents.map((inc) => (
                    <tr key={inc.id}>
                      <td className="font-mono tabular-nums text-ink-2" data-selectable="true">
                        #{inc.id}
                      </td>
                      <td className="whitespace-nowrap font-mono tabular-nums">
                        {formatDateTime(inc.start_ts_ms)}
                      </td>
                      <td className="whitespace-nowrap font-mono tabular-nums">
                        {inc.end_ts_ms === null ? "Ongoing" : formatDuration(inc.duration_s)}
                      </td>
                      <td className="whitespace-nowrap">
                        <span className={faultDomainTextClass(inc.fault_domain)}>
                          {formatFaultDomain(inc.fault_domain)}
                        </span>
                      </td>
                      <td className="whitespace-nowrap font-mono tabular-nums">
                        {formatPct(inc.peak_loss_pct)}
                      </td>
                      <td className="whitespace-nowrap font-mono tabular-nums">
                        {formatMs(inc.peak_rtt_ms)}
                      </td>
                      <td className="whitespace-nowrap">
                        {inc.router_healthy ? "Healthy" : "Issue"}
                      </td>
                      <td data-selectable="true" className="text-ink-2">
                        {inc.summary}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
            {remainingIncidents > 0 && (
              <div>
                <button
                  type="button"
                  className="lp-btn pressable"
                  onClick={() => setVisibleIncidents((prev) => prev + INCIDENT_PAGE_SIZE)}
                >
                  Show more ({remainingIncidents} remaining)
                </button>
              </div>
            )}
          </>
        )}
      </div>
    </section>
  );
}
