//! Native Tauri v2 desktop runtime linking `lineproof-core` directly in-process.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use lineproof_core::{
    build_status_response, build_timeline_response, generate_dossier as build_dossier, now_utc_ms,
    validate_create_moment, validate_dossier_request, CreateMomentRequest, CreateMomentResponse,
    DossierRequest, DossierResponse, FaultDomain, IncidentsResponse, MomentTag, MomentsResponse,
    NewProbeSample, NodeMode, ProbeConfig, ProbeEngine, SnapshotResponse, StatusResponse, Store,
    TimeWindow, TimelineResponse, VerifyResponse, DEFAULT_RETENTION_DAYS,
};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, WindowEvent};
use tokio::sync::watch;

const DEFAULT_PROBE_INTERVAL: Duration = Duration::from_secs(5);
const PRUNE_INTERVAL: Duration = Duration::from_secs(6 * 3_600);
const SNAPSHOT_EVENT: &str = "lineproof://snapshot";
const TRAY_ID: &str = "lineproof-tray";

/// Shared in-process engine state exposed to both Tauri IPC commands and the system tray.
#[derive(Clone)]
pub struct DesktopEngine {
    store: Arc<Mutex<Store>>,
    latest_snapshot: Arc<RwLock<Option<SnapshotResponse>>>,
    started_at: Instant,
    probing_tx: watch::Sender<bool>,
    shutdown_tx: watch::Sender<bool>,
    quitting: Arc<AtomicBool>,
}

impl DesktopEngine {
    /// Initializes the engine using a SQLite database at `db_path` with initial retention pruning.
    pub fn open(db_path: impl AsRef<Path>, retention_days: i64) -> Result<Self, String> {
        let mut store = Store::open(db_path.as_ref())
            .map_err(|e| format!("open db {}: {e}", db_path.as_ref().display()))?;
        let _ = store.prune_retention(now_utc_ms(), retention_days.max(1));
        Ok(Self::from_store(store))
    }

    /// Wraps an already-opened store (used by unit tests with in-memory databases).
    pub fn from_store(store: Store) -> Self {
        let (probing_tx, _) = watch::channel(true);
        let (shutdown_tx, _) = watch::channel(false);
        Self {
            store: Arc::new(Mutex::new(store)),
            latest_snapshot: Arc::new(RwLock::new(None)),
            started_at: Instant::now(),
            probing_tx,
            shutdown_tx,
            quitting: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Returns a cloned handle to the underlying synchronized SQLite store.
    pub fn store(&self) -> Arc<Mutex<Store>> {
        Arc::clone(&self.store)
    }

    /// Subscribes to local probing enabled/disabled transitions.
    pub fn subscribe_probing(&self) -> watch::Receiver<bool> {
        self.probing_tx.subscribe()
    }

    /// Subscribes to shutdown notifications for the single background probe task.
    pub fn subscribe_shutdown(&self) -> watch::Receiver<bool> {
        self.shutdown_tx.subscribe()
    }

    /// Enables or pauses the in-process probe loop without spawning additional tasks.
    pub fn set_local_probing(&self, enabled: bool) {
        let _ = self.probing_tx.send_replace(enabled);
    }

    /// Returns whether local probing is currently enabled.
    pub fn is_local_probing(&self) -> bool {
        *self.probing_tx.borrow()
    }

    /// Marks the desktop process as quitting and signals the background probe loop to exit.
    pub fn request_shutdown(&self) {
        self.quitting.store(true, Ordering::SeqCst);
        let _ = self.probing_tx.send_replace(false);
        let _ = self.shutdown_tx.send_replace(true);
    }

    /// Returns whether an explicit quit or OS shutdown request has been issued.
    pub fn is_quitting(&self) -> bool {
        self.quitting.load(Ordering::SeqCst)
    }

    /// Stores and stamps a fresh snapshot as the latest desktop snapshot.
    pub fn publish_snapshot(&self, mut snapshot: SnapshotResponse) -> SnapshotResponse {
        snapshot.node.mode = NodeMode::Desktop;
        snapshot.node.uptime_s = self.started_at.elapsed().as_secs();
        if let Ok(mut guard) = self.latest_snapshot.write() {
            *guard = Some(snapshot.clone());
        }
        snapshot
    }

    fn current_snapshot_cached(&self) -> Option<SnapshotResponse> {
        let mut snap = self.latest_snapshot.read().ok()?.clone()?;
        snap.node.mode = NodeMode::Desktop;
        snap.node.uptime_s = self.started_at.elapsed().as_secs();
        Some(snap)
    }

    fn with_store<T>(&self, f: impl FnOnce(&mut Store) -> Result<T, String>) -> Result<T, String> {
        let mut guard = self
            .store
            .lock()
            .map_err(|_| "store lock poisoned".to_owned())?;
        f(&mut guard)
    }

    /// Returns the compact connectivity summary matching `GET /api/status`.
    pub fn get_status(&self) -> Result<StatusResponse, String> {
        let cached = self.current_snapshot_cached();
        let now_ms = now_utc_ms();
        self.with_store(|store| {
            build_status_response(store, cached.as_ref(), now_ms).map_err(|e| e.to_string())
        })
    }

    /// Returns the latest live snapshot, falling back to the most recent DB sample or initial waiting state.
    pub fn get_snapshot(&self) -> Result<SnapshotResponse, String> {
        if let Some(snap) = self.current_snapshot_cached() {
            return Ok(snap);
        }
        let uptime_s = self.started_at.elapsed().as_secs();
        self.with_store(|store| {
            let latest = store
                .recent_samples(1)
                .map_err(|e| e.to_string())?
                .into_iter()
                .next();
            Ok(match latest {
                Some(sample) => SnapshotResponse::from_sample(&sample, NodeMode::Desktop, uptime_s),
                None => SnapshotResponse::empty(NodeMode::Desktop, uptime_s),
            })
        })
    }

    /// Returns timeline samples, outage bands, marked moments, and percentiles for `window`.
    pub fn get_timeline(&self, window: TimeWindow) -> Result<TimelineResponse, String> {
        let end_ts_ms = now_utc_ms();
        self.with_store(|store| {
            build_timeline_response(store, window, end_ts_ms).map_err(|e| e.to_string())
        })
    }

    /// Returns recorded incidents overlapping `window`.
    pub fn get_incidents(&self, window: TimeWindow) -> Result<IncidentsResponse, String> {
        let end_ts_ms = now_utc_ms();
        let start_ts_ms = end_ts_ms.saturating_sub(window.duration_ms());
        self.with_store(|store| {
            let incidents = store
                .incidents_in_window(start_ts_ms, end_ts_ms)
                .map_err(|e| e.to_string())?;
            Ok(IncidentsResponse { window, incidents })
        })
    }

    /// Returns user-marked lag moments inside `window`.
    pub fn get_moments(&self, window: TimeWindow) -> Result<MomentsResponse, String> {
        let end_ts_ms = now_utc_ms();
        let start_ts_ms = end_ts_ms.saturating_sub(window.duration_ms());
        self.with_store(|store| {
            let moments = store
                .moments_in_window(start_ts_ms, end_ts_ms)
                .map_err(|e| e.to_string())?;
            Ok(MomentsResponse { window, moments })
        })
    }

    /// Validates and persists a perceived lag moment linked to the current snapshot.
    pub fn create_moment(&self, req: CreateMomentRequest) -> Result<CreateMomentResponse, String> {
        validate_create_moment(&req).map_err(|(_, msg)| msg.to_owned())?;
        let snapshot = self.get_snapshot()?;
        let ts_ms = now_utc_ms();
        let verdict_json = serde_json::json!({
            "fault_domain": snapshot.fault_domain.as_str(),
            "router_healthy": snapshot.router_healthy,
            "verdict_text": snapshot.verdict_text,
            "anycast_ms": snapshot.anycast_ms,
            "anycast_loss_pct": snapshot.anycast_loss_pct,
        });
        let moment = self.with_store(|store| {
            store
                .record_moment(ts_ms, req.tag, req.note, &verdict_json)
                .map_err(|e| e.to_string())
        })?;
        Ok(CreateMomentResponse { moment, snapshot })
    }

    /// Validates inputs and generates an offline accountability dossier matching `POST /api/v1/dossier`.
    pub fn generate_dossier(&self, req: DossierRequest) -> Result<DossierResponse, String> {
        validate_dossier_request(&req).map_err(|(_, msg)| msg.to_owned())?;
        let now_ms = now_utc_ms();
        self.with_store(|store| build_dossier(store, &req, now_ms).map_err(|e| e.to_string()))
    }

    /// Verifies the local tamper-evident SHA-256 hash ledger.
    pub fn verify_ledger(&self) -> Result<VerifyResponse, String> {
        self.with_store(|store| store.verify_ledger().map_err(|e| e.to_string()))
    }

    /// Exports a redacted 24-hour proof bundle (HTML, CSV, JSON, and support script) into `out_dir`.
    pub fn export_24h_proof(&self, out_dir: &Path) -> Result<PathBuf, String> {
        let req = DossierRequest {
            window: TimeWindow::OneDay,
            redact: true,
            monthly_fee: None,
            currency: None,
            isp_name: None,
        };
        let dossier = self.generate_dossier(req)?;
        std::fs::create_dir_all(out_dir)
            .map_err(|e| format!("create export dir {}: {e}", out_dir.display()))?;
        let stamp = dossier.generated_at_ms;
        let html_path = out_dir.join(format!("lineproof-dossier-24h-{stamp}.html"));
        let csv_path = out_dir.join(format!("lineproof-samples-24h-{stamp}.csv"));
        let json_path = out_dir.join(format!("lineproof-bundle-24h-{stamp}.lineproof.json"));
        let script_path = out_dir.join(format!("lineproof-script-24h-{stamp}.txt"));

        std::fs::write(&html_path, &dossier.html).map_err(|e| e.to_string())?;
        std::fs::write(&csv_path, &dossier.csv).map_err(|e| e.to_string())?;
        std::fs::write(&json_path, &dossier.bundle_json).map_err(|e| e.to_string())?;
        std::fs::write(&script_path, &dossier.support_script).map_err(|e| e.to_string())?;
        Ok(html_path)
    }
}

/// Formats a concise plain-English system tray tooltip summarizing the latest snapshot.
pub fn format_tray_tooltip(snapshot: &SnapshotResponse) -> String {
    let domain = match snapshot.fault_domain {
        FaultDomain::Healthy => "Healthy",
        FaultDomain::LocalLink => "Local Link Issue",
        FaultDomain::Router => "Router Issue",
        FaultDomain::IspAccess => "ISP Line Issue",
        FaultDomain::UpstreamBackbone => "Upstream Issue",
        FaultDomain::DnsResolver => "DNS Issue",
        FaultDomain::TotalOffline => "Offline",
    };
    match snapshot.anycast_ms {
        Some(ms) if ms.is_finite() => format!("Lineproof: {domain} ({ms:.1} ms)"),
        _ => format!("Lineproof: {domain}"),
    }
}

fn default_data_dir() -> PathBuf {
    if let Some(custom) = std::env::var_os("LINEPROOF_DATA_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(custom);
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(appdata) = std::env::var_os("APPDATA").filter(|v| !v.is_empty()) {
            return PathBuf::from(appdata).join("lineproof");
        }
        PathBuf::from("lineproof-data")
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("lineproof");
        }
        PathBuf::from("lineproof-data")
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        if let Some(xdg) = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
            return PathBuf::from(xdg).join("lineproof");
        }
        if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
            return PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("lineproof");
        }
        PathBuf::from("lineproof-data")
    }
}

fn default_export_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Some(profile) = std::env::var_os("USERPROFILE").filter(|v| !v.is_empty()) {
            let downloads = PathBuf::from(profile).join("Downloads");
            if downloads.is_dir() {
                return downloads;
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
            let downloads = PathBuf::from(home).join("Downloads");
            if downloads.is_dir() {
                return downloads;
            }
        }
    }
    default_data_dir().join("exports")
}

async fn run_blocking<T, F>(f: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| format!("background task failed: {e}"))?
}

#[tauri::command]
async fn get_status(state: tauri::State<'_, DesktopEngine>) -> Result<StatusResponse, String> {
    let engine = state.inner().clone();
    run_blocking(move || engine.get_status()).await
}

#[tauri::command]
async fn get_snapshot(state: tauri::State<'_, DesktopEngine>) -> Result<SnapshotResponse, String> {
    let engine = state.inner().clone();
    run_blocking(move || engine.get_snapshot()).await
}

#[tauri::command]
async fn get_timeline(
    window: TimeWindow,
    state: tauri::State<'_, DesktopEngine>,
) -> Result<TimelineResponse, String> {
    let engine = state.inner().clone();
    run_blocking(move || engine.get_timeline(window)).await
}

#[tauri::command]
async fn get_incidents(
    window: TimeWindow,
    state: tauri::State<'_, DesktopEngine>,
) -> Result<IncidentsResponse, String> {
    let engine = state.inner().clone();
    run_blocking(move || engine.get_incidents(window)).await
}

#[tauri::command]
async fn get_moments(
    window: TimeWindow,
    state: tauri::State<'_, DesktopEngine>,
) -> Result<MomentsResponse, String> {
    let engine = state.inner().clone();
    run_blocking(move || engine.get_moments(window)).await
}

#[tauri::command]
async fn create_moment(
    req: CreateMomentRequest,
    state: tauri::State<'_, DesktopEngine>,
) -> Result<CreateMomentResponse, String> {
    let engine = state.inner().clone();
    run_blocking(move || engine.create_moment(req)).await
}

#[tauri::command]
async fn generate_dossier(
    req: DossierRequest,
    state: tauri::State<'_, DesktopEngine>,
) -> Result<DossierResponse, String> {
    let engine = state.inner().clone();
    run_blocking(move || engine.generate_dossier(req)).await
}

#[tauri::command]
async fn verify_ledger(state: tauri::State<'_, DesktopEngine>) -> Result<VerifyResponse, String> {
    let engine = state.inner().clone();
    run_blocking(move || engine.verify_ledger()).await
}

#[tauri::command]
fn set_local_probing(enabled: bool, state: tauri::State<'_, DesktopEngine>) {
    state.set_local_probing(enabled);
}

fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn update_tray_tooltip(app: &AppHandle, tooltip: &str) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_tooltip(Some(tooltip));
    }
}

fn spawn_probe_loop(app: AppHandle, engine: DesktopEngine) {
    let mut probing_rx = engine.subscribe_probing();
    let mut shutdown_rx = engine.subscribe_shutdown();
    let store = engine.store();

    tauri::async_runtime::spawn(async move {
        let mut prober = ProbeEngine::new_native(ProbeConfig::default());
        let mut last_prune = Instant::now();
        let mut ticker = tokio::time::interval(DEFAULT_PROBE_INTERVAL);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

        loop {
            if *shutdown_rx.borrow() {
                break;
            }
            if !*probing_rx.borrow() {
                tokio::select! {
                    changed = probing_rx.changed() => {
                        if changed.is_err() {
                            break;
                        }
                    }
                    _ = shutdown_rx.changed() => {
                        if *shutdown_rx.borrow() {
                            break;
                        }
                    }
                }
                continue;
            }

            tokio::select! {
                _ = ticker.tick() => {
                    if !*probing_rx.borrow() || *shutdown_rx.borrow() {
                        continue;
                    }
                    let tick = prober.tick().await;
                    let sample = NewProbeSample::from_snapshot(&tick.snapshot, &tick.verdict);
                    let verdict = tick.verdict.clone();
                    let should_prune = last_prune.elapsed() >= PRUNE_INTERVAL;
                    let now_ms = tick.snapshot.ts_ms;
                    let store_for_tick = Arc::clone(&store);
                    let persisted = tokio::task::spawn_blocking(move || {
                        let mut guard = store_for_tick
                            .lock()
                            .map_err(|_| "store lock poisoned".to_owned())?;
                        guard
                            .record_probe(&sample, &verdict)
                            .map_err(|e| e.to_string())?;
                        if should_prune {
                            let _ = guard.prune_retention(now_ms, DEFAULT_RETENTION_DAYS);
                        }
                        Ok::<(), String>(())
                    })
                    .await;
                    if let Ok(Ok(())) = persisted {
                        if should_prune {
                            last_prune = Instant::now();
                        }
                    } else {
                        eprintln!("warning: failed to persist desktop probe tick");
                    }

                    let snap = SnapshotResponse::from_tick(&tick, NodeMode::Desktop, 0);
                    let published = engine.publish_snapshot(snap);
                    update_tray_tooltip(&app, &format_tray_tooltip(&published));
                    let _ = app.emit(SNAPSHOT_EVENT, published);
                }
                changed = probing_rx.changed() => {
                    if changed.is_err() {
                        break;
                    }
                }
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        break;
                    }
                }
            }
        }
    });
}

fn setup_tray(app: &AppHandle, engine: DesktopEngine) -> tauri::Result<()> {
    let mark_lag = MenuItem::with_id(app, "mark_lag", "Mark Lag Moment", true, None::<&str>)?;
    let open_app = MenuItem::with_id(app, "open_app", "Open Lineproof", true, None::<&str>)?;
    let export_proof = MenuItem::with_id(
        app,
        "export_proof",
        "Export 24h Proof",
        true,
        None::<&str>,
    )?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&mark_lag, &open_app, &export_proof, &separator, &quit])?;

    let icon = tauri::image::Image::from_bytes(include_bytes!("../icons/32x32.png"))?;
    let engine_for_menu = engine.clone();

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon)
        .tooltip("Lineproof: Starting...")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app_handle, event| match event.id().as_ref() {
            "mark_lag" => {
                let eng = engine_for_menu.clone();
                let handle = app_handle.clone();
                tauri::async_runtime::spawn(async move {
                    let res = run_blocking(move || {
                        eng.create_moment(CreateMomentRequest {
                            tag: MomentTag::Custom,
                            note: Some("Marked from system tray".to_owned()),
                        })
                    })
                    .await;
                    match res {
                        Ok(created) => {
                            update_tray_tooltip(&handle, "Lineproof: Lag moment bookmarked");
                            let _ = handle.emit(SNAPSHOT_EVENT, created.snapshot);
                        }
                        Err(err) => {
                            eprintln!("warning: tray mark_lag failed: {err}");
                        }
                    }
                });
            }
            "open_app" => show_main_window(app_handle),
            "export_proof" => {
                let eng = engine_for_menu.clone();
                let handle = app_handle.clone();
                tauri::async_runtime::spawn(async move {
                    let out_dir = default_export_dir();
                    let res = run_blocking(move || eng.export_24h_proof(&out_dir)).await;
                    match res {
                        Ok(path) => {
                            update_tray_tooltip(
                                &handle,
                                &format!("Lineproof: Exported {}", path.file_name().and_then(|n| n.to_str()).unwrap_or("dossier")),
                            );
                        }
                        Err(err) => {
                            eprintln!("warning: tray export_proof failed: {err}");
                        }
                    }
                });
            }
            "quit" => {
                engine_for_menu.request_shutdown();
                app_handle.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        })
        .build(app)?;

    Ok(())
}

/// Launches the Tauri v2 desktop application with in-process probing and system tray integration.
pub fn run() {
    let db_path = default_data_dir().join("lineproof.db");
    let engine = DesktopEngine::open(&db_path, DEFAULT_RETENTION_DAYS)
        .expect("initialize Lineproof desktop SQLite store");

    let app = tauri::Builder::default()
        .manage(engine.clone())
        .invoke_handler(tauri::generate_handler![
            get_status,
            get_snapshot,
            get_timeline,
            get_incidents,
            get_moments,
            create_moment,
            generate_dossier,
            verify_ledger,
            set_local_probing,
        ])
        .setup(move |app| {
            let handle = app.handle().clone();
            setup_tray(&handle, engine.clone())?;
            spawn_probe_loop(handle, engine.clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            if let WindowEvent::CloseRequested { api, .. } = event {
                let engine = window.state::<DesktopEngine>();
                if !engine.is_quitting() {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("build Lineproof Tauri application");

    app.run(|app_handle, event| {
        if matches!(event, RunEvent::ExitRequested { .. } | RunEvent::Exit) {
            app_handle.state::<DesktopEngine>().request_shutdown();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use lineproof_core::{
        grade_activities, verify_bundle_file, BlameThresholds, BlameVerdict, LinkType,
        ProbeSnapshot, MAX_ISP_NAME_CHARS, MAX_NOTE_CHARS,
    };

    fn seeded_engine() -> DesktopEngine {
        let mut store = Store::open_in_memory().unwrap();
        let now = now_utc_ms();
        let sample = NewProbeSample {
            ts_ms: now - 30_000,
            fault_domain: FaultDomain::IspAccess,
            link_type: LinkType::Wifi,
            gateway_ip: Some("192.168.1.1".to_owned()),
            gateway_ms: Some(1.4),
            gateway_lost: false,
            isp_hop_ip: Some("10.56.0.1".to_owned()),
            isp_hop_ms: None,
            isp_hop_lost: true,
            anycast_ms: Some(24.6),
            anycast_jitter_ms: Some(3.8),
            anycast_loss_pct: 33.3,
            sys_dns_ms: Some(26.0),
            direct_dns_ms: Some(18.0),
            verdict_text: "Router is healthy; ISP first hop is dropping packets.".to_owned(),
        };
        let verdict = BlameVerdict {
            fault_domain: FaultDomain::IspAccess,
            router_healthy: true,
            verdict_text: sample.verdict_text.clone(),
            readiness: grade_activities(
                &ProbeSnapshot {
                    ts_ms: sample.ts_ms,
                    link_type: LinkType::Wifi,
                    link_up: true,
                    gateway_ip: sample.gateway_ip.clone(),
                    gateway_ms: sample.gateway_ms,
                    gateway_lost: false,
                    isp_hop_ip: sample.isp_hop_ip.clone(),
                    isp_hop_ms: None,
                    isp_hop_lost: true,
                    anycast_results: Vec::new(),
                    anycast_ms: sample.anycast_ms,
                    anycast_jitter_ms: sample.anycast_jitter_ms,
                    anycast_loss_pct: sample.anycast_loss_pct,
                    sys_dns_ms: sample.sys_dns_ms,
                    sys_dns_failed: false,
                    direct_dns_ms: sample.direct_dns_ms,
                    direct_dns_failed: false,
                },
                FaultDomain::IspAccess,
                &BlameThresholds::default(),
            ),
        };
        store.record_probe(&sample, &verdict).unwrap();
        DesktopEngine::from_store(store)
    }

    #[test]
    fn desktop_engine_serves_all_frozen_contract_methods() {
        let engine = seeded_engine();

        let status = engine.get_status().unwrap();
        assert!(status.online);
        assert_eq!(status.fault_domain, FaultDomain::IspAccess);

        let snap = engine.get_snapshot().unwrap();
        assert_eq!(snap.node.mode, NodeMode::Desktop);
        assert_eq!(snap.fault_domain, FaultDomain::IspAccess);

        let created = engine
            .create_moment(CreateMomentRequest {
                tag: MomentTag::CallFroze,
                note: Some("Freeze on call".to_owned()),
            })
            .unwrap();
        assert_eq!(created.moment.tag, MomentTag::CallFroze);

        let moments = engine.get_moments(TimeWindow::OneDay).unwrap();
        assert_eq!(moments.moments.len(), 1);

        let timeline = engine.get_timeline(TimeWindow::OneDay).unwrap();
        assert_eq!(timeline.points.len(), 1);
        assert_eq!(timeline.moments.len(), 1);

        let incidents = engine.get_incidents(TimeWindow::OneDay).unwrap();
        assert_eq!(incidents.incidents.len(), 1);

        let dossier = engine
            .generate_dossier(DossierRequest {
                window: TimeWindow::SevenDays,
                redact: true,
                monthly_fee: Some(60.0),
                currency: Some("USD".to_owned()),
                isp_name: Some("Example ISP".to_owned()),
            })
            .unwrap();
        assert!(dossier.redacted);
        assert!(!dossier.html.contains("192.168.1.1"));
        assert!(!dossier.csv.contains("10.56.0.1"));

        let verify = engine.verify_ledger().unwrap();
        assert!(verify.valid);
    }

    #[test]
    fn desktop_engine_validates_request_bounds() {
        let engine = seeded_engine();
        let bad_note = "x".repeat(MAX_NOTE_CHARS + 1);
        assert!(engine
            .create_moment(CreateMomentRequest {
                tag: MomentTag::Custom,
                note: Some(bad_note),
            })
            .is_err());

        assert!(engine
            .generate_dossier(DossierRequest {
                window: TimeWindow::OneDay,
                redact: true,
                monthly_fee: Some(-5.0),
                currency: None,
                isp_name: None,
            })
            .is_err());

        assert!(engine
            .generate_dossier(DossierRequest {
                window: TimeWindow::OneDay,
                redact: true,
                monthly_fee: None,
                currency: Some("TOOLONGCURRENCY".to_owned()),
                isp_name: None,
            })
            .is_err());

        assert!(engine
            .generate_dossier(DossierRequest {
                window: TimeWindow::OneDay,
                redact: true,
                monthly_fee: None,
                currency: None,
                isp_name: Some("a".repeat(MAX_ISP_NAME_CHARS + 1)),
            })
            .is_err());
    }

    #[test]
    fn export_24h_proof_writes_verifiable_bundle_and_redacts_ips() {
        let engine = seeded_engine();
        let out_dir = std::env::temp_dir().join(format!("lineproof-m4-export-{}", now_utc_ms()));
        let html_path = engine.export_24h_proof(&out_dir).unwrap();
        assert!(html_path.is_file());

        let html = std::fs::read_to_string(&html_path).unwrap();
        assert!(!html.contains("192.168.1.1"));

        let bundle_path = std::fs::read_dir(&out_dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .find(|p| p.to_string_lossy().ends_with(".lineproof.json"))
            .expect("expected exported .lineproof.json bundle");
        let verification = verify_bundle_file(&bundle_path).unwrap();
        assert!(verification.valid);

        let _ = std::fs::remove_dir_all(&out_dir);
    }

    #[test]
    fn probing_toggle_shutdown_and_tooltip_work_deterministically() {
        let engine = seeded_engine();
        assert!(engine.is_local_probing());
        engine.set_local_probing(false);
        assert!(!engine.is_local_probing());
        engine.set_local_probing(true);
        assert!(engine.is_local_probing());

        let mut snap = SnapshotResponse::empty(NodeMode::Desktop, 0);
        snap.fault_domain = FaultDomain::IspAccess;
        snap.anycast_ms = Some(21.4);
        assert_eq!(format_tray_tooltip(&snap), "Lineproof: ISP Line Issue (21.4 ms)");
        snap.anycast_ms = None;
        assert_eq!(format_tray_tooltip(&snap), "Lineproof: ISP Line Issue");

        let shutdown_rx = engine.subscribe_shutdown();
        assert!(!engine.is_quitting());
        assert!(!*shutdown_rx.borrow());
        engine.request_shutdown();
        assert!(engine.is_quitting());
        assert!(!engine.is_local_probing());
        assert!(*shutdown_rx.borrow());
    }
}
