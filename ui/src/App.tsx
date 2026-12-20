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
import { formatFaultDomain } from "./lib/format";
import { KpiStrip } from "./components/KpiStrip";
import { FaultChain } from "./components/FaultChain";
import { ActivityReadiness } from "./components/ActivityReadiness";
import { Seismograph } from "./components/Seismograph";
import { LagMarkerSheet } from "./components/LagMarkerSheet";
import { DossierSheet } from "./components/DossierSheet";
import { ForensicPanel } from "./components/ForensicPanel";
import {
  ActivityIcon,
  AlertTriangleIcon,
  CheckCircleIcon,
  DocumentIcon,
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
      className: "lp-status-inline lp-dark-warn",
      icon: <AlertTriangleIcon size={14} />,
      label: "Sample mode",
    };
  }
  switch (state) {
    case "live":
      return {
        className: "lp-status-inline lp-dark-ok",
        icon: <CheckCircleIcon size={14} />,
        label: "Live",
      };
    case "connecting":
    case "reconnecting":
      return {
        className: "lp-status-inline lp-dark-warn",
        icon: <RefreshIcon size={14} />,
        label: state === "connecting" ? "Connecting" : "Reconnecting",
      };
    case "unauthorized":
      return {
        className: "lp-status-inline lp-dark-danger",
        icon: <XCircleIcon size={14} />,
        label: "Auth required",
      };
    case "offline":
      return {
        className: "lp-status-inline lp-dark-danger",
        icon: <XCircleIcon size={14} />,
        label: "Offline",
      };
  }
}

function verdictVisual(domain: FaultDomain) {
  if (domain === "healthy") {
    return {
      barClass: "lp-verdict-bar",
      statusClass: "lp-status-inline lp-status-ok",
      icon: <CheckCircleIcon size={15} />,
    };
  }
  if (domain === "dns_resolver" || domain === "upstream_backbone") {
    return {
      barClass: "lp-verdict-bar lp-verdict-bar-warn",
      statusClass: "lp-status-inline lp-status-warn",
      icon: <AlertTriangleIcon size={15} />,
    };
  }
  return {
    barClass: "lp-verdict-bar lp-verdict-bar-fault",
    statusClass: "lp-status-inline lp-status-danger",
    icon: <XCircleIcon size={15} />,
  };
}

function viewTitle(mode: ViewMode): string {
  switch (mode) {
    case "overview":
      return "Overview";
    case "forensic":
      return "Forensic";
    case "nodes":
      return "Nodes";
  }
}

/** Root Lineproof desktop workspace: jet-black sidebar rail + monochrome white/emerald bento canvas. */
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

  const [lagSheetOpen, setLagSheetOpen] = useState(false);
  const [dossierSheetOpen, setDossierSheetOpen] = useState(false);
  const [toastMessage, setToastMessage] = useState<string | null>(null);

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
            `Authorization failed for ${target}. Check the LAN Bearer token in Nodes.`,
          );
        } else {
          setConnectionState("offline");
          setOfflineError(`Could not reach Lineproof node at ${target}.`);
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
      showToast(`Connected target switched to ${nextConfig.label}.`);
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
      showToast("Lag moment bookmarked.");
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
      showToast(result.valid ? "Ledger integrity verified." : "Ledger integrity check failed.");
    } catch {
      showToast("Could not verify ledger right now.");
    } finally {
      setVerifying(false);
    }
  }, [client, showToast]);

  const conn = railConnectionStatus(connectionState, nodeConfig.mode);
  const verdict = snapshot ? verdictVisual(snapshot.fault_domain) : null;
  const linkMeta = snapshot?.node.interface_name
    ? `${snapshot.node.interface_name} · ${snapshot.node.link_type}`
    : snapshot?.node.link_type && snapshot.node.link_type !== "unknown"
      ? snapshot.node.link_type
      : null;

  return (
    <div className="lp-app-frame">
      <a href="#main-content" className="lp-skip-link">
        Skip to main content
      </a>

      <aside className="lp-rail" aria-label="Primary sidebar">
        <div className="lp-rail-top">
          <div className="flex items-center gap-2.5 min-w-0">
            <LineproofMark size={28} />
            <div className="flex flex-col leading-tight min-w-0">
              <span className="text-[15px] font-semibold tracking-tight text-white truncate">
                Lineproof
              </span>
              <span className="text-[11px] font-mono text-[#9ca3af] tabular-nums">
                v{snapshot?.node.version ?? "0.1.0"}
              </span>
            </div>
          </div>

          <span
            className={`${conn.className} lp-rail-top-status`}
            role="status"
            aria-live="polite"
          >
            {conn.icon}
            <span>{conn.label}</span>
          </span>
        </div>

        <nav className="lp-rail-nav" aria-label="Primary">
          <button
            type="button"
            className="lp-nav-btn pressable"
            aria-current={viewMode === "overview" ? "page" : undefined}
            onClick={() => setViewMode("overview")}
          >
            <OverviewIcon size={18} />
            <span>Overview</span>
          </button>
          <button
            type="button"
            className="lp-nav-btn pressable"
            aria-current={viewMode === "forensic" ? "page" : undefined}
            onClick={() => setViewMode("forensic")}
          >
            <ActivityIcon size={18} />
            <span>Forensic</span>
          </button>
          <button
            type="button"
            className="lp-nav-btn pressable"
            aria-current={viewMode === "nodes" ? "page" : undefined}
            onClick={() => setViewMode("nodes")}
          >
            <ServerIcon size={18} />
            <span>Nodes</span>
          </button>
        </nav>

        <div className="lp-rail-footer">
          <span className={conn.className} role="status" aria-live="polite">
            {conn.icon}
            <span>{conn.label}</span>
          </span>
          <span className="text-xs font-medium text-[#fafafa] truncate">
            {nodeConfig.label}
          </span>
          {linkMeta && (
            <span className="text-[11px] font-mono text-[#9ca3af] truncate" data-selectable="true">
              {linkMeta}
            </span>
          )}
        </div>
      </aside>

      <div className="lp-workspace">
        <header className="lp-topbar">
          <div className="lp-topbar-inner">
            <span className="text-[19px] font-semibold tracking-tight text-ink">
              {viewTitle(viewMode)}
            </span>

            <div className="lp-topbar-actions flex items-center gap-2">
              <button
                ref={lagTriggerRef}
                type="button"
                className="lp-btn pressable"
                onClick={() => setLagSheetOpen(true)}
                disabled={!snapshot}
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
              >
                <DocumentIcon size={15} />
                <span>Export proof</span>
              </button>
            </div>
          </div>
        </header>

        <main id="main-content" className="lp-shell">
          {toastMessage && (
            <div
              role="status"
              aria-live="polite"
              className="lp-sunken px-4 py-3 text-sm text-ink flex items-center justify-between gap-2"
            >
              <span>{toastMessage}</span>
            </div>
          )}

          {viewMode === "overview" && snapshot && verdict && (
            <>
              <section className={verdict.barClass} aria-label="Connection verdict">
                <div className="flex flex-wrap items-center gap-x-3 gap-y-1 min-w-0">
                  <span className={verdict.statusClass}>
                    {verdict.icon}
                    <span>{formatFaultDomain(snapshot.fault_domain)}</span>
                  </span>
                  <h1 className="text-[16px] font-semibold text-ink m-0 leading-snug">
                    {snapshot.verdict_text}
                  </h1>
                </div>
                {snapshot.fault_domain !== "healthy" && (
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
                )}
              </section>

              <KpiStrip snapshot={snapshot} timeline={timeline} />

              <div className="lp-bento-main">
                <Seismograph
                  timeline={timeline}
                  windowRange={windowRange}
                  onWindowChange={setWindowRange}
                />
                <FaultChain snapshot={snapshot} showVerdict={false} />
              </div>

              <ActivityReadiness snapshot={snapshot} />
            </>
          )}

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
