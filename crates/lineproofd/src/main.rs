//! Headless Lineproof daemon and CLI (`run`, `status`, `mark`, `dossier`, `verify`, `token`).

use std::io::Read as _;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use clap::{Parser, Subcommand};
use lineproof_core::{
    api::serve, generate_dossier, load_or_create_token, now_utc_ms, rotate_token,
    verify_bundle_file, ApiState, AuthMode, DossierRequest, FaultDomain, MomentTag,
    NewProbeSample, NodeMode, ProbeConfig, ProbeEngine, SnapshotResponse, StatusResponse, Store,
    TimeWindow, DEFAULT_RETENTION_DAYS, VERSION,
};
use tokio::net::TcpListener;
use tokio::sync::watch;

const DEFAULT_LISTEN: &str = "127.0.0.1:7420";
const DEFAULT_INTERVAL_SECS: u64 = 5;
const PRUNE_INTERVAL: Duration = Duration::from_secs(6 * 3_600);
const SQLITE_MAGIC: &[u8; 16] = b"SQLite format 3\0";

#[derive(Debug, Parser)]
#[command(name = "lineproofd", version = VERSION, about = "Headless Lineproof fault-blame daemon and accountability CLI")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Run the unprivileged probe loop and localhost-first HTTP/SSE server.
    Run {
        #[arg(long)]
        db: Option<PathBuf>,
        #[arg(long, default_value = DEFAULT_LISTEN)]
        listen: SocketAddr,
        #[arg(long, default_value_t = DEFAULT_INTERVAL_SECS)]
        interval: u64,
        #[arg(long)]
        token_file: Option<PathBuf>,
        #[arg(long, default_value_t = DEFAULT_RETENTION_DAYS)]
        retention_days: i64,
    },
    /// Print current connectivity summary from the local SQLite database.
    Status {
        #[arg(long)]
        db: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Bookmark a perceived lag moment linked to an active or recent incident.
    Mark {
        #[arg(long)]
        db: Option<PathBuf>,
        #[arg(long, default_value = "custom")]
        tag: String,
        #[arg(long)]
        note: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Export an offline A4 HTML dossier, CSV samples, JSON evidence bundle, and ISP script.
    Dossier {
        #[arg(long)]
        db: Option<PathBuf>,
        #[arg(long, default_value = "24h")]
        window: String,
        #[arg(long)]
        redact: bool,
        #[arg(long)]
        monthly_fee: Option<f64>,
        #[arg(long)]
        currency: Option<String>,
        #[arg(long)]
        isp: Option<String>,
        #[arg(long)]
        out: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Verify a `.lineproof.json` evidence bundle or SQLite database hash ledger offline.
    Verify {
        path: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Manage the 256-bit LAN bearer token file.
    Token {
        #[command(subcommand)]
        action: TokenAction,
    },
}

#[derive(Debug, Subcommand)]
enum TokenAction {
    /// Atomically generate and persist a fresh 256-bit LAN pairing token.
    Rotate {
        #[arg(long)]
        token_file: Option<PathBuf>,
    },
    /// Print the stored LAN pairing token to stdout.
    Show {
        #[arg(long)]
        token_file: Option<PathBuf>,
    },
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    match execute(cli).await {
        Ok(code) => code,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

async fn execute(cli: Cli) -> Result<ExitCode, String> {
    match cli.command {
        Command::Run {
            db,
            listen,
            interval,
            token_file,
            retention_days,
        } => {
            run_daemon(
                db.unwrap_or_else(default_db_path),
                listen,
                Duration::from_secs(interval.max(1)),
                token_file.unwrap_or_else(default_token_path),
                retention_days.max(1),
            )
            .await
        }
        Command::Status { db, json } => cmd_status(&db.unwrap_or_else(default_db_path), json),
        Command::Mark {
            db,
            tag,
            note,
            json,
        } => cmd_mark(&db.unwrap_or_else(default_db_path), &tag, note, json),
        Command::Dossier {
            db,
            window,
            redact,
            monthly_fee,
            currency,
            isp,
            out,
            json,
        } => cmd_dossier(
            &db.unwrap_or_else(default_db_path),
            &window,
            redact,
            monthly_fee,
            currency,
            isp,
            out,
            json,
        ),
        Command::Verify { path, json } => cmd_verify(&path, json),
        Command::Token { action } => cmd_token(action),
    }
}

async fn run_daemon(
    db_path: PathBuf,
    listen: SocketAddr,
    interval: Duration,
    token_path: PathBuf,
    retention_days: i64,
) -> Result<ExitCode, String> {
    let mut store = Store::open(&db_path).map_err(|e| format!("open db {}: {e}", db_path.display()))?;
    let _ = store.prune_retention(now_utc_ms(), retention_days);
    let shared_store = Arc::new(Mutex::new(store));

    let auth = if listen.ip().is_loopback() {
        AuthMode::LocalhostOpen
    } else {
        let env_token = std::env::var("LINEPROOF_LAN_TOKEN").ok();
        let token = match env_token.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(tok) => tok.to_owned(),
            None => load_or_create_token(&token_path)
                .map_err(|e| format!("load/create LAN token {}: {e}", token_path.display()))?,
        };
        AuthMode::for_listen_addr(listen, Some(&token))
            .map_err(|e| format!("configure LAN auth: {e}"))?
    };

    let listener = TcpListener::bind(listen)
        .await
        .map_err(|e| format!("bind {listen}: {e}"))?;
    let bound_addr = listener
        .local_addr()
        .map_err(|e| format!("read local address: {e}"))?;

    if listen.ip().is_loopback() {
        eprintln!("lineproofd v{VERSION} listening on http://{bound_addr} (localhost open)");
    } else {
        eprintln!(
            "lineproofd v{VERSION} listening on http://{bound_addr} (LAN bearer auth required; token file: {})",
            token_path.display()
        );
    }

    let state = ApiState::with_shared_store(Arc::clone(&shared_store), NodeMode::Daemon, auth);
    let (shutdown_tx, shutdown_rx) = watch::channel(false);

    let probe_store = Arc::clone(&shared_store);
    let probe_state = state.clone();
    let mut probe_shutdown = shutdown_rx.clone();
    let probe_handle = tokio::spawn(async move {
        let mut engine = ProbeEngine::new_native(ProbeConfig::default());
        let started_at = Instant::now();
        let mut last_prune = Instant::now();
        let mut ticker = tokio::time::interval(interval);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

        loop {
            tokio::select! {
                _ = ticker.tick() => {
                    let tick = engine.tick().await;
                    let sample = NewProbeSample::from_snapshot(&tick.snapshot, &tick.verdict);
                    let verdict = tick.verdict.clone();
                    let should_prune = last_prune.elapsed() >= PRUNE_INTERVAL;
                    let now_ms = tick.snapshot.ts_ms;
                    let store_for_tick = Arc::clone(&probe_store);
                    let persist = tokio::task::spawn_blocking(move || {
                        let mut guard = store_for_tick
                            .lock()
                            .map_err(|_| "store lock poisoned".to_owned())?;
                        guard
                            .record_probe(&sample, &verdict)
                            .map_err(|e| e.to_string())?;
                        if should_prune {
                            let _ = guard.prune_retention(now_ms, retention_days);
                        }
                        Ok::<(), String>(())
                    })
                    .await;
                    if let Ok(Ok(())) = persist {
                        if should_prune {
                            last_prune = Instant::now();
                        }
                    } else {
                        eprintln!("warning: failed to persist probe tick");
                    }
                    let snap = SnapshotResponse::from_tick(
                        &tick,
                        NodeMode::Daemon,
                        started_at.elapsed().as_secs(),
                    );
                    probe_state.publish_snapshot(snap);
                }
                _ = probe_shutdown.changed() => {
                    if *probe_shutdown.borrow() {
                        break;
                    }
                }
            }
        }
    });

    let signal_tx = shutdown_tx.clone();
    let server_res = serve(listener, state, async move {
        wait_for_shutdown_signal().await;
        let _ = signal_tx.send(true);
    })
    .await;

    let _ = shutdown_tx.send(true);
    let _ = probe_handle.await;
    server_res.map_err(|e| format!("http server error: {e}"))?;
    Ok(ExitCode::SUCCESS)
}

async fn wait_for_shutdown_signal() {
    #[cfg(unix)]
    {
        let mut sigterm =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                .expect("register SIGTERM handler");
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = sigterm.recv() => {}
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

fn cmd_status(db_path: &Path, json: bool) -> Result<ExitCode, String> {
    let store = Store::open(db_path).map_err(|e| format!("open db {}: {e}", db_path.display()))?;
    let now_ms = now_utc_ms();
    let samples_1h = store
        .samples_in_window(now_ms.saturating_sub(TimeWindow::OneHour.duration_ms()), now_ms)
        .map_err(|e| e.to_string())?;
    let outages_24h = store
        .incidents_in_window(now_ms.saturating_sub(TimeWindow::OneDay.duration_ms()), now_ms)
        .map_err(|e| e.to_string())?
        .len();
    let latest = if samples_1h.is_empty() {
        store
            .recent_samples(1)
            .map_err(|e| e.to_string())?
            .into_iter()
            .next()
    } else {
        samples_1h.last().cloned()
    };

    let rtts: Vec<f64> = samples_1h
        .iter()
        .filter_map(|s| s.anycast_ms.filter(|v| v.is_finite() && *v >= 0.0))
        .collect();
    let avg_rtt_ms = if rtts.is_empty() {
        latest.as_ref().and_then(|s| s.anycast_ms)
    } else {
        Some(((rtts.iter().sum::<f64>() / rtts.len() as f64) * 100.0).round() / 100.0)
    };
    let loss_1h_pct = if samples_1h.is_empty() {
        latest.as_ref().map(|s| s.anycast_loss_pct).unwrap_or(0.0)
    } else {
        ((samples_1h
            .iter()
            .map(|s| s.anycast_loss_pct.clamp(0.0, 100.0))
            .sum::<f64>()
            / samples_1h.len() as f64)
            * 100.0)
            .round()
            / 100.0
    };
    let fault_domain = latest
        .as_ref()
        .map(|s| s.fault_domain)
        .unwrap_or(FaultDomain::Healthy);
    let online = !matches!(
        fault_domain,
        FaultDomain::LocalLink | FaultDomain::TotalOffline
    );

    let status = StatusResponse {
        online,
        fault_domain,
        avg_rtt_ms,
        loss_1h_pct,
        outages_24h,
    };

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&status).map_err(|e| e.to_string())?
        );
    } else {
        println!(
            "status={} fault_domain={} avg_rtt_ms={} loss_1h_pct={:.2} outages_24h={}",
            if status.online { "online" } else { "offline" },
            status.fault_domain.as_str(),
            status
                .avg_rtt_ms
                .map(|ms| format!("{ms:.1}"))
                .unwrap_or_else(|| "n/a".to_owned()),
            status.loss_1h_pct,
            status.outages_24h,
        );
    }
    Ok(ExitCode::SUCCESS)
}

fn cmd_mark(
    db_path: &Path,
    tag_raw: &str,
    note: Option<String>,
    json: bool,
) -> Result<ExitCode, String> {
    let tag: MomentTag = tag_raw.parse().map_err(|e: lineproof_core::model::ParseEnumError| e.to_string())?;
    let mut store = Store::open(db_path).map_err(|e| format!("open db {}: {e}", db_path.display()))?;
    let latest = store
        .recent_samples(1)
        .map_err(|e| e.to_string())?
        .into_iter()
        .next();
    let verdict_snapshot = match &latest {
        Some(s) => serde_json::json!({
            "fault_domain": s.fault_domain.as_str(),
            "router_healthy": s.fault_domain != FaultDomain::Router
                && s.fault_domain != FaultDomain::LocalLink
                && !s.gateway_lost,
            "verdict_text": s.verdict_text,
            "gateway_ip": s.gateway_ip,
            "isp_hop_ip": s.isp_hop_ip,
            "anycast_ms": s.anycast_ms,
            "anycast_loss_pct": s.anycast_loss_pct,
        }),
        None => serde_json::json!({
            "fault_domain": "healthy",
            "router_healthy": true,
            "verdict_text": "No probe sample recorded yet."
        }),
    };
    let moment = store
        .record_moment(now_utc_ms(), tag, note, &verdict_snapshot)
        .map_err(|e| e.to_string())?;

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&moment).map_err(|e| e.to_string())?
        );
    } else {
        println!(
            "marked moment #{} [{}] linked_incident={}",
            moment.id,
            moment.tag.as_str(),
            moment
                .linked_incident_id
                .map(|id| id.to_string())
                .unwrap_or_else(|| "none".to_owned()),
        );
    }
    Ok(ExitCode::SUCCESS)
}

#[allow(clippy::too_many_arguments)]
fn cmd_dossier(
    db_path: &Path,
    window_raw: &str,
    redact: bool,
    monthly_fee: Option<f64>,
    currency: Option<String>,
    isp_name: Option<String>,
    out_dir: Option<PathBuf>,
    json: bool,
) -> Result<ExitCode, String> {
    let window: TimeWindow = window_raw
        .parse()
        .map_err(|e: lineproof_core::model::ParseEnumError| e.to_string())?;
    let store = Store::open(db_path).map_err(|e| format!("open db {}: {e}", db_path.display()))?;
    let req = DossierRequest {
        window,
        redact,
        monthly_fee,
        currency,
        isp_name,
    };
    let dossier = generate_dossier(&store, &req, now_utc_ms()).map_err(|e| e.to_string())?;

    let target_dir = if let Some(dir) = out_dir {
        Some(dir)
    } else if !json {
        Some(PathBuf::from("."))
    } else {
        None
    };

    if let Some(dir) = target_dir {
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("create output dir {}: {e}", dir.display()))?;
        std::fs::write(dir.join("dossier.html"), &dossier.html).map_err(|e| e.to_string())?;
        std::fs::write(dir.join("samples.csv"), &dossier.csv).map_err(|e| e.to_string())?;
        std::fs::write(dir.join("evidence.lineproof.json"), &dossier.bundle_json)
            .map_err(|e| e.to_string())?;
        std::fs::write(dir.join("support-script.txt"), &dossier.support_script)
            .map_err(|e| e.to_string())?;
        if !json {
            println!(
                "wrote dossier bundle to {} (window={}, redacted={}, head_hash={})",
                dir.display(),
                dossier.window.as_str(),
                dossier.redacted,
                dossier.ledger_fingerprint,
            );
        }
    }

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&dossier).map_err(|e| e.to_string())?
        );
    }
    Ok(ExitCode::SUCCESS)
}

fn cmd_verify(path: &Path, json: bool) -> Result<ExitCode, String> {
    let result = if is_sqlite_file(path)? {
        let store = Store::open(path).map_err(|e| format!("open db {}: {e}", path.display()))?;
        store.verify_ledger().map_err(|e| e.to_string())?
    } else {
        verify_bundle_file(path).map_err(|e| format!("verify {}: {e}", path.display()))?
    };

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&result).map_err(|e| e.to_string())?
        );
    } else if result.valid {
        println!(
            "VALID entries_checked={} head_hash={}",
            result.entries_checked, result.head_hash
        );
    } else {
        println!(
            "INVALID entries_checked={} head_hash={} first_broken_seq={}",
            result.entries_checked,
            result.head_hash,
            result
                .first_broken_seq
                .map(|s| s.to_string())
                .unwrap_or_else(|| "unknown".to_owned()),
        );
    }

    if result.valid {
        Ok(ExitCode::SUCCESS)
    } else {
        Ok(ExitCode::from(1))
    }
}

fn cmd_token(action: TokenAction) -> Result<ExitCode, String> {
    match action {
        TokenAction::Rotate { token_file } => {
            let path = token_file.unwrap_or_else(default_token_path);
            let token = rotate_token(&path)
                .map_err(|e| format!("rotate token {}: {e}", path.display()))?;
            println!("{token}");
            eprintln!("rotated LAN pairing token at {}", path.display());
            Ok(ExitCode::SUCCESS)
        }
        TokenAction::Show { token_file } => {
            let path = token_file.unwrap_or_else(default_token_path);
            let raw = std::fs::read_to_string(&path)
                .map_err(|e| format!("read token {}: {e}", path.display()))?;
            println!("{}", raw.trim());
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn is_sqlite_file(path: &Path) -> Result<bool, String> {
    let mut file = std::fs::File::open(path)
        .map_err(|e| format!("open {}: {e}", path.display()))?;
    let mut header = [0u8; 16];
    let n = file
        .read(&mut header)
        .map_err(|e| format!("read {}: {e}", path.display()))?;
    Ok(n == 16 && &header == SQLITE_MAGIC)
}

fn default_data_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            return PathBuf::from(local).join("Lineproof");
        }
        PathBuf::from("lineproof-data")
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("Lineproof");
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

fn default_db_path() -> PathBuf {
    default_data_dir().join("lineproof.db")
}

fn default_token_path() -> PathBuf {
    default_data_dir().join("lan-token")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_parses_all_subcommands() {
        let run = Cli::try_parse_from(["lineproofd", "run", "--listen", "127.0.0.1:7420"]).unwrap();
        assert!(matches!(run.command, Command::Run { .. }));

        let status = Cli::try_parse_from(["lineproofd", "status", "--json"]).unwrap();
        assert!(matches!(status.command, Command::Status { json: true, .. }));

        let mark = Cli::try_parse_from([
            "lineproofd",
            "mark",
            "--tag",
            "call_froze",
            "--note",
            "audio stalled",
        ])
        .unwrap();
        assert!(matches!(mark.command, Command::Mark { .. }));

        let dossier = Cli::try_parse_from([
            "lineproofd",
            "dossier",
            "--window",
            "7d",
            "--redact",
            "--monthly-fee",
            "79.99",
        ])
        .unwrap();
        assert!(matches!(dossier.command, Command::Dossier { redact: true, .. }));

        let verify = Cli::try_parse_from(["lineproofd", "verify", "evidence.lineproof.json"]).unwrap();
        assert!(matches!(verify.command, Command::Verify { .. }));

        let rotate = Cli::try_parse_from(["lineproofd", "token", "rotate"]).unwrap();
        assert!(matches!(
            rotate.command,
            Command::Token {
                action: TokenAction::Rotate { .. }
            }
        ));
    }

    #[test]
    fn default_paths_stay_inside_data_dir() {
        let dir = default_data_dir();
        assert_eq!(default_db_path(), dir.join("lineproof.db"));
        assert_eq!(default_token_path(), dir.join("lan-token"));
    }
}
