//! Localhost-first Axum HTTP + SSE API implementing frozen v1 contracts.

use std::convert::Infallible;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::extract::{DefaultBodyLimit, Query, State};
use axum::http::{header, HeaderValue, Request, StatusCode};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use tokio::sync::broadcast;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::StreamExt;

use crate::auth::AuthMode;
use crate::blame::{grade_activities, BlameThresholds};
use crate::contracts::{
    ApiErrorResponse, ChainNode, ChainNodeId, ChainNodeStatus, CreateMomentRequest,
    CreateMomentResponse, DnsComparison, DossierRequest, IncidentsResponse, MomentsResponse,
    NodeMetadata, NodeMode, OutageBand, SnapshotResponse, StatusResponse, TimelinePoint,
    TimelineResponse, TimeWindow,
};
use crate::model::{now_utc_ms, FaultDomain, LinkType, ProbeSample, ProbeSnapshot};
use crate::report::{compute_percentiles, generate_dossier};
use crate::store::Store;
use crate::VERSION;

const MAX_BODY_BYTES: usize = 64 * 1024;
const MAX_NOTE_CHARS: usize = 1_024;
const MAX_ISP_NAME_CHARS: usize = 120;
const MAX_CURRENCY_CHARS: usize = 8;
const SSE_CHANNEL_CAPACITY: usize = 64;

/// Shared state injected across Axum API routes and the background probe loop.
#[derive(Clone)]
pub struct ApiState {
    store: Arc<Mutex<Store>>,
    latest_snapshot: Arc<RwLock<Option<SnapshotResponse>>>,
    events: broadcast::Sender<SnapshotResponse>,
    auth: AuthMode,
    mode: NodeMode,
    started_at: Instant,
}

impl ApiState {
    /// Creates a new API state wrapping a SQLite store, runtime mode, and auth policy.
    pub fn new(store: Store, mode: NodeMode, auth: AuthMode) -> Self {
        let (events, _) = broadcast::channel(SSE_CHANNEL_CAPACITY);
        Self {
            store: Arc::new(Mutex::new(store)),
            latest_snapshot: Arc::new(RwLock::new(None)),
            events,
            auth,
            mode,
            started_at: Instant::now(),
        }
    }

    /// Creates a new API state sharing an existing synchronized store handle.
    pub fn with_shared_store(
        store: Arc<Mutex<Store>>,
        mode: NodeMode,
        auth: AuthMode,
    ) -> Self {
        let (events, _) = broadcast::channel(SSE_CHANNEL_CAPACITY);
        Self {
            store,
            latest_snapshot: Arc::new(RwLock::new(None)),
            events,
            auth,
            mode,
            started_at: Instant::now(),
        }
    }

    /// Returns a cloned handle to the underlying synchronized store.
    pub fn store(&self) -> Arc<Mutex<Store>> {
        Arc::clone(&self.store)
    }

    /// Publishes a fresh probe snapshot to `/api/v1/snapshot` and connected SSE subscribers.
    pub fn publish_snapshot(&self, mut snapshot: SnapshotResponse) {
        snapshot.node.mode = self.mode;
        snapshot.node.uptime_s = self.started_at.elapsed().as_secs();
        if let Ok(mut guard) = self.latest_snapshot.write() {
            *guard = Some(snapshot.clone());
        }
        let _ = self.events.send(snapshot);
    }

    /// Returns the number of active SSE broadcast subscribers.
    pub fn subscriber_count(&self) -> usize {
        self.events.receiver_count()
    }

    fn current_snapshot_cached(&self) -> Option<SnapshotResponse> {
        let mut snap = self.latest_snapshot.read().ok()?.clone()?;
        snap.node.mode = self.mode;
        snap.node.uptime_s = self.started_at.elapsed().as_secs();
        Some(snap)
    }
}

/// Builds the complete Axum router enforcing auth, security headers, and body limits.
pub fn router(state: ApiState) -> Router {
    Router::new()
        .route("/api/status", get(get_status))
        .route("/api/v1/snapshot", get(get_snapshot))
        .route("/api/v1/timeline", get(get_timeline))
        .route("/api/v1/incidents", get(get_incidents))
        .route("/api/v1/moments", get(get_moments).post(create_moment))
        .route("/api/v1/dossier", post(create_dossier))
        .route("/api/v1/verify", get(get_verify))
        .route("/api/v1/stream", get(stream_snapshots))
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .layer(middleware::from_fn_with_state(state.clone(), auth_middleware))
        .layer(middleware::from_fn(security_headers_middleware))
        .with_state(state)
}

/// Serves the v1 HTTP + SSE router on `listener` until `shutdown` resolves.
pub async fn serve(
    listener: tokio::net::TcpListener,
    state: ApiState,
    shutdown: impl std::future::Future<Output = ()> + Send + 'static,
) -> std::io::Result<()> {
    axum::serve(listener, router(state))
        .with_graceful_shutdown(shutdown)
        .await
}

async fn auth_middleware(
    State(state): State<ApiState>,
    req: Request<Body>,
    next: Next,
) -> Response {
    let auth_header = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok());
    if !state.auth.verify_bearer_token(auth_header) {
        let mut resp = error_response(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
            "missing or invalid bearer token",
        );
        resp.headers_mut().insert(
            header::WWW_AUTHENTICATE,
            HeaderValue::from_static("Bearer realm=\"lineproof\""),
        );
        return resp;
    }
    next.run(req).await
}

async fn security_headers_middleware(req: Request<Body>, next: Next) -> Response {
    let is_sse = req.uri().path() == "/api/v1/stream";
    let mut resp = next.run(req).await;
    let headers = resp.headers_mut();
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    if !is_sse {
        headers.insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        );
    }
    resp
}

#[derive(Debug, Deserialize)]
struct WindowQuery {
    window: Option<String>,
}

fn parse_window(raw: Option<&str>, default_window: TimeWindow) -> Result<TimeWindow, Response> {
    match raw {
        None => Ok(default_window),
        Some(val) => val.parse::<TimeWindow>().map_err(|_| {
            error_response(
                StatusCode::BAD_REQUEST,
                "invalid_window",
                "window must be one of 1h, 24h, 7d, 30d",
            )
        }),
    }
}

async fn run_store<T, F>(state: &ApiState, f: F) -> Result<T, Response>
where
    T: Send + 'static,
    F: FnOnce(&mut Store) -> Result<T, String> + Send + 'static,
{
    let store = Arc::clone(&state.store);
    tokio::task::spawn_blocking(move || {
        let mut guard = store
            .lock()
            .map_err(|_| "store lock poisoned".to_owned())?;
        f(&mut guard)
    })
    .await
    .map_err(|_| internal_error())?
    .map_err(|_| internal_error())
}

async fn get_status(State(state): State<ApiState>) -> Response {
    let cached = state.current_snapshot_cached();
    let now_ms = now_utc_ms();
    let result = run_store(&state, move |store| {
        let one_hour_start = now_ms.saturating_sub(TimeWindow::OneHour.duration_ms());
        let one_day_start = now_ms.saturating_sub(TimeWindow::OneDay.duration_ms());
        let samples_1h = store
            .samples_in_window(one_hour_start, now_ms)
            .map_err(|e| e.to_string())?;
        let outages_24h = store
            .incidents_in_window(one_day_start, now_ms)
            .map_err(|e| e.to_string())?
            .len();
        let latest_db = if samples_1h.is_empty() {
            store.recent_samples(1).map_err(|e| e.to_string())?.into_iter().next()
        } else {
            samples_1h.last().cloned()
        };

        let rtts: Vec<f64> = samples_1h
            .iter()
            .filter_map(|s| s.anycast_ms.filter(|v| v.is_finite() && *v >= 0.0))
            .collect();
        let avg_rtt_ms = if rtts.is_empty() {
            cached.as_ref().and_then(|s| s.anycast_ms)
        } else {
            Some(round_2(rtts.iter().sum::<f64>() / rtts.len() as f64))
        };
        let loss_1h_pct = if samples_1h.is_empty() {
            cached.as_ref().map(|s| s.anycast_loss_pct).unwrap_or(0.0)
        } else {
            round_2(
                samples_1h
                    .iter()
                    .map(|s| s.anycast_loss_pct.clamp(0.0, 100.0))
                    .sum::<f64>()
                    / samples_1h.len() as f64,
            )
        };

        let fault_domain = cached
            .as_ref()
            .map(|s| s.fault_domain)
            .or_else(|| latest_db.as_ref().map(|s| s.fault_domain))
            .unwrap_or(FaultDomain::Healthy);
        let online = cached.as_ref().map(|s| s.online).unwrap_or_else(|| {
            !matches!(
                fault_domain,
                FaultDomain::LocalLink | FaultDomain::TotalOffline
            )
        });

        Ok(StatusResponse {
            online,
            fault_domain,
            avg_rtt_ms,
            loss_1h_pct,
            outages_24h,
        })
    })
    .await;

    match result {
        Ok(resp) => (StatusCode::OK, Json(resp)).into_response(),
        Err(resp) => resp,
    }
}

async fn get_snapshot(State(state): State<ApiState>) -> Response {
    if let Some(snap) = state.current_snapshot_cached() {
        return (StatusCode::OK, Json(snap)).into_response();
    }
    match build_snapshot_from_store(&state).await {
        Ok(snap) => (StatusCode::OK, Json(snap)).into_response(),
        Err(resp) => resp,
    }
}

async fn build_snapshot_from_store(state: &ApiState) -> Result<SnapshotResponse, Response> {
    let mode = state.mode;
    let uptime_s = state.started_at.elapsed().as_secs();
    run_store(state, move |store| {
        let latest = store
            .recent_samples(1)
            .map_err(|e| e.to_string())?
            .into_iter()
            .next();
        Ok(match latest {
            Some(sample) => snapshot_from_sample(&sample, mode, uptime_s),
            None => empty_snapshot(mode, uptime_s),
        })
    })
    .await
}

async fn get_timeline(State(state): State<ApiState>, Query(query): Query<WindowQuery>) -> Response {
    let window = match parse_window(query.window.as_deref(), TimeWindow::OneDay) {
        Ok(w) => w,
        Err(resp) => return resp,
    };
    let end_ts_ms = now_utc_ms();
    let start_ts_ms = end_ts_ms.saturating_sub(window.duration_ms());

    let result = run_store(&state, move |store| {
        let samples = store
            .samples_in_window(start_ts_ms, end_ts_ms)
            .map_err(|e| e.to_string())?;
        let incidents = store
            .incidents_in_window(start_ts_ms, end_ts_ms)
            .map_err(|e| e.to_string())?;
        let moments = store
            .moments_in_window(start_ts_ms, end_ts_ms)
            .map_err(|e| e.to_string())?;
        let percentiles = compute_percentiles(&samples);

        let points = samples
            .into_iter()
            .map(|s| TimelinePoint {
                ts_ms: s.ts_ms,
                fault_domain: s.fault_domain,
                gateway_ms: s.gateway_ms,
                isp_hop_ms: s.isp_hop_ms,
                anycast_ms: s.anycast_ms,
                anycast_jitter_ms: s.anycast_jitter_ms,
                anycast_loss_pct: s.anycast_loss_pct,
                sys_dns_ms: s.sys_dns_ms,
                direct_dns_ms: s.direct_dns_ms,
            })
            .collect();
        let outage_bands = incidents
            .into_iter()
            .map(|i| OutageBand {
                incident_id: i.id,
                start_ts_ms: i.start_ts_ms,
                end_ts_ms: i.end_ts_ms,
                fault_domain: i.fault_domain,
                router_healthy: i.router_healthy,
                summary: i.summary,
            })
            .collect();

        Ok(TimelineResponse {
            window,
            start_ts_ms,
            end_ts_ms,
            points,
            outage_bands,
            moments,
            percentiles,
        })
    })
    .await;

    match result {
        Ok(resp) => (StatusCode::OK, Json(resp)).into_response(),
        Err(resp) => resp,
    }
}

async fn get_incidents(
    State(state): State<ApiState>,
    Query(query): Query<WindowQuery>,
) -> Response {
    let window = match parse_window(query.window.as_deref(), TimeWindow::OneDay) {
        Ok(w) => w,
        Err(resp) => return resp,
    };
    let end_ts_ms = now_utc_ms();
    let start_ts_ms = end_ts_ms.saturating_sub(window.duration_ms());

    let result = run_store(&state, move |store| {
        let incidents = store
            .incidents_in_window(start_ts_ms, end_ts_ms)
            .map_err(|e| e.to_string())?;
        Ok(IncidentsResponse { window, incidents })
    })
    .await;

    match result {
        Ok(resp) => (StatusCode::OK, Json(resp)).into_response(),
        Err(resp) => resp,
    }
}

async fn get_moments(State(state): State<ApiState>, Query(query): Query<WindowQuery>) -> Response {
    let window = match parse_window(query.window.as_deref(), TimeWindow::OneDay) {
        Ok(w) => w,
        Err(resp) => return resp,
    };
    let end_ts_ms = now_utc_ms();
    let start_ts_ms = end_ts_ms.saturating_sub(window.duration_ms());

    let result = run_store(&state, move |store| {
        let moments = store
            .moments_in_window(start_ts_ms, end_ts_ms)
            .map_err(|e| e.to_string())?;
        Ok(MomentsResponse { window, moments })
    })
    .await;

    match result {
        Ok(resp) => (StatusCode::OK, Json(resp)).into_response(),
        Err(resp) => resp,
    }
}

async fn create_moment(
    State(state): State<ApiState>,
    Json(req): Json<CreateMomentRequest>,
) -> Response {
    if let Some(note) = &req.note {
        if note.chars().count() > MAX_NOTE_CHARS {
            return error_response(
                StatusCode::BAD_REQUEST,
                "invalid_note",
                "note must be at most 1024 characters",
            );
        }
    }

    let snapshot = match state.current_snapshot_cached() {
        Some(snap) => snap,
        None => match build_snapshot_from_store(&state).await {
            Ok(snap) => snap,
            Err(resp) => return resp,
        },
    };
    let ts_ms = now_utc_ms();
    let verdict_json = serde_json::json!({
        "fault_domain": snapshot.fault_domain.as_str(),
        "router_healthy": snapshot.router_healthy,
        "verdict_text": snapshot.verdict_text,
        "anycast_ms": snapshot.anycast_ms,
        "anycast_loss_pct": snapshot.anycast_loss_pct,
    });
    let tag = req.tag;
    let note = req.note;
    let snapshot_for_resp = snapshot;

    let result = run_store(&state, move |store| {
        let moment = store
            .record_moment(ts_ms, tag, note, &verdict_json)
            .map_err(|e| e.to_string())?;
        Ok(CreateMomentResponse {
            moment,
            snapshot: snapshot_for_resp,
        })
    })
    .await;

    match result {
        Ok(resp) => (StatusCode::CREATED, Json(resp)).into_response(),
        Err(resp) => resp,
    }
}

async fn create_dossier(
    State(state): State<ApiState>,
    Json(req): Json<DossierRequest>,
) -> Response {
    if let Some(fee) = req.monthly_fee {
        if !fee.is_finite() || fee < 0.0 {
            return error_response(
                StatusCode::BAD_REQUEST,
                "invalid_monthly_fee",
                "monthly_fee must be a finite non-negative number",
            );
        }
    }
    if req
        .isp_name
        .as_deref()
        .is_some_and(|s| s.chars().count() > MAX_ISP_NAME_CHARS)
    {
        return error_response(
            StatusCode::BAD_REQUEST,
            "invalid_isp_name",
            "isp_name must be at most 120 characters",
        );
    }
    if req
        .currency
        .as_deref()
        .is_some_and(|s| s.chars().count() > MAX_CURRENCY_CHARS)
    {
        return error_response(
            StatusCode::BAD_REQUEST,
            "invalid_currency",
            "currency must be at most 8 characters",
        );
    }

    let now_ms = now_utc_ms();
    let result = run_store(&state, move |store| {
        generate_dossier(store, &req, now_ms).map_err(|e| e.to_string())
    })
    .await;

    match result {
        Ok(resp) => (StatusCode::OK, Json(resp)).into_response(),
        Err(resp) => resp,
    }
}

async fn get_verify(State(state): State<ApiState>) -> Response {
    let result = run_store(&state, move |store| {
        store.verify_ledger().map_err(|e| e.to_string())
    })
    .await;

    match result {
        Ok(resp) => (StatusCode::OK, Json(resp)).into_response(),
        Err(resp) => resp,
    }
}

async fn stream_snapshots(
    State(state): State<ApiState>,
) -> Sse<impl tokio_stream::Stream<Item = Result<Event, Infallible>>> {
    let rx = state.events.subscribe();
    let initial = state
        .current_snapshot_cached()
        .into_iter()
        .filter_map(|snap| snapshot_to_sse_event(&snap))
        .map(Ok);
    let live = BroadcastStream::new(rx).filter_map(|msg| match msg {
        Ok(snap) => snapshot_to_sse_event(&snap).map(Ok),
        Err(_) => None,
    });
    let stream = tokio_stream::iter(initial).chain(live);
    Sse::new(stream).keep_alive(KeepAlive::new().interval(Duration::from_secs(15)))
}

fn snapshot_to_sse_event(snap: &SnapshotResponse) -> Option<Event> {
    let data = serde_json::to_string(snap).ok()?;
    Some(Event::default().event("snapshot").data(data))
}

fn snapshot_from_sample(sample: &ProbeSample, mode: NodeMode, uptime_s: u64) -> SnapshotResponse {
    let raw_snap = ProbeSnapshot {
        ts_ms: sample.ts_ms,
        link_type: sample.link_type,
        link_up: sample.fault_domain != FaultDomain::LocalLink,
        gateway_ip: sample.gateway_ip.clone(),
        gateway_ms: sample.gateway_ms,
        gateway_lost: sample.gateway_lost,
        isp_hop_ip: sample.isp_hop_ip.clone(),
        isp_hop_ms: sample.isp_hop_ms,
        isp_hop_lost: sample.isp_hop_lost,
        anycast_results: Vec::new(),
        anycast_ms: sample.anycast_ms,
        anycast_jitter_ms: sample.anycast_jitter_ms,
        anycast_loss_pct: sample.anycast_loss_pct,
        sys_dns_ms: sample.sys_dns_ms,
        sys_dns_failed: sample.sys_dns_ms.is_none(),
        direct_dns_ms: sample.direct_dns_ms,
        direct_dns_failed: sample.direct_dns_ms.is_none(),
    };
    let router_healthy = sample.fault_domain != FaultDomain::Router
        && sample.fault_domain != FaultDomain::LocalLink
        && !sample.gateway_lost;
    let delta_ms = match (sample.sys_dns_ms, sample.direct_dns_ms) {
        (Some(sys), Some(direct)) if sys.is_finite() && direct.is_finite() => Some(sys - direct),
        _ => None,
    };
    let online = !matches!(
        sample.fault_domain,
        FaultDomain::LocalLink | FaultDomain::TotalOffline
    );

    SnapshotResponse {
        ts_ms: sample.ts_ms,
        online,
        fault_domain: sample.fault_domain,
        router_healthy,
        verdict_text: sample.verdict_text.clone(),
        chain: vec![
            ChainNode {
                id: ChainNodeId::Device,
                label: "Your Device".to_owned(),
                status: if raw_snap.link_up {
                    ChainNodeStatus::Healthy
                } else {
                    ChainNodeStatus::Down
                },
                endpoint: None,
                rtt_ms: None,
                detail: format!("{} link", sample.link_type.as_str()),
            },
            ChainNode {
                id: ChainNodeId::Router,
                label: "Router".to_owned(),
                status: if sample.gateway_lost {
                    ChainNodeStatus::Down
                } else if !router_healthy {
                    ChainNodeStatus::Degraded
                } else {
                    ChainNodeStatus::Healthy
                },
                endpoint: sample.gateway_ip.clone(),
                rtt_ms: sample.gateway_ms,
                detail: sample
                    .gateway_ms
                    .map(|ms| format!("{ms:.1} ms RTT"))
                    .unwrap_or_else(|| "gateway latency unavailable".to_owned()),
            },
            ChainNode {
                id: ChainNodeId::IspLine,
                label: "ISP Line".to_owned(),
                status: if sample.isp_hop_lost {
                    ChainNodeStatus::Down
                } else if sample.isp_hop_ip.is_none() {
                    ChainNodeStatus::Unknown
                } else if sample.fault_domain == FaultDomain::IspAccess {
                    ChainNodeStatus::Degraded
                } else {
                    ChainNodeStatus::Healthy
                },
                endpoint: sample.isp_hop_ip.clone(),
                rtt_ms: sample.isp_hop_ms,
                detail: sample
                    .isp_hop_ms
                    .map(|ms| format!("{ms:.1} ms RTT"))
                    .unwrap_or_else(|| "ISP hop unavailable".to_owned()),
            },
            ChainNode {
                id: ChainNodeId::Internet,
                label: "Internet".to_owned(),
                status: if sample.anycast_loss_pct >= 100.0 {
                    ChainNodeStatus::Down
                } else if sample.fault_domain == FaultDomain::UpstreamBackbone
                    || sample.anycast_loss_pct > 0.0
                {
                    ChainNodeStatus::Degraded
                } else {
                    ChainNodeStatus::Healthy
                },
                endpoint: Some("anycast quorum".to_owned()),
                rtt_ms: sample.anycast_ms,
                detail: sample
                    .anycast_ms
                    .map(|ms| format!("{ms:.1} ms avg, {:.1}% loss", sample.anycast_loss_pct))
                    .unwrap_or_else(|| format!("unreachable ({:.1}% loss)", sample.anycast_loss_pct)),
            },
            ChainNode {
                id: ChainNodeId::Dns,
                label: "DNS".to_owned(),
                status: if sample.fault_domain == FaultDomain::DnsResolver {
                    ChainNodeStatus::Degraded
                } else if sample.sys_dns_ms.is_none() {
                    ChainNodeStatus::Unknown
                } else {
                    ChainNodeStatus::Healthy
                },
                endpoint: None,
                rtt_ms: sample.sys_dns_ms,
                detail: sample
                    .sys_dns_ms
                    .map(|ms| format!("sys {ms:.1} ms"))
                    .unwrap_or_else(|| "resolver latency unavailable".to_owned()),
            },
        ],
        readiness: grade_activities(&raw_snap, sample.fault_domain, &BlameThresholds::default()),
        anycast_ms: sample.anycast_ms,
        anycast_jitter_ms: sample.anycast_jitter_ms,
        anycast_loss_pct: sample.anycast_loss_pct,
        anycast_results: Vec::new(),
        dns: DnsComparison {
            sys_dns_ms: sample.sys_dns_ms,
            sys_dns_failed: sample.sys_dns_ms.is_none(),
            direct_dns_ms: sample.direct_dns_ms,
            direct_dns_failed: sample.direct_dns_ms.is_none(),
            delta_ms,
        },
        node: NodeMetadata {
            mode,
            version: VERSION.to_owned(),
            uptime_s,
            interface_name: None,
            link_type: sample.link_type,
            dns_servers: Vec::new(),
        },
    }
}

fn empty_snapshot(mode: NodeMode, uptime_s: u64) -> SnapshotResponse {
    let raw_snap = ProbeSnapshot {
        ts_ms: now_utc_ms(),
        link_type: LinkType::Unknown,
        link_up: true,
        gateway_ip: None,
        gateway_ms: None,
        gateway_lost: false,
        isp_hop_ip: None,
        isp_hop_ms: None,
        isp_hop_lost: false,
        anycast_results: Vec::new(),
        anycast_ms: None,
        anycast_jitter_ms: None,
        anycast_loss_pct: 0.0,
        sys_dns_ms: None,
        sys_dns_failed: false,
        direct_dns_ms: None,
        direct_dns_failed: false,
    };
    SnapshotResponse {
        ts_ms: raw_snap.ts_ms,
        online: true,
        fault_domain: FaultDomain::Healthy,
        router_healthy: true,
        verdict_text: "Waiting for first probe tick.".to_owned(),
        chain: vec![
            ChainNode {
                id: ChainNodeId::Device,
                label: "Your Device".to_owned(),
                status: ChainNodeStatus::Unknown,
                endpoint: None,
                rtt_ms: None,
                detail: "awaiting probe".to_owned(),
            },
            ChainNode {
                id: ChainNodeId::Router,
                label: "Router".to_owned(),
                status: ChainNodeStatus::Unknown,
                endpoint: None,
                rtt_ms: None,
                detail: "awaiting probe".to_owned(),
            },
            ChainNode {
                id: ChainNodeId::IspLine,
                label: "ISP Line".to_owned(),
                status: ChainNodeStatus::Unknown,
                endpoint: None,
                rtt_ms: None,
                detail: "awaiting probe".to_owned(),
            },
            ChainNode {
                id: ChainNodeId::Internet,
                label: "Internet".to_owned(),
                status: ChainNodeStatus::Unknown,
                endpoint: None,
                rtt_ms: None,
                detail: "awaiting probe".to_owned(),
            },
            ChainNode {
                id: ChainNodeId::Dns,
                label: "DNS".to_owned(),
                status: ChainNodeStatus::Unknown,
                endpoint: None,
                rtt_ms: None,
                detail: "awaiting probe".to_owned(),
            },
        ],
        readiness: grade_activities(&raw_snap, FaultDomain::Healthy, &BlameThresholds::default()),
        anycast_ms: None,
        anycast_jitter_ms: None,
        anycast_loss_pct: 0.0,
        anycast_results: Vec::new(),
        dns: DnsComparison {
            sys_dns_ms: None,
            sys_dns_failed: false,
            direct_dns_ms: None,
            direct_dns_failed: false,
            delta_ms: None,
        },
        node: NodeMetadata {
            mode,
            version: VERSION.to_owned(),
            uptime_s,
            interface_name: None,
            link_type: LinkType::Unknown,
            dns_servers: Vec::new(),
        },
    }
}

fn error_response(status: StatusCode, code: &str, message: &str) -> Response {
    (
        status,
        Json(ApiErrorResponse {
            error: message.to_owned(),
            code: code.to_owned(),
        }),
    )
        .into_response()
}

fn internal_error() -> Response {
    error_response(
        StatusCode::INTERNAL_SERVER_ERROR,
        "internal_error",
        "internal server error",
    )
}

fn round_2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

#[cfg(test)]
mod tests {
    use axum::http::Method;
    use http_body_util::BodyExt;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};
    use tower::ServiceExt;

    use super::*;
    use crate::auth::generate_token;
    use crate::contracts::{DossierResponse, VerifyResponse};
    use crate::model::{
        ActivityReadiness, BlameVerdict, MomentTag, NewProbeSample, ReadinessGrade,
    };

    fn seeded_state(auth: AuthMode) -> ApiState {
        let mut store = Store::open_in_memory().unwrap();
        let now_ms = now_utc_ms();
        let sample = NewProbeSample {
            ts_ms: now_ms - 10_000,
            fault_domain: FaultDomain::IspAccess,
            link_type: LinkType::Wifi,
            gateway_ip: Some("192.168.1.1".to_owned()),
            gateway_ms: Some(1.4),
            gateway_lost: false,
            isp_hop_ip: Some("10.56.0.1".to_owned()),
            isp_hop_ms: None,
            isp_hop_lost: true,
            anycast_ms: Some(21.4),
            anycast_jitter_ms: Some(2.2),
            anycast_loss_pct: 10.0,
            sys_dns_ms: Some(24.0),
            direct_dns_ms: Some(18.0),
            verdict_text: "Router is healthy; ISP first hop is dropping packets.".to_owned(),
        };
        let verdict = BlameVerdict {
            fault_domain: FaultDomain::IspAccess,
            router_healthy: true,
            verdict_text: sample.verdict_text.clone(),
            readiness: ActivityReadiness {
                video_calls: ReadinessGrade::Risky,
                gaming: ReadinessGrade::Risky,
                streaming: ReadinessGrade::Smooth,
                browsing: ReadinessGrade::Smooth,
            },
        };
        store.record_probe(&sample, &verdict).unwrap();
        ApiState::new(store, NodeMode::Daemon, auth)
    }

    async fn read_json<T: for<'de> Deserialize<'de>>(resp: Response) -> T {
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    #[tokio::test]
    async fn localhost_api_serves_all_frozen_v1_endpoints() {
        let app = router(seeded_state(AuthMode::LocalhostOpen));

        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/status")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        assert_eq!(
            resp.headers()
                .get(header::X_CONTENT_TYPE_OPTIONS)
                .and_then(|v| v.to_str().ok()),
            Some("nosniff")
        );
        let status: StatusResponse = read_json(resp).await;
        assert!(status.online);
        assert_eq!(status.fault_domain, FaultDomain::IspAccess);
        assert_eq!(status.outages_24h, 1);

        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/snapshot")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let snap: SnapshotResponse = read_json(resp).await;
        assert_eq!(snap.chain.len(), 5);
        assert_eq!(snap.node.mode, NodeMode::Daemon);

        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/timeline?window=24h")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let tl: TimelineResponse = read_json(resp).await;
        assert_eq!(tl.window, TimeWindow::OneDay);
        assert_eq!(tl.points.len(), 1);
        assert_eq!(tl.outage_bands.len(), 1);

        let bad_tl = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/timeline?window=15m")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bad_tl.status(), StatusCode::BAD_REQUEST);

        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/incidents?window=24h")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let inc: IncidentsResponse = read_json(resp).await;
        assert_eq!(inc.incidents.len(), 1);

        let create_body = serde_json::to_vec(&CreateMomentRequest {
            tag: MomentTag::CallFroze,
            note: Some("Freeze on call".to_owned()),
        })
        .unwrap();
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/v1/moments")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(create_body))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::CREATED);
        let created: CreateMomentResponse = read_json(resp).await;
        assert_eq!(created.moment.tag, MomentTag::CallFroze);
        assert_eq!(created.moment.linked_incident_id, Some(1));

        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/moments?window=24h")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let moments: MomentsResponse = read_json(resp).await;
        assert_eq!(moments.moments.len(), 1);

        let dossier_body = serde_json::to_vec(&DossierRequest {
            window: TimeWindow::SevenDays,
            redact: true,
            monthly_fee: Some(79.99),
            currency: Some("USD".to_owned()),
            isp_name: Some("Test ISP".to_owned()),
        })
        .unwrap();
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/v1/dossier")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(dossier_body))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let dossier: DossierResponse = read_json(resp).await;
        assert!(dossier.redacted);
        assert!(!dossier.html.contains("192.168.1.1"));
        assert!(!dossier.csv.contains("10.56.0.1"));

        let resp = app
            .oneshot(
                Request::builder()
                    .uri("/api/v1/verify")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let verify: VerifyResponse = read_json(resp).await;
        assert!(verify.valid);
        assert_eq!(verify.entries_checked, 1);
    }

    #[tokio::test]
    async fn lan_mode_rejects_missing_or_wrong_token_and_accepts_valid_bearer() {
        let token = generate_token().unwrap();
        let auth = AuthMode::require_bearer(&token).unwrap();
        let app = router(seeded_state(auth));

        for header_val in [None, Some("Bearer wrongtoken"), Some(token.as_str())] {
            let mut req = Request::builder().uri("/api/v1/snapshot");
            if let Some(v) = header_val {
                req = req.header(header::AUTHORIZATION, v);
            }
            let resp = app
                .clone()
                .oneshot(req.body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
            let err: ApiErrorResponse = read_json(resp).await;
            assert_eq!(err.code, "unauthorized");
        }

        let ok = app
            .oneshot(
                Request::builder()
                    .uri("/api/v1/snapshot")
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ok.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn sse_stream_pushes_snapshot_events_and_cleans_up_on_disconnect() {
        let state = seeded_state(AuthMode::LocalhostOpen);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server_state = state.clone();
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, router(server_state)).await;
        });

        let mut client = TcpStream::connect(addr).await.unwrap();
        client
            .write_all(b"GET /api/v1/stream HTTP/1.1\r\nHost: localhost\r\n\r\n")
            .await
            .unwrap();

        tokio::time::sleep(Duration::from_millis(40)).await;
        assert_eq!(state.subscriber_count(), 1);

        let snap = empty_snapshot(NodeMode::Daemon, 5);
        state.publish_snapshot(snap);

        let mut body = String::new();
        let mut buf = [0u8; 4096];
        let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
        while !body.contains("Waiting for first probe tick.") && tokio::time::Instant::now() < deadline {
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            let Ok(Ok(n)) = tokio::time::timeout(remaining, client.read(&mut buf)).await else {
                break;
            };
            if n == 0 {
                break;
            }
            body.push_str(&String::from_utf8_lossy(&buf[..n]));
        }
        assert!(body.contains("event: snapshot"), "unexpected SSE body: {body}");
        assert!(body.contains("Waiting for first probe tick."), "missing payload: {body}");

        drop(client);
        tokio::time::sleep(Duration::from_millis(80)).await;
        assert_eq!(state.subscriber_count(), 0);

        server.abort();
    }
}
