import { useEffect, useId, useState } from "react";
import type { FormEvent } from "react";
import type {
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
  ServerIcon,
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

/** Forensic diagnostics (percentiles, Anycast quorum, DNS diff, ledger, incidents) and node switcher. */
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

  return (
    <section
      className="flex flex-col gap-4"
      aria-label={showDiagnostics ? "Forensic diagnostics" : "Node connection settings"}
    >
      {showDiagnostics ? (
        <>
          <div className="grid grid-cols-1 md:grid-cols-2 border-b border-border">
            <div className="py-5 md:pr-8 md:border-r border-border flex flex-col gap-3">
              <div className="flex items-center justify-between gap-2">
                <h2 className="text-[16px] font-bold tracking-tight text-ink m-0">Response time breakdown</h2>
                <span className="text-xs font-mono text-ink-3 tabular-nums">
                  {percentiles ? `${percentiles.sample_count} samples` : "N/A"}
                </span>
              </div>
              <div className="lp-stat-strip">
                <div className="lp-stat-cell">
                  <span className="text-xs text-ink-3">Typical (p50)</span>
                  <data
                    className="text-lg font-semibold font-mono text-ink tabular-nums"
                    data-selectable="true"
                  >
                    {formatMs(percentiles?.p50_ms)}
                  </data>
                </div>
                <div className="lp-stat-cell">
                  <span className="text-xs text-ink-3">Slow spikes (p95)</span>
                  <data
                    className="text-lg font-semibold font-mono text-ink tabular-nums"
                    data-selectable="true"
                  >
                    {formatMs(percentiles?.p95_ms)}
                  </data>
                </div>
                <div className="lp-stat-cell">
                  <span className="text-xs text-ink-3">Worst 1% (p99)</span>
                  <data
                    className="text-lg font-semibold font-mono text-ink tabular-nums"
                    data-selectable="true"
                  >
                    {formatMs(percentiles?.p99_ms)}
                  </data>
                </div>
              </div>
              <div className="flex flex-wrap items-center justify-between gap-2 text-xs font-mono text-ink-2 tabular-nums">
                <span>Average loss: {formatPct(percentiles?.avg_loss_pct)}</span>
                <span>Uptime: {formatPct(percentiles?.uptime_pct)}</span>
              </div>
              {snapshot && snapshot.anycast_results.length > 0 && (
                <div className="border-t border-border pt-3 flex flex-col gap-2">
                  <span className="text-xs font-medium text-ink-2">Global reference servers</span>
                  <div className="lp-quorum-grid">
                    {snapshot.anycast_results.map((res) => {
                      const ok = res.reachable && res.rtt_ms !== null;
                      return (
                        <div key={res.target} className="lp-quorum-cell">
                          <span className="text-xs font-mono text-ink-2" data-selectable="true">
                            {res.target}
                          </span>
                          <span
                            className={`text-sm font-mono font-semibold tabular-nums ${
                              ok ? "lp-status-ok" : "lp-status-danger"
                            }`}
                          >
                            {ok ? formatMs(res.rtt_ms) : "Timeout"}
                          </span>
                        </div>
                      );
                    })}
                  </div>
                </div>
              )}
            </div>

            <div className="py-5 md:pl-8 flex flex-col gap-3">
              <div className="flex items-center justify-between gap-2">
                <h2 className="text-[16px] font-bold tracking-tight text-ink m-0">Website lookup speed (DNS)</h2>
              </div>
              <div className="lp-stat-strip">
                <div className="lp-stat-cell">
                  <span className="text-xs text-ink-3">Your System DNS</span>
                  <data
                    className="text-lg font-semibold font-mono text-ink tabular-nums"
                    data-selectable="true"
                  >
                    {snapshot?.dns.sys_dns_failed ? "Failed" : formatMs(snapshot?.dns.sys_dns_ms)}
                  </data>
                </div>
                <div className="lp-stat-cell">
                  <span className="text-xs text-ink-3">Direct Benchmark</span>
                  <data
                    className="text-lg font-semibold font-mono text-ink tabular-nums"
                    data-selectable="true"
                  >
                    {snapshot?.dns.direct_dns_failed
                      ? "Failed"
                      : formatMs(snapshot?.dns.direct_dns_ms)}
                  </data>
                </div>
                <div className="lp-stat-cell">
                  <span className="text-xs text-ink-3">Difference</span>
                  <data
                    className="text-lg font-semibold font-mono text-ink tabular-nums"
                    data-selectable="true"
                  >
                    {formatSignedMs(snapshot?.dns.delta_ms)}
                  </data>
                </div>
              </div>
              <p className="text-xs text-ink-2 m-0" data-selectable="true">
                Active resolvers:{" "}
                <span className="font-mono">
                  {snapshot && snapshot.node.dns_servers.length > 0
                    ? snapshot.node.dns_servers.join(", ")
                    : "not reported"}
                </span>
              </p>
            </div>
          </div>

          <div className="py-5 border-b border-border flex flex-col gap-3">
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div className="flex flex-col gap-1">
                <h2 className="text-[16px] font-bold tracking-tight text-ink m-0 flex items-center gap-2">
                  <span className="lp-icon-bubble">
                    <ShieldIcon size={17} />
                  </span>
                  <span>Tamper-proof evidence chain</span>
                </h2>
                <p className="text-xs text-ink-2 m-0">
                  Every recorded outage is hash-chained locally so exported ISP reports can be verified offline.
                </p>
                <p
                  className="text-xs text-ink-3 m-0 font-mono tabular-nums"
                  data-selectable="true"
                >
                  {verify
                    ? `Head ${truncateHash(verify.head_hash)} (${verify.entries_checked} entries)`
                    : "Verification not loaded yet"}
                </p>
              </div>
              <div className="flex flex-wrap items-center gap-3">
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
          </div>

          <div className="py-5 flex flex-col gap-3">
            <div className="flex items-center justify-between gap-2">
              <h2 className="text-[16px] font-bold tracking-tight text-ink m-0">Recorded incidents</h2>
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
                          <td className="font-mono tabular-nums" data-selectable="true">
                            #{inc.id}
                          </td>
                          <td className="whitespace-nowrap font-mono tabular-nums">
                            {formatDateTime(inc.start_ts_ms)}
                          </td>
                          <td className="whitespace-nowrap font-mono tabular-nums">
                            {inc.end_ts_ms === null ? "Ongoing" : formatDuration(inc.duration_s)}
                          </td>
                          <td className="whitespace-nowrap">
                            {formatFaultDomain(inc.fault_domain)}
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
                          <td data-selectable="true">{inc.summary}</td>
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
        </>
      ) : (
        <form
          className="py-5 flex flex-col gap-4 max-w-4xl"
          onSubmit={handleNodeSubmit}
          aria-label="Node switcher"
        >
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h2 className="text-[18px] font-extrabold tracking-tight text-ink m-0 flex items-center gap-2">
              <span className="lp-icon-bubble">
                <ServerIcon size={17} />
              </span>
              <span>Choose what to monitor</span>
            </h2>
            <span className="text-xs text-ink-3">Active: {nodeConfig.label}</span>
          </div>

          <p className="text-xs text-ink-2 m-0 leading-relaxed">
            Monitor this computer directly, attach to a 24/7 Lineproof server on your home network,
            or switch to Sample Data to see how ISP faults look.
          </p>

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

          <div className="grid grid-cols-1 md:grid-cols-3 gap-3">
            <div className="flex flex-col gap-1">
              <label htmlFor={labelId} className="text-xs font-medium text-ink-2">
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
                <div className="flex flex-col gap-1">
                  <label htmlFor={urlId} className="text-xs font-medium text-ink-2">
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
                <div className="flex flex-col gap-1">
                  <label htmlFor={tokenId} className="text-xs font-medium text-ink-2">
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

          <div className="flex flex-wrap items-center justify-start gap-2">
            <button type="submit" className="lp-btn lp-btn-primary pressable">
              Save and connect
            </button>
          </div>
        </form>
      )}
    </section>
  );
}
