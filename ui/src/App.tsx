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
import { FaultChain } from "./components/FaultChain";
import { ActivityReadiness } from "./components/ActivityReadiness";
import { Seismograph } from "./components/Seismograph";
import { LagMarkerSheet } from "./components/LagMarkerSheet";
import { DossierSheet } from "./components/DossierSheet";
import { ForensicPanel } from "./components/ForensicPanel";
import {
  AlertTriangleIcon,
  CheckCircleIcon,
  DocumentIcon,
  MoonIcon,
  PinIcon,
  RefreshIcon,
  SunIcon,
  XCircleIcon,
} from "./components/Icons";

type ThemeMode = "light" | "dark";
type ViewMode = "calm" | "forensic";

const THEME_STORAGE_KEY = "lineproof.theme";

function readInitialTheme(): ThemeMode {
  if (typeof document !== "undefined") {
    const active = document.documentElement.dataset.theme;
    if (active === "dark" || active === "light") {
      return active;
    }
  }
  try {
    const stored = window.localStorage.getItem(THEME_STORAGE_KEY);
    if (stored === "dark" || stored === "light") {
      return stored;
    }
  } catch {
    // Ignore storage access errors in private browsing contexts.
  }
  return "light";
}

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

function connectionBadge(state: StreamConnectionState, mode: NodeConfig["mode"]) {
  if (mode === "fixture") {
    return {
      className: "lp-badge lp-badge-warn",
      icon: <AlertTriangleIcon size={14} />,
      label: "Sample mode",
    };
  }
  switch (state) {
    case "live":
      return {
        className: "lp-badge lp-badge-success",
        icon: <CheckCircleIcon size={14} />,
        label: "Live",
      };
    case "connecting":
    case "reconnecting":
      return {
        className: "lp-badge lp-badge-warn",
        icon: <RefreshIcon size={14} />,
        label: state === "connecting" ? "Connecting" : "Reconnecting",
      };
    case "unauthorized":
      return {
        className: "lp-badge lp-badge-danger",
        icon: <XCircleIcon size={14} />,
        label: "Auth required",
      };
    case "offline":
      return {
        className: "lp-badge lp-badge-danger",
        icon: <XCircleIcon size={14} />,
        label: "Offline",
      };
  }
}

/** Root Lineproof dashboard supporting Calm default view, Forensic view, and modal sheets. */
export default function App() {
  const [theme, setTheme] = useState<ThemeMode>(readInitialTheme);
  const [viewMode, setViewMode] = useState<ViewMode>("calm");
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
    document.documentElement.dataset.theme = theme;
    try {
      window.localStorage.setItem(THEME_STORAGE_KEY, theme);
    } catch {
      // Ignore storage write errors.
    }
  }, [theme]);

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
            `Authorization failed for ${target}. Check the LAN Bearer token in Forensic view.`,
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

  const badge = connectionBadge(connectionState, nodeConfig.mode);

  return (
    <div className="min-h-dvh bg-canvas text-ink">
      <a href="#main-content" className="lp-skip-link">
        Skip to main content
      </a>
      <header className="lp-topbar">
        <div className="lp-topbar-inner">
          <div className="flex items-center gap-3 min-w-0">
            <span className="text-base font-semibold tracking-tight text-ink whitespace-nowrap">
              Lineproof
            </span>
            <span className={badge.className} role="status" aria-live="polite">
              {badge.icon}
              <span>{badge.label}</span>
            </span>
            <span className="hidden sm:inline text-xs text-ink-muted truncate">
              {nodeConfig.label}
            </span>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <div className="lp-segmented" role="group" aria-label="Display mode">
              <button
                type="button"
                className="lp-seg-btn pressable"
                aria-pressed={viewMode === "calm"}
                onClick={() => setViewMode("calm")}
              >
                Calm
              </button>
              <button
                type="button"
                className="lp-seg-btn pressable"
                aria-pressed={viewMode === "forensic"}
                onClick={() => setViewMode("forensic")}
              >
                Forensic
              </button>
            </div>

            <button
              type="button"
              className="lp-btn pressable"
              aria-label={
                theme === "dark" ? "Switch to light theme" : "Switch to dark theme"
              }
              onClick={() => setTheme((prev) => (prev === "dark" ? "light" : "dark"))}
            >
              {theme === "dark" ? <SunIcon size={16} /> : <MoonIcon size={16} />}
              <span className="hidden sm:inline">
                {theme === "dark" ? "Light" : "Dark"}
              </span>
            </button>
          </div>
        </div>
      </header>

      <main id="main-content" className="lp-shell pt-5 flex flex-col gap-5">
        {toastMessage && (
          <div
            role="status"
            aria-live="polite"
            className="lp-sunken px-4 py-3 text-sm text-ink flex items-center justify-between gap-2"
          >
            <span>{toastMessage}</span>
          </div>
        )}

        <FaultChain
          snapshot={snapshot}
          offlineError={offlineError}
          onRetry={() => setReloadNonce((n) => n + 1)}
          onUseFixture={handleUseFixture}
        />

        <div className="flex flex-wrap items-center gap-3">
          <button
            ref={lagTriggerRef}
            type="button"
            className="lp-btn lp-btn-primary pressable"
            onClick={() => setLagSheetOpen(true)}
            disabled={!snapshot}
          >
            <PinIcon size={16} />
            <span>I felt a lag</span>
          </button>
          <button
            ref={dossierTriggerRef}
            type="button"
            className="lp-btn lp-btn-ink pressable"
            onClick={() => setDossierSheetOpen(true)}
            disabled={!snapshot}
          >
            <DocumentIcon size={16} />
            <span>Export proof</span>
          </button>
        </div>

        {snapshot && <ActivityReadiness snapshot={snapshot} />}

        <Seismograph
          timeline={timeline}
          windowRange={windowRange}
          onWindowChange={setWindowRange}
        />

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
          />
        )}
      </main>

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
