import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type {
  CreateMomentRequest,
  DossierRequest,
  FaultDomain,
  Incident,
  SnapshotResponse,
  TimelineResponse,
  TimeWindow,
  VerifyResponse,
} from "./types/api";
import {
  ApiClientError,
  appendSnapshotToTimeline,
  createClient,
  loadNodeConfig,
  saveNodeConfig,
} from "./lib/client";
import type { NodeConfig, StreamConnectionState } from "./lib/client";
import { formatFaultDomain, formatMs, formatReadinessGrade, formatWindow } from "./lib/format";
import { KpiStrip } from "./components/KpiStrip";
import { FaultChain } from "./components/FaultChain";
import { ActivityReadiness } from "./components/ActivityReadiness";
import { Seismograph } from "./components/Seismograph";
import { OverviewSection } from "./components/OverviewSection";
import { LagMarkerSheet } from "./components/LagMarkerSheet";
import { DossierSheet } from "./components/DossierSheet";
import { HowItWorksSheet } from "./components/HowItWorksSheet";
import { ForensicPanel } from "./components/ForensicPanel";
import {
  ActivityIcon,
  AlertTriangleIcon,
  CheckCircleIcon,
  DocumentIcon,
  HelpIcon,
  LineproofMark,
  OverviewIcon,
  PinIcon,
  RefreshIcon,
  ServerIcon,
  XCircleIcon,
} from "./components/Icons";

type ViewMode = "overview" | "forensic" | "nodes";

function readInitialNodeConfig(): NodeConfig {
  try {
    const params = new URLSearchParams(window.location.search);
    if (params.get("demo") === "1") {
      return {
        mode: "fixture",
        baseUrl: "",
        bearerToken: "",
        label: "Sample Data",
      };
    }
  } catch {
    // Ignore query parsing failures.
  }
  return loadNodeConfig();
}

function railConnectionStatus(state: StreamConnectionState, mode: NodeConfig["mode"]) {
  if (mode === "fixture") {
    return {
      className: "lp-status-inline lp-status-warn",
      icon: <AlertTriangleIcon size={13} />,
      label: "Sample mode",
    };
  }
  switch (state) {
    case "live":
      return {
        className: "lp-status-inline lp-status-ok",
        icon: <CheckCircleIcon size={13} />,
        label: "Live",
      };
    case "connecting":
    case "reconnecting":
      return {
        className: "lp-status-inline lp-status-warn",
        icon: <RefreshIcon size={13} />,
        label: state === "connecting" ? "Connecting" : "Reconnecting",
      };
    case "unauthorized":
      return {
        className: "lp-status-inline lp-status-danger",
        icon: <XCircleIcon size={13} />,
        label: "Auth required",
      };
    case "offline":
      return {
        className: "lp-status-inline lp-status-danger",
        icon: <XCircleIcon size={13} />,
        label: "Offline",
      };
  }
}

function verdictVisual(domain: FaultDomain) {
  if (domain === "healthy") {
    return {
      heroClass: "lp-verdict-hero lp-verdict-hero-ok",
      statusClass: "lp-status-inline lp-status-ok",
      icon: <CheckCircleIcon size={15} />,
    };
  }
  if (domain === "dns_resolver" || domain === "upstream_backbone") {
    return {
      heroClass: "lp-verdict-hero lp-verdict-hero-warn",
      statusClass: "lp-status-inline lp-status-warn",
      icon: <AlertTriangleIcon size={15} />,
    };
  }
  return {
    heroClass: "lp-verdict-hero lp-verdict-hero-fault",
    statusClass: "lp-status-inline lp-status-danger",
    icon: <XCircleIcon size={15} />,
  };
}

function timelineSummaryNode(timeline: TimelineResponse | null, windowRange: TimeWindow) {
  const winLabel = formatWindow(windowRange);
  if (!timeline || timeline.points.length === 0) {
    return (
      <span>
        <span className="font-mono">{winLabel}</span>
        <span className="lp-summary-sep" aria-hidden="true">|</span>
        <span>No probe samples yet</span>
      </span>
    );
  }
  const latest = timeline.points[timeline.points.length - 1];
  const dropouts = timeline.outage_bands.length;
  const dropoutText =
    dropouts === 0
      ? "No dropouts recorded"
      : `${dropouts} ${dropouts === 1 ? "dropout" : "dropouts"} recorded`;
  return (
    <span>
      <span className="font-mono">{winLabel}</span>
      <span className="lp-summary-sep" aria-hidden="true">|</span>
      <span className="font-mono tabular-nums">{formatMs(latest.anycast_ms)} latest</span>
      <span className="lp-summary-sep" aria-hidden="true">|</span>
      <span className={dropouts > 0 ? "lp-status-danger font-semibold" : "lp-status-ok font-semibold"}>
        {dropoutText}
      </span>
    </span>
  );
}

function gradeToneClass(grade: SnapshotResponse["readiness"]["video_calls"]): string {
  if (grade === "smooth") {
    return "lp-status-ok";
  }
  if (grade === "risky") {
    return "lp-status-warn";
  }
  return "lp-status-danger";
}

function verdictActionHint(domain: FaultDomain, routerHealthy: boolean): string {
  switch (domain) {
    case "healthy":
      return "Checking Wi-Fi and ISP every few seconds. If your call or game freezes, click I felt a lag to bookmark it.";
    case "isp_access":
      return routerHealthy
        ? "Your home Wi-Fi/router is fine; the drop starts at your ISP. Click Export ISP report to save proof."
        : "ISP entry line is dropping traffic. Check your home router first, then export an ISP report.";
    case "router":
      return "Slowdown starts inside your home network. Move closer to Wi-Fi, try Ethernet, or restart your router.";
    case "local_link":
      return "This device's Wi-Fi or Ethernet link is disconnected or unstable. Check your cable or Wi-Fi connection.";
    case "dns_resolver":
      return "Your line is fine, but website lookups are slow. Switching DNS to 1.1.1.1 or 9.9.9.9 usually fixes it.";
    case "upstream_backbone":
      return "Your home router is healthy, but upstream internet routes are lagging. Bookmark lag spikes if needed.";
    case "total_offline":
      return "No response from router or ISP. Check modem power, and export an ISP report once back online.";
  }
}

/** Root Lineproof desktop workspace: D5 Airy Editorial top-bar navigation + unboxed hairline bands. */
export default function App() {
  const [viewMode, setViewMode] = useState<ViewMode>("overview");
  const [windowRange, setWindowRange] = useState<TimeWindow>("24h");
  const [nodeConfig, setNodeConfig] = useState<NodeConfig>(readInitialNodeConfig);
  const [reloadNonce, setReloadNonce] = useState(0);

  const [snapshot, setSnapshot] = useState<SnapshotResponse | null>(null);
  const [timeline, setTimeline] = useState<TimelineResponse | null>(null);
  const [incidents, setIncidents] = useState<Incident[]>([]);
  const [verify, setVerify] = useState<VerifyResponse | null>(null);
  const [verifying, setVerifying] = useState(false);
  const [connectionState, setConnectionState] = useState<StreamConnectionState>("connecting");
  const [offlineError, setOfflineError] = useState<string | null>(null);

  const [guideOpen, setGuideOpen] = useState(false);
  const [lagSheetOpen, setLagSheetOpen] = useState(false);
  const [dossierSheetOpen, setDossierSheetOpen] = useState(false);
  const [chartOpen, setChartOpen] = useState(false);
  const [pathOpen, setPathOpen] = useState(false);
  const [readinessOpen, setReadinessOpen] = useState(false);
  const [toastMessage, setToastMessage] = useState<string | null>(null);

  const guideTriggerRef = useRef<HTMLButtonElement>(null);
  const lagTriggerRef = useRef<HTMLButtonElement>(null);
  const dossierTriggerRef = useRef<HTMLButtonElement>(null);
  const toastTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const prevFaultDomainRef = useRef<FaultDomain | null>(null);
  const resyncControllerRef = useRef<AbortController | null>(null);
  const windowRangeRef = useRef<TimeWindow>(windowRange);
  windowRangeRef.current = windowRange;

  const client = useMemo(() => createClient(nodeConfig), [nodeConfig]);

  useEffect(() => {
    document.documentElement.dataset.theme = "light";
  }, []);

  useEffect(() => {
    return () => {
      if (toastTimerRef.current !== null) {
        clearTimeout(toastTimerRef.current);
      }
    };
  }, []);

  const showToast = useCallback((message: string) => {
    setToastMessage(message);
    if (toastTimerRef.current !== null) {
      clearTimeout(toastTimerRef.current);
    }
    toastTimerRef.current = setTimeout(() => setToastMessage(null), 3200);
  }, []);

  useEffect(() => {
    const controller = new AbortController();
    setOfflineError(null);

    const loadAll = async () => {
      try {
        const [snapRes, timeRes, incRes, verifyRes] = await Promise.all([
          client.getSnapshot(controller.signal),
          client.getTimeline(windowRange, controller.signal),
          client.getIncidents(windowRange, controller.signal),
          client.verifyLedger(controller.signal),
        ]);
        if (controller.signal.aborted) {
          return;
        }
        prevFaultDomainRef.current = snapRes.fault_domain;
        setSnapshot(snapRes);
        setTimeline(timeRes);
        setIncidents(incRes.incidents);
        setVerify(verifyRes);
        setOfflineError(null);
      } catch (err) {
        if (controller.signal.aborted) {
          return;
        }
        const target =
          nodeConfig.mode === "remote" ? nodeConfig.baseUrl : "127.0.0.1:7420";
        if (err instanceof ApiClientError && err.status === 401) {
          setConnectionState("unauthorized");
          setOfflineError(
            `Authorization failed for ${target}. Check the LAN Bearer token in Devices.`,
          );
        } else {
          setConnectionState("offline");
          setOfflineError(`Could not reach Lineproof monitor at ${target}.`);
        }
      }
    };

    void loadAll();
    return () => controller.abort();
  }, [client, nodeConfig.baseUrl, nodeConfig.mode, windowRange, reloadNonce]);

  useEffect(() => {
    const unsubscribe = client.subscribeSnapshots({
      onSnapshot: (nextSnap) => {
        setSnapshot(nextSnap);
        setTimeline((prev) => appendSnapshotToTimeline(prev, nextSnap));
        setOfflineError(null);

        const prevDomain = prevFaultDomainRef.current;
        prevFaultDomainRef.current = nextSnap.fault_domain;
        if (prevDomain !== null && prevDomain !== nextSnap.fault_domain) {
          resyncControllerRef.current?.abort();
          const controller = new AbortController();
          resyncControllerRef.current = controller;
          const activeWindow = windowRangeRef.current;
          void Promise.all([
            client.getTimeline(activeWindow, controller.signal),
            client.getIncidents(activeWindow, controller.signal),
            client.verifyLedger(controller.signal),
          ])
            .then(([timeRes, incRes, verifyRes]) => {
              if (controller.signal.aborted) {
                return;
              }
              setTimeline(timeRes);
              setIncidents(incRes.incidents);
              setVerify(verifyRes);
            })
            .catch(() => {
              // Ignore transient resync failures; the next snapshot tick remains visible.
            });
        }
      },
      onConnectionChange: (state) => {
        setConnectionState(state);
      },
    });
    return () => {
      resyncControllerRef.current?.abort();
      resyncControllerRef.current = null;
      unsubscribe();
    };
  }, [client, reloadNonce]);

  const handleSaveNodeConfig = useCallback(
    (nextConfig: NodeConfig) => {
      saveNodeConfig(nextConfig);
      prevFaultDomainRef.current = null;
      resyncControllerRef.current?.abort();
      setSnapshot(null);
      setTimeline(null);
      setIncidents([]);
      setVerify(null);
      setOfflineError(null);
      setConnectionState("connecting");
      setNodeConfig(nextConfig);
      showToast(`Monitor switched to ${nextConfig.label}.`);
    },
    [showToast],
  );

  const handleUseFixture = useCallback(() => {
    handleSaveNodeConfig({
      mode: "fixture",
      baseUrl: "",
      bearerToken: "",
      label: "Sample Data",
    });
  }, [handleSaveNodeConfig]);

  const handleCreateMoment = useCallback(
    async (req: CreateMomentRequest) => {
      const res = await client.createMoment(req);
      setSnapshot(res.snapshot);
      const nextTimeline = await client.getTimeline(windowRange);
      setTimeline(nextTimeline);
      showToast("Lag moment bookmarked on the graph.");
    },
    [client, windowRange, showToast],
  );

  const handleGenerateDossier = useCallback(
    (req: DossierRequest, signal?: AbortSignal) => client.generateDossier(req, signal),
    [client],
  );

  const handleVerifyLedger = useCallback(async () => {
    setVerifying(true);
    try {
      const result = await client.verifyLedger();
      setVerify(result);
      showToast(result.valid ? "Evidence chain verified." : "Evidence chain check failed.");
    } catch {
      showToast("Could not verify evidence chain right now.");
    } finally {
      setVerifying(false);
    }
  }, [client, showToast]);

  const conn = railConnectionStatus(connectionState, nodeConfig.mode);
  const verdict = snapshot ? verdictVisual(snapshot.fault_domain) : null;

  return (
    <div className="lp-app-frame">
      <a href="#main-content" className="lp-skip-link">
        Skip to main content
      </a>

      <div className="lp-workspace">
        <header className="lp-topbar">
          <div className="lp-topbar-inner">
            <div className="flex items-center gap-3 min-w-0">
              <div className="flex items-center gap-2.5 min-w-0">
                <LineproofMark size={26} />
                <span className="text-[18px] font-extrabold tracking-tight text-ink whitespace-nowrap">
                  Lineproof
                </span>
              </div>
              <span className={`${conn.className} text-xs font-mono whitespace-nowrap`} role="status" aria-live="polite">
                {conn.icon}
                <span>{conn.label}</span>
              </span>
            </div>

            <nav className="lp-top-nav" aria-label="Primary">
              <button
                type="button"
                className="lp-nav-btn"
                aria-current={viewMode === "overview" ? "page" : undefined}
                onClick={() => setViewMode("overview")}
              >
                <OverviewIcon size={16} />
                <span>Overview</span>
              </button>
              <button
                type="button"
                className="lp-nav-btn"
                aria-current={viewMode === "forensic" ? "page" : undefined}
                onClick={() => setViewMode("forensic")}
              >
                <ActivityIcon size={16} />
                <span>Logs & Proof</span>
              </button>
              <button
                type="button"
                className="lp-nav-btn"
                aria-current={viewMode === "nodes" ? "page" : undefined}
                onClick={() => setViewMode("nodes")}
              >
                <ServerIcon size={16} />
                <span>Devices</span>
              </button>
            </nav>

            <div className="lp-topbar-actions flex items-center gap-2">
              <button
                ref={guideTriggerRef}
                type="button"
                className="lp-btn lp-btn-guide pressable"
                onClick={() => setGuideOpen(true)}
                title="Learn how to read Lineproof and what each button does"
              >
                <HelpIcon size={15} />
                <span>Guide</span>
              </button>
              <button
                ref={lagTriggerRef}
                type="button"
                className="lp-btn pressable"
                onClick={() => setLagSheetOpen(true)}
                disabled={!snapshot}
                title="Bookmark this exact second on the graph when your connection freezes"
              >
                <PinIcon size={15} />
                <span>I felt a lag</span>
              </button>
              <button
                ref={dossierTriggerRef}
                type="button"
                className="lp-btn lp-btn-primary pressable"
                onClick={() => setDossierSheetOpen(true)}
                disabled={!snapshot}
                title="Download a tamper-proof PDF, CSV, and support script for your ISP"
              >
                <DocumentIcon size={15} />
                <span>Export ISP report</span>
              </button>
            </div>
          </div>
        </header>

        <main id="main-content" className={viewMode === "overview" && !snapshot ? "lp-shell lp-shell-padded" : "lp-shell"}>
          {toastMessage && (
            <div
              role="status"
              aria-live="polite"
              className="lp-sunken px-4 py-3 text-sm text-ink flex items-center justify-between gap-2 mx-4 my-2"
            >
              <span>{toastMessage}</span>
            </div>
          )}

          {viewMode === "overview" && snapshot && verdict && (() => {
            const healthyCount = snapshot.chain.filter((n) => n.status === "healthy").length;
            const totalLayers = Math.max(5, snapshot.chain.length || 5);
            const firstFault = snapshot.chain.find(
              (n) => n.status === "down" || n.status === "degraded",
            );
            const routerNode = snapshot.chain.find((n) => n.id === "router");
            const faultEndpoint =
              firstFault?.endpoint && firstFault.endpoint.toLowerCase() !== "anycast quorum"
                ? ` (${firstFault.endpoint})`
                : "";
            const pathSummary = firstFault ? (
              <span>
                <span className="font-mono tabular-nums">{healthyCount}/{totalLayers}</span> healthy
                <span className="lp-summary-sep" aria-hidden="true">|</span>
                <span className={firstFault.status === "down" ? "lp-status-danger font-semibold" : "lp-status-warn font-semibold"}>
                  Fault starts at {firstFault.label}
                </span>
                {faultEndpoint && <span className="font-mono text-ink-3">{faultEndpoint}</span>}
              </span>
            ) : (
              <span>
                All {totalLayers} steps healthy
                {routerNode?.rtt_ms !== null && routerNode?.rtt_ms !== undefined && (
                  <>
                    <span className="lp-summary-sep" aria-hidden="true">|</span>
                    <span className="font-mono tabular-nums">
                      Router {formatMs(routerNode.rtt_ms)}
                    </span>
                  </>
                )}
              </span>
            );

            const readinessItems = [
              { label: "Video Calls", grade: snapshot.readiness.video_calls },
              { label: "Gaming", grade: snapshot.readiness.gaming },
              { label: "Streaming", grade: snapshot.readiness.streaming },
              { label: "Browsing", grade: snapshot.readiness.browsing },
            ];

            return (
              <div className="lp-overview-flow">
                <section className={verdict.heroClass} aria-label="Connection verdict">
                  <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
                    <span className={verdict.statusClass}>
                      {verdict.icon}
                      <span>{formatFaultDomain(snapshot.fault_domain)}</span>
                    </span>
                    {snapshot.fault_domain !== "healthy" && (
                      <>
                        <span className="lp-inline-divider" aria-hidden="true" />
                        <span
                          className={
                            snapshot.router_healthy
                              ? "lp-status-inline lp-status-ok"
                              : "lp-status-inline lp-status-danger"
                          }
                        >
                          {snapshot.router_healthy ? (
                            <CheckCircleIcon size={14} />
                          ) : (
                            <XCircleIcon size={14} />
                          )}
                          <span>{snapshot.router_healthy ? "Router healthy" : "Router issue"}</span>
                        </span>
                      </>
                    )}
                  </div>
                  <h1 className="text-[22px] sm:text-[24px] font-extrabold tracking-tight text-ink m-0 leading-snug">
                    {snapshot.verdict_text}
                  </h1>
                  <p className="text-sm text-ink-2 m-0 leading-relaxed max-w-2xl">
                    {verdictActionHint(snapshot.fault_domain, snapshot.router_healthy)}
                  </p>
                </section>

                <KpiStrip snapshot={snapshot} timeline={timeline} />

                <div className="lp-disclosure-stack">
                  <OverviewSection
                    id="overview-timeline"
                    title="Internet delay over time"
                    summary={timelineSummaryNode(timeline, windowRange)}
                    open={chartOpen}
                    onToggle={() => setChartOpen((prev) => !prev)}
                  >
                    <Seismograph
                      timeline={timeline}
                      windowRange={windowRange}
                      onWindowChange={setWindowRange}
                      hideTitle
                    />
                  </OverviewSection>

                  <OverviewSection
                    id="overview-path"
                    title="5-step connection path"
                    summary={pathSummary}
                    open={pathOpen}
                    onToggle={() => setPathOpen((prev) => !prev)}
                  >
                    <FaultChain snapshot={snapshot} showVerdict={false} showHeader={false} />
                  </OverviewSection>

                  <OverviewSection
                    id="overview-readiness"
                    title="Activity readiness"
                    summary={
                      <span className="lp-readiness-summary">
                        {readinessItems.map((item, idx) => (
                          <span key={item.label} className="inline-flex items-baseline gap-1.5 whitespace-nowrap">
                            {idx > 0 && <span className="lp-summary-sep" aria-hidden="true">|</span>}
                            <span className="text-ink-2">{item.label}</span>
                            <span className={`font-semibold ${gradeToneClass(item.grade)}`}>
                              {formatReadinessGrade(item.grade)}
                            </span>
                          </span>
                        ))}
                      </span>
                    }
                    open={readinessOpen}
                    onToggle={() => setReadinessOpen((prev) => !prev)}
                  >
                    <ActivityReadiness snapshot={snapshot} />
                  </OverviewSection>
                </div>
              </div>
            );
          })()}

          {viewMode === "overview" && !snapshot && (
            <FaultChain
              snapshot={null}
              offlineError={offlineError}
              onRetry={() => setReloadNonce((n) => n + 1)}
              onUseFixture={handleUseFixture}
            />
          )}

          {viewMode === "forensic" && (
            <ForensicPanel
              snapshot={snapshot}
              timeline={timeline}
              incidents={incidents}
              verify={verify}
              verifying={verifying}
              onVerify={() => void handleVerifyLedger()}
              nodeConfig={nodeConfig}
              onSaveNodeConfig={handleSaveNodeConfig}
              sectionMode="all"
            />
          )}

          {viewMode === "nodes" && (
            <ForensicPanel
              snapshot={snapshot}
              timeline={timeline}
              incidents={incidents}
              verify={verify}
              verifying={verifying}
              onVerify={() => void handleVerifyLedger()}
              nodeConfig={nodeConfig}
              onSaveNodeConfig={handleSaveNodeConfig}
              sectionMode="nodes"
            />
          )}
        </main>
      </div>

      <HowItWorksSheet
        open={guideOpen}
        onClose={() => setGuideOpen(false)}
        triggerRef={guideTriggerRef}
      />

      <LagMarkerSheet
        open={lagSheetOpen}
        onClose={() => setLagSheetOpen(false)}
        onSubmit={handleCreateMoment}
        triggerRef={lagTriggerRef}
      />

      <DossierSheet
        open={dossierSheetOpen}
        initialWindow={windowRange}
        onClose={() => setDossierSheetOpen(false)}
        onGenerate={handleGenerateDossier}
        triggerRef={dossierTriggerRef}
      />
    </div>
  );
}
